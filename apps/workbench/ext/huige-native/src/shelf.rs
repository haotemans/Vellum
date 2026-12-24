//! Gallery imports and projections. Originals never enter the JS heap.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use huige_core::{
    artist_presets::{self, Version},
    gallery::{Gallery, GalleryKind},
};
use std::io::Read;

const PAGE: usize = 12;

#[derive(Default)]
pub(super) struct Cache {
    listing: Option<(
        (PathBuf, std::time::SystemTime),
        std::time::Instant,
        huige_core::gallery::GalleryListing,
    )>,
}
#[derive(Default)]
pub(super) struct Previews {
    previews: std::collections::VecDeque<(PathBuf, std::time::SystemTime, u64, String)>,
}
impl Previews {
    pub(super) fn preview(&mut self, path: &std::path::Path) -> Option<String> {
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 512 * 1024 {
            return None;
        }
        let Ok(stamp) = meta.modified() else {
            return thumbnail(path);
        };
        if let Some((_, _, _, uri)) = self
            .previews
            .iter()
            .find(|(p, t, n, _)| p == path && *t == stamp && *n == meta.len())
        {
            return Some(uri.clone());
        }
        let uri = thumbnail(path)?;
        while self.previews.len() >= 36
            || self.previews.iter().map(|x| x.3.len()).sum::<usize>() + uri.len() > 8 * 1024 * 1024
        {
            self.previews.pop_front()?;
        }
        self.previews
            .push_back((path.to_owned(), stamp, meta.len(), uri.clone()));
        Some(uri)
    }
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Card {
    pub title: String,
    pub detail: String,
    pub thumbnail: Option<String>,
    pub asset_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Shelf {
    pub cards: Vec<Card>,
    pub more: bool,
    pub skipped: u32,
}

fn page(rows: impl Iterator<Item = Card>, offset: usize) -> Shelf {
    let mut rows = rows.skip(offset);
    let cards = rows.by_ref().take(PAGE).collect();
    Shelf {
        cards,
        more: rows.next().is_some(),
        skipped: 0,
    }
}

// Only serve the Core-managed thumbnail, never a path supplied by TSX or a
// filename from metadata. Refuse linked files and limit each response.
pub(super) fn thumbnail(path: &std::path::Path) -> Option<String> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(512 * 1024 + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > 512 * 1024 || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(data)))
}

// Only bundled Core text, no database, gallery I/O or workspace lock.
pub(super) fn style_page(section: &str, query: &str, offset: usize) -> io::Result<Shelf> {
    let versions: &[(&str, Version)] = match section {
        "style_v5" => &[("5", Version::V5)],
        "style_v45" => &[("4.5", Version::V45)],
        "style" => &[("4.5", Version::V45), ("5", Version::V5)],
        _ => return Err(Error::new(ErrorKind::InvalidInput, "未知的风格版本")),
    };
    let rows = versions.iter().copied().flat_map(|(label, version)| {
        artist_presets::matching(version, query).map(move |preset| (label, preset))
    });
    let mut rows = rows.skip(offset);
    let cards = rows
        .by_ref()
        .take(PAGE)
        .map(|(label, preset)| Card {
            title: format!("NovelAI {label}"),
            detail: preset.prompt.clone(),
            thumbnail: None,
            asset_id: None,
        })
        .collect();
    Ok(Shelf {
        cards,
        more: rows.next().is_some(),
        skipped: 0,
    })
}

#[derive(Debug, JsObject)]
pub struct CanvasOriginal {
    pub uri: String,
    pub width: u32,
    pub height: u32,
}

#[cfg(windows)]
pub(super) fn choose_reference() -> Result<String, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut path = vec![0u16; 32768];
    let filter: Vec<u16> = "图片 (PNG、JPEG、WebP)\0*.png;*.jpg;*.jpeg;*.webp\0\0".encode_utf16().collect();
    let title: Vec<u16> = "选择参考图\0".encode_utf16().collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    // The synchronous dialog borrows these buffers only until it returns.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return if unsafe { CommDlgExtendedError() } == 0 {
            Ok(String::new())
        } else {
            Err("无法打开图片选择窗口".into())
        };
    }
    let end = path.iter().position(|&c| c == 0).ok_or("路径过长")?;
    let file = std::ffi::OsString::from_wide(&path[..end]);
    url::Url::from_file_path(file).map(String::from).map_err(|_| "图片路径无效".into())
}

#[cfg(not(windows))]
pub(super) fn choose_reference() -> Result<String, String> {
    Err("请从文件夹拖入图片或从图库选图".into())
}

