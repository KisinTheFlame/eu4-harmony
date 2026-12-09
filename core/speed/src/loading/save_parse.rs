//! Speed up two hot text-save deserialization helpers:
//!
//! 1. `0x41efc0(reader, vec_u16)` (called from country deserialization
//!    `0x2d6dff`): vanilla copies a 520-byte `Token` struct three to four times
//!    per integer and invokes CRT `sscanf(str, "%d", &val)` (`0x125b470`). This
//!    replacement inspects the lexer token buffer in place, parses pure ASCII
//!    decimal integers directly, and falls back to native `0x125b470` for any
//!    non-trivial syntax (signs, whitespace, hex, overflow).
//! 2. `0x286120(country_mgr, out_tag, str_ptr, case_sensitive)`: vanilla hashes
//!    3-character tags into 64 buckets (~22 entries each) and scans linearly
//!    with CRT `_strnicmp`/`strncmp`. This replacement maintains a thread-local
//!    flat `36^3` table indexed by `[0-9A-Z]{3}` invalidated on world resets or
//!    country-count changes (`country_mgr + 0x100`), falling back to an inline
//!    zero-CRT bucket scan for unusual tags or case collisions.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::application::functions::CRT_SSCANF;
use eu4_harmony_core_native::points::{Function, Point};
use eu4_harmony_core_native::speed_up::{self as speed, SpeedUp};
use std::cell::RefCell;
use std::ffi::c_char;

const READ_U16_ARRAY: usize = 0x41efc0;
const EXPAND_VAR_TOKEN: usize = 0x170aa00;
const REPORT_PARSE_ERROR: usize = 0x170a080;
const FMT_PERCENT_D: usize = 0x1d64d54;
const LOOKUP_TAG: usize = 0x286120;

const TOKEN_SIZE: usize = 520; // 4 * 128 + 8 bytes copied by `0x41efc0`
const EMPTY_TAG: u64 = 0x002d_2d2d; // "---"
const TAG_TABLE_LEN: usize = 36 * 36 * 36;

type ReadU16Array = unsafe extern "C" fn(usize, usize);
type ExpandVarToken = unsafe extern "C" fn(usize, *mut u8) -> *const u8;
type ReportParseError = unsafe extern "C" fn(usize);
type CrtSscanf = unsafe extern "C" fn(*const u8, *const c_char, *mut i32) -> i32;
type LookupTag = unsafe extern "C" fn(usize, *mut u64, *const u8, u8) -> *mut u64;

static ORIGINAL_READ_U16: Function<ReadU16Array> = Function::new();
static EXPAND_VAR_FN: Function<ExpandVarToken> = Function::new();
static REPORT_ERROR_FN: Function<ReportParseError> = Function::new();
static CRT_SSCANF_FN: Function<CrtSscanf> = Function::new();
static ORIGINAL_LOOKUP_TAG: Function<LookupTag> = Function::new();

pub const SPEED_UP: SpeedUp = SpeedUp::new("save-parse", "loading", points, true);

