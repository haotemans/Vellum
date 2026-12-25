//! Local encrypted API settings storage.
//! Raw API keys never enter JS snapshots, JSON config files, logs, or error messages.
use std::{
    collections::{BTreeMap, HashMap},
    env,
    fs,
    io::{self, Error, ErrorKind},
    path::{Path, PathBuf},
};

use huige_core::model::{Cost, CostUnit};
use huige_provider::{ChatRoute, image::ImageService};
use nsh_core::prelude::*;

const CONFIG_REL: &str = "config/api_settings.json";
const SECRETS_REL: &str = "config/secrets";
const MAX_DPAPI_BYTES: u64 = 16 * 1024;
const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const STORAGE_LABEL: &str = if cfg!(windows) {
    "Windows DPAPI 本机加密"
} else {
    "仅当前会话内存"
};

#[derive(Clone, Copy)]
pub(super) struct ImageProviderMeta {
    pub(super) id: &'static str,
    pub(super) service: ImageService,
    pub(super) label: &'static str,
    pub(super) host: &'static str,
    pub(super) env_prefix: &'static str,
    pub(super) unit: CostUnit,
    pub(super) unit_label: &'static str,
    pub(super) secret_slot: &'static str,
}

const IMAGE_PROVIDERS: [ImageProviderMeta; 3] = [
    ImageProviderMeta {
        id: "novelai",
        service: ImageService::NovelAi,
        label: "NovelAI 官方",
        host: "image.novelai.net",
        env_prefix: "HUIGE_NOVELAI_IMAGE",
        unit: CostUnit::ProviderCredits,
        unit_label: "积分",
        secret_slot: "image_novelai",
    },
    ImageProviderMeta {
        id: "gpt_image",
        service: ImageService::GptImage,
        label: "OpenAI 官方 GPT Image",
        host: "api.openai.com",
        env_prefix: "HUIGE_GPT_IMAGE",
        unit: CostUnit::UsdMicros,
        unit_label: "微美元",
        secret_slot: "image_gpt_image",
    },
    ImageProviderMeta {
        id: "gemini",
        service: ImageService::Gemini,
        label: "Google 官方 Nano Banana",
        host: "generativelanguage.googleapis.com",
        env_prefix: "HUIGE_GEMINI_IMAGE",
        unit: CostUnit::UsdMicros,
        unit_label: "微美元",
        secret_slot: "image_gemini",
    },
];

const CHAT_SECRET_SLOT: &str = "chat_openai";

pub(super) fn provider_meta(provider: &str) -> io::Result<ImageProviderMeta> {
    IMAGE_PROVIDERS
        .iter()
        .copied()
        .find(|item| item.id == provider)
        .ok_or_else(|| user_error("这不是受支持的图像服务"))
}

pub(super) struct ResolvedImageConfig {
    pub(super) service: ImageService,
    pub(super) label: String,
    pub(super) relay: Option<String>,
    pub(super) key: String,
    pub(super) quote: Cost,
    pub(super) limit: Cost,
    pub(super) credit_pool: Option<String>,
}

/// Non-secret persisted JSON structure. Keys are structurally impossible to serialize here.
#[derive(Debug, Default)]
struct StoredConfig {
    confirm_generation: bool,
    image: BTreeMap<String, StoredImageConfig>,
    chat: StoredChatConfig,
}

#[derive(Debug, Default, Clone)]
struct StoredImageConfig {
    relay: Option<String>,
    account_id: Option<String>,
    max_cost: Option<u64>,
    budget: Option<u64>,
}

#[derive(Debug, Default, Clone)]
struct StoredChatConfig {
    base_url: Option<String>,
    model: Option<String>,
}

/// Public non-secret view of one official image provider configuration.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ImageApiView {
    pub base_url: String,
    pub provider: String,
    pub label: String,
    pub host: String,
    pub unit: String,
    pub configured: bool,
    pub key_configured: bool,
    pub key_source: String,
    pub account_id: String,
    pub max_cost: String,
    pub budget: String,
    pub message: String,
    pub storage_label: String,
}

/// User submission to save or update one official image provider.
#[derive(Debug, Clone, JsObject)]
pub struct ImageApiSave {
    pub base_url: Option<String>,
    pub provider: String,
    pub api_key: Option<String>,
    pub clear_key: bool,
    pub account_id: Option<String>,
    pub max_cost: String,
    pub budget: String,
}

/// Public non-secret view of the OpenAI-compatible chat model configuration.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ChatApiView {
    pub base_url: String,
    pub model: String,
    pub configured: bool,
    pub key_configured: bool,
    pub key_source: String,
    pub storage_label: String,
    pub message: String,
}

/// User submission to save or update the OpenAI-compatible chat route.
#[derive(Debug, Clone, JsObject)]
pub struct ChatApiSave {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    pub clear_key: bool,
}

/// Complete non-secret snapshot returned to the standalone Settings page.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ApiSettingsSnapshot {
    pub confirm_generation: bool,
    pub data_root: String,
    pub pending_root: String,
    pub move_message: String,
    pub image: Vec<ImageApiView>,
    pub chat: ChatApiView,
    pub storage_label: String,
}

