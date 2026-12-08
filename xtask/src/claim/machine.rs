//! What the claim reaches of the computer, as one seam: the record under the
//! mutex that guards it, the games' processes and pipes, the claims'
//! folders, the clock, processes by their identity, and what the claim says.
//! [`ThisComputer`] is the real one; the claim's course (`course.rs`) is
//! tested over a recorded one.
//!
//! The record is `%LOCALAPPDATA%\eu4-harmony-dev\claims.json`; the named
//! mutex the claims of the whole game used, which keeps its name so that
//! checkouts a little behind share it still, guards every read and write of
//! it. Each claim has a folder under `claims\`
//! (docs/dev-tools.md#test-games): `user\`, a pure synthetic user folder
//! with clean settings, an empty playset and a private `mod` folder; `core\`,
//! the core and `dev.toml` its start copied; `follow.exe`, which follows its
//! games to their ends into `game-ends.tsv`; and `kept\` after the release.
use super::course::Starting;
use super::record::{GameEnd, Process, State};
use crate::{built, repo, Result};
use eu4_harmony_client::game::{self, Game};
use eu4_harmony_client::start::{Failed, Start};
use eu4_harmony_folders::UserFolder;
use eu4_harmony_manifest::{Descriptor, Playset};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

/// An owned handle to a newly started test game, carrying its identity and, on
/// a real machine, holding the OS process open until `follow.exe` takes over.
pub trait StartedGame {
    fn process(&self) -> Process;
}

impl StartedGame for Game {
    fn process(&self) -> Process {
        Process { id: self.id(), started: self.started() }
    }
}

impl StartedGame for Process {
    fn process(&self) -> Process {
        *self
    }
}

/// Result of archiving a released claim's logs and removing its runtime files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// Whether any logs, crash folders or exit records were copied into `kept\`.
    pub any: bool,
    /// Whether the claim's user folder contained any game crash folders.
    pub crashed: bool,
}

/// State of `version.dll` in the game folder before claiming a test game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyStatus {
    Ready,
    Missing,
    Outdated,
}

/// The computer, as the claim reaches it.
pub trait Machine {
    type Started: StartedGame;

    /// Runs `action` on the record, holding the mutex that guards it, and
    /// writes back what it changed.
    fn locked<T>(&self, action: impl FnOnce(&mut State) -> T) -> Result<T>;
    /// The folder that holds the claims' folders.
    fn claims(&self) -> Result<PathBuf>;

    /// The local date and time: `yyyy-MM-dd HH:mm`, and `yyyyMMdd-HHmmss`
    /// for a folder's name.
    fn stamps(&self) -> (String, String);
    /// Waits before looking again.
    fn wait(&self, time: Duration);

    /// This process.
    fn me(&self) -> Process;
    /// Whether `p` runs still. One that cannot be looked at for another
    /// reason than its being gone runs, as far as the claim goes.
    fn alive(&self, p: &Process) -> bool;
    /// The ids of the `eu4.exe` that run; an error when they cannot be told.
    fn games(&self) -> Result<Vec<u32>>;
    /// The `eu4.exe` serving the pipe `name`, if any.
    fn serving(&self, name: &str) -> Option<u32>;
    /// Ends the game `id` and waits for it to end, a minute at most.
    fn end_game(&self, id: u32) -> Result<()>;

    /// State of the framework proxy in `game_dir`.
    fn proxy_status(&self, game_dir: &Path) -> ProxyStatus;
    /// Makes the test game's pure synthetic user folder in the claim's
    /// `folder`; removes the `kept\` of claims released long ago.
    fn make_folder(&self, folder: &Path) -> Result<()>;
    /// Copies this checkout's built core and `dev.toml`, or the options
    /// `starting` gives in its place, into the claim's `folder`, optionally
    /// copies the player's game settings, framework settings and playset from
    /// `game_dir`'s user folder, copies the saves it names from explicit paths
    /// or `%LOCALAPPDATA%\eu4-harmony-dev\saves\`, and places any `--mod` test
    /// mods; returns the core's path.
    fn prepare_start(&self, folder: &Path, game_dir: &Path, starting: &Starting) -> Result<PathBuf>;
    /// Starts the game from `game_dir` as `start` says, waiting up to `wait`
    /// for its main menu, `log` being the framework's log: its owned game
    /// handle and the seconds it took. A test game that does not reach it is ended.
    fn start_game(&self, game_dir: &Path, log: &Path, start: &Start, wait: Duration) -> std::result::Result<(Self::Started, f64), Failed>;
    /// Starts the claim's `follow.exe`, holding `started` open until the
    /// follower holds the process too, so concurrent scenario starts never
    /// clobber one another's handle or lose an early exit code. When
    /// `auto_release` is set, the follower releases the claim automatically
    /// once the game (and any vanilla restart it spawns) ends.
    fn follow(&self, folder: &Path, owner: &str, started: Self::Started, pipe: &str, auto_release: bool) -> Result<Option<Process>>;
    /// Marks the claim's folder as being released so `follow.exe` stops
    /// waiting for restarts and skips auto-release when the game exits.
    fn mark_released(&self, folder: &Path);
    /// Tells the claim's `follow.exe` that the claim is released, and waits
    /// for it to end, a few seconds at most.
    fn stop_following(&self, folder: &Path);
    /// How the claim's games ended, as its folder records them.
    fn ends(&self, folder: &Path) -> Vec<GameEnd>;
    /// Records in the claim's `folder` that `game` ended with `code`, seen
    /// now: a game that ended before its main menu, which no `follow.exe`
    /// followed.
    fn record_end(&self, folder: &Path, game: Process, code: u32);
    /// Keeps the test game's logs and crash folders in the claim's `kept\`
    /// and removes the rest of its folder, the junction first; removes the
    /// whole folder if nothing was kept.
    fn keep_and_remove(&self, folder: &Path) -> Result<Kept>;
    /// Removes a claim's folder, if it is there, the junction first.
    fn remove_folder(&self, folder: &Path) -> Result<()>;
    /// The claims' folders no claim in `state` refers to that still have a
    /// test game's files, a line each.
    fn leftovers(&self, state: &State) -> Result<Vec<String>>;

    /// Says `line` to whoever runs the command.
    fn say(&self, line: &str);
}

/// Minimal clean game settings for isolated test games (1920x1080 borderless
/// English with compressed autosaves; never fullscreen so hidden starts work).
const CLEAN_GAME_SETTINGS: &str = "\
force_pow2_textures=no
language=\"l_english\"
compress_autosave=yes
graphics={
\tsize={
\t\tx=1920
\t\ty=1080
\t}
\tmin_gui={
\t\tx=1280
\t\ty=720
\t}
\trefreshRate=60
\tfullScreen=no
\tborderless=yes
}
";

