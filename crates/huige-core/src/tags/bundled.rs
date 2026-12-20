//! Localized display labels never replace canonical prompt tokens.
use super::{Tag, TagCategory, lookup_key};
use std::{cmp::Reverse, collections::HashMap, sync::LazyLock};

const DATA: &str = include_str!("../../data/tags-zh.tsv");

#[derive(Clone, Copy)]
struct Entry {
    name_off: u32,
    trans_off: u32,
    alias_off: u32,
    count: i32,
    name_len: u16,
    trans_len: u16,
    alias_len: u16,
    category: TagCategory,
}

impl Entry {
    #[inline]
    fn slice(off: u32, len: u16) -> &'static str {
        let start = off as usize;
        &DATA[start..start + len as usize]
    }

    #[inline]
    fn name(self) -> &'static str {
        Self::slice(self.name_off, self.name_len)
    }

    #[inline]
    fn translation(self) -> Option<&'static str> {
        (self.trans_len > 0).then(|| Self::slice(self.trans_off, self.trans_len))
    }

    #[inline]
    fn aliases(self) -> &'static str {
        Self::slice(self.alias_off, self.alias_len)
    }
}

#[derive(Clone, Copy)]
struct KeyRef {
    off: u32,
    entry: u32,
    len: u16,
    rank: u8,
}

struct Index {
    entries: Vec<Entry>,
    /// Single contiguous buffer holding all normalized lookup keys (avoids ~317k heap Strings).
    arena: String,
    /// Sorted by `(arena slice, entry, rank)` for exact and prefix lookups.
    keys: Vec<KeyRef>,
}

impl Index {
    #[inline]
    fn key_str(&self, key: KeyRef) -> &str {
        let start = key.off as usize;
        &self.arena[start..start + key.len as usize]
    }
}

static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let mut entries = Vec::with_capacity(92_000);
    let mut arena = String::with_capacity(4_800_000);
    let mut keys = Vec::with_capacity(320_000);

    let push_key = |arena: &mut String, keys: &mut Vec<KeyRef>, raw: &str, entry: u32, rank: u8| {
        let normalized = lookup_key(raw);
        let off = u32::try_from(arena.len()).expect("bundled key arena exceeds u32");
        let len = u16::try_from(normalized.len()).expect("bundled key exceeds u16");
        arena.push_str(&normalized);
        keys.push(KeyRef {
            off,
            entry,
            len,
            rank,
        });
    };

    let mut pos = 0usize;
    for raw_line in DATA.split_inclusive('\n') {
        let line_start = pos;
        pos += raw_line.len();
        let line = raw_line.trim_end_matches(&['\r', '\n'][..]);
        if line.is_empty() {
            continue;
        }
        let mut fields = line.splitn(5, '\t');
        let cat_str = fields.next().unwrap();
        let name = fields.next().unwrap();
        let trans_raw = fields.next().unwrap();
        let count_raw = fields.next().unwrap();
        let aliases = fields.next().unwrap_or("");

        let name_off = u32::try_from(line_start + cat_str.len() + 1)
            .expect("bundled name offset exceeds u32");
        let trans_off = u32::try_from(name_off as usize + name.len() + 1)
            .expect("bundled translation offset exceeds u32");
        let alias_off = if aliases.is_empty() {
            0
        } else {
            u32::try_from(trans_off as usize + trans_raw.len() + 1 + count_raw.len() + 1)
                .expect("bundled alias offset exceeds u32")
        };

        let category = cat_str.parse().unwrap();
        let translation = (!trans_raw.is_empty()).then_some(trans_raw);
        let count: i32 = count_raw.parse().unwrap();
        let id = u32::try_from(entries.len()).expect("bundled tag count exceeds u32");

        push_key(&mut arena, &mut keys, name, id, 0);
        if let Some(label) = translation {
            push_key(&mut arena, &mut keys, label, id, 1);
        }
        for alias in aliases.split_terminator('\t') {
            push_key(&mut arena, &mut keys, alias, id, 2);
        }

        entries.push(Entry {
            name_off,
            name_len: u16::try_from(name.len()).expect("bundled name exceeds u16"),
            trans_off: if translation.is_some() { trans_off } else { 0 },
            trans_len: translation.map_or(0, |s| {
                u16::try_from(s.len()).expect("bundled translation exceeds u16")
            }),
            alias_off,
            alias_len: u16::try_from(aliases.len()).expect("bundled aliases exceed u16"),
            count,
            category,
        });
    }

    keys.sort_unstable_by(|a, b| {
        let sa = &arena[a.off as usize..a.off as usize + a.len as usize];
        let sb = &arena[b.off as usize..b.off as usize + b.len as usize];
        sa.cmp(sb)
            .then_with(|| a.entry.cmp(&b.entry))
            .then_with(|| a.rank.cmp(&b.rank))
    });
    entries.shrink_to_fit();
    arena.shrink_to_fit();
    keys.shrink_to_fit();
    Index {
        entries,
        arena,
        keys,
    }
});

fn lookup(key: &str, partial: bool) -> impl Iterator<Item = (Entry, u8)> {
    let idx = &*INDEX;
    let start = idx.keys.partition_point(|k| idx.key_str(*k) < key);
    idx.keys[start..]
        .iter()
        .copied()
        .take_while(move |k| {
            let s = idx.key_str(*k);
            s == key || (partial && s.starts_with(key))
        })
        .map(move |k| {
            let s = idx.key_str(k);
            (
                idx.entries[k.entry as usize],
                if s == key {
                    k.rank.min(1)
                } else if k.rank == 2 {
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
        lookup(&key, false).find(|(e, _)| e.category == tag.category && e.name() == tag.name)
    {
        if let Some(label) = entry.translation() {
            tag.translation = Some(label.into());
        }
        for alias in entry.aliases().split_terminator('\t') {
            if !tag.aliases.iter().any(|a| a == alias) {
                tag.aliases.push(alias.into());
            }
        }
        return Some((entry.category.storage_key(), entry.name()));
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
    let mut ranks: HashMap<(&'static str, &'static str), (Entry, u8)> = HashMap::new();
    for (entry, rank) in lookup(key, partial) {
        if category.is_some_and(|c| c != entry.category.storage_key()) {
            continue;
        }
        ranks
            .entry((entry.category.storage_key(), entry.name()))
            .and_modify(|(_, best)| *best = (*best).min(rank))
            .or_insert((entry, rank));
    }
    // Chinese has no word boundaries. A search for 镜头 should also find 鱼眼镜头.
    if partial && key.chars().any(|ch| ('一'..='鿿').contains(&ch)) {
        for &entry in &INDEX.entries {
            if category.is_some_and(|c| c != entry.category.storage_key()) {
                continue;
            }
            if entry.translation().is_some_and(|zh| zh.contains(key)) {
                ranks
                    .entry((entry.category.storage_key(), entry.name()))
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
    found.sort_unstable_by_key(|(e, rank)| (*rank, Reverse(e.count), e.name()));
    for (e, rank) in found.into_iter().take(limit) {
        ranked.push((
            rank,
            Tag {
                category: e.category,
                name: e.name().into(),
                novelai_candidate: e.name().replace('_', " "),
                post_count: Some(i64::from(e.count)),
                static_count: None,
                wiki_url: None,
                translation: e.translation().map(String::from),
                aliases: e
                    .aliases()
                    .split_terminator('\t')
                    .map(String::from)
                    .collect(),
            },
        ));
    }
    // Preserve the SQLite order within a rank, especially base characters before variants.
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().take(limit).map(|(_, tag)| tag).collect()
}
