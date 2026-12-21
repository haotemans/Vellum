//! Official NovelAI single-image text-to-image wire contract. Relay profiles
//! in Core have different terms, schemas and credentials: never fall back to one.
use crate::image::{ImageError, ImageRequest, WireRequest, WireResponse};
use base64::{Engine, engine::general_purpose::STANDARD};
use huige_core::novelai_compat::{
    GenerationPlan, NovelAiEffort, NovelAiGateway, NovelAiModel, NovelAiOperation,
    resolve_model_id, validate_plan,
};
use serde_json::{Value, json};

const GATEWAY: NovelAiGateway = NovelAiGateway::Official;
const OP: NovelAiOperation = NovelAiOperation::TextToImage;
const EFFORT: NovelAiEffort = NovelAiEffort::High;
const MAX_IMAGE: usize = 32 << 20;

pub(crate) fn build(req: &ImageRequest) -> Result<WireRequest, ImageError> {
    // Never reinterpret incompatible options or silently omit a reference image.
    if !req.inputs.is_empty()
        || req.aspect_ratio.is_some()
        || req.quality.is_some()
        || req.image_size.is_some()
        || req.width.is_some() != req.height.is_some()
    {
        return Err(ImageError::InvalidRequest);
    }
    let model = [
        NovelAiModel::V45Curated,
        NovelAiModel::V45Full,
        NovelAiModel::V5Curated,
        NovelAiModel::V5Full,
    ]
    .into_iter()
    .find(|&m| resolve_model_id(GATEWAY, m, EFFORT, OP) == req.model)
    .ok_or(ImageError::UnsupportedModel)?;
    let defaults = Default::default();
    let options = req.novelai.as_ref().unwrap_or(&defaults);
    let plan = GenerationPlan {
        gateway: GATEWAY,
        model,
        effort: EFFORT,
        operation: OP,
        width: req.width.unwrap_or(832),
        height: req.height.unwrap_or(1216),
        steps: options.steps.unwrap_or(28),
        n_samples: 1,
        precise_ref_count: 0,
        vibe_count: 0,
    };
    let model_id = validate_plan(&plan).map_err(|_| ImageError::InvalidRequest)?;
    let guidance = options.guidance.unwrap_or(5.0);
    let valid_text = |s: &str| s.len() <= 65_536 && !s.contains('\0');
    if !guidance.is_finite()
        || !(0.0..=30.0).contains(&guidance)
        || !valid_text(&req.prompt)
        || req.prompt.trim().is_empty()
        || !valid_text(req.negative.as_deref().unwrap_or(""))
        || options.characters.len() > if model.is_v5() { 22 } else { 6 }
    {
        return Err(ImageError::InvalidRequest);
    }
    let sampler = options.sampler.as_deref().unwrap_or("k_euler_ancestral");
    let schedule = options.noise_schedule.as_deref().unwrap_or("karras");
    let format = req.output_format.as_deref().unwrap_or("png");
    if !matches!(
        sampler,
        "k_euler"
            | "k_euler_ancestral"
            | "k_dpmpp_2m"
            | "k_dpmpp_2m_sde"
            | "k_dpmpp_2s_ancestral"
            | "k_dpmpp_sde"
            | "ddim_v3"
    ) || !matches!(
        schedule,
        "native" | "karras" | "exponential" | "polyexponential"
    ) || !matches!(format, "png" | "webp")
    {
        return Err(ImageError::InvalidRequest);
    }
    let mut positives = Vec::new();
    let mut negatives = Vec::new();
    let coords = options.characters.iter().any(|c| c.center.is_some());
    for ch in &options.characters {
        if !valid_text(&ch.positive) || ch.positive.trim().is_empty() || !valid_text(&ch.negative) {
            return Err(ImageError::InvalidRequest);
        }
        let centers = match ch.center {
            Some([x, y]) => {
                // V4.x custom positions use the centers of a 5x5 grid; V5 is continuous.
                let valid = |n: f64| {
                    (0.0..=1.0).contains(&n)
                        && (model.is_v5()
                            || [0.1, 0.3, 0.5, 0.7, 0.9]
                                .iter()
                                .any(|c| (n - c).abs() < 1e-8))
                };
                if !valid(x) || !valid(y) {
                    return Err(ImageError::InvalidRequest);
                }
                vec![json!({"x":x, "y":y})]
            }
            None => vec![],
        };
        positives.push(json!({"char_caption":ch.positive, "centers":centers}));
        negatives.push(json!({"char_caption":ch.negative, "centers":centers}));
    }
    let condition = |base: &str, characters: Vec<Value>| {
        json!({
            "caption":{"base_caption":base, "char_captions":characters},
            "use_coords":coords, "use_order":true,
        })
    };
    let negative = req.negative.as_deref().unwrap_or("");
    let mut parameters = json!({
        "params_version":3, "n_samples":1, "width":plan.width, "height":plan.height,
        "steps":plan.steps, "scale":guidance, "sampler":sampler, "noise_schedule":schedule,
        "image_format":format, "negative_prompt":negative,
        "v4_prompt":condition(&req.prompt, positives), "v4_negative_prompt":condition(negative, negatives),
    });
    if let Some(seed) = options.seed {
        parameters["seed"] = json!(seed);
    }
    Ok(WireRequest {
        url: format!("{}/ai/generate-image", GATEWAY.profile().base_url),
        body: json!({"action":"generate", "model":model_id, "input":req.prompt, "parameters":parameters}),
    })
}