/// Default framework settings matching `core/src/settings.rs`, ensuring
/// `eu4-harmony/settings.txt` always exists from the first start.
const CLEAN_HARMONY_SETTINGS: &str = "\
language=\"english\"
map_outline=yes
return_without_restart=yes
save_ironman_before_load=yes
achievements_outside_ironman=no
achievements_with_changed_checksum=no
music_loudness=yes
music_leveling=no
";
/// A `kept\` older than this goes at the next claim.
const KEEP_DAYS: u64 = 7;
/// The record of how a claim's games ended, a line each.
const ENDS: &str = "game-ends.tsv";
/// What the release leaves for `follow.exe`, which ends when it sees it.
const RELEASED: &str = "released";
/// How long `follow.exe` looks for a replacement `eu4.exe` after a clean
/// exit (code 0). Vanilla restarts spawn their replacement `eu4.exe` before
/// the old process exits, so a real restart is spotted immediately while a
/// normal quit auto-releases promptly.
const RESTART_WAIT: Duration = Duration::from_secs(3);
/// How long directory removal retries after a game exits if Windows or
/// antivirus briefly holds a handle on a just-closed file.
const REMOVE_RETRY: Duration = Duration::from_secs(5);
/// What `follow.exe` leaves once it holds the game it follows.
const FOLLOWING: &str = "following";
/// How long a start waits for `follow.exe` to hold the game.
const TAKING_OVER: Duration = Duration::from_secs(10);

/// This computer.
pub struct ThisComputer;

impl Machine for ThisComputer {
    type Started = Game;
    fn locked<T>(&self, action: impl FnOnce(&mut State) -> T) -> Result<T> {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0},
            System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject, INFINITE},
        };
        let base = crate::dev_dir()?;
        let name: Vec<u16> = "Global\\eu4-harmony-dev-game-lock\0".encode_utf16().collect();
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if mutex.is_null() {
            return Err("cannot open the claims' mutex".into());
        }
        let waited = unsafe { WaitForSingleObject(mutex, INFINITE) };
        if waited != WAIT_OBJECT_0 && waited != WAIT_ABANDONED {
            unsafe { CloseHandle(mutex) };
            return Err("cannot take the claims' mutex".into());
        }
        let result = (|| {
            let record = base.join("claims.json");
            let mut state = read_json(&record).as_ref().map(State::from_json).unwrap_or_default();
            let before = state.clone();
            let value = action(&mut state);
            if state != before {
                write_json(&record, &state.to_json())?;
            }
            Ok(value)
        })();
        unsafe {
            ReleaseMutex(mutex);
            CloseHandle(mutex);
        }
        result
    }

    fn claims(&self) -> Result<PathBuf> {
        Ok(crate::dev_dir()?.join("claims"))
    }

    fn stamps(&self) -> (String, String) {
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let t = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        (
            format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute),
            format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond),
        )
    }

    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }

    fn me(&self) -> Process {
        process(std::process::id()).unwrap_or(Process { id: std::process::id(), started: 0 })
    }

    fn alive(&self, p: &Process) -> bool {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, FILETIME},
            System::Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        };
        const STILL_ACTIVE: u32 = 259;
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, p.id);
            if handle.is_null() {
                return GetLastError() != ERROR_INVALID_PARAMETER;
            }
            let mut times: [FILETIME; 4] = std::mem::zeroed();
            let [created, exited, kernel, user] = &mut times;
            let mut code = 0;
            let alive = if GetProcessTimes(handle, created, exited, kernel, user) == 0 || GetExitCodeProcess(handle, &mut code) == 0 {
                true
            } else {
                let started = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
                started == p.started && code == STILL_ACTIVE
            };
            CloseHandle(handle);
            alive
        }
    }

    fn games(&self) -> Result<Vec<u32>> {
        eu4_harmony_client::game::processes()
    }

    fn serving(&self, name: &str) -> Option<u32> {
        serving(name)
    }

    fn end_game(&self, id: u32) -> Result<()> {
        game::end_game(id)
    }

    fn proxy_status(&self, game_dir: &Path) -> ProxyStatus {
        let proxy = game_dir.join("version.dll");
        if !proxy.is_file() {
            ProxyStatus::Missing
        } else if eu4_harmony_client::start::knows(&proxy, "-harmony_core") {
            ProxyStatus::Ready
        } else {
            ProxyStatus::Outdated
        }
    }

    fn make_folder(&self, folder: &Path) -> Result<()> {
        forget_old(&self.claims()?);
        make_user_folder(&folder.join("user"))
    }

    fn prepare_start(&self, folder: &Path, game_dir: &Path, starting: &Starting) -> Result<PathBuf> {
        let core = folder.join("core");
        fs::create_dir_all(&core).map_err(|e| format!("cannot make {}: {e}", core.display()))?;
        let build = starting.build.clone().unwrap_or_else(built);
        let corrupt = core.join("corrupt_eu4_harmony_core.dll");
        let dll = if starting.corrupt_core {
            // Non-PE payload carrying the client preflight marker strings so
            // `eu4.exe` launches and `version.dll` exercises its live
            // LoadLibraryExW failure + unattended exit path.
            fs::write(&corrupt, b"QA_CORRUPT_CORE serving the test game's own pipe -harmony_hidden -harmony_mute\n")
                .map_err(|e| format!("cannot write {}: {e}", corrupt.display()))?;
            corrupt
        } else {
            remove_file(&corrupt)?;
            let dll = core.join("eu4_harmony_core.dll");
            copy(&build.join("eu4_harmony_core.dll"), &dll)?;
            dll
        };
        let helper = "eu4_harmony_crash_dumps.dll";
        if build.join(helper).is_file() {
            copy(&build.join(helper), &core.join(helper))?;
        } else {
            remove_file(&core.join(helper))?;
        }
        remove_file(&core.join("eu4-harmony-dump-writer.exe"))?;
        let bundled_fonts = crate::files::fonts_dir();
        let core_fonts = core.join("fonts");
        fs::create_dir_all(&core_fonts).map_err(|e| format!("cannot make {}: {e}", core_fonts.display()))?;
        for (name, _) in crate::files::BUNDLED_FONTS {
            copy(&bundled_fonts.join(name), &core_fonts.join(name))?;
        }
        let options = repo().join("dev.toml");
        if let Some(text) = &starting.options {
            fs::write(core.join("dev.toml"), text).map_err(|e| format!("cannot write {}: {e}", core.join("dev.toml").display()))?;
        } else if options.is_file() {
            copy(&options, &core.join("dev.toml"))?;
        } else {
            remove_file(&core.join("dev.toml"))?;
        }
        let test_user = UserFolder::new(folder.join("user"));
        let need_player_playset = starting.player_playset && !starting.preserve_dlc_load;
        let player_user =
            if starting.player_settings || starting.player_framework_settings || need_player_playset { Some(UserFolder::of(game_dir)?) } else { None };
        if starting.player_settings {
            apply_player_game_settings(player_user.as_ref().expect("player user folder resolved"), &test_user, !starting.visible)?;
        }
        if starting.player_framework_settings {
            apply_player_framework_settings(player_user.as_ref().expect("player user folder resolved"), &test_user)?;
        }
        let dev_saves = crate::saves::saves_dir()?;
        copy_saves(&dev_saves, &test_user.save_games(), &starting.saves)?;
        if !starting.preserve_dlc_load {
            place_mods(folder, need_player_playset.then(|| player_user.as_ref().expect("player user folder resolved")), &starting.mods, |line| self.say(line))?;
        }
        Ok(dll)
    }

    fn start_game(&self, game_dir: &Path, log: &Path, start: &Start, wait: Duration) -> std::result::Result<(Game, f64), Failed> {
        let began = std::time::Instant::now();
        let game = eu4_harmony_client::start::start(game_dir, log, start, wait)?;
        Ok((game, began.elapsed().as_secs_f64()))
    }

    fn follow(&self, folder: &Path, owner: &str, started: Game, pipe: &str, auto_release: bool) -> Result<Option<Process>> {
        let id = started.id();
        // One follower a claim: the one of a game that ended may still be
        // looking for the game a restart starts, and would follow this one
        // too.
        self.stop_following(folder);
        let follower = folder.join("follow.exe");
        let _ = fs::remove_file(folder.join(RELEASED));
        let me = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
        let same_binary = match (fs::metadata(&follower), fs::metadata(&me)) {
            (Ok(f), Ok(m)) => f.len() == m.len() && f.modified().ok() == m.modified().ok(),
            _ => false,
        };
        if !same_binary {
            copy(&me, &follower)?;
        }
        let _ = fs::remove_file(folder.join(FOLLOWING));
        let mode = if auto_release { "auto" } else { "keep" };
        let words = ["game".to_string(), "follow".into(), folder.display().to_string(), id.to_string(), pipe.to_string(), owner.to_string(), mode.into()];
        let follower_proc = spawn_detached(&follower, &words)?;
        // Hold this start's `Game` handle locally until `follow.exe` holds the
        // process too, without sharing a process-wide slot across workers.
        let began = std::time::Instant::now();
        while began.elapsed() < TAKING_OVER && !folder.join(FOLLOWING).exists() {
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(started);
        Ok(Some(follower_proc))
    }

    fn mark_released(&self, folder: &Path) {
        let _ = fs::write(folder.join(RELEASED), "");
    }

    fn stop_following(&self, folder: &Path) {
        self.mark_released(folder);
        let follower = folder.join("follow.exe");
        for _ in 0..30 {
            // A program that runs cannot be removed.
            if !follower.exists() || fs::remove_file(&follower).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn ends(&self, folder: &Path) -> Vec<GameEnd> {
        ends_in(folder)
    }

    fn record_end(&self, folder: &Path, game: Process, code: u32) {
        write_end(folder, &GameEnd { game, seen: local_time(), code });
    }

    fn keep_and_remove(&self, folder: &Path) -> Result<Kept> {
        let crashed = keep(folder);
        self.remove_rest(folder)?;
        let any = folder.join("kept").is_dir();
        if !any {
            let _ = fs::remove_dir(folder);
        }
        Ok(Kept { any, crashed })
    }

    fn remove_folder(&self, folder: &Path) -> Result<()> {
        if !folder.exists() {
            return Ok(());
        }
        eu4_harmony_folders::windows_crash_callback::forget(&folder.join("core"))?;
        unlink_mods(&folder.join("user"))?;
        remove_dir_all_retrying(folder)
    }

    fn leftovers(&self, state: &State) -> Result<Vec<String>> {
        let claims = self.claims()?;
        forget_old(&claims);
        let mut lines = Vec::new();
        if let Ok(entries) = fs::read_dir(&claims) {
            for entry in entries.flatten() {
                let path = entry.path();
                let held = state.claims.iter().any(|c| Path::new(&c.folder) == path);
                if !held && (path.join("user").exists() || path.join("core").exists()) {
                    lines.push(format!("a claim's folder no claim refers to, with a test game's files: {}", path.display()));
                }
            }
        }
        Ok(lines)
    }

    fn say(&self, line: &str) {
        println!("{line}");
    }
}

impl ThisComputer {
    /// Removes what the release does not keep of the claim's folder.
    fn remove_rest(&self, folder: &Path) -> Result<()> {
        let user = folder.join("user");
        eu4_harmony_folders::windows_crash_callback::forget(&folder.join("core"))?;
        unlink_mods(&user)?;
        for dir in [user, folder.join("core"), folder.join(TEST_MODS)] {
            if dir.exists() {
                remove_dir_all_retrying(&dir)?;
            }
        }
        for file in ["follow.exe", RELEASED, ENDS, FOLLOWING] {
            let _ = fs::remove_file(folder.join(file));
        }
        Ok(())
    }
}

/// Removes `dir`, retrying briefly if Windows or antivirus still holds a
/// handle on a file from a game process that just exited.
fn remove_dir_all_retrying(dir: &Path) -> Result<()> {
    let began = std::time::Instant::now();
    loop {
        match fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e)
                if began.elapsed() < REMOVE_RETRY
                    && (matches!(e.kind(), std::io::ErrorKind::PermissionDenied) || matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145))) =>
            {
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => return Err(format!("cannot remove {}: {e}", dir.display())),
        }
    }
}

