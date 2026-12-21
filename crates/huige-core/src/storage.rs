use std::{
    env, io,
    path::{Path, PathBuf},
};
mod location;
pub use location::{request_move, move_status};
pub struct LocalStore {
    root: PathBuf,
}
impl LocalStore {
    pub fn default_root() -> Option<PathBuf> {
        if let Some(root) = Self::portable_root() {
            return Some(root);
        }
        location::current()
    }

    fn base() -> Option<PathBuf> {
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

    pub fn portable_root() -> Option<PathBuf> {
        portable_root_for(&env::current_exe().ok()?)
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

fn portable_root_for(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    dir.join("portable.flag").is_file().then(|| dir.join("data"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_marker_file_beside_the_exe_enables_portable_data() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("huige.exe");
        let marker = root.path().join("portable.flag");
        assert_eq!(portable_root_for(&exe), None);
        std::fs::create_dir(&marker).unwrap();
        assert_eq!(portable_root_for(&exe), None);
        std::fs::remove_dir(&marker).unwrap();
        std::fs::write(marker, "Huige portable").unwrap();
        assert_eq!(portable_root_for(&exe), Some(root.path().join("data")));
        assert_eq!(portable_root_for(&root.path().join("other/huige.exe")), None);
    }
}
