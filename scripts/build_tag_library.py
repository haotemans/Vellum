"""Build a versioned offline tag index from the project's Danbooru CSV sources."""

import argparse
import csv
import hashlib
import json
import pathlib
import shutil
import sqlite3
import tempfile
import urllib.request

REVISION = "53cb576fa9e765a1f685f6c76f20461f358f731a"
BASE = f"https://huggingface.co/datasets/StoryAura/Danbooru-Dataset-csv/resolve/{REVISION}/"
SOURCES = {
    "artists": ("danbooru_artist_tags.csv", "画师", "数据量", "译名"),
    "characters": ("danbooru_character_tags_corrected.csv", "character_tag", "post_count", "other_names"),
    "general": ("danbooru_dataset_general_260820.csv", "tag", "post_count", "other_names"),
}
SCHEMA_VERSION = 1
ASCII_LOWER = str.maketrans("ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklmnopqrstuvwxyz")
SCHEMA = pathlib.Path(__file__).resolve().parents[1] / "crates/huige-core/src/tag_schema.sql"


def lookup_key(text):
    words = " ".join(text.replace("_", " ").split())
    return (words or text.strip()).translate(ASCII_LOWER)


def count(value):
    value = (value or "").strip()
    return int(value) if value.isascii() and value.isdecimal() else None


def import_tags(db, category, path, name_key, count_key, labels_key):
    with path.open(encoding="utf-8-sig", newline="") as file:
        reader = csv.DictReader(file)
        columns = reader.fieldnames or []
        if not {name_key, count_key, labels_key}.issubset(columns):
            raise ValueError(f"{category}: unexpected columns {columns}")
        for row in reader:
            name = (row.get(name_key) or "").strip()
            key = lookup_key(name)
            if not key:
                continue
            labels = (row.get(labels_key) or "").strip()
            cursor = db.execute(
                """
                INSERT INTO tags(
                    category,name,lookup_key,novelai_candidate,post_count,static_count,
                    translation,parent_key,base_key,wiki_url
                ) VALUES (?,?,?,?,?,?,?,?,?,?) ON CONFLICT(category,name) DO NOTHING
                """,
                (
                    category, name, key, name.replace("_", " "), count(row.get(count_key)),
                    count(row.get("static_count")), labels if category == "artists" else None,
                    lookup_key(row.get("parent_tag") or "") or None,
                    lookup_key(row.get("base_character") or "") or None,
                    (row.get("wiki_url") or "").strip() or None,
                ),
            )
            if not cursor.rowcount:
                continue
            tag_id = cursor.lastrowid
            aliases = {}
            for label in labels.replace("，", ",").split(","):
                label = label.strip()
                alias_key = lookup_key(label)
                if alias_key and alias_key != key:
                    aliases.setdefault(alias_key, label)
            db.executemany(
                "INSERT INTO aliases VALUES (?,?,?)",
                ((tag_id, alias_key, label) for alias_key, label in aliases.items()),
            )
            db.execute(
                "INSERT INTO tag_search(rowid,name,labels) VALUES (?,?,?)",
                (tag_id, key, " ".join(aliases)),
            )
    return columns


def build(output, source_dir):
    output.mkdir(parents=True, exist_ok=True)
    manifest = {"schema_version": SCHEMA_VERSION, "sources": {}}
    with tempfile.TemporaryDirectory(prefix=".tag-build-", dir=output) as staging:
        staging = pathlib.Path(staging)
        db_path = staging / "tags.sqlite"
        with sqlite3.connect(db_path) as db:
            db.executescript(SCHEMA.read_text(encoding="utf-8"))
            for category, (filename, name_key, count_key, labels_key) in SOURCES.items():
                url = BASE + filename
                path = staging / f"{category}.csv"
                if source_dir:
                    shutil.copyfile(source_dir / path.name, path)
                else:
                    with urllib.request.urlopen(url, timeout=90) as response, path.open("wb") as file:
                        shutil.copyfileobj(response, file)
                columns = import_tags(db, category, path, name_key, count_key, labels_key)
                unique = db.execute("SELECT count(*) FROM tags WHERE category=?", (category,)).fetchone()[0]
                if not unique:
                    raise ValueError(f"{category}: no valid tags")
                with path.open("rb") as file:
                    checksum = hashlib.file_digest(file, "sha256").hexdigest()
                manifest["sources"][category] = {
                    "source": url if not source_dir else path.name,
                    "unique_tags": unique,
                    "sha256": checksum,
                    "columns": columns,
                }
                print(f"{category}: {unique:,}", flush=True)
            db.executescript("""
                CREATE INDEX tags_by_key ON tags(lookup_key, category);
                CREATE INDEX tags_by_parent ON tags(parent_key, category);
                CREATE INDEX tags_by_base ON tags(base_key, category);
                CREATE INDEX aliases_by_key ON aliases(lookup_key, tag_id);
                INSERT INTO tag_search(tag_search) VALUES('optimize');
                ANALYZE;
            """)
            db.execute(f"PRAGMA user_version={SCHEMA_VERSION}")
            if db.execute("PRAGMA quick_check").fetchone() != ("ok",):
                raise ValueError("SQLite quick_check failed")
        db.close()
        manifest_path = staging / "manifest.json"
        with db_path.open("rb") as file:
            manifest["database_sha256"] = hashlib.file_digest(file, "sha256").hexdigest()
        manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        # Publish only a fully built database, so readers never see a partial index.
        for name in (*(f"{category}.csv" for category in SOURCES), "tags.sqlite", "manifest.json"):
            (staging / name).replace(output / name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=pathlib.Path, default=pathlib.Path("tag-output"))
    parser.add_argument("--source-dir", type=pathlib.Path, help="Use local artists.csv, characters.csv and general.csv")
    args = parser.parse_args()
    build(args.output, args.source_dir)