/// The process `id` is now, with when it started.
fn process(id: u32) -> Option<Process> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if handle.is_null() {
            return None;
        }
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [created, exited, kernel, user] = &mut times;
        let read = GetProcessTimes(handle, created, exited, kernel, user) != 0;
        CloseHandle(handle);
        read.then(|| Process { id, started: (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime) })
    }
}

/// The `eu4.exe` serving the pipe `name`, if any.
fn serving(name: &str) -> Option<u32> {
    use eu4_harmony_client::pipe;
    let deadline = std::time::Instant::now() + Duration::from_millis(500);
    pipe::connect(name, pipe::GAME, deadline).ok()?.process().ok()
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn write_json(path: &Path, value: &serde_json::Value) -> Result<()> {
    fs::write(path, serde_json::to_string_pretty(value).expect("JSON")).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("cannot remove {}: {e}", path.display())),
        _ => Ok(()),
    }
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).map(drop).map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
}

/// Makes a pure synthetic user folder `user` with clean settings, an empty
/// playset and a private marked `mod` folder, reading nothing from the host
/// player's user folder.
fn make_user_folder(user: &Path) -> Result<()> {
    let harmony = user.join("eu4-harmony");
    fs::create_dir_all(&harmony).map_err(|e| format!("cannot make {}: {e}", user.display()))?;
    fs::write(user.join("settings.txt"), CLEAN_GAME_SETTINGS).map_err(|e| format!("cannot write {}: {e}", user.join("settings.txt").display()))?;
    fs::write(harmony.join("settings.txt"), CLEAN_HARMONY_SETTINGS).map_err(|e| format!("cannot write {}: {e}", harmony.join("settings.txt").display()))?;
    Playset::default().write(&user.join("dlc_load.json"))?;
    init_private_mods(&user.join("mod"))?;
    Ok(())
}

