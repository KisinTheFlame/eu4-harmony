//! In-game achievement list localisation and Simplified Chinese pinyin sorting.
//!
//! When the game parses `common/achievements.txt` (`0x96ed0` -> `0x958b0`), it
//! already resolves each achievement's `localization` key into `<key>_NAME`
//! (`definition + 0x30`) and `<key>_DESC` (`definition + 0x50`) through the
//! normal localisation table. However, the getters `0x95d30` and `0x95ed0`
//! prefer the platform achievement's name/description (`definition + 0x70`,
//! Steam's `ISteamUserStats::GetAchievementDisplayAttribute`) whenever the
//! platform returns a non-empty string, and narrow that UTF-8 text to
//! Windows-1252 through `0x1705e00`. Because Steam only carries the four
//! vanilla languages for EU4, language mods' translations of
//! `localisation/achievements_l_<lang>.yml` were shadowed while online.
//!
//! This module reverses the precedence:
//!
//! 1. Return the game's own localized text (`definition + 0x30` / `+0x50`)
//!    whenever it is non-empty.
//! 2. Fall back to the platform achievement's text when the localized string
//!    is empty (e.g., a custom achievement without a `localization` field),
//!    converting UTF-8 into game text without turning non-1252 characters into
//!    `?`.
//! 3. When the player language is Simplified Chinese, sort the achievement
//!    window's lists (`0xdee070`) in place using Windows' `"zh-CN"` collation
//!    (pinyin order) instead of raw UTF-8 byte order.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_base::lang;
use eu4_harmony_core_native::{
    containers, game_string, game_text,
    objects::world::{Achievement, PlatformAchievement},
    points::{Function, Point},
};
use eu4_harmony_loc::Language;
use windows_sys::Win32::Globalization::{LCMapStringEx, LCMAP_SORTKEY};

/// `CAchievement::GetName(this, out) -> out`.
const GET_NAME: usize = 0x95d30;
/// `CAchievement::GetDesc(this, out) -> out`.
const GET_DESC: usize = 0x95ed0;
/// `SortAchievementList(CArray<CAchievement*>*)`: sorts pending and completed
/// lists before populating `achievements_window` (`0xdee9e0`).
const SORT_LIST: usize = 0xdee070;

/// Offsets on one achievement definition (`CAchievement`, 0x130 bytes).
const LOCAL_NAME: usize = Achievement::LOCAL_NAME;
const LOCAL_DESC: usize = Achievement::LOCAL_DESC;
const PLATFORM: usize = Achievement::PLATFORM;
/// Vtable slots on the platform achievement object (`0x1da5598`).
const PLATFORM_NAME_SLOT: usize = PlatformAchievement::GET_NAME;
const PLATFORM_DESC_SLOT: usize = PlatformAchievement::GET_DESC;

/// Offsets on `CArray<CAchievement*>` passed to [`SORT_LIST`].
const LIST_DATA: usize = containers::ARRAY_DATA;
const LIST_COUNT: usize = containers::ARRAY_COUNT;

type GetText = unsafe extern "C" fn(*const u8, *mut u8) -> *mut u8;
type SortList = unsafe extern "C" fn(*mut u8);

static ORIGINAL_GET_NAME: Function<GetText> = Function::new();
static ORIGINAL_GET_DESC: Function<GetText> = Function::new();
static ORIGINAL_SORT_LIST: Function<SortList> = Function::new();

/// Converts a platform UTF-8 string into game text, preserving bytes verbatim
/// if the platform ever returns invalid UTF-8.
fn platform_to_game_text(raw: &[u8]) -> Vec<u8> {
    match std::str::from_utf8(raw) {
        Ok(utf8) => game_text::from_str(utf8),
        Err(_) => raw.to_vec(),
    }
}

/// Chooses the game's localized text when present, otherwise converts the
/// platform text into game text.
fn resolve_text(local: &[u8], platform: Option<&[u8]>) -> Vec<u8> {
    if !local.is_empty() {
        return local.to_vec();
    }
    match platform {
        Some(raw) if !raw.is_empty() => platform_to_game_text(raw),
        _ => Vec::new(),
    }
}

