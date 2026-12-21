//! Offline prompt drafting. No generation, model calls, or automatic tag injection.
use crate::novelai_prompt::normalize_novelai_prompt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum PromptModel {
    #[serde(rename = "novelai")]
    NovelAi,
    #[serde(rename = "anima")]
    Anima,
    #[serde(rename = "natural")]
    Natural,
}

impl PromptModel {
    pub fn label(self) -> &'static str {
        match self { Self::NovelAi => "NovelAI V4+", Self::Anima => "Anima", Self::Natural => "自然语言" }
    }
}

/// Only the prompt-writing call should use this, after selecting its target.
/// Keep a fresh request context on model switches; never append a second profile.
pub fn model_system_prompt(model: Option<PromptModel>) -> Option<String> {
    let selected = profile(model?);
    Some(format!("{}\n\n{}", PROMPT_COMMON.trim_end(), selected.trim_end()))
}

const PROMPT_COMMON: &str = include_str!("../prompts/image-prompt-writer.zh-CN.md");

fn profile(model: PromptModel) -> &'static str {
    match model {
        PromptModel::NovelAi => include_str!("../prompts/prompt-model-novelai.zh-CN.md"),
        PromptModel::Natural => "## 自然语言图像提示词\n保留用户主体、构图、光线、材质及修改范围；用完整自然语言，不注入画师、标签、权重或采样参数。仅写词，不生图。本次输出的 model 为 natural。",
        PromptModel::Anima => include_str!("../prompts/prompt-model-anima.zh-CN.md"),
    }
}

/// The runtime provides a tool schema; reuse writing rules but omit chat-only output instructions.
pub fn model_tool_prompt(model: Option<PromptModel>) -> Option<String> {
    let writing_rules = PROMPT_COMMON.split_once("## 输出格式").map_or(PROMPT_COMMON, |(rules,_)| rules);
    let selected = profile(model?).lines().filter(|line| !line.starts_with("本次输出的 `model`")).collect::<Vec<_>>().join("\n");
    Some(format!("{}\n\n{}", writing_rules.trim_end(), selected.trim_end()))
}


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptPair {
    pub model: PromptModel,
    pub positive: String,
    pub negative: String,
    pub note: Option<&'static str>,
}

pub const BRIEF_TEMPLATE: &str = "质量：\n主体：\n角色：\n画师：\n标签：\n描述：\n负面：";