fn user_error(msg: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, msg)
}

fn validate_key(raw: &str) -> io::Result<String> {
    let key = raw.trim_matches(' ');
    if key.is_empty() || key.len() > 2_048 || !key.bytes().all(|b| (33..=126).contains(&b)) {
        return Err(user_error("API Key 须为 1–2048 位不含空格或换行的可见 ASCII 字符"));
    }
    Ok(key.to_owned())
}

fn parse_amount(raw: &str, label: &str) -> io::Result<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(user_error(&format!("{label}须为正整数")));
    }
    let val = trimmed
        .parse::<u64>()
        .ok()
        .filter(|v| (1..=i64::MAX as u64).contains(v))
        .ok_or_else(|| user_error(&format!("{label}须为正整数")))?;
    Ok(val)
}

fn validate_account_id(raw: &str, key: Option<&str>) -> io::Result<String> {
    let id = raw.trim();
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(user_error("本地账户代号须为 1–64 位字母、数字、短横线或下划线"));
    }
    if let Some(k) = key
        && (id == k || (k.len() >= 8 && id.contains(k)))
    {
        return Err(user_error("本地账户代号不能包含 API Key"));
    }
    Ok(id.to_owned())
}

fn image_slot(meta: ImageProviderMeta, relay: Option<&str>) -> String {
    let Some(url) = relay else { return meta.secret_slot.into() };
    let digest = ring::digest::digest(&ring::digest::SHA256, format!("{}:{url}", meta.id).as_bytes());
    let hash: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("relay_{hash}")
}

fn is_allowed_slot(slot: &str) -> bool {
    if let Some(hash) = slot.strip_prefix("relay_") {
        return hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
    }
    matches!(
        slot,
        "image_novelai" | "image_gpt_image" | "image_gemini" | "chat_openai"
    )
}

fn secret_path(root: &Path, slot: &str) -> io::Result<PathBuf> {
    if !is_allowed_slot(slot) {
        return Err(user_error("无效的凭据槽位"));
    }
    Ok(root.join(SECRETS_REL).join(format!("{slot}.dpapi")))
}

fn config_path(root: &Path) -> PathBuf {
    root.join(CONFIG_REL)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::other("无法确定配置目录"))?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config"),
        std::process::id()
    ));
    fs::write(&tmp, bytes)?;
    if let Err(err) = fs::rename(&tmp, path) {
        // On Windows, fs::rename replaces existing files in modern std, but fall back cleanly if needed.
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp, path).map_err(|_| {
                let _ = fs::remove_file(&tmp);
                err
            })?;
        } else {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    static CONFIG_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SLOT_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn load_config(root: &Path) -> StoredConfig {
    #[cfg(test)]
    CONFIG_READS.set(CONFIG_READS.get() + 1);
    let path = config_path(root);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return StoredConfig::default();
    };
    if !meta.is_file() || meta.len() > MAX_CONFIG_BYTES {
        return StoredConfig::default();
    }
    let Ok(raw) = fs::read_to_string(path) else {
        return StoredConfig::default();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return StoredConfig::default();
    };
    let mut cfg = StoredConfig::default();
    cfg.confirm_generation = json.get("confirm_generation").and_then(|v|v.as_bool()).unwrap_or(false);
    if let Some(images) = json.get("image").and_then(|v| v.as_object()) {
        for meta in IMAGE_PROVIDERS {
            if let Some(entry) = images.get(meta.id).and_then(|v| v.as_object()) {
                cfg.image.insert(
                    meta.id.to_owned(),
                    StoredImageConfig {
                        relay: entry.get("relay").and_then(|v| v.as_str()).map(str::to_owned),
                        account_id: entry
                            .get("account_id")
                            .and_then(|v| v.as_str())
                            .map(str::to_owned),
                        max_cost: entry.get("max_cost").and_then(|v| v.as_u64()),
                        budget: entry.get("budget").and_then(|v| v.as_u64()),
                    },
                );
            }
        }
    }
    if let Some(chat) = json.get("chat").and_then(|v| v.as_object()) {
        cfg.chat.base_url = chat
            .get("base_url")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        cfg.chat.model = chat
            .get("model")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
    }
    cfg
}

fn save_config(root: &Path, cfg: &StoredConfig) -> io::Result<()> {
    let mut image_map = serde_json::Map::new();
    for (id, entry) in &cfg.image {
        let mut obj = serde_json::Map::new();
        if let Some(url) = &entry.relay { obj.insert("relay".into(), url.clone().into()); }
        if let Some(account_id) = &entry.account_id {
            obj.insert(
                "account_id".into(),
                serde_json::Value::String(account_id.clone()),
            );
        }
        if let Some(max_cost) = entry.max_cost {
            obj.insert("max_cost".into(), serde_json::Value::from(max_cost));
        }
        if let Some(budget) = entry.budget {
            obj.insert("budget".into(), serde_json::Value::from(budget));
        }
        if !obj.is_empty() {
            image_map.insert(id.clone(), serde_json::Value::Object(obj));
        }
    }
    let mut chat_obj = serde_json::Map::new();
    if let Some(base_url) = &cfg.chat.base_url {
        chat_obj.insert(
            "base_url".into(),
            serde_json::Value::String(base_url.clone()),
        );
    }
    if let Some(model) = &cfg.chat.model {
        chat_obj.insert("model".into(), serde_json::Value::String(model.clone()));
    }
    let mut root_obj = serde_json::Map::new();
    root_obj.insert("confirm_generation".into(),cfg.confirm_generation.into());
    root_obj.insert("version".into(), serde_json::Value::from(1));
    root_obj.insert("image".into(), serde_json::Value::Object(image_map));
    root_obj.insert("chat".into(), serde_json::Value::Object(chat_obj));
    let bytes = serde_json::to_vec_pretty(&serde_json::Value::Object(root_obj))
        .map_err(|_| Error::other("配置序列化失败"))?;
    write_atomic(&config_path(root), &bytes)
}

