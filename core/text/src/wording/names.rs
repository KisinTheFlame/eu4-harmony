//! People's names family name first where their culture writes them so (East
//! Asian), when the player language asks for it, or where a mod marks the
//! family name with a leading `¿` (docs/game/countries/names.md).
//! The game always joins a person's given name, a space and their dynasty:
//! "Qizhen Zhu", "祁镇 朱". It does so for rulers, heirs and consorts in
//! 0xa4b2c0, which the court view, their tooltips and most messages use, and
//! in place for the heir in the lines on what follows the ruler's death
//! (0x318870).
//!
//! The player language's template (`EU4HARMONY_NAME_FAMILY_FIRST`, with
//! `$FAMILY$` and `$GIVEN$`) words unmarked East Asian names, and a space left
//! between two Chinese, Japanese or Korean characters is dropped: "朱祁镇",
//! but "Zhu Qizhen". Older CJK mods prefix surnames in `dynasty_names`,
//! `leader_names` and country histories with `¿` (0xBF) — without a trailing
//! space for Han/Japanese/Korean surnames (`"¿朱"`) and with a trailing space
//! for Manchu/Mongol ones (`"¿爱新觉罗 "`). Marked surnames are reordered for
//! any culture by stripping `¿` and placing the surname directly before the
//! given name, keeping any trailing space on the surname; generated leaders
//! and advisors (`0x313f40`) handle marked surnames the same way, while
//! `[...Dynasty.GetName]` (`0x5b9be0`) and the dynasty map mode (`0x10a9be0`)
//! strip the marker from standalone dynasty names without touching `CDynasty`
//! in memory so script triggers like `dynasty = "¿朱"` and saves keep matching.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_base::lang;
use eu4_harmony_core_base::loc;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::game_text;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{Function, Point};
use eu4_harmony_loc::Language;

// A ruler, heir or consort: their given name (a `std::string`, regnal number
// included), their dynasty, whose name is a `std::string` at +8, and their
// culture.
use eu4_harmony_core_native::objects::campaign::person::{CULTURE, DYNASTY, DYNASTY_NAME, GIVEN_NAME};
/// A culture: its key as in common/cultures and its group; a group's key.
const CULTURE_KEY: usize = 0x48;
const CULTURE_GROUP: usize = 0x88;
const GROUP_KEY: usize = 0x38;

/// Culture groups whose people put their family name first, the cultures in
/// them that do not, and cultures elsewhere that do (common/cultures).
const GROUPS: &[&str] = &["east_asian", "korean_g", "japanese_g"];
const EXCEPT: &[&str] = &["tibetan_new", "altaic_new", "zhuang_new", "manchu_new"];
const CULTURES: &[&str] = &["vietnamese"];

fn family_first(culture: &[u8], group: &[u8]) -> bool {
    let listed = |list: &[&str], key: &[u8]| list.iter().any(|k| k.as_bytes() == key);
    listed(CULTURES, culture) || (listed(GROUPS, group) && !listed(EXCEPT, culture))
}

/// Whether the person at `person` is of such a culture.
fn writes_family_first(m: &Memory, person: usize) -> bool {
    let read = || -> eu4_harmony_core_base::Result<bool> {
        let culture = m.ptr(person + CULTURE)?;
        let group = m.ptr(culture + CULTURE_GROUP)?;
        Ok(family_first(&game_string::read(m, culture + CULTURE_KEY)?, &game_string::read(m, group + GROUP_KEY)?))
    };
    read().unwrap_or(false)
}

/// Drops each space that stands between two Chinese, Japanese or Korean
/// characters.
fn close_cjk_spaces(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let gap = |i: usize| chars[i] == ' ' && i > 0 && i + 1 < chars.len() && game_text::is_cjk(chars[i - 1]) && game_text::is_cjk(chars[i + 1]);
    (0..chars.len()).filter(|&i| !gap(i)).map(|i| chars[i]).collect()
}

/// `text` (game text) whose `family` carries a leading legacy `¿` marker put
/// in family-first order: strips the marker (and any stray marker on `given`),
/// keeps any trailing space authored on `family` (e.g. `"¿爱新觉罗 "`) when a
/// given name follows, and leaves any suffix after the name (such as
/// `" (Regent)"`) in place.
fn reordered_marked(text: &[u8], given: &[u8], family: &[u8]) -> Option<Vec<u8>> {
    let family_clean = game_text::strip_family_first_marker(family)?;
    let prefix = [given, b" ", family].concat();
    let rest = text.strip_prefix(prefix.as_slice())?;
    let given_clean = game_text::strip_family_first_marker(given).unwrap_or(given);
    let family_clean = if given_clean.is_empty() { trim_trailing_spaces(family_clean) } else { family_clean };
    Some([family_clean, given_clean, rest].concat())
}

