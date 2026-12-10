#[derive(Clone, Debug)]
pub struct Artist { pub tag: String, pub weight: f32, pub enabled: bool }
#[derive(Clone, Debug)]
pub struct Recipe { pub name: String, pub model_id: String, pub artists: Vec<Artist> }
impl Recipe {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.artists.iter().any(|a| a.tag.trim().is_empty() || !a.weight.is_finite() || a.weight < 0.0) { return Err("invalid artist entry"); }
        Ok(())
    }
}