#[cfg(windows)]
mod dpapi {
    use std::{
        ffi::c_void,
        io::{self, Error},
        ptr, slice,
    };

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
    const ENTROPY: &[u8] = b"huige-local-api-credential-v1\0";

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            data_descr: *const u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt_struct: *mut c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            data_in: *const DataBlob,
            data_descr: *mut *mut u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt_struct: *mut c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(hmem: *mut c_void) -> *mut c_void;
    }

    pub(super) fn protect(plain: &[u8]) -> io::Result<Vec<u8>> {
        let len = u32::try_from(plain.len()).map_err(|_| Error::other("密钥过长"))?;
        let entropy_len = u32::try_from(ENTROPY.len()).map_err(|_| Error::other("熵值过长"))?;
        let input = DataBlob {
            cb_data: len,
            pb_data: plain.as_ptr().cast_mut(),
        };
        let entropy = DataBlob {
            cb_data: entropy_len,
            pb_data: ENTROPY.as_ptr().cast_mut(),
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        // SAFETY: input and entropy are valid read buffers for the duration of the call.
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                &entropy,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err(Error::other("Windows DPAPI 加密失败"));
        }
        // SAFETY: Windows allocated output.pb_data with output.cb_data valid bytes.
        let cipher = unsafe { slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec();
        // SAFETY: output.pb_data must be freed with LocalFree.
        unsafe {
            LocalFree(output.pb_data.cast());
        }
        Ok(cipher)
    }

    pub(super) fn unprotect(cipher: &[u8]) -> io::Result<Vec<u8>> {
        let len = u32::try_from(cipher.len()).map_err(|_| Error::other("密文过长"))?;
        let entropy_len = u32::try_from(ENTROPY.len()).map_err(|_| Error::other("熵值过长"))?;
        let input = DataBlob {
            cb_data: len,
            pb_data: cipher.as_ptr().cast_mut(),
        };
        let entropy = DataBlob {
            cb_data: entropy_len,
            pb_data: ENTROPY.as_ptr().cast_mut(),
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        // SAFETY: input and entropy are valid read buffers for the duration of the call.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                &entropy,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err(Error::other("Windows DPAPI 解密失败"));
        }
        // SAFETY: output.pb_data has output.cb_data initialized bytes allocated by Windows.
        let raw_slice = unsafe { slice::from_raw_parts_mut(output.pb_data, output.cb_data as usize) };
        let plain = raw_slice.to_vec();
        // Wipe plaintext copy before releasing Windows heap memory.
        for byte in raw_slice.iter_mut() {
            unsafe { ptr::write_volatile(byte, 0) };
        }
        // SAFETY: output.pb_data must be freed with LocalFree.
        unsafe {
            LocalFree(output.pb_data.cast());
        }
        Ok(plain)
    }
}

fn read_secret(
    root: Option<&Path>,
    session_secrets: &HashMap<String, String>,
    slot: &str,
) -> Option<(String, &'static str)> {
    #[cfg(test)]
    SLOT_READS.set(SLOT_READS.get() + 1);
    if !is_allowed_slot(slot) {
        return None;
    }
    #[cfg(windows)]
    {
        if let Some(root) = root
            && let Ok(path) = secret_path(root, slot)
            && let Ok(meta) = fs::symlink_metadata(&path)
            && meta.is_file()
            && meta.len() > 0
            && meta.len() <= MAX_DPAPI_BYTES
            && let Ok(cipher) = fs::read(path)
            && let Ok(mut plain) = dpapi::unprotect(&cipher)
        {
            let text = String::from_utf8(std::mem::take(&mut plain)).ok();
            if let Some(key) = text.and_then(|v| validate_key(&v).ok()) {
                return Some((key, "dpapi"));
            }
        }
    }
    if let Some(key) = session_secrets
        .get(slot)
        .and_then(|v| validate_key(v).ok())
    {
        return Some((key, "session"));
    }
    let _ = root;
    None
}

fn write_secret(
    root: &Path,
    session_secrets: &mut HashMap<String, String>,
    slot: &str,
    key: &str,
) -> io::Result<&'static str> {
    if !is_allowed_slot(slot) {
        return Err(user_error("无效的凭据槽位"));
    }
    #[cfg(windows)]
    {
        let cipher = dpapi::protect(key.as_bytes())?;
        let path = secret_path(root, slot)?;
        write_atomic(&path, &cipher)?;
        session_secrets.remove(slot);
        return Ok("dpapi");
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        session_secrets.insert(slot.to_owned(), key.to_owned());
        Ok("session")
    }
}

