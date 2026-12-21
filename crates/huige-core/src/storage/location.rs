use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Error, ErrorKind, Write},
    sync::OnceLock,
};

#[derive(Default, Serialize, Deserialize)]
struct Location {
    active: Option<PathBuf>,
    pending: Option<PathBuf>,
    #[serde(default)]
    message: String,
}

fn invalid(msg: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, msg)
}
fn file(base: &Path) -> PathBuf {
    base.with_file_name("Huige.location.json")
}
fn read(base: &Path) -> io::Result<Location> {
    match fs::read(file(base)) {
        Ok(data) => Ok(serde_json::from_slice(&data)?),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Location::default()),
        Err(e) => Err(e),
    }
}
fn save(base: &Path, loc: &Location) -> io::Result<()> {
    let path = file(base);
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(&serde_json::to_vec(loc)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
fn local(path: &Path) -> io::Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(invalid("请输入本地绝对目录路径"));
    }
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
    {
        return Err(invalid("请选择本机磁盘目录"));
    }
    Ok(())
}
fn regular(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_dir() || meta.is_file()
}
fn validate(src: &Path, dest: &Path) -> io::Result<()> {
    local(dest)?;
    let parent = dest.parent().ok_or_else(|| invalid("不能使用磁盘根目录"))?;
    let name = dest.file_name().ok_or_else(|| invalid("请选择新目录"))?;
    let from = src.canonicalize()?;
    let target = parent.canonicalize()?.join(name);
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    if lower(&target).starts_with(lower(&from)) || lower(&from).starts_with(lower(&target)) {
        return Err(invalid("新目录和当前目录不能互相包含"));
    }
    if dest.try_exists()? {
        let m = dest.symlink_metadata()?;
        if !regular(&m) || !m.is_dir() || dest.read_dir()?.next().is_some() {
            return Err(invalid("请选择空文件夹或不存在的新目录"));
        }
    }
    Ok(())
}

fn copy_tree(src: &Path, dest: &Path) -> io::Result<()> {
    for item in src.read_dir()? {
        let item = item?;
        let path = item.path();
        let to = dest.join(item.file_name());
        let meta = path.symlink_metadata()?;
        if !regular(&meta) {
            return Err(invalid("数据目录含链接或特殊文件"));
        }
        if meta.is_dir() {
            fs::create_dir(&to)?;
            copy_tree(&path, &to)?;
        } else {
            let mut output = File::create_new(&to)?;
            let count = io::copy(&mut File::open(&path)?, &mut output)?;
            output.sync_all()?;
            if count != meta.len()
                || count != output.metadata()?.len()
                || meta.modified()? != path.metadata()?.modified()?
            {
                return Err(invalid("复制时源文件有变化"));
            }
        }
    }
    Ok(())
}

// Hold a shared lease for the whole process. Only a fresh process can
// acquire exclusive access before opening any project or SQLite connection.
fn start(base: &Path) -> io::Result<(PathBuf, File)> {
    fs::create_dir_all(base.parent().unwrap())?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(base.with_file_name("Huige.location.lock"))?;
    if lock.try_lock().is_ok() {
        let mut loc = read(base)?;
        if let Some(dest) = loc.pending.take() {
            let src = loc.active.as_deref().unwrap_or(base);
            let result = (|| {
                validate(src, &dest)?;
                if !dest.try_exists()? {
                    fs::create_dir(&dest)?;
                }
                copy_tree(src, &dest)
            })();
            match result {
                Ok(()) => {
                    loc.active = Some(dest);
                    loc.message = "迁移完成，原目录已保留".into();
                }
                Err(_) => {
                    loc.message =
                        "迁移失败，继续使用原目录。请检查可用空间、权限并重新选择空目录".into()
                }
            }
            save(base, &loc)?;
        }
        lock.unlock()?;
    }
    lock.lock_shared()?;
    let root = read(base)?.active.unwrap_or_else(|| base.to_owned());
    if root != base {
        local(&root)?;
        if !root.is_dir() {
            return Err(invalid("数据盘不可用"));
        }
    }
    Ok((root, lock))
}
static ROOT: OnceLock<Option<(PathBuf, File)>> = OnceLock::new();
pub(super) fn current() -> Option<PathBuf> {
    ROOT.get_or_init(|| start(&LocalStore::base()?).ok())
        .as_ref()
        .map(|v| v.0.clone())
}

pub fn move_status(root: &Path) -> (String, String) {
    let Some(base) = LocalStore::base() else {
        return Default::default();
    };
    if root != base && ROOT.get().and_then(|v| v.as_ref()).map(|v| v.0.as_path()) != Some(root) {
        return Default::default();
    }
    let Ok(loc) = read(&base) else {
        return Default::default();
    };
    (
        loc.pending
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        loc.message,
    )
}

pub fn request_move(root: &Path, target: &str) -> io::Result<()> {
    if LocalStore::portable_root().is_some() || current().as_deref() != Some(root) {
        return Err(invalid("当前模式不支持迁移"));
    }
    let base = LocalStore::base().ok_or_else(|| invalid("无法找到数据目录"))?;
    let mut loc = read(&base)?;
    if target.is_empty() {
        loc.pending = None;
    } else {
        let dest = PathBuf::from(target);
        validate(root, &dest)?;
        loc.pending = Some(dest);
    }
    loc.message.clear();
    save(&base, &loc)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_after_last_close_and_keep_source() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("Huige");
        let dest = dir.path().join("数据");
        let (_, lease) = start(&base).unwrap();
        fs::create_dir_all(base.join("config")).unwrap();
        save(
            &base,
            &Location {
                pending: Some(dest.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(start(&base).unwrap().0, base);
        fs::write(base.join("config/test"), b"latest").unwrap();
        drop(lease);
        assert_eq!(start(&base).unwrap().0, dest);
        assert!(base.join("config/test").exists());
        assert_eq!(fs::read(dest.join("config/test")).unwrap(), b"latest");
        assert!(validate(&dest, &base).is_err());
        assert!(validate(&dest, &dest.join("nested")).is_err());
        save(
            &base,
            &Location {
                active: Some(dest.clone()),
                pending: Some(base.clone()),
                message: String::new(),
            },
        )
        .unwrap();
        assert_eq!(start(&base).unwrap().0, dest);
        assert!(read(&base).unwrap().message.contains("失败"));
    }
}
