//! The trusted desktop host. Credentials and budget policy never enter JS.
//! The caller submits one explicitly confirmed operation, not a queue worker.
use super::{Card, Error, ErrorKind, Instance, Origin, Studio, api_config, revision, shelf};
use huige_core::{
    gallery::Gallery,
    model::{Backend, Cost, CostUnit},
    prompt_writer::PromptModel,
    storage::LocalStore,
    sync::{
        Store,
        generation::{Delivery, GenerationIntent, GenerationKey, GenerationPhase},
    },
};
use huige_provider::image::{
    self, ImageInput, ImageRequest, ImageService, NovelAiCharacter, NovelAiOptions,
};
use nsh_core::prelude::*;
use std::{
    collections::HashMap,
    io::{self, Read},
    path::Path,
};

pub(super) const MAX_INPUT: u64 = 20 * 1024 * 1024;

#[derive(Clone, JsObject)]
pub struct LiveCharacter {
    pub positive: String,
    pub negative: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

#[derive(Clone, JsObject)]
pub struct LiveImageEdit {
    pub relay: Option<String>,
    pub expected_version: String,
    pub provider: String,
    pub model: String,
    pub operation_id: String,
    pub positive: String,
    pub negative: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub aspect_ratio: Option<String>,
    pub image_size: Option<String>,
    pub quality: Option<String>,
    pub output_format: Option<String>,
    pub seed: Option<u32>,
    pub steps: Option<u32>,
    pub guidance: Option<f64>,
    pub sampler: Option<String>,
    pub noise_schedule: Option<String>,
    pub characters: Option<Vec<LiveCharacter>>,
    pub input_asset_ids: Option<Vec<String>>,
    pub input_asset_versions: Option<Vec<String>>,
}

#[derive(Clone, JsObject)]
pub struct LiveImageResult {
    pub phase: String,
    pub message: String,
    pub card: Option<Card>,
}

#[derive(Clone, JsObject)]
pub struct LiveImageOffer {
    pub label: String,
    pub configured: bool,
    pub message: String,
}

#[derive(Clone, JsObject)]
pub struct LiveImageHistory {
    pub model: String,
    pub provider: String,
    pub positive: String,
    pub negative: String,
    pub details: String,
    pub operation_id: String,
}

pub(super) fn history(db: &Store, asset_id: &str) -> io::Result<Option<LiveImageHistory>> {
    let scope = live_key(String::new());
    let Some(order) = db.generation_source(&scope.project_id, &scope.session_id, asset_id)? else {
        return Ok(None);
    };
    let Some(details) = db.generation_details(&order.key)? else {
        return Ok(None);
    };
    let parsed: serde_json::Value = serde_json::from_str(&details)?;
    let provider = parsed
        .get("service")
        .and_then(|value| value.as_str())
        .filter(|value| matches!(*value, "novelai" | "gpt_image" | "gemini"))
        .ok_or_else(|| user_error("历史记录没有可恢复的服务信息"))?;
    Ok(Some(LiveImageHistory {
        model: order.model_id,
        provider: provider.into(),
        positive: order.positive,
        negative: if provider == "novelai" {
            order.negative
        } else {
            String::new()
        },
        details,
        operation_id: order.key.operation_id,
    }))
}
struct Config {
    service: ImageService,
    label: String,
    relay: Option<String>,
    key: String,
    quote: Cost,
    limit: Cost,
    credit_pool: Option<String>,
}

fn settings(
    root: Option<&Path>,
    session_secrets: &HashMap<String, String>,
    provider: &str,
) -> io::Result<Config> {
    let resolved = api_config::resolve_image_config(root, session_secrets, provider)?;
    Ok(Config {
        service: resolved.service,
        label: resolved.label,
        relay: resolved.relay,
        key: resolved.key,
        quote: resolved.quote,
        limit: resolved.limit,
        credit_pool: resolved.credit_pool,
    })
}

fn user_error(message: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}

fn visible_error(error: Error) -> String {
    match error.kind() {
        ErrorKind::InvalidInput => error.to_string(),
        ErrorKind::WouldBlock => "提示词或任务版本已变，请重新检查；没有自动重发".into(),
        ErrorKind::PermissionDenied => "当前工作区不允许生图，或本地预算不足".into(),
        _ => "生成记录或保存未确认，请核对本地历史；没有自动重发".into(),
    }
}

pub(super) fn offer(provider: &str) -> LiveImageOffer {
    let root = LocalStore::default_root();
    let empty = HashMap::new();
    match settings(root.as_deref(), &empty, provider) {
        Ok(config) => LiveImageOffer {
            label: config.label.into(),
            configured: true,
            message: format!(
                "按配置上限预留 {} {}；实际费用以服务回执为准",
                config.quote.amount,
                if config.quote.unit == CostUnit::UsdMicros {
                    "美元百万分之一"
                } else {
                    "积分"
                }
            ),
        },
        Err(error) => LiveImageOffer {
            label: String::new(),
            configured: false,
            message: visible_error(error),
        },
    }
}

pub(super) fn read_input(gallery: &Gallery, id: &str) -> io::Result<ImageInput> {
    let item = gallery.managed_item(id)?;
    if !item.original.symlink_metadata()?.is_file() {
        return Err(user_error("输入必须是图库中已管理的普通文件"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&item.original)?
        .take(MAX_INPUT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err(user_error("选中的输入图片超过单图大小限制"));
    }
    let mime = match bytes.as_slice() {
        b if b.starts_with(b"\x89PNG\r\n\x1a\n") => "image/png",
        b if b.starts_with(&[0xff, 0xd8, 0xff]) => "image/jpeg",
        b if b.starts_with(b"RIFF") && b.get(8..12) == Some(&b"WEBP"[..]) => "image/webp",
        _ => return Err(user_error("输入图片不是可用的 PNG、JPEG 或 WebP")),
    };
    Ok(ImageInput {
        mime: mime.into(),
        bytes,
    })
}

pub(super) fn version_digest(bytes: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) async fn input_versions(
    this: Instance<Studio>,
    ids: Vec<String>,
) -> Result<Vec<String>, String> {
    let workspace = this.with(|studio| studio.workspace.clone());
    blocking(move || {
        if ids.len() > 16 {
            return Err("参考图过多".into());
        }
        {
            let ws = workspace
                .lock()
                .map_err(|_| "请重新打开工作区".to_owned())?;
            if ws.scratch.is_some() {
                return Err("隔离测试工作区禁止读取真实参考图".into());
            }
        }
        let gallery = Gallery::local().map_err(|_| "无法打开图库".to_owned())?;
        ids.iter()
            .map(|id| {
                read_input(&gallery, id)
                    .map(|input| version_digest(&input.bytes))
                    .map_err(visible_error)
            })
            .collect()
    })
    .await
    .map_err(|_| "参考图核对中断".to_owned())?
}

pub(super) async fn generate(
    this: Instance<Studio>,
    edit: LiveImageEdit,
) -> Result<LiveImageResult, String> {
    let workspace = this.with(|studio| studio.workspace.clone());
    blocking(move || {
        // Drop the GUI workspace lock before I/O so snapshot/edits keep working.
        let (root, session_secrets) = {
            let ws = workspace
                .lock()
                .map_err(|_| "请重新打开工作区".to_owned())?;
            if ws.scratch.is_some() {
                return Err("隔离测试工作区禁止外发及真实生成".into());
            }
            (LocalStore::default_root(), ws.session_secrets.clone())
        };
        generate_once(root.as_deref(), &session_secrets, edit, None).map_err(visible_error)
    })
    .await
    .map_err(|_| "生成任务中断，结果待核对".to_owned())?
}

use huige_core::agent_tools::direct::Grant;

pub fn mcp_image(root: &Path, version: i64, grant: &Grant) -> io::Result<serde_json::Value> {
    let receipt = direct(root, version, grant, "mcp")?;
    Ok(serde_json::json!({
        "operationId": grant.operation, "phase":receipt.phase,
        "assetId":receipt.card.and_then(|card| card.asset_id)
    }))
}

pub(super) fn assistant_grant() -> Option<Grant> {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next()?.into_string().ok()?;
    if args.next().is_some() { return None; }
    Grant::parse(flag.strip_prefix("--allow-image-once=")?).ok()
}

pub(super) fn direct(root: &Path, version: i64, grant: &Grant, source: &str) -> io::Result<LiveImageResult> {
    let db = Store::open(&root.join("projects/storyboard.sqlite"))?;
    let snap = db.prompt_snapshot()?;
    if snap.version != version || snap.positive.trim().is_empty() {
        return Err(user_error("请先保存并重新读取提示词"));
    }
    let provider = grant.provider.as_str();
    let secrets = HashMap::new();
    let config = settings(Some(root), &secrets, provider)?;
    grant.check(provider, config.quote.amount)?;
    let nai = provider == "novelai";
    let google = provider == "gemini";
    let edit = LiveImageEdit {
        relay:config.relay, expected_version:version.to_string(), provider:provider.into(),
        model:match provider {
            "novelai" => "nai-diffusion-4-5-full",
            "gemini" => "gemini-3.1-flash-image",
            "gpt_image" => "gpt-image-2.6-flare",
            _ => return Err(user_error("未授权服务")),
        }.into(),
        operation_id:grant.operation.clone(), positive:snap.positive, negative:nai.then_some(snap.negative),
        width:(!google).then_some(if nai {832} else {1024}),
        height:(!google).then_some(if nai {1216} else {1024}),
        aspect_ratio:google.then(||"1:1".into()), image_size:None,
        quality:None, output_format:None, seed:None,
        steps:nai.then_some(23), guidance:nai.then_some(5.0),
        sampler:nai.then(||"k_euler_ancestral".into()), noise_schedule:nai.then(||"karras".into()),
        characters:None, input_asset_ids:None, input_asset_versions:None,
    };
    generate_once(Some(root), &secrets, edit, Some((grant,source)))
}

fn generate_once(
    root: Option<&Path>,
    session_secrets: &HashMap<String, String>,
    mut edit: LiveImageEdit,
    grant: Option<(&Grant, &str)>,
) -> io::Result<LiveImageResult> {
    if edit.operation_id.is_empty()
        || edit.operation_id.len() > 100
        || !edit
            .operation_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(user_error("生成任务标识无效"));
    }
    let config = settings(root, session_secrets, &edit.provider)?;
    let origin = if let Some((g, _)) = grant {
        g.check(&edit.provider, config.quote.amount)?;
        if edit.operation_id != g.operation { return Err(user_error("授权编号不匹配")); }
        Origin::Agent
    } else { Origin::Gui };
    if edit.relay != config.relay { return Err(user_error("接入地址已更改，请重新确认")); }
    let version = revision(&edit.expected_version)?;
    let root_path = root.ok_or_else(|| user_error("找不到本地数据目录"))?;
    let gallery = Gallery::new(root_path.to_owned());
    let mut db = Store::open(&root_path.join("projects/storyboard.sqlite"))?;
    let snapshot = db.prompt_snapshot()?;
    if snapshot.version != version
        || snapshot.positive != edit.positive
        || edit
            .negative
            .as_deref()
            .is_some_and(|negative| negative != snapshot.negative)
    {
        return Err(Error::new(ErrorKind::WouldBlock, "prompt revision changed"));
    }
    let is_nai = config.service == ImageService::NovelAi;
    if is_nai && edit.seed.is_none() {
        // Stable for an intentional request, even if its receipt is replayed.
        let d = ring::digest::digest(&ring::digest::SHA256, edit.operation_id.as_bytes());
        edit.seed = Some(u32::from_le_bytes(
            d.as_ref()[..4].try_into().expect("SHA-256 length"),
        ));
    }
    let asset_ids = edit.input_asset_ids.as_deref().unwrap_or_default();
    if asset_ids.len() > 16 {
        return Err(user_error("此任务参考图过多"));
    }
    let mut inputs = Vec::new();
    let mut len = 0usize;
    for id in asset_ids {
        let input = read_input(&gallery, id)?;
        len = len.saturating_add(input.bytes.len());
        if len > 32 * 1024 * 1024 {
            return Err(user_error("参考图总大小超过安全限制"));
        }
        inputs.push(input);
    }
    let characters = edit.characters.as_deref().unwrap_or_default();
    if !is_nai
        && (!characters.is_empty()
            || edit.seed.is_some()
            || edit.steps.is_some()
            || edit.guidance.is_some()
            || edit.sampler.is_some()
            || edit.noise_schedule.is_some())
    {
        return Err(user_error("不把 NovelAI 专属参数发送给其他模型"));
    }
    if characters.len() > 22 || characters.iter().any(|c| c.x.is_some() != c.y.is_some()) {
        return Err(user_error("角色数量或位置参数无效"));
    }
    let expected_versions = edit.input_asset_versions.as_deref().unwrap_or_default();
    if expected_versions.len() != inputs.len()
        || inputs
            .iter()
            .zip(expected_versions)
            .any(|(input, hash)| version_digest(&input.bytes) != *hash)
    {
        return Err(user_error("参考图已变化或未核对，请重新确认；没有发送"));
    }
    let inputs_evidence: Vec<_> = asset_ids
        .iter()
        .zip(expected_versions)
        .map(|(id, hash)| serde_json::json!({"id": id, "sha256": hash}))
        .collect();
    let details = serde_json::json!({
        "source":grant.map_or("gui", |(_, host)| host),
        "service":edit.provider, "channel":if config.relay.is_some() {"relay"} else {"direct"}, "input_assets":inputs_evidence,
        "width":edit.width, "height":edit.height, "aspect_ratio":edit.aspect_ratio,
        "image_size":edit.image_size,"quality":edit.quality,"output_format":edit.output_format,
        "seed":edit.seed,"steps":edit.steps,"guidance":edit.guidance,"sampler":edit.sampler,
        "noise_schedule":edit.noise_schedule,
        "characters":characters.iter().map(|c| serde_json::json!({
            "positive":c.positive,"negative":c.negative,"x":c.x,"y":c.y
        })).collect::<Vec<_>>()
    })
    .to_string();
    // Check this persisted metadata as well as the network payload; a credential
    // is not valid creative text, model parameters, or local audit data.
    if config.key.len() >= 8 && details.contains(config.key.trim_matches(' ')) {
        return Err(user_error("请勿在生成参数中包含 API Key"));
    }
    let request = ImageRequest {
        model: edit.model,
        prompt: snapshot.positive,
        negative: if is_nai {
            Some(snapshot.negative.clone())
        } else {
            edit.negative
        },
        width: edit.width,
        height: edit.height,
        aspect_ratio: edit.aspect_ratio,
        image_size: edit.image_size,
        quality: edit.quality,
        output_format: edit.output_format,
        inputs,
        novelai: is_nai.then(|| NovelAiOptions {
            seed: edit.seed,
            steps: edit.steps,
            guidance: edit.guidance,
            sampler: edit.sampler,
            noise_schedule: edit.noise_schedule,
            characters: characters
                .iter()
                .map(|c| NovelAiCharacter {
                    positive: c.positive.clone(),
                    negative: c.negative.clone(),
                    center: c.x.zip(c.y).map(|(x, y)| [x, y]),
                })
                .collect(),
        }),
    };
    image::preflight_at(config.service, &request, &config.key, config.relay.as_deref())
        .map_err(|e| user_error(&e.to_string()))?;
    let order = GenerationIntent {
        key: live_key(edit.operation_id),
        focus_revision: 0,
        prompt_version: version,
        positive: request.prompt.clone(),
        negative: snapshot.negative,
        prompt_model: if is_nai {
            PromptModel::NovelAi
        } else {
            PromptModel::Natural
        },
        model_id: request.model.clone(),
        backend: Backend::CloudApi,
        quote: config.quote,
        credit_pool: config.credit_pool,
    };
    let prior = db.queue_generation_with_details(&order, config.limit, origin, &details)?;
    let mut result = None;
    let cap = config.limit;
    if prior.phase == GenerationPhase::Queued {
        let send = |_: &GenerationIntent| {
            let at=huige_core::sync::activity::now_ms();
            let started=std::time::Instant::now();
            let received = image::generate_at(config.service, &request, &config.key, config.relay.as_deref());
            let ms=started.elapsed().as_millis() as u64;
            if let Some(root)=root && let Ok(log)=huige_core::sync::activity::Activity::open(root) {
                let msg=received.as_ref().err().map(|err|err.to_string()).unwrap_or_default();
                let _=log.record_image(&order.key.operation_id,at,ms,&msg);
            }
            let outcome = match &received {
                Err(
                    image::ImageError::TransportSetup
                    | image::ImageError::MissingCredential
                    | image::ImageError::InvalidRequest
                    | image::ImageError::UnsupportedModel,
                ) => Delivery::NotSent,
                _ => Delivery::Uncertain,
            };
            result = Some(received);
            outcome
        };
        if let Err(error) = db.dispatch_generation(
            &order.key,
            origin,
            |frozen| (frozen == &order).then_some(cap),
            send,
        ) {
            // The cancellation API only transitions a still-queued job.
            // It cannot release funds after dispatch has been claimed.
            let _ = db.cancel_generation(&order.key, origin);
            return Err(error);
        }
    }

    if let Some(Err(error)) = result {
        let phase = db.generation(&order.key)?.1.phase;
        return Ok(status(
            if phase == GenerationPhase::NotSent {
                "not_sent"
            } else {
                "awaiting_receipt"
            },
            &error.to_string(),
            None,
        ));
    }
    if let Some(Ok(reply)) = result {
        let request_id = reply.provider_request_id;
        if db
            .stage_generation_outputs(&order.key, &reply.images)
            .is_err()
        {
            return Ok(status(
                "stage_failed",
                "已收到图片，但本地暂存失败，当前没有可恢复的本地副本；没有自动重新生成",
                None,
            ));
        }
        if let Some(id) = request_id {
            db.record_generation_provider_receipt(&order.key, &id)?;
        }
    }
    publish_pending(&mut db, &order.key, &gallery, &order.model_id)
}

pub(super) async fn resume(
    this: Instance<Studio>,
    operation_id: String,
) -> Result<LiveImageResult, String> {
    let workspace = this.with(|studio| studio.workspace.clone());
    blocking(move || {
        {
            let ws = workspace
                .lock()
                .map_err(|_| "请重新打开工作区".to_owned())?;
            if ws.scratch.is_some() {
                return Err("隔离测试工作区没有真实生成回执".into());
            }
        }
        let key = live_key(operation_id);
        let gallery = Gallery::local().map_err(|_| "恢复图库失败".to_owned())?;
        let mut db = Store::local().map_err(visible_error)?;
        let (order, _) = db.generation(&key).map_err(visible_error)?;
        publish_pending(&mut db, &key, &gallery, &order.model_id).map_err(visible_error)
    })
    .await
    .map_err(|_| "恢复保存中断".to_owned())?
}

pub(super) fn pending(db: &Store) -> io::Result<Vec<String>> {
    let key = live_key(String::new());
    db.pending_generation_saves(&key.project_id, &key.session_id, 16)
        .map(|rows| rows.into_iter().map(|key| key.operation_id).collect())
}

fn live_key(operation_id: String) -> GenerationKey {
    GenerationKey {
        project_id: "local-workbench".into(),
        session_id: "illustration".into(),
        operation_id,
    }
}

fn publish_pending(
    db: &mut Store,
    key: &GenerationKey,
    gallery: &Gallery,
    model: &str,
) -> io::Result<LiveImageResult> {
    let mut card = None;
    for output in db.generation_outputs(key)? {
        let item = match db.publish_generation_output(key, output.ordinal, gallery) {
            Ok(item) => item,
            Err(_) => {
                return Ok(status(
                    "save_failed",
                    "图片暂存已保留，发布失败；不要重新生成来重试保存",
                    card,
                ));
            }
        };
        if card.is_none() {
            card = Some(Card {
                asset_id: gallery.managed_id(&item).ok(),
                title: item.name,
                detail: format!("{} × {} · {}", item.width, item.height, model),
                thumbnail: shelf::thumbnail(&item.thumbnail),
            });
        }
    }
    let message = if card.is_some() {
        "原图已保存；实际费用待核对"
    } else {
        "请求已登记，结果待核对；没有自动重发"
    };
    Ok(status("awaiting_receipt", message, card))
}

fn status(phase: &str, message: &str, card: Option<Card>) -> LiveImageResult {
    LiveImageResult {
        phase: phase.into(),
        message: message.into(),
        card,
    }
}
