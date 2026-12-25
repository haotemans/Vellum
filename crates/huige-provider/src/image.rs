//! One bounded, official or explicitly configured HTTPS transport shared by image adapters.
//! It does not authorize a job, retry it, or claim a provider charge.
pub mod layers;
use crate::settings::SessionKey;
use serde_json::Value;
use std::{fmt, time::Duration};
use zed_reqwest::{Url, header::HeaderValue};

const MAX_WIRE_BYTES: usize = 64 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageService {
    NovelAi,
    GptImage,
    Gemini,
}

#[derive(Clone)]
pub struct ImageInput {
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone)]
pub struct NovelAiCharacter {
    pub positive: String,
    pub negative: String,
    pub center: Option<[f64; 2]>,
}

#[derive(Clone, Default)]
pub struct NovelAiOptions {
    pub seed: Option<u32>,
    pub steps: Option<u32>,
    pub guidance: Option<f64>,
    pub sampler: Option<String>,
    pub noise_schedule: Option<String>,
    pub characters: Vec<NovelAiCharacter>,
}

#[derive(Clone, Default)]
pub struct ImageRequest {
    pub model: String,
    pub prompt: String,
    pub negative: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub aspect_ratio: Option<String>,
    pub image_size: Option<String>,
    pub quality: Option<String>,
    pub output_format: Option<String>,
    pub inputs: Vec<ImageInput>,
    pub novelai: Option<NovelAiOptions>,
}

pub(crate) struct WireRequest {
    pub url: String,
    pub body: Value,
}

pub struct WireResponse {
    pub images: Vec<Vec<u8>>,
    pub provider_request_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageError {
    InvalidRequest,
    UnsupportedModel,
    MissingCredential,
    MalformedResponse,
    NoImage,
    Refused,
    TooLarge,
    TransportSetup,
    Uncertain,
    Authentication,
    Quota,
    RateLimited,
    Http(u16),
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::InvalidRequest => "生图参数或输入不受支持",
            Self::UnsupportedModel => "此图像模型尚未通过能力检查",
            Self::MissingCredential => "请配置该图像服务的独立凭据",
            Self::MalformedResponse => "生图回复无效，未自动重试",
            Self::NoImage => "服务未返回图片，未自动重试",
            Self::Refused => "服务拒绝生成，未自动重试",
            Self::TooLarge => "生图请求或回复超出安全大小",
            Self::TransportSetup => "无法初始化生图连接",
            Self::Uncertain => "请求结果待核对，未自动重试",
            Self::Authentication => "图像服务拒绝凭据或权限",
            Self::Quota => "图像服务额度不足",
            Self::RateLimited => "图像服务限流，未自动重试",
            Self::Http(code) => return write!(f, "图像服务返回 HTTP {code}，未自动重试"),
        };
        f.write_str(text)
    }
}
impl std::error::Error for ImageError {}

fn wire(service: ImageService, request: &ImageRequest) -> Result<WireRequest, ImageError> {
    if request.prompt.trim().is_empty()
        || request.prompt.len() > 65_536
        || request.prompt.contains('\0')
        || request.inputs.len() > 16
        || request
            .inputs
            .iter()
            .try_fold(0usize, |total, input| total.checked_add(input.bytes.len()))
            .is_none_or(|n| n > MAX_OUTPUT_BYTES)
    {
        return Err(ImageError::InvalidRequest);
    }
    match service {
        ImageService::NovelAi => crate::novelai_image::build(request),
        ImageService::GptImage => crate::gpt_image::build(request),
        ImageService::Gemini => crate::gemini_image::build(request),
    }
}

fn official_endpoint(service: ImageService, text: &str) -> Result<Url, ImageError> {
    let url = Url::parse(text).map_err(|_| ImageError::InvalidRequest)?;
    let path = url.path();
    let matches = match service {
        ImageService::NovelAi => {
            url.host_str() == Some("image.novelai.net") && path == "/ai/generate-image"
        }
        ImageService::GptImage => {
            url.host_str() == Some("api.openai.com")
                && matches!(path, "/v1/images/generations" | "/v1/images/edits")
        }
        ImageService::Gemini => {
            url.host_str() == Some("generativelanguage.googleapis.com")
                && path
                    .strip_prefix("/v1beta/models/")
                    .and_then(|p| p.strip_suffix(":generateContent"))
                    .is_some_and(|model| {
                        !model.is_empty()
                            && model.bytes().all(|b| {
                                b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')
                            })
                    })
        }
    };
    if !matches
        || url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ImageError::InvalidRequest);
    }
    Ok(url)
}

