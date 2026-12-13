use anyhow::{Context, Result, ensure};
use resvg::{tiny_skia::{Pixmap, Transform}, usvg::{Options, Tree}};
use std::{fs::OpenOptions, io::Write, path::Path};

pub const WIDTH: u32 = 3072;
pub const HEIGHT: u32 = 4096;
pub const BUBBLES: [(f32, f32); 4] = [(63., 66.), (426., 64.), (63., 549.), (429., 689.)];
pub use huige_core::sync::SAMPLE;
pub const RAW_PAGE: &str = include_str!("../assets/page.svg");
pub const SAMPLE_THUMBNAIL_SIZE: (u32, u32) = (80, 110);

// Coordinates in the SVG viewBox (assets/page.svg). Use only the art in each panel.
const SAMPLE_RECTS: [(u32, u32); 4] = [(32, 32), (396, 32), (32, 524), (396, 524)];

pub fn sample_thumbnail(art: &Pixmap, panel: usize) -> Option<Pixmap> {
    if (art.width(), art.height()) != (WIDTH, HEIGHT) {
        return None;
    }
    let (x, y) = *SAMPLE_RECTS.get(panel)?;
    let (w, h) = SAMPLE_THUMBNAIL_SIZE;
    let mut thumbnail = Pixmap::new(w, h)?;
    let input = art.data();
    for (index, pixel) in thumbnail.data_mut().chunks_exact_mut(4).enumerate() {
        let col = index as u32 % w;
        let row = index as u32 / w;
        let sx = x * 4 + (2 * col + 1) * (340 * 4) / (2 * w);
        let sy = y * 4 + (2 * row + 1) * (468 * 4) / (2 * h);
        let start = ((sy * WIDTH + sx) * 4) as usize;
        pixel.copy_from_slice(&input[start..start + 4]);
    }
    Some(thumbnail)
}

/// Budget for toolbar, canvas heading, bottom controls and the page's edge room.
pub fn comic_height(viewport_height: f32, viewport_width: f32, queue_open: bool) -> f32 {
    let wrapped_toolbar = if viewport_width < 720. { 48. } else { 0. };
    let queue = if queue_open { 80. } else { 0. };
    (viewport_height - 168. - wrapped_toolbar - queue).max(80.)
}

pub fn lines(text: &str) -> Vec<String> {
    text.chars().filter(|c| !c.is_control()).take(20).collect::<Vec<_>>()
        .chunks(10).map(|chunk| chunk.iter().collect()).collect()
}

fn escape(input: &str) -> String {
    input.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub struct Renderer {
    options: Options<'static>,
    font: Option<String>,
}

impl Renderer {
    pub fn new() -> Self {
        let mut options = Options { languages: vec!["zh-CN".into(), "en".into()], ..Options::default() };
        let fonts = options.fontdb_mut();
        fonts.load_system_fonts();
        let font = ["Microsoft YaHei", "Microsoft YaHei UI", "Noto Sans CJK SC", "Noto Sans SC", "WenQuanYi Zen Hei"]
            .into_iter().find(|name| fonts.faces().any(|face| face.families.iter().any(|(family, _)| family == name)))
            .map(str::to_owned);
        Self { options, font }
    }
    pub fn font(&self) -> &str {
        self.font.as_deref().unwrap_or("sans-serif")
    }
    pub fn render(&self, source: &str) -> Result<Pixmap> {
        let tree = Tree::from_str(source, &self.options).context("SVG 渲染失败")?;
        let size = tree.size().to_int_size();
        let mut pixmap = Pixmap::new(size.width(), size.height()).context("画布分配失败")?;
        resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());
        Ok(pixmap)
    }
    pub fn export(&self, dialogue: [&str; 4], path: &Path) -> Result<()> {
        let mut svg = String::new();
        for ((x, y), content) in BUBBLES.into_iter().zip(dialogue) {
            let lines = lines(content);
            if lines.is_empty() {
                continue;
            }
            ensure!(self.font.is_some(), "缺少简体中文字体，导出已停止");
            svg.push_str(&format!(
                r##"<rect x="{x}" y="{y}" width="270" height="80" rx="20" fill="#fffaf0" stroke="#283940" stroke-width="2"/><text text-anchor="middle" fill="#17272e" font-size="21" font-family="{}">"##,
                self.font()
            ));
            for (i, line) in lines.iter().enumerate() {
                let baseline = y + if lines.len() == 1 { 48. } else { 33. + 25. * i as f32 };
                svg.push_str(&format!(r#"<tspan x="{}" y="{baseline}">{}</tspan>"#, x + 135., escape(line)));
            }
            svg.push_str("</text>");
        }
        let page = RAW_PAGE.replace("<!-- DIALOGUE -->", &svg);
        let rendered = self.render(&page)?;
        ensure!(rendered.width() == WIDTH && rendered.height() == HEIGHT, "导出尺寸不匹配");
        let png = rendered.encode_png().context("PNG 编码失败")?;
        let mut out = OpenOptions::new().write(true).create_new(true).open(path)
            .with_context(|| format!("不能新建文件（不会覆盖已有文件）：{}", path.display()))?;
        if let Err(error) = out.write_all(&png) {
            drop(out);
            let _ = std::fs::remove_file(path);
            return Err(error).context("写入 PNG 失败");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_chinese_without_cutting_utf8() {
        let words = lines("一二三四五六七八九十甲乙<&>丙丁");
        assert_eq!(words[0], "一二三四五六七八九十");
        assert_eq!(words[1], "甲乙<&>丙丁");
        assert_eq!(escape(&words[1]), "甲乙&lt;&amp;&gt;丙丁");
    }
    #[test]
    fn comic_fit_uses_more_height_and_keeps_room_for_narrow_toolbar_and_queue() {
        assert_eq!(comic_height(700., 1100., false), 532.);
        assert_eq!(comic_height(700., 1100., true), 452.);
        assert_eq!(comic_height(700., 650., false), 484.);
    }

    #[test]
    fn sample_has_4k_dimensions() {
        let pix = Renderer::new().render(RAW_PAGE).unwrap();
        let previews: Vec<_> = (0..4).map(|index| sample_thumbnail(&pix, index).unwrap()).collect();
        assert!(previews.iter().all(|thumb| (thumb.width(), thumb.height()) == SAMPLE_THUMBNAIL_SIZE));
        assert!(previews.windows(2).all(|pair| pair[0].data() != pair[1].data()));
        assert_eq!((pix.width(), pix.height()), (3072, 4096));
    }
}
