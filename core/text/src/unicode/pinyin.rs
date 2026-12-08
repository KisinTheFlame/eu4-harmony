//! Pinyin matching for Simplified Chinese search boxes.
//!
//! Uses a compact read-only polyphone table embedded from `pinyin_table.bin`
//! (`PYT2`, MIT-licensed `mozillazg/pinyin-data`: `kXHC1983.txt` modern
//! dictionary readings preferred, with `kMandarin.txt` and `pinyin.txt`
//! fallback across `U+4E00..=U+9FFF`).
use eu4_harmony_core_native::game_text;
use std::sync::OnceLock;

const TABLE_BYTES: &[u8] = include_bytes!("pinyin_table.bin");
const BASIC_START: u32 = 0x4e00;
const BASIC_COUNT: usize = 0x5200; // U+4E00..=U+9FFF
const MAX_QUERY_CHARS: usize = 64;

struct Table {
    syl_offs: &'static [u8],
    syl_bytes: &'static [u8],
    set_offs: &'static [u8],
    pool: &'static [u8],
    basic: &'static [u8],
}

static TABLE: OnceLock<Table> = OnceLock::new();

#[inline]
fn u16_at(bytes: &[u8], index: usize) -> usize {
    let i = index * 2;
    u16::from_le_bytes([bytes[i], bytes[i + 1]]) as usize
}

fn table() -> &'static Table {
    TABLE.get_or_init(|| {
        assert!(TABLE_BYTES.len() >= 12 && &TABLE_BYTES[0..4] == b"PYT2", "invalid pinyin_table.bin");
        let (syl_cnt, set_cnt, pool_len, syl_len) = (u16_at(TABLE_BYTES, 2), u16_at(TABLE_BYTES, 3), u16_at(TABLE_BYTES, 4), u16_at(TABLE_BYTES, 5));
        let mut at = 12;
        let mut take = |len: usize| {
            let slice = &TABLE_BYTES[at..at + len];
            at += len;
            slice
        };
        let t = Table {
            syl_offs: take((syl_cnt + 1) * 2),
            syl_bytes: take(syl_len),
            set_offs: take((set_cnt + 1) * 2),
            pool: take(pool_len * 2),
            basic: take(BASIC_COUNT * 2),
        };
        assert_eq!(at, TABLE_BYTES.len(), "pinyin_table.bin size mismatch");
        t
    })
}

impl Table {
    #[inline]
    fn set_id(&self, c: char) -> usize {
        let cp = c as u32;
        if (BASIC_START..BASIC_START + BASIC_COUNT as u32).contains(&cp) {
            u16_at(self.basic, (cp - BASIC_START) as usize)
        } else {
            0
        }
    }

    fn readings(&self, c: char) -> impl Iterator<Item = &'static [u8]> + '_ {
        let set_id = self.set_id(c);
        let range = if set_id == 0 { 0..0 } else { u16_at(self.set_offs, set_id)..u16_at(self.set_offs, set_id + 1) };
        range.map(|i| {
            let sid = u16_at(self.pool, i);
            &self.syl_bytes[u16_at(self.syl_offs, sid)..u16_at(self.syl_offs, sid + 1)]
        })
    }
}

/// Where a pinyin match sits inside the target text (after stripping separators).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MatchKind {
    /// Covers from the first character through the last character.
    Exact,
    /// Starts at the first character and ends before the last.
    Prefix,
    /// Starts after the first character.
    Substring,
}

#[inline]
fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{00a0}' | '\u{3000}' | '·' | '\u{2022}' | '・' | '-' | '–' | '—' | '\'' | '’' | '‘')
}

#[inline]
fn normalize_char(c: char) -> char {
    match c {
        'ü' | 'Ü' => 'v',
        c if c.is_ascii_uppercase() => c.to_ascii_lowercase(),
        c => c,
    }
}

#[inline]
fn syl_char_eq(syl_byte: u8, q: char) -> bool {
    if syl_byte == b'v' {
        q == 'v' || q == 'u'
    } else {
        q.is_ascii() && q as u8 == syl_byte
    }
}

#[inline]
fn syl_eq(syl: &[u8], q: &[char]) -> bool {
    syl.iter().zip(q).all(|(&b, &qc)| syl_char_eq(b, qc))
}

fn prepare_query(raw: &[u8], ignore_spaces: bool) -> Vec<char> {
    let mut out = Vec::with_capacity(raw.len().min(32));
    for (c, _) in game_text::chars(raw) {
        if is_separator(c) && (ignore_spaces || !c.is_whitespace()) {
            continue;
        }
        out.push(normalize_char(c));
        if out.len() > MAX_QUERY_CHARS {
            out.clear();
            return out;
        }
    }
    out
}