fn delete_secret(
    root: &Path,
    session_secrets: &mut HashMap<String, String>,
    slot: &str,
) -> io::Result<()> {
    session_secrets.remove(slot);
    if !is_allowed_slot(slot) {
        return Err(user_error("无效的凭据槽位"));
    }
    let path = secret_path(root, slot)?;
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn env_var_trimmed(prefix: &str, suffix: &str) -> Option<String> {
    env::var(format!("{prefix}_{suffix}"))
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

pub(super) fn resolve_image_config(
    root: Option<&Path>,
    session_secrets: &HashMap<String, String>,
    provider: &str,
) -> io::Result<ResolvedImageConfig> {
    let meta = provider_meta(provider)?;
    let stored = root
        .map(load_config)
        .and_then(|cfg| cfg.image.get(meta.id).cloned())
        .unwrap_or_default();

    let (key, _) = image_key(meta, root, session_secrets, stored.relay.as_deref())?;
    resolve_loaded(meta, stored, key)
}

fn image_key(
    meta: ImageProviderMeta,
    root: Option<&Path>,
    session_secrets: &HashMap<String, String>,
    relay: Option<&str>,
) -> io::Result<(String, &'static str)> {
    if let Some(url) = relay {
        return read_secret(root, session_secrets, &image_slot(meta, Some(url)))
            .ok_or_else(|| user_error("请填写该中转地址的独立 API Key"));
    }
    if let Some(saved) = read_secret(root, session_secrets, meta.secret_slot) {
        return Ok(saved);
    }
    let raw = env_var_trimmed(meta.env_prefix, "KEY")
        .ok_or_else(|| user_error("未配置这个图像服务的独立 API Key"))?;
    Ok((validate_key(&raw)?, "env"))
}

// A snapshot uses the same inputs for status and validation. Dispatch still
// resolves fresh settings and never reuses credentials from a previous read.
fn resolve_loaded(
    meta: ImageProviderMeta,
    stored: StoredImageConfig,
    key: String,
) -> io::Result<ResolvedImageConfig> {
    let max_cost = match stored.max_cost {
        Some(v) if (1..=i64::MAX as u64).contains(&v) => v,
        _ => env_var_trimmed(meta.env_prefix, "MAX_COST")
            .ok_or_else(|| user_error("请先配置已核实的单次费用上限及总预算"))
            .and_then(|raw| parse_amount(&raw, "单次费用上限"))?,
    };
    let budget = match stored.budget {
        Some(v) if (1..=i64::MAX as u64).contains(&v) => v,
        _ => env_var_trimmed(meta.env_prefix, "BUDGET")
            .ok_or_else(|| user_error("请先配置已核实的单次费用上限及总预算"))
            .and_then(|raw| parse_amount(&raw, "总预算"))?,
    };
    if max_cost > budget {
        return Err(user_error("单次费用上限超过总预算"));
    }

    let credit_pool = if meta.unit == CostUnit::ProviderCredits {
        let raw_id = stored
            .account_id
            .or_else(|| env_var_trimmed(meta.env_prefix, "ACCOUNT"))
            .ok_or_else(|| user_error("请为 NovelAI 账户设置独立的本地预算标识，不要填凭据"))?;
        Some(validate_account_id(&raw_id, Some(&key))?)
    } else {
        None
    };

    Ok(ResolvedImageConfig {
        service: meta.service,
        label: route_label(meta, stored.relay.as_deref()),
        relay: stored.relay,
        key,
        quote: Cost {
            unit: meta.unit,
            amount: max_cost,
        },
        limit: Cost {
            unit: meta.unit,
            amount: budget,
        },
        credit_pool,
    })
}

fn route_label(meta: ImageProviderMeta, relay: Option<&str>) -> String {
    relay.map(|url| format!("{} 中转 · {url}", meta.id)).unwrap_or_else(|| meta.label.into())
}

fn build_image_view(
    meta: ImageProviderMeta,
    stored: Option<&StoredImageConfig>,
    root: Option<&Path>,
    session_secrets: &HashMap<String, String>,
) -> ImageApiView {
    let relay = stored.and_then(|s| s.relay.as_deref());
    let key = image_key(meta, root, session_secrets, relay);
    let key_configured = key.is_ok();
    let key_source = key.as_ref().map(|(_, source)| *source).unwrap_or("none");

    let account_id = stored
        .and_then(|s| s.account_id.clone())
        .or_else(|| env_var_trimmed(meta.env_prefix, "ACCOUNT"))
        .unwrap_or_default();
    let max_cost = stored
        .and_then(|s| s.max_cost.map(|v| v.to_string()))
        .or_else(|| env_var_trimmed(meta.env_prefix, "MAX_COST"))
        .unwrap_or_default();
    let budget = stored
        .and_then(|s| s.budget.map(|v| v.to_string()))
        .or_else(|| env_var_trimmed(meta.env_prefix, "BUDGET"))
        .unwrap_or_default();

    let resolved =
        key.and_then(|(key, _)| resolve_loaded(meta, stored.cloned().unwrap_or_default(), key));
    let (configured, message) = match resolved {
        Ok(cfg) => (
            true,
            format!(
                "按配置上限预留 {} {}；实际费用以服务回执为准",
                cfg.quote.amount,
                if cfg.quote.unit == CostUnit::UsdMicros {
                    "美元百万分之一"
                } else {
                    "积分"
                }
            ),
        ),
        Err(err) => (false, err.to_string()),
    };

    ImageApiView {
        provider: meta.id.to_owned(),
        base_url: relay.unwrap_or_default().to_owned(),
        label: route_label(meta, relay),
        host: meta.host.to_owned(),
        unit: meta.unit_label.to_owned(),
        configured,
        key_configured,
        key_source: key_source.to_owned(),
        account_id,
        max_cost,
        budget,
        message,
        storage_label: STORAGE_LABEL.to_owned(),
    }
}

fn build_chat_view(
    stored: &StoredChatConfig,
    root: Option<&Path>,
    session_secrets: &HashMap<String, String>,
) -> ChatApiView {
    let base_url = stored.base_url.clone().unwrap_or_default();
    let model = stored.model.clone().unwrap_or_default();
    let saved_key = read_secret(root, session_secrets, CHAT_SECRET_SLOT);
    let (key_configured, key_source) = match saved_key {
        Some((_, src)) => (true, src),
        None => (false, "none"),
    };
    let (configured, message) = if base_url.is_empty() || model.is_empty() {
        (false, "填写 HTTPS 接口地址、对话模型 ID 与 API Key 后保存".to_owned())
    } else if !key_configured {
        (false, "已保存对话地址与模型，尚未保存 API Key".to_owned())
    } else {
        match ChatRoute::new(&base_url, &model) {
            Ok(_) => (true, "对话模型路由与加密凭据已就绪（不会自动联网）".to_owned()),
            Err(err) => (false, err.to_string()),
        }
    };
    ChatApiView {
        base_url,
        model,
        configured,
        key_configured,
        key_source: key_source.to_owned(),
        storage_label: STORAGE_LABEL.to_owned(),
        message,
    }
}

pub(super) fn snapshot(
    root: &Path,
    session_secrets: &HashMap<String, String>,
) -> ApiSettingsSnapshot {
    snapshot_from_config(root, session_secrets, &load_config(root))
}

fn snapshot_from_config(
    root: &Path,
    session_secrets: &HashMap<String, String>,
    cfg: &StoredConfig,
) -> ApiSettingsSnapshot {
    let image = IMAGE_PROVIDERS
        .iter()
        .copied()
        .map(|meta| build_image_view(meta, cfg.image.get(meta.id), Some(root), session_secrets))
        .collect();
    let chat = build_chat_view(&cfg.chat, Some(root), session_secrets);
    let (pending_root,move_message) = huige_core::storage::move_status(root);
    ApiSettingsSnapshot {
        data_root: root.to_string_lossy().into_owned(),
        pending_root, move_message, confirm_generation: cfg.confirm_generation,
        image,
        chat,
        storage_label: STORAGE_LABEL.to_owned(),
    }
}

pub(super) fn set_confirmation(root:&Path, enabled:bool)->io::Result<()> {
    let mut cfg = load_config(root);
    cfg.confirm_generation = enabled;
    save_config(root,&cfg)
}

pub(super) fn save_image(
    root: &Path,
    session_secrets: &mut HashMap<String, String>,
    input: ImageApiSave,
) -> io::Result<ApiSettingsSnapshot> {
    let meta = provider_meta(&input.provider)?;
    let max_cost = parse_amount(&input.max_cost, "单次费用上限")?;
    let budget = parse_amount(&input.budget, "总预算")?;
    if max_cost > budget {
        return Err(user_error("单次费用上限超过总预算"));
    }

    let new_key = match input.api_key.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_key(raw)?),
        _ => None,
    };
    let mut cfg = load_config(root);
    let relay = input.base_url.as_deref().map(str::trim).filter(|s| !s.is_empty())
        .map(huige_provider::image::relay_base).transpose()
        .map_err(|_| user_error("请输入 HTTPS 中转根地址，不含凭据、查询参数或片段"))?;
    let slot = image_slot(meta, relay.as_deref());
    let old = cfg.image.get(meta.id).and_then(|v| v.relay.as_deref());
    if relay.is_some() && old != relay.as_deref() && new_key.is_none() {
        return Err(user_error("更换中转地址时请填写独立 API Key"));
    }
    if let (Some(url), Some(key)) = (&relay, &new_key) {
        if url.contains(key) || image_key(meta, Some(root), session_secrets, None).is_ok_and(|(v,_)| v == *key) {
            return Err(user_error("请为中转使用独立密钥，地址中不可包含密钥"));
        }
    }
    let effective_key = if input.clear_key {
        new_key.clone()
    } else {
        new_key
            .clone()
            .or_else(|| image_key(meta, Some(root), session_secrets, relay.as_deref()).ok().map(|v| v.0))
    };

    let account_id = if meta.unit == CostUnit::ProviderCredits {
        let raw = input.account_id.as_deref().unwrap_or_default();
        Some(validate_account_id(raw, effective_key.as_deref())?)
    } else {
        None
    };

    if input.clear_key && new_key.is_none() {
        delete_secret(root, session_secrets, &slot)?;
    } else if let Some(key) = new_key {
        write_secret(root, session_secrets, &slot, &key)?;
    }

    let retired = old.filter(|_| old != relay.as_deref()).map(|s| image_slot(meta, Some(s)));
    cfg.image.insert(
        meta.id.to_owned(),
        StoredImageConfig {
            relay,
            account_id,
            max_cost: Some(max_cost),
            budget: Some(budget),
        },
    );
    save_config(root, &cfg)?;
    if let Some(slot) = retired { delete_secret(root, session_secrets, &slot)?; }
    Ok(snapshot_from_config(root, session_secrets, &cfg))
}

