//! Speed up save-game directory sorting (`0x113b990`) by pre-fetching every
//! entry's modification time once instead of calling `PHYSFS_getLastModTime`
//! inside `std::stable_sort`'s comparator (`O(N log N)` kernel `stat` calls).
//!
//! When the entries live under a single subfolder of the user folder (the
//! common case: `"save games/"` or a nested save directory), a single
//! `FindFirstFileW` directory scan retrieves every `FILETIME` in one pass and
//! converts it with PhysFS's own `0x1a05220` helper; any entry not found in
//! that listing falls back to a single `PHYSFS_getLastModTime` call.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::points::{Function, Point};
use eu4_harmony_core_native::speed_up::{self as speed, SpeedUp};
use std::collections::HashMap;
use std::ffi::{c_char, CString, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{FILETIME, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, FindNextFileW, WIN32_FIND_DATAW};

const SORT_BY_MTIME: usize = 0x113b990;
const PHYSFS_GET_LAST_MOD_TIME: usize = 0x19f7270;
const FILETIME_TO_MODTIME: usize = 0x1a05220;

type SortByMtime = unsafe extern "C" fn(usize, usize);
type GetLastModTime = unsafe extern "C" fn(*const c_char) -> i64;
type FileTimeToModTime = unsafe extern "C" fn(*const FILETIME) -> i64;

static ORIGINAL_SORT: Function<SortByMtime> = Function::new();
static GET_LAST_MOD_TIME_FN: Function<GetLastModTime> = Function::new();
static FILETIME_TO_MODTIME_FN: Function<FileTimeToModTime> = Function::new();

static USER_DIR: OnceLock<PathBuf> = OnceLock::new();

pub const SPEED_UP: SpeedUp = SpeedUp::new("save-list-sort", "loading", points, true);

pub fn set_user_dir(user_dir: &Path) {
    let _ = USER_DIR.set(user_dir.to_path_buf());
}

fn points() -> Vec<Point> {
    vec![
        Point::replace(
            SORT_BY_MTIME,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 b8 40 10 00 00 e8 46 7e 8f 00",
            "sort save-game entries by last modification time",
            sort_by_mtime as SortByMtime,
            &ORIGINAL_SORT,
        ),
        Point::keep(PHYSFS_GET_LAST_MOD_TIME, "48 83 ec 58 48 8b 05 3d a4 5c 00 48 33 c4 48 89 44 24 48", "PHYSFS_getLastModTime")
            .recorded(GET_LAST_MOD_TIME_FN.slot()),
        Point::keep(FILETIME_TO_MODTIME, "48 81 ec 38 01 00 00 48 8b 05 8a c4 5b 00 48 33 c4 48 89 84 24 20 01 00 00", "PhysFS FILETIME to Unix timestamp")
            .recorded(FILETIME_TO_MODTIME_FN.slot()),
    ]
}

fn split_parent_and_name(path: &str) -> Option<(&str, &str)> {
    let pos = path.rfind('/')?;
    let parent = &path[..pos];
    let name = &path[pos + 1..];
    if name.is_empty() {
        return None;
    }
    Some((parent, name))
}

fn safe_relative_dir(base: &Path, virtual_parent: &str) -> Option<PathBuf> {
    let mut out = base.to_path_buf();
    for part in virtual_parent.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') || part.contains('\\') {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

/// Scans `dir` once via `FindFirstFileW` and returns `lowercase_name -> FILETIME`.
fn scan_dir_filetimes(dir: &Path) -> Option<HashMap<String, FILETIME>> {
    let mut pattern: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if !pattern.ends_with(&[b'\\' as u16]) && !pattern.ends_with(&[b'/' as u16]) {
        pattern.push(b'\\' as u16);
    }
    pattern.push(b'*' as u16);
    pattern.push(0);

    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let handle = unsafe { FindFirstFileW(pattern.as_ptr(), &mut data) };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }

    let mut map = HashMap::new();
    loop {
        let len = data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len());
        let name = OsString::from_wide(&data.cFileName[..len]);
        if let Some(s) = name.to_str() {
            if s != "." && s != ".." {
                map.insert(s.to_lowercase(), data.ftLastWriteTime);
            }
        }
        if unsafe { FindNextFileW(handle, &mut data) } == 0 {
            break;
        }
    }
    unsafe {
        FindClose(handle);
    }
    Some(map)
}