/// Reads an achievement's localized text, falling back to its platform object
/// if the localized field is empty.
///
/// # Safety
/// `definition` must point to a live `CAchievement` object (or be null).
unsafe fn read_achievement_text(definition: *const u8, local_offset: usize, platform_slot: usize) -> Vec<u8> {
    if definition.is_null() {
        return Vec::new();
    }
    let local = game_string::text(definition.add(local_offset));
    if !local.is_empty() {
        return local.to_vec();
    }
    let platform = (definition.add(PLATFORM) as *const *const u8).read_unaligned();
    let platform_bytes = if !platform.is_null() {
        let vtable = (platform as *const *const usize).read_unaligned();
        let getter: unsafe extern "C" fn(*const u8) -> *const u8 = std::mem::transmute(vtable.byte_add(platform_slot).read_unaligned());
        let text_ptr = getter(platform);
        (!text_ptr.is_null()).then(|| game_string::text(text_ptr))
    } else {
        None
    };
    resolve_text(local, platform_bytes)
}

#[called_by_game]
unsafe extern "C" fn get_name(definition: *const u8, out: *mut u8) -> *mut u8 {
    let text = read_achievement_text(definition, LOCAL_NAME, PLATFORM_NAME_SLOT);
    game_string::construct(out, &text);
    out
}

#[called_by_game]
unsafe extern "C" fn get_desc(definition: *const u8, out: *mut u8) -> *mut u8 {
    let text = read_achievement_text(definition, LOCAL_DESC, PLATFORM_DESC_SLOT);
    game_string::construct(out, &text);
    out
}

/// `"zh-CN\0"` as UTF-16: Windows' default collation for Simplified Chinese is
/// pinyin order (with Latin letters sorted alphabetically).
const ZH_CN: [u16; 6] = [b'z' as u16, b'h' as u16, b'-' as u16, b'C' as u16, b'N' as u16, 0];

/// Builds a Windows `"zh-CN"` (pinyin) sort key for `text`, or `None` when
/// empty or if Windows fails to produce a key.
fn zh_cn_sort_key(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let src_len = i32::try_from(utf16.len()).ok()?;
    // With LCMAP_SORTKEY, LCMapStringEx takes and returns byte counts even
    // though lpDestStr is typed as *mut u16.
    let needed =
        unsafe { LCMapStringEx(ZH_CN.as_ptr(), LCMAP_SORTKEY, utf16.as_ptr(), src_len, std::ptr::null_mut(), 0, std::ptr::null(), std::ptr::null(), 0) };
    if needed <= 0 {
        return None;
    }
    let mut wide = vec![0u16; (needed as usize).div_ceil(2)];
    let written =
        unsafe { LCMapStringEx(ZH_CN.as_ptr(), LCMAP_SORTKEY, utf16.as_ptr(), src_len, wide.as_mut_ptr(), needed, std::ptr::null(), std::ptr::null(), 0) };
    if written <= 0 || written > needed {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, written as usize) };
    Some(bytes.to_vec())
}

/// Computes a sort key for a game-text achievement name under Simplified
/// Chinese pinyin collation, falling back to plain UTF-8 bytes if Windows
/// returns no sort key.
fn pinyin_key(game_bytes: &[u8]) -> (Vec<u8>, String) {
    let plain = game_text::plain(game_bytes);
    let key = zh_cn_sort_key(&plain).unwrap_or_else(|| plain.as_bytes().to_vec());
    (key, plain)
}

