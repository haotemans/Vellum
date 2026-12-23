//! Immutable gallery sources and a versioned, local layer stack.
use super::{Origin, Store};
use crate::gallery::{Gallery, GalleryKind};
use image::{
    RgbaImage,
    imageops::{self, FilterType},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Error, ErrorKind, Result};

fn bad(s: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, s.to_owned())
}
fn stale() -> Error {
    ErrorKind::WouldBlock.into()
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub scale: u16,
    pub opacity: u8,
    pub visible: bool,
    pub locked: bool,
}
impl Layer {
    fn new(id: String, name: String) -> Self {
        Self {
            id,
            name,
            x: 0,
            y: 0,
            scale: 100,
            opacity: 100,
            visible: true,
            locked: false,
        }
    }
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Document {
    pub version: i64,
    pub original: String,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub selected: usize,
    pub parent: Option<i64>,
    pub redo: Vec<i64>,
}
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    Start {
        id: String,
    },
    Add {
        id: String,
    },
    Replace {
        id: String,
    },
    Transform {
        x: i32,
        y: i32,
        scale: u16,
        opacity: u8,
    },
    Title {
        text: String,
        replace: bool,
    },
    Toggle,
    Lock,
    Remove,
    Copy,
    Move {
        to: usize,
    },
    Rename {
        name: String,
    },
    Undo,
    Redo,
    Save,
    Restore {
        version: i64,
    },
}

fn title(w: u32, h: u32, text: &str) -> Result<RgbaImage> {
    use ab_glyph::{Font, FontVec, ScaleFont, point};
    if text.trim().is_empty() || text.chars().count() > 40 || text.chars().any(char::is_control) {
        return Err(bad("请输入 1 至 40 个单行字符"));
    }
    let fonts = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or_else(|| bad("未找到 Windows 字体目录"))?,
    )
    .join("Fonts");
    let font = ["msyhbd.ttc", "msyh.ttc", "segoeui.ttf"]
        .into_iter()
        .find_map(|f| FontVec::try_from_vec(std::fs::read(fonts.join(f)).ok()?).ok())
        .ok_or_else(|| bad("未找到系统字体"))?;
    let mut image = RgbaImage::new(w, h);
    let unit = font.as_scaled(100.);
    let width = text
        .chars()
        .map(|ch| unit.h_advance(unit.glyph_id(ch)))
        .sum::<f32>();
    let size = (h as f32 * 0.14).min(w as f32 * 86. / width.max(1.));
    let scaled = font.as_scaled(size);
    let mut x = (w as f32 - width * size / 100.) / 2.;
    for ch in text.chars() {
        let mut glyph = scaled.scaled_glyph(ch);
        if glyph.id.0 == 0 {
            return Err(bad("当前字体不支持该字符"));
        }
        glyph.position = point(x, h as f32 * 0.24);
        x += scaled.h_advance(glyph.id);
        if let Some(shape) = font.outline_glyph(glyph) {
            let p = shape.px_bounds().min;
            shape.draw(|u, v, a| {
                let (x, y) = (p.x as i32 + u as i32, p.y as i32 + v as i32);
                if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
                    image.put_pixel(
                        x as u32,
                        y as u32,
                        image::Rgba([255, 255, 255, (a * 255.) as u8]),
                    )
                }
            });
        }
    }
    Ok(image)
}

pub fn decode(data: &[u8]) -> Result<RgbaImage> {
    if data.len() > 32 << 20 {
        return Err(bad("图片过大"));
    }
    let reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let (w, h) = reader.into_dimensions().map_err(|_| bad("图片格式无效"))?;
    if w == 0 || h == 0 || w.max(h) > 8192 || u64::from(w) * u64::from(h) > 16_777_216 {
        return Err(bad("图片最大 1600 万像素，长边不超过 8192"));
    }
    image::load_from_memory(data)
        .map(|im| im.into_rgba8())
        .map_err(|_| bad("无法解码图片"))
}