fn classify_http(status: u16, body: &[u8]) -> ImageError {
    let val: Option<Value> = serde_json::from_slice(body).ok();
    let code = val
        .as_ref()
        .and_then(|v| v.pointer("/error/code"))
        .and_then(Value::as_str);
    match (status, code) {
        (401 | 403, _) => ImageError::Authentication,
        (402, _) | (429, Some("insufficient_quota" | "billing_hard_limit_reached")) => {
            ImageError::Quota
        }
        (400, Some("moderation_blocked" | "content_policy_violation")) => ImageError::Refused,
        (429, _) => ImageError::RateLimited,
        (status, _) => ImageError::Http(status),
    }
}

/// Validate the exact adapter and credentials before reserving/claiming a job.
pub fn preflight(
    service: ImageService,
    request: &ImageRequest,
    key: &str,
) -> Result<(), ImageError> {
    preflight_at(service, request, key, None)
}

/// A relay root may include a path prefix or the adapter's API version.
pub fn relay_base(raw: &str) -> Result<String, ImageError> {
    let bad = ImageError::InvalidRequest;
    if raw.len() > 1024 || !raw.starts_with("https://") || raw.starts_with("https:///")
        || raw.contains(['@', '\\', '?', '#']) || raw.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(bad);
    }
    let url = Url::parse(raw).map_err(|_| ImageError::InvalidRequest)?;
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err(bad);
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub(crate) fn destination(official: Url, relay: Option<&str>) -> Result<Url, ImageError> {
    let Some(raw) = relay else { return Ok(official) };
    let base = relay_base(raw)?;
    let path = official.path();
    let prefix = path.split('/').nth(1).ok_or(ImageError::InvalidRequest)?;
    let suffix = if Url::parse(&base).map_err(|_| ImageError::InvalidRequest)?.path().ends_with(&format!("/{prefix}")) {
        &path[prefix.len()+1..]
    } else { path };
    Url::parse(&format!("{base}{suffix}")).map_err(|_| ImageError::InvalidRequest)
}

pub fn preflight_at(service: ImageService, request: &ImageRequest, key: &str, relay: Option<&str>) -> Result<(), ImageError> {
    prepared(service, request, key, relay).map(|_| ())
}

fn prepared<'a>(
    service: ImageService,
    request: &ImageRequest,
    raw: &'a str,
    relay: Option<&str>,
) -> Result<(Url, String, SessionKey<'a>), ImageError> {
    if relay.is_none() && service == ImageService::NovelAi && !raw.trim_matches(' ').starts_with("pst-") {
        return Err(ImageError::MissingCredential);
    }
    let key = SessionKey::new(raw).map_err(|_| ImageError::MissingCredential)?;
    let request = wire(service, request)?;
    key.check_json(&request.body)
        .map_err(|_| ImageError::InvalidRequest)?;
    let url = destination(official_endpoint(service, &request.url)?, relay)?;
    if relay.is_some() {
        key.check(url.as_str()).map_err(|_| ImageError::InvalidRequest)?;
    }
    let body = request.body.to_string();
    if body.len() > MAX_WIRE_BYTES {
        return Err(ImageError::TooLarge);
    }
    Ok((url, body, key))
}

/// This is the transport only. A trusted host must freeze input and obtain
/// explicit authorization before calling it. A failure after claim never
/// authorizes a resend.
pub fn generate(
    service: ImageService,
    request: &ImageRequest,
    raw_key: &str,
) -> Result<WireResponse, ImageError> {
    generate_at(service, request, raw_key, None)
}

pub fn generate_at(service: ImageService, request: &ImageRequest, raw_key: &str, relay: Option<&str>) -> Result<WireResponse, ImageError> {
    let (url, body, key) = prepared(service, request, raw_key, relay)?;
    send(service, url, body, key, raw_key, relay, request.output_format.as_deref(), false)
}

