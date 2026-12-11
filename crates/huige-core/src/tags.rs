use rusqlite::{Connection, OpenFlags, Row, params};
use serde::Serialize;
use std::{
    env, fmt, fs, io,
    path::{Path, PathBuf},
    str::FromStr,
    time::Duration,
};

const SCHEMA_VERSION: u32 = 1;
const RESULT_COLUMNS: &str = "
    t.category, t.name, t.novelai_candidate, t.post_count, t.static_count,
    t.translation, t.wiki_url, t.id";
const ORDER: &str = "
    CASE t.category WHEN 'artists' THEN 0 WHEN 'characters' THEN 1 ELSE 2 END,
    coalesce(t.post_count, -1) DESC, t.name";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TagCategory {
    Artist,
    Character,
    General,
}

impl TagCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Artist => "画师",
            Self::Character => "角色",
            Self::General => "通用",
        }
    }

    fn storage_key(self) -> &'static str {
        match self {
            Self::Artist => "artists",
            Self::Character => "characters",
            Self::General => "general",
        }
    }
}

impl FromStr for TagCategory {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "artist" | "artists" => Ok(Self::Artist),
            "character" | "characters" => Ok(Self::Character),
            "general" => Ok(Self::General),
            _ => Err("标签分类应为 artist、character 或 general"),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Tag {
    pub category: TagCategory,
    pub name: String,
    pub novelai_candidate: String,
    pub post_count: Option<i64>,
    pub static_count: Option<i64>,
    pub translation: Option<String>,
    pub wiki_url: Option<String>,
    pub aliases: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptFormat {
    NovelAi,
    Danbooru,
}

impl Tag {
    pub fn prompt(&self, format: PromptFormat, weight: Option<f32>) -> Result<String, TagError> {
        let token = match format {
            PromptFormat::NovelAi => &self.novelai_candidate,
            PromptFormat::Danbooru => &self.name,
        };
        match weight {
            None | Some(1.0) => Ok(token.clone()),
            Some(w) if !w.is_finite() || w <= 0.0 => Err(TagError::InvalidWeight),
            Some(w) if format == PromptFormat::NovelAi && !token.contains("::") => {
                Ok(format!("{w}::{token}::"))
            }
            Some(_) => Err(TagError::UnsupportedWeight),
        }
    }
}

pub fn append_to_prompt(prompt: &str, tag: &str) -> String {
    let existing = prompt.trim_end();
    let separator = if existing.is_empty() {
        ""
    } else if existing.ends_with(',') {
        " "
    } else {
        ", "
    };
    format!("{existing}{separator}{tag}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagOperation {
    Search,
    Resolve,
    Translate,
    Validate,
    Related,
}

pub struct TagQuery<'a> {
    pub operation: TagOperation,
    pub text: &'a str,
    pub category: Option<TagCategory>,
    pub limit: usize,
}

#[derive(Debug, Serialize)]
pub struct TagTranslation {
    pub category: TagCategory,
    pub name: String,
    pub translation: Option<String>,
    pub aliases: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "result", content = "data", rename_all = "snake_case")]
pub enum TagResponse {
    Tags(Vec<Tag>),
    Translations(Vec<TagTranslation>),
    Exists(bool),
}

#[derive(Debug)]
pub enum TagError {
    Missing(PathBuf),
    NoDataDirectory,
    UnsupportedSchema(u32),
    InvalidDatabase,
    QueryTooLong,
    InvalidWeight,
    UnsupportedWeight,
    Io(io::Error),
    Sql(rusqlite::Error),
}

impl fmt::Display for TagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(path) => write!(f, "未安装标签词库（{}）", path.display()),
            Self::NoDataDirectory => f.write_str("无法确定词库目录，请设置 HUIGE_TAG_DB"),
            Self::UnsupportedSchema(version) => {
                write!(f, "标签词库版本 {version} 不受支持，请更新词库")
            }
            Self::InvalidDatabase => f.write_str("标签词库完整性校验失败"),
            Self::QueryTooLong => f.write_str("标签查询最多 128 个字符"),
            Self::InvalidWeight => f.write_str("标签权重须为有限正数"),
            Self::UnsupportedWeight => f.write_str("当前标签或模型格式未配置数字权重语法"),
            Self::Io(error) => error.fmt(f),
            Self::Sql(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for TagError {}

impl From<io::Error> for TagError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<rusqlite::Error> for TagError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sql(error)
    }
}

