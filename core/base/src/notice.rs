//! Notices to the player: problems the framework detects, such as an
//! extension that failed and was stopped, or a mod that was skipped. A
//! notice is shown once while the game runs, once in each session, or every
//! time, as whoever posts it says ([`Repeat`]).
//!
//! Notices wait in a queue for the notice window of the framework UI
//! (`framework_ui`), which shows them one at a time, over the main menu and
//! the game alike, and asks [`current`] what to show. When the framework UI
//! cannot be drawn, eligible notices are flushed to Windows message boxes and
//! later eligible notices go straight there; notices marked
//! [`Message::in_game_only`] (such as Harmony mod issues) stay in the log only.
//! Startup prompts and fatal errors go straight to a blocking message box
//! ([`tell_and_wait`]). While the game is hidden or unattended
//! (`runtime::is_hidden` or `runtime::unattended`), no message box is shown:
//! the log has every notice.
//!
//! A notice is a framework localisation key with its values; it is put into
//! words, in the player language, when it is shown.
use super::{lang, loc, runtime};
use eu4_harmony_loc::Language;
use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

/// What a notice says: a key of the framework's localisation
/// (`core/localisation/`) and the values of its `$NAME$`s.
#[derive(Clone, Debug)]
pub struct Message {
    key: &'static str,
    args: Vec<(&'static str, String)>,
    /// Shown only in the in-game notice window (and always logged); never
    /// popped as a native Windows message box when the framework UI falls back.
    in_game_only: bool,
}

impl Message {
    pub fn new(key: &'static str) -> Self {
        Self { key, args: Vec::new(), in_game_only: false }
    }

    pub fn arg(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.args.push((name, value.into()));
        self
    }

    /// Marks this notice for the in-game notice window only, so it does not
    /// open a Windows message box if the framework UI falls back.
    pub fn in_game_only(mut self) -> Self {
        self.in_game_only = true;
        self
    }

    /// The framework localisation key of this notice.
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// Whether this notice is restricted to the in-game notice window and logs.
    pub fn is_in_game_only(&self) -> bool {
        self.in_game_only
    }

    fn words(&self, language: Language) -> String {
        let args: Vec<(&str, &str)> = self.args.iter().map(|(n, v)| (*n, v.as_str())).collect();
        loc::framework(language, self.key, &args)
    }
}

/// Severity of a blocking Windows message box ([`tell_and_wait`]), choosing
/// the native icon so informational notices and environment warnings are not
/// presented as framework crashes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    /// Informational prompt (for example, restart after an automatic update).
    Info,
    /// Environment, installation or startup warning; the game continues unmodified.
    Warning,
    /// Fatal framework error; the game is about to close.
    Error,
}

impl Severity {
    fn icon(self) -> u32 {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING};
        match self {
            Self::Info => MB_ICONINFORMATION,
            Self::Warning => MB_ICONWARNING,
            Self::Error => MB_ICONERROR,
        }
    }
}

/// How often the player is told of notices of one key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repeat {
    /// Once while the game runs.
    Run,
    /// Once in each session.
    Session,
    /// Every time.
    Always,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// The notice window takes them.
    Window,
    MessageBox,
}

struct Notices {
    mode: Mode,
    /// The keys told of, each with the session it was last told in.
    shown: HashMap<String, u64>,
    /// The notices waiting, each with its number.
    queue: VecDeque<(u64, Message)>,
    /// On screen in the notice window until the player closes it.
    current: Option<(u64, Message)>,
    /// The number the next notice gets.
    next: u64,
}

static NOTICES: LazyLock<Mutex<Notices>> =
    LazyLock::new(|| Mutex::new(Notices { mode: Mode::Window, shown: HashMap::new(), queue: VecDeque::new(), current: None, next: 1 }));

fn notices() -> std::sync::MutexGuard<'static, Notices> {
    NOTICES.lock().unwrap_or_else(|e| e.into_inner())
}