pub fn draft_prompt(model: PromptModel, brief: &str) -> Result<PromptPair, String> {
    if brief.len() > 16_384 { return Err("草稿最多 16 KiB。".into()); }
    if model == PromptModel::Natural {
        let prompt = brief.trim();
        if prompt.is_empty() || prompt.contains('\0') { return Err("请输入有效的创作描述。".into()); }
        return Ok(PromptPair { model, positive: prompt.into(), negative: String::new(), note: None });
    }
    let mut quality = Vec::new();
    let mut subjects = Vec::new();
    let mut characters = Vec::new();
    let mut artists = Vec::new();
    let mut tags = Vec::new();
    let mut prose = Vec::new();
    let mut negative = Vec::new();
    for (n, line) in brief.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() { continue; }
        let Some((field, value)) = line.split_once([':', '：']) else {
            return Err(format!("第 {} 行缺少字段名。可先插入模板。", n + 1));
        };
        let value = value.trim();
        match field.trim() {
            "质量" => { if !value.is_empty() { quality.push(token_list(model, value)?); } }
            "主体" => { if !value.is_empty() { subjects.push(token_list(model, value)?); } }
            "角色" => { if !value.is_empty() { characters.push(token_list(model, value)?); } }
            "画师" => { if !value.is_empty() { artists.push(artist(model, value)?); } }
            "标签" => { if !value.is_empty() { tags.push(token_list(model, value)?); } }
            "描述" => { if !value.is_empty() { prose.push(value); } }
            "负面" => { if !value.is_empty() { negative.push(token_list(model, value)?); } }
            _ => return Err(format!("第 {} 行字段无法识别。使用质量、主体、角色、画师、标签、描述或负面。", n + 1)),
        }
    }
    let (positive, note) = match model {
        PromptModel::Anima if !prose.is_empty() => {
            let description = prose.join(" ");
            let comparable_description = description.to_ascii_lowercase();
            let prefix = joined(quality.into_iter().chain([artists.join(" and ")]));
            let remaining = subjects.into_iter().chain(characters).chain(tags)
                .flat_map(|group| group.split(',').map(str::trim).filter(|tag| !tag.is_empty())
                    .map(str::to_owned).collect::<Vec<_>>())
                .filter(|tag| !contains_literal_tag(&comparable_description, tag))
                .collect::<Vec<_>>();
            let note = (!remaining.is_empty()).then_some("描述原样保留；未原样出现在描述里的标签附在最后。");
            let positive = [prefix, description, joined(remaining)].into_iter()
                .filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n");
            (positive, note)
        }
        PromptModel::Natural => unreachable!("handled before tag parsing"),
        PromptModel::NovelAi => (
            joined([quality, artists, characters, subjects, tags].into_iter().flatten()),
            (!prose.is_empty()).then_some("描述仅用于 Anima 预览；如需在 NovelAI 使用，请改填标签。"),
        ),
        PromptModel::Anima => (joined([quality, subjects, characters, artists, tags].into_iter().flatten()), None),
    };
    if positive.is_empty() {
        return Err(match model {
            PromptModel::NovelAi => "请至少填写主体、角色、画师或标签；描述只用于 Anima。",
            PromptModel::Anima | PromptModel::Natural => "请至少填写一个正向字段。",
        }.into());
    }
    Ok(PromptPair { model, positive, negative: negative.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "), note })
}

fn joined(parts: impl IntoIterator<Item = String>) -> String {
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
}

fn contains_literal_tag(description: &str, tag: &str) -> bool {
    let tag = tag.to_ascii_lowercase();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    description.match_indices(tag.as_str()).any(|(start, text)| {
        !description[..start].chars().next_back().is_some_and(is_word) &&
            !description[start + text.len()..].chars().next().is_some_and(is_word)
    })
}

fn token_list(model: PromptModel, text: &str) -> Result<String, String> {
    match model {
        PromptModel::Natural => Ok(text.trim().into()),
        PromptModel::NovelAi => normalize_novelai_prompt(text).map_err(|e| e.to_string()),
        PromptModel::Anima => {
            if text.contains("::") || text.contains(['{', '}', '[', ']', ':', '：', '@']) {
                return Err("Anima 标签栏请填普通标签；画师和权重用独立的画师栏。".into());
            }
            Ok(text.split([',', '，']).map(anima_tag).filter(|tag| !tag.is_empty()).collect::<Vec<_>>().join(", "))
        }
    }
}

fn anima_tag(text: &str) -> String {
    let tag = text.trim().to_ascii_lowercase();
    if matches!(tag.strip_prefix("score_"), Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")) {
        return tag;
    }
    tag.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn artist(model: PromptModel, text: &str) -> Result<String, String> {
    let (name, weight) = text.split_once('|').map_or((text, None), |(name, weight)| (name, Some(weight)));
    let name = name.trim().strip_prefix('@').unwrap_or(name.trim());
    if name.contains([',', '，', ':', '：', '{', '}', '[', ']', '@', '|']) {
        return Err("画师栏每行只写一个名称，可加“ | 权重”。".into());
    }
    let weight = weight.map(|raw| {
        let n = raw.trim().parse::<f32>().map_err(|_| "请填写数字权重，例如 1.2。")?;
        if !n.is_finite() || !(0.1..=4.0).contains(&n) { return Err("权重范围为 0.1 到 4。"); }
        let display = format!("{n:.2}");
        Ok(display.trim_end_matches('0').trim_end_matches('.').to_owned())
    }).transpose()?;
    let name = match model {
        PromptModel::NovelAi => name.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" "),
        PromptModel::Anima => anima_tag(name),
        PromptModel::Natural => name.into(),
    };
    if name.is_empty() { return Err("请输入画师名。".into()); }
    match (model, weight.as_deref()) {
        (PromptModel::Natural, _) => Err("自然语言不使用画师权重栏。".into()),
        (PromptModel::NovelAi, None | Some("1")) => Ok(name),
        (PromptModel::NovelAi, Some(w)) => {
            let rendered = format!("{w}::{name}::");
            normalize_novelai_prompt(&rendered).map_err(|e| e.to_string())
        }
        (PromptModel::Anima, None | Some("1")) => Ok(format!("@{name}")),
        (PromptModel::Anima, Some(w)) => {
            let escaped = name.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
            Ok(format!("(@{escaped}:{w})"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_only_the_selected_profile_and_nothing_without_a_target() {
        assert!(model_system_prompt(None).is_none());
        let anima = model_system_prompt(Some(PromptModel::Anima)).unwrap();
        let nai = model_system_prompt(Some(PromptModel::NovelAi)).unwrap();
        for prompt in [&anima, &nai] {
            assert!(prompt.contains("画师串是有序的风格选择"));
            assert!(prompt.contains("角色词用来锁定身份"));
        }
        assert!(anima.contains("## Anima") && !anima.contains("## NovelAI V4"));
        assert!(nai.contains("## NovelAI V4") && !nai.contains("## Anima"));
        assert_eq!(anima, model_system_prompt(Some(PromptModel::Anima)).unwrap());
        assert!(!anima.contains("1.2::") && !nai.contains("`score_*`") && !nai.contains("`@`"));
        assert_ne!(anima, nai);
    }

    #[test]
    fn model_specific_order_artist_weights_and_prose() {
        let brief = "质量：masterpiece\n主体：1girl\n角色：fern\n画师：ask_(askzy) | 1.2\n标签：night, score_7\n描述：Purple hair in the rain.\n负面：blurry，low_quality";
        let nai = draft_prompt(PromptModel::NovelAi, brief).unwrap();
        assert_eq!(nai.positive, "masterpiece, 1.2::ask (askzy)::, fern, 1girl, night, score_7");
        assert_eq!(nai.negative, "blurry, low_quality");
        assert!(nai.note.is_some());
        let anima = draft_prompt(PromptModel::Anima, brief).unwrap();
        assert_eq!(anima.positive, "masterpiece, (@ask \\(askzy\\):1.2)\nPurple hair in the rain.\n1girl, fern, night, score_7");
        assert_eq!(anima.negative, "blurry, low quality");
        assert!(anima.note.is_some());
    }

    #[test]
    fn anima_hybrid_joins_artists_and_keeps_missing_details_without_repeating_literal_tags() {
        let prompt = draft_prompt(PromptModel::Anima,
            "质量：masterpiece\n画师：mika_pikazo\n画师：.sin\n角色：hatsune_miku\n标签：rain, bus\n描述：Hatsune Miku waits outside in the rain near a business.").unwrap();
        assert_eq!(prompt.positive, "masterpiece, @mika pikazo and @.sin\nHatsune Miku waits outside in the rain near a business.\nbus");
        let tags = draft_prompt(PromptModel::Anima, "画师：mika_pikazo\n画师：.sin\n角色：hatsune_miku").unwrap();
        assert_eq!(tags.positive, "hatsune miku, @mika pikazo, @.sin");
    }

    #[test]
    fn quality_goes_first_only_when_explicit() {
        let prompt = draft_prompt(PromptModel::NovelAi, "角色：fern\n画师：.sin\n质量：masterpiece, best quality").unwrap();
        assert_eq!(prompt.positive, "masterpiece, best quality, .sin, fern");
        let without_quality = draft_prompt(PromptModel::NovelAi, "角色：fern\n画师：.sin").unwrap();
        assert_eq!(without_quality.positive, ".sin, fern");
    }

    #[test]
    fn protects_input_from_unrecognized_fields_and_cross_model_syntax() {
        assert!(draft_prompt(PromptModel::Anima, "标签：1.5::rain::").is_err());
        assert!(draft_prompt(PromptModel::NovelAi, "未知：雨").is_err());
        assert!(draft_prompt(PromptModel::NovelAi, "描述：A girl under the rain.").is_err());
        assert_eq!(draft_prompt(PromptModel::Anima, "描述：A girl under the rain.").unwrap().positive,
            "A girl under the rain.");
        assert_eq!(draft_prompt(PromptModel::Anima, "画师：@example_artist").unwrap().positive, "@example artist");
    }
}