pub struct TagCatalog {
    db: Connection,
}

impl TagCatalog {
    pub fn default_path() -> Result<PathBuf, TagError> {
        if let Some(path) = env::var_os("HUIGE_TAG_DB").filter(|path| !path.is_empty()) {
            return Ok(PathBuf::from(path));
        }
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
        Ok(root
            .ok_or(TagError::NoDataDirectory)?
            .join("Huige/databases/tags.sqlite"))
    }

    pub fn open(path: &Path) -> Result<Self, TagError> {
        if !path.is_file() {
            return Err(TagError::Missing(path.to_owned()));
        }
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.pragma_update(None, "trusted_schema", false)?;
        let version = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != SCHEMA_VERSION {
            return Err(TagError::UnsupportedSchema(version));
        }
        Ok(Self { db })
    }

    pub fn install(source: &Path, destination: &Path) -> Result<(), TagError> {
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut input = fs::File::open(source)?;
        fs::create_dir_all(parent)?;
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        io::copy(&mut input, &mut staged)?;
        staged.as_file().sync_all()?;
        drop(input);
        {
            let catalog = Self::open(staged.path())?;
            let result: String = catalog
                .db
                .query_row("PRAGMA quick_check", [], |row| row.get(0))?;
            if result != "ok" {
                return Err(TagError::InvalidDatabase);
            }
            catalog.db.prepare(
                "SELECT t.name, a.label, s.rowid FROM tags t, aliases a, tag_search s LIMIT 0",
            )?;
            let count: u32 =
                catalog
                    .db
                    .query_row("SELECT count(DISTINCT category) FROM tags", [], |row| {
                        row.get(0)
                    })?;
            if count != 3 {
                return Err(TagError::InvalidDatabase);
            }
        }
        staged.persist(destination).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn query(&self, query: TagQuery<'_>) -> Result<TagResponse, TagError> {
        let text = query.text.trim();
        if text.chars().count() > 128 {
            return Err(TagError::QueryTooLong);
        }
        let key = lookup_key(text);
        let category = query.category.map(TagCategory::storage_key);
        let limit = query.limit.min(100) as u32;
        match query.operation {
            TagOperation::Search => {
                Ok(TagResponse::Tags(self.search(&key, category, limit, true)?))
            }
            TagOperation::Resolve => Ok(TagResponse::Tags(
                self.search(&key, category, limit, false)?,
            )),
            TagOperation::Validate => Ok(TagResponse::Exists(
                !self.search(&key, category, 1, false)?.is_empty(),
            )),
            TagOperation::Translate => {
                let tags = self.search(&key, category, limit, false)?;
                Ok(TagResponse::Translations(
                    tags.into_iter()
                        .map(|tag| TagTranslation {
                            category: tag.category,
                            name: tag.name,
                            translation: tag.translation,
                            aliases: tag.aliases,
                        })
                        .collect(),
                ))
            }
            TagOperation::Related => Ok(TagResponse::Tags(self.related(&key, category, limit)?)),
        }
    }

    fn search(
        &self,
        key: &str,
        category: Option<&str>,
        limit: u32,
        partial: bool,
    ) -> Result<Vec<Tag>, TagError> {
        if key.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        // Quote the input as an FTS phrase. The user's punctuation is never FTS syntax.
        let fts_query = format!("\"{}\"*", key.replace('"', "\"\""));
        let fts = if partial {
            "UNION ALL SELECT rowid, 2 FROM tag_search WHERE tag_search MATCH ?4"
        } else {
            ""
        };
        let exclusion = if partial {
            "CASE WHEN t.base_key IS NULL AND t.parent_key IS NULL THEN 0 ELSE 1 END,"
        } else {
            ""
        };
        let sql = format!(
            "WITH candidates(id, rank) AS (
                SELECT id, 0 FROM tags WHERE lookup_key = ?1
                UNION ALL SELECT tag_id, 1 FROM aliases WHERE lookup_key = ?1
                {fts}
            )
            SELECT {RESULT_COLUMNS}
            FROM (SELECT id, min(rank) AS rank FROM candidates GROUP BY id) c
            JOIN tags t ON t.id = c.id
            WHERE ?2 IS NULL OR t.category = ?2
            ORDER BY c.rank, {exclusion} {ORDER}
            LIMIT ?3"
        );
        if partial {
            self.read_tags(&sql, params![key, category, limit, fts_query])
        } else {
            self.read_tags(&sql, params![key, category, limit])
        }
    }