pub fn validate_output(
    images: &[Vec<u8>],
    split: bool,
    transparent: bool,
    ratio: f64,
) -> Result<()> {
    if if split {
        !(3..=6).contains(&images.len())
    } else {
        images.len() != 1
    } {
        return Err(bad("返回图层数量异常，未修改画布"));
    }
    let mut shape = None;
    for (i, data) in images.iter().enumerate() {
        let img = decode(data)?;
        if shape
            .replace(img.dimensions())
            .is_some_and(|s| s != img.dimensions())
            || ((img.width() as f64 / img.height() as f64) / ratio - 1.).abs() > 0.09
        {
            return Err(bad("图层尺寸或比例不一致，未修改画布"));
        }
        let clear = img.pixels().any(|p| p[3] < 16);
        if !img.pixels().any(|p| p[3] > 16)
            || (split && i == 0 && clear)
            || ((i > 0 || transparent) && !clear)
        {
            return Err(bad("返回图层的透明区域异常，未修改画布"));
        }
    }
    Ok(())
}

fn source(g: &Gallery, id: &str) -> Result<RgbaImage> {
    let item = g.managed_item(id)?;
    let meta = item.original.symlink_metadata()?;
    if !meta.is_file() || meta.len() > 32 << 20 {
        return Err(bad("源图不可用或过大"));
    }
    decode(&std::fs::read(item.original)?)
}
pub fn png(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .map_err(Error::other)?;
    Ok(buf.into_inner())
}
pub fn save_png(g: &Gallery, img: &RgbaImage) -> Result<String> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("绘格合成.png");
    std::fs::write(&path, png(img)?)?;
    let item = g
        .import(GalleryKind::Material, &path)
        .map_err(Error::other)?;
    g.managed_id(&item)
}
impl Document {
    pub fn target(&self, index: usize) -> Result<&Layer> {
        self.layers.get(index).ok_or_else(|| bad("请先选择图层"))
    }
    pub fn render(&self, g: &Gallery, index: Option<usize>, max: u32) -> Result<RgbaImage> {
        if self.layers.is_empty() {
            return Err(bad("请先选择图片"));
        }
        if let Some(i) = index {
            self.target(i)?;
        }
        let factor = (max as f64 / self.width.max(self.height) as f64).min(1.);
        let w = (self.width as f64 * factor).round().max(1.) as u32;
        let h = (self.height as f64 * factor).round().max(1.) as u32;
        let mut canvas = RgbaImage::new(w, h);
        for (i, l) in self.layers.iter().enumerate() {
            if index.map_or(!l.visible, |n| n != i) {
                continue;
            }
            let im = source(g, &l.id)?;
            let scale = (w as f64 / im.width() as f64).min(h as f64 / im.height() as f64)
                * l.scale as f64
                / 100.;
            let a = (im.width() as f64 * scale).round().max(1.) as u32;
            let b = (im.height() as f64 * scale).round().max(1.) as u32;
            if a as u64 * b as u64 > 32_000_000 {
                return Err(bad("缩放后图层过大"));
            }
            let mut layer = if im.dimensions() == (a, b) {
                im
            } else {
                imageops::resize(&im, a, b, FilterType::Triangle)
            };
            if l.opacity != 100 {
                for p in layer.pixels_mut() {
                    p[3] = (p[3] as u16 * l.opacity as u16 / 100) as u8;
                }
            }
            imageops::overlay(
                &mut canvas,
                &layer,
                (w as i64 - a as i64) / 2 + (l.x as f64 * factor).round() as i64,
                (h as i64 - b as i64) / 2 + (l.y as f64 * factor).round() as i64,
            );
        }
        Ok(canvas)
    }
}

