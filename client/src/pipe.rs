//! The remote client's side of remote control's named pipe
//! (ADR remote-control-engine-and-transports): opens the pipe, makes sure the
//! game run by this Windows user serves it, writes one request line and reads
//! the answer line.
//!
//! Any process may make a pipe of the game's name before the game does, and
//! would then receive the requests. So the client opens the pipe at the
//! identification level only, which keeps the process serving it from acting
//! as this user, and sends nothing until it has checked that process: run by
//! this Windows user, from the game's executable.
//!
//! When the game restarts, as a return to the main menu with the in-process
//! return turned off does, the old process's pipe breaks, and the new one
//! opens the pipe a few seconds later . So the
//! client waits for the pipe to appear,
//! and a pipe that breaks is an error at once, never a wait.
use eu4_harmony_remote::{Error, GroupRequest};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{
    fmt,
    fs::File,
    io::{self, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_NOT_CONNECTED, HANDLE},
    Security::{EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
    Storage::FileSystem::SECURITY_IDENTIFICATION,
    System::{
        Pipes::{GetNamedPipeServerProcessId, PeekNamedPipe},
        Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

/// The pipe the game serves.
pub const NAME: &str = eu4_harmony_remote::PIPE;
/// The environment variable that names the test game to ask when the
/// command does not (docs/dev-tools.md#test-games).
pub const TEST_GAME_VARIABLE: &str = "EU4_HARMONY_TEST_GAME";
/// The game's executable, the only one trusted to serve the pipe.
pub const GAME: &str = "eu4.exe";
/// How often to look for the pipe while it is not there.
const LOOK: Duration = Duration::from_millis(50);
/// How often to look for the answer while none of it has come.
const POLL: Duration = Duration::from_millis(5);
/// The most read from the pipe at once.
const CHUNK: usize = 64 * 1024;

/// The pipe of the test game `given` names, else of the one
/// [`TEST_GAME_VARIABLE`] names, else [`NAME`], the game's own.
pub fn name_of(given: Option<&str>) -> Result<String, String> {
    let named = given.map(String::from).or_else(|| std::env::var(TEST_GAME_VARIABLE).ok()).filter(|n| !n.is_empty());
    eu4_harmony_remote::pipe_of(named.as_deref())
}

/// Why no answer came.
#[derive(Debug)]
pub enum Failure {
    /// No process opened the pipe in time.
    NotOpen,
    /// A process has the pipe, but it is not open to this Windows user.
    Denied,
    /// The pipe is served by something other than the game run by this
    /// Windows user; nothing was sent.
    NotTheGame(String),
    /// Who serves the pipe cannot be told; nothing was sent.
    Unknown(String),
    /// The pipe broke before the whole answer came.
    Broken,
    /// No answer came in time; closing the pipe gave the request up.
    TimedOut,
    /// Reading or writing the pipe failed otherwise.
    Io(io::Error),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotOpen => write!(
                f,
                "no game with Harmony opened its pipe in time: the game is not running, is still starting, is restarting, or remote control is disabled (enable it in Harmony settings -> Advanced and restart the game, or launch with eu4-harmony start)"
            ),
            Self::Denied => write!(f, "the pipe is there but not open to this Windows user: a game run by another user, or another program, has it"),
            Self::NotTheGame(why) => write!(f, "nothing was sent: {why}"),
            Self::Unknown(why) => write!(f, "nothing was sent: who serves the pipe cannot be told ({why})"),
            Self::Broken => write!(f, "the pipe broke before the answer came: the game ended, or returned to the main menu, which starts it again; the request may or may not have run"),
            Self::TimedOut => write!(f, "no answer in time; the request was given up, so it never runs if it had not yet"),
            Self::Io(e) => write!(f, "the pipe: {e}"),
        }
    }
}

/// A failure from a read or write on the pipe: a pipe that broke, or else
/// the error as it is.
fn io_failure(e: io::Error) -> Failure {
    match e.raw_os_error().map(|code| code as u32) {
        Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED) => Failure::Broken,
        _ => Failure::Io(e),
    }
}

/// The process serving a pipe.
#[derive(Debug)]
pub struct Serving {
    pub process: u32,
    /// Its executable.
    pub image: PathBuf,
    /// It runs as the Windows user this process runs as.
    pub same_user: bool,
}

