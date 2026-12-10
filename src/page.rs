use anyhow::{Context, Result, ensure};
use resvg::{tiny_skia::{Pixmap, Transform}, usvg::{Options, Tree}};
use std::{fs::OpenOptions, io::Write, path::Path};

pub const WIDTH: u32 = 3072;
pub const HEIGHT: u32 = 4096;
pub const BUBBLES: [(f32, f32); 4] = [(63., 66.), (426., 64.), (63., 549.), (429., 689.)];
pub const SAMPLE: [&str; 4] = ["末班车快到了。", "你确定是这里？", "我记得这一站。", "走吧，灯还亮着。"];
pub const RAW_PAGE: &str = include_str!("../assets/page.svg");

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
    fn sample_has_4k_dimensions() {
        let pix = Renderer::new().render(RAW_PAGE).unwrap();
        assert_eq!((pix.width(), pix.height()), (3072, 4096));
    }
}