/// Reorders a generated leader's or advisor's name when `family` carries the
/// legacy `¿` marker: `0x313f40` builds `given` with a trailing space before
/// appending `family`, so stripping that separator and the marker produces
/// `family + given`.
fn leader_marked_name(given_with_space: &[u8], family: &[u8]) -> Option<Vec<u8>> {
    let family_clean = game_text::strip_family_first_marker(family)?;
    let given = given_with_space.strip_suffix(b" ").unwrap_or(given_with_space);
    let given = game_text::strip_family_first_marker(given).unwrap_or(given);
    let family_clean = if given.is_empty() { trim_trailing_spaces(family_clean) } else { family_clean };
    Some([family_clean, given].concat())
}

fn trim_trailing_spaces(mut text: &[u8]) -> &[u8] {
    while let Some(trimmed) = text.strip_suffix(b" ") {
        text = trimmed;
    }
    text
}

/// Formats a dynasty name for standalone map display: strips a leading legacy
/// `¿` marker and any trailing spaces that served only to separate surname
/// from given name.
fn format_dynasty_map_name(src: &[u8]) -> &[u8] {
    match game_text::strip_family_first_marker(src) {
        Some(rest) => trim_trailing_spaces(rest),
        None => src,
    }
}

/// Writes `formatted` into a `count`-byte C string buffer, truncating on a
/// whole character boundary with room for a NUL terminator and zero-padding
/// the rest.
fn copy_dynasty_map_bytes(dst: &mut [u8], formatted: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let max_bytes = dst.len() - 1;
    let copy_len = if formatted.len() > max_bytes { game_text::floor_boundary(formatted, max_bytes) } else { formatted.len() };
    dst[..copy_len].copy_from_slice(&formatted[..copy_len]);
    dst[copy_len..].fill(0);
}

/// `text` (game text) with `given`, a space and `family` at its start put in
/// `language`'s family-first order; None when it does not start so or the
/// language keeps the game's order.
fn reordered(language: Language, text: &[u8], given: &[u8], family: &[u8]) -> Option<Vec<u8>> {
    let prefix = [given, b" ", family].concat();
    let rest = text.strip_prefix(prefix.as_slice())?;
    let (family, given) = (game_text::to_utf8(family), game_text::to_utf8(given));
    let name = loc::framework_own(language, "EU4HARMONY_NAME_FAMILY_FIRST", &[("FAMILY", &family), ("GIVEN", &given)])?;
    Some([game_text::from_str(&close_cjk_spaces(&name)).as_slice(), rest].concat())
}

type FullName = unsafe extern "C" fn(usize, *mut u8) -> *mut u8;

static ORIGINAL_FULL_NAME: Function<FullName> = Function::new();

/// A ruler's, heir's or consort's full name (0xa4b2c0): the game's, then
/// reordered.
#[called_by_game]
extern "C" fn full_name(person: usize, out: *mut u8) -> *mut u8 {
    let original = ORIGINAL_FULL_NAME.get();
    let out = unsafe { original(person, out) };
    eu4_harmony_core_base::guarded("full name", || {
        let reorder = || -> Option<()> {
            let m = eu4_harmony_core_native::memory()?;
            let dynasty = m.ptr(person + DYNASTY).ok()?;
            if dynasty == 0 {
                return None;
            }
            let family = game_string::read(m, dynasty + DYNASTY_NAME).ok()?;
            if family.is_empty() {
                return None;
            }
            let marked = game_text::strip_family_first_marker(&family).is_some();
            if !marked && !writes_family_first(m, person) {
                return None;
            }
            let given = game_string::read(m, person + GIVEN_NAME).ok()?;
            let text = unsafe { game_string::text(out) };
            let name = if marked { reordered_marked(text, &given, &family)? } else { reordered(lang::player(), text, &given, &family)? };
            unsafe { game_string::assign(out, &name) };
            Some(())
        };
        reorder();
    });
    out
}

/// Where the heir's given name in the `std::string` `name` gets `suffix` (a
/// space and the dynasty): the heir's name in family-first order when their
/// dynasty is marked with `¿` or their culture writes it so, else the suffix
/// appended as the game does.
#[called_by_game]
extern "C" fn heir_name(name: *mut u8, suffix: *const u8, len: usize, heir: usize) {
    unsafe {
        let suffix = std::slice::from_raw_parts(suffix, len);
        let family_first_name = || -> Option<Vec<u8>> {
            let family = suffix.strip_prefix(b" ")?;
            let given = game_string::text(name);
            let text = [given, suffix].concat();
            if let Some(marked) = reordered_marked(&text, given, family) {
                return Some(marked);
            }
            let m = eu4_harmony_core_native::memory()?;
            if !writes_family_first(m, heir) {
                return None;
            }
            reordered(lang::player(), &text, given, family)
        };
        match family_first_name() {
            Some(text) => game_string::assign(name, &text),
            None => game_string::append(name as usize, suffix),
        }
    }
}

