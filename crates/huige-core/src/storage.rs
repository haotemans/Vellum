use std::{
    env, io,
    path::{Path, PathBuf},
};
pub struct LocalStore {
    root: PathBuf,
}
impl LocalStore {
    pub fn default_root() -> Option<PathBuf> {
        let root = if cfg!(target_os = "windows") {
            env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            env::home_dir().map(|home| home.join("Library/Application Support"))
        } else {
            env::var_os("XDG_DATA_HOME")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .or_else(|| env::home_dir().map(|home| home.join(".local/share")))
        };
        root.map(|root| root.join("Huige"))
    }

    pub fn initialize(root: impl AsRef<Path>) -> io::Result<Self> {
        let root = root.as_ref().to_path_buf();
        for name in [
            "projects",
            "assets",
            "databases",
            "styles",
            "skills",
            "templates",
            "workflows",
            "agent",
            "history",
            "cache",
            "backups",
            "config",
        ] {
            std::fs::create_dir_all(root.join(name))?;
        }
        Ok(Self { root })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
}