impl Notices {
    /// Whether a notice of `key` posted in the session `session` is told, as
    /// `repeat` says; it then counts as told.
    fn tells(&mut self, key: &str, repeat: Repeat, session: u64) -> bool {
        let told = match (repeat, self.shown.get(key)) {
            (Repeat::Always, _) | (_, None) => true,
            (Repeat::Run, Some(_)) => false,
            (Repeat::Session, Some(&in_session)) => in_session != session,
        };
        if told && repeat != Repeat::Always {
            self.shown.insert(key.to_string(), session);
        }
        told
    }
    /// Enqueues `message` in `Window` mode, or returns it to show in a Windows
    /// message box in `MessageBox` mode unless it is [`Message::in_game_only`].
    fn accept(&mut self, key: &str, repeat: Repeat, session: u64, message: Message) -> Option<Message> {
        if !self.tells(key, repeat, session) {
            return None;
        }
        match self.mode {
            Mode::Window => {
                let number = self.next;
                self.next += 1;
                self.queue.push_back((number, message));
                None
            }
            Mode::MessageBox => (!message.in_game_only).then_some(message),
        }
    }

    /// Switches to `MessageBox` mode and returns the pending notices eligible
    /// for Windows message boxes.
    fn switch_to_message_box(&mut self) -> Option<Vec<Message>> {
        if self.mode == Mode::MessageBox {
            return None;
        }
        self.mode = Mode::MessageBox;
        Some(self.current.take().into_iter().chain(self.queue.drain(..)).map(|(_, m)| m).filter(|m| !m.in_game_only).collect())
    }
}

/// Tells the player about a problem, without blocking the game: of the
/// notices of one `key`, as often as `repeat` says.
pub fn post(key: &str, repeat: Repeat, message: Message) {
    log!("notice: {}", message.words(Language::English).replace('\n', " "));
    let session = runtime::session_number();
    if let Some(message) = notices().accept(key, repeat, session, message) {
        message_box(&message);
    }
}

/// What the notice window shows now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Showing {
    /// Which notice it is: the window stays where the player put it while
    /// this stays the same, though the title changes as more notices wait.
    pub number: u64,
    pub title: String,
    pub text: String,
}

/// What the notice window shows now; takes the next notice from the queue
/// when none is showing.
pub fn current() -> Option<Showing> {
    let mut n = notices();
    if n.mode != Mode::Window {
        return None;
    }
    if n.current.is_none() {
        n.current = n.queue.pop_front();
    }
    let language = lang::ui();
    let title = match n.queue.len() {
        0 => Message::new("EU4HARMONY_NOTICE_TITLE"),
        waiting => Message::new("EU4HARMONY_NOTICE_TITLE_MORE").arg("COUNT", waiting.to_string()),
    };
    n.current.as_ref().map(|(number, m)| Showing { number: *number, title: title.words(language), text: m.words(language) })
}

/// The player closed the notice window.
pub fn dismiss() {
    notices().current = None;
}

/// The notice window cannot be drawn this session: shows the eligible current
/// and queued notices in message boxes, and sends later eligible notices there
/// too. Notices marked [`Message::in_game_only`] stay in the log only.
pub fn fall_back(reason: &str) {
    let Some(pending) = notices().switch_to_message_box() else { return };
    log!("notices fall back to message boxes: {reason}");
    pending.iter().for_each(message_box);
}

fn show(message: &Message, style: u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_OK, MB_SETFOREGROUND};
    if runtime::is_hidden() || runtime::unattended() {
        return;
    }
    let text: Vec<u16> = message.words(lang::ui()).encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "Harmony\0".encode_utf16().collect();
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_SETFOREGROUND | style) };
}

fn message_box(message: &Message) {
    let message = message.clone();
    std::thread::spawn(move || show(&message, windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONWARNING));
}

