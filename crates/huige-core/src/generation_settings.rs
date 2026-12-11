/// Editable CFG defaults for the NovelAI workspace.
pub const NOVELAI_CFG_MIN: f32 = 0.0;
pub const NOVELAI_CFG_MAX: f32 = 30.0;
pub const NOVELAI_CFG_STEP: f32 = 0.1;
pub const NOVELAI_CFG_DEFAULT: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NovelAiSampler {
    EulerAncestral,
    Euler,
    Dpmpp2m,
    Dpmpp2sAncestral,
    DpmppSde,
    Dpm2,
    DpmFast,
    Ddim,
}

impl NovelAiSampler {
    pub const ALL: [Self; 8] = [
        Self::EulerAncestral,
        Self::Euler,
        Self::Dpmpp2m,
        Self::Dpmpp2sAncestral,
        Self::DpmppSde,
        Self::Dpm2,
        Self::DpmFast,
        Self::Ddim,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::EulerAncestral => "Euler Ancestral",
            Self::Euler => "Euler",
            Self::Dpmpp2m => "DPM++ 2M",
            Self::Dpmpp2sAncestral => "DPM++ 2S Ancestral",
            Self::DpmppSde => "DPM++ SDE",
            Self::Dpm2 => "DPM2",
            Self::DpmFast => "DPM Fast",
            Self::Ddim => "DDIM",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NovelAiResolution {
    Portrait,
    Landscape,
    Square,
}

impl NovelAiResolution {
    pub const ALL: [Self; 3] = [Self::Portrait, Self::Landscape, Self::Square];

    pub const fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Portrait => (832, 1216),
            Self::Landscape => (1216, 832),
            Self::Square => (1024, 1024),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Portrait => "竖图",
            Self::Landscape => "横图",
            Self::Square => "方图",
        }
    }
}
