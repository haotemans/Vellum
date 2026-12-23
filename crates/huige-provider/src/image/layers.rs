//! Banana 3 Interactions API. No retry or fallback to ordinary generation.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::json;

pub struct Request<'a> {
    url: Url,
    body: String,
    key: SessionKey<'a>,
    raw: &'a str,
    relay: Option<&'a str>,
}
impl Request<'_> {
    pub fn send(self) -> Result<WireResponse, ImageError> {
        send(
            ImageService::Gemini,
            self.url,
            self.body,
            self.key,
            self.raw,
            self.relay,
            None,
            true,
        )
    }
}

pub fn prepare<'a>(
    inputs: &[ImageInput],
    prompt: &str,
    ratio: &str,
    transparent: bool,
    raw: &'a str,
    relay: Option<&'a str>,
) -> Result<Request<'a>, ImageError> {
    if !(1..=14).contains(&inputs.len()) || prompt.trim().is_empty() || prompt.len() > 16000 {
        return Err(ImageError::InvalidRequest);
    }
    let key = SessionKey::new(raw).map_err(|_| ImageError::MissingCredential)?;
    let url = destination(
        Url::parse("https://generativelanguage.googleapis.com/v1beta/interactions").unwrap(),
        relay,
    )?;
    let mut parts = Vec::new();
    let mut total = 0;
    for i in inputs {
        total += i.bytes.len();
        if total > 14_800_000 {
            return Err(ImageError::TooLarge);
        }
        if !matches!(i.mime.as_str(), "image/png" | "image/jpeg" | "image/webp") {
            return Err(ImageError::InvalidRequest);
        }
        parts.push(json!({"type":"image","mime_type":i.mime,"data":STANDARD.encode(&i.bytes)}));
    }
    parts.push(json!({"type":"text","text":prompt}));
    let mut body = json!({"model":"gemini-nano-banana-3","store":false,"input":parts,
        "generation_config":{"thinking_level":"high"},
        "response_format":{"type":"image","mime_type":"image/png","aspect_ratio":ratio,"image_size":"1K"}});
    if transparent {
        body["response_format"]["background"] = json!("transparent")
    }
    key.check_json(&body)
        .map_err(|_| ImageError::InvalidRequest)?;
    key.check(url.as_str())
        .map_err(|_| ImageError::InvalidRequest)?;
    Ok(Request {
        url,
        body: body.to_string(),
        key,
        raw,
        relay,
    })
}

pub(super) fn parse(bytes: &[u8]) -> Result<WireResponse, ImageError> {
    let bad = ImageError::MalformedResponse;
    let v: Value = serde_json::from_slice(bytes).map_err(|_| bad)?;
    if v.get("status").is_some_and(|s| s != "completed") {
        return Err(ImageError::Uncertain);
    }
    let mut images = Vec::new();
    for step in v["steps"]
        .as_array()
        .ok_or(bad)?
        .iter()
        .filter(|s| s["type"] == "model_output")
    {
        for part in step["content"]
            .as_array()
            .ok_or(bad)?
            .iter()
            .filter(|b| b["type"] == "image")
        {
            if images.len() >= 6 {
                return Err(bad);
            }
            let data = STANDARD
                .decode(part["data"].as_str().ok_or(bad)?)
                .map_err(|_| bad)?;
            if data.len() > MAX_OUTPUT_BYTES || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(bad);
            }
            images.push(data);
        }
    }
    if images.is_empty() {
        return Err(ImageError::NoImage);
    }
    Ok(WireResponse {
        images,
        provider_request_id: v["id"].as_str().map(str::to_owned),
    })
}

#[test]
fn isolated_request_and_ordered_outputs() {
    let img = ImageInput {
        mime: "image/png".into(),
        bytes: vec![1, 2],
    };
    for transparent in [false, true] {
        let r = prepare(
            std::slice::from_ref(&img),
            "edit",
            "1:1",
            transparent,
            "test-only-sample-token",
            Some("https://example.invalid/base"),
        )
        .unwrap();
        assert_eq!(r.url.path(), "/base/v1beta/interactions");
        let v: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["store"], false);
        assert_eq!(
            v["response_format"]["background"] == "transparent",
            transparent
        );
    }
    let input = json!({"steps":[{"type":"user_input","content":[{"type":"image"}]},
        {"type":"model_output","content":[{"type":"image","data":"iVBORw0KGgoB"},{"type":"image","data":"iVBORw0KGgoC"}]}]});
    let imgs = parse(input.to_string().as_bytes()).unwrap().images;
    assert_eq!((imgs.len(), imgs[0][8], imgs[1][8]), (2, 1, 2));
    assert!(parse(b"{}").is_err());
}