fn setup(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS banana_history(version INTEGER PRIMARY KEY, origin TEXT NOT NULL, action TEXT NOT NULL, snapshot TEXT NOT NULL)").map_err(Error::other)
}
pub(super) fn revision(c: &Connection) -> Result<i64> {
    c.query_row(
        "SELECT coalesce(max(version),0) FROM banana_history",
        [],
        |r| r.get(0),
    )
    .map_err(Error::other)
}
fn at(c: &Connection, v: i64) -> Result<Document> {
    if v == 0 {
        return Ok(Document::default());
    }
    let s: String = c
        .query_row(
            "SELECT snapshot FROM banana_history WHERE version=?",
            [v],
            |r| r.get(0),
        )
        .optional()
        .map_err(Error::other)?
        .ok_or_else(stale)?;
    Ok(serde_json::from_str(&s)?)
}
impl Store {
    pub fn layer_head(&self) -> Result<Document> {
        setup(&self.0)?;
        at(&self.0, revision(&self.0)?)
    }
    pub fn layer_events(&self, after: i64) -> Result<Vec<serde_json::Value>> {
        setup(&self.0)?;
        let mut st=self.0.prepare("SELECT version,origin,action,snapshot FROM banana_history WHERE version>? ORDER BY version LIMIT 32").map_err(Error::other)?;
        let rows = st
            .query_map([after], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(Error::other)?;
        rows.map(|r|{let (version,origin,action,s)=r.map_err(Error::other)?;let doc:Document=serde_json::from_str(&s)?;Ok(serde_json::json!({"version":version,"origin":origin,"action":action,"document":doc}))}).collect()
    }
    pub fn layer_versions(&self) -> Result<Vec<i64>> {
        setup(&self.0)?;
        let mut st=self.0.prepare("SELECT version FROM banana_history WHERE action='save' ORDER BY version DESC LIMIT 40").map_err(Error::other)?;
        let items = st.query_map([], |r| r.get(0)).map_err(Error::other)?;
        items.collect::<rusqlite::Result<_>>().map_err(Error::other)
    }
    fn commit_layers(
        &mut self,
        expected: i64,
        mut d: Document,
        origin: Origin,
        action: &str,
    ) -> Result<Document> {
        if d.layers.len() > 24 {
            return Err(bad("最多 24 个图层"));
        }
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Error::other)?;
        if revision(&tx)? != expected {
            return Err(stale());
        }
        d.version = expected + 1;
        tx.execute(
            "INSERT INTO banana_history VALUES(?,?,?,?)",
            params![
                d.version,
                serde_json::to_value(origin)?.as_str(),
                action,
                serde_json::to_string(&d)?
            ],
        )
        .map_err(Error::other)?;
        tx.commit().map_err(Error::other)?;
        Ok(d)
    }
    pub fn layer_edit(
        &mut self,
        g: &Gallery,
        expected: i64,
        i: usize,
        edit: Edit,
        origin: Origin,
    ) -> Result<Document> {
        let mut d = self.layer_head()?;
        if d.version != expected {
            return Err(stale());
        }
        if matches!(edit, Edit::Undo | Edit::Redo) {
            let undo = matches!(edit, Edit::Undo);
            let mut redo = d.redo;
            let v = if undo {
                redo.push(expected);
                d.parent
            } else {
                redo.pop()
            }
            .ok_or_else(|| bad("没有可恢复的版本"))?;
            let mut restored = at(&self.0, v)?;
            restored.redo = redo;
            return self.commit_layers(
                expected,
                restored,
                origin,
                if undo { "undo" } else { "redo" },
            );
        }
        d.selected = i;
        d.redo.clear();
        d.parent = Some(expected);
        let action = match edit {
            Edit::Start { id } => {
                let im = source(g, &id)?;
                d.original = id.clone();
                (d.width, d.height) = im.dimensions();
                d.layers = vec![Layer::new(id, "底图".into())];
                d.selected = 0;
                "start"
            }
            Edit::Restore { version } => {
                if version <= 0 || version > expected {
                    return Err(stale());
                }
                d = at(&self.0, version)?;
                d.parent = Some(expected);
                d.redo.clear();
                "restore"
            }
            Edit::Title { text, replace } => {
                if d.layers.is_empty() || replace && d.target(i)?.locked {
                    return Err(bad("请先选择可编辑图层"));
                }
                let id = save_png(g, &title(d.width, d.height, &text)?)?;
                if replace {
                    d.layers[i].id = id;
                    d.layers[i].name = text
                } else {
                    d.selected = d.layers.len();
                    d.layers.push(Layer::new(id, text))
                }
                "title"
            }
            Edit::Add { id } => {
                if d.layers.is_empty() {
                    return Err(bad("请先选择底图"));
                }
                source(g, &id)?;
                d.selected = d.layers.len();
                d.layers
                    .push(Layer::new(id, format!("素材 {}", d.selected)));
                "add"
            }
            _ => {
                let l = d.target(i)?;
                if l.locked && !matches!(edit, Edit::Lock | Edit::Toggle | Edit::Save | Edit::Copy)
                {
                    return Err(bad("请先解锁"));
                }
                match edit {
                    Edit::Save => {
                        d.parent = at(&self.0, expected)?.parent;
                        "save"
                    }
                    Edit::Transform {
                        x,
                        y,
                        scale,
                        opacity,
                    } => {
                        if x.unsigned_abs() > d.width
                            || y.unsigned_abs() > d.height
                            || !(10..=200).contains(&scale)
                            || opacity > 100
                        {
                            return Err(bad("无效的图层参数"));
                        }
                        let l = &mut d.layers[i];
                        l.x = x;
                        l.y = y;
                        l.scale = scale;
                        l.opacity = opacity;
                        "transform"
                    }
                    Edit::Move { to } => {
                        d.target(to)?;
                        let v = d.layers.remove(i);
                        d.layers.insert(to, v);
                        d.selected = to;
                        "move"
                    }
                    Edit::Lock => {
                        d.layers[i].locked = !l.locked;
                        "lock"
                    }
                    Edit::Toggle => {
                        d.layers[i].visible = !l.visible;
                        "toggle"
                    }
                    Edit::Copy => {
                        let mut v = l.clone();
                        v.locked = false;
                        d.layers.insert(i + 1, v);
                        d.selected = i + 1;
                        "copy"
                    }
                    Edit::Remove if d.layers.len() > 1 => {
                        d.layers.remove(i);
                        d.selected = i.min(d.layers.len() - 1);
                        "remove"
                    }
                    Edit::Rename { name }
                        if !name.trim().is_empty() && name.chars().count() <= 40 =>
                    {
                        d.layers[i].name = name;
                        "rename"
                    }
                    Edit::Replace { id } => {
                        source(g, &id)?;
                        d.layers[i].id = id;
                        "replace"
                    }
                    _ => return Err(bad("不能移除最后一个图层")),
                }
            }
        };
        self.commit_layers(expected, d, origin, action)
    }
    pub fn apply_layers(
        &mut self,
        g: &Gallery,
        expected: i64,
        i: usize,
        ids: Vec<String>,
        origin: Origin,
    ) -> Result<Document> {
        let mut d = self.layer_head()?;
        if d.version != expected {
            return Err(stale());
        }
        let old = d.target(i)?.clone();
        if old.locked || !matches!(ids.len(), 1 | 3..=6) {
            return Err(bad("图层已锁定或数量不正确"));
        }
        let split = ids.len() > 1;
        let mut layers = Vec::new();
        for (j, id) in ids.into_iter().enumerate() {
            g.managed_item(&id)?;
            let mut l = old.clone();
            l.id = id;
            if split {
                l.name = if j == 0 {
                    "补全背景".into()
                } else {
                    format!("独立元素 {j}")
                }
            }
            layers.push(l)
        }
        d.layers.splice(i..=i, layers);
        d.parent = Some(expected);
        d.redo.clear();
        d.selected = i;
        self.commit_layers(expected, d, origin, if split { "split" } else { "edit" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    #[test]
    fn guarded_stack_edit_and_restore() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("projects/storyboard.sqlite");
        let g = Gallery::new(root.path().to_owned());
        let mut db = Store::open(&path)?;
        let bottom = RgbaImage::from_pixel(16, 12, Rgba([40, 90, 160, 255]));
        let mut top = RgbaImage::new(16, 12);
        top.put_pixel(3, 3, Rgba([240, 30, 20, 255]));
        let a = save_png(&g, &bottom)?;
        let b = save_png(&g, &top)?;
        let start = db.layer_edit(&g, 0, 0, Edit::Start { id: a.clone() }, Origin::Gui)?;
        assert_eq!(start.render(&g, None, 8192)?, bottom);
        let mut other = Store::open(&path)?;
        let combined = other.layer_edit(&g, 1, 0, Edit::Add { id: b.clone() }, Origin::Cli)?;
        assert!(db.layer_edit(&g, 1, 0, Edit::Remove, Origin::Gui).is_err());
        let moved = db.layer_edit(
            &g,
            2,
            1,
            Edit::Transform {
                x: 2,
                y: 0,
                opacity: 100,
                scale: 100,
            },
            Origin::Gui,
        )?;
        let image = moved.render(&g, None, 8192)?;
        assert_eq!(image.get_pixel(5, 3), top.get_pixel(3, 3));
        assert_eq!(image.get_pixel(3, 3), bottom.get_pixel(3, 3));
        let restored = db.layer_edit(&g, 3, 1, Edit::Undo, Origin::Gui)?;
        assert_eq!(restored.layers, combined.layers);
        db.layer_edit(&g, 4, 1, Edit::Redo, Origin::Gui)?;
        let locked = db.layer_edit(&g, 5, 1, Edit::Lock, Origin::Gui)?;
        assert!(
            db.apply_layers(&g, 6, 1, vec![a.clone()], Origin::Gui)
                .is_err()
        );
        assert!(
            db.layer_edit(&g, 6, 1, Edit::Replace { id: a.clone() }, Origin::Gui)
                .is_err()
        );
        assert_eq!(db.layer_events(5)?.len(), 1);
        let result =
            db.apply_layers(&g, 6, 0, vec![a.clone(), b.clone(), b.clone()], Origin::Gui)?;
        assert_eq!(result.layers[3], locked.layers[1]);
        assert!(
            other
                .apply_layers(&g, 6, 0, vec![a.clone()], Origin::Gui)
                .is_err()
        );
        let edited = db.apply_layers(&g, 7, 1, vec![a], Origin::Gui)?;
        assert_eq!(edited.layers[2..], result.layers[2..]);
        db.layer_edit(&g, 8, 1, Edit::Save, Origin::Gui)?;
        assert_eq!(Store::open(&path)?.layer_versions()?, vec![9]);
        assert_eq!(other.layer_events(1)?[0]["origin"], "cli");
        assert_eq!(db.snapshot()?.version, 0);
        Ok(())
    }

    #[test]
    fn output_contract() -> Result<()> {
        let bg = png(&RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255])))?;
        let mut im = RgbaImage::new(10, 10);
        im.put_pixel(5, 5, Rgba([20, 40, 50, 255]));
        let top = png(&im)?;
        validate_output(&[bg.clone(), top.clone(), top.clone()], true, false, 1.)?;
        assert!(validate_output(&[bg.clone(), top.clone()], true, false, 1.).is_err());
        assert!(validate_output(&[bg.clone()], false, true, 1.).is_err());
        assert!(validate_output(&[top.clone()], false, true, 2.).is_err());
        assert!(validate_output(&[bg.clone(), bg, top.clone()], true, false, 1.).is_err());
        validate_output(&[top], false, true, 1.)
    }
}