/// Shows `message` in a message box with the icon for `severity` and waits
/// until the player closes it. For startup notices, update prompts, and fatal
/// errors where there is no notice window.
pub fn tell_and_wait(severity: Severity, message: &Message) {
    use windows_sys::Win32::UI::WindowsAndMessaging::MB_TOPMOST;
    log!("notice: {}", message.words(Language::English).replace('\n', " "));
    show(message, severity.icon() | MB_TOPMOST);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The notice showing keeps its number while more come and its title
    /// counts them; the next one shown has another.
    #[test]
    fn a_notice_keeps_its_number_while_more_wait() {
        post("test:first", Repeat::Run, Message::new("EU4HARMONY_NOT_LOADED").arg("MOD", "1").arg("DETAIL", "d"));
        let first = current().unwrap();
        post("test:second", Repeat::Run, Message::new("EU4HARMONY_NOT_LOADED").arg("MOD", "2").arg("DETAIL", "d"));
        post("test:second", Repeat::Run, Message::new("EU4HARMONY_NOT_LOADED").arg("MOD", "2").arg("DETAIL", "d"));
        let again = current().unwrap();
        assert_eq!((again.number, &again.text), (first.number, &first.text));
        assert_ne!(again.title, first.title, "the title counts the notice waiting");
        dismiss();
        let second = current().unwrap();
        assert!(second.number > first.number && second.text.contains('2'), "{second:?}");
        dismiss();
        assert_eq!(current(), None);
    }

    /// A notice of a key is told once in the run, once in each session, or
    /// every time.
    #[test]
    fn a_notice_is_told_as_often_as_it_repeats() {
        let mut n = Notices { mode: Mode::Window, shown: HashMap::new(), queue: VecDeque::new(), current: None, next: 1 };
        assert!(n.tells("run", Repeat::Run, 1));
        assert!(!n.tells("run", Repeat::Run, 1));
        assert!(!n.tells("run", Repeat::Run, 2));
        assert!(n.tells("session", Repeat::Session, 1));
        assert!(!n.tells("session", Repeat::Session, 1));
        assert!(n.tells("session", Repeat::Session, 2));
        assert!(n.tells("always", Repeat::Always, 1));
        assert!(n.tells("always", Repeat::Always, 1));
    }

    /// Notices marked `in_game_only` (such as Harmony mod notices) stay in the
    /// in-game queue while the notice window works, but are skipped when
    /// notices fall back to Windows message boxes (whether active in `current`,
    /// queued, or posted after the fallback).
    #[test]
    fn in_game_only_notices_never_fall_back_to_message_boxes() {
        let mut n = Notices {
            mode: Mode::Window,
            shown: HashMap::new(),
            queue: VecDeque::new(),
            current: Some((1, Message::new("EU4HARMONY_SKIPPED_MANIFEST").in_game_only())),
            next: 2,
        };
        assert!(n.accept("mod:1", Repeat::Run, 0, Message::new("EU4HARMONY_NOT_LOADED").in_game_only()).is_none());
        assert!(n.accept("font:1", Repeat::Run, 0, Message::new("EU4HARMONY_FONT_MISSING")).is_none());
        let pending = n.switch_to_message_box().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].key(), "EU4HARMONY_FONT_MISSING");
        assert!(n.switch_to_message_box().is_none(), "second fallback switch is a no-op");
        assert!(n.accept("mod:2", Repeat::Run, 0, Message::new("EU4HARMONY_STOPPED").in_game_only()).is_none());
        let shown = n.accept("save:1", Repeat::Always, 0, Message::new("EU4HARMONY_IRONMAN_SAVE_FAILED"));
        assert_eq!(shown.as_ref().map(Message::key), Some("EU4HARMONY_IRONMAN_SAVE_FAILED"));
    }

    #[test]
    fn severity_maps_to_expected_windows_message_box_icons() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING};
        assert_eq!(Severity::Info.icon(), MB_ICONINFORMATION);
        assert_eq!(Severity::Warning.icon(), MB_ICONWARNING);
        assert_eq!(Severity::Error.icon(), MB_ICONERROR);
    }
}
