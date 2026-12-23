use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use huige_core::{
    gallery::Gallery,
    model::Backend,
    sync::{
        generation::{Delivery, GenerationIntent, GenerationKey, GenerationPhase},
        layers::*,
    },
};
use huige_provider::image::layers::prepare;
use serde_json::{Value, json};
fn bad(s: impl ToString) -> Error {
    Error::new(ErrorKind::InvalidInput, s.to_string())
}
fn text<'a>(v: &'a Value, key: &str) -> io::Result<&'a str> {
    v[key].as_str().ok_or_else(|| bad("缺少参数"))
}
fn command(raw: &str) -> io::Result<Value> {
    if raw.len() > 16384 {
        return Err(bad("输入过长"));
    }
    Ok(serde_json::from_str(raw)?)
}
fn bound(db: &Store, v: &Value) -> io::Result<(Document, usize)> {
    let d = db.layer_head()?;
    if v["version"].as_i64() != Some(d.version) {
        return Err(ErrorKind::WouldBlock.into());
    }
    let i = v["index"].as_u64().ok_or_else(|| bad("缺少目标层"))? as usize;
    Ok((d, i))
}
pub(super) fn local(ws: &mut Workspace, raw: &str) -> io::Result<String> {
    let v = command(raw)?;
    let root = ws.data_root()?;
    let g = Gallery::new(root.clone());
    let db = ws.store()?;
    match text(&v, "action")? {
        "head" => Ok(json!({"doc":db.layer_head()?,"versions":db.layer_versions()?}).to_string()),
        "version" => Ok(db.layer_head()?.version.to_string()),
        "preview" => {
            let input = live_image::read_input(&g, text(&v, "id")?)?;
            let img = decode(&input.bytes)?;
            let im = if img.width().max(img.height()) > 1024 {
                image::DynamicImage::ImageRgba8(img)
                    .thumbnail(1024, 1024)
                    .into_rgba8()
            } else {
                img
            };
            Ok(format!(
                "data:image/png;base64,{}",
                STANDARD.encode(png(&im)?)
            ))
        }
        "apply" => {
            let (d, i) = bound(db, &v)?;
            let edit =
                serde_json::from_value(v["edit"].clone()).map_err(|_| bad("图层操作无效"))?;
            Ok(serde_json::to_string(&db.layer_edit(
                &g,
                d.version,
                i,
                edit,
                Origin::Gui,
            )?)?)
        }
        "export" => {
            let (d, i) = bound(db, &v)?;
            let only = v["only"] == true;
            let im = d.render(&g, only.then_some(i), 8192)?;
            let id = save_png(&g, &im)?;
            Ok(g.managed_item(&id)?.original.display().to_string())
        }
        _ => Err(bad("未知操作")),
    }
}
fn ratio(w: u32, h: u32) -> io::Result<(&'static str, f64)> {
    let r = w as f64 / h as f64;
    let choices = [
        ("1:1", 1.),
        ("3:2", 1.5),
        ("2:3", 2. / 3.),
        ("4:3", 4. / 3.),
        ("3:4", 0.75),
        ("5:4", 1.25),
        ("4:5", 0.8),
        ("16:9", 16. / 9.),
        ("9:16", 9. / 16.),
        ("21:9", 21. / 9.),
    ];
    choices
        .into_iter()
        .min_by(|a, b| (r / a.1 - 1.).abs().total_cmp(&(r / b.1 - 1.).abs()))
        .filter(|a| (r / a.1 - 1.).abs() <= 0.05)
        .ok_or_else(|| bad("图片比例与模型支持的画幅差异过大，请先裁剪"))
}

