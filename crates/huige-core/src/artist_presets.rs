use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Hash)]
pub enum Version {
    #[serde(rename = "5")]
    V5,
    #[serde(rename = "4.5")]
    V45,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ArtistPreset {
    pub version: Version,
    pub prompt: String,
    pub sources: Vec<String>,
}

static PRESETS: LazyLock<Vec<ArtistPreset>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("artist_presets.json"))
        .expect("invalid bundled artist presets")
});

pub fn search(version: Version, query: &str) -> Vec<&'static ArtistPreset> {
    matching(version, query).collect()
}

pub fn matching(
    version: Version,
    query: &str,
) -> impl Iterator<Item = &'static ArtistPreset> + use<> {
    let query = query.trim().to_lowercase().replace('_', " ");
    PRESETS
        .iter()
        .filter(move |p| p.version == version && p.prompt.contains(&query))
}

impl ArtistPreset {
    pub fn prefix(&self, current: &str) -> Option<String> {
        let text = current.trim_start();
        if text.strip_prefix(&self.prompt).is_some_and(|rest| {
            let rest = rest.trim_start();
            rest.is_empty() || rest.starts_with([',', '，'])
        }) {
            return None;
        }
        Some(if text.is_empty() {
            self.prompt.clone()
        } else {
            format!("{}, ", self.prompt)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::novelai_prompt::editable_artists;
    use std::collections::HashSet;

    #[test]
    fn bundled_recipes_are_editable_and_unique() {
        let mut seen = HashSet::new();
        for p in PRESETS.iter() {
            assert!(!p.sources.is_empty());
            let mut key: Vec<_> = editable_artists(&p.prompt, |_| false)
                .into_iter()
                .map(|a| (a.tag, a.weight.to_bits()))
                .collect();
            assert_eq!(
                key.len(),
                p.prompt.matches("artist:").count(),
                "{}",
                p.prompt
            );
            assert!(key.len() >= 2);
            key.sort();
            assert!(seen.insert((p.version, key)));
        }
        assert_eq!(search(Version::V5, "").len(), 129);
        assert_eq!(search(Version::V45, "").len(), 35);
    }

    #[test]
    fn filter_and_repeated_insert() {
        let p = search(Version::V45, "AU_(D_ELETE)")[0];
        assert_eq!(p.version, Version::V45);
        let mut text = p.prefix("sky").unwrap();
        text.push_str("sky");
        assert!(p.prefix(&text).is_none());
        assert!(p.prefix(&p.prefix("").unwrap()).is_none());
    }
}
