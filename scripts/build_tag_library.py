import csv, sqlite3, pathlib, urllib.request, json, hashlib
out = pathlib.Path("tag-output")
out.mkdir(exist_ok=True)
base = "https://huggingface.co/datasets/StoryAura/Danbooru-Dataset-csv/resolve/main/"
sources = {"artists":"danbooru_artist_tags.csv","characters":"danbooru_character_tags_corrected.csv","general":"danbooru_dataset_general_260820.csv"}
db = sqlite3.connect(out / "tags.sqlite")
db.execute("CREATE TABLE tags(category TEXT, name TEXT, novelai_candidate TEXT, post_count INTEGER, static_count INTEGER, raw_json TEXT, PRIMARY KEY(category,name))")
manifest = {}
for category, filename in sources.items():
    path = out / (category + ".csv")
    urllib.request.urlretrieve(base + filename, path)
    with path.open(encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f)
        print(category, reader.fieldnames, flush=True)
        fields = {k.strip().lower(): k for k in reader.fieldnames or []}
        name_key = next((fields[k] for k in ("name","tag","tag_name","danbooru_tag","artist","character","english","en") if k in fields), None)
        if not name_key:
            raise ValueError(f"Unknown tag schema: {fields}")
        count_key = next((fields[k] for k in ("post_count","count","posts") if k in fields), None)
        n = 0
        for row in reader:
            name = (row.get(name_key) or "").strip()
            if not name: continue
            raw_count = (row.get(count_key) or "").strip() if count_key else ""
            count = int(raw_count) if raw_count.isdigit() else None
            db.execute("INSERT OR IGNORE INTO tags VALUES (?,?,?,?,?,?)", (category,name,name.replace("_"," "),count,None,json.dumps(row,ensure_ascii=False)))
            n += 1
        db.commit()
        manifest[category] = {"source":base+filename,"rows":n,"sha256":hashlib.sha256(path.read_bytes()).hexdigest(),"columns":reader.fieldnames}
db.execute("CREATE INDEX tags_category_count ON tags(category,post_count DESC)")
db.execute("CREATE VIRTUAL TABLE tag_search USING fts5(category,name,novelai_candidate,raw_json)")
db.execute("INSERT INTO tag_search SELECT category,name,novelai_candidate,raw_json FROM tags")
db.commit()
assert db.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
for category in sources:
    n = db.execute("SELECT count(*) FROM tags WHERE category=?", (category,)).fetchone()[0]
    assert n > 0
    manifest[category]["unique_tags"] = n
db.close()
(out / "manifest.json").write_text(json.dumps(manifest,ensure_ascii=False,indent=2),encoding="utf-8")
print(json.dumps(manifest,ensure_ascii=False),flush=True)
