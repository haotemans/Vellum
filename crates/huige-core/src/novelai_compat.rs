//! Three-gateway NovelAI compatibility rules (Official, Langbai, YesNovelAI)
//! and prompt token weight round-tripping (`weight::tag::`).
//!
//! Pure offline contract with zero network calls or credential handling.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NovelAiGateway {
    /// NovelAI official API (`https://image.novelai.net`, `pst-...`).
    Official,
    /// Langbai native passthrough relay (`https://nai.langbai.cc`, `lb_nai_...`).
    Langbai,
    /// YesNovelAI `/native` strict relay (`https://nai.rinko.ai`, `ynai-...`).
    YesNovelAi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NovelAiModel {
    V5Full,
    V5Curated,
    V45Full,
    V45Curated,
}

impl NovelAiModel {
    pub const fn is_v5(self) -> bool {
        matches!(self, Self::V5Full | Self::V5Curated)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NovelAiEffort {
    High,
    Medium,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NovelAiOperation {
    TextToImage,
    ImageToImage,
    Inpaint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GatewayProfile {
    pub gateway: NovelAiGateway,
    pub display_name: &'static str,
    pub base_url: &'static str,
    pub generate_endpoint: &'static str,
    pub quote_endpoint: Option<&'static str>,
    pub token_prefix: &'static str,
    pub billing_unit: &'static str,
    pub supports_director_tools: bool,
    pub supports_upscale: bool,
    pub strict_unknown_field_rejection: bool,
}

impl NovelAiGateway {
    pub const ALL: [Self; 3] = [Self::Official, Self::Langbai, Self::YesNovelAi];

    pub const fn profile(self) -> GatewayProfile {
        match self {
            Self::Official => GatewayProfile {
                gateway: self,
                display_name: "NovelAI 官方",
                base_url: "https://image.novelai.net",
                generate_endpoint: "POST /ai/generate-image",
                quote_endpoint: None,
                token_prefix: "pst-",
                billing_unit: "Anlas",
                supports_director_tools: true,
                supports_upscale: true,
                strict_unknown_field_rejection: false,
            },
            Self::Langbai => GatewayProfile {
                gateway: self,
                display_name: "Langbai 中转",
                base_url: "https://nai.langbai.cc",
                generate_endpoint: "POST /ai/generate-image",
                quote_endpoint: Some("POST /ai/generate-image/request-price"),
                token_prefix: "lb_nai_",
                billing_unit: "点",
                supports_director_tools: true,
                supports_upscale: true,
                strict_unknown_field_rejection: false,
            },
            Self::YesNovelAi => GatewayProfile {
                gateway: self,
                display_name: "YesNovelAI",
                base_url: "https://nai.rinko.ai",
                generate_endpoint: "POST /native/ai/generate-image",
                quote_endpoint: Some("POST /ai/generate-image/quote"),
                token_prefix: "ynai-",
                billing_unit: "Gems",
                supports_director_tools: true,
                supports_upscale: true,
                strict_unknown_field_rejection: true,
            },
        }
    }
}

/// Alias fields explicitly rejected by YesNovelAI `/native` strict validation.
pub const YESNAI_NATIVE_FORBIDDEN_FIELDS: [&str; 5] = [
    "cached_vibe_count",
    "uncached_vibe_count",
    "vibe_images",
    "vibes",
    "controlnet",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationPlan {
    pub gateway: NovelAiGateway,
    pub model: NovelAiModel,
    pub effort: NovelAiEffort,
    pub operation: NovelAiOperation,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub n_samples: u32,
    pub precise_ref_count: usize,
    pub vibe_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompatError {
    DimensionsNotMultipleOf64,
    AreaExceedsLimit,
    StepsExceedLimit { max: u32 },
    SamplesExceedLimit { max: u32 },
    MixedReferenceModes,
    TooManyVibes,
    LangbaiV5VibeUnsupported,
    LangbaiInpaintVibeUnsupported,
    LangbaiV5MediumOrInpaintPreciseRefUnsupported,
    YesNaiV5StandardOnly,
    ForbiddenNativeField(&'static str),
}

impl fmt::Display for CompatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DimensionsNotMultipleOf64 => f.write_str("宽高必须为 64 的整数倍"),
            Self::AreaExceedsLimit => f.write_str("生成分辨率面积超过 3,145,728 像素上限"),
            Self::StepsExceedLimit { max } => write!(f, "当前接口与模型步数上限为 {max} 步"),
            Self::SamplesExceedLimit { max } => write!(f, "当前接口单次请求最多生成 {max} 张"),
            Self::MixedReferenceModes => f.write_str("精确参考与 Vibe Transfer 不能同时启用"),
            Self::TooManyVibes => f.write_str("Vibe Transfer 最多支持 16 张参考图"),
            Self::LangbaiV5VibeUnsupported => {
                f.write_str("Langbai 仅 V4.5 Full / Curated 支持 Vibe（V5 全系不支持）")
            }
            Self::LangbaiInpaintVibeUnsupported => f.write_str("Langbai 的局部重绘模型不支持 Vibe"),
            Self::LangbaiV5MediumOrInpaintPreciseRefUnsupported => {
                f.write_str("Langbai 的 V5 局部重绘与 V5 Medium 暂未开放精准参考")
            }
            Self::YesNaiV5StandardOnly => {
                f.write_str("YesNovelAI 的 V5 目前仅开放免费标准文生图（单张、≤28 步、无附加编辑或参考）")
            }
            Self::ForbiddenNativeField(name) => {
                write!(f, "YesNovelAI /native 严格校验拒绝别名字段 `{name}`")
            }
        }
    }
}

impl std::error::Error for CompatError {}

/// Resolves the concrete API `model` ID for the selected gateway, model, effort, and operation.
pub const fn resolve_model_id(
    gateway: NovelAiGateway,
    model: NovelAiModel,
    effort: NovelAiEffort,
    operation: NovelAiOperation,
) -> &'static str {
    let inpaint = matches!(operation, NovelAiOperation::Inpaint);
    match model {
        NovelAiModel::V5Full => {
            if matches!(gateway, NovelAiGateway::Langbai) && matches!(effort, NovelAiEffort::Medium)
            {
                if inpaint {
                    "nai-diffusion-5-full-medium-inpainting"
                } else {
                    "nai-diffusion-5-full-medium"
                }
            } else if inpaint {
                "nai-diffusion-5-full-inpainting"
            } else {
                "nai-diffusion-5-full"
            }
        }
        NovelAiModel::V5Curated => "nai-diffusion-5-curated",
        NovelAiModel::V45Full => {
            if inpaint {
                "nai-diffusion-4-5-full-inpainting"
            } else {
                "nai-diffusion-4-5-full"
            }
        }
        NovelAiModel::V45Curated => {
            if inpaint {
                "nai-diffusion-4-5-curated-inpainting"
            } else {
                "nai-diffusion-4-5-curated"
            }
        }
    }
}

/// Validates a generation plan against the documented rules of Official, Langbai, and YesNovelAI.
pub fn validate_plan(plan: &GenerationPlan) -> Result<&'static str, CompatError> {
    if plan.width == 0 || plan.height == 0 || plan.width % 64 != 0 || plan.height % 64 != 0 {
        return Err(CompatError::DimensionsNotMultipleOf64);
    }
    if u64::from(plan.width) * u64::from(plan.height) > 3_145_728 {
        return Err(CompatError::AreaExceedsLimit);
    }
    if plan.precise_ref_count > 0 && plan.vibe_count > 0 {
        return Err(CompatError::MixedReferenceModes);
    }
    if plan.vibe_count > 16 {
        return Err(CompatError::TooManyVibes);
    }

    let is_v5_medium =
        matches!(plan.model, NovelAiModel::V5Full) && matches!(plan.effort, NovelAiEffort::Medium);
    let is_inpaint = matches!(plan.operation, NovelAiOperation::Inpaint);

    match plan.gateway {
        NovelAiGateway::Official => {
            let max_steps = if is_v5_medium { 14 } else { 50 };
            if plan.steps == 0 || plan.steps > max_steps {
                return Err(CompatError::StepsExceedLimit { max: max_steps });
            }
            if plan.n_samples == 0 || plan.n_samples > 4 {
                return Err(CompatError::SamplesExceedLimit { max: 4 });
            }
        }
        NovelAiGateway::Langbai => {
            if plan.n_samples != 1 {
                return Err(CompatError::SamplesExceedLimit { max: 1 });
            }
            let max_steps = if is_v5_medium { 14 } else { 50 };
            if plan.steps == 0 || plan.steps > max_steps {
                return Err(CompatError::StepsExceedLimit { max: max_steps });
            }
            if plan.vibe_count > 0 {
                if plan.model.is_v5() {
                    return Err(CompatError::LangbaiV5VibeUnsupported);
                }
                if is_inpaint {
                    return Err(CompatError::LangbaiInpaintVibeUnsupported);
                }
            }
            if plan.precise_ref_count > 0 && plan.model.is_v5() && (is_inpaint || is_v5_medium) {
                return Err(CompatError::LangbaiV5MediumOrInpaintPreciseRefUnsupported);
            }
        }
        NovelAiGateway::YesNovelAi => {
            if plan.model.is_v5() {
                if !matches!(plan.operation, NovelAiOperation::TextToImage)
                    || plan.n_samples != 1
                    || plan.steps == 0
                    || plan.steps > 28
                    || plan.precise_ref_count > 0
                    || plan.vibe_count > 0
                {
                    return Err(CompatError::YesNaiV5StandardOnly);
                }
            } else {
                if plan.steps == 0 || plan.steps > 50 {
                    return Err(CompatError::StepsExceedLimit { max: 50 });
                }
                if plan.n_samples == 0 || plan.n_samples > 8 {
                    return Err(CompatError::SamplesExceedLimit { max: 8 });
                }
            }
        }
    }

    Ok(resolve_model_id(
        plan.gateway,
        plan.model,
        plan.effort,
        plan.operation,
    ))
}

/// Checks a parameter key list for forbidden YesNovelAI `/native` alias fields.
pub fn reject_forbidden_yesnai_fields(keys: &[&str]) -> Result<(), CompatError> {
    for &key in keys {
        for &forbidden in &YESNAI_NATIVE_FORBIDDEN_FIELDS {
            if key == forbidden {
                return Err(CompatError::ForbiddenNativeField(forbidden));
            }
        }
    }
    Ok(())
}

/// Standard-tier Langbai point estimate (single image, ≤1,048,576 px, ≤28 steps).
pub fn estimate_langbai_points(plan: &GenerationPlan) -> Option<u32> {
    if !matches!(plan.gateway, NovelAiGateway::Langbai) {
        return None;
    }
    if u64::from(plan.width) * u64::from(plan.height) > 1_048_576 || plan.steps > 28 {
        return None;
    }
    let is_v5_medium =
        matches!(plan.model, NovelAiModel::V5Full) && matches!(plan.effort, NovelAiEffort::Medium);
    let base: u32 = if is_v5_medium {
        20
    } else if plan.model.is_v5() {
        35
    } else {
        10
    };
    let ref_unit: u32 = if plan.model.is_v5() { 60 } else { 8 };
    let ref_cost = u32::try_from(plan.precise_ref_count).ok()?.checked_mul(ref_unit)?;
    let vibe_cost = u32::try_from(plan.vibe_count).ok()?.checked_mul(10)?;
    base.checked_add(ref_cost)?.checked_add(vibe_cost)
}

/// Parsed prompt token supporting NovelAI `weight::tag::` syntax.
#[derive(Clone, Debug, PartialEq)]
pub struct PromptToken {
    pub text: String,
    pub weight: f32,
}

pub fn parse_prompt_tokens(raw: &str) -> Vec<PromptToken> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|segment| {
            if let Some(rest) = segment.strip_suffix("::") {
                if let Some((w_str, body)) = rest.split_once("::") {
                    if let Ok(weight) = w_str.trim().parse::<f32>() {
                        if weight.is_finite() {
                            return PromptToken {
                                text: body.trim().to_owned(),
                                weight,
                            };
                        }
                    }
                }
            }
            PromptToken {
                text: segment.to_owned(),
                weight: 1.0,
            }
        })
        .collect()
}

pub fn format_prompt_token(token: &PromptToken) -> String {
    if (token.weight - 1.0).abs() < 0.005 {
        token.text.clone()
    } else {
        format!("{:.2}::{}::", token.weight, token.text)
    }
}

pub fn serialize_prompt_tokens(tokens: &[PromptToken]) -> String {
    tokens
        .iter()
        .map(format_prompt_token)
        .collect::<Vec<_>>()
        .join(", ")
}
