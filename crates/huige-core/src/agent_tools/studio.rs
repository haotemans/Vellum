//! Explicitly scoped, read-only studio projections shared by the assistant and MCP.
use crate::{
    gallery::{Gallery, GalleryKind},
    sync::{Origin, Store, activity::Activity, comic_workspace::ComicEdit},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{io, path::Path};

const COMIC: &str = "huige_read_selected_comic_panel";
const ASSETS: &str = "huige_list_assets";
const ASSET_MARK: &str = "huige_read_asset_mark";
pub const ASSET_MARK_WRITE: &str = "huige_set_asset_mark";

pub fn asset_mark_schema(name: &str) -> Value {
    json!({"name":name, "description":"Set a published illustration's favorite and star rating at the observed mark revision.",
        "inputSchema":{"type":"object","additionalProperties":false,
            "properties":{"assetId":{"type":"string","maxLength":64},"favorite":{"type":"boolean"},
                "stars":{"type":"integer","minimum":0,"maximum":5},
                "expectedVersion":{"type":"string","pattern":"^(0|[1-9][0-9]{0,18})$"}},
            "required":["assetId","favorite","stars","expectedVersion"]},
        "annotations":{"readOnlyHint":false,"destructiveHint":false,"openWorldHint":false}})
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AssetMarkEdit {
    pub asset_id: String,
    pub favorite: bool,
    pub stars: u32,
    pub expected_version: String,
}

pub fn validate_asset_mark(args: Value) -> io::Result<AssetMarkEdit> {
    let edit: AssetMarkEdit = serde_json::from_value(args).map_err(io::Error::other)?;
    let valid_version = edit
        .expected_version
        .parse::<i64>()
        .ok()
        .is_some_and(|n| n >= 0 && n.to_string() == edit.expected_version);
    if !valid_version || edit.stars > 5 || !crate::gallery::mount::valid_managed_id(&edit.asset_id)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid asset mark",
        ));
    }
    Ok(edit)
}

/// A host authorizes the write; the model and RPC arguments cannot set origin.
pub fn apply_asset_mark(root: &Path, args: Value, origin: Origin) -> io::Result<Value> {
    let source = match origin {
        Origin::Agent => "agent",
        Origin::Mcp => "mcp",
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Asset mark grant required",
            ));
        }
    };
    let edit = validate_asset_mark(args)?;
    let db = Store::open_current_at(root)?;
    if db
        .generation_source("local-workbench", "illustration", &edit.asset_id)?
        .is_none()
    {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Asset is not a published illustration",
        ));
    }
    let expected = edit
        .expected_version
        .parse::<i64>()
        .map_err(io::Error::other)?;
    let version = Activity::open(root)?.mark(
        &db,
        &edit.asset_id,
        edit.favorite,
        edit.stars,
        expected,
        source,
    )?;
    Ok(
        json!({"id":edit.asset_id,"favorite":edit.favorite,"stars":edit.stars,"version":version.to_string()}),
    )
}
pub const COMIC_NOTE_WRITE: &str = "huige_save_selected_comic_note";

pub fn comic_note_write_tool() -> Value {
    json!({
        "name":COMIC_NOTE_WRITE,
        "description":"Update only the note on the selected comic panel at the last observed version.",
        "inputSchema":{"type":"object","properties":{
            "expectedVersion":{"type":"string","pattern":"^(0|[1-9][0-9]{0,18})$"},
            "panelId":{"type":"string","maxLength":64},
            "note":{"type":"string","maxLength":2000}},
            "required":["expectedVersion","panelId","note"],"additionalProperties":false},
        "annotations":{"readOnlyHint":false,"destructiveHint":true,"openWorldHint":false}
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct NoteEdit {
    expected_version: String,
    panel_id: String,
    note: String,
}

/// Only a trusted host can invoke this write after checking its own grant.
/// Confirmed internal edits use the same Store transaction and undo semantics.
pub fn save_observed_comic_note(
    root: &Path,
    seen: &(String, String),
    args: &Value,
) -> io::Result<Value> {
    apply_panel_note(root, seen, args, Origin::Mcp)
}

pub fn validate_panel_note(seen: &(String, String), args: &Value) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "Invalid comic note arguments");
    let note: NoteEdit = serde_json::from_value(args.clone()).map_err(|_| invalid())?;
    let version: i64 = note.expected_version.parse().map_err(|_| invalid())?;
    if version < 0
        || version.to_string() != note.expected_version
        || !crate::project::valid_id(&note.panel_id)
        || note.note.chars().count() > 2000
        || note
            .note
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(invalid());
    }
    if seen.0 != note.expected_version || seen.1 != note.panel_id {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "Read the selected panel again",
        ));
    }
    Ok(())
}

pub fn apply_panel_note(root: &Path, seen: &(String,String), args: &Value, origin: Origin) -> io::Result<Value> {
    validate_panel_note(seen, args)?;
    let note: NoteEdit = serde_json::from_value(args.clone())?;
    let version = note.expected_version.parse().map_err(io::Error::other)?;
    let mut db = Store::open_current_at(root)?;
    let (state, undo) = db.comic_edit(
        version,
        ComicEdit::SaveNote {
            id: note.panel_id,
            text: note.note,
        },
        origin,
    )?;
    let mut result = comic_projection(state);
    result["undoVersion"] = json!(undo.map(|v| v.to_string()));
    Ok(result)
}

pub fn selected_comic_observation(data: &Value) -> Option<(String, String)> {
    Some((
        data["version"].as_str()?.into(),
        data["panel"]["id"].as_str()?.into(),
    ))
}

