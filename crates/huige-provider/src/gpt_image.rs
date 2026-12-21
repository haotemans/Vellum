//! Real JSON wire format of the official OpenAI Images API. This adapter
//! neither reads files nor owns credentials, grants, retries or persistence.
//! The gallery must fully decode the returned original before publishing it.
use crate::image::{ImageError, ImageRequest, WireRequest, WireResponse};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

const GENERATE: &str = "https://api.openai.com/v1/images/generations";
const EDIT: &str = "https://api.openai.com/v1/images/edits";
// OpenAI's limit on a single JSON image_url INCLUDING the data URI prefix.
const MAX_IMAGE_URL: usize = 20_971_520;
const MAX_RASTER_BYTES: usize = 32 * 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;

fn modern_model(model: &str) -> bool {
    matches!(
        model,
        "gpt-image-2.6-flare"
            | "gpt-image-2.6-sunburst"
            | "gpt-image-2.5-sunburst"
            | "gpt-image-2.5-sunburst-2026-09-08"
            | "gpt-image-2.5-flare"
            | "gpt-image-2.5-flare-2026-09-08"
    )
}

fn output_size(req: &ImageRequest) -> Result<String, ImageError> {
    match (req.width, req.height, req.aspect_ratio.as_deref()) {
        (None, None, None | Some("auto")) => Ok("auto".into()),
        (None, None, Some("1:1")) => Ok("1024x1024".into()),
        (None, None, Some("3:2")) => Ok("1536x1024".into()),
        (None, None, Some("2:3")) => Ok("1024x1536".into()),
        (Some(w), Some(h), None)
            if w <= 3840
                && h <= 3840
                && w % 16 == 0
                && h % 16 == 0
                && w.max(h) <= 3 * w.min(h)
                && (655_360..=8_294_400).contains(&(u64::from(w) * u64::from(h))) =>
        {
            Ok(format!("{w}x{h}"))
        }
        _ => Err(ImageError::InvalidRequest),
    }
}

// This is just a transport format check, not the authoritative full decode.
fn raster_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") && bytes.ends_with(b"\xff\xd9") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"RIFF")
        && bytes.get(8..12) == Some(b"WEBP")
        && matches!(bytes.get(12..16), Some(b"VP8 " | b"VP8L" | b"VP8X"))
    {
        Some("image/webp")
    } else {
        None
    }
}

pub(crate) fn build(req: &ImageRequest) -> Result<WireRequest, ImageError> {
    let modern = modern_model(&req.model);
    if !modern && !matches!(req.model.as_str(), "gpt-image-2" | "gpt-image-2-2026-04-21") {
        return Err(ImageError::UnsupportedModel);
    }
    if req.prompt.trim().is_empty()
        || req.prompt.contains('\0')
        || req.prompt.chars().count() > 32000
        || req.image_size.is_some()
        || req.novelai.is_some()
        || req.negative.is_some()
        || req.inputs.len() > 16
    {
        return Err(ImageError::InvalidRequest);
    }
    let quality = req.quality.as_deref().unwrap_or("auto");
    if !(matches!(quality, "auto" | "low" | "medium" | "high")
        || modern && matches!(quality, "xhigh" | "max"))
    {
        return Err(ImageError::InvalidRequest);
    }
    let format = req.output_format.as_deref().unwrap_or("png");
    if !matches!(format, "png" | "jpeg" | "webp") {
        return Err(ImageError::InvalidRequest);
    }
    let mut body = json!({
        "model": req.model, "prompt": req.prompt, "n": 1,
        "quality": quality, "size": output_size(req)?, "output_format": format,
    });
    let url = if req.inputs.is_empty() {
        GENERATE
    } else {
        let mut images = Vec::with_capacity(req.inputs.len());
        let mut total = 0_usize;
        for input in &req.inputs {
            let mime = raster_mime(&input.bytes).ok_or(ImageError::InvalidRequest)?;
            if mime != input.mime {
                return Err(ImageError::InvalidRequest);
            }
            total = total
                .checked_add(input.bytes.len())
                .ok_or(ImageError::TooLarge)?;
            let enc_len =
                base64::encoded_len(input.bytes.len(), true).ok_or(ImageError::TooLarge)?;
            let prefix = format!("data:{mime};base64,");
            if total > MAX_RASTER_BYTES || enc_len > MAX_IMAGE_URL - prefix.len() {
                return Err(ImageError::TooLarge);
            }
            let mut uri = String::with_capacity(prefix.len() + enc_len);
            uri.push_str(&prefix);
            STANDARD.encode_string(&input.bytes, &mut uri);
            images.push(json!({"image_url": uri}));
        }
        body["images"] = Value::Array(images);
        // The local project tracks the parent asset. Do not enable the
        // provider-side edit continuation feature implicitly.
        body["store"] = false.into();
        EDIT
    };
    Ok(WireRequest {
        url: url.into(),
        body,
    })
}