/// Where a generated leader's or advisor's given name in `name` (`given + " "`)
/// gets `family` appended (`0x3142f7`): reorders when `family` carries the
/// legacy `¿` marker, else appends as the game does.
#[called_by_game]
extern "C" fn leader_name(name: *mut u8, family: *const u8, len: usize) {
    unsafe {
        let family = std::slice::from_raw_parts(family, len);
        match leader_marked_name(game_string::text(name), family) {
            Some(text) => game_string::assign(name, &text),
            None => game_string::append(name as usize, family),
        }
    }
}

resume!(LEADER_RESUME: LEADER_DONE = 0x3142fc);

/// Replaces `call append` (0x932f0) at `0x3142f7` in `0x313f40` where the
/// leader or advisor family name (`rdx`, `r8` bytes) is appended to `rcx`.
#[unsafe(naked)]
extern "C" fn leader_name_stub() {
    std::arch::naked_asm!(
        call_rust!(call leader),
        "jmp qword ptr [rip + {done}]",
        leader = sym leader_name,
        done = sym LEADER_DONE,
    );
}

type DynastyGetName = unsafe extern "C" fn(usize, *mut u8, usize) -> *mut u8;

static ORIGINAL_DYNASTY_GET_NAME: Function<DynastyGetName> = Function::new();

/// `[...Dynasty.GetName]` (`0x5b9be0`): runs the game's function, then strips a
/// leading legacy `¿` marker from the copied string. Any trailing space is kept
/// so mod templates like `[Root.Monarch.Dynasty.GetName][Root.Monarch.GetName]`
/// preserve the spacing in Manchu/Mongol surnames.
#[called_by_game]
extern "C" fn dynasty_get_name(dynasty: usize, out: *mut u8, arg: usize) -> *mut u8 {
    let original = ORIGINAL_DYNASTY_GET_NAME.get();
    let out = unsafe { original(dynasty, out, arg) };
    eu4_harmony_core_base::guarded("dynasty GetName", || {
        let should_strip = eu4_harmony_core_native::memory().and_then(|m| m.i32(arg + 0x20).ok()) == Some(0);
        if should_strip {
            unsafe {
                if let Some(clean) = game_text::strip_family_first_marker(game_string::text(out)) {
                    let clean = clean.to_vec();
                    game_string::assign(out, &clean);
                }
            }
        }
    });
    out
}

/// Replaces `strncpy(dst, src, count)` at `0x10ab97c` when building dynasty
/// map mode labels: reads past `count` so a leading `¿` marker is stripped
/// before truncating on a UTF-8 character boundary, trims trailing spaces so
/// single-character dynasties stay upright and centered, and always NUL-pads
/// the slot so `0xfd5b70`'s `strlen` never reads into uninitialized stack bytes.
#[called_by_game]
unsafe extern "C" fn copy_dynasty_map_name(dst: *mut u8, src: *const u8, count: usize) -> *mut u8 {
    let source = game_text::up_to_nul(src, count.saturating_add(64));
    let formatted = format_dynasty_map_name(source);
    copy_dynasty_map_bytes(std::slice::from_raw_parts_mut(dst, count), formatted);
    dst
}

resume!(DYNASTY_MAP_RESUME: DYNASTY_MAP_DONE = 0x10ab981);

/// Replaces `call strncpy` (`0x1a4b410`) at `0x10ab97c` in `0x10a9be0`.
#[unsafe(naked)]
extern "C" fn dynasty_map_name_stub() {
    std::arch::naked_asm!(
        call_rust!(call copy -> rax),
        "jmp qword ptr [rip + {done}]",
        copy = sym copy_dynasty_map_name,
        done = sym DYNASTY_MAP_DONE,
    );
}

macro_rules! heir_stub {
    ($stub:ident, $done:ident, $resume:ident, $rva:expr) => {
        resume!($resume: $done = $rva);

        /// Replaces `call append` (0x932f0) of the heir's given name in
        /// `rcx` with " " + dynasty (`rdx`, `r8` bytes); the heir is in `rbx`.
        #[unsafe(naked)]
        extern "C" fn $stub() {
            std::arch::naked_asm!(
                call_rust!("mov r9, rbx", call heir),
                "jmp qword ptr [rip + {done}]",
                heir = sym heir_name,
                done = sym $done,
            );
        }
    };
}