pub(super) fn generate(
    origin: Origin,
    root: PathBuf,
    secrets: HashMap<String, String>,
    raw: &str,
) -> io::Result<String> {
    let v = command(raw)?;
    let mut db = Store::open(&root.join("projects/storyboard.sqlite"))?;
    let g = Gallery::new(root.clone());
    let (d, i) = bound(&db, &v)?;
    let layer = d.target(i)?;
    if layer.locked {
        return Err(bad("请先解锁目标层"));
    }
    let split = match text(&v, "action")? {
        "split" => true,
        "edit" => false,
        _ => return Err(bad("无效请求")),
    };
    if split && d.layers.len() > 19 {
        return Err(bad("请保留五个空余图层"));
    }
    let instruction = text(&v, "prompt")?.trim();
    if !split && instruction.is_empty() {
        return Err(bad("请输入修改要求"));
    }
    let prompt = if split {
        format!(
            "Decompose this image into 3 to 6 separate full-canvas registered PNG layers. Return the clean fully inpainted opaque background first, then separate main subjects, props and any lettering onto individual transparent layers at EXACT original scale and coordinates. Never crop, recenter or make a contact sheet. Grouping guidance: {instruction}"
        )
    } else {
        format!(
            "Edit image 1 only. Preserve its exact canvas, framing and registration. Other images are references only. Return exactly one PNG. {instruction}"
        )
    };
    let mut ids = vec![layer.id.clone()];
    if !split {
        let refs: Vec<String> = serde_json::from_value(v["refs"].clone())?;
        if refs.len() > 13 {
            return Err(bad("最多 13 张编辑参考图"));
        }
        ids.extend(refs)
    }
    let mut total = 0;
    let mut inputs = Vec::new();
    let mut evidence = Vec::new();
    for id in ids {
        let input = live_image::read_input(&g, &id)?;
        total += input.bytes.len();
        if total > 14_800_000 {
            return Err(bad("请将输入图片总大小控制在 14 MB 内"));
        }
        evidence.push(json!({"id":id,"sha256":live_image::version_digest(&input.bytes)}));
        inputs.push(input)
    }
    let hashes: Vec<_> = evidence.iter().map(|a| &a["sha256"]).collect();
    if v["hashes"] != json!(hashes) {
        return Err(bad("图片内容已变化，请重新核对"));
    }
    let im = decode(&inputs[0].bytes)?;
    let (aspect, r) = ratio(im.width(), im.height())?;
    let transparent = !split && im.pixels().any(|p| p[3] < 16);
    drop(im);
    let cfg = api_config::resolve_image_config(Some(&root), &secrets, "gemini")?;
    if v["relay"].as_str() != cfg.relay.as_deref()
        || v["amount"].as_str() != Some(&cfg.quote.amount.to_string())
    {
        return Err(bad("服务或费用已变更，请重新核对"));
    }
    let request = prepare(
        &inputs,
        &prompt,
        aspect,
        transparent,
        &cfg.key,
        cfg.relay.as_deref(),
    )
    .map_err(bad)?;
    let token = text(&v, "token")?;
    if token.len() > 80
        || token.is_empty()
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(bad("无效编号"));
    }
    let key = GenerationKey {
        project_id: "local-workbench".into(),
        session_id: "banana-layers".into(),
        operation_id: format!("layers-{token}"),
    };
    let order = GenerationIntent {
        key: key.clone(),
        focus_revision: 0,
        prompt_version: d.version,
        positive: prompt,
        negative: String::new(),
        prompt_model: PromptModel::Natural,
        model_id: "gemini-nano-banana-3".into(),
        backend: Backend::CloudApi,
        quote: cfg.quote,
        credit_pool: cfg.credit_pool,
    };
    let details=json!({"service":"gemini","channel":if cfg.relay.is_some(){"relay"}else{"direct"},"input_assets":evidence,"image_size":"1K","aspect_ratio":aspect,"output_format":"png"}).to_string();
    let prior = db.queue_generation_with_details(&order, cfg.limit, origin, &details)?;
    if prior.phase != GenerationPhase::Queued {
        return Err(bad("请求已登记，请核对作品，未重复发送"));
    }
    let mut result = None;
    let at = huige_core::sync::activity::now_ms();
    let start = std::time::Instant::now();
    let mut request = Some(request);
    if let Err(err) = db.dispatch_generation(
        &key,
        origin,
        |f| (f == &order).then_some(cfg.limit),
        |_| {
            let reply = request.take().unwrap().send();
            let delivery = if matches!(
                reply,
                Err(huige_provider::image::ImageError::TransportSetup)
            ) {
                Delivery::NotSent
            } else {
                Delivery::Uncertain
            };
            result = Some(reply);
            delivery
        },
    ) {
        let _ = db.cancel_generation(&key, origin);
        return Err(err);
    }
    let response = result.ok_or_else(|| bad("请求已领取，未重发"))?;
    if let Ok(log) = huige_core::sync::activity::Activity::open(&root) {
        let err = response
            .as_ref()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        let _ = log.record_image(
            &key.operation_id,
            at,
            start.elapsed().as_millis() as u64,
            &err,
        );
    }
    let reply = response.map_err(bad)?;
    validate_output(&reply.images, split, transparent, r)?;
    db.stage_generation_outputs(&key, &reply.images)?;
    if let Some(id) = reply.provider_request_id {
        db.record_generation_provider_receipt(&key, &id)?;
    }
    let mut published = Vec::new();
    for j in 0..reply.images.len() {
        let item = db.publish_generation_output(&key, j as u32, &g)?;
        published.push(g.managed_id(&item)?)
    }
    let doc = db
        .apply_layers(&g, d.version, i, published, origin)
        .map_err(|_| bad("画布已变化，结果已保存到作品库，未覆盖图层"))?;
    Ok(serde_json::to_string(&doc)?)
}