unsafe fn physfs_mtime(bytes: &[u8]) -> i64 {
    if let Ok(cstr) = CString::new(bytes) {
        GET_LAST_MOD_TIME_FN.get()(cstr.as_ptr())
    } else {
        -1
    }
}

#[called_by_game]
unsafe extern "C" fn sort_by_mtime(vec_ptr: usize, dummy: usize) {
    eu4_harmony_core_base::guarded("save list sort", || {
        if vec_ptr == 0 {
            return;
        }
        let begin = (vec_ptr as *const usize).read();
        let end = ((vec_ptr + 8) as *const usize).read();
        if begin == 0 || end <= begin || !(end - begin).is_multiple_of(game_string::OBJECT) {
            ORIGINAL_SORT.get()(vec_ptr, dummy);
            return;
        }
        let count = (end - begin) / game_string::OBJECT;
        if count <= 1 {
            return;
        }

        // Batch-read modification times if every path sits in a subfolder of `USER_DIR`.
        let first_text = std::str::from_utf8(game_string::text(begin as *const u8)).ok();
        let scanned_parent = first_text.and_then(split_parent_and_name).map(|(p, _)| p.to_owned());
        let dir_times = scanned_parent
            .as_deref()
            .and_then(|parent| USER_DIR.get().and_then(|root| safe_relative_dir(root, parent)))
            .and_then(|dir| scan_dir_filetimes(&dir));

        let mut mtimes = Vec::with_capacity(count);
        for i in 0..count {
            let entry_ptr = (begin + i * game_string::OBJECT) as *const u8;
            let raw = game_string::text(entry_ptr);
            let fast = dir_times.as_ref().and_then(|map| {
                let s = std::str::from_utf8(raw).ok()?;
                let (parent, name) = split_parent_and_name(s)?;
                if scanned_parent.as_deref() != Some(parent) {
                    return None;
                }
                let ft = map.get(&name.to_lowercase())?;
                Some(FILETIME_TO_MODTIME_FN.get()(ft))
            });
            let mtime = match fast {
                Some(t) => {
                    if speed::checked(&SPEED_UP) {
                        let native = physfs_mtime(raw);
                        speed::compared(&SPEED_UP, t == native, || {
                            format!("save-list-sort mtime mismatch for {:?}: fast={t} game={native}", String::from_utf8_lossy(raw))
                        });
                        native
                    } else {
                        t
                    }
                }
                None => physfs_mtime(raw),
            };
            mtimes.push(mtime);
        }

        let mut order: Vec<usize> = (0..count).collect();
        // Match `0x113e5b0`: strictly descending by `mtime`, stable on ties.
        order.sort_by(|&a, &b| mtimes[b].cmp(&mtimes[a]));

        let slots = std::slice::from_raw_parts_mut(begin as *mut [u8; game_string::OBJECT], count);
        let reordered: Vec<[u8; game_string::OBJECT]> = order.iter().map(|&idx| slots[idx]).collect();
        slots.copy_from_slice(&reordered);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_and_relative_dir_rejects_traversal() {
        assert_eq!(split_parent_and_name("save games/test.eu4"), Some(("save games", "test.eu4")));
        assert_eq!(split_parent_and_name("save games/sub/a.eu4"), Some(("save games/sub", "a.eu4")));
        assert_eq!(split_parent_and_name("plain.eu4"), None);
        let root = Path::new(r"C:\Users\player\EU4");
        assert!(safe_relative_dir(root, "save games").is_some());
        assert!(safe_relative_dir(root, "save games/../secret").is_none());
        assert!(safe_relative_dir(root, "C:/Windows").is_none());
    }

    #[test]
    fn stable_descending_order_preserves_ties() {
        let mtimes = [100i64, 300, 200, 300, 100];
        let mut order: Vec<usize> = (0..mtimes.len()).collect();
        order.sort_by(|&a, &b| mtimes[b].cmp(&mtimes[a]));
        assert_eq!(order, vec![1, 3, 2, 0, 4]);
    }
}