impl Workspace {
    pub(super) fn canvas_original(&self, asset: &str) -> io::Result<CanvasOriginal> {
        let item = Gallery::new(self.data_root()?).managed_item(asset)?;
        let uri = url::Url::from_file_path(&item.original)
            .map_err(|_| Error::new(ErrorKind::InvalidData, "原图路径不可用"))?;
        if uri.host_str().is_some() || item.width == 0 || item.height == 0 {
            return Err(Error::new(ErrorKind::InvalidData, "原图不可用"));
        }
        Ok(CanvasOriginal { uri: uri.into(), width: item.width, height: item.height })
    }

    pub(super) fn import_reference(&self, uri: &str) -> io::Result<Card> {
        let invalid = || {
            Error::new(
                ErrorKind::InvalidInput,
                "请拖入 20 MB 以内的本地 PNG、JPEG 或 WebP 图片",
            )
        };
        let url = url::Url::parse(uri).map_err(|_| invalid())?;
        if url.scheme() != "file"
            || url.host().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(invalid());
        }
        let path = url.to_file_path().map_err(|_| invalid())?;
        #[cfg(windows)]
        if !matches!(path.components().next(), Some(std::path::Component::Prefix(p))
            if matches!(p.kind(), std::path::Prefix::Disk(_)))
        {
            return Err(invalid());
        }
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() > live_image::MAX_INPUT {
            return Err(invalid());
        }
        let mut header = [0; 12];
        std::fs::File::open(&path)?.read_exact(&mut header)?;
        if !matches!(
            image::guess_format(&header),
            Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
        ) {
            return Err(invalid());
        }
        let gallery = match &self.scratch {
            Some(tmp) => Gallery::new(tmp.path().to_owned()),
            None => Gallery::local().map_err(Error::other)?,
        };
        let item = gallery
            .import(GalleryKind::Material, &path)
            .map_err(|_| invalid())?;
        Ok(Card {
            asset_id: Some(gallery.managed_id(&item)?),
            title: item.name,
            detail: format!("{} × {}", item.width, item.height),
            thumbnail: thumbnail(&item.thumbnail),
        })
    }

    pub(super) fn shelf(
        &mut self,
        section: &str,
        search: &str,
        offset: usize,
    ) -> io::Result<Shelf> {
        let query = search.trim().to_lowercase();
        match section {
            "comic" => {
                let board = self.store()?.snapshot()?.board;
                Ok(page(
                    board
                        .scenes()
                        .iter()
                        .enumerate()
                        .flat_map(|(scene, s)| {
                            s.panels
                                .iter()
                                .enumerate()
                                .map(move |(panel, note)| (scene + 1, panel + 1, note))
                        })
                        .filter(|(_, _, note)| note.to_lowercase().contains(&query))
                        .map(|(s, p, note)| Card {
                            title: format!("第 {s} 幕 · 分镜 {p}"),
                            detail: note.clone(),
                            thumbnail: None,
                            asset_id: None,
                        }),
                    offset,
                ))
            }
            "style" | "style_v5" | "style_v45" => style_page(section, &query, offset),
            "outputs" | "materials" => {
                let gallery = match &self.scratch {
                    Some(tmp) => Gallery::new(tmp.path().to_owned()),
                    None => Gallery::local().map_err(Error::other)?,
                };
                let kind = if section == "outputs" {
                    GalleryKind::Output
                } else {
                    GalleryKind::Material
                };
                let stamp = gallery.bucket_stamp(kind);
                let cache = &mut self.shelf_cache;
                let fresh = cache.listing.as_ref().is_some_and(|(key, at, _)| {
                    Some(key) == stamp.as_ref() && at.elapsed().as_secs() < 10
                });
                if !fresh {
                    cache.listing = None;
                    let listing = gallery.list(kind).map_err(Error::other)?;
                    let key = stamp.unwrap_or_else(|| (PathBuf::new(), std::time::UNIX_EPOCH));
                    cache.listing = Some((key, std::time::Instant::now(), listing));
                }
                let listing = &cache.listing.as_ref().unwrap().2;
                let previews = &mut self.preview_cache;
                let mut rows = listing
                    .items
                    .iter()
                    .filter(|item| query.is_empty() || item.name.to_lowercase().contains(&query))
                    .skip(offset);
                let cards = rows
                    .by_ref()
                    .take(PAGE)
                    .map(|item| Card {
                        asset_id: gallery.managed_id(item).ok(),
                        title: item.name.clone(),
                        detail: format!("{} × {}", item.width, item.height),
                        thumbnail: previews.preview(&item.thumbnail),
                    })
                    .collect();
                Ok(Shelf {
                    cards,
                    more: rows.next().is_some(),
                    skipped: listing.skipped as u32,
                })
            }
            _ => Err(Error::new(ErrorKind::InvalidInput, "未知的资料分类")),
        }
    }
}
