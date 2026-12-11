//! Offline prompt drafting. No generation, model calls, or automatic tag injection.
use crate::novelai_prompt::normalize_novelai_prompt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum PromptModel {
    #[serde(rename = "novelai")]
    NovelAi,
    #[serde(rename = "anima")]
    Anima,
}

impl PromptModel {
    pub fn label(self) -> &'static str {
        match self { Self::NovelAi => "NovelAI V4+", Self::Anima => "Anima" }
    }
}

/// Only the prompt-writing call should use this, after selecting its target.
/// Keep a fresh request context on model switches; never append a second profile.
pub fn model_system_prompt(model: Option<PromptModel>) -> Option<String> {
    let common = include_str!("../prompts/image-prompt-writer.zh-CN.md");
    let selected = match model? {
        PromptModel::NovelAi => include_str!("../prompts/prompt-model-novelai.zh-CN.md"),
        PromptModel::Anima => include_str!("../prompts/prompt-model-anima.zh-CN.md"),
    };
    Some(format!("{}\n\n{}", common.trim_end(), selected.trim_end()))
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
    let sections = match model {
        PromptModel::NovelAi => [quality, artists, characters, subjects, tags],
        PromptModel::Anima => [quality, subjects, characters, artists, tags],
    };
    let mut positive = sections.into_iter().flatten()
        .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    let mut note = None;
    if !prose.is_empty() {
        match model {
            PromptModel::Anima => {
                if !positive.is_empty() { positive.push('\n'); }
                positive.push_str(&prose.join(" "));
            }
            PromptModel::NovelAi => note = Some("描述仅用于 Anima 预览；如需在 NovelAI 使用，请改填标签。"),
        }
    }
    if positive.is_empty() {
        return Err(match model {
            PromptModel::NovelAi => "请至少填写主体、角色、画师或标签；描述只用于 Anima。",
            PromptModel::Anima => "请至少填写一个正向字段。",
        }.into());
    }
    Ok(PromptPair { model, positive, negative: negative.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "), note })
}

fn token_list(model: PromptModel, text: &str) -> Result<String, String> {
    match model {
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
    };
    if name.is_empty() { return Err("请输入画师名。".into()); }
    match (model, weight.as_deref()) {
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
        assert_eq!(anima.positive, "masterpiece, 1girl, fern, (@ask \\(askzy\\):1.2), night, score_7\nPurple hair in the rain.");
        assert_eq!(anima.negative, "blurry, low quality");
        assert!(anima.note.is_none());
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