pub(super) fn clear_image(
    root: &Path,
    session_secrets: &mut HashMap<String, String>,
    provider: &str,
) -> io::Result<ApiSettingsSnapshot> {
    let meta = provider_meta(provider)?;
    delete_secret(root, session_secrets, meta.secret_slot)?;
    let mut cfg = load_config(root);
    if let Some(url) = cfg.image.remove(meta.id).and_then(|s| s.relay) {
        delete_secret(root, session_secrets, &image_slot(meta, Some(&url)))?;
    }
    save_config(root, &cfg)?;
    Ok(snapshot_from_config(root, session_secrets, &cfg))
}

/// Resolve an explicit draft or a key scoped to the unchanged saved endpoint.
/// No budget or model is required to discover available models.
pub(super) fn probe_key(
    root: &Path, secrets: &HashMap<String,String>, provider: &str, base: &str, draft: &str,
) -> io::Result<(Option<ImageService>, String)> {
    let cfg = load_config(root);
    if provider == "chat" {
        let route = ChatRoute::new(base, "probe")?;
        let key = if !draft.is_empty() {
            validate_key(draft)?
        } else if cfg.chat.base_url.as_deref() == Some(base) {
            read_secret(Some(root), secrets, CHAT_SECRET_SLOT)
                .ok_or_else(|| user_error("请填写对话 API Key"))?.0
        } else {
            return Err(user_error("请为当前对话地址填写 API Key"));
        };
        route.bind(&key)?;
        return Ok((None, key));
    }
    let meta = provider_meta(provider)?;
    let relay = if base.is_empty() { None } else {
        Some(huige_provider::image::relay_base(base).map_err(|_| user_error("请输入有效的 HTTPS 中转地址"))?)
    };
    if meta.service == ImageService::NovelAi {
        return Ok((Some(meta.service), String::new()));
    }
    let key = if draft.is_empty() {
        if cfg.image.get(provider).and_then(|v| v.relay.as_ref()) != relay.as_ref() {
            return Err(user_error("地址已更改，请填写新地址的独立 API Key"));
        }
        image_key(meta, Some(root), secrets, relay.as_deref())?.0
    } else {
        let key = validate_key(draft)?;
        if relay.is_some() && image_key(meta, Some(root), secrets, None).is_ok_and(|(v,_)| v == key) {
            return Err(user_error("请为中转使用独立密钥"));
        }
        key
    };
    Ok((Some(meta.service), key))
}

