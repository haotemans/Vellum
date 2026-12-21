//! Google's native generateContent image dialect. Only the common transport sees credentials.
//! This adapter never dereferences a URL, replays a previous conversation, or switches models.
use crate::image::{ImageError, ImageRequest, WireRequest, WireResponse};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

const NANO3: &str = "gemini-nano-banana-3";
const FLASH: &str = "gemini-3.1-flash-image";
const LEGACY: &str = "gemini-2.5-flash-image";
// Local resource budgets, not advertised provider limits. Inline requests expand in base64.
const MAX_INLINE_REQUEST: usize = 20_000_000;
const MAX_RESPONSE: usize = 48 << 20;
const MAX_IMAGE_BYTES: usize = 32 << 20;
const MAX_OUTPUTS: usize = 16;

fn signature_matches(mime: &str, bytes: &[u8]) -> bool {
    match mime {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    }
}

pub(crate) fn build(req: &ImageRequest) -> Result<WireRequest, ImageError> {
    let max_inputs = match req.model.as_str() {
        FLASH | NANO3 => 14,
        LEGACY => 3,
        _ => return Err(ImageError::UnsupportedModel),
    };
    if req.prompt.trim().is_empty()
        || req.inputs.len() > max_inputs
        || req.width.is_some()
        || req.height.is_some()
        || req.negative.is_some()
        || req.novelai.is_some()
        || req.output_format.is_some()
        || req.quality.is_some()
    {
        return Err(ImageError::InvalidRequest);
    }

    let mut config = json!({"responseModalities":["TEXT","IMAGE"]});
    if let Some(ratio) = req.aspect_ratio.as_deref() {
        let common = matches!(
            ratio,
            "1:1" | "2:3" | "3:2" | "3:4" | "4:3" | "4:5" | "5:4" | "9:16" | "16:9" | "21:9"
        );
        if !(common || req.model != LEGACY && matches!(ratio, "1:4" | "4:1" | "1:8" | "8:1")) {
            return Err(ImageError::InvalidRequest);
        }
        config["imageConfig"]["aspectRatio"] = json!(ratio);
    }
    if let Some(size) = req.image_size.as_deref() {
        // Do not silently round arbitrary pixel dimensions or reuse OpenAI quality values.
        if req.model == LEGACY || !matches!(size, "1K" | "2K" | "4K") {
            return Err(ImageError::InvalidRequest);
        }
        config["imageConfig"]["imageSize"] = json!(size);
    }
    // Account for every encoded byte *before* allocating base64 strings. JSON escaping
    // can expand a text byte to six ASCII bytes; reserve enough for field names as well.
    let mut encoded_budget = req.prompt.len().saturating_mul(6).saturating_add(4096);
    for input in &req.inputs {
        if !signature_matches(&input.mime, &input.bytes) {
            return Err(ImageError::InvalidRequest);
        }
        encoded_budget =
            encoded_budget.saturating_add(input.bytes.len().div_ceil(3).saturating_mul(4));
    }
    if encoded_budget > MAX_INLINE_REQUEST {
        return Err(ImageError::TooLarge);
    }
    let mut parts = vec![json!({"text":req.prompt})];
    for input in &req.inputs {
        parts.push(
            json!({"inlineData":{"mimeType":input.mime, "data":STANDARD.encode(&input.bytes)}}),
        );
    }
    Ok(WireRequest {
        url: format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            req.model
        ),
        body: json!({"contents":[{"role":"user","parts":parts}],"generationConfig":config}),
    })
}

