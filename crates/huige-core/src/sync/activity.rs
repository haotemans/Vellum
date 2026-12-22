//! Local projections. Generation records and published asset links remain authoritative.
use super::Store;
use super::generation::GenerationIntent;
use crate::{model::CostUnit, novelai_prompt::editable_artists};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, Error},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct Activity(Connection);
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn artists(prompt: &str) -> Vec<Value> {
    let normalized = prompt
        .replace("Artist:", "artist:")
        .replace("ARTIST:", "artist:");
    editable_artists(&normalized, |_| false)
        .into_iter()
        .filter_map(|entry| {
            let name = entry
                .tag
                .strip_prefix("artist:")?
                .replace('_', " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            if name.is_empty() || !entry.weight.is_finite() {
                return None;
            }
            Some(json!({"name":name,"weight":entry.weight,"raw":&prompt[entry.range]}))
        })
        .collect()
}
fn timestamp(id: &str) -> Option<i64> {
    let mut parts = id.strip_prefix("gui-")?.split('-');
    let time = i64::from_str_radix(parts.next()?, 36).ok()?;
    parts.next()?;
    parts.next()?;
    (time >= 1_600_000_000_000 && time <= now_ms() + 60_000).then_some(time)
}
// Positions refer only to this snapshot, in images.flatMap(image => image.works) order.
fn style_index(images: &[Value]) -> Value {
    #[derive(Default)]
    struct Ranking {
        ids: HashMap<String, usize>,
        rows: Vec<(String, Vec<usize>)>,
    }
    impl Ranking {
        fn add(&mut self, key: &str, range: std::ops::Range<usize>) {
            let i = match self.ids.get(key) {
                Some(i) => *i,
                None => {
                    let i = self.rows.len();
                    self.ids.insert(key.into(), i);
                    self.rows.push((key.into(), Vec::new()));
                    i
                }
            };
            self.rows[i].1.extend(range);
        }
        fn sorted(mut self) -> Vec<(String, Vec<usize>)> {
            self.rows
                .sort_by_key(|(_, ids)| std::cmp::Reverse(ids.len()));
            self.rows
        }
    }
    let mut single = Ranking::default();
    let mut groups = Ranking::default();
    let mut pos = 0;
    for image in images {
        let count = image["works"].as_array().map_or(0, Vec::len);
        if count == 0 {
            continue;
        }
        let range = pos..pos + count;
        pos += count;
        let mut names: Vec<_> = image["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .collect();
        names.sort_unstable_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        names.dedup();
        for name in &names {
            single.add(name, range.clone());
        }
        if names.len() > 1 {
            groups.add(&json!(names).to_string(), range);
        }
    }
    json!({"single":single.sorted(),"groups":groups.sorted()})
}
impl Activity {
    pub fn indexed_snapshot(&self, store: &Store) -> io::Result<Value> {
        let mut data = self.snapshot(store)?;
        data["styles"] = style_index(
            data["images"]
                .as_array()
                .ok_or_else(|| Error::other("missing images"))?,
        );
        Ok(data)
    }

    pub fn open(root: &Path) -> io::Result<Self> {
        let dir = root.join("databases");
        std::fs::create_dir_all(&dir)?;
        let db = Connection::open(dir.join("activity.sqlite")).map_err(Error::other)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS calls(seq INTEGER PRIMARY KEY,operation TEXT UNIQUE,at_ms INTEGER NOT NULL,elapsed INTEGER NOT NULL,model TEXT NOT NULL,result TEXT NOT NULL,tools INTEGER,tokens INTEGER);
        CREATE TABLE IF NOT EXISTS marks(seq INTEGER PRIMARY KEY,asset TEXT NOT NULL,fav INTEGER NOT NULL,stars INTEGER NOT NULL,at_ms INTEGER NOT NULL,origin TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS mark_asset ON marks(asset,seq);").map_err(Error::other)?;
        Ok(Self(db))
    }
    pub fn record_image(&self, id: &str, at: i64, elapsed: u64, error: &str) -> io::Result<()> {
        self.0
            .execute(
                "INSERT INTO calls(operation,at_ms,elapsed,model,result) VALUES(?,?,?,'',?)",
                params![id, at, elapsed as i64, error],
            )
            .map_err(Error::other)?;
        Ok(())
    }
    pub fn record_agent(
        &self,
        at: i64,
        elapsed: u64,
        model: &str,
        result: &str,
        tools: u32,
        tokens: Option<u64>,
    ) -> io::Result<()> {
        self.0
            .execute(
                "INSERT INTO calls(at_ms,elapsed,model,result,tools,tokens) VALUES(?,?,?,?,?,?)",
                params![
                    at,
                    elapsed as i64,
                    model,
                    result,
                    tools,
                    tokens.and_then(|n| i64::try_from(n).ok())
                ],
            )
            .map_err(Error::other)?;
        Ok(())
    }
    pub(crate) fn published_mark(root: &Path, store: &Store, asset: &str) -> io::Result<Value> {
        if store.generation_source("local-workbench", "illustration", asset)?.is_none() {
            return Err(Error::new(io::ErrorKind::NotFound, "Asset is not a published illustration"));
        }
        let path = root.join("databases/activity.sqlite");
        let current = if path.try_exists()? {
            let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(Error::other)?;
            conn.busy_timeout(std::time::Duration::from_millis(250)).map_err(Error::other)?;
            conn.query_row("SELECT fav,stars,seq FROM marks WHERE asset=? ORDER BY seq DESC LIMIT 1",
                [asset], |r| Ok((r.get::<_,bool>(0)?, r.get::<_,u32>(1)?, r.get::<_,i64>(2)?)))
                .optional().map_err(Error::other)?
        } else { None };
        let (fav, stars, version) = current.unwrap_or((false,0,0));
        Ok(json!({"id":asset,"favorite":fav,"stars":stars,"version":version.to_string()}))
    }

    pub fn mark(
        &mut self,
        store: &Store,
        asset: &str,
        fav: bool,
        stars: u32,
        expected: i64,
        origin: &str,
    ) -> io::Result<i64> {
        if stars > 5
            || !matches!(origin, "gui" | "cli" | "agent" | "mcp")
            || store
                .generation_source("local-workbench", "illustration", asset)?
                .is_none()
        {
            return Err(Error::other("无效作品或评分"));
        }
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(Error::other)?;
        let current: i64 = tx
            .query_row(
                "SELECT coalesce(max(seq),0) FROM marks WHERE asset=?",
                [asset],
                |r| r.get(0),
            )
            .map_err(Error::other)?;
        if expected != current {
            return Err(Error::new(
                io::ErrorKind::InvalidInput,
                "评分已变化，请刷新后重试",
            ));
        }
        tx.execute(
            "INSERT INTO marks(asset,fav,stars,at_ms,origin) VALUES(?,?,?,?,?)",
            params![asset, fav, stars, now_ms(), origin],
        )
        .map_err(Error::other)?;
        let version = tx.last_insert_rowid();
        tx.commit().map_err(Error::other)?;
        Ok(version)
    }
    pub fn snapshot(&self, store: &Store) -> io::Result<Value> {
        let tx = self.0.unchecked_transaction().map_err(Error::other)?;
        let mut calls = HashMap::new();
        let mut agents = Vec::new();
        let mut stmt=tx.prepare("SELECT operation,at_ms,elapsed,model,result,tools,tokens FROM calls ORDER BY seq DESC").map_err(Error::other)?;
        for row in stmt.query_map([],|r|Ok((r.get::<_,Option<String>>(0)?,json!({
            "time":r.get::<_,i64>(1)?,"ms":r.get::<_,i64>(2)?,"model":r.get::<_,String>(3)?,
            "result":r.get::<_,String>(4)?,"tools":r.get::<_,Option<u32>>(5)?,"tokens":r.get::<_,Option<i64>>(6)?
        })))).map_err(Error::other)? {
            let (id,data)=row.map_err(Error::other)?;
            if let Some(id)=id {calls.insert(id,data);}else{agents.push(data)}
        }
        let mut marks = HashMap::new();
        let mut stmt=tx.prepare("SELECT asset,fav,stars,seq FROM marks WHERE seq IN (SELECT max(seq) FROM marks GROUP BY asset)").map_err(Error::other)?;
        for row in stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,json!({"fav":r.get::<_,bool>(1)?,"stars":r.get::<_,u32>(2)?,"version":r.get::<_,i64>(3)?.to_string()})))).map_err(Error::other)?{
            let (id,m)=row.map_err(Error::other)?;marks.insert(id,m);
        }
        let mut images = Vec::new();
        let mut stmt=store.0.prepare("SELECT i.payload,i.state,i.charged,d.details,
            (SELECT json_group_array(managed_id) FROM generation_outputs WHERE operation_id=i.operation_id AND managed_id IS NOT NULL)
            FROM generation_intents i LEFT JOIN generation_details d USING(operation_id)
            WHERE i.project_id='local-workbench' AND i.session_id='illustration' ORDER BY i.rowid DESC").map_err(Error::other)?;
        let mut pools = HashMap::new();
        for row in stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(Error::other)?
        {
            let (payload, state, paid, details, ids) = row.map_err(Error::other)?;
            let order: GenerationIntent = serde_json::from_str(&payload)?;
            let id = order.key.operation_id;
            let d: Value = serde_json::from_str(details.as_deref().unwrap_or("{}"))?;
            let log = calls.remove(&id).unwrap_or(Value::Null);
            let channel = match d["channel"].as_str() {
                Some("direct") => "官方",
                Some("relay") => "中转",
                _ => "未记录",
            };
            let unit = if order.quote.unit == CostUnit::UsdMicros {
                "微美元".to_owned()
            } else {
                let next = pools.len() + 1;
                format!(
                    "积分 · 账户 {}",
                    pools.entry(order.credit_pool).or_insert(next)
                )
            };
            let outputs: Vec<String> = serde_json::from_str(&ids)?;
            let works: Vec<_> = outputs
                .into_iter()
                .map(|asset| json!({"id":asset,"mark":marks.get(&asset)}))
                .collect();
            images.push(json!({"id":id,"time":log["time"].as_i64().or_else(||timestamp(&id)),
                "model":order.model_id,"service":d["service"],"channel":channel,"state":state,
                "ms":log["ms"],"error":log["result"],"paid":paid.map(|v|v.to_string()),"cap":order.quote.amount.to_string(),"unit":unit,
                "artists":artists(&order.positive),"works":works,"width":d["width"],"height":d["height"],"steps":d["steps"]}));
        }
        Ok(json!({"images":images,"agents":agents}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rankings_preserve_work_positions_and_deduplicate() {
        let data = json!([
          {"works":[],"artists":[{"name":"unused"}]},
          {"works":[{}],"artists":[]},
          {"works":[{},{}],"artists":[{"name":"b"},{"name":"a"},{"name":"a"}]},
          {"works":[{}],"artists":[{"name":"a"},{"name":"b"}]},
          {"works":[{}],"artists":[{"name":"b"}]}
        ]);
        let index = style_index(data.as_array().unwrap());
        assert_eq!(
            index["single"],
            json!([["b", [1, 2, 3, 4]], ["a", [1, 2, 3]]])
        );
        assert_eq!(index["groups"], json!([[r#"["a","b"]"#, [1, 2, 3]]]));
    }
    #[test]
    fn explicit_artists_keep_real_weights_and_source() {
        let a = artists("0.80::artist:chen_bin::, artist:Alice, 1girl, masterpiece");
        assert_eq!(a.len(), 2);
        assert_eq!(a[0]["name"], "chen bin");
        assert_eq!(a[0]["raw"], "0.80::artist:chen_bin::");
        assert_eq!(a[1]["weight"], 1.0);
        assert!(timestamp("unknown").is_none());
    }
    #[test]
    fn no_invented_records_or_token_counts() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::open(&temp.path().join("project.sqlite")).unwrap();
        let db = Activity::open(temp.path()).unwrap();
        assert_eq!(
            db.snapshot(&store).unwrap(),
            json!({"images":[],"agents":[]})
        );
        db.record_agent(now_ms(), 150, "model", "回复", 0, None)
            .unwrap();
        let a = db.snapshot(&store).unwrap();
        assert!(a["agents"][0]["tokens"].is_null());
    }
}
