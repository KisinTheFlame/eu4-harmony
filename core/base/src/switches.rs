//! Process-level command-line switches for unattended and remote runs:
//! `-harmony_hidden`, `-harmony_mute`, `-harmony_remote`, and (in test-game
//! builds) `-harmony_test_game=<name>`.
//!
//! Read once during framework bootstrap to silence audio via SDL's `dummy`
//! driver (`-harmony_mute`), mark hidden-window startup (`-harmony_hidden`),
//! and opt unattended runs out of Windows power throttling (EcoQoS) so hidden
//! or background test games run at full speed (docs/game/program/headless.md,
//! docs/research/performance-evidence.md).
use std::sync::OnceLock;

/// The visibility, audio, remote-control and test-game switches on the game's
/// command line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    /// `-harmony_hidden`: start with the game window hidden.
    pub hidden: bool,
    /// `-harmony_mute`: silence audio via SDL's `dummy` driver.
    pub mute: bool,
    /// `-harmony_remote`: enable the remote-control named pipe for this run
    /// without changing saved settings (ADR remote-control-is-opt-in).
    pub remote: bool,
    /// `-harmony_test_game=<name>`: isolated test game (only in `dev-test-games` builds).
    pub test_game: bool,
}

impl Switches {
    /// The switches among a command line's words, in any case and with one
    /// dash or two, as the game writes them again when it restarts.
    pub fn of(command_line: &str, allow_test_game: bool) -> Self {
        let words = eu4_harmony_folders::command_words(command_line);
        let has = |switch: &str| words.iter().any(|word| eu4_harmony_folders::same_switch(word, switch));
        let test_game = allow_test_game && eu4_harmony_folders::switch_value(command_line, "-harmony_test_game").is_some();
        Self { hidden: has("-harmony_hidden"), mute: has("-harmony_mute"), remote: has("-harmony_remote"), test_game }
    }

    /// Whether this run is unattended (a hidden start or a test game).
    pub fn unattended(self) -> bool {
        self.hidden || self.test_game
    }

    /// Whether the command line requests remote control for this run
    /// (`-harmony_remote`, `-harmony_hidden`, or `-harmony_test_game`).
    pub fn remote_requested(self) -> bool {
        self.remote || self.hidden || self.test_game
    }
}

static SWITCHES: OnceLock<Switches> = OnceLock::new();

/// Reads the switches from the game's command line, once as the framework
/// starts, turning audio off for `-harmony_mute`, starting hidden for
/// `-harmony_hidden`, and opting unattended runs out of Windows power throttling.
pub fn read(allow_test_game: bool) {
    use windows_sys::Win32::System::Environment::SetEnvironmentVariableW;
    let switches = Switches::of(crate::paths::command_line(), allow_test_game);
    let _ = SWITCHES.set(switches);
    let is_unattended = switches.unattended();
    crate::set_unattended(is_unattended);
    if switches.hidden {
        crate::set_hidden(true);
        log!("hidden start: the window starts hidden");
    }
    if switches.mute {
        let name: Vec<u16> = "SDL_AUDIODRIVER\0".encode_utf16().collect();
        let value: Vec<u16> = "dummy\0".encode_utf16().collect();
        if unsafe { SetEnvironmentVariableW(name.as_ptr(), value.as_ptr()) } != 0 {
            log!("audio muted (-harmony_mute)");
        } else {
            log!("audio mute (-harmony_mute) failed to set SDL_AUDIODRIVER: {}", std::io::Error::last_os_error());
        }
    }
    if is_unattended {
        full_speed();
    }
}

/// What a hidden game asks of Windows' power throttling: the execution
/// speed and the timer resolution controlled, and neither throttled.
fn not_throttled() -> windows_sys::Win32::System::Threading::PROCESS_POWER_THROTTLING_STATE {
    use windows_sys::Win32::System::Threading::{
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        PROCESS_POWER_THROTTLING_STATE,
    };
    PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0,
    }
}

