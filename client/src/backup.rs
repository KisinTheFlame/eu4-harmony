//! The backup and restore of `eu4-harmony backup` and `restore`, and of the
//! claim of `cargo xtask game`: the player's files a run of the game
//! may change, backed up before it and put back after it. The game rewrites
//! a save it loads and rotates its autosaves, rewrites its settings when it
//! applies them, and rewrites its login cache.
//!
//! A backup is a folder with `files\` (the copies, by their paths under the
//! user folder), `items.txt` (what was backed up, one a line), `copied.txt`
//! (every file copied, by its path under the user folder), `crashes.txt`
//! (the crash folders there were) and `user-folder.txt`.
use crate::Result;
use eu4_harmony_folders::{UserFolder, HARMONY, SAVE_GAMES};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// The folders a run may change, under the user folder; every file at its
/// top is added to them.
const FOLDERS: [&str; 2] = [SAVE_GAMES, HARMONY];
/// Where a restore puts a copy, in the user folder, before the copy takes
/// the place of what is there.
const STAGE: &str = ".eu4-harmony-restoring";

/// The user folder, absolute, which must be there.
pub fn user_folder(user: &Path) -> Result<PathBuf> {
    let user = std::path::absolute(user).map_err(|e| format!("{}: {e}", user.display()))?;
    if !user.is_dir() {
        return Err(format!("no user folder at {}", user.display()));
    }
    println!("user folder: {}", user.display());
    Ok(user)
}