    fn related(&self, key: &str, category: Option<&str>, limit: u32) -> Result<Vec<Tag>, TagError> {
        let sql = format!(
            "WITH seed AS (
                SELECT id, category, lookup_key, parent_key, base_key
                FROM tags WHERE lookup_key = ?1 AND (?2 IS NULL OR category = ?2)
            ),
            relatives AS (
                SELECT t.id FROM seed s JOIN tags t
                    ON t.category = s.category AND t.lookup_key IN (s.parent_key, s.base_key) AND t.id <> s.id
                UNION
                SELECT t.id FROM seed s JOIN tags t
                    ON t.category = s.category AND t.parent_key = s.lookup_key AND t.id <> s.id
                UNION
                SELECT t.id FROM seed s JOIN tags t
                    ON t.category = s.category AND t.base_key = s.lookup_key AND t.id <> s.id
            )
            SELECT {RESULT_COLUMNS} FROM relatives r JOIN tags t ON t.id = r.id
            ORDER BY {ORDER} LIMIT ?3"
        );
        self.read_tags(&sql, params![key, category, limit])
    }

    fn read_tags(
        &self,
        sql: &str,
        parameters: impl rusqlite::Params,
    ) -> Result<Vec<Tag>, TagError> {
        let mut list = self.db.prepare(sql)?;
        let mut aliases = self
            .db
            .prepare_cached("SELECT label FROM aliases WHERE tag_id=?1 ORDER BY lookup_key")?;
        let mut rows = list.query(parameters)?;
        let mut results = Vec::new();
        while let Some(row) = rows.next()? {
            let mut tag = read_tag(row)?;
            tag.aliases = aliases
                .query_map([row.get::<_, i64>(7)?], |alias| alias.get(0))?
                .collect::<Result<_, _>>()?;
            results.push(tag);
        }
        Ok(results)
    }
}

