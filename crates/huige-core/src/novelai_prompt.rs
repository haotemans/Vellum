use std::{fmt, ops::Range};

#[derive(Debug, PartialEq, Eq)]
pub enum PromptSyntaxError {
    UnexpectedWeightEnd(usize),
    UnclosedWeight(usize),
    UnmatchedBracket(char, usize),
    UnclosedBracket(char, usize),
}

impl fmt::Display for PromptSyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedWeightEnd(at) => write!(f, "第 {at} 个字符的 :: 前没有可结束的权重段"),
            Self::UnclosedWeight(at) => write!(f, "第 {at} 个字符的数字权重缺少明确的 :: 结束标记"),
            Self::UnmatchedBracket(ch, at) => write!(f, "第 {at} 个字符的 {ch} 缺少匹配的权重括号"),
            Self::UnclosedBracket(ch, at) => write!(f, "第 {at} 个字符的 {ch} 尚未闭合"),
        }
    }
}

impl std::error::Error for PromptSyntaxError {}

/// Normalize separators between tags without changing artist names or reassigning weights.
pub fn normalize_novelai_prompt(text: &str) -> Result<String, PromptSyntaxError> {
    scan_prompt(text, |_| {})
}

fn scan_prompt(
    text: &str,
    mut on_separator: impl FnMut(usize),
) -> Result<String, PromptSyntaxError> {
    let mut output = String::with_capacity(text.len());
    let mut brackets = Vec::new();
    let mut weight = None;
    let mut parentheses = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    let mut separator_pending = false;
    let mut chars = text.char_indices().enumerate().peekable();

    while let Some((index, (offset, ch))) = chars.next() {
        let at = index + 1;
        if escaped {
            output.push(ch);
            escaped = false;
            continue;
        }
        let plain = parentheses == 0 && !quoted;
        if plain
            && brackets.is_empty()
            && weight.is_none()
            && matches!(ch, ',' | '，' | '\n' | '\r')
        {
            on_separator(offset);
            output.truncate(output.trim_end().len());
            separator_pending = !output.is_empty();
            continue;
        }
        if separator_pending && ch.is_whitespace() {
            continue;
        }
        if separator_pending {
            output.push_str(", ");
            separator_pending = false;
        }
        if plain && ch == ':' && chars.next_if(|(_, (_, next))| *next == ':').is_some() {
            if has_weight_suffix(&output) {
                weight = Some(at);
            } else if weight.take().is_none() {
                if brackets.is_empty() {
                    return Err(PromptSyntaxError::UnexpectedWeightEnd(at));
                }
                brackets.clear();
            }
            output.push_str("::");
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            quoted = !quoted;
        } else if !quoted {
            match ch {
                '(' => parentheses += 1,
                ')' => parentheses = parentheses.saturating_sub(1),
                '{' | '[' if plain => brackets.push((ch, at)),
                '}' | ']' if plain => {
                    let expected = if ch == '}' { '{' } else { '[' };
                    if !matches!(brackets.pop(), Some((open, _)) if open == expected) {
                        return Err(PromptSyntaxError::UnmatchedBracket(ch, at));
                    }
                }
                _ => {}
            }
        }
        if matches!(ch, '\r' | '\n') && !quoted {
            if !output.ends_with(char::is_whitespace) {
                output.push(' ');
            }
        } else {
            output.push(ch);
        }
    }
    if let Some(at) = weight {
        return Err(PromptSyntaxError::UnclosedWeight(at));
    }
    if let Some((ch, at)) = brackets.pop() {
        return Err(PromptSyntaxError::UnclosedBracket(ch, at));
    }
    Ok(output.trim().to_owned())
}

fn has_weight_suffix(output: &str) -> bool {
    let token = output
        .rsplit(|ch: char| ch.is_whitespace() || matches!(ch, ',' | '{' | '[' | '}' | ']'))
        .next()
        .unwrap_or_default();
    !token.is_empty()
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.'))
        && token.parse::<f64>().is_ok_and(f64::is_finite)
}

/// Identify an artist-only prompt using explicit artist tags or the caller's artist catalog.
pub fn is_artist_chain(text: &str, mut is_artist: impl FnMut(&str) -> bool) -> bool {
    !text.trim().is_empty()
        && split_literals(text).all(|part| {
            let mut name = trim_emphasis(part);
            if let Some((prefix, rest)) = name.split_once("::") {
                if prefix.trim().parse::<f64>().is_ok_and(f64::is_finite) {
                    name = rest;
                }
            }
            accepted_artist(
                trim_emphasis(name.trim().trim_end_matches("::")),
                &mut is_artist,
            )
        })
}

fn split_literals(text: &str) -> impl Iterator<Item = &str> {
    let mut parentheses = 0usize;
    let mut escaped = false;
    let mut quoted = false;
    text.split(move |ch| {
        if escaped {
            escaped = false;
            return false;
        }
        match ch {
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => parentheses += 1,
            ')' if !quoted => parentheses = parentheses.saturating_sub(1),
            ',' | '，' | '\r' | '\n' if !quoted && parentheses == 0 => return true,
            _ => {}
        }
        false
    })
}

