//! Stable application panel keys. Pre-identity boards retain their one-based,
//! revision-fenced legacy coordinates; opening a legacy board never writes it.
use super::{Storyboard, invalid};
use std::{collections::HashSet, io};

impl Storyboard {
    pub fn panel_id(&self, scene: usize, panel: usize) -> Option<String> {
        let s = self.scenes().get(scene)?;
        s.panels.get(panel)?;
        Some(
            s.panel_ids
                .get(&panel)
                .cloned()
                .unwrap_or_else(|| format!("legacy-{}-{}", scene + 1, panel + 1)),
        )
    }

    pub(crate) fn identify(&mut self, scene: usize, panel: usize, id: String) -> io::Result<()> {
        let s = self
            .scenes
            .get_mut(scene)
            .ok_or_else(|| invalid("找不到这一幕"))?;
        if panel >= s.panels.len() || s.panel_ids.contains_key(&panel) {
            return Err(invalid("无效或重复的分镜身份"));
        }
        s.panel_ids.insert(panel, id);
        Ok(())
    }

    pub(super) fn valid_identities(&self) -> bool {
        let mut seen = HashSet::new();
        self.scenes.iter().all(|scene| {
            scene.panel_ids.iter().all(|(&i, id)| {
                i < scene.panels.len()
                    && id.len() == 37
                    && id.starts_with("shot-")
                    && id[5..].bytes().all(|b| b.is_ascii_hexdigit())
                    && seen.insert(id)
            })
        })
    }
}