fn lookup_key(name: &str) -> String {
    let words = name
        .split(|c: char| c == '_' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    if words.is_empty() {
        name.trim().to_ascii_lowercase()
    } else {
        words.join(" ").to_ascii_lowercase()
    }
}

fn read_tag(row: &Row<'_>) -> Result<Tag, TagError> {
    let category: String = row.get(0)?;
    Ok(Tag {
        category: category.parse().map_err(|_| TagError::InvalidDatabase)?,
        name: row.get(1)?,
        novelai_candidate: row.get(2)?,
        post_count: row.get(3)?,
        static_count: row.get(4)?,
        translation: row.get(5)?,
        wiki_url: row.get(6)?,
        aliases: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(path: &Path) {
        let db = Connection::open(path).unwrap();
        db.execute_batch(include_str!("tag_schema.sql")).unwrap();
        db.pragma_update(None, "user_version", SCHEMA_VERSION)
            .unwrap();
        db.execute_batch("
            INSERT INTO tags VALUES
                (1, 'artists', 'test_artist_(p)', 'test artist (p)', 'test artist (p)', 22, NULL, '测试画师', NULL, NULL, NULL),
                (2, 'characters', 'test_character', 'test character', 'test character', 99, NULL, NULL, NULL, NULL, NULL),
                (3, 'characters', 'test_character_(costume)', 'test character (costume)', 'test character (costume)', 100, NULL, NULL, 'test character', 'test character', NULL),
                (4, 'general', '!', '!', '!', 5, NULL, NULL, NULL, NULL, NULL);
            INSERT INTO aliases VALUES
                (1, '测试画师', '测试画师'), (2, '测试角色', '测试角色'), (3, '测试角色', '测试角色');
            INSERT INTO tag_search(rowid,name,labels) VALUES
                (1, 'test artist (p)', '测试画师'), (2, 'test character', '测试角色'),
                (3, 'test character (costume)', '测试角色'), (4, '!', '');
        ").unwrap();
    }

    fn query<'a>(
        operation: TagOperation,
        text: &'a str,
        category: Option<TagCategory>,
    ) -> TagQuery<'a> {
        TagQuery {
            operation,
            text,
            category,
            limit: 8,
        }
    }

    fn matches(db: &TagCatalog, query: TagQuery<'_>) -> Vec<Tag> {
        let TagResponse::Tags(tags) = db.query(query).unwrap() else {
            panic!("expected tags")
        };
        tags
    }

    #[test]
    fn local_index_searches_filters_and_resolves_related_tags() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite");
        fixture(&path);
        let db = TagCatalog::open(&path).unwrap();
        let artist = matches(
            &db,
            query(TagOperation::Search, "Artist (p", Some(TagCategory::Artist)),
        );
        assert_eq!(artist[0].name, "test_artist_(p)");
        assert_eq!(artist[0].post_count, Some(22));
        assert_eq!(artist[0].static_count, None);
        let by_alias = matches(&db, query(TagOperation::Search, "测试角色", None));
        assert_eq!(by_alias[0].name, "test_character");
        assert_eq!(by_alias.len(), 2);
        let by_symbol = matches(&db, query(TagOperation::Search, "!", None));
        assert_eq!(by_symbol[0].name, "!");
        assert!(matches(&db, query(TagOperation::Search, r#"" OR *"#, None)).is_empty());
        let direct = matches(&db, query(TagOperation::Resolve, "TEST ARTIST (p)", None));
        assert_eq!(direct[0].aliases, ["测试画师"]);
        let related = matches(
            &db,
            query(
                TagOperation::Related,
                "test_character",
                Some(TagCategory::Character),
            ),
        );
        assert_eq!(related[0].name, "test_character_(costume)");
        assert!(matches!(
            db.query(query(TagOperation::Validate, "missing", None))
                .unwrap(),
            TagResponse::Exists(false)
        ));
        let TagResponse::Translations(translations) = db
            .query(query(TagOperation::Translate, "测试画师", None))
            .unwrap()
        else {
            panic!("expected translations")
        };
        assert_eq!(translations[0].translation.as_deref(), Some("测试画师"));
    }

    #[test]
    fn invalid_update_keeps_previous_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.sqlite");
        let destination = dir.path().join("installed/tags.sqlite");
        fixture(&source);
        TagCatalog::install(&source, &destination).unwrap();
        let invalid = dir.path().join("invalid.sqlite");
        let _ = Connection::open(&invalid).unwrap();
        assert!(TagCatalog::install(&invalid, &destination).is_err());
        let db = TagCatalog::open(&destination).unwrap();
        assert!(matches!(
            db.query(query(TagOperation::Validate, "test_artist_(p)", None))
                .unwrap(),
            TagResponse::Exists(true)
        ));
    }

    #[test]
    fn preserves_canonical_tag_and_formats_model_candidate() {
        let tag = Tag {
            category: TagCategory::Artist,
            name: "ask_(askzy)".into(),
            novelai_candidate: "ask (askzy)".into(),
            post_count: None,
            static_count: None,
            translation: None,
            wiki_url: None,
            aliases: vec![],
        };
        assert_eq!(
            tag.prompt(PromptFormat::Danbooru, None).unwrap(),
            "ask_(askzy)"
        );
        assert_eq!(
            tag.prompt(PromptFormat::NovelAi, None).unwrap(),
            "ask (askzy)"
        );
        assert_eq!(
            tag.prompt(PromptFormat::NovelAi, Some(1.2)).unwrap(),
            "1.2::ask (askzy)::"
        );
        assert!(tag.prompt(PromptFormat::Danbooru, Some(1.2)).is_err());
        assert!(tag.prompt(PromptFormat::NovelAi, Some(f32::NAN)).is_err());
        assert_eq!(
            append_to_prompt("1girl, ", &tag.novelai_candidate),
            "1girl, ask (askzy)"
        );
        assert_eq!(append_to_prompt(" ", &tag.novelai_candidate), "ask (askzy)");
    }
}