/// A pipe open to the game.
pub struct Client {
    pipe: File,
}

/// Monotonic clock and sleep boundary for retry/timeout loops.
trait Waiter {
    fn now(&mut self) -> Instant;
    fn sleep(&mut self, duration: Duration);
}

struct RealWaiter;

impl Waiter for RealWaiter {
    fn now(&mut self) -> Instant {
        Instant::now()
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

fn connect_with<P>(deadline: Instant, waiter: &mut impl Waiter, mut open: impl FnMut() -> io::Result<P>) -> Result<P, Failure> {
    loop {
        match open() {
            Ok(pipe) => return Ok(pipe),
            Err(e) => match e.raw_os_error().map(|code| code as u32) {
                // Not there yet, or every instance taken for a moment.
                Some(ERROR_FILE_NOT_FOUND | ERROR_PIPE_BUSY) if waiter.now() < deadline => waiter.sleep(LOOK),
                Some(ERROR_FILE_NOT_FOUND | ERROR_PIPE_BUSY) => return Err(Failure::NotOpen),
                Some(ERROR_ACCESS_DENIED) => return Err(Failure::Denied),
                _ => return Err(Failure::Io(e)),
            },
        }
    }
}

/// Opens the pipe `name`, waiting until `deadline` for a process to open it,
/// once the process serving it is a `game`'s run by this Windows user.
pub fn connect(name: &str, game: &str, deadline: Instant) -> Result<Client, Failure> {
    let pipe = connect_with(deadline, &mut RealWaiter, || File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(name))?;
    check(&serving(&pipe)?, game)?;
    Ok(Client { pipe })
}

/// Whether the process `serving` is the `game` run by this Windows user.
pub fn check(serving: &Serving, game: &str) -> Result<(), Failure> {
    let image = serving.image.display();
    if !serving.same_user {
        return Err(Failure::NotTheGame(format!("the pipe is served by {image} (process {}), which runs as another Windows user", serving.process)));
    }
    if !serving.image.file_name().is_some_and(|name| name.eq_ignore_ascii_case(game)) {
        return Err(Failure::NotTheGame(format!("the pipe is served by {image} (process {}), not by the game ({game})", serving.process)));
    }
    Ok(())
}

/// The process serving `pipe`.
///
/// The pipe gives the ID the process serving it had when it made the pipe.
/// Should that process end before it is opened here, another one could have
/// been given the ID meanwhile, and would be the one checked. So once the
/// process is open, which keeps its ID from going to another, the pipe must
/// still be served: had the process serving it ended, the pipe would be
/// broken.
pub fn serving(pipe: &File) -> Result<Serving, Failure> {
    let mut process = 0;
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut process) } == 0 {
        return Err(Failure::Unknown(format!("its process cannot be read: {}", io::Error::last_os_error())));
    }
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    if raw.is_null() {
        return Err(Failure::Unknown(format!("process {process} cannot be opened: {}", io::Error::last_os_error())));
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut available = 0u32;
    if unsafe { PeekNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut available, std::ptr::null_mut()) } == 0 {
        return Err(Failure::Unknown(format!("the pipe's process {process} is gone: {}", io::Error::last_os_error())));
    }
    let image = image(&handle).map_err(|e| Failure::Unknown(format!("the executable of process {process} cannot be read: {e}")))?;
    let theirs = ProcessUser::of(handle.as_raw_handle())
        .map_err(|e| Failure::Unknown(format!("the user {} (process {process}) runs as cannot be read: {e}", image.display())))?;
    let ours = ProcessUser::of(unsafe { GetCurrentProcess() }).map_err(|e| Failure::Unknown(format!("this process's user cannot be read: {e}")))?;
    Ok(Serving { process, image, same_user: theirs.is(&ours) })
}

/// The executable of `process`.
fn image(process: &OwnedHandle) -> io::Result<PathBuf> {
    let mut path = vec![0u16; 32 * 1024];
    let mut length = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut length) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
}

/// The user a process runs as, from its token.
struct ProcessUser {
    /// A `TOKEN_USER` and the SID after it; u64s keep it aligned.
    buffer: Vec<u64>,
}