fn points() -> Vec<Point> {
    vec![
        Point::replace(
            READ_U16_ARRAY,
            "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57 41 56 41 57 48 81 ec 60 08 00 00",
            "read u16 vector from text save",
            read_u16_array as ReadU16Array,
            &ORIGINAL_READ_U16,
        ),
        Point::keep(EXPAND_VAR_TOKEN, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 81 ec 70 02 00 00", "expand @-variable token in text save")
            .recorded(EXPAND_VAR_FN.slot()),
        Point::keep(REPORT_PARSE_ERROR, "40 53 48 83 ec 40 48 c7 44 24 38 0f 00 00 00 48 c7 44 24 30 0f 00 00 00", "report text save parse error")
            .recorded(REPORT_ERROR_FN.slot()),
        Point::keep(CRT_SSCANF, "48 89 54 24 10 4c 89 44 24 18 4c 89 4c 24 20 53 56 57 48 83 ec 30", "CRT sscanf helper").recorded(CRT_SSCANF_FN.slot()),
        Point::keep(FMT_PERCENT_D, "25 64 00", "sscanf %d format string"),
        Point::replace(
            LOOKUP_TAG,
            "40 55 56 57 41 54 48 83 ec 28 48 8b fa 45 0f b6 e1 41 0f be 10 49 8b f0 4c 8b d1",
            "lookup country tag by 3-char code",
            lookup_tag as LookupTag,
            &ORIGINAL_LOOKUP_TAG,
        ),
    ]
}

/// Fast path matching `sscanf(ptr, "%d", &out)` for plain unsigned ASCII digit
/// tokens (`0..=2_147_483_647`). Returns `None` on signs, leading spaces,
/// non-digits, empty strings, or values near `i32::MAX` so native `sscanf`
/// handles all edge cases identically.
#[inline]
unsafe fn fast_parse_decimal_u16(ptr: *const u8) -> Option<(u16, usize)> {
    let first = *ptr;
    if !first.is_ascii_digit() {
        return None;
    }
    let mut val: u32 = (first - b'0') as u32;
    let mut p = ptr.add(1);
    let mut digits = 1usize;
    loop {
        let b = *p;
        if b == 0 {
            return Some((val as u16, digits + 1));
        }
        if !b.is_ascii_digit() {
            // Trailing non-digit: `sscanf("%d")` still succeeds with prefix value!
            // Keep fast path exact only when NUL-terminated; fall back otherwise.
            return None;
        }
        digits += 1;
        if digits > 9 {
            return None;
        }
        val = val * 10 + (b - b'0') as u32;
        p = p.add(1);
    }
}

#[inline]
unsafe fn lexer_next(lexer: usize) -> i32 {
    let vtable = (lexer as *const usize).read();
    let next_fn: unsafe extern "C" fn(usize) -> i32 = std::mem::transmute(((vtable + 8) as *const usize).read());
    next_fn(lexer)
}

#[called_by_game]
unsafe extern "C" fn read_u16_array(reader: usize, vec_ptr: usize) {
    eu4_harmony_core_base::guarded("read u16 array", || {
        let m = eu4_harmony_core_native::hooked_memory();
        let fmt_d = m.at(FMT_PERCENT_D) as *const c_char;
        let vec_begin = (vec_ptr as *const usize).read();
        let vec_end = ((vec_ptr + 8) as *const usize).read();
        let vec_len = vec_end.saturating_sub(vec_begin) / 2;
        let out_slice = if vec_begin != 0 && vec_len > 0 { std::slice::from_raw_parts_mut(vec_begin as *mut u16, vec_len) } else { &mut [] };

        #[repr(C, align(16))]
        struct AlignedTokenBuf([u8; 528]);

        let mut idx: usize = 0;
        // Holds `(kind, NUL-terminated 1..=9 digit text, byte_len)` for the last fast-parsed token.
        let mut last_fast_token: Option<(i32, [u8; 10], usize)> = None;
        let mut var_buf = AlignedTokenBuf([0u8; 528]);
        let check = speed::checked(&SPEED_UP);

        loop {
            let lexer = ((reader + 0x28) as *const usize).read();
            if ((lexer + 0x21c) as *const u8).read() == 0 {
                let kind = lexer_next(lexer);
                ((lexer + 0x10) as *mut i32).write(kind);
                if kind == 0 {
                    ((lexer + 0x14) as *mut i32).write(0x13);
                }
                ((lexer + 0x21c) as *mut u8).write(1);
            }

            let tok_kind = ((lexer + 0x14) as *const i32).read();
            if tok_kind == 4 || tok_kind == 0x13 {
                break;
            }

            lexer_next(lexer);
            let lexer = ((reader + 0x28) as *const usize).read();
            if ((lexer + 0x18) as *const u8).read() == b'@' {
                let expanded = EXPAND_VAR_FN.get()(reader, var_buf.0.as_mut_ptr());
                std::ptr::copy_nonoverlapping(expanded, (lexer + 0x14) as *mut u8, TOKEN_SIZE);
            }

            let str_ptr = (lexer + 0x18) as *const u8;
            let val: u16 = match fast_parse_decimal_u16(str_ptr) {
                Some((v, text_len)) => {
                    let mut text = [0u8; 10];
                    std::ptr::copy_nonoverlapping(str_ptr, text.as_mut_ptr(), text_len);
                    last_fast_token = Some((((lexer + 0x14) as *const i32).read(), text, text_len));
                    if check {
                        let mut native_val: i32 = 0;
                        let ok = CRT_SSCANF_FN.get()(str_ptr, fmt_d, &mut native_val);
                        let expected = if ok == 0 { 0 } else { native_val as u16 };
                        speed::compared(&SPEED_UP, ok != 0 && v == expected, || format!("read_u16_array mismatch: fast={v} native={expected} ok={ok}"));
                        expected
                    } else {
                        v
                    }
                }
                None => {
                    // Mirror vanilla `0x41efc0`: copy the full token into `reader + 0x440`
                    // before `sscanf` / `REPORT_ERROR_FN` so error diagnostics see it.
                    std::ptr::copy_nonoverlapping((lexer + 0x14) as *const u8, (reader + 0x440) as *mut u8, TOKEN_SIZE);
                    last_fast_token = None;
                    let mut native_val: i32 = 0;
                    if CRT_SSCANF_FN.get()(str_ptr, fmt_d, &mut native_val) == 0 {
                        REPORT_ERROR_FN.get()(reader);
                        0
                    } else {
                        native_val as u16
                    }
                }
            };

            if idx < out_slice.len() {
                out_slice[idx] = val;
                idx += 1;
            }
        }

        // Preserve `reader + 0x440` holding the last parsed integer token (not
        // the lookahead `}` / EOF now sitting in `lexer + 0x14`).
        if let Some((kind, text, len)) = last_fast_token {
            ((reader + 0x440) as *mut i32).write(kind);
            std::ptr::copy_nonoverlapping(text.as_ptr(), (reader + 0x444) as *mut u8, len);
        }

        let lexer = ((reader + 0x28) as *const usize).read();
        lexer_next(lexer);
        let lexer = ((reader + 0x28) as *const usize).read();
        if ((lexer + 0x18) as *const u8).read() == b'@' {
            let expanded = EXPAND_VAR_FN.get()(reader, var_buf.0.as_mut_ptr());
            std::ptr::copy_nonoverlapping(expanded, (lexer + 0x14) as *mut u8, TOKEN_SIZE);
        }
    });
}

#[inline]
fn alnum_digit(b: u8) -> Option<usize> {
    match b {
        b'0'..=b'9' => Some((b - b'0') as usize),
        b'A'..=b'Z' => Some((b - b'A') as usize + 10),
        b'a'..=b'z' => Some((b - b'a') as usize + 10),
        _ => None,
    }
}

#[inline]
fn encode_tag_key(b0: u8, b1: u8, b2: u8) -> Option<usize> {
    let d0 = alnum_digit(b0)?;
    let d1 = alnum_digit(b1)?;
    let d2 = alnum_digit(b2)?;
    Some((d0 * 36 + d1) * 36 + d2)
}

#[inline]
fn ascii_upper(b: u8) -> u8 {
    if b.is_ascii_lowercase() {
        b - 0x20
    } else {
        b
    }
}

struct TagCache {
    world_gen: u64,
    mgr: usize,
    country_count: i32,
    /// `0` means no entry for this uppercase `[0-9A-Z]{3}` code; otherwise the
    /// exact 8-byte `CTag` value stored in `country_mgr`'s bucket.
    /// `u64::MAX` marks a rare case-insensitive collision (fall back to bucket scan).
    table: Box<[u64]>,
}

impl TagCache {
    fn new() -> Self {
        Self { world_gen: 0, mgr: 0, country_count: -1, table: vec![0u64; TAG_TABLE_LEN].into_boxed_slice() }
    }

    unsafe fn refresh(&mut self, world_gen: u64, mgr: usize, country_count: i32) {
        self.table.fill(0);
        for bucket in 0..64usize {
            let base = mgr + bucket * 0x18;
            let count = ((base + 0x154) as *const i32).read();
            if count <= 0 {
                continue;
            }
            let ptr = ((base + 0x148) as *const usize).read();
            if ptr == 0 {
                continue;
            }
            let entries = std::slice::from_raw_parts(ptr as *const u64, count as usize);
            for &tag in entries {
                let bytes = tag.to_le_bytes();
                if let Some(key) = encode_tag_key(bytes[0], bytes[1], bytes[2]) {
                    let slot = &mut self.table[key];
                    if *slot == 0 {
                        *slot = tag;
                    } else if *slot != tag {
                        *slot = u64::MAX;
                    }
                }
            }
        }
        self.world_gen = world_gen;
        self.mgr = mgr;
        self.country_count = country_count;
    }
}

thread_local! {
    static TAG_CACHE: RefCell<Option<TagCache>> = const { RefCell::new(None) };
}

/// Inline zero-CRT exact match of `0x286120`'s 64-bucket linear scan.
#[inline]
unsafe fn bucket_scan(mgr: usize, s: *const u8, case_sensitive: u8) -> u64 {
    let b0 = *s;
    if b0 == 0 {
        return EMPTY_TAG;
    }
    let b1 = *s.add(1);
    let b2 = *s.add(2);
    let u0 = ascii_upper(b0) as i8 as i32;
    let u1 = ascii_upper(b1) as i8 as i32;
    let u2 = ascii_upper(b2) as i8 as i32;
    let sum = u0 + u1 + u2;
    if sum < 0 {
        return EMPTY_TAG;
    }
    let bucket = (sum & 0x3f) as usize;
    let base = mgr + bucket * 0x18;
    let count = ((base + 0x154) as *const i32).read();
    if count <= 0 {
        return EMPTY_TAG;
    }
    let ptr = ((base + 0x148) as *const usize).read();
    if ptr == 0 {
        return EMPTY_TAG;
    }
    let entries = std::slice::from_raw_parts(ptr as *const u64, count as usize);
    if case_sensitive == 0 {
        let want0 = ascii_upper(b0);
        let want1 = ascii_upper(b1);
        let want2 = ascii_upper(b2);
        for &tag in entries {
            let tb = tag.to_le_bytes();
            if ascii_upper(tb[0]) == want0 && (want0 == 0 || (ascii_upper(tb[1]) == want1 && (want1 == 0 || ascii_upper(tb[2]) == want2))) {
                return tag;
            }
        }
    } else {
        for &tag in entries {
            let tb = tag.to_le_bytes();
            if tb[0] == b0 && (b0 == 0 || (tb[1] == b1 && (b1 == 0 || tb[2] == b2))) {
                return tag;
            }
        }
    }
    EMPTY_TAG
}

#[called_by_game]
unsafe extern "C" fn lookup_tag(mgr: usize, out_tag: *mut u64, str_ptr: *const u8, case_sensitive: u8) -> *mut u64 {
    eu4_harmony_core_base::guarded("tag lookup", || {
        if mgr == 0 || str_ptr.is_null() {
            *out_tag = EMPTY_TAG;
            return out_tag;
        }
        let b0 = *str_ptr;
        let fast_val = if b0 == 0 {
            EMPTY_TAG
        } else {
            let b1 = *str_ptr.add(1);
            let b2 = if b1 == 0 { 0 } else { *str_ptr.add(2) };
            if let Some(key) = encode_tag_key(b0, b1, b2) {
                let world_gen = crate::world_generation();
                let country_count = ((mgr + 0x100) as *const i32).read();
                let cached = TAG_CACHE
                    .try_with(|cell| {
                        let Ok(mut slot) = cell.try_borrow_mut() else {
                            return u64::MAX;
                        };
                        let cache = slot.get_or_insert_with(TagCache::new);
                        if cache.world_gen != world_gen || cache.mgr != mgr || cache.country_count != country_count || country_count <= 0 {
                            cache.refresh(world_gen, mgr, country_count);
                        }
                        cache.table[key]
                    })
                    .unwrap_or(u64::MAX);
                if cached == 0 {
                    EMPTY_TAG
                } else if cached == u64::MAX {
                    bucket_scan(mgr, str_ptr, case_sensitive)
                } else if case_sensitive != 0 {
                    let tb = cached.to_le_bytes();
                    if tb[0] == b0 && tb[1] == b1 && tb[2] == b2 {
                        cached
                    } else {
                        EMPTY_TAG
                    }
                } else {
                    cached
                }
            } else {
                bucket_scan(mgr, str_ptr, case_sensitive)
            }
        };

        if speed::checked(&SPEED_UP) {
            let mut native_val = 0u64;
            ORIGINAL_LOOKUP_TAG.get()(mgr, &mut native_val, str_ptr, case_sensitive);
            speed::compared(&SPEED_UP, fast_val == native_val, || format!("lookup_tag mismatch: fast={fast_val:#x} game={native_val:#x} cs={case_sensitive}"));
            *out_tag = native_val;
        } else {
            *out_tag = fast_val;
        }
        out_tag
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_decimal_u16_parses_plain_digits_and_defers_edge_cases() {
        unsafe {
            assert_eq!(fast_parse_decimal_u16(c"0".as_ptr().cast()), Some((0, 2)));
            assert_eq!(fast_parse_decimal_u16(c"4941".as_ptr().cast()), Some((4941, 5)));
            assert_eq!(fast_parse_decimal_u16(c"65535".as_ptr().cast()), Some((65535, 6)));
            assert_eq!(fast_parse_decimal_u16(c"123456789".as_ptr().cast()), Some((123456789u32 as u16, 10)));
            assert_eq!(fast_parse_decimal_u16(c"1234567890".as_ptr().cast()), None);
            assert_eq!(fast_parse_decimal_u16(c"-1".as_ptr().cast()), None);
            assert_eq!(fast_parse_decimal_u16(c" 12".as_ptr().cast()), None);
            assert_eq!(fast_parse_decimal_u16(c"12a".as_ptr().cast()), None);
            assert_eq!(fast_parse_decimal_u16(c"".as_ptr().cast()), None);
        }
    }

    #[test]
    fn encode_tag_key_is_bijective_over_alnum_3chars() {
        let k1 = encode_tag_key(b'T', b'U', b'R').unwrap();
        let k2 = encode_tag_key(b't', b'u', b'r').unwrap();
        let k3 = encode_tag_key(b'M', b'N', b'G').unwrap();
        assert_eq!(k1, k2);
        assert_ne!(k1, k3);
        assert!(k1 < TAG_TABLE_LEN);
        assert_eq!(encode_tag_key(b'-', b'-', b'-'), None);
    }
}