fn accepted_artist(name: &str, is_artist: &mut impl FnMut(&str) -> bool) -> bool {
    if let Some(explicit) = name.strip_prefix("artist:") {
        !explicit.trim().is_empty()
    } else {
        !name.is_empty() && is_artist(name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeightedArtist {
    pub range: Range<usize>,
    pub tag: String,
    pub weight: f32,
}

/// Find independently weighted artists. A shared group is not an individual artist.
pub fn editable_artists(
    text: &str,
    mut is_artist: impl FnMut(&str) -> bool,
) -> Vec<WeightedArtist> {
    let mut separators = Vec::new();
    if scan_prompt(text, |offset| separators.push(offset)).is_err() {
        return Vec::new();
    }

    let mut start = 0;
    separators
        .into_iter()
        .chain(std::iter::once(text.len()))
        .filter_map(|end| {
            let part = &text[start..end];
            let leading_space = part.len() - part.trim_start().len();
            let token_start = start + leading_space;
            start = end + text[end..].chars().next().map_or(0, char::len_utf8);
            let part = part.trim();
            let (tag, weight) = single_weight(part)?;
            if !accepted_artist(tag, &mut is_artist) {
                return None;
            }
            Some(WeightedArtist {
                range: token_start..token_start + part.len(),
                tag: tag.to_owned(),
                weight,
            })
        })
        .collect()
}

fn single_weight(mut part: &str) -> Option<(&str, f32)> {
    let mut weight = 1.0;
    loop {
        part = if let Some(inner) = part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
            weight *= 1.05;
            inner.trim()
        } else if let Some(inner) = part.strip_prefix('[').and_then(|p| p.strip_suffix(']')) {
            weight /= 1.05;
            inner.trim()
        } else {
            break;
        };
    }
    if let Some((value, rest)) = part.split_once("::") {
        weight *= value.trim().parse::<f32>().ok()?;
        part = rest.strip_suffix("::")?.trim();
    }
    (weight.is_finite()
        && weight.abs() <= 100.0
        && !part.is_empty()
        && !part.contains("::")
        && !part.contains(['{', '}', '[', ']'])
        && split_literals(part).count() == 1)
        .then_some((part, weight))
}

impl WeightedArtist {
    pub fn with_weight(&self, weight: f32) -> String {
        if weight == 1.0 {
            self.tag.clone()
        } else {
            format!("{weight:.2}::{}::", self.tag)
        }
    }
}

fn trim_emphasis(part: &str) -> &str {
    part.trim_matches(|ch: char| ch.is_whitespace() || matches!(ch, '{' | '}' | '[' | ']'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_only_independent_artists_and_preserves_utf8_ranges() {
        let prompt = "背景, artist:示例, 1.2::ask (askzy)::, {mika pikazo}, 0.9::artist:a, artist:b::, 1girl";
        let artists =
            editable_artists(prompt, |name| matches!(name, "ask (askzy)" | "mika pikazo"));
        assert_eq!(artists.len(), 3);
        assert_eq!(&prompt[artists[0].range.clone()], "artist:示例");
        assert_eq!(&prompt[artists[1].range.clone()], "1.2::ask (askzy)::");
        assert_eq!(artists[1].with_weight(0.85), "0.85::ask (askzy)::");
        assert_eq!(artists[2].weight, 1.05);
        let numeric_name = editable_artists("0.8::artist:123::, 1girl", |_| false);
        assert_eq!(numeric_name[0].with_weight(1.1), "1.10::artist:123::");
        let mut updated = prompt.to_owned();
        updated.replace_range(artists[1].range.clone(), &artists[1].with_weight(1.0));
        assert_eq!(
            updated,
            "背景, artist:示例, ask (askzy), {mika pikazo}, 0.9::artist:a, artist:b::, 1girl"
        );
    }

    #[test]
    fn identifies_artist_chains_without_moving_mixed_prompts() {
        let known = |name: &str| matches!(name, "ask (askzy)" | "artist (a,b)" | "mika pikazo");
        assert!(is_artist_chain(
            "1.2::ask (askzy), artist (a,b)::, {{mika pikazo}}",
            known
        ));
        assert!(is_artist_chain(
            "1.2::artist:example::, artist:other",
            |_| false
        ));
        assert!(!is_artist_chain("1.2::ask (askzy)::, 1girl", known));
        assert!(!is_artist_chain("artist:", known));
    }

    #[test]
    fn normalizes_pasted_lines_and_preserves_legacy_and_numeric_weights() {
        let input =
            "  1.2::ask (askzy), artist:other::，\r\n{{mika pikazo}}\n[-0.4::hiten (hitenkei)::],";
        let result = normalize_novelai_prompt(input).unwrap();
        assert_eq!(
            result,
            "1.2::ask (askzy), artist:other::, {{mika pikazo}}, [-0.4::hiten (hitenkei)::]"
        );
        assert_eq!(normalize_novelai_prompt(&result).unwrap(), result);
    }

    #[test]
    fn keeps_literal_delimiters_and_allows_nai_bracket_shorthand() {
        assert_eq!(
            normalize_novelai_prompt(r#"artist (a,b)，artist\,alias, "name, suffix", {{tag ::"#)
                .unwrap(),
            r#"artist (a,b), artist\,alias, "name, suffix", {{tag ::"#
        );
    }

    #[test]
    fn reports_location_for_incomplete_groups() {
        assert_eq!(
            normalize_novelai_prompt("画师, 1.2::ask"),
            Err(PromptSyntaxError::UnclosedWeight(8))
        );
        assert_eq!(
            normalize_novelai_prompt("ask, [mika"),
            Err(PromptSyntaxError::UnclosedBracket('[', 6))
        );
        assert_eq!(
            normalize_novelai_prompt("ask::"),
            Err(PromptSyntaxError::UnexpectedWeightEnd(4))
        );
    }
}