impl ProcessUser {
    fn of(process: HANDLE) -> io::Result<Self> {
        let mut raw = std::ptr::null_mut();
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut size = 0;
        unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, std::ptr::null_mut(), 0, &mut size) };
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        if unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, buffer.as_mut_ptr().cast(), size, &mut size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { buffer })
    }

    /// Whether both are the same user.
    fn is(&self, other: &Self) -> bool {
        let sid = |user: &Self| unsafe { (*user.buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        unsafe { EqualSid(sid(self), sid(other)) != 0 }
    }
}

impl Client {
    /// The id of the game's process serving the pipe.
    pub fn process(&self) -> Result<u32, Failure> {
        serving(&self.pipe).map(|s| s.process)
    }

    /// Sends `request`, one line of JSON, and waits for the answer line until
    /// `deadline`, or as long as it takes without one. The pipe breaking ends
    /// the wait at once.
    pub fn ask(&mut self, request: &str, deadline: Option<Instant>) -> Result<String, Failure> {
        let mut line = request.trim_end().as_bytes().to_vec();
        line.push(b'\n');
        self.pipe.write_all(&line).map_err(io_failure)?;
        self.read_line(deadline)
    }

    /// Asks `request`, a capability of any group, as [`Client::ask`] does,
    /// and reads its result as `T`: the result, or the game's refusal. An
    /// answer that is not a response, or a result that is not a `T`, is a
    /// [`Failure::Io`].
    pub fn ask_for<R: GroupRequest, T: DeserializeOwned>(&mut self, request: &R, deadline: Option<Instant>) -> Result<Result<T, Error>, Failure> {
        let line = serde_json::to_string(&eu4_harmony_remote::request_json(request)).expect("a request is JSON");
        let answer = self.ask(&line, deadline)?;
        let unreadable = |why: String| Failure::Io(io::Error::new(io::ErrorKind::InvalidData, format!("the answer to {}: {why}", request.full_name())));
        match answer_of(&answer).map_err(unreadable)? {
            Ok(result) => serde_json::from_value(result).map(Ok).map_err(|e| unreadable(e.to_string())),
            Err(error) => serde_json::from_value(error).map(Err).map_err(|e| unreadable(e.to_string())),
        }
    }

    /// The next line, without its line break. The pipe is looked at until
    /// bytes are there, so that the wait can end at the deadline.
    fn read_line(&mut self, deadline: Option<Instant>) -> Result<String, Failure> {
        let handle = self.pipe.as_raw_handle();
        let pipe = &mut self.pipe;
        read_line_with(
            deadline,
            &mut RealWaiter,
            || {
                let mut available = 0u32;
                let peeked = unsafe { PeekNamedPipe(handle, std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut available, std::ptr::null_mut()) };
                if peeked == 0 {
                    return Err(io_failure(io::Error::last_os_error()));
                }
                Ok(available)
            },
            |buf| pipe.read(buf).map_err(io_failure),
        )
    }
}

fn read_line_with(
    deadline: Option<Instant>,
    waiter: &mut impl Waiter,
    mut peek: impl FnMut() -> Result<u32, Failure>,
    mut read_chunk: impl FnMut(&mut [u8]) -> Result<usize, Failure>,
) -> Result<String, Failure> {
    let mut line = Line::default();
    let mut chunk = vec![0u8; CHUNK];
    loop {
        let available = peek()?;
        if available == 0 {
            if deadline.is_some_and(|deadline| waiter.now() >= deadline) {
                return Err(Failure::TimedOut);
            }
            waiter.sleep(POLL);
            continue;
        }
        let wanted = (available as usize).min(CHUNK);
        let read = read_chunk(&mut chunk[..wanted])?;
        if read == 0 {
            return Err(Failure::Broken);
        }
        if let Some(line) = line.add(&chunk[..read]) {
            return String::from_utf8(line).map_err(|_| Failure::Io(io::Error::new(io::ErrorKind::InvalidData, "the answer is not UTF-8")));
        }
    }
}

/// What an answer line says, as `eu4_harmony_remote::response_json` writes
/// it: the result, or the game's error; why the line is not an answer
/// otherwise.
pub fn answer_of(line: &str) -> Result<Result<Value, Value>, String> {
    let mut response: Value = serde_json::from_str(line).map_err(|e| format!("not JSON ({e}): {line}"))?;
    match (response.get("ok").and_then(Value::as_bool), response.get_mut("result").map(Value::take), response.get_mut("error").map(Value::take)) {
        (Some(true), Some(result), _) => Ok(Ok(result)),
        (Some(false), _, Some(error)) => Ok(Err(error)),
        _ => Err(format!("not one: {line}")),
    }
}

/// Why the wait for the main menu ended without it.
#[derive(Debug, PartialEq, Eq)]
pub enum NoMainMenu<E> {
    /// What was asked between looks said to stop.
    Stopped(E),
    /// The main menu had not come up by the deadline.
    TimedOut,
    /// Connecting to or verifying the pipe failed permanently (e.g. access denied or wrong peer).
    Failed(String),
}

/// How long one look for the main menu waits for the pipe and its answer.
const MENU_LOOK: Duration = Duration::from_secs(1);
/// How long between looks for the main menu.
const MENU_EVERY: Duration = Duration::from_millis(500);

fn main_menu_with<C, E>(
    deadline: Instant,
    waiter: &mut impl Waiter,
    mut going_on: impl FnMut() -> Result<(), E>,
    mut look: impl FnMut(Instant) -> Result<Option<C>, String>,
) -> Result<C, NoMainMenu<E>> {
    loop {
        going_on().map_err(NoMainMenu::Stopped)?;
        let until = deadline.min(waiter.now() + MENU_LOOK);
        if let Some(client) = look(until).map_err(NoMainMenu::Failed)? {
            return Ok(client);
        }
        if waiter.now() >= deadline {
            return Err(NoMainMenu::TimedOut);
        }
        waiter.sleep(MENU_EVERY);
    }
}

/// Waits until `deadline` for the `game` serving the pipe `name` to answer
/// that its main menu is up, in this process or the next: when the game
/// starts again, as a return to the main menu may make it, its pipe breaks
/// and the next process opens it a few seconds later, so a pipe that is
/// missing or breaks is waited through. `going_on` is asked before each
/// look, and its error ends the wait. The connection to the game at its
/// main menu.
pub fn main_menu<E>(name: &str, game: &str, deadline: Instant, going_on: impl FnMut() -> Result<(), E>) -> Result<Client, NoMainMenu<E>> {
    use eu4_harmony_remote::menu::{Menu, MenuRequest, Place};
    main_menu_with(deadline, &mut RealWaiter, going_on, |look| {
        let mut client = match connect(name, game, look) {
            Ok(client) => client,
            Err(Failure::NotOpen | Failure::TimedOut | Failure::Broken | Failure::Io(_)) => return Ok(None),
            Err(e @ (Failure::Denied | Failure::NotTheGame(_) | Failure::Unknown(_))) => return Err(e.to_string()),
        };
        let menu = match client.ask_for::<_, Menu>(&MenuRequest::State {}, Some(look)) {
            Ok(Ok(menu)) => menu,
            Ok(Err(_)) | Err(Failure::NotOpen | Failure::TimedOut | Failure::Broken | Failure::Io(_)) => return Ok(None),
            Err(e @ (Failure::Denied | Failure::NotTheGame(_) | Failure::Unknown(_))) => return Err(e.to_string()),
        };
        Ok((menu.place == Place::MainMenu).then_some(client))
    })
}

/// A line read in pieces.
#[derive(Default)]
struct Line {
    bytes: Vec<u8>,
}

impl Line {
    /// Adds the next piece; the whole line, without its line break, once a
    /// piece ends it. Only the new piece is searched for the line break, so
    /// a line of several megabytes, such as a screenshot, costs time in
    /// proportion to its length, not to its square.
    fn add(&mut self, piece: &[u8]) -> Option<Vec<u8>> {
        let end = piece.iter().position(|&b| b == b'\n');
        self.bytes.extend_from_slice(&piece[..end.unwrap_or(piece.len())]);
        end?;
        let mut line = std::mem::take(&mut self.bytes);
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        Some(line)
    }
}

#[cfg(any(test, feature = "testing"))]
pub mod tests;