/// Ownership marker inside a claim's private `user\mod` directory, so removal
/// refuses any non-claim `mod` folder that is not an older claim's junction.
const CLAIM_MODS_MARKER: &str = ".harmony-claim-mods";

fn init_private_mods(mods: &Path) -> Result<PathBuf> {
    fs::create_dir_all(mods).map_err(|e| format!("cannot make {}: {e}", mods.display()))?;
    let marker = mods.join(CLAIM_MODS_MARKER);
    fs::write(&marker, "").map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
    Ok(mods.to_path_buf())
}

fn plain_path(path: &Path) -> PathBuf {
    match path.canonicalize() {
        Ok(full) => {
            let text = full.to_string_lossy();
            PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text).to_string())
        }
        Err(_) => path.to_path_buf(),
    }
}

/// Unlinks an older claim's `user\mod` junction or verifies that a plain `mod`
/// directory carries [`CLAIM_MODS_MARKER`], refusing to touch any unmarked
/// `mod` folder before removal.
fn unlink_mods(user: &Path) -> Result<()> {
    let link = user.join("mod");
    match fs::symlink_metadata(&link) {
        Ok(m) if m.file_type().is_symlink() || is_junction(&link) => {
            fs::remove_dir(&link).map_err(|e| format!("cannot remove the junction {}: {e}", link.display()))
        }
        Ok(_) if link.join(CLAIM_MODS_MARKER).is_file() => Ok(()),
        Ok(_) => Err(format!("{} is no junction or claim mod folder; nothing of the claim's folder was removed", link.display())),
        Err(_) => Ok(()),
    }
}

/// Whether `path` is a reparse point, as an older claim's junction is.
fn is_junction(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

/// Copies each save of `saves` (resolved as an explicit file path or inside
/// `dev_saves`) into `to`.
fn copy_saves(dev_saves: &Path, to: &Path, saves: &[String]) -> Result<()> {
    if saves.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(to).map_err(|e| format!("cannot make {}: {e}", to.display()))?;
    for spec in saves {
        let file = crate::saves::resolve_save(spec, dev_saves)?;
        let name = file.file_name().ok_or_else(|| format!("{} names no file", file.display()))?;
        copy(&file, &to.join(name))?;
    }
    Ok(())
}

/// The folder of a claim's test mods, beside its user folder.
const TEST_MODS: &str = "test-mods";

/// Ensures `folder\user\mod` is the claim's own marked private directory,
/// migrating an older claim's junction if encountered and refusing an unmarked
/// plain directory.
fn private_mods(folder: &Path) -> Result<PathBuf> {
    let user = folder.join("user");
    let mods = user.join("mod");
    match fs::symlink_metadata(&mods) {
        Ok(m) if m.file_type().is_symlink() || is_junction(&mods) => {
            let original = plain_path(&mods);
            let parent = original.parent().ok_or("the original mod registry has no user folder")?.to_path_buf();
            let mut copied = Vec::new();
            for entry in fs::read_dir(&original).map_err(|e| format!("cannot read the original mod registry: {e}"))? {
                let entry = entry.map_err(|e| e.to_string())?;
                if entry.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("mod")) && entry.file_type().is_ok_and(|t| t.is_file()) {
                    let text = fs::read_to_string(entry.path()).map_err(|e| format!("cannot read {}: {e}", entry.path().display()))?;
                    copied.push((entry.file_name(), Descriptor::relocate(&text, &parent)?));
                }
            }
            fs::remove_dir(&mods).map_err(|e| format!("cannot remove the junction {}: {e}", mods.display()))?;
            init_private_mods(&mods)?;
            for (name, relocated) in copied {
                fs::write(mods.join(name), relocated).map_err(|e| format!("cannot copy a private mod descriptor: {e}"))?;
            }
            Ok(mods)
        }
        Ok(_) if mods.join(CLAIM_MODS_MARKER).is_file() => Ok(mods),
        Ok(_) => Err(format!("{} is no claim mod folder; its registry was not changed", mods.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => init_private_mods(&mods),
        Err(e) => Err(format!("cannot inspect {}: {e}", mods.display())),
    }
}

/// Optional game settings companion files copied alongside `settings.txt`
/// when `--player-settings` is given.
const PLAYER_GAME_SETTINGS_EXTRAS: [&str; 4] = ["gameplaysettings.txt", "messagetypes_custom.txt", "shortcuts.txt", "pdx_settings.txt"];

/// Copies the player's game settings (`settings.txt` and any optional companion
/// settings files) into the test game's user folder. When `hidden` is set and
/// `settings.txt` has `fullScreen=yes`, switches it to borderless so a hidden
/// start does not fail at startup.
fn apply_player_game_settings(player: &UserFolder, target: &UserFolder, hidden: bool) -> Result<()> {
    let from = player.path().join("settings.txt");
    let text = fs::read_to_string(&from).map_err(|e| format!("cannot read player game settings {}: {e}", from.display()))?;
    let written = if hidden { disable_fullscreen_for_hidden(&text) } else { text };
    let to = target.path().join("settings.txt");
    fs::write(&to, written).map_err(|e| format!("cannot write {}: {e}", to.display()))?;
    for name in PLAYER_GAME_SETTINGS_EXTRAS {
        let extra = player.path().join(name);
        if extra.is_file() {
            copy(&extra, &target.path().join(name))?;
        }
    }
    Ok(())
}

/// Rewrites `fullScreen=yes` to `fullScreen=no` (and `borderless=no` to
/// `borderless=yes` when fullscreen was enabled) so a hidden start succeeds.
fn disable_fullscreen_for_hidden(text: &str) -> String {
    let has_fullscreen =
        text.lines().any(|line| eu4_harmony_manifest::line_entry(line).is_some_and(|(k, v)| k == "fullScreen" && v.eq_ignore_ascii_case("yes")));
    if !has_fullscreen {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive('\n') {
        let (body, ending) = match chunk.strip_suffix("\r\n") {
            Some(stripped) => (stripped, "\r\n"),
            None => match chunk.strip_suffix('\n') {
                Some(stripped) => (stripped, "\n"),
                None => (chunk, ""),
            },
        };
        let indent_len = body.len() - body.trim_start_matches([' ', '\t']).len();
        let indent = &body[..indent_len];
        match eu4_harmony_manifest::line_entry(body) {
            Some(("fullScreen", v)) if v.eq_ignore_ascii_case("yes") => {
                out.push_str(indent);
                out.push_str("fullScreen=no");
            }
            Some(("borderless", v)) if v.eq_ignore_ascii_case("no") => {
                out.push_str(indent);
                out.push_str("borderless=yes");
            }
            _ => out.push_str(body),
        }
        out.push_str(ending);
    }
    out
}

/// Copies the player's framework settings (`eu4-harmony/settings.txt`, plus
/// `music.txt` loudness cache when present) into the test game's user folder.
fn apply_player_framework_settings(player: &UserFolder, target: &UserFolder) -> Result<()> {
    let harmony = target.harmony();
    fs::create_dir_all(&harmony).map_err(|e| format!("cannot make {}: {e}", harmony.display()))?;
    for name in ["settings.txt", "music.txt"] {
        let from = player.harmony().join(name);
        if from.is_file() {
            copy(&from, &harmony.join(name))?;
        }
    }
    Ok(())
}

/// Validates a `dlc_load.json` descriptor entry (such as `mod/ugc_1.mod`) and
/// returns its safe relative path inside the `mod` directory.
fn mod_descriptor_subpath(entry: &str) -> Result<PathBuf> {
    use std::path::Component;
    let normalized = entry.trim().replace('\\', "/");
    let mut components = Path::new(&normalized).components();
    let Some(Component::Normal(first)) = components.next() else {
        return Err(format!("player playset entry {entry:?} is not under mod/"));
    };
    if !first.eq_ignore_ascii_case("mod") {
        return Err(format!("player playset entry {entry:?} is not under mod/"));
    }
    let mut subpath = PathBuf::new();
    for component in components {
        match component {
            Component::Normal(part) => subpath.push(part),
            _ => return Err(format!("player playset entry {entry:?} has an unsafe path")),
        }
    }
    if subpath.as_os_str().is_empty() || !subpath.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mod")) {
        return Err(format!("player playset entry {entry:?} is not a .mod descriptor"));
    }
    Ok(subpath)
}

/// Removes `.mod` descriptors inside the claim's marked private `mod` folder,
/// keeping [`CLAIM_MODS_MARKER`] and any unrelated non-descriptor files.
fn clear_mod_descriptors(dir: &Path) -> Result<()> {
    for entry in fs::read_dir(dir).map_err(|e| format!("cannot read the private mod folder: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_dir() {
            clear_mod_descriptors(&path)?;
            let _ = fs::remove_dir(&path);
        } else if file_type.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mod")) {
            remove_file(&path)?;
        }
    }
    Ok(())
}

fn place_mods(folder: &Path, player: Option<&UserFolder>, mods: &[PathBuf], mut say: impl FnMut(&str)) -> Result<()> {
    let dir = folder.join(TEST_MODS);
    let user = folder.join("user");
    let registry = if player.is_some() || !mods.is_empty() || user.join("mod").exists() { Some(private_mods(folder)?) } else { None };
    const PREFIX: &str = "eu4harmony-test-";
    if let Some(registry) = &registry {
        clear_mod_descriptors(registry)?;
    }
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove {}: {e}", dir.display()))?;
    }
    let playset_path = user.join("dlc_load.json");
    let mut playset = match player {
        Some(player_user) => {
            let source_path = player_user.path().join("dlc_load.json");
            let mut inherited = if source_path.is_file() { Playset::read(&source_path)? } else { Playset::default() };
            let enabled = inherited.enabled();
            inherited.retain(|_| false);
            let registry = registry.as_ref().expect("player playset has a private mod folder");
            for entry in enabled {
                let subpath = mod_descriptor_subpath(&entry)?;
                let source_descriptor = player_user.path().join("mod").join(&subpath);
                let text = match fs::read_to_string(&source_descriptor) {
                    Ok(text) => text,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        say(&format!("skipping missing player mod descriptor: {entry}"));
                        continue;
                    }
                    Err(e) => return Err(format!("cannot read player mod descriptor {}: {e}", source_descriptor.display())),
                };
                let relocated = Descriptor::relocate(&text, player_user.path())?;
                let target = registry.join(&subpath);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
                }
                fs::write(&target, relocated).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
                inherited.enable(entry);
            }
            inherited
        }
        None => {
            let mut clean = Playset::read_if_exists(&playset_path)?;
            // Keep test games purely isolated: every start without
            // `--player-playset` enables only the test mods explicitly given.
            clean.retain(|_| false);
            clean
        }
    };
    for source in mods {
        let name = source.file_name().ok_or_else(|| format!("{} names no folder", source.display()))?;
        let to = dir.join(name);
        copy_tree(source, &to).map_err(|e| format!("cannot copy the test mod {} to {}: {e}", source.display(), to.display()))?;
        let own = fs::read_to_string(source.join("descriptor.mod")).map_err(|e| format!("the test mod {} has no descriptor.mod: {e}", source.display()))?;
        let descriptor_name = format!("{PREFIX}{}.mod", name.to_string_lossy());
        let descriptor = registry.as_ref().expect("test mods have a private mod folder").join(&descriptor_name);
        let text = Descriptor::with_path(&own, &plain_path(&to));
        fs::write(&descriptor, text).map_err(|e| format!("cannot write {}: {e}", descriptor.display()))?;
        playset.enable(format!("mod/{descriptor_name}"));
    }
    playset.write(&playset_path)
}

