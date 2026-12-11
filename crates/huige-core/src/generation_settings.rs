/// Editable CFG defaults for the NovelAI workspace.
pub const NOVELAI_CFG_MIN: f32 = 0.0;
pub const NOVELAI_CFG_MAX: f32 = 30.0;
pub const NOVELAI_CFG_STEP: f32 = 0.1;
pub const NOVELAI_CFG_DEFAULT: f32 = 5.0;

pub const NOVELAI_STEPS_MIN: u32 = 1;
pub const NOVELAI_STEPS_MAX: u32 = 50;
pub const NOVELAI_STEPS_DEFAULT: u32 = 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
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

    pub fn from_novelai_id(id: &str) -> Option<Self> {
        Some(match id {
            "k_euler_ancestral" => Self::EulerAncestral,
            "k_euler" => Self::Euler,
            "k_dpmpp_2m" => Self::Dpmpp2m,
            "k_dpmpp_2s_ancestral" => Self::Dpmpp2sAncestral,
            "k_dpmpp_sde" => Self::DpmppSde,
            "k_dpm_2" => Self::Dpm2,
            "k_dpm_fast" => Self::DpmFast,
            "ddim" | "ddim_v3" => Self::Ddim,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NovelAiResolution {
    Portrait,
    Landscape,
    Square,
}

impl NovelAiResolution {
    pub const ALL: [Self; 3] = [Self::Portrait, Self::Square, Self::Landscape];

    pub const fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Portrait => (832, 1216),
            Self::Landscape => (1216, 832),
            Self::Square => (1024, 1024),
        }
    }
}