heir_stub!(heir_succeeds_stub, SUCCEEDS_DONE, SUCCEEDS_RESUME, 0x31925c);
heir_stub!(heir_regency_stub, REGENCY_DONE, REGENCY_RESUME, 0x319329);

pub fn points() -> Vec<Point> {
    let stub = |f: extern "C" fn()| f as *const () as usize;
    vec![
        Point::replace(0xa4b2c0usize, "48 89 5c 24 18 48 89 54 24 10 55 56 57 48 8b ec", "person's full name", full_name as FullName, &ORIGINAL_FULL_NAME),
        // How 0xa4b2c0 joins them: the given name, a space, the dynasty's name.
        Point::keep(0xa4b2dfusize, "48 8d 51 28", "person given name"),
        Point::keep(0xa4b44cusize, "48 8b 57 68 48 83 c2 08", "person dynasty name"),
        Point::keep(0xa4b468usize, "66 c7 45 b8 20 00", "person name separator"),
        Point::keep(0x280abausize, "48 8b 41 60", "person culture"),
        Point::keep(0x27e8a7usize, "4c 8d 76 48", "culture key"),
        Point::keep(0x280952usize, "48 8b 91 88 00 00 00", "culture group"),
        Point::keep(0x27ca3cusize, "48 8d 71 38", "culture group key"),
        // The ruler's death lines: the heir (rbx) was the given name's owner.
        Point::keep(0x3191fausize, "48 8b cb", "heir for the death lines"),
        Point::keep(0x319252usize, "48 8d 4c 24 40", "heir name for succession"),
        Point::jump(0x319257usize, "e8 94 a0 d7 ff", "heir name and dynasty for succession", stub(heir_succeeds_stub), &SUCCEEDS_RESUME),
        Point::keep(0x31931fusize, "48 8d 4c 24 40", "heir name for regency"),
        Point::jump(0x319324usize, "e8 c7 9f d7 ff", "heir name and dynasty for regency", stub(heir_regency_stub), &REGENCY_RESUME),
        // Generated leaders and advisors (0x313f40): given + " " gets family appended.
        Point::keep(0x3142f2usize, "48 8d 4c 24 30", "generated leader given name"),
        Point::jump(0x3142f7usize, "e8 f4 ef d7 ff", "generated leader family name append", stub(leader_name_stub), &LEADER_RESUME),
        // `[...Dynasty.GetName]` scope property.
        Point::replace(
            0x5b9be0usize,
            "41 83 78 20 00 48 8b c2 75 28 48 83 79 20 10 48",
            "dynasty GetName localisation property",
            dynasty_get_name as DynastyGetName,
            &ORIGINAL_DYNASTY_GET_NAME,
        ),
        // Dynasty map mode labels (0x10a9be0): dynasty name copied into the 45-byte map label slot.
        Point::keep(0x10ab959usize, "49 8d 57 08", "dynasty map label source").uses(&[DYNASTY_NAME]),
        Point::keep(0x10ab976usize, "41 b8 2d 00 00 00", "dynasty map label capacity"),
        Point::jump(0x10ab97cusize, "e8 8f fa 99 00", "dynasty map label copy", stub(dynasty_map_name_stub), &DYNASTY_MAP_RESUME),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn east_asian_cultures_put_the_family_first() {
        assert!(family_first(b"chihan", b"east_asian"));
        assert!(family_first(b"korean", b"korean_g"));
        assert!(family_first(b"japanese", b"japanese_g"));
        assert!(family_first(b"vietnamese", b"southeastasian_group"));
        assert!(!family_first(b"tibetan_new", b"east_asian"));
        assert!(!family_first(b"khmer", b"southeastasian_group"));
        assert!(!family_first(b"english", b"british"));
    }

    #[test]
    fn chinese_puts_the_family_first_and_closes_the_gap_between_characters() {
        let chinese = Language::SimpChinese;
        assert_eq!(reordered(chinese, b"Qizhen Zhu", b"Qizhen", b"Zhu").as_deref(), Some(&b"Zhu Qizhen"[..]));
        let cjk = game_text::from_str("祁镇 朱");
        let (given, family) = (game_text::from_str("祁镇"), game_text::from_str("朱"));
        assert_eq!(reordered(chinese, &cjk, &given, &family), Some(game_text::from_str("朱祁镇")));
        // A regency's title after the name stays where it is.
        assert_eq!(reordered(chinese, b"Qizhen Zhu (Regent)", b"Qizhen", b"Zhu").as_deref(), Some(&b"Zhu Qizhen (Regent)"[..]));
        assert_eq!(reordered(chinese, b"Qizhen", b"Qizhen", b"Zhu"), None);
        assert_eq!(reordered(Language::English, b"Qizhen Zhu", b"Qizhen", b"Zhu"), None);
    }

    #[test]
    fn legacy_inverted_question_mark_reorders_and_strips_the_marker() {
        // Han surname without trailing space.
        let (given, family) = (game_text::from_str("元璋"), game_text::from_str("¿朱"));
        let full = game_text::from_str("元璋 ¿朱");
        assert_eq!(reordered_marked(&full, &given, &family), Some(game_text::from_str("朱元璋")));
        // Regnal numeral and regency suffix stay attached in order.
        let (given_num, full_regent) = (game_text::from_str("元璋 II"), game_text::from_str("元璋 II ¿朱 (摄政)"));
        assert_eq!(reordered_marked(&full_regent, &given_num, &family), Some(game_text::from_str("朱元璋 II (摄政)")));
        // Manchu/Mongol surname with deliberate trailing space keeps that space.
        let (manchu_given, manchu_family) = (game_text::from_str("努尔哈赤"), game_text::from_str("¿爱新觉罗 "));
        let manchu_full = game_text::from_str("努尔哈赤 ¿爱新觉罗 ");
        assert_eq!(reordered_marked(&manchu_full, &manchu_given, &manchu_family), Some(game_text::from_str("爱新觉罗 努尔哈赤")));
        // Stray marker on the given name is stripped too.
        let (stray_given, stray_family) = (game_text::from_str("¿季犛"), game_text::from_str("¿胡"));
        let stray_full = game_text::from_str("¿季犛 ¿胡");
        assert_eq!(reordered_marked(&stray_full, &stray_given, &stray_family), Some(game_text::from_str("胡季犛")));
        // Empty given name drops any trailing space on the marked surname.
        assert_eq!(reordered_marked(&game_text::from_str(" ¿爱新觉罗 "), b"", &manchu_family), Some(game_text::from_str("爱新觉罗")));
        // Unmarked surnames return None so the culture-based path handles them.
        assert_eq!(reordered_marked(&game_text::from_str("祁镇 朱"), &game_text::from_str("祁镇"), &game_text::from_str("朱")), None);
    }

    #[test]
    fn generated_leaders_reorder_marked_surnames_and_keep_unmarked_ones() {
        assert_eq!(leader_marked_name(&game_text::from_str("尚烈 "), &game_text::from_str("¿朱")), Some(game_text::from_str("朱尚烈")));
        assert_eq!(
            leader_marked_name(&game_text::from_str("哈剌 旭烈兀 "), &game_text::from_str("¿苏伦 赤那 ")),
            Some(game_text::from_str("苏伦 赤那 哈剌 旭烈兀"))
        );
        assert_eq!(leader_marked_name(&game_text::from_str("尚烈"), &game_text::from_str("¿朱")), Some(game_text::from_str("朱尚烈")));
        assert_eq!(leader_marked_name(&game_text::from_str("¿季犛 "), &game_text::from_str("¿胡")), Some(game_text::from_str("胡季犛")));
        assert_eq!(leader_marked_name(b"", &game_text::from_str("¿爱新觉罗 ")), Some(game_text::from_str("爱新觉罗")));
        assert_eq!(leader_marked_name(&game_text::from_str("尚烈 "), &game_text::from_str("朱")), None);
    }

    #[test]
    fn dynasty_map_name_strips_marker_and_trailing_space() {
        assert_eq!(format_dynasty_map_name(&game_text::from_str("¿朱")), game_text::from_str("朱"));
        assert_eq!(format_dynasty_map_name(&game_text::from_str("¿爱新觉罗 ")), game_text::from_str("爱新觉罗"));
        assert_eq!(format_dynasty_map_name(b"von Habsburg"), b"von Habsburg");
        // A 45-byte slot truncates on a UTF-8 boundary and always stays NUL-terminated.
        let long = game_text::from_str("¿爱新觉罗博尔济吉特乌拉那拉叶赫那拉");
        let mut slot = [0xAAu8; 45];
        copy_dynasty_map_bytes(&mut slot, format_dynasty_map_name(&long));
        assert_eq!(slot[44], 0);
        let nul = slot.iter().position(|&b| b == 0).unwrap();
        assert_eq!(nul, 42);
        assert_eq!(std::str::from_utf8(&slot[..nul]).unwrap(), "爱新觉罗博尔济吉特乌拉那拉叶");
    }
}
