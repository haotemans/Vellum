#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workspace { Illustration, Comic, StyleLab, Assets }
impl Workspace {
    pub const ALL: [Self; 4] = [Self::Illustration, Self::Comic, Self::StyleLab, Self::Assets];
    pub const fn icon_path(self) -> &'static str {
        match self {
            Self::Illustration => "icons/workspace-illustration.svg",
            Self::Comic => "icons/workspace-comic.svg",
            Self::StyleLab => "icons/workspace-style.svg",
            Self::Assets => "icons/workspace-assets.svg",
        }
    }

    pub fn label(self) -> &'static str {
        match self { Self::Illustration => "插画", Self::Comic => "漫画", Self::StyleLab => "风格实验室", Self::Assets => "资产中心" }
    }
}

/// The Inspector and Agent are alternative contents of one right-hand slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightPanel {
    Inspector,
    Agent,
    None,
}

#[derive(Clone, Copy, Debug)]
pub struct WorkspaceLayout {
    pub panel: RightPanel,
    pub right_width: f32,
    pub left_width: f32,
    pub center_width: f32,
}

impl Workspace {
    pub fn layout(self, width: f32, project_open: bool, agent_open: bool) -> WorkspaceLayout {
        let width = width.max(0.);
        let panel = if agent_open {
            RightPanel::Agent
        } else if self == Self::Assets {
            RightPanel::None
        } else {
            RightPanel::Inspector
        };
        // Reserve space once, independently of which editor occupies the slot.
        let right_width = if panel == RightPanel::None {
            0.
        } else {
            (width * 0.30).round().clamp(300., 348.).min((width * 0.48).floor())
        };
        let remaining = width - right_width;
        let left_width = if self == Self::Comic && project_open {
            (width * 0.19).round().clamp(140., 230.).min((remaining * 0.38).floor())
        } else {
            0.
        };
        WorkspaceLayout { panel, right_width, left_width, center_width: remaining - left_width }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn labels_are_distinct() {
        let labels: std::collections::HashSet<_> = Workspace::ALL.map(Workspace::label).into_iter().collect();
        assert_eq!(labels.len(), 4);
    }

    #[test]
    fn agent_replaces_inspector_without_moving_canvas_or_rail() {
        for mode in [Workspace::Illustration, Workspace::Comic, Workspace::StyleLab] {
            for width in [420., 640., 850., 1100., 1280., 1920.] {
                for project_open in [true, false] {
                    let inspector = mode.layout(width, project_open, false);
                    let agent = mode.layout(width, project_open, true);
                    assert_eq!(inspector.panel, RightPanel::Inspector);
                    assert_eq!(agent.panel, RightPanel::Agent);
                    assert_eq!(agent.left_width, inspector.left_width);
                    assert_eq!(agent.right_width, inspector.right_width);
                    assert_eq!(agent.center_width, inspector.center_width);
                    assert_eq!(agent.left_width > 0., mode == Workspace::Comic && project_open);
                    assert_eq!(agent.left_width + agent.center_width + agent.right_width, width);
                    assert!(agent.center_width > 128.);
                }
            }
        }
    }

    #[test]
    fn right_slot_adapts_to_window_and_disappears_in_gallery() {
        for (width, slot) in [(420., 201.), (900., 300.), (1100., 330.), (1920., 348.)] {
            let gallery = Workspace::Assets.layout(width, true, false);
            assert_eq!(gallery.panel, RightPanel::None);
            assert_eq!(gallery.right_width, 0.);
            assert_eq!(gallery.center_width, width);
            let agent = Workspace::Assets.layout(width, true, true);
            assert_eq!(agent.panel, RightPanel::Agent);
            assert_eq!(agent.right_width, slot);
            assert_eq!(agent.center_width, width - slot);
            assert_eq!(Workspace::Comic.layout(width, true, false).right_width, slot);
        }
    }
}
