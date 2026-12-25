//! Explicit read-only diagnostics for the same HTTPS routes as generation.
use crate::{
    image::{ImageService, destination},
    invalid,
    settings::{SessionKey, api_endpoint},
};
use serde_json::Value;
use std::{collections::BTreeSet, io, time::Duration};
use zed_reqwest::{Url, header::HeaderValue};

pub struct Report {
    pub message: String,
    pub models: Vec<String>,
}

// A chat base already includes the user's API version. Image bases may omit it.
fn endpoint(service: Option<ImageService>, base: &str) -> io::Result<Url> {
    let official = match service {
        Some(ImageService::GptImage) => "https://api.openai.com/v1/models",
        Some(ImageService::Gemini) => "https://generativelanguage.googleapis.com/v1beta/models",
        Some(ImageService::NovelAi) => "https://image.novelai.net/ai/generate-image",
        None => {
            let mut url = api_endpoint(base)?;
            let path = url
                .path()
                .strip_suffix("/chat/completions")
                .ok_or_else(|| invalid("无效的对话地址"))?;
            url.set_path(&format!("{path}/models"));
            return Ok(url);
        }
    };
    destination(
        Url::parse(official).unwrap(),
        (!base.is_empty()).then_some(base),
    )
    .map_err(|_| invalid("请检查 HTTPS 中转地址"))
}

fn catalog(bytes: &[u8], google: bool, key: &SessionKey<'_>) -> io::Result<(Vec<String>, bool)> {
    let bad = || invalid("已连接，但响应不是兼容的模型列表，请检查 Base URL");
    let body: Value = serde_json::from_slice(bytes).map_err(|_| bad())?;
    let (list, field) = if google {
        ("models", "name")
    } else {
        ("data", "id")
    };
    let rows = body[list].as_array().ok_or_else(bad)?;
    let mut ids = BTreeSet::new();
    for row in rows {
        let raw = row[field].as_str().ok_or_else(bad)?;
        let id = if google {
            raw.strip_prefix("models/").unwrap_or(raw)
        } else {
            raw
        };
        if id.is_empty() || id.len() > 160 || id.chars().any(char::is_control) {
            return Err(bad());
        }
        key.check(raw)?;
        key.check(id)?;
        ids.insert(id.to_owned());
    }
    let more = ids.len() > 1000
        || body["nextPageToken"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
        || body["has_more"].as_bool() == Some(true);
    Ok((ids.into_iter().take(1000).collect(), more))
}

fn status_error(code: u16) -> io::Error {
    let note = match code {
        300..=399 => "未跟随重定向，请填写最终地址",
        401 | 403 => "请检查密钥及模型列表访问权限",
        404 | 405 => "模型目录不可用，请核对地址或咨询中转服务",
        429 => "请求受限，请稍后再试",
        _ => "服务未正常响应",
    };
    io::Error::other(format!("已连接 · HTTP {code} · {note}"))
}

/// One request only. No user content, redirects, retries or remote diagnostics in errors.
pub fn inspect(
    service: Option<ImageService>,
    base: &str,
    secret: &str,
    list: bool,
) -> io::Result<Report> {
    let mut url = endpoint(service, base)?;
    let google = service == Some(ImageService::Gemini);
    let head = service == Some(ImageService::NovelAi);
    if google {
        url.query_pairs_mut()
            .append_pair("pageSize", if list { "1000" } else { "1" });
    }
    let key = if head {
        None
    } else {
        Some(SessionKey::new(secret)?)
    };
    if let Some(k) = &key {
        k.check(url.as_str())?;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| invalid("无法启动连接"))?;
    runtime.block_on(async {
        let client = zed_reqwest::Client::builder()
            .no_proxy()
            .redirect_policy(zed_reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| invalid("无法初始化连接"))?;
        let request = match &key {
            None => client.head(url),
            Some(_) if google => {
                let mut header =
                    HeaderValue::from_str(secret).map_err(|_| invalid("密钥格式错误"))?;
                header.set_sensitive(true);
                client.get(url).header("x-goog-api-key", header)
            }
            Some(k) => k.authorize(client.get(url)),
        };
        let mut response = request.send().await.map_err(|e| {
            invalid(if e.is_timeout() {
                "连接超时，请检查网络和地址"
            } else {
                "连接失败，请检查网络、HTTPS 地址和证书"
            })
        })?;
        let code = response.status().as_u16();
        let Some(key) = key else {
            return Ok(Report {
                message: format!("服务有响应 · HTTP {code} · 仅检查网络，未验证密钥或生图权限"),
                models: vec![],
            });
        };
        if !response.status().is_success() {
            return Err(status_error(code));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| invalid("读取模型目录超时或中断"))?
        {
            if bytes.len().saturating_add(chunk.len()) > 2 * 1024 * 1024 {
                return Err(invalid("模型列表超过 2 MB"));
            }
            bytes.extend_from_slice(&chunk);
        }
        let (models, more) = catalog(&bytes, google, &key)?;
        let message = if list {
            format!(
                "已连接 · {} 个模型{}",
                models.len(),
                if more { "（部分结果）" } else { "" }
            )
        } else {
            "连接成功 · 可读取模型目录".into()
        };
        Ok(Report {
            message,
            models: if list { models } else { vec![] },
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_route_and_version() {
        assert_eq!(
            endpoint(None, "https://chat.invalid/v1/chat/completions")
                .unwrap()
                .path(),
            "/v1/models"
        );
        assert_eq!(
            endpoint(Some(ImageService::GptImage), "https://relay.invalid/p/v1/")
                .unwrap()
                .path(),
            "/p/v1/models"
        );
        assert_eq!(
            endpoint(Some(ImageService::Gemini), "https://relay.invalid/p")
                .unwrap()
                .path(),
            "/p/v1beta/models"
        );
        assert!(endpoint(None, "http://chat.invalid/v1").is_err());
        assert!(endpoint(Some(ImageService::Gemini), "https://relay.invalid/?key=a").is_err());
        assert!(status_error(401).to_string().contains("密钥"));
        assert!(status_error(404).to_string().contains("目录"));
    }
    #[test]
    fn parse_only_model_ids_and_reject_key_echo() {
        let key = SessionKey::new("synthetic-value").unwrap();
        assert_eq!(
            catalog(br#"{"data":[{"id":"a"},{"id":"a"}]}"#, false, &key).unwrap(),
            (vec!["a".to_string()], false)
        );
        assert_eq!(
            catalog(
                br#"{"models":[{"name":"models/x"}],"nextPageToken":"page"}"#,
                true,
                &key
            )
            .unwrap(),
            (vec!["x".to_string()], true)
        );
        for body in [
            "<html>",
            r#"{"error":"bad"}"#,
            r#"{"data":[{"id":"synthetic-value"}]}"#,
        ] {
            assert!(
                !catalog(body.as_bytes(), false, &key)
                    .unwrap_err()
                    .to_string()
                    .contains("synthetic-value")
            );
        }
    }
}
