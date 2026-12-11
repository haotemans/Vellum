CREATE TABLE tags (
    id INTEGER PRIMARY KEY,
    category TEXT NOT NULL,
    name TEXT NOT NULL,
    lookup_key TEXT NOT NULL,
    novelai_candidate TEXT NOT NULL,
    post_count INTEGER,
    static_count INTEGER,
    translation TEXT,
    parent_key TEXT,
    base_key TEXT,
    wiki_url TEXT,
    UNIQUE(category, name)
);
CREATE TABLE aliases (
    tag_id INTEGER NOT NULL REFERENCES tags(id),
    lookup_key TEXT NOT NULL,
    label TEXT NOT NULL,
    PRIMARY KEY(tag_id, lookup_key)
) WITHOUT ROWID;
CREATE VIRTUAL TABLE tag_search USING fts5(name, labels, content='', tokenize='unicode61 remove_diacritics 0');