#[called_by_game]
unsafe extern "C" fn sort_list(list: *mut u8) {
    if lang::player() != Language::SimpChinese || list.is_null() {
        ORIGINAL_SORT_LIST.get()(list);
        return;
    }
    let count = (list.add(LIST_COUNT) as *const i32).read_unaligned();
    if count <= 1 {
        return;
    }
    let data = (list.add(LIST_DATA) as *const *mut *const u8).read_unaligned();
    if data.is_null() {
        return;
    }
    let entries = std::slice::from_raw_parts_mut(data, count as usize);
    let mut keyed: Vec<(*const u8, Vec<u8>, String)> = entries
        .iter()
        .map(|&def| {
            let raw = read_achievement_text(def, LOCAL_NAME, PLATFORM_NAME_SLOT);
            let (key, plain) = pinyin_key(&raw);
            (def, key, plain)
        })
        .collect();
    keyed.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
    for (slot, (def, _, _)) in entries.iter_mut().zip(keyed) {
        *slot = def;
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace(
            GET_NAME,
            "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 48",
            "achievement name preferring localisation",
            get_name as GetText,
            &ORIGINAL_GET_NAME,
        ),
        Point::replace(
            GET_DESC,
            "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 48",
            "achievement description preferring localisation",
            get_desc as GetText,
            &ORIGINAL_GET_DESC,
        ),
        Point::replace(SORT_LIST, "40 55 56 57 41 54 41 55 41 56 41 57 b8 60 10 00", "achievement list sort", sort_list as SortList, &ORIGINAL_SORT_LIST),
        // Verify the field offsets and platform vtable slots we read.
        Point::keep(0x95d73usize, "48 8b 49 70", "achievement name platform pointer").uses(&[PLATFORM]),
        Point::keep(0x95d83usize, "ff 50 30", "achievement name platform getter").uses(&[PLATFORM_NAME_SLOT]),
        Point::keep(0x95e78usize, "48 8d 56 30", "achievement localized name").uses(&[LOCAL_NAME]),
        Point::keep(0x95f13usize, "48 8b 49 70", "achievement description platform pointer").uses(&[PLATFORM]),
        Point::keep(0x95f23usize, "ff 50 38", "achievement description platform getter").uses(&[PLATFORM_DESC_SLOT]),
        Point::keep(0x96018usize, "48 8d 56 50", "achievement localized description").uses(&[LOCAL_DESC]),
        Point::keep(0xdee131usize, "4c 8b 7b 08", "achievement list data pointer").uses(&[LIST_DATA]),
        Point::keep(0xdee135usize, "48 63 43 14", "achievement list count").uses(&[LIST_COUNT]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_localized_text_over_platform_text() {
        let local = game_text::from_str("为了荣耀");
        let platform = "For the Glory".as_bytes();
        assert_eq!(resolve_text(&local, Some(platform)), local);
    }

    #[test]
    fn falls_back_to_platform_utf8_when_localized_text_is_empty() {
        let platform = "Azur semé de lis or — 荣耀".as_bytes();
        let resolved = resolve_text(b"", Some(platform));
        assert_eq!(game_text::to_utf8(&resolved), "Azur semé de lis or — 荣耀");
        assert_eq!(resolve_text(b"", None), b"");
        assert_eq!(resolve_text(b"", Some(b"")), b"");
    }

    #[test]
    fn sorts_simplified_chinese_names_by_pinyin() {
        let mut names = ["为了荣耀", "强大的陆军", "巴塞尔", "阿兹特克", "大明", "Basileus", "An early Reich"];
        names.sort_by_key(|name| pinyin_key(&game_text::from_str(name)));
        assert_eq!(names, ["An early Reich", "Basileus", "阿兹特克", "巴塞尔", "大明", "强大的陆军", "为了荣耀"]);
    }

    #[test]
    fn ignores_color_codes_when_building_pinyin_sort_key() {
        let plain = pinyin_key(&game_text::from_str("为了荣耀"));
        let colored = pinyin_key(&game_text::from_str("§Y为了荣耀§!"));
        assert_eq!(plain, colored);
    }

    #[test]
    fn handles_empty_name_in_pinyin_sort_key() {
        let (key, plain) = pinyin_key(b"");
        assert!(key.is_empty());
        assert!(plain.is_empty());
    }
}