fn prepare_target(raw: &[u8], tbl: &Table, out: &mut Vec<char>) -> bool {
    out.clear();
    let mut has_han = false;
    let mut chars = game_text::chars(raw);
    while let Some((c, _)) = chars.next() {
        if c == '§' {
            chars.next();
            continue;
        }
        if is_separator(c) {
            continue;
        }
        let nc = normalize_char(c);
        has_han |= tbl.set_id(nc) != 0;
        out.push(nc);
    }
    has_han
}

/// Memoized DP outcome from `(ci, qi)`: `0` unvisited, `1` miss, `2` matched
/// before `target.len()`, `3` matched through `target.len()`.
const UNVISITED: u8 = 0;
const MISS: u8 = 1;
const HIT_PARTIAL: u8 = 2;
const HIT_END: u8 = 3;

struct Matcher<'a> {
    tbl: &'a Table,
    target: &'a [char],
    query: &'a [char],
    start: usize,
    max_steps: usize,
    want_end: bool,
    memo: &'a mut [u8],
}

impl Matcher<'_> {
    fn run(&mut self, ci: usize, qi: usize) -> u8 {
        if qi == self.query.len() {
            return if ci == self.target.len() { HIT_END } else { HIT_PARTIAL };
        }
        if ci >= self.target.len() || ci - self.start >= self.max_steps {
            return MISS;
        }
        let cell = (ci - self.start) * self.query.len() + qi;
        if self.memo[cell] != UNVISITED {
            return self.memo[cell];
        }

        let target_best = if self.want_end { HIT_END } else { HIT_PARTIAL };
        let ch = self.target[ci];
        let rem = &self.query[qi..];
        let mut best = MISS;

        // Literal character match (covers non-Han characters and mixed hanzi + pinyin).
        if ch == rem[0] {
            best = best.max(self.run(ci + 1, qi + 1));
        }

        if best < target_best && self.tbl.set_id(ch) != 0 {
            let (mut tried_first, mut tried_digraph) = (false, false);
            for syl in self.tbl.readings(ch) {
                if rem.len() >= syl.len() {
                    if syl_eq(syl, &rem[..syl.len()]) {
                        best = best.max(self.run(ci + 1, qi + syl.len()));
                    }
                } else if syl_eq(&syl[..rem.len()], rem) {
                    // Remaining query is a strict prefix of the final syllable.
                    best = best.max(if ci + 1 == self.target.len() { HIT_END } else { HIT_PARTIAL });
                }
                if best >= target_best {
                    break;
                }
                if !tried_digraph
                    && syl.len() > 2
                    && rem.len() >= 2
                    && matches!(syl[0], b'z' | b'c' | b's')
                    && syl[1] == b'h'
                    && rem[0] == syl[0] as char
                    && rem[1] == 'h'
                {
                    tried_digraph = true;
                    best = best.max(self.run(ci + 1, qi + 2));
                }
                if !tried_first && syl.len() > 1 && syl_char_eq(syl[0], rem[0]) {
                    tried_first = true;
                    best = best.max(self.run(ci + 1, qi + 1));
                }
                if best >= target_best {
                    break;
                }
            }
        }

        self.memo[cell] = best;
        best
    }
}

/// Pre-normalized query and reusable scratch buffers for matching many
/// candidates against the same query (e.g. `CGotoBoxSearchList::Search`).
pub(crate) struct Query {
    chars: Vec<char>,
    target: Vec<char>,
    memo: Vec<u8>,
}

impl Query {
    pub(crate) fn new(query: &[u8], ignore_spaces: bool) -> Self {
        Self { chars: prepare_query(query, ignore_spaces), target: Vec::new(), memo: Vec::new() }
    }

    pub(crate) fn match_target(&mut self, haystack: &[u8]) -> Option<MatchKind> {
        if self.chars.is_empty() {
            return None;
        }
        let tbl = table();
        let has_han = prepare_target(haystack, tbl, &mut self.target);
        if !has_han || self.target.is_empty() {
            return None;
        }

        for start in 0..self.target.len() {
            let max_steps = (self.target.len() - start).min(self.chars.len());
            self.memo.clear();
            self.memo.resize(max_steps * self.chars.len(), UNVISITED);
            let outcome = Matcher { tbl, target: &self.target, query: &self.chars, start, max_steps, want_end: start == 0, memo: &mut self.memo }.run(start, 0);
            if outcome >= HIT_PARTIAL {
                return Some(if start > 0 {
                    MatchKind::Substring
                } else if outcome == HIT_END {
                    MatchKind::Exact
                } else {
                    MatchKind::Prefix
                });
            }
        }
        None
    }
}