pub(crate) fn parse(body: &[u8]) -> Result<WireResponse, ImageError> {
    if body.len() > MAX_RESPONSE {
        return Err(ImageError::TooLarge);
    }
    let reply: Value = serde_json::from_slice(body).map_err(|_| ImageError::MalformedResponse)?;
    if reply
        .pointer("/promptFeedback/blockReason")
        .is_some_and(|r| r != "BLOCK_REASON_UNSPECIFIED")
    {
        return Err(ImageError::Refused);
    }
    let candidates = reply
        .get("candidates")
        .and_then(Value::as_array)
        .ok_or(ImageError::MalformedResponse)?;
    // No candidateCount on the request: expect exactly one completion. A completion
    // may have multiple image parts; these have stable, ordered output indices.
    let candidate = match candidates.as_slice() {
        [] => return Err(ImageError::NoImage),
        [only] => only,
        _ => return Err(ImageError::MalformedResponse),
    };
    match candidate.get("finishReason").and_then(Value::as_str) {
        Some("STOP") => (),
        Some("NO_IMAGE") | Some("IMAGE_OTHER") => return Err(ImageError::NoImage),
        Some(
            "SAFETY"
            | "IMAGE_SAFETY"
            | "RECITATION"
            | "IMAGE_RECITATION"
            | "BLOCKLIST"
            | "PROHIBITED_CONTENT"
            | "IMAGE_PROHIBITED_CONTENT"
            | "SPII"
            | "MODEL_ARMOR",
        ) => return Err(ImageError::Refused),
        // Truncated/unfinished responses must not be saved as successful images.
        _ => return Err(ImageError::MalformedResponse),
    }
    let parts = candidate
        .pointer("/content/parts")
        .and_then(Value::as_array)
        .ok_or(ImageError::MalformedResponse)?;
    let mut images = Vec::new();
    let mut bytes_total = 0usize;
    for part in parts {
        if !part.is_object() {
            return Err(ImageError::MalformedResponse);
        }
        match part.get("thought") {
            Some(Value::Bool(true)) => continue, // never publish a thinking / scratch image
            Some(Value::Bool(false)) | None => (),
            _ => return Err(ImageError::MalformedResponse),
        }
        let Some(blob) = part.get("inlineData") else {
            // Text, including text mixed with images, is never a generated image.
            // Reject references to remote bytes; they weren't approved for fetching.
            if part.get("text").is_some_and(Value::is_string) {
                continue;
            }
            return Err(ImageError::MalformedResponse);
        };
        let mime = blob
            .get("mimeType")
            .and_then(Value::as_str)
            .ok_or(ImageError::MalformedResponse)?;
        let data = blob
            .get("data")
            .and_then(Value::as_str)
            .ok_or(ImageError::MalformedResponse)?;
        if images.len() >= MAX_OUTPUTS
            || data.len() > (MAX_IMAGE_BYTES - bytes_total).div_ceil(3) * 4
        {
            return Err(ImageError::TooLarge);
        }
        let decoded = STANDARD
            .decode(data)
            .map_err(|_| ImageError::MalformedResponse)?;
        bytes_total += decoded.len();
        if bytes_total > MAX_IMAGE_BYTES {
            return Err(ImageError::TooLarge);
        }
        if !signature_matches(mime, &decoded) {
            return Err(ImageError::MalformedResponse);
        }
        images.push(decoded);
    }
    if images.is_empty() {
        return Err(ImageError::NoImage);
    }
    let provider_request_id = reply
        .get("responseId")
        .and_then(Value::as_str)
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 256
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.:+=/".contains(&b))
        })
        .map(str::to_owned);
    Ok(WireResponse {
        images,
        provider_request_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::ImageInput;

    // A complete 1×1 RGB PNG made locally, not a provider-generated example or a fallback.
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNwdHIGAAGOAMeiJ7W5AAAAAElFTkSuQmCC";
    fn png() -> ImageInput {
        ImageInput {
            mime: "image/png".into(),
            bytes: STANDARD.decode(PNG).unwrap(),
        }
    }
    fn req(model: &str) -> ImageRequest {
        ImageRequest {
            model: model.into(),
            prompt: "海边，保留远景。".into(),
            ..Default::default()
        }
    }
    fn completion(reason: &str, parts: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "responseId":"id_8365-a",
            "modelVersion":FLASH,
            "candidates":[{"index":0,"finishReason":reason,"content":{"role":"model","parts":parts}}]
        })).unwrap()
    }
    fn image_part() -> Value {
        json!({"inlineData":{"mimeType":"image/png","data":PNG}})
    }

    #[test]
    fn text_generation_uses_fixed_model_and_no_data_or_credentials_in_url() {
        for model in [FLASH, LEGACY, NANO3] {
            let request = req(model);
            let wire = build(&request).unwrap();
            assert_eq!(
                wire.url,
                format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
                )
            );
            assert_eq!(
                wire.body,
                json!({
                    "generationConfig":{"responseModalities":["TEXT","IMAGE"]},
                    "contents":[{"role":"user","parts":[{"text":request.prompt}]}]
                })
            );
        }
        for model in ["Nano Banana", "gemini-2.5-flash", "gemini/../../path", ""] {
            assert!(matches!(
                build(&req(model)),
                Err(ImageError::UnsupportedModel)
            ));
        }
    }

    #[test]
    fn edit_has_only_the_ordered_selected_refs_and_model_specific_config() {
        let a = png();
        let b = ImageInput {
            mime: "image/jpeg".into(),
            bytes: vec![255, 216, 255, 224, 255, 217],
        };
        let mut request = req(NANO3);
        request.inputs = vec![a.clone(), b.clone()];
        request.aspect_ratio = Some("1:8".into());
        request.image_size = Some("2K".into());
        let wire = build(&request).unwrap();
        let parts = wire.body["contents"][0]["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], json!({"text":request.prompt}));
        for (part, input) in parts[1..].iter().zip([a, b]) {
            assert_eq!(
                *part,
                json!({"inlineData":{"mimeType":input.mime,"data":STANDARD.encode(input.bytes)}})
            );
        }
        assert_eq!(
            wire.body["generationConfig"]["imageConfig"],
            json!({"aspectRatio":"1:8","imageSize":"2K"})
        );
        assert!(wire.body.get("previousInteractionId").is_none());
    }

    #[test]
    fn capability_limits_reject_before_transport() {
        for req in [
            ImageRequest {
                negative: Some("do not leak".into()),
                ..req(FLASH)
            },
            ImageRequest {
                width: Some(1024),
                ..req(FLASH)
            },
            ImageRequest {
                quality: Some("high".into()),
                ..req(FLASH)
            },
            ImageRequest {
                image_size: Some("2K".into()),
                ..req(LEGACY)
            },
            ImageRequest {
                aspect_ratio: Some("8:1".into()),
                ..req(LEGACY)
            },
            ImageRequest {
                aspect_ratio: Some("100:1".into()),
                ..req(FLASH)
            },
            ImageRequest {
                image_size: Some("Q95".into()),
                ..req(FLASH)
            },
            ImageRequest {
                inputs: vec![png(); 4],
                ..req(LEGACY)
            },
            ImageRequest {
                inputs: vec![png(); 15],
                ..req(FLASH)
            },
            ImageRequest {
                inputs: vec![ImageInput {
                    mime: "image/jpeg".into(),
                    bytes: png().bytes,
                }],
                ..req(FLASH)
            },
        ] {
            assert!(matches!(build(&req), Err(ImageError::InvalidRequest)));
        }
        let mut large = png();
        large.bytes.resize(15_000_000, 0);
        assert!(matches!(
            build(&ImageRequest {
                inputs: vec![large],
                ..req(FLASH)
            }),
            Err(ImageError::TooLarge)
        ));
    }

    #[test]
    fn parses_mixed_parts_in_provider_order_and_excludes_thought_images() {
        let mut hidden = image_part();
        hidden["thought"] = json!(true);
        let body = completion(
            "STOP",
            json!([hidden,{"text":"第一张"},image_part(),{"text":"第二张"},image_part()]),
        );
        let response = parse(&body).unwrap();
        assert_eq!(response.images, vec![png().bytes, png().bytes]);
        assert_eq!(response.provider_request_id.as_deref(), Some("id_8365-a"));
    }

    #[test]
    fn pure_text_no_image_and_safety_are_never_image_success() {
        let mut thought = image_part();
        thought["thought"] = json!(true);
        for (reason, parts, expected) in [
            (
                "STOP",
                json!([{"text":"No image this time"}]),
                ImageError::NoImage,
            ),
            ("STOP", json!([thought]), ImageError::NoImage),
            ("NO_IMAGE", json!([]), ImageError::NoImage),
            ("IMAGE_SAFETY", json!([image_part()]), ImageError::Refused),
            (
                "MAX_TOKENS",
                json!([image_part()]),
                ImageError::MalformedResponse,
            ),
        ] {
            assert_eq!(parse(&completion(reason, parts)).err(), Some(expected));
        }
        assert_eq!(
            parse(br#"{"promptFeedback":{"blockReason":"SAFETY"}}"#).err(),
            Some(ImageError::Refused)
        );
    }

    #[test]
    fn rejects_invalid_or_unsupported_parts_without_publishing_a_partial_set() {
        for part in [
            json!({"inlineData":{"mimeType":"image/png","data":"%%%not_base64"}}),
            json!({"inlineData":{"mimeType":"image/png","data":"dGV4dA=="}}),
            json!({"inlineData":{"mimeType":"image/jpeg","data":PNG}}),
            json!({"fileData":{"mimeType":"image/png","fileUri":"https://invalid.test/sensitive"}}),
        ] {
            assert_eq!(
                parse(&completion("STOP", json!([image_part(), part]))).err(),
                Some(ImageError::MalformedResponse)
            );
        }
        assert_eq!(
            parse(b"not JSON").err(),
            Some(ImageError::MalformedResponse)
        );
        assert_eq!(
            parse(&completion("STOP", json!(vec![image_part(); 17]))).err(),
            Some(ImageError::TooLarge)
        );
    }
}