/// Non-streaming native relays may return a ZIP instead of the official JSON.
/// Read exactly one bounded file into memory. Never extract paths or follow links.
pub(crate) fn parse_relay(body: &[u8]) -> Result<WireResponse, ImageError> {
    use std::io::{Cursor, Read};
    if !body.starts_with(b"PK\x03\x04") {
        return parse(body);
    }
    if body.len() > 64 << 20 {
        return Err(ImageError::TooLarge);
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(body))
        .map_err(|_| ImageError::MalformedResponse)?;
    if archive.len() != 1 {
        return Err(ImageError::MalformedResponse);
    }
    let entry = archive.by_index(0).map_err(|_| ImageError::MalformedResponse)?;
    if !entry.is_file() || entry.encrypted() || entry.enclosed_name().is_none() {
        return Err(ImageError::MalformedResponse);
    }
    let size = entry.size();
    if size > MAX_IMAGE as u64 {
        return Err(ImageError::TooLarge);
    }
    let mut image = Vec::new();
    entry.take(MAX_IMAGE as u64 + 1).read_to_end(&mut image)
        .map_err(|_| ImageError::MalformedResponse)?;
    if image.len() as u64 != size {
        return Err(ImageError::MalformedResponse);
    }
    single_image(image)
}

/// The official service negotiates a JSON result with Accept: application/json.
/// Do not unpack or follow URLs in unexpected legacy ZIP/relay/error responses.
/// Full pixel decoding, verification and publication belong to the Core.
pub(crate) fn parse(body: &[u8]) -> Result<WireResponse, ImageError> {
    if body.len() > 64 << 20 {
        return Err(ImageError::TooLarge);
    }
    let value: Value = serde_json::from_slice(body).map_err(|_| ImageError::MalformedResponse)?;
    if value.get("error").is_some_and(|error| !error.is_null()) {
        return Err(ImageError::MalformedResponse);
    }
    let images = value.get("images").ok_or(ImageError::MalformedResponse)?;
    if images.is_null() {
        return Err(ImageError::NoImage);
    }
    let images = images.as_array().ok_or(ImageError::MalformedResponse)?;
    let [item] = images.as_slice() else {
        return Err(if images.is_empty() {
            ImageError::NoImage
        } else {
            ImageError::MalformedResponse
        });
    };
    if item.get("index").and_then(Value::as_u64) != Some(0)
        || item.get("seed").and_then(Value::as_u64).is_none()
    {
        return Err(ImageError::MalformedResponse);
    }
    let raw = item
        .get("image")
        .and_then(Value::as_str)
        .ok_or(ImageError::MalformedResponse)?;
    if raw.is_empty() {
        return Err(ImageError::NoImage);
    }
    if raw.len() > MAX_IMAGE.div_ceil(3) * 4 {
        return Err(ImageError::TooLarge);
    }
    let image = STANDARD
        .decode(raw)
        .map_err(|_| ImageError::MalformedResponse)?;
    single_image(image)
}

