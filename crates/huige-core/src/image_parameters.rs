use std::{fs::File, io::BufReader, path::Path};

use serde::{Deserialize, Serialize};

use crate::generation_settings::{
    NOVELAI_CFG_MAX, NOVELAI_CFG_MIN, NOVELAI_STEPS_MAX, NOVELAI_STEPS_MIN, NovelAiSampler,
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NovelAiImageParameters {
    pub prompt: String,
    pub negative_prompt: String,
    pub seed: u64,
    pub cfg: f32,
    pub steps: u32,
    pub sampler: NovelAiSampler,
    pub width: u32,
    pub height: u32,
}

#[derive(Deserialize)]
struct NovelAiComment {
    prompt: String,
    uc: String,
    seed: u64,
    scale: f32,
    steps: u32,
    sampler: String,
    width: u32,
    height: u32,
}

impl NovelAiImageParameters {
    /// Reads a saved NovelAI PNG. Missing, invalid, or unsupported settings return None.
    pub fn read_png(path: &Path) -> Option<Self> {
        let mut reader = png::Decoder::new(BufReader::new(File::open(path).ok()?))
            .read_info()
            .ok()?;
        if let Some(parameters) = Self::from_text(reader.info()) {
            return Some(parameters);
        }
        // Text chunks are also allowed after the image data.
        reader.finish().ok()?;
        Self::from_text(reader.info())
    }

    fn from_text(info: &png::Info<'_>) -> Option<Self> {
        if !png_text(info, "Software")?
            .trim()
            .eq_ignore_ascii_case("NovelAI")
        {
            return None;
        }
        let comment: NovelAiComment = serde_json::from_str(&png_text(info, "Comment")?).ok()?;
        if !(NOVELAI_CFG_MIN..=NOVELAI_CFG_MAX).contains(&comment.scale)
            || !(NOVELAI_STEPS_MIN..=NOVELAI_STEPS_MAX).contains(&comment.steps)
            || comment.width == 0
            || comment.height == 0
        {
            return None;
        }
        Some(Self {
            prompt: comment.prompt,
            negative_prompt: comment.uc,
            seed: comment.seed,
            cfg: comment.scale,
            steps: comment.steps,
            sampler: NovelAiSampler::from_novelai_id(&comment.sampler)?,
            width: comment.width,
            height: comment.height,
        })
    }
}

fn png_text(info: &png::Info<'_>, keyword: &str) -> Option<String> {
    info.utf8_text
        .iter()
        .find(|chunk| chunk.keyword == keyword)
        .and_then(|chunk| chunk.get_text().ok())
        .or_else(|| {
            info.uncompressed_latin1_text
                .iter()
                .find(|chunk| chunk.keyword == keyword)
                .map(|chunk| chunk.text.clone())
        })
        .or_else(|| {
            info.compressed_latin1_text
                .iter()
                .find(|chunk| chunk.keyword == keyword)
                .and_then(|chunk| chunk.get_text().ok())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write_png(path: &Path, software: &str, mut comment: serde_json::Value, sampler: &str) {
        comment["sampler"] = json!(sampler);
        let mut encoder = png::Encoder::new(File::create(path).unwrap(), 1, 1);
        encoder
            .add_ztxt_chunk("Software".into(), software.into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0]).unwrap();
        writer
            .write_text_chunk(&png::text_metadata::ITXtChunk::new(
                "Comment",
                comment.to_string(),
            ))
            .unwrap();
        writer.finish().unwrap();
    }

    #[test]
    fn reads_saved_settings_after_gallery_import_and_reopen() {
        use crate::gallery::{Gallery, GalleryKind};

        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("nai.png");
        let comment = json!({
            "prompt": "1.25::artist:mika pikazo ::, 花",
            "uc": "低质量",
            "seed": 4193841233_u64,
            "scale": 6.5,
            "steps": 32,
            "width": 896,
            "height": 1152,
        });
        write_png(&source, "NovelAI", comment, "k_euler_ancestral");
        Gallery::new(folder.path().into())
            .import(GalleryKind::Output, &source)
            .unwrap();
        std::fs::remove_file(source).unwrap();

        let listing = Gallery::new(folder.path().into())
            .list(GalleryKind::Output)
            .unwrap();
        let parameters = NovelAiImageParameters::read_png(&listing.items[0].original).unwrap();
        assert_eq!(
            parameters,
            NovelAiImageParameters {
                prompt: "1.25::artist:mika pikazo ::, 花".into(),
                negative_prompt: "低质量".into(),
                seed: 4193841233,
                cfg: 6.5,
                steps: 32,
                sampler: NovelAiSampler::EulerAncestral,
                width: 896,
                height: 1152,
            }
        );
    }

    #[test]
    fn leaves_plain_and_unsupported_pngs_available_for_preview_only() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("sample.png");
        image::RgbImage::new(8, 8).save(&source).unwrap();
        assert!(NovelAiImageParameters::read_png(&source).is_none());

        let mut comment = json!({
            "prompt": "1girl",
            "uc": "",
            "seed": 0,
            "scale": 5,
            "steps": 28,
            "width": 832,
            "height": 1216,
        });
        write_png(&source, "Other renderer", comment.clone(), "k_euler");
        assert!(NovelAiImageParameters::read_png(&source).is_none());
        write_png(&source, "NovelAI", comment.clone(), "unknown");
        assert!(NovelAiImageParameters::read_png(&source).is_none());
        comment["steps"] = json!(0);
        write_png(&source, "NovelAI", comment, "k_euler");
        assert!(NovelAiImageParameters::read_png(&source).is_none());
    }
}