/// Removes the claims' folders whose `kept\` is older than [`KEEP_DAYS`]
/// and that hold no test game's files, and cleans up any exited `follow.exe`
/// left behind by an auto-release.
fn forget_old(claims: &Path) {
    let Ok(entries) = fs::read_dir(claims) else { return };
    let limit = Duration::from_secs(KEEP_DAYS * 24 * 3600);
    for entry in entries.flatten() {
        let path = entry.path();
        let only_kept = path.join("kept").is_dir() && !path.join("user").exists() && !path.join("core").exists();
        if !only_kept {
            continue;
        }
        let old = fs::metadata(path.join("kept")).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > limit);
        if old {
            let _ = fs::remove_dir_all(&path);
        } else {
            let _ = fs::remove_file(path.join("follow.exe"));
        }
    }
}

/// Copies the test game's framework logs, game logs and crash folders, and
/// the record of its games' ends, into the claim's `kept\`; whether there
/// was a crash folder.
fn keep(folder: &Path) -> bool {
    let (user, kept) = (UserFolder::new(folder.join("user")), folder.join("kept"));
    let _ = copy_tree(&user.logs(), &kept.join("eu4-harmony-logs"));
    let _ = copy_tree(&user.game_logs(), &kept.join("game-logs"));
    let _ = copy_tree(&user.crashes(), &kept.join("crashes"));
    if folder.join(ENDS).is_file() {
        let _ = fs::create_dir_all(&kept).and_then(|()| fs::copy(folder.join(ENDS), kept.join(ENDS)));
    }
    user.crash_folders().is_ok_and(|crashes| !crashes.is_empty())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            copy_tree(&path, &to.join(entry.file_name()))?;
        } else {
            fs::copy(&path, to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// How the games of the claim in `folder` ended, as `follow.exe` wrote them.
fn ends_in(folder: &Path) -> Vec<GameEnd> {
    fs::read_to_string(folder.join(ENDS)).map(|text| text.lines().filter_map(GameEnd::from_line).collect()).unwrap_or_default()
}

/// Starts `program` with `words`, with no console and none of this
/// process's handles: a handle of a pipe this command's output goes to would
/// keep whoever reads it waiting until the program ends.
fn spawn_detached(program: &Path, words: &[String]) -> Result<Process> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{CreateProcessW, GetProcessTimes, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW},
    };
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let quoted = std::iter::once(program.display().to_string()).chain(words.iter().cloned()).map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" ");
    let (mut line, exe) = (wide(&quoted), wide(&program.display().to_string()));
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let made = unsafe {
        CreateProcessW(
            exe.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            DETACHED_PROCESS,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut info,
        )
    };
    if made == 0 {
        return Err(format!("cannot start {}: {}", program.display(), std::io::Error::last_os_error()));
    }
    let started = unsafe {
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [created, exited, kernel, user] = &mut times;
        let read = GetProcessTimes(info.hProcess, created, exited, kernel, user) != 0;
        CloseHandle(info.hThread);
        CloseHandle(info.hProcess);
        if read {
            (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime)
        } else {
            0
        }
    };
    Ok(Process { id: info.dwProcessId, started })
}

