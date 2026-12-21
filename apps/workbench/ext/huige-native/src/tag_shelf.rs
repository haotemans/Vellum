//! Read-only projection of the same tag index used by CLI.
use super::{Error, ErrorKind, Workspace, io};
use huige_core::tags::{TagCatalog, TagCategory, TagOperation, TagQuery, TagResponse};
use nsh_core::prelude::*;

#[derive(Clone, JsObject)]
pub struct TagHit {
    pub name: String,
    pub token: String,
    pub translation: Option<String>,
    pub category: String,
}

impl Workspace {
    pub(super) fn search_tags(&mut self, query: &str, category: &str) -> io::Result<Vec<TagHit>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let category = if category == "all" {
            None
        } else {
            Some(
                category
                    .parse::<TagCategory>()
                    .map_err(|_| Error::new(ErrorKind::InvalidInput, "未知标签分类"))?,
            )
        };
        let path = match &self.scratch {
            Some(tmp) => tmp.path().join("databases/tags.sqlite"),
            None => TagCatalog::default_path().map_err(|_| Error::other("词库路径不可用"))?,
        };
        let catalog =
            TagCatalog::with_bundled(&path).map_err(|_| Error::other("本地标签词库不可读"))?;
        let TagResponse::Tags(rows) = catalog
            .query(TagQuery {
                operation: TagOperation::Search,
                text: query,
                category,
                limit: 25,
            })
            .map_err(|_| Error::new(ErrorKind::InvalidInput, "标签查询不合法或暂不可用"))?
        else {
            return Ok(Vec::new());
        };
        Ok(rows
            .into_iter()
            .map(|tag| TagHit {
                name: tag.name,
                token: tag.novelai_candidate,
                translation: tag.translation,
                category: match tag.category {
                    TagCategory::Artist => "artist",
                    TagCategory::Character => "character",
                    TagCategory::General => "general",
                }
                .into(),
            })
            .collect())
    }
}