fn single_image(image: Vec<u8>) -> Result<WireResponse, ImageError> {
    if image.len() > MAX_IMAGE {
        return Err(ImageError::TooLarge);
    }
    if !image.starts_with(b"\x89PNG\r\n\x1a\n")
        && !(image.starts_with(b"RIFF") && image.get(8..12) == Some(b"WEBP"))
    {
        return Err(ImageError::MalformedResponse);
    }
    Ok(WireResponse {
        images: vec![image],
        provider_request_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{ImageInput, NovelAiCharacter, NovelAiOptions};

    fn request() -> ImageRequest {
        ImageRequest {
            model: "nai-diffusion-4-5-full".into(),
            prompt: "1.2::artist:example::, 海边的两个人".into(),
            negative: Some("noise".into()),
            ..Default::default()
        }
    }

    #[test]
    fn uses_core_ids_one_image_and_never_rewrites_the_prompt() {
        let mut req = request();
        for model in [
            "nai-diffusion-4-5-full",
            "nai-diffusion-4-5-curated",
            "nai-diffusion-5-full",
            "nai-diffusion-5-curated",
        ] {
            req.model = model.into();
            let wire = build(&req).unwrap();
            assert_eq!(wire.url, "https://image.novelai.net/ai/generate-image");
            assert_eq!(wire.body["model"], model);
            assert_eq!(wire.body["action"], "generate");
            assert_eq!(wire.body["input"], req.prompt);
            let p = &wire.body["parameters"];
            assert_eq!(p["width"], 832);
            assert_eq!(p["height"], 1216);
            assert_eq!(p["n_samples"], 1);
            assert_eq!(p["v4_prompt"]["caption"]["base_caption"], req.prompt);
            assert_eq!(p["v4_negative_prompt"]["caption"]["base_caption"], "noise");
            assert!(p.get("seed").is_none());
        }
    }

    #[test]
    fn transmits_character_order_coordinates_and_explicit_zero_seed() {
        let mut req = request();
        req.novelai = Some(NovelAiOptions {
            seed: Some(0),
            steps: Some(37),
            guidance: Some(5.5),
            sampler: Some("k_dpmpp_2m".into()),
            noise_schedule: Some("native".into()),
            characters: vec![
                NovelAiCharacter {
                    positive: "left".into(),
                    negative: "hat".into(),
                    center: Some([0.1, 0.5]),
                },
                NovelAiCharacter {
                    positive: "right".into(),
                    negative: "".into(),
                    center: Some([0.9, 0.5]),
                },
            ],
        });
        let wire = build(&req).unwrap();
        let p = &wire.body["parameters"];
        assert_eq!(p["seed"], 0);
        assert_eq!(p["steps"], 37);
        assert_eq!(p["scale"], 5.5);
        assert_eq!(p["sampler"], "k_dpmpp_2m");
        assert_eq!(p["noise_schedule"], "native");
        assert_eq!(p["v4_prompt"]["use_coords"], true);
        assert_eq!(
            p["v4_prompt"]["caption"]["char_captions"][1]["char_caption"],
            "right"
        );
        assert_eq!(
            p["v4_negative_prompt"]["caption"]["char_captions"][0],
            json!({"char_caption":"hat","centers":[{"x":0.1,"y":0.5}]})
        );
        let o = req.novelai.as_mut().unwrap();
        o.characters[0].center = Some([0.42, 0.25]);
        assert!(matches!(build(&req), Err(ImageError::InvalidRequest)));
        req.model = "nai-diffusion-5-full".into();
        assert!(build(&req).is_ok());
    }

    #[test]
    fn offline_official_preflight_refuses_relay_keys_and_keys_written_into_prompts() {
        use crate::image::{ImageService, preflight};
        let svc = ImageService::NovelAi;
        // Synthetic strings; preflight does not perform any I/O.
        for bad in [
            "",
            "ynai-local-fixture",
            "lb_nai_local_fixture",
            "sk-local-fixture",
        ] {
            assert!(matches!(
                preflight(svc, &request(), bad),
                Err(ImageError::MissingCredential)
            ));
        }
        let local = "pst-local-fixture";
        preflight(svc, &request(), local).unwrap();
        let r = ImageRequest {
            negative: Some(format!("pasted {local}")),
            ..request()
        };
        assert!(matches!(
            preflight(svc, &r, local),
            Err(ImageError::InvalidRequest)
        ));
    }

    #[test]
    fn accepts_the_documented_character_capacity_without_truncating() {
        let character = NovelAiCharacter {
            positive: "person".into(),
            negative: String::new(),
            center: None,
        };
        for (model, limit) in [("nai-diffusion-4-5-full", 6), ("nai-diffusion-5-full", 22)] {
            let mut req = ImageRequest {
                model: model.into(),
                novelai: Some(NovelAiOptions {
                    characters: vec![character.clone(); limit],
                    ..Default::default()
                }),
                ..request()
            };
            let wire = build(&req).unwrap();
            assert_eq!(
                wire.body["parameters"]["v4_prompt"]["caption"]["char_captions"]
                    .as_array()
                    .unwrap()
                    .len(),
                limit
            );
            req.novelai
                .as_mut()
                .unwrap()
                .characters
                .push(character.clone());
            assert!(matches!(build(&req), Err(ImageError::InvalidRequest)));
        }
    }

    #[test]
    fn rejects_foreign_options_and_unknown_models_instead_of_falling_back() {
        for model in [
            "gpt-image-1.5",
            "https://example/relay",
            "nai-diffusion-5-full-medium",
            "nai-diffusion-4-5-full-inpainting",
        ] {
            assert!(matches!(
                build(&ImageRequest {
                    model: model.into(),
                    ..request()
                }),
                Err(ImageError::UnsupportedModel)
            ));
        }
        for req in [
            ImageRequest {
                inputs: vec![ImageInput {
                    mime: "image/png".into(),
                    bytes: vec![1, 2, 3],
                }],
                ..request()
            },
            ImageRequest {
                width: Some(830),
                height: Some(1216),
                ..request()
            },
            ImageRequest {
                width: Some(1024),
                ..request()
            },
            ImageRequest {
                quality: Some("high".into()),
                ..request()
            },
            ImageRequest {
                output_format: Some("jpeg".into()),
                ..request()
            },
            ImageRequest {
                aspect_ratio: Some("1:1".into()),
                ..request()
            },
            ImageRequest {
                image_size: Some("4K".into()),
                ..request()
            },
            ImageRequest {
                novelai: Some(NovelAiOptions {
                    steps: Some(51),
                    ..Default::default()
                }),
                ..request()
            },
            ImageRequest {
                novelai: Some(NovelAiOptions {
                    guidance: Some(f64::NAN),
                    ..Default::default()
                }),
                ..request()
            },
        ] {
            assert!(matches!(build(&req), Err(ImageError::InvalidRequest)));
        }
    }

    #[test]
    fn native_relay_accepts_one_stored_or_deflated_image_only() {
        use std::io::{Cursor, Write};
        use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
        let png = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z/AfAAQAAf8iCjrwAAAAAElFTkSuQmCC").unwrap();
        for method in [CompressionMethod::Stored, CompressionMethod::Deflated] {
            let pack = |names: &[&str], bytes: &[u8]| {
                let mut z = ZipWriter::new(Cursor::new(Vec::new()));
                for name in names {
                    z.start_file(*name, SimpleFileOptions::default().compression_method(method)).unwrap();
                    z.write_all(bytes).unwrap();
                }
                z.finish().unwrap().into_inner()
            };
            let good = pack(&["image_0.png"], &png);
            assert_eq!(parse_relay(&good).unwrap().images, vec![png.clone()]);
            assert!(parse(&good).is_err());
            assert!(parse_relay(&good[..good.len()/2]).is_err());
            assert!(parse_relay(&pack(&["../file.png"], &png)).is_err());
            assert!(parse_relay(&pack(&["a.png","b.png"], &png)).is_err());
            assert!(parse_relay(&pack(&["image.png"], b"not an image")).is_err());
        }
    }

    #[test]
    fn replays_documented_json_not_default_zip_and_never_follows_remote_urls() {
        // A valid PNG fixture (not vendor-generated artwork).
        let png64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z/AfAAQAAf8iCjrwAAAAAElFTkSuQmCC";
        let item = json!({"image":png64, "index":0,"seed":0});
        let ok = parse(&serde_json::to_vec(&json!({"images":[item.clone()]})).unwrap()).unwrap();
        assert_eq!(ok.images, vec![STANDARD.decode(png64).unwrap()]);
        assert!(ok.provider_request_id.is_none());
        for value in [
            json!({"images":[item.clone(),item]}),
            json!({"images":[{"index":0,"seed":2,"image":"https://other.invalid/private"}]}),
            json!({"images":[{"index":1,"seed":2,"image":png64}]}),
            json!({"images":[{"index":0,"image":png64}]}),
            json!({"images":[{"index":0,"seed":2,"image":"bm90LWFuLWltYWdl"}]}),
            json!({"error":"authorization denied"}),
            json!({"error":"failed", "images":[{"image":png64,"index":0,"seed":0}]}),
        ] {
            assert!(matches!(
                parse(&serde_json::to_vec(&value).unwrap()),
                Err(ImageError::MalformedResponse)
            ));
        }
        assert!(matches!(
            parse(br#"{"images":[]}"#),
            Err(ImageError::NoImage)
        ));
        assert!(matches!(
            parse(b"PK\x03\x04"),
            Err(ImageError::MalformedResponse)
        ));
    }
}