/// Finds a live `eu4.exe` spawned directly by `previous` (as vanilla's
/// return-to-main-menu restart does via `CreateProcessA` before exiting).
fn child_eu4(previous: Process) -> Option<u32> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
    };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot as isize == -1 {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                if entry.th32ParentProcessID == previous.id && entry.th32ProcessID != previous.id {
                    let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                    if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(game::EXE)
                        && process(entry.th32ProcessID).is_some_and(|child| child.started >= previous.started)
                    {
                        found = Some(entry.th32ProcessID);
                        break;
                    }
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        found
    }
}

/// The local time, `HH:MM:SS`.
fn local_time() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}

/// Adds how a game ended to the claim's `game-ends.tsv`.
fn write_end(folder: &Path, end: &GameEnd) {
    use std::io::Write;
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(folder.join(ENDS)) {
        let _ = writeln!(file, "{}", end.to_line());
    }
}

trait FollowEnv {
    type Handle;
    fn open(&mut self, id: u32) -> Option<(Self::Handle, u64)>;
    fn note_following(&mut self, id: u32, started: u64);
    fn wait_exit(&mut self, handle: Self::Handle) -> Option<u32>;
    fn record_end(&mut self, game: Process, code: u32);
    fn next_restarted(&mut self, previous: Process) -> Option<u32>;
    fn was_released(&self) -> bool;
    fn auto_release(&mut self);
}

struct FolderFollow<'a> {
    folder: &'a Path,
    pipe: &'a str,
    owner: Option<&'a str>,
    auto_release: bool,
    first_pid: u32,
}

