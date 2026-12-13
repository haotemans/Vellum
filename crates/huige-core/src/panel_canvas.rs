//! Small, editable storyboard canvases. Coordinates are normalized per mille.
use serde::{Deserialize,Serialize};
use std::io;
#[derive(Clone,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelCanvas {
    #[serde(default)] pub layers: Vec<ColorLayer>,
    #[serde(default)] pub boxes: Vec<TextBox>,
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorLayer {
    pub name: String, pub color: u32, pub x: u16, pub y: u16, pub w: u16, pub h: u16,
    #[serde(default)] pub hidden: bool,
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextBox {
    pub text: String, pub x: u16, pub y: u16, pub w: u16,
}
impl PanelCanvas {
    pub fn validate(&self) -> io::Result<()> {
        let invalid=||io::Error::other("图层或文字框超过数量、坐标或长度限制");
        if self.layers.len()>8 || self.boxes.len()>8 { return Err(invalid()); }
        for l in &self.layers {
            if l.name.trim().is_empty() || l.name.chars().count()>40 || l.color>0xffffff || l.w==0 || l.h==0 ||
                u32::from(l.x)+u32::from(l.w)>1000 || u32::from(l.y)+u32::from(l.h)>1000 {return Err(invalid());}
        }
        for t in &self.boxes {
            if t.text.chars().count()>120 || !(180..=930).contains(&t.w) || u32::from(t.x)+u32::from(t.w)>1000 ||
                t.y>850 || t.text.chars().any(|c|c.is_control()&&c!='\n') {return Err(invalid());}
        }
        Ok(())
    }
}