fn send(
    service: ImageService,
    url: Url,
    body: String,
    key: SessionKey<'_>,
    raw_key: &str,
    relay: Option<&str>,
    output_format: Option<&str>,
    layers: bool,
) -> Result<WireResponse, ImageError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| ImageError::TransportSetup)?;
    runtime.block_on(async move {
        let client = zed_reqwest::Client::builder()
            .no_proxy()
            .http1_only()
            .redirect_policy(zed_reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(if layers { 360 } else { 180 }))
            .build()
            .map_err(|_| ImageError::TransportSetup)?;
        let request = client
            .post(url)
            .header("accept", "application/json")
            .header("content-type", "application/json");
        let request = if service == ImageService::Gemini {
            let mut header = HeaderValue::from_str(raw_key.trim_matches(' '))
                .map_err(|_| ImageError::MissingCredential)?;
            header.set_sensitive(true);
            request.header("x-goog-api-key", header)
        } else {
            key.authorize(request)
        };
        let request = if layers { request.header("Api-Revision","2026-05-20") } else {request};
        let mut response = request
            .body(body)
            .send()
            .await
            .map_err(|_| ImageError::Uncertain)?;
        let status = response.status();
        if !status.is_success() {
            let code = status.as_u16();
            let mut error_body = Vec::new();
            while let Ok(Some(chunk)) = response.chunk().await {
                if error_body.len().saturating_add(chunk.len()) > 8_192 {
                    break;
                }
                error_body.extend_from_slice(&chunk);
            }
            return Err(classify_http(code, &error_body));
        }
        let request_id = response
            .headers()
            .get("x-request-id")
            .and_then(|h| h.to_str().ok())
            .filter(|id| {
                id.len() <= 128
                    && key.check(id).is_ok()
                    && !id.is_empty()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
            .map(str::to_owned);
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ImageError::Uncertain)? {
            if bytes.len().saturating_add(chunk.len()) > MAX_WIRE_BYTES {
                return Err(ImageError::TooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }
        let mut result = if layers {
            layers::parse(&bytes)?
        } else if service == ImageService::NovelAi && relay.is_some() {
            crate::novelai_image::parse_relay(&bytes)?
        } else {
            parse_wire(service, &bytes)?
        };
        if service == ImageService::GptImage {
            let format = output_format.as_deref().unwrap_or("png");
            if result
                .images
                .iter()
                .any(|image| !matches_output_format(image, format))
            {
                return Err(ImageError::MalformedResponse);
            }
        }
        // Do not blindly persist arbitrary response strings supplied by a server.
        result.provider_request_id = request_id.or_else(|| {
            result.provider_request_id.take().filter(|id| {
                !id.is_empty()
                    && id.len() <= 128
                    && key.check(id).is_ok()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
        });
        Ok(result)
    })
}

fn matches_output_format(image: &[u8], format: &str) -> bool {
    match format {
        "png" => image.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpeg" => image.starts_with(&[0xff, 0xd8, 0xff]),
        "webp" => image.starts_with(b"RIFF") && image.get(8..12) == Some(&b"WEBP"[..]),
        _ => false,
    }
}

pub(super) fn parse_wire(service: ImageService, bytes: &[u8]) -> Result<WireResponse, ImageError> {
    if bytes.len() > MAX_WIRE_BYTES {
        return Err(ImageError::TooLarge);
    }
    let response = match service {
        ImageService::NovelAi => crate::novelai_image::parse(bytes),
        ImageService::GptImage => crate::gpt_image::parse(bytes),
        ImageService::Gemini => crate::gemini_image::parse(bytes),
    }?;
    if response.images.is_empty() {
        return Err(ImageError::NoImage);
    }
    if response
        .images
        .iter()
        .try_fold(0usize, |total, image| total.checked_add(image.len()))
        .is_none_or(|len| len > MAX_OUTPUT_BYTES)
    {
        return Err(ImageError::TooLarge);
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_quota_throttle_and_moderation_without_echoing_provider_text() {
        assert_eq!(
            classify_http(
                429,
                br#"{"error":{"code":"insufficient_quota","message":"private"}}"#
            ),
            ImageError::Quota
        );
        assert_eq!(classify_http(429, b""), ImageError::RateLimited);
        assert_eq!(
            classify_http(400, br#"{"error":{"code":"moderation_blocked"}}"#),
            ImageError::Refused
        );
        assert!(
            !classify_http(500, br#"{"error":{"message":"private"}}"#)
                .to_string()
                .contains("private")
        );
    }

    #[test]
    fn relay_preserves_adapter_paths_and_rejects_ambiguous_roots() {
        for path in ["/ai/generate-image","/v1/images/edits","/v1/images/generations","/v1beta/models/m:generateContent"] {
            let url = Url::parse(&format!("https://official.invalid{path}")).unwrap();
            for root in ["https://relay.invalid/p".to_owned(), format!("https://relay.invalid/p/{}/", path.split('/').nth(1).unwrap())] {
                assert_eq!(destination(url.clone(),Some(&root)).unwrap().as_str(),format!("https://relay.invalid/p{path}"));
            }
        }
        for root in ["http://relay.invalid", "https://user@relay.invalid", "https://relay.invalid?key=x","https://relay.invalid/#x"] {
            assert!(relay_base(root).is_err());
        }
    }

    #[test]
    fn service_cannot_redirect_configuration_to_an_unapproved_endpoint() {
        let urls = [
            (
                ImageService::NovelAi,
                "https://image.novelai.net/ai/generate-image",
            ),
            (
                ImageService::GptImage,
                "https://api.openai.com/v1/images/generations",
            ),
            (
                ImageService::Gemini,
                "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.1-flash-image:generateContent",
            ),
        ];
        for (service, endpoint) in urls {
            assert!(official_endpoint(service, endpoint).is_ok());
            assert!(official_endpoint(service, &format!("{endpoint}?key=secret")).is_err());
            assert!(
                official_endpoint(
                    service,
                    &endpoint.replacen("https://", "https://evil.test@", 1)
                )
                .is_err()
            );
        }
        assert!(official_endpoint(ImageService::GptImage, urls[0].1).is_err());
    }
}

#[cfg(test)]
mod flow_tests;