impl FollowEnv for FolderFollow<'_> {
    type Handle = Game;

    fn open(&mut self, id: u32) -> Option<(Game, u64)> {
        let held = Game::open(id)?;
        let started = held.started();
        Some((held, started))
    }

    fn note_following(&mut self, id: u32, started: u64) {
        let _ = fs::write(self.folder.join(FOLLOWING), id.to_string());
        if id != self.first_pid {
            if let Some(owner) = self.owner {
                let _ = ThisComputer.locked(|s| {
                    if let Some(c) = s.claims.iter_mut().find(|c| c.owner == owner && Path::new(&c.folder) == self.folder) {
                        c.game = Some(Process { id, started });
                    }
                });
            }
        }
    }

    fn wait_exit(&mut self, handle: Game) -> Option<u32> {
        handle.wait()
    }

    fn record_end(&mut self, game: Process, code: u32) {
        write_end(self.folder, &GameEnd { game, seen: local_time(), code });
    }

    fn next_restarted(&mut self, previous: Process) -> Option<u32> {
        let began = std::time::Instant::now();
        loop {
            if self.was_released() {
                return None;
            }
            if let Some(child) = child_eu4(previous) {
                return Some(child);
            }
            if let Some(again) = serving(self.pipe).filter(|&again| again != previous.id) {
                return Some(again);
            }
            if began.elapsed() >= RESTART_WAIT {
                return None;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn was_released(&self) -> bool {
        self.folder.join(RELEASED).exists()
    }

    fn auto_release(&mut self) {
        if self.auto_release {
            if let Some(owner) = self.owner {
                let _ = super::course::auto_release(&ThisComputer, owner, self.folder);
            }
        }
    }
}

fn run_follower<E: FollowEnv>(env: &mut E, first: u32) {
    let mut next = Some(first);
    while let Some(id) = next.take() {
        let Some((held, started)) = env.open(id) else { break };
        env.note_following(id, started);
        let Some(code) = env.wait_exit(held) else { break };
        let game = Process { id, started };
        env.record_end(game, code);
        // A restart ends the game with 0; one ended by these commands, or a
        // crash, starts nothing in its place.
        if code == 0 && !env.was_released() {
            next = env.next_restarted(game);
        }
    }
    if !env.was_released() {
        env.auto_release();
    }
}

/// `follow.exe`'s work, `cargo xtask game follow <folder> <id> <pipe> [<owner> <auto|keep>]`:
/// follows the game `id` to its end and writes how it ended into the
/// claim's `game-ends.tsv`; when it ended with 0, as a vanilla restart does,
/// and unless the claim is already being released, follows the replacement
/// `eu4.exe`. Once no replacement starts and `auto_release` is set, releases
/// the claim automatically (keeping logs and crash folders in `kept\`).
pub fn follow_games(folder: &Path, first: u32, pipe: &str, owner: Option<&str>, auto_release: bool) -> Result<()> {
    run_follower(&mut FolderFollow { folder, pipe, owner, auto_release, first_pid: first }, first);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for a test, empty, which goes when it is dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("eu4h-xtask-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = unlink_mods(&self.0.join("claim").join("user"));
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Placing test mods replaces `enabled_mods` with only those test mods;
    /// starting with none leaves `enabled_mods` empty.
    #[test]
    fn test_mods_join_the_test_game_s_playset_and_leave_it() {
        let s = Scratch::new("test-mods");
        s.write("claim\\user\\dlc_load.json", r#"{"enabled_mods":["mod/ugc_1.mod"],"disabled_dlcs":["dlc/d1.dlc"]}"#);
        s.write("mods\\qa-steady\\descriptor.mod", "\u{feff}name=\"QA steady\"\npath=\"somewhere\"\narchive=\"old.zip\"\n");
        s.write("mods\\qa-steady\\eu4-harmony\\manifest.toml", "id = \"qa-steady\"");
        let folder = s.0.join("claim");
        place_mods(&folder, None, &[s.0.join("mods\\qa-steady")], |_| {}).unwrap();
        let descriptor = folder.join("user\\mod\\eu4harmony-test-qa-steady.mod");
        let text = fs::read_to_string(&descriptor).unwrap();
        assert!(text.contains("name=\"QA steady\"") && !text.contains("somewhere") && !text.contains("old.zip"), "{text}");
        assert!(text.contains(&format!("path=\"{}\"", plain_path(&folder.join("test-mods\\qa-steady")).display().to_string().replace('\\', "/"))), "{text}");
        assert!(folder.join("test-mods\\qa-steady\\eu4-harmony\\manifest.toml").is_file());
        let loaded = |folder: &Path| read_json(&folder.join("user\\dlc_load.json")).unwrap();
        assert_eq!(loaded(&folder)["enabled_mods"], serde_json::json!(["mod/eu4harmony-test-qa-steady.mod"]));
        assert_eq!(loaded(&folder)["disabled_dlcs"], serde_json::json!(["dlc/d1.dlc"]));
        assert!(!folder.join("mod-registry").exists());
        place_mods(&folder, None, &[], |_| {}).unwrap();
        assert_eq!(loaded(&folder)["enabled_mods"], serde_json::json!([]));
        assert!(!folder.join("test-mods").exists());
        assert!(!descriptor.exists());
    }

    #[test]
    fn player_game_settings_copy_extras_and_disable_fullscreen_only_when_hidden() {
        let s = Scratch::new("player-game-settings");
        let player = UserFolder::new(s.0.join("player"));
        let target = UserFolder::new(s.0.join("claim\\user"));
        make_user_folder(target.path()).unwrap();

        s.write("player\\settings.txt", "language=\"l_english\"\r\ngraphics={\r\n\tfullScreen=yes\r\n\tborderless=no\r\n}\r\n");
        s.write("player\\gameplaysettings.txt", "gameplaysettings={}\n");
        s.write("player\\shortcuts.txt", "menu_load={}\n");

        apply_player_game_settings(&player, &target, false).unwrap();
        let visible = fs::read_to_string(target.path().join("settings.txt")).unwrap();
        assert!(visible.contains("\tfullScreen=yes\r\n") && visible.contains("\tborderless=no\r\n"), "{visible}");
        assert_eq!(fs::read_to_string(target.path().join("gameplaysettings.txt")).unwrap(), "gameplaysettings={}\n");
        assert_eq!(fs::read_to_string(target.path().join("shortcuts.txt")).unwrap(), "menu_load={}\n");

        apply_player_game_settings(&player, &target, true).unwrap();
        let hidden = fs::read_to_string(target.path().join("settings.txt")).unwrap();
        assert!(hidden.contains("\tfullScreen=no\r\n") && hidden.contains("\tborderless=yes\r\n"), "{hidden}");
    }

    #[test]
    fn player_framework_settings_copy_when_present_and_keep_defaults_when_missing() {
        let s = Scratch::new("player-framework-settings");
        let player = UserFolder::new(s.0.join("player"));
        let target = UserFolder::new(s.0.join("claim\\user"));
        make_user_folder(target.path()).unwrap();

        // When the player has not saved framework settings yet, clean defaults remain.
        apply_player_framework_settings(&player, &target).unwrap();
        assert!(fs::read_to_string(target.harmony().join("settings.txt")).unwrap().contains("language=\"english\""));

        s.write("player\\eu4-harmony\\settings.txt", "language=\"simp_chinese\"\nbody_font=\"MyFont\"\n");
        s.write("player\\eu4-harmony\\music.txt", "track.ogg -14.0\n");
        apply_player_framework_settings(&player, &target).unwrap();
        assert_eq!(fs::read_to_string(target.harmony().join("settings.txt")).unwrap(), "language=\"simp_chinese\"\nbody_font=\"MyFont\"\n");
        assert_eq!(fs::read_to_string(target.harmony().join("music.txt")).unwrap(), "track.ogg -14.0\n");
    }

    #[test]
    fn player_playset_relocates_descriptors_layers_test_mods_and_clears_on_clean_start() {
        let s = Scratch::new("player-playset");
        let player = UserFolder::new(s.0.join("player"));
        let folder = s.0.join("claim");
        make_user_folder(&folder.join("user")).unwrap();

        s.write("player\\dlc_load.json", r#"{"enabled_mods":["mod/ugc_1.mod","mod/local.mod","mod/missing.mod"],"disabled_dlcs":["dlc/d2.dlc"]}"#);
        s.write("player\\mod\\ugc_1.mod", "name=\"Workshop\"\npath=\"E:/Steam/workshop/1\"\n");
        s.write("player\\mod\\local.mod", "name=\"Local\"\npath=\"mod/local_dir\"\narchive=\"mod/local.zip\"\n");
        s.write("mods\\qa-extra\\descriptor.mod", "name=\"QA extra\"\n");

        let mut messages = Vec::new();
        place_mods(&folder, Some(&player), &[s.0.join("mods\\qa-extra")], |m| messages.push(m.to_string())).unwrap();
        assert_eq!(messages, ["skipping missing player mod descriptor: mod/missing.mod"]);

        let loaded = read_json(&folder.join("user\\dlc_load.json")).unwrap();
        assert_eq!(loaded["enabled_mods"], serde_json::json!(["mod/ugc_1.mod", "mod/local.mod", "mod/eu4harmony-test-qa-extra.mod"]));
        assert_eq!(loaded["disabled_dlcs"], serde_json::json!(["dlc/d2.dlc"]));

        let relocated_local = fs::read_to_string(folder.join("user\\mod\\local.mod")).unwrap();
        let expected_dir = eu4_harmony_manifest::slash_path(&player.path().join("mod\\local_dir"));
        let expected_zip = eu4_harmony_manifest::slash_path(&player.path().join("mod\\local.zip"));
        assert!(relocated_local.contains(&format!("path=\"{expected_dir}\"")), "{relocated_local}");
        assert!(relocated_local.contains(&format!("archive=\"{expected_zip}\"")), "{relocated_local}");
        assert!(folder.join("user\\mod").join(CLAIM_MODS_MARKER).is_file());

        // A later clean start removes previously inherited player descriptors and playset entries.
        place_mods(&folder, None, &[], |_| {}).unwrap();
        let clean = read_json(&folder.join("user\\dlc_load.json")).unwrap();
        assert_eq!(clean["enabled_mods"], serde_json::json!([]));
        assert!(!folder.join("user\\mod\\ugc_1.mod").exists());
        assert!(!folder.join("user\\mod\\local.mod").exists());
        assert!(folder.join("user\\mod").join(CLAIM_MODS_MARKER).is_file());
    }

    #[test]
    fn unsafe_player_playset_entries_are_refused() {
        for bad in ["../escape.mod", "mod/../escape.mod", "C:/abs.mod", "other/x.mod", "mod/not_a_mod.txt"] {
            assert!(mod_descriptor_subpath(bad).is_err(), "{bad}");
        }
        assert_eq!(mod_descriptor_subpath("mod/ugc_1.mod").unwrap(), PathBuf::from("ugc_1.mod"));
    }

    /// A claim's user folder starts from a pure synthetic baseline without
    /// touching any host files; save resolution reads only explicit paths or
    /// the development saves folder; and releasing keeps logs and crash
    /// folders while removing `user` and `core`.
    #[test]
    fn a_test_game_s_folder_is_made_pure_and_removed_leaving_kept_logs() {
        let s = Scratch::new("folder");
        let folder = s.0.join("claim");
        make_user_folder(&folder.join("user")).unwrap();
        let user = folder.join("user");
        let game_settings = fs::read_to_string(user.join("settings.txt")).unwrap();
        assert!(
            game_settings.contains("language=\"l_english\"")
                && game_settings.contains("fullScreen=no")
                && game_settings.contains("borderless=yes")
                && game_settings.contains("compress_autosave=yes")
                && game_settings.contains("x=1920")
                && game_settings.contains("y=1080"),
            "{game_settings}"
        );
        let harmony_settings = fs::read_to_string(user.join("eu4-harmony\\settings.txt")).unwrap();
        assert!(
            harmony_settings.contains("language=\"english\"")
                && harmony_settings.contains("achievements_outside_ironman=no")
                && harmony_settings.contains("achievements_with_changed_checksum=no"),
            "{harmony_settings}"
        );
        let dlc_load = read_json(&user.join("dlc_load.json")).unwrap();
        assert_eq!(dlc_load["enabled_mods"], serde_json::json!([]));
        assert!(user.join("mod").join(CLAIM_MODS_MARKER).is_file());
        assert_eq!(fs::read_dir(user.join("mod")).unwrap().count(), 1);

        let dev_saves = s.0.join("dev\\saves");
        s.write("dev\\saves\\observer-1700.1.1.eu4", "a developer's save");
        let explicit = s.write("outside\\custom.eu4", "an explicit save");
        copy_saves(&dev_saves, &user.join("save games"), &[explicit.display().to_string(), "observer-1700.1.1".into()]).unwrap();
        assert_eq!(fs::read_to_string(user.join("save games\\custom.eu4")).unwrap(), "an explicit save");
        assert_eq!(fs::read_to_string(user.join("save games\\observer-1700.1.1.eu4")).unwrap(), "a developer's save");
        let missing = copy_saves(&dev_saves, &user.join("save games"), &["test-regular-1444".into()]).unwrap_err();
        assert!(missing.contains("cargo xtask saves fetch"), "{missing}");

        s.write("claim\\user\\eu4-harmony\\logs\\core.log", "the core's log");
        s.write("claim\\user\\crashes\\eu4_1\\exception.txt", "a crash");
        s.write("claim\\core\\eu4_harmony_core.dll", "the core");
        s.write("claim\\test-mods\\qa-steady\\descriptor.mod", "name=\"QA\"");
        s.write("claim\\game-ends.tsv", "1\t2\t03:00:00\t0x1\n");
        assert_eq!(ThisComputer.keep_and_remove(&folder).unwrap(), Kept { any: true, crashed: true });
        assert!(!user.exists() && !folder.join("core").exists() && !folder.join(TEST_MODS).exists());
        let kept = folder.join("kept");
        assert_eq!(fs::read_to_string(kept.join("eu4-harmony-logs\\core.log")).unwrap(), "the core's log");
        assert!(kept.join("crashes\\eu4_1\\exception.txt").is_file());
        assert_eq!(fs::read_to_string(kept.join("game-ends.tsv")).unwrap(), "1\t2\t03:00:00\t0x1\n");

        // `forget_old` removes a leftover `follow.exe` from a recent `kept`-only folder.
        s.write("claim\\follow.exe", "old follower");
        forget_old(&s.0);
        assert!(!folder.join("follow.exe").exists());
        assert!(kept.is_dir());

        // When no logs, crashes or exit records exist, `keep_and_remove` removes the whole folder.
        let empty = s.0.join("empty-claim");
        make_user_folder(&empty.join("user")).unwrap();
        assert_eq!(ThisComputer.keep_and_remove(&empty).unwrap(), Kept { any: false, crashed: false });
        assert!(!empty.exists());
    }

    /// An unmarked `mod` folder that is no junction stops removal and mutation:
    /// it might be the player's own user folder.
    #[test]
    fn an_unmarked_mod_folder_that_is_no_junction_is_never_removed_or_changed() {
        let s = Scratch::new("no-junction");
        s.write("claim\\user\\mod\\a.mod", "a descriptor");
        assert!(private_mods(&s.0.join("claim")).unwrap_err().contains("no claim mod folder"));
        assert!(ThisComputer.remove_folder(&s.0.join("claim")).unwrap_err().contains("no junction or claim mod folder"));
        assert!(s.0.join("claim\\user\\mod\\a.mod").is_file());
    }

    #[test]
    fn follower_records_restart_chains_and_auto_releases_when_not_explicitly_released() {
        #[derive(Default)]
        struct Scripted {
            runs: std::collections::VecDeque<(u32, u64, u32)>,
            restarts: std::collections::VecDeque<Option<u32>>,
            following: Vec<u32>,
            recorded: Vec<(Process, u32)>,
            released: bool,
            auto_released: usize,
        }
        impl FollowEnv for Scripted {
            type Handle = u32;
            fn open(&mut self, id: u32) -> Option<(u32, u64)> {
                let &(expected, started, _) = self.runs.front()?;
                (expected == id).then_some((id, started))
            }
            fn note_following(&mut self, id: u32, _started: u64) {
                self.following.push(id);
            }
            fn wait_exit(&mut self, id: u32) -> Option<u32> {
                let (expected, _, code) = self.runs.pop_front()?;
                (expected == id).then_some(code)
            }
            fn record_end(&mut self, game: Process, code: u32) {
                self.recorded.push((game, code));
            }
            fn next_restarted(&mut self, previous: Process) -> Option<u32> {
                while let Some(candidate) = self.restarts.pop_front() {
                    let id = candidate?;
                    if id != previous.id {
                        return Some(id);
                    }
                }
                None
            }
            fn was_released(&self) -> bool {
                self.released
            }
            fn auto_release(&mut self) {
                self.auto_released += 1;
            }
        }

        // Restart (0) -> same PID ignored -> new PID (200) -> crash (0xc0000005) -> auto-releases once.
        let mut env = Scripted {
            runs: [(100, 10, 0), (200, 20, 0xc000_0005), (300, 30, 1)].into(),
            restarts: [Some(100), Some(200), Some(300)].into(),
            ..Default::default()
        };
        run_follower(&mut env, 100);
        assert_eq!(env.following, [100, 200]);
        assert_eq!(env.recorded, [(Process { id: 100, started: 10 }, 0), (Process { id: 200, started: 20 }, 0xc000_0005)]);
        assert_eq!(env.auto_released, 1);

        // Normal quit (0) with no restart auto-releases once.
        let mut quit = Scripted { runs: [(100, 10, 0)].into(), restarts: [None].into(), ..Default::default() };
        run_follower(&mut quit, 100);
        assert_eq!(quit.recorded, [(Process { id: 100, started: 10 }, 0)]);
        assert_eq!(quit.auto_released, 1);

        // Explicitly stopped/released before exit skips restart wait and auto-release.
        let mut stopped = Scripted { runs: [(100, 10, 1)].into(), released: true, ..Default::default() };
        run_follower(&mut stopped, 100);
        assert_eq!(stopped.recorded, [(Process { id: 100, started: 10 }, 1)]);
        assert_eq!(stopped.auto_released, 0);
    }
}
