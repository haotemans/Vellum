//! Local creation-session history. Never sent to a model.
use rusqlite::{Connection,params};
use std::{fs,io,path::Path};
const LIMIT: usize=32;
pub fn load(path:&Path)->io::Result<Vec<String>> {
    if !path.try_exists()? { return Ok(Vec::new()); }
    let db=Connection::open_with_flags(path,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(io::Error::other)?;
    let mut q=db.prepare("SELECT entry FROM journal ORDER BY id ASC LIMIT ?1").map_err(io::Error::other)?;
    let rows=q.query_map([LIMIT as i64],|r|r.get(0)).map_err(io::Error::other)?;
    rows.collect::<Result<Vec<_>,_>>().map_err(io::Error::other)
}
pub fn append(path:&Path,entry:&str)->io::Result<()> {
    let root=path.parent().ok_or_else(||io::Error::other("找不到本地任务记录目录"))?;
    fs::create_dir_all(root)?;
    let mut db=Connection::open(path).map_err(io::Error::other)?;
    let tx=db.transaction().map_err(io::Error::other)?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS journal(id INTEGER PRIMARY KEY,entry TEXT NOT NULL)")
        .map_err(io::Error::other)?;
    tx.execute("INSERT INTO journal(entry) VALUES(?1)",params![entry.chars().take(300).collect::<String>()])
        .map_err(io::Error::other)?;
    tx.execute("DELETE FROM journal WHERE id NOT IN (SELECT id FROM journal ORDER BY id DESC LIMIT ?1)",[LIMIT as i64])
        .map_err(io::Error::other)?;
    tx.commit().map_err(io::Error::other)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reload_keeps_latest_records_in_order() {
        let tmp=tempfile::tempdir().unwrap();
        let p=tmp.path().join("journal.sqlite");
        assert!(load(&p).unwrap().is_empty());
        for n in 0..40 {append(&p,&format!("任务 {n}")).unwrap();}
        let rows=load(&p).unwrap();
        assert_eq!(rows.len(),32);
        assert_eq!(rows[0],"任务 8");
        assert_eq!(rows.last().unwrap(),"任务 39");
    }
}