/// Opts the process out of Windows' power throttling; a refusal is logged.
fn full_speed() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation};
    let state = not_throttled();
    let size = std::mem::size_of_val(&state) as u32;
    if unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &state as *const _ as *const _, size) } != 0 {
        log!("hidden start: opted out of Windows' power throttling");
    } else {
        log!("hidden start: Windows' power throttling stays: {}", std::io::Error::last_os_error());
    }
}

/// Whether the game was started with `-harmony_hidden`.
pub fn hidden_start() -> bool {
    SWITCHES.get().is_some_and(|s| s.hidden)
}

/// Whether this run is unattended (`-harmony_hidden` or `-harmony_test_game`).
pub fn unattended() -> bool {
    SWITCHES.get().is_some_and(|s| s.unattended())
}

/// Whether the command line requests remote control for this run
/// (`-harmony_remote`, `-harmony_hidden`, or `-harmony_test_game`).
pub fn remote_requested() -> bool {
    SWITCHES.get().is_some_and(|s| s.remote_requested())
}

/// Whether the game plays sound (`false` when started with `-harmony_mute`).
pub fn sound() -> bool {
    SWITCHES.get().is_none_or(|s| !s.mute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_game_asks_for_neither_throttling() {
        let state = not_throttled();
        assert_eq!((state.Version, state.ControlMask, state.StateMask), (1, 1 | 4, 0));
    }

    #[test]
    fn the_switches_are_words_of_the_command_line_in_any_case() {
        let both = Switches::of(r#""E:\Steam\Europa Universalis IV\eu4.exe" -harmony_hidden -HARMONY_MUTE"#, false);
        assert_eq!(both, Switches { hidden: true, mute: true, remote: false, test_game: false });
        assert!(both.unattended() && both.remote_requested());

        assert_eq!(Switches::of(r#""E:\eu4.exe" "-harmony_hidden""#, false), Switches { hidden: true, mute: false, remote: false, test_game: false });
        assert_eq!(Switches::of(r#""E:\eu4.exe" -harmony_mute"#, false), Switches { hidden: false, mute: true, remote: false, test_game: false });
        assert!(!Switches::of(r#""E:\eu4.exe" -harmony_mute"#, false).unattended());
        assert!(!Switches::of(r#""E:\eu4.exe" -harmony_mute"#, false).remote_requested());
        let remote = Switches::of(r#""E:\eu4.exe" --HARMONY_REMOTE"#, false);
        assert_eq!(remote, Switches { hidden: false, mute: false, remote: true, test_game: false });
        assert!(!remote.unattended() && remote.remote_requested());
        assert_eq!(Switches::of(r#""E:\harmony_hidden\eu4.exe" -harmony_hiddenx -harmony_mutex -harmony_remotex -debug"#, false), Switches::default());
        assert_eq!(Switches::of(r#""E:\eu4.exe" -userdir="D:\EU4 -harmony_remote -harmony_hidden -harmony_mute\data""#, false), Switches::default());
        assert_eq!(
            Switches::of(r#"--E:\eu4.exe --harmony_hidden --harmony_mute --harmony_remote --userdir="E:\u" -skiplauncher"#, false),
            Switches { hidden: true, mute: true, remote: true, test_game: false }
        );

        let allowed = Switches::of(r#""E:\eu4.exe" -harmony_mute -harmony_test_game=qa"#, true);
        assert_eq!(allowed, Switches { hidden: false, mute: true, remote: false, test_game: true });
        assert!(allowed.unattended() && allowed.remote_requested());

        let disallowed = Switches::of(r#""E:\eu4.exe" -harmony_mute -harmony_test_game=qa"#, false);
        assert_eq!(disallowed, Switches { hidden: false, mute: true, remote: false, test_game: false });
        assert!(!disallowed.unattended() && !disallowed.remote_requested());
    }
}