/// Read-only status and sanitized model identifiers.
#[derive(JsObject)]
pub struct ApiProbe {
    pub message: String,
    pub models: Vec<String>,
    pub elapsed_ms: u32,
}

pub(super) fn chat_key(root: &Path, secrets: &HashMap<String,String>, base: &str, model: &str) -> io::Result<String> {
    let cfg = load_config(root).chat;
    if cfg.base_url.as_deref() != Some(base) || cfg.model.as_deref() != Some(model) {
        return Err(user_error("对话配置已更改，请重新打开设置"));
    }
    let (key, _) = read_secret(Some(root), secrets, CHAT_SECRET_SLOT).ok_or_else(|| user_error("请配置对话密钥"))?;
    ChatRoute::new(base, model)?.bind(&key)?;
    Ok(key)
}

pub(super) fn save_chat(
    root: &Path,
    session_secrets: &mut HashMap<String, String>,
    input: ChatApiSave,
) -> io::Result<ApiSettingsSnapshot> {
    let base_url = input.base_url.trim();
    let model = input.model.trim();
    let route = ChatRoute::new(base_url, model)?;

    let new_key = match input.api_key.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(validate_key(raw)?),
        _ => None,
    };
    if let Some(key) = &new_key {
        // Validate key does not leak into endpoint URL or model ID.
        let _ = ChatRoute::new(base_url, model)?.bind(key)?;
    } else if !input.clear_key
        && let Some((existing_key, _)) = read_secret(Some(root), session_secrets, CHAT_SECRET_SLOT)
    {
        if load_config(root).chat.base_url.as_deref() != Some(base_url) {
            return Err(user_error("更换对话地址请重新输入密钥"));
        }
        let _ = route.bind(&existing_key)?;
    }

    if input.clear_key && new_key.is_none() {
        delete_secret(root, session_secrets, CHAT_SECRET_SLOT)?;
    } else if let Some(key) = new_key {
        write_secret(root, session_secrets, CHAT_SECRET_SLOT, &key)?;
    }

    let mut cfg = load_config(root);
    cfg.chat = StoredChatConfig {
        base_url: Some(base_url.to_owned()),
        model: Some(model.to_owned()),
    };
    save_config(root, &cfg)?;
    Ok(snapshot_from_config(root, session_secrets, &cfg))
}