/// Matches `query` against `haystack` (both game text) via pinyin: full
/// syllables, initials, `zh`/`ch`/`sh` initials, mixed syllable/initial/hanzi,
/// `u`/`v` for `ü`, polyphones, and contiguous substrings skipping separators.
pub(crate) fn match_text(haystack: &[u8], query: &[u8], ignore_query_spaces: bool) -> Option<MatchKind> {
    Query::new(query, ignore_query_spaces).match_target(haystack)
}

/// Byte-level Levenshtein distance matching EU4's `0x171f880`.
pub(crate) fn levenshtein(a: &[u8], b: &[u8]) -> i32 {
    if a.is_empty() || b.is_empty() {
        return a.len().max(b.len()) as i32;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, &ca) in a.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let up = row[j + 1];
            row[j + 1] = if ca == cb { diag } else { diag.min(up).min(row[j]) + 1 };
            diag = up;
        }
    }
    row[b.len()] as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gt(s: &str) -> Vec<u8> {
        game_text::from_str(s)
    }

    fn readings_of(c: char) -> Vec<&'static str> {
        table().readings(c).map(|s| std::str::from_utf8(s).unwrap()).collect()
    }

    #[test]
    fn binary_table_indices_and_syllables_are_valid() {
        let t = table();
        let syl_cnt = t.syl_offs.len() / 2 - 1;
        let set_cnt = t.set_offs.len() / 2 - 1;
        let pool_len = t.pool.len() / 2;

        assert_eq!(u16_at(t.syl_offs, 0), 0);
        assert_eq!(u16_at(t.syl_offs, syl_cnt), t.syl_bytes.len());
        for i in 0..syl_cnt {
            let (a, b) = (u16_at(t.syl_offs, i), u16_at(t.syl_offs, i + 1));
            let syl = &t.syl_bytes[a..b];
            assert!((1..=6).contains(&syl.len()) && syl.iter().all(u8::is_ascii_lowercase), "bad syllable at {i}: {syl:?}");
        }

        assert_eq!(u16_at(t.set_offs, 0), 0);
        assert_eq!(u16_at(t.set_offs, 1), 0);
        assert_eq!(u16_at(t.set_offs, set_cnt), pool_len);
        for s in 0..set_cnt {
            let (a, b) = (u16_at(t.set_offs, s), u16_at(t.set_offs, s + 1));
            assert!(a <= b && b <= pool_len);
            for p in a..b {
                assert!(u16_at(t.pool, p) < syl_cnt);
            }
        }

        for i in 0..BASIC_COUNT {
            assert!(u16_at(t.basic, i) < set_cnt);
        }
        assert_eq!(readings_of('誰'), ["shui", "shei"]);
        assert_eq!(readings_of('芘'), ["bi", "pi"]);
        assert_eq!(readings_of('頗'), ["po"]);
        assert_eq!(readings_of('略'), ["lve"]);
    }

    #[test]
    fn polyphone_table_covers_modern_readings_without_archaic_noise() {
        assert_eq!(readings_of('重'), ["chong", "zhong"]);
        assert_eq!(readings_of('长'), ["chang", "zhang"]);
        assert_eq!(readings_of('藏'), ["cang", "zang"]);
        assert_eq!(readings_of('厦'), ["sha", "xia"]);
        assert_eq!(readings_of('阿'), ["a", "e"]);
        assert_eq!(readings_of('莞'), ["guan", "wan"]);
        assert_eq!(readings_of('六'), ["liu", "lu"]);
        assert_eq!(readings_of('都'), ["dou", "du"]);
        assert_eq!(readings_of('单'), ["chan", "dan", "shan"]);
        assert_eq!(readings_of('蚌'), ["bang", "beng"]);
        assert_eq!(readings_of('朝'), ["chao", "zhao"]);
        assert_eq!(readings_of('吕'), ["lv"]);
        assert_eq!(readings_of('龟'), ["gui", "jun", "qiu"]);
        assert_eq!(readings_of('明'), ["ming"]);
        assert_eq!(readings_of('奥'), ["ao"]);
        assert_eq!(readings_of('台'), ["tai"]);
        assert!(readings_of('A').is_empty());
    }

    #[test]
    fn full_initials_mixed_hanzi_and_digraph_matching() {
        for q in ["beijing", "bj", "beij", "beiji", "北j", "北jing", "b京", "bei京", "Bei Jing"] {
            assert_eq!(match_text(&gt("北京"), &gt(q), true), Some(MatchKind::Exact), "query={q}");
        }
        assert_eq!(match_text(&gt("奥地利"), &gt("ADL"), true), Some(MatchKind::Exact));
        assert_eq!(match_text(&gt("重庆"), &gt("chq"), true), Some(MatchKind::Exact));
        assert_eq!(match_text(&gt("中国"), &gt("zhg"), true), Some(MatchKind::Exact));
        assert_eq!(match_text(&gt("北京城"), &gt("beijing"), true), Some(MatchKind::Prefix));
        assert_eq!(match_text(&gt("新北京"), &gt("beijing"), true), Some(MatchKind::Substring));
        // Earlier branch matches prefix ("北" -> "be"), later branch achieves full Exact ("北"+"俄" -> "b"+"e").
        assert_eq!(match_text(&gt("北俄"), &gt("be"), true), Some(MatchKind::Exact));
        // Over-long query (> MAX_QUERY_CHARS) returns None cleanly.
        assert_eq!(match_text(&gt("北京"), &[b'a'; MAX_QUERY_CHARS + 1], true), None);
    }

    #[test]
    fn polyphones_and_umlaut_u_compatibility() {
        for (target, q) in [
            ("重庆", "chongqing"),
            ("重庆", "zhongqing"),
            ("长沙", "changsha"),
            ("西藏", "xizang"),
            ("厦门", "xiamen"),
            ("阿拉伯", "alabo"),
            ("东莞", "dongguan"),
            ("六安", "luan"),
            ("都柏林", "dubolin"),
            ("单县", "shanxian"),
            ("蚌埠", "bengbu"),
            ("朝阳", "chaoyang"),
            ("龟兹", "qiuci"),
            ("吕贝克", "lvbeike"),
            ("吕贝克", "lubeike"),
            ("吕贝克", "lübeike"),
            ("女真", "nuzhen"),
            ("略", "lve"),
            ("略", "lue"),
            ("略", "lüe"),
            ("芘草", "picao"),
            ("芘草", "bicao"),
            ("誰人", "shuiren"),
            ("誰人", "sheiren"),
        ] {
            assert_eq!(match_text(&gt(target), &gt(q), true), Some(MatchKind::Exact), "{target}/{q}");
        }
        assert_eq!(match_text(&gt("路易斯"), &gt("lvyisi"), true), None);
        assert_eq!(match_text(&gt("路易斯"), &gt("luyisi"), true), Some(MatchKind::Exact));
    }

    #[test]
    fn contiguous_substrings_skip_separators_and_colors_without_skipping_hanzi() {
        assert_eq!(match_text(&gt("北京"), &gt("jing"), true), Some(MatchKind::Substring));
        assert_eq!(match_text(&gt("奥地利"), &gt("dl"), true), Some(MatchKind::Substring));
        assert_eq!(match_text(&gt("圣·彼得堡"), &gt("sbdb"), true), Some(MatchKind::Exact));
        assert_eq!(match_text(&gt("阿尔萨斯-洛林"), &gt("aessll"), true), Some(MatchKind::Exact));
        assert_eq!(match_text(&gt("当§Y军队§!到达目的地时"), &gt("jundui"), false), Some(MatchKind::Substring));
        assert_eq!(match_text(&gt("当§Y军队§!到达目的地时"), &gt("djdd"), false), Some(MatchKind::Prefix));
        // Must not skip Han characters or match pure Latin / blank queries.
        assert_eq!(match_text(&gt("奥地利"), &gt("al"), true), None);
        assert_eq!(match_text(&gt("君士坦丁堡"), &gt("jdb"), true), None);
        assert_eq!(match_text(&gt("Aachen"), &gt("aachen"), true), None);
        assert_eq!(match_text(&gt("北京"), &gt("   "), true), None);
        assert_eq!(match_text(&gt("军队"), &gt("jun dui"), false), None);
    }

    #[test]
    fn levenshtein_matches_standard_edit_distance() {
        assert_eq!(levenshtein(b"", b""), 0);
        assert_eq!(levenshtein(b"abc", b""), 3);
        assert_eq!(levenshtein(b"kitten", b"sitting"), 3);
        assert_eq!(levenshtein(b"paris", b"paris"), 0);
    }
}
