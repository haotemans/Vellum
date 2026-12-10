#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend { CloudApi, ComfyUi, RustNative }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability { TextToImage, ImageToImage, Inpaint, MultiReference, ArtistTags }
#[derive(Clone, Debug)]
pub struct ModelDescriptor {
    pub id: String,
    pub backend: Backend,
    pub capabilities: Vec<Capability>,
}
#[derive(Clone, Debug)]
pub struct Request { pub prompt: String, pub seed: Option<u64> }
#[derive(Clone, Debug)]
pub struct Output { pub local_path: std::path::PathBuf }
pub trait ModelAdapter: Send + Sync {
    fn descriptor(&self) -> &ModelDescriptor;
    fn generate(&self, request: &Request) -> Result<Output, String>;
}
#[derive(Default)]
pub struct Registry { adapters: Vec<Box<dyn ModelAdapter>> }
impl Registry {
    pub fn register(&mut self, adapter: Box<dyn ModelAdapter>) -> Result<(), &'static str> {
        let d = adapter.descriptor();
        if self.adapters.iter().any(|a| a.descriptor().id == d.id && a.descriptor().backend == d.backend) { return Err("duplicate model/backend"); }
        self.adapters.push(adapter); Ok(())
    }
    pub fn find(&self, id: &str, backend: Backend) -> Option<&dyn ModelAdapter> {
        self.adapters.iter().find(|a| a.descriptor().id == id && a.descriptor().backend == backend).map(|a| a.as_ref())
    }
}
