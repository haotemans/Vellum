//! Local proactive tip policy; not an LLM runtime.
use std::time::{Duration, Instant};
pub const NAME: &str = "云团";
#[derive(Debug)]
pub struct TipPolicy {
    pub muted: bool,
    pub cooldown: Duration,
    last: Option<(String, Instant)>,
}
impl Default for TipPolicy {
    fn default() -> Self {
        Self { muted: false, cooldown: Duration::from_secs(180), last: None }
    }
}
impl TipPolicy {
    pub fn allow(&mut self, tip_id: &str, busy: bool, now: Instant) -> bool {
        if self.muted || busy || tip_id.trim().is_empty() { return false; }
        if let Some((id, time)) = &self.last {
            if id == tip_id || now.saturating_duration_since(*time) < self.cooldown { return false; }
        }
        self.last = Some((tip_id.to_owned(), now));
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_cooldown_and_mute() {
        let mut p = TipPolicy::default();
        let now = Instant::now();
        assert!(p.allow("artist-tags", false, now));
        assert!(!p.allow("assets", false, now));
        assert!(!p.allow("artist-tags", false, now + p.cooldown));
        assert!(p.allow("assets", false, now + p.cooldown));
        p.muted = true;
        assert!(!p.allow("other", false, now + p.cooldown * 2));
    }
}
