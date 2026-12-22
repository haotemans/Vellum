//! Display chips and UTF-16 edit offsets, distinct from generation syntax validation.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Token<'a> {
    pub raw: &'a str,
    pub core: &'a str,
    pub label: &'a str,
    pub is_artist: bool,
    pub weight: f64,
    pub start: usize,
}
fn space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
fn number(s: &str) -> Option<f64> {
    let n = s.strip_prefix('-').unwrap_or(s);
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    let valid = match n.split_once('.') {
        Some((a, b)) => digits(a) && digits(b),
        None => digits(n),
    };
    valid.then(|| s.parse::<f64>().ok()).flatten()
}
pub fn tokens(raw: &str) -> Vec<Token<'_>> {
    let mut pos = 0;
    let mut out = Vec::new();
    for part in raw.split([',', '，', '\n']) {
        let seg = part.trim_matches(space);
        let offset = pos;
        pos += part.encode_utf16().count() + 1;
        if seg.is_empty() {
            continue;
        }
        let start = offset
            + part[..part.len() - part.trim_start_matches(space).len()]
                .encode_utf16()
                .count();
        let mut weight = 1.;
        let mut core = seg;
        if !seg.contains(['\r', '\u{2028}', '\u{2029}']) {
            if let Some((prefix, body)) = seg.split_once("::")
                && !body.is_empty()
                && let Some(n) = number(prefix)
            {
                core = body;
                if n.is_finite() {
                    let v = n.clamp(-3., 3.) * 100.;
                    weight = (v.floor() + if v - v.floor() >= 0.5 { 1. } else { 0. }) / 100.;
                }
            }
            core = core
                .strip_suffix("::")
                .filter(|s| !s.is_empty())
                .unwrap_or(core)
                .trim_matches(space);
        }
        let is_artist = core
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("artist:"));
        let label = if is_artist {
            core[7..].trim_matches(space)
        } else {
            core
        };
        out.push(Token {
            raw: seg,
            core,
            label,
            is_artist,
            weight,
            start,
        });
    }
    out
}
#[test]
fn unicode_offsets_and_literals() {
    let t = tokens("🎨，  -0.125::ARTIST:吾::,\n 1e2::a::,2::,3.5::b::");
    assert_eq!((t[1].start, t[1].weight, t[1].label), (5, -0.12, "吾"));
    assert_eq!(t[2].core, "1e2::a");
    assert_eq!(t[3].core, "2");
    assert_eq!(t[4].weight, 3.);
}