fn comic_projection(state: crate::sync::Snapshot) -> Value {
    let panel = state.selected_story_note().map(|(scene, panel, note)| {
        json!({"scene":scene,"panel":panel,"id":state.board.panel_id(scene-1,panel-1),
            "note":note.chars().take(2000).collect::<String>(),
            "noteTruncated":note.chars().nth(2000).is_some()})
    });
    json!({"panel":panel,"version":state.version.to_string()})
}
const MAX_PAGE: usize = 12;
const MAX_OFFSET: usize = 10_000;

pub fn studio_read_tools() -> [Value; 3] {
    let tool = |name, description, properties, required| {
        json!({
            "name":name,"description":description,
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}
        })
    };
    [
        tool(
            COMIC,
            "Read the selected saved comic panel, or null if no panel is selected.",
            json!({}),
            json!([]),
        ),
        tool(
            ASSETS,
            "List metadata for local materials or generated images; never returns paths or image contents.",
            json!({"kind":{"type":"string","enum":["material","output"]},
                "offset":{"type":"integer","minimum":0,"maximum":MAX_OFFSET}}),
            json!(["kind"]),
        ),
        tool(
            ASSET_MARK,
            "Read a published illustration's favorite, stars and mark version.",
            json!({"assetId":{"type":"string","maxLength":64}}),
            json!(["assetId"]),
        ),
    ]
}

pub fn is_studio_read_tool(name: &str) -> bool {
    matches!(name, COMIC | ASSETS | ASSET_MARK)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssetQuery {
    kind: AssetKind,
    #[serde(default)]
    offset: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum AssetKind {
    Material,
    Output,
}

/// The root is supplied by the host, never by the model or MCP arguments.
pub fn studio_read_call(root: &Path, name: &str, args: &Value) -> io::Result<Value> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "Invalid studio tool arguments");
    match name {
        COMIC if args.as_object().is_some_and(|obj| obj.is_empty()) => {
            let Some(state) = Store::saved_snapshot_at(root)? else {
                return Ok(json!({"panel":null,"version":null}));
            };
            Ok(comic_projection(state))
        }
        ASSET_MARK if args.as_object().is_some_and(|obj| obj.len() == 1) => {
            let id = args["assetId"].as_str().ok_or_else(invalid)?;
            let db = Store::open_current_at(root)?;
            Activity::published_mark(root, &db, id)
        }
        ASSETS => {
            let q: AssetQuery = serde_json::from_value(args.clone()).map_err(|_| invalid())?;
            if q.offset > MAX_OFFSET {
                return Err(invalid());
            }
            let kind = match q.kind {
                AssetKind::Material => GalleryKind::Material,
                AssetKind::Output => GalleryKind::Output,
            };
            let gallery = Gallery::new(root.to_owned());
            let listing = gallery.list(kind).map_err(io::Error::other)?;
            let mut page = listing.items.into_iter().skip(q.offset);
            let items: Vec<_> = page.by_ref().take(MAX_PAGE).map(|item|
                json!({"id":gallery.managed_id(&item).ok(),
                    "name":item.name.chars().filter(|c| !c.is_control()).take(128).collect::<String>(),
                    "width":item.width,"height":item.height,"importedMs":item.imported_ms})).collect();
            let next = (q.offset + items.len() <= MAX_OFFSET && page.next().is_some())
                .then_some(q.offset + items.len());
            Ok(json!({"items":items,"nextOffset":next,"skipped":listing.skipped}))
        }
        _ => Err(invalid()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_reads_share_selected_state_and_do_not_create_a_database() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let db_path = root.join("projects/storyboard.sqlite");
        assert_eq!(
            studio_read_call(root, COMIC, &json!({}))?["panel"],
            Value::Null
        );
        assert!(!db_path.exists());
        let mut db = Store::open(&db_path)?;
        let (added, _) = db.comic_edit(0, ComicEdit::AddPanel, Origin::Gui)?;
        let id = added.board.panel_id(0, 0).unwrap();
        let (saved, _) = db.comic_edit(
            added.version,
            ComicEdit::SaveNote {
                id: id.clone(),
                text: "selected panel".into(),
            },
            Origin::Gui,
        )?;
        let result = studio_read_call(root, COMIC, &json!({}))?;
        assert_eq!(result["version"], saved.version.to_string());
        assert_eq!(result["panel"]["id"], id);
        assert_eq!(result["panel"]["note"], "selected panel");
        let image = root.join("asset.png");
        image::RgbImage::new(3, 2)
            .save(&image)
            .map_err(io::Error::other)?;
        let gallery = Gallery::new(root.to_owned());
        let item = gallery
            .import(GalleryKind::Material, &image)
            .map_err(io::Error::other)?;
        let assets = studio_read_call(root, ASSETS, &json!({"kind":"material"}))?;
        let row = &assets["items"][0];
        assert_eq!(row["id"], gallery.managed_id(&item)?);
        assert_eq!(row["name"], "asset.png");
        assert_eq!(row["width"], 3);
        assert!(row.get("original").is_none());
        assert!(row.get("thumbnail").is_none());
        assert_eq!(assets["nextOffset"], Value::Null);
        assert!(studio_read_call(root, COMIC, &json!({"scene":1})).is_err());
        assert!(
            studio_read_call(root, ASSETS, &json!({"kind":"material","path":"other"})).is_err()
        );
        assert!(studio_read_call(root, ASSETS, &json!({"kind":"output","offset":10001})).is_err());
        Ok(())
    }
}
