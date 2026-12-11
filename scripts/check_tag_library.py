"""Smoke checks against the pinned upstream snapshot."""

import pathlib
import sqlite3
import sys

path = pathlib.Path(sys.argv[1]).resolve()
with sqlite3.connect(path.as_uri() + "?mode=ro", uri=True) as db:
    rows = dict(db.execute("SELECT category, count(*) FROM tags GROUP BY category"))
    assert rows["artists"] > 500_000 and rows["characters"] > 300_000
    assert rows["general"] > 100_000
    artist = db.execute("""
        SELECT novelai_candidate, post_count, static_count
        FROM tags WHERE category = 'artists' AND name = 'ask_(askzy)'
    """).fetchone()
    assert artist and artist[0] == "ask (askzy)" and artist[1] > 0 and artist[2] is None
    alias = db.execute("""
        SELECT t.name FROM aliases a JOIN tags t ON t.id = a.tag_id
        WHERE t.category = 'characters' AND a.lookup_key = '初音未来' AND t.name = 'hatsune_miku'
    """).fetchone()
    assert alias == ("hatsune_miku",)
    fts = db.execute("""
        SELECT t.name FROM tag_search s JOIN tags t ON t.id = s.rowid
        WHERE tag_search MATCH '"miku"*' AND t.category = 'characters' AND t.name = 'hatsune_miku'
    """).fetchone()
    assert fts == ("hatsune_miku",)
print(rows)
