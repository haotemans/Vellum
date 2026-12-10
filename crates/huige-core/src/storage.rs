use std::{io, path::{Path, PathBuf}};
pub struct LocalStore { root: PathBuf }
impl LocalStore {
    pub fn initialize(root: impl AsRef<Path>) -> io::Result<Self> {
        let root = root.as_ref().to_path_buf();
        for name in ["projects", "assets", "databases", "styles", "skills", "templates", "workflows", "agent", "history", "cache", "backups", "config"] {
            std::fs::create_dir_all(root.join(name))?;
        }
        Ok(Self { root })
    }
    pub fn root(&self) -> &Path { &self.root }
}