/// Copies the player's files into `dir`, a folder that does not exist yet.
pub fn backup(user: &Path, dir: &Path) -> Result<()> {
    let dir = std::path::absolute(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if dir.exists() {
        return Err(format!("{} exists already; name a new folder", dir.display()));
    }
    fs::create_dir_all(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let mut items: Vec<String> = FOLDERS.iter().map(|f| f.to_string()).collect();
    items.extend(top_files(user)?);
    for item in &items {
        let from = user.join(item);
        if !from.exists() {
            println!("  {item} (none)");
            continue;
        }
        copy_tree(&from, &dir.join("files").join(item))?;
        println!("  {item}");
    }
    let mut copied = Vec::new();
    for item in &items {
        copied.extend(files(&dir.join("files"), item)?.into_keys());
    }
    write_lines(&dir.join("copied.txt"), &copied)?;
    write_lines(&dir.join("items.txt"), &items)?;
    write_lines(&dir.join("crashes.txt"), &UserFolder::new(user).crash_folders()?)?;
    write_lines(&dir.join("user-folder.txt"), &[user.display().to_string()])?;
    println!("backed up to {}; afterwards: eu4-harmony restore \"{}\"", dir.display(), dir.display());
    Ok(())
}

/// Lists what changed since the backup in `dir`, puts every file back as the
/// backup has it, compares each, and removes the crash folders the run left
/// unless `keep_crashes`, and the backup once all match unless `keep`.
///
/// Nothing the backup has no whole copy of is removed: a backup missing a
/// file it copied is refused before anything changes, and each copy is made
/// beside its target, and compared, before it takes the target's place.
pub fn restore(user: &Path, dir: &Path, keep: bool, keep_crashes: bool) -> Result<()> {
    let dir = std::path::absolute(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let saved = dir.join("files");
    let from = read_lines(&dir.join("user-folder.txt")).map_err(|_| format!("{} holds no backup of eu4-harmony backup", dir.display()))?;
    let from = from.first().map(String::as_str).unwrap_or_default();
    // Windows' paths are the same in any case.
    if !from.eq_ignore_ascii_case(&user.display().to_string()) {
        return Err(format!("the backup is of {from}, not of {}; pass --user-dir", user.display()));
    }

    // What was backed up, and the files the run added at the top.
    let items: BTreeSet<String> = read_lines(&dir.join("items.txt"))?.into_iter().chain(top_files(user)?).collect();
    // A backup made before `copied.txt` is taken as its copies are; an existing
    // `copied.txt` that cannot be read aborts restore instead of bypassing verification.
    let copied: Option<BTreeSet<String>> = match read_optional_lines(&dir.join("copied.txt"))? {
        Some(lines) => Some(lines.into_iter().collect()),
        None => {
            eprintln!("warning: {} is missing; skipping backup completeness check", dir.join("copied.txt").display());
            None
        }
    };
    let mut backed_up = BTreeMap::new();
    for item in &items {
        let before = files(&saved, item)?;
        if let Some(copied) = &copied {
            let under = format!("{item}\\");
            let listed = copied.iter().filter(|p| *p == item || p.starts_with(&under)).count();
            let missing = copied.iter().filter(|p| (*p == item || p.starts_with(&under)) && !before.contains_key(*p)).count();
            if missing > 0 {
                return Err(format!(
                    "the backup's copy of {item} misses {missing} of its {listed} file(s): nothing is put back, and the backup stays at {}",
                    dir.display()
                ));
            }
        }
        backed_up.insert(item.clone(), (saved.join(item).exists(), before));
    }
    // What a restore that did not end left there is a copy of what its
    // backup has, which that backup keeps until every file matches.
    let stage = user.join(STAGE);
    remove_tree(&stage)?;

    let mut differ = 0;
    for (item, (had_copy, before)) in &backed_up {
        let now = files(user, item)?;
        for (path, file) in &now {
            match before.get(path) {
                None => println!("  added:   {path}"),
                Some(copy) if !same(copy, file) => println!("  changed: {path}"),
                Some(_) => {}
            }
        }
        for path in before.keys().filter(|p| !now.contains_key(*p)) {
            println!("  deleted: {path}");
        }
        let target = user.join(item);
        if *had_copy {
            let staged = stage.join(item);
            if let Err(e) = copy_tree(&saved.join(item), &staged).and_then(|()| whole(&stage, item, before)) {
                let _ = remove_tree(&stage);
                return Err(format!("{e}; {} is left as it is, and the backup stays at {}", target.display(), dir.display()));
            }
            remove_tree(&target)?;
            fs::rename(&staged, &target)
                .map_err(|e| format!("cannot move {} to {}: {e}; the backup stays at {}", staged.display(), target.display(), dir.display()))?;
        } else {
            remove_tree(&target)?;
        }
        let after = files(user, item)?;
        for path in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
            let restored = matches!((before.get(path), after.get(path)), (Some(a), Some(b)) if same(a, b));
            if !restored {
                println!("  NOT RESTORED: {path}");
                differ += 1;
            }
        }
    }
    remove_tree(&stage)?;

    match read_optional_lines(&dir.join("crashes.txt"))? {
        Some(known) => {
            for path in UserFolder::new(user).new_crash_folders(&known) {
                if keep_crashes {
                    println!("  crash folder left: {}", path.display());
                } else {
                    remove_tree(&path)?;
                    println!("  crash folder removed: {}", path.display());
                }
            }
        }
        None => {
            eprintln!("warning: {} is missing; leaving existing crash folders untouched", dir.join("crashes.txt").display());
        }
    }

    if differ > 0 {
        return Err(format!("{differ} file(s) differ from the backup, which stays at {}", dir.display()));
    }
    println!("every file is as the backup has it");
    if keep {
        println!("the backup stays at {}", dir.display());
    } else {
        fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))?;
        println!("removed the backup {}", dir.display());
    }
    Ok(())
}

/// Refuses unless the copy of `item` under `stage` has every file of
/// `before`, the backup's, and no other, each with the same bytes.
fn whole(stage: &Path, item: &str, before: &BTreeMap<String, PathBuf>) -> Result<()> {
    let staged = files(stage, item)?;
    let alike = staged.len() == before.len() && before.iter().all(|(path, file)| staged.get(path).is_some_and(|copy| same(file, copy)));
    if !alike {
        return Err(format!("the backup's copy of {item} changed while it was copied"));
    }
    Ok(())
}