pub(super) fn clear_chat(
    root: &Path,
    session_secrets: &mut HashMap<String, String>,
) -> io::Result<ApiSettingsSnapshot> {
    delete_secret(root, session_secrets, CHAT_SECRET_SLOT)?;
    let mut cfg = load_config(root);
    cfg.chat = StoredChatConfig::default();
    save_config(root, &cfg)?;
    Ok(snapshot_from_config(root, session_secrets, &cfg))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn relay_credentials_are_scoped_and_never_fall_back_to_official() {
        let dir = temp_root();
        let root = dir.path();
        let mut secrets = HashMap::new();
        let mut input = ImageApiSave {
            provider: "gpt_image".into(), base_url: None,
            api_key: Some("test-official-12345".into()), clear_key: false, account_id: None,
            max_cost: "1".into(), budget: "50".into(),
        };
        save_image(root, &mut secrets, input.clone()).unwrap();
        input.base_url = Some("https://relay.invalid/v1/".into());
        assert!(save_image(root,&mut secrets,input.clone()).is_err());
        input.api_key = None;
        assert!(save_image(root,&mut secrets,input.clone()).is_err());
        input.api_key = Some("test-relay-12345".into());
        save_image(root,&mut secrets,input.clone()).unwrap();
        let resolved = resolve_image_config(Some(root),&secrets,"gpt_image").unwrap();
        assert_eq!(resolved.relay.as_deref(),Some("https://relay.invalid/v1"));
        assert_eq!(resolved.key,"test-relay-12345");
        assert!(probe_key(root,&secrets,"gpt_image","https://else.invalid","").is_err());
        assert!(probe_key(root,&secrets,"gpt_image","https://relay.invalid/v1","test-official-12345").is_err());
        assert_eq!(probe_key(root,&secrets,"gpt_image","https://relay.invalid/v1","").unwrap().1,"test-relay-12345");
        assert_eq!(probe_key(root,&secrets,"gpt_image","https://else.invalid","draft-only").unwrap().1,"draft-only");
        assert!(probe_key(root,&secrets,"chat","https://else.invalid/v1","").is_err());
        input.api_key = None;
        input.clear_key = true;
        save_image(root,&mut secrets,input.clone()).unwrap();
        assert!(resolve_image_config(Some(root),&secrets,"gpt_image").is_err());
        input.clear_key = false;
        input.base_url = None;
        save_image(root,&mut secrets,input).unwrap();
        assert_eq!(resolve_image_config(Some(root),&secrets,"gpt_image").unwrap().key,"test-official-12345");
        assert!(!fs::read_to_string(config_path(root)).unwrap().contains("12345"));
    }

    #[test]
    fn snapshot_reads_config_and_each_slot_once() {
        let dir = temp_root();
        let mut secrets = HashMap::new();
        CONFIG_READS.set(0);
        SLOT_READS.set(0);
        let snap = snapshot(dir.path(), &secrets);
        assert_eq!(CONFIG_READS.get(), 1);
        assert_eq!(SLOT_READS.get(), snap.image.len() + 1);
        CONFIG_READS.set(0);
        let saved = save_image(
            dir.path(),
            &mut secrets,
            ImageApiSave {
                base_url: None,
                provider: "novelai".into(),
                api_key: Some("pst-synthetic-test-12345".into()),
                clear_key: false,
                account_id: Some("fixture".into()),
                max_cost: "10".into(),
                budget: "50".into(),
            },
        )
        .unwrap();
        assert_eq!(CONFIG_READS.get(), 1);
        let view = saved
            .image
            .iter()
            .find(|item| item.provider == "novelai")
            .unwrap();
        assert!(view.configured);
        assert_eq!(view.budget, "50");
    }

    #[test]
    fn saves_validates_preserves_and_clears_image_and_chat_credentials_safely() {
        let dir = temp_root();
        let root = dir.path();
        let mut secrets = HashMap::new();
        let nai_key = "pst-synthetic-secret-value-012345";
        let chat_key = "sk-synthetic-chat-secret-987654";

        // Reject invalid inputs before persisting anything.
        assert!(
            save_image(
                root,
                &mut secrets,
                ImageApiSave {
                    base_url: None,
                    provider: "novelai".into(),
                    api_key: Some(nai_key.into()),
                    clear_key: false,
                    account_id: Some("acct-1".into()),
                    max_cost: "50".into(),
                    budget: "10".into(),
                }
            )
            .is_err()
        );
        assert!(
            save_image(
                root,
                &mut secrets,
                ImageApiSave {
                    base_url: None,
                    provider: "novelai".into(),
                    api_key: Some(nai_key.into()),
                    clear_key: false,
                    account_id: Some(format!("bad-{nai_key}")),
                    max_cost: "10".into(),
                    budget: "50".into(),
                }
            )
            .is_err()
        );
        assert!(
            save_image(
                root,
                &mut secrets,
                ImageApiSave {
                    base_url: None,
                    provider: "gpt_image".into(),
                    api_key: Some("bad key with space".into()),
                    clear_key: false,
                    account_id: None,
                    max_cost: "100".into(),
                    budget: "1000".into(),
                }
            )
            .is_err()
        );
        assert!(
            save_chat(
                root,
                &mut secrets,
                ChatApiSave {
                    base_url: "http://insecure.example.com/v1".into(),
                    model: "gpt-4.1-mini".into(),
                    api_key: Some(chat_key.into()),
                    clear_key: false,
                }
            )
            .is_err()
        );
        assert!(
            save_chat(
                root,
                &mut secrets,
                ChatApiSave {
                    base_url: "https://user:pass@api.example.com/v1".into(),
                    model: "gpt-4.1-mini".into(),
                    api_key: Some(chat_key.into()),
                    clear_key: false,
                }
            )
            .is_err()
        );
        assert!(!config_path(root).exists());

        // Save NovelAI config with key.
        let snap = save_image(
            root,
            &mut secrets,
            ImageApiSave {
                base_url: None,
                provider: "novelai".into(),
                api_key: Some(nai_key.into()),
                clear_key: false,
                account_id: Some("acct-main".into()),
                max_cost: "20".into(),
                budget: "200".into(),
            },
        )
        .unwrap();
        let nai = snap.image.iter().find(|v| v.provider == "novelai").unwrap();
        assert!(nai.configured);
        assert!(nai.key_configured);
        assert_eq!(nai.account_id, "acct-main");
        assert_eq!(nai.max_cost, "20");
        assert_eq!(nai.budget, "200");
        #[cfg(windows)]
        assert_eq!(nai.key_source, "dpapi");
        #[cfg(not(windows))]
        assert_eq!(nai.key_source, "session");

        // Verify JSON config never stores plaintext key.
        let json_text = fs::read_to_string(config_path(root)).unwrap();
        assert!(!json_text.contains(nai_key));
        #[cfg(windows)]
        {
            let dpapi_bytes = fs::read(secret_path(root, "image_novelai").unwrap()).unwrap();
            assert!(!dpapi_bytes.is_empty());
            assert!(
                !dpapi_bytes
                    .windows(nai_key.len())
                    .any(|w| w == nai_key.as_bytes())
            );
        }

        // Updating budget with empty key preserves existing saved key.
        let snap2 = save_image(
            root,
            &mut secrets,
            ImageApiSave {
                base_url: None,
                provider: "novelai".into(),
                api_key: None,
                clear_key: false,
                account_id: Some("acct-main".into()),
                max_cost: "25".into(),
                budget: "500".into(),
            },
        )
        .unwrap();
        let nai2 = snap2.image.iter().find(|v| v.provider == "novelai").unwrap();
        assert!(nai2.configured);
        assert!(nai2.key_configured);
        assert_eq!(nai2.max_cost, "25");
        assert_eq!(nai2.budget, "500");
        assert_eq!(
            resolve_image_config(Some(root), &secrets, "novelai")
                .unwrap()
                .key,
            nai_key
        );

        // Save chat route and verify plaintext never hits disk.
        let chat_snap = save_chat(
            root,
            &mut secrets,
            ChatApiSave {
                base_url: "https://api.openai.com/v1".into(),
                model: "gpt-4.1-mini".into(),
                api_key: Some(chat_key.into()),
                clear_key: false,
            },
        )
        .unwrap();
        assert!(chat_snap.chat.configured);
        assert!(chat_snap.chat.key_configured);
        let json_text = fs::read_to_string(config_path(root)).unwrap();
        assert!(!json_text.contains(chat_key));

        // Clear key only, then clear entire provider.
        let after_clear_key = save_image(
            root,
            &mut secrets,
            ImageApiSave {
                base_url: None,
                provider: "novelai".into(),
                api_key: None,
                clear_key: true,
                account_id: Some("acct-main".into()),
                max_cost: "25".into(),
                budget: "500".into(),
            },
        )
        .unwrap();
        let nai3 = after_clear_key
            .image
            .iter()
            .find(|v| v.provider == "novelai")
            .unwrap();
        assert!(!nai3.key_configured);
        assert!(!secret_path(root, "image_novelai").unwrap().exists());

        let after_clear_all = clear_image(root, &mut secrets, "novelai").unwrap();
        let nai4 = after_clear_all
            .image
            .iter()
            .find(|v| v.provider == "novelai")
            .unwrap();
        assert_eq!(nai4.max_cost, "");
        assert_eq!(nai4.account_id, "");

        let after_clear_chat = clear_chat(root, &mut secrets).unwrap();
        assert!(!after_clear_chat.chat.configured);
        assert!(!after_clear_chat.chat.key_configured);
        assert_eq!(after_clear_chat.chat.base_url, "");
    }
}
