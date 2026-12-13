//! Localized display labels never replace canonical prompt tokens.
use super::{Tag, TagCategory, lookup_key};
use std::{cmp::Reverse, collections::HashMap, sync::LazyLock};

struct Entry {
    category: TagCategory,
    name: &'static str,
    translation: Option<&'static str>,
    count: i64,
    aliases: &'static str,
}

struct Index {
    entries: Vec<Entry>,
    // Sorted by normalized spelling for exact and prefix lookups.
    keys: Vec<(String, usize, u8)>,
}

static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let mut entries = Vec::new();
    let mut keys = Vec::new();
    for line in include_str!("../../data/tags-zh.tsv").lines() {
        let mut fields = line.splitn(5, '\t');
        let category = fields.next().unwrap().parse().unwrap();
        let name = fields.next().unwrap();
        let translation = fields.next().filter(|s| !s.is_empty());
        let count = fields.next().unwrap().parse().unwrap();
        let aliases = fields.next().unwrap_or("");
        let id = entries.len();
        keys.push((lookup_key(name), id, 0));
        if let Some(label) = translation {
            keys.push((lookup_key(label), id, 1));
        }
        for alias in aliases.split_terminator('\t') {
            keys.push((lookup_key(alias), id, 2));
        }
        entries.push(Entry {
            category,
            name,
            translation,
            count,
            aliases,
        });
    }
    keys.sort_unstable();
    Index { entries, keys }
});

fn lookup(key: &str, partial: bool) -> impl Iterator<Item = (&'static Entry, u8)> {
    let start = INDEX.keys.partition_point(|(k, ..)| k.as_str() < key);
    INDEX.keys[start..]
        .iter()
        .take_while(move |(k, ..)| k == key || partial && k.starts_with(key))
        .map(move |(k, id, rank)| {
            (
                &INDEX.entries[*id],
                if k == key {
                    (*rank).min(1)
                } else if *rank == 2 {
                    4
                } else {
                    2
                },
            )
        })
}

pub(super) fn localize(tag: &mut Tag) -> Option<(&'static str, &'static str)> {
    let key = lookup_key(&tag.name);
    if let Some((entry, _)) =
        lookup(&key, false).find(|(e, _)| e.category == tag.category && e.name == tag.name)
    {
        if let Some(label) = entry.translation {
            tag.translation = Some(label.into());
        }
        for alias in entry.aliases.split_terminator('\t') {
            if !tag.aliases.iter().any(|a| a == alias) {
                tag.aliases.push(alias.into());
            }
        }
        return Some((entry.category.storage_key(), entry.name));
    }
    None
}

pub(super) fn merge(
    tags: Vec<Tag>,
    key: &str,
    category: Option<&str>,
    partial: bool,
    limit: usize,
) -> Vec<Tag> {
    let mut ranks = HashMap::new();
    for (entry, rank) in lookup(key, partial) {
        if category.is_some_and(|c| c != entry.category.storage_key()) {
            continue;
        }
        ranks
            .entry((entry.category.storage_key(), entry.name))
            .and_modify(|(_, best): &mut (&Entry, u8)| *best = (*best).min(rank))
            .or_insert((entry, rank));
    }
    // Chinese has no word boundaries. A search for 镜头 should also find 鱼眼镜头.
    if partial && key.chars().any(|ch| ('一'..='鿿').contains(&ch)) {
        for entry in &INDEX.entries {
            if category.is_some_and(|c| c != entry.category.storage_key()) {
                continue;
            }
            if entry.translation.is_some_and(|zh| zh.contains(key)) {
                ranks
                    .entry((entry.category.storage_key(), entry.name))
                    .and_modify(|(_, rank)| *rank = (*rank).min(3))
                    .or_insert((entry, 3));
            }
        }
    }
    let mut ranked = Vec::new();
    for mut tag in tags {
        let mut rank = if lookup_key(&tag.name) == key {
            0
        } else if tag.aliases.iter().any(|a| lookup_key(a) == key) {
            1
        } else {
            2
        };
        if let Some((_, other)) = localize(&mut tag).and_then(|id| ranks.remove(&id)) {
            rank = rank.min(other);
        }
        ranked.push((rank, tag));
    }
    // Only allocate result strings for the best matches, even for one-letter queries.
    let mut found: Vec<_> = ranks.into_values().collect();
    found.sort_unstable_by_key(|(e, rank)| (*rank, Reverse(e.count), e.name));
    for (e, rank) in found.into_iter().take(limit) {
        ranked.push((
            rank,
            Tag {
                category: e.category,
                name: e.name.into(),
                novelai_candidate: e.name.replace('_', " "),
                post_count: Some(e.count),
                static_count: None,
                wiki_url: None,
                translation: e.translation.map(String::from),
                aliases: e.aliases.split_terminator('\t').map(String::from).collect(),
            },
        ));
    }
    // Preserve the SQLite order within a rank, especially base characters before variants.
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().take(limit).map(|(_, tag)| tag).collect()
}