/// Every file under `root\item`, by its path under `root`, with
/// backslashes.
fn files(root: &Path, item: &str) -> Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let path = root.join(item);
    if path.is_file() {
        found.insert(item.to_string(), path);
    } else if path.is_dir() {
        let mut add = |file: &Path| {
            let name = file.strip_prefix(root).expect("under the root").to_string_lossy().replace('/', "\\");
            found.insert(name, file.to_path_buf());
        };
        walk(&path, &mut add)?;
    }
    Ok(found)
}

fn walk(dir: &Path, each: &mut dyn FnMut(&Path)) -> Result<()> {
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            walk(&path, each)?;
        } else {
            each(&path);
        }
    }
    Ok(())
}

/// Whether the two files hold the same bytes.
fn same(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    size(a).is_some() && size(a) == size(b) && matches!((fs::read(a), fs::read(b)), (Ok(x), Ok(y)) if x == y)
}

/// The names of the files at the top of the user folder, hidden ones too.
fn top_files(user: &Path) -> Result<Vec<String>> {
    names(user, |kind| kind.is_file())
}

/// The names in `dir` of the entries of the kind `wanted` takes, in order.
fn names(dir: &Path, wanted: fn(&fs::FileType) -> bool) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        if wanted(&entry.file_type().map_err(|e| e.to_string())?) {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// Copies a file, or a folder with everything in it, to `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to).map_err(|e| format!("cannot make {}: {e}", to.display()))?;
        for entry in fs::read_dir(from).map_err(|e| format!("cannot read {}: {e}", from.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        let folder = to.parent().expect("a file's folder");
        fs::create_dir_all(folder).map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
        fs::copy(from, to).map(drop).map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
    }
}

fn remove_tree(path: &Path) -> Result<()> {
    let removed = if path.is_dir() {
        fs::remove_dir_all(path)
    } else if path.exists() {
        fs::remove_file(path)
    } else {
        Ok(())
    };
    removed.map_err(|e| format!("cannot remove {}: {e}", path.display()))
}

fn write_lines(path: &Path, lines: &[String]) -> Result<()> {
    let text: String = lines.iter().map(|l| format!("{l}\r\n")).collect();
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The lines of a text file, without a byte order mark or empty lines.
fn read_lines(path: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(text.trim_start_matches('\u{feff}').lines().map(str::trim_end).filter(|l| !l.is_empty()).map(String::from).collect())
}

/// Like [`read_lines`], returning `Ok(None)` only when the file does not exist.
/// Any other I/O or UTF-8 error is returned as `Err`.
fn read_optional_lines(path: &Path) -> Result<Option<Vec<String>>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text.trim_start_matches('\u{feff}').lines().map(str::trim_end).filter(|l| !l.is_empty()).map(String::from).collect())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eu4h-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Whatever a run changes, adds or deletes, and the crash folders it
    /// leaves, are put back as they were, and the backup is removed.
    #[test]
    fn restore_puts_back_what_a_run_changed() {
        let user = scratch("user");
        let backups = scratch("backups");
        put(&user.join("settings.txt"), "volume=1");
        put(&user.join("save games").join("a.eu4"), "a");
        put(&user.join("eu4-harmony").join("logs").join("core.log"), "log");
        put(&user.join("crashes").join("old").join("minidump.dmp"), "old");
        put(&user.join("mod").join("x.mod"), "not ours");
        let dir = backups.join("b");
        backup(&user, &dir).unwrap();

        put(&user.join("settings.txt"), "volume=0");
        put(&user.join("save games").join("autosave.eu4"), "new");
        fs::remove_file(user.join("eu4-harmony").join("logs").join("core.log")).unwrap();
        put(&user.join("pdx_login_cache.txt"), "new");
        put(&user.join("crashes").join("new").join("minidump.dmp"), "new");
        put(&user.join("mod").join("x.mod"), "changed, not ours to restore");
        restore(&user, &dir, false, false).unwrap();

        assert_eq!(fs::read_to_string(user.join("settings.txt")).unwrap(), "volume=1");
        assert!(!user.join("save games").join("autosave.eu4").exists());
        assert_eq!(fs::read_to_string(user.join("eu4-harmony").join("logs").join("core.log")).unwrap(), "log");
        assert!(!user.join("pdx_login_cache.txt").exists());
        assert!(!user.join("crashes").join("new").exists() && user.join("crashes").join("old").exists());
        assert_eq!(fs::read_to_string(user.join("mod").join("x.mod")).unwrap(), "changed, not ours to restore");
        assert!(!dir.exists());
        assert!(!user.join(STAGE).exists());
        let _ = fs::remove_dir_all(user);
        let _ = fs::remove_dir_all(backups);
    }

    #[test]
    fn backup_refuses_a_folder_that_exists_and_restore_another_user_folder() {
        let user = scratch("user2");
        let dir = scratch("there");
        put(&user.join("settings.txt"), "x");
        fs::create_dir_all(&dir).unwrap();
        assert!(backup(&user, &dir).unwrap_err().contains("exists already"));
        fs::remove_dir_all(&dir).unwrap();
        backup(&user, &dir).unwrap();
        let other = scratch("other");
        fs::create_dir_all(&other).unwrap();
        assert!(restore(&other, &dir, false, false).unwrap_err().contains("pass --user-dir"));
        for d in [user, dir, other] {
            let _ = fs::remove_dir_all(d);
        }
    }

    /// A backup whose copy of what it backed up has gone, as when another
    /// restore of it finished and removed it, puts nothing back and removes
    /// nothing: the player's files stay as they are.
    #[test]
    fn restore_removes_nothing_the_backup_has_no_copy_of() {
        let user = scratch("user3");
        let dir = scratch("gone");
        put(&user.join("settings.txt"), "volume=1");
        put(&user.join("save games").join("a.eu4"), "a");
        backup(&user, &dir).unwrap();
        put(&user.join("save games").join("b.eu4"), "played since");
        put(&user.join("settings.txt"), "volume=0");
        fs::remove_dir_all(dir.join("files").join("save games")).unwrap();

        assert!(restore(&user, &dir, false, false).unwrap_err().contains("save games"));
        assert_eq!(fs::read_to_string(user.join("save games").join("a.eu4")).unwrap(), "a");
        assert_eq!(fs::read_to_string(user.join("save games").join("b.eu4")).unwrap(), "played since");
        assert_eq!(fs::read_to_string(user.join("settings.txt")).unwrap(), "volume=0", "nothing is put back from a backup missing a part");
        assert!(dir.exists());
        for d in [user, dir] {
            let _ = fs::remove_dir_all(d);
        }
    }

    /// A copy cut short, missing a file the backup copied, leaves its target
    /// as it is.
    #[test]
    fn a_copy_cut_short_leaves_its_target() {
        let user = scratch("user4");
        let dir = scratch("cut-short");
        put(&user.join("save games").join("a.eu4"), "a");
        backup(&user, &dir).unwrap();
        put(&user.join("save games").join("b.eu4"), "played since");
        fs::remove_file(dir.join("files").join("save games").join("a.eu4")).unwrap();

        assert!(restore(&user, &dir, false, false).is_err());
        assert_eq!(fs::read_to_string(user.join("save games").join("b.eu4")).unwrap(), "played since");
        assert_eq!(fs::read_to_string(user.join("save games").join("a.eu4")).unwrap(), "a");
        assert!(!user.join(STAGE).exists(), "nothing of the restore is left in the user folder");
        for d in [user, dir] {
            let _ = fs::remove_dir_all(d);
        }
    }
}
