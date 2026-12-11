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
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn labels_are_distinct() {
        let labels: std::collections::HashSet<_> = Workspace::ALL.map(Workspace::label).into_iter().collect();
        assert_eq!(labels.len(), 4);
    }
}
