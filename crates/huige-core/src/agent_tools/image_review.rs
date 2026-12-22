//! Local, inert requests to show a manual image review. This database holds no
//! credentials, provider settings, image inputs, budget or authorization.
use crate::sync::Store;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{self, Error, ErrorKind},
    path::{Path, PathBuf},
};

pub const REQUEST_IMAGE_REVIEW: &str = "huige_request_image_review";

pub fn tool() -> Value {
    json!({"name":REQUEST_IMAGE_REVIEW,
        "description":"Request a one-image review in the local workbench for a saved prompt version. Does not send a request or charge credits.",
        "inputSchema":{"type":"object","properties":{
            "expectedVersion":{"type":"string","pattern":"^(0|[1-9][0-9]{0,18})$"},
            "requestId":{"type":"string","pattern":"^[A-Za-z0-9_-]{1,48}$"}},
            "required":["expectedVersion","requestId"],"additionalProperties":false},
        "annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Args {
    expected_version: String,
    request_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageReview {
    pub operation_id: String,
    pub expected_version: String,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn version(s: &str) -> io::Result<i64> {
    s.parse::<i64>()
        .ok()
        .filter(|n| *n >= 0 && n.to_string() == s)
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "Invalid saved prompt version"))
}
fn path(root: &Path) -> PathBuf {
    root.join("databases/studio-image-review.sqlite")
}
fn stale() -> Error {
    Error::new(ErrorKind::WouldBlock, "Read the current saved prompt again")
}
fn connect(root: &Path, flags: OpenFlags) -> io::Result<Connection> {
    let conn = Connection::open_with_flags(path(root), flags).map_err(Error::other)?;
    conn.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(Error::other)?;
    Ok(conn)
}

pub fn request(root: &Path, observed_version: i64, args: Value) -> io::Result<Value> {
    let args: Args = serde_json::from_value(args).map_err(Error::other)?;
    let expected = version(&args.expected_version)?;
    if !valid_id(&args.request_id) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "Invalid image-review request ID",
        ));
    }
    if observed_version != expected {
        return Err(stale());
    }
    let studio = Store::open_current_at(root)?;
    let head = studio.prompt_snapshot()?;
    if head.version != expected || head.positive.trim().is_empty() {
        return Err(stale());
    }
    std::fs::create_dir_all(root.join("databases"))?;
    let mut conn = connect(
        root,
        OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?;
    conn.execute_batch("CREATE TABLE IF NOT EXISTS requests(
        id TEXT PRIMARY KEY, version INTEGER NOT NULL, state TEXT NOT NULL CHECK(state IN ('pending','used','stale')));
        CREATE UNIQUE INDEX IF NOT EXISTS one_pending ON requests(state) WHERE state='pending';").map_err(Error::other)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(Error::other)?;
    let prior: Option<(i64, String)> = tx
        .query_row(
            "SELECT version,state FROM requests WHERE id=?",
            [&args.request_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(Error::other)?;
    let state = if let Some((v, state)) = prior {
        if v != expected {
            return Err(Error::new(
                ErrorKind::AlreadyExists,
                "Review ID was already used",
            ));
        }
        state
    } else {
        tx.execute(
            "UPDATE requests SET state='stale' WHERE state='pending' AND version<>?",
            [expected],
        )
        .map_err(Error::other)?;
        tx.execute(
            "INSERT INTO requests VALUES(?,?,'pending')",
            params![args.request_id, expected],
        )
        .map_err(|_| {
            Error::new(
                ErrorKind::AlreadyExists,
                "Another request is awaiting review",
            )
        })?;
        "pending".to_owned()
    };
    tx.commit().map_err(Error::other)?;
    Ok(
        json!({"status":state,"operationId":format!("mcp-review-{}",args.request_id),
        "expectedVersion":args.expected_version,"dispatched":false}),
    )
}

pub fn pending(root: &Path, expected: i64) -> io::Result<Option<ImageReview>> {
    if !path(root).try_exists()? {
        return Ok(None);
    }
    let db = connect(root, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let id: Option<String> = db
        .query_row(
            "SELECT id FROM requests WHERE state='pending' AND version=?",
            [expected],
            |r| r.get(0),
        )
        .optional()
        .map_err(Error::other)?;
    Ok(id.filter(|s| valid_id(s)).map(|id| ImageReview {
        operation_id: format!("mcp-review-{id}"),
        expected_version: expected.to_string(),
    }))
}

/// A trusted GUI invokes this only after its confirmation button, or on explicit dismissal.
pub fn close(root: &Path, operation_id: &str, expected: i64, approve: bool) -> io::Result<()> {
    let id = operation_id
        .strip_prefix("mcp-review-")
        .filter(|s| valid_id(s))
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "Invalid image-review ID"))?;
    if approve && Store::open_current_at(root)?.prompt_snapshot()?.version != expected {
        return Err(stale());
    }
    let conn = connect(root, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let state = if approve { "used" } else { "stale" };
    let n = conn
        .execute(
            "UPDATE requests SET state=? WHERE id=? AND version=? AND state='pending'",
            params![state, id, expected],
        )
        .map_err(Error::other)?;
    if n != 1 {
        return Err(Error::new(
            ErrorKind::AlreadyExists,
            "Image review is no longer pending",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::{Origin, PromptPatch};
    #[test]
    fn request_is_inert_version_bound_and_consumed_at_most_once() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        assert!(pending(root, 0)?.is_none());
        let mut studio = Store::open(&root.join("projects/storyboard.sqlite"))?;
        let args = json!({"expectedVersion":"0","requestId":"sample"});
        assert!(request(root, 1, args.clone()).is_err());
        assert!(
            request(
                root,
                0,
                json!({"expectedVersion":"0","requestId":"sample","approve":true})
            )
            .is_err()
        );
        assert_eq!(request(root, 0, args.clone())?["dispatched"], false);
        assert_eq!(request(root, 0, args.clone())?["status"], "pending");
        let review = pending(root, 0)?.unwrap();
        assert_eq!(review.operation_id, "mcp-review-sample");
        assert_eq!(review.expected_version, "0");
        assert_eq!(studio.prompt_snapshot()?.version, 0);
        close(root, &review.operation_id, 0, true)?;
        assert!(close(root, &review.operation_id, 0, true).is_err());
        assert_eq!(request(root, 0, args)?["status"], "used");
        assert!(pending(root, 0)?.is_none());
        request(root, 0, json!({"expectedVersion":"0","requestId":"stale"}))?;
        studio.patch_prompt(
            PromptPatch {
                expected_version: 0,
                positive: Some("new".into()),
                negative: None,
            },
            Origin::Gui,
        )?;
        assert!(close(root, "mcp-review-stale", 0, true).is_err());
        assert!(pending(root, 1)?.is_none());
        assert!(
            studio
                .generation_changes("local-workbench", "illustration", 0)?
                .is_empty()
        );
        Ok(())
    }
}