pub(crate) fn parse(body: &[u8]) -> Result<WireResponse, ImageError> {
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(ImageError::TooLarge);
    }
    let doc: Value = serde_json::from_slice(body).map_err(|_| ImageError::MalformedResponse)?;
    if let Some(err) = doc.get("error").filter(|v| !v.is_null()) {
        return Err(match err.get("code").and_then(Value::as_str) {
            Some("content_policy_violation" | "moderation_blocked") => ImageError::Refused,
            _ => ImageError::MalformedResponse,
        });
    }
    let items = doc
        .get("data")
        .and_then(Value::as_array)
        .ok_or(ImageError::MalformedResponse)?;
    let item = match items.as_slice() {
        [] => return Err(ImageError::NoImage),
        [item] => item,
        _ => return Err(ImageError::MalformedResponse), // every request explicitly asked for n=1
    };
    let data = item
        .get("b64_json")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or(ImageError::NoImage)?;
    if data.len() > MAX_RASTER_BYTES.div_ceil(3) * 4 {
        return Err(ImageError::TooLarge);
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| ImageError::MalformedResponse)?;
    if bytes.len() > MAX_RASTER_BYTES {
        return Err(ImageError::TooLarge);
    }
    // Never chase a URL, import a local path, or turn an empty result into a sample.
    let actual_mime = raster_mime(&bytes).ok_or(ImageError::MalformedResponse)?;
    if doc
        .get("output_format")
        .is_some_and(|v| v.as_str() != actual_mime.strip_prefix("image/"))
    {
        return Err(ImageError::MalformedResponse);
    }
    Ok(WireResponse {
        images: vec![bytes],
        provider_request_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{ImageInput, NovelAiOptions};
    // Locally encoded 1x1 RGBA PNG. This is not a service-generated image.
    const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNYduPlfwAH9gNnWU8mkQAAAABJRU5ErkJggg==";
    fn req() -> ImageRequest {
        ImageRequest {
            prompt: "海边的木船".into(),
            model: "gpt-image-2.6-flare".into(),
            ..Default::default()
        }
    }
    fn input() -> ImageInput {
        ImageInput {
            mime: "image/png".into(),
            bytes: STANDARD.decode(PIXEL).unwrap(),
        }
    }
    #[test]
    fn natural_language_uses_generation_endpoint_and_static_image_parameters() {
        let r = ImageRequest {
            width: Some(1536),
            height: Some(864),
            quality: Some("high".into()),
            output_format: Some("webp".into()),
            ..req()
        };
        let wire = build(&r).unwrap();
        assert_eq!(wire.url, GENERATE);
        assert_eq!(
            wire.body,
            json!({"model":"gpt-image-2.6-flare","prompt":"海边的木船","n":1,"quality":"high","size":"1536x864","output_format":"webp"})
        );
    }
    #[test]
    fn edit_uses_explicit_input_bytes_not_a_file_id_or_remote_url() {
        const SECOND_PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNY3ZH4HwAGCgKU5vshLwAAAABJRU5ErkJggg==";
        let r = ImageRequest {
            inputs: vec![
                input(),
                ImageInput {
                    mime: "image/png".into(),
                    bytes: STANDARD.decode(SECOND_PIXEL).unwrap(),
                },
            ],
            ..req()
        };
        let wire = build(&r).unwrap();
        assert_eq!(wire.url, EDIT);
        assert_eq!(
            wire.body["images"],
            json!([{"image_url":format!("data:image/png;base64,{PIXEL}")},{"image_url":format!("data:image/png;base64,{SECOND_PIXEL}")}])
        );
        assert_eq!(wire.body["store"], false);
        assert!(wire.body.get("previous_request_id").is_none());
        assert!(wire.body.get("response_format").is_none());
        assert!(wire.body.get("input_fidelity").is_none());
    }
    #[test]
    fn no_text_endpoint_or_foreign_params_and_no_guessed_capabilities() {
        for invalid in [
            ImageRequest {
                image_size: Some("2K".into()),
                ..req()
            },
            ImageRequest {
                model: "gpt".into(),
                ..req()
            },
            ImageRequest {
                negative: Some("a negative".into()),
                ..req()
            },
            ImageRequest {
                novelai: Some(NovelAiOptions::default()),
                ..req()
            },
            ImageRequest {
                quality: Some("hd".into()),
                ..req()
            },
            ImageRequest {
                model: "gpt-image-2".into(),
                quality: Some("max".into()),
                ..req()
            },
            ImageRequest {
                output_format: Some("svg".into()),
                ..req()
            },
            ImageRequest {
                width: Some(1024),
                ..req()
            },
            ImageRequest {
                width: Some(3840),
                height: Some(3840),
                ..req()
            },
            ImageRequest {
                width: Some(3840),
                height: Some(640),
                ..req()
            },
            ImageRequest {
                width: Some(2000),
                height: Some(1000),
                ..req()
            },
            ImageRequest {
                width: Some(1024),
                height: Some(1024),
                aspect_ratio: Some("3:2".into()),
                ..req()
            },
            ImageRequest {
                inputs: vec![ImageInput {
                    mime: "image/jpeg".into(),
                    ..input()
                }],
                ..req()
            },
            ImageRequest {
                inputs: vec![input(); 17],
                ..req()
            },
        ] {
            assert!(build(&invalid).is_err());
        }
        assert_eq!(
            build(&ImageRequest {
                aspect_ratio: Some("2:3".into()),
                ..req()
            })
            .unwrap()
            .body["size"],
            "1024x1536"
        );
    }
    #[test]
    fn parse_one_original_without_following_links_or_fabricating_outputs() {
        let response = |v: Value| parse(&serde_json::to_vec(&v).unwrap());
        let valid =
            response(json!({"data":[{"b64_json":PIXEL}],"usage":{"total_tokens":28}})).unwrap();
        assert_eq!(valid.images, vec![input().bytes]);
        assert_eq!(valid.provider_request_id, None);
        for (body, expected) in [
            (
                json!({"data":[{"b64_json":PIXEL}],"output_format":"jpeg"}),
                ImageError::MalformedResponse,
            ),
            (json!({"data":[]}), ImageError::NoImage),
            (
                json!({"data":[{"url":"https://example.com/private.png"}]}),
                ImageError::NoImage,
            ),
            (
                json!({"data":[{"b64_json":"not base64"}]}),
                ImageError::MalformedResponse,
            ),
            (
                json!({"data":[{"b64_json":"YWJj"}]}),
                ImageError::MalformedResponse,
            ),
            (
                json!({"data":[{"b64_json":PIXEL},{"b64_json":PIXEL}]}),
                ImageError::MalformedResponse,
            ),
            (
                json!({"error":{"code":"content_policy_violation"},"data":[{"b64_json":PIXEL}]}),
                ImageError::Refused,
            ),
        ] {
            assert_eq!(response(body).err(), Some(expected));
        }
    }
}
