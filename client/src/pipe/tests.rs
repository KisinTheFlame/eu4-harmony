//! The client against pipes of the tests' own, served by the test program,
//! which stands in for the game; the server is the tests' of the programs
//! built on the client too (the `testing` feature).
use super::*;
#[cfg(test)]
use std::sync::mpsc;
use std::{
    io::{BufRead, BufReader},
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{
    Foundation::{LocalFree, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE},
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::PIPE_ACCESS_DUPLEX,
    System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT},
};

pub const PLENTY: Duration = Duration::from_secs(10);

pub fn pipe_name(test: &str) -> String {
    format!(r"\\.\pipe\eu4-harmony-cli-test-{}-{test}", std::process::id())
}

/// The executable of this test program, the "game" serving the tests' pipes.
pub fn this_program() -> String {
    std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned()
}

/// A new instance of the pipe `name`, with the access list `sddl` or the
/// default one.
fn instance(name: &str, sddl: Option<&str>) -> File {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut descriptor = std::ptr::null_mut();
    if let Some(sddl) = sddl {
        let sddl: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
        let made = unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()) };
        assert_ne!(made, 0, "{}", io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
    let security = if sddl.is_some() { &attributes as *const _ } else { std::ptr::null() };
    let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT;
    let handle = unsafe { CreateNamedPipeW(wide.as_ptr(), PIPE_ACCESS_DUPLEX, mode, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, security) };
    let error = io::Error::last_os_error();
    if !descriptor.is_null() {
        unsafe { LocalFree(descriptor) };
    }
    assert_ne!(handle, INVALID_HANDLE_VALUE, "cannot make {name}: {error}");
    unsafe { File::from_raw_handle(handle) }
}

/// Serves one client on the pipe `name`, made before this returns: waits for
/// it, reads its request line (empty when it sent none) and hands both to
/// `then`.
pub fn serve_one(name: &str, then: impl FnOnce(&File, String) + Send + 'static) -> JoinHandle<()> {
    let pipe = instance(name, None);
    thread::spawn(move || {
        // Connected now, or before this waited for it, or come and gone
        // before that.
        let connected = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) } != 0;
        let error = io::Error::last_os_error().raw_os_error().map(|code| code as u32);
        assert!(connected || matches!(error, Some(ERROR_PIPE_CONNECTED | ERROR_NO_DATA)), "{error:?}");
        let mut line = String::new();
        let _ = BufReader::new(&pipe).read_line(&mut line);
        then(&pipe, line);
    })
}

/// Writes `text` to the client.
pub fn answer(pipe: &File, text: &str) {
    { pipe }.write_all(text.as_bytes()).unwrap();
}

/// Waits until the client has closed the pipe; how long that took.
#[cfg(test)]
fn client_gone(pipe: &File) -> Duration {
    let started = Instant::now();
    while started.elapsed() < PLENTY {
        let mut available = 0;
        if unsafe { PeekNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut available, std::ptr::null_mut()) } == 0 {
            return started.elapsed();
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("the client kept the pipe open");
}

#[cfg(test)]
fn connect_to(name: &str) -> Client {
    connect(name, &this_program(), Instant::now() + PLENTY).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn sends_a_request_and_reads_its_answer() {
    let name = pipe_name("answers");
    let served = serve_one(&name, |pipe, line| {
        assert_eq!(line, "{\"capability\":\"session\"}\n");
        answer(pipe, "{\"ok\":true,\"result\":1}\r\n");
    });
    let mut client = connect_to(&name);
    assert_eq!(client.ask("{\"capability\":\"session\"}", None).unwrap(), "{\"ok\":true,\"result\":1}");
    served.join().unwrap();
}

/// A request of one group goes by its capability's full name, and its result
/// comes back as its own type, or the game's refusal as an error.
#[test]
fn asks_a_group_s_request_for_its_typed_result() {
    use eu4_harmony_remote::{menu, Code};
    let name = pipe_name("typed");
    let served = serve_one(&name, |pipe, line| {
        assert_eq!(
            line,
            "{\"capability\":\"menu.load\",\"save\":\"a\"}
"
        );
        answer(
            pipe,
            "{\"ok\":false,\"error\":{\"code\":\"not_found\",\"message\":\"no save a\"}}
",
        );
    });
    let mut client = connect_to(&name);
    let refused = client.ask_for::<_, serde_json::Value>(&menu::MenuRequest::Load { save: "a".into() }, None).unwrap().unwrap_err();
    assert_eq!((refused.code, refused.message.as_str()), (Code::NotFound, "no save a"));
    served.join().unwrap();

    let served = serve_one(&name, |pipe, _| {
        answer(
            pipe,
            "{\"ok\":true,\"result\":{\"process\":7,\"place\":\"main_menu\"}}
",
        )
    });
    let mut client = connect_to(&name);
    let menu: menu::Menu = client.ask_for(&menu::MenuRequest::State {}, None).unwrap().unwrap();
    assert_eq!(menu.place, menu::Place::MainMenu);
    served.join().unwrap();
}

/// The process serving the pipe can tell who the client is, but not act as
/// it.
#[test]
fn the_process_serving_the_pipe_can_only_identify_the_client() {
    use windows_sys::Win32::{
        Security::{RevertToSelf, SecurityIdentification, TokenImpersonationLevel, SECURITY_IMPERSONATION_LEVEL},
        System::{
            Pipes::ImpersonateNamedPipeClient,
            Threading::{GetCurrentThread, OpenThreadToken},
        },
    };
    let name = pipe_name("identify");
    let (told, level) = mpsc::channel();
    let served = serve_one(&name, move |pipe, _| {
        assert_ne!(unsafe { ImpersonateNamedPipeClient(pipe.as_raw_handle()) }, 0, "{}", io::Error::last_os_error());
        let mut token = std::ptr::null_mut();
        let opened = unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut token) };
        let error = io::Error::last_os_error();
        unsafe { RevertToSelf() };
        assert_ne!(opened, 0, "{error}");
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut found: SECURITY_IMPERSONATION_LEVEL = -1;
        let mut size = 0;
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenImpersonationLevel,
                (&raw mut found).cast(),
                size_of::<SECURITY_IMPERSONATION_LEVEL>() as u32,
                &mut size,
            )
        };
        assert_ne!(read, 0, "{}", io::Error::last_os_error());
        told.send(found).unwrap();
        answer(pipe, "{\"ok\":true,\"result\":null}\n");
    });
    let mut client = connect_to(&name);
    client.ask("{\"capability\":\"session\"}", None).unwrap();
    assert_eq!(level.recv_timeout(PLENTY).unwrap(), SecurityIdentification);
    served.join().unwrap();
}

#[test]
fn reads_an_answer_that_comes_in_pieces() {
    let name = pipe_name("pieces");
    let long = "x".repeat(300_000);
    let whole = format!("{{\"ok\":true,\"result\":\"{long}\"}}");
    let sent = whole.clone();
    let served = serve_one(&name, move |pipe, _| {
        let (first, rest) = sent.split_at(100_000);
        answer(pipe, first);
        thread::sleep(Duration::from_millis(10));
        answer(pipe, rest);
        thread::sleep(Duration::from_millis(10));
        answer(pipe, "\n");
    });
    let mut client = connect_to(&name);
    assert_eq!(client.ask("{\"capability\":\"province.list\"}", Some(Instant::now() + PLENTY)).unwrap(), whole);
    served.join().unwrap();
}

/// A line is searched for its break one piece at a time: the bytes before a
/// piece are never searched again, which kept a screenshot of several
/// megabytes from taking time in proportion to its square.
#[test]
fn only_the_new_piece_of_a_line_is_searched() {
    let mut line = Line { bytes: b"before\n".to_vec() };
    assert_eq!(line.add(b"more"), None, "the bytes before the piece were searched");

    let mut line = Line::default();
    assert_eq!(line.add(b"{\"ok\":"), None);
    assert_eq!(line.add(b"true}\r"), None);
    assert_eq!(line.add(b"\nleft over").as_deref(), Some(&b"{\"ok\":true}"[..]));
    assert_eq!(Line::default().add(b"one piece\n").as_deref(), Some(&b"one piece"[..]));
    assert_eq!(Line::default().add(b"\n").as_deref(), Some(&b""[..]));
}

#[test]
fn reads_an_answer_of_several_megabytes() {
    let name = pipe_name("megabytes");
    let whole = format!("{{\"ok\":true,\"result\":{{\"media_type\":\"image/png\",\"base64\":\"{}\"}}}}", "A".repeat(12 << 20));
    let sent = whole.clone();
    let served = serve_one(&name, move |pipe, _| {
        for piece in sent.as_bytes().chunks(4096) {
            { pipe }.write_all(piece).unwrap();
        }
        answer(pipe, "\r\n");
    });
    let mut client = connect_to(&name);
    let started = Instant::now();
    assert!(client.ask("{\"capability\":\"screenshot\"}", Some(started + PLENTY)).unwrap() == whole);
    eprintln!("12 MiB answer read in {:?}", started.elapsed());
    served.join().unwrap();
}

#[test]
fn waits_for_the_pipe_to_open() {
    let name = pipe_name("late");
    let late = {
        let name = name.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            serve_one(&name, |pipe, _| answer(pipe, "{\"ok\":true,\"result\":null}\n")).join().unwrap();
        })
    };
    let mut client = connect_to(&name);
    assert_eq!(client.ask("{\"capability\":\"text.language\"}", None).unwrap(), "{\"ok\":true,\"result\":null}");
    late.join().unwrap();
}

#[test]
fn gives_up_on_a_pipe_that_does_not_open_in_time() {
    let failure = connect(&pipe_name("never"), &this_program(), Instant::now() + Duration::from_millis(20)).err().unwrap();
    assert!(matches!(failure, Failure::NotOpen), "{failure:?}");
}

#[test]
fn tells_the_process_serving_the_pipe() {
    let name = pipe_name("serving");
    let served = serve_one(&name, |_, _| {});
    let pipe = File::options().read(true).write(true).open(&name).unwrap();
    let found = serving(&pipe).unwrap();
    assert_eq!(found.process, std::process::id());
    assert!(found.same_user);
    assert_eq!(found.image.file_name().unwrap().to_string_lossy(), this_program());
    drop(pipe);
    served.join().unwrap();
}

#[test]
fn a_pipe_no_longer_served_is_not_taken_for_the_process_with_its_id() {
    let name = pipe_name("gone");
    let made = instance(&name, None);
    let pipe = File::options().read(true).write(true).open(&name).unwrap();
    // The process serving the pipe closes it, and the ID the pipe gives could
    // be another process's.
    drop(made);
    let failure = serving(&pipe).err().unwrap();
    let Failure::Unknown(why) = &failure else { panic!("{failure:?}") };
    assert!(why.contains(&format!("the pipe's process {} is gone", std::process::id())), "{why}");
}

#[test]
fn sends_nothing_to_a_pipe_the_game_does_not_serve() {
    let name = pipe_name("not-the-game");
    let (sent, received) = mpsc::channel();
    let served = serve_one(&name, move |_, line| sent.send(line).unwrap());
    let failure = connect(&name, GAME, Instant::now() + PLENTY).err().unwrap();
    let Failure::NotTheGame(why) = &failure else { panic!("{failure:?}") };
    assert!(why.contains(&this_program()) && why.contains("not by the game (eu4.exe)"), "{why}");
    assert!(failure.to_string().starts_with("nothing was sent: "));
    assert_eq!(received.recv_timeout(PLENTY).unwrap(), "", "a request was sent");
    served.join().unwrap();
}

#[test]
fn only_the_game_run_by_this_user_serves_the_pipe() {
    let process = |image: &str, same_user| Serving { process: 4321, image: PathBuf::from(image), same_user };
    assert!(check(&process(r"E:\Steam\Europa Universalis IV\eu4.exe", true), GAME).is_ok());
    assert!(check(&process(r"E:\Steam\Europa Universalis IV\EU4.EXE", true), GAME).is_ok());
    let other_user = check(&process(r"E:\Steam\Europa Universalis IV\eu4.exe", false), GAME).unwrap_err().to_string();
    assert!(other_user.contains("process 4321") && other_user.contains("runs as another Windows user"), "{other_user}");
    let other_program = check(&process(r"C:\Temp\eu4.exe.bak", true), GAME).unwrap_err().to_string();
    assert!(other_program.contains(r"C:\Temp\eu4.exe.bak") && other_program.contains("not by the game"), "{other_program}");
}

#[test]
fn a_pipe_closed_to_this_user_is_refused_at_once() {
    let name = pipe_name("closed");
    // A protected access list with no entry lets nobody in.
    let _pipe = instance(&name, Some("D:P"));
    let failure = connect(&name, &this_program(), Instant::now() + PLENTY).err().unwrap();
    assert!(matches!(failure, Failure::Denied), "{failure:?}");
}

#[test]
fn a_pipe_that_breaks_ends_the_wait_at_once() {
    let name = pipe_name("breaks");
    // `serve_one` reads the request line and then closes the pipe without answering.
    let served = serve_one(&name, |_, _| {});
    let mut client = connect_to(&name);
    let failure = client.ask("{\"capability\":\"signals\",\"wait_ms\":60000}", None).unwrap_err();
    assert!(matches!(failure, Failure::Broken), "{failure:?}");
    served.join().unwrap();

    // Gone before the request was written.
    let name = pipe_name("gone");
    let (connected, wait) = mpsc::channel::<()>();
    let served = {
        let pipe = instance(&name, None);
        thread::spawn(move || {
            unsafe { ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) };
            wait.recv().unwrap();
        })
    };
    let mut client = connect_to(&name);
    connected.send(()).unwrap();
    served.join().unwrap();
    let failure = client.ask("{\"capability\":\"session\"}", None).unwrap_err();
    assert!(matches!(failure, Failure::Broken), "{failure:?}");
}

#[test]
fn a_request_without_an_answer_in_time_is_given_up() {
    let name = pipe_name("slow");
    let (gone, told) = mpsc::channel();
    let served = serve_one(&name, move |pipe, _| gone.send(client_gone(pipe)).unwrap());
    let mut client = connect_to(&name);
    let failure = client.ask("{\"capability\":\"signals\",\"wait_ms\":60000}", Some(Instant::now() + Duration::from_millis(50))).unwrap_err();
    assert!(matches!(failure, Failure::TimedOut), "{failure:?}");
    // Closing the pipe is what gives the request up.
    drop(client);
    assert!(told.recv_timeout(PLENTY).unwrap() < PLENTY);
    served.join().unwrap();
}

/// An answer is a result or an error, as remote control writes it; any
/// other line is not one.
#[test]
fn an_answer_is_a_result_or_an_error() {
    assert_eq!(answer_of(r#"{"ok":true,"result":null}"#), Ok(Ok(serde_json::Value::Null)));
    assert_eq!(answer_of(r#"{"ok":false,"error":{"code":"rejected"}}"#), Ok(Err(serde_json::json!({"code": "rejected"}))));
    for bad in ["not json", r#"{"ok":true}"#, r#"{"ok":false}"#, "[]"] {
        assert!(answer_of(bad).is_err(), "{bad}");
    }
}

/// When the game starts again its pipe breaks, and the next process opens
/// it a little later; the wait goes on through both until the main menu
/// answers.
#[test]
fn the_wait_for_the_main_menu_goes_on_across_a_restart() {
    let name = pipe_name("menu-restart");
    let starting = "{\"ok\":true,\"result\":{\"process\":7,\"place\":\"starting\"}}\n";
    let first = serve_one(&name, move |pipe, _| answer(pipe, starting));
    let served = {
        let name = name.clone();
        thread::spawn(move || {
            first.join().unwrap();
            thread::sleep(Duration::from_millis(50));
            serve_one(&name, |pipe, _| answer(pipe, "{\"ok\":true,\"result\":{\"process\":8,\"place\":\"main_menu\"}}\n")).join().unwrap();
        })
    };
    let mut looks = 0;
    let waited = main_menu(&name, &this_program(), Instant::now() + PLENTY, || -> Result<(), ()> {
        looks += 1;
        Ok(())
    });
    assert!(waited.is_ok(), "{:?}", waited.err());
    assert!(looks >= 2, "looked again after the first process's answer");
    served.join().unwrap();
}

#[test]
fn the_wait_for_the_main_menu_ends_when_told_or_at_its_deadline() {
    let name = pipe_name("menu-none");
    let stopped = main_menu(&name, &this_program(), Instant::now() + PLENTY, || Err::<(), _>(3));
    assert_eq!(stopped.err(), Some(NoMainMenu::Stopped(3)));
    let timed_out = main_menu(&name, &this_program(), Instant::now() + Duration::from_millis(50), || Ok::<(), ()>(()));
    assert_eq!(timed_out.err(), Some(NoMainMenu::TimedOut));
}

#[cfg(test)]
struct FakeWaiter {
    now: Instant,
    slept: Vec<Duration>,
}

#[cfg(test)]
impl FakeWaiter {
    fn new() -> Self {
        Self { now: Instant::now(), slept: Vec::new() }
    }
}

#[cfg(test)]
impl Waiter for FakeWaiter {
    fn now(&mut self) -> Instant {
        self.now
    }

    fn sleep(&mut self, duration: Duration) {
        self.slept.push(duration);
        self.now += duration;
    }
}

#[test]
fn connect_retries_until_open_or_deadline_and_stops_on_denied() {
    let mut waiter = FakeWaiter::new();
    let deadline = waiter.now + LOOK * 5;
    let mut attempts = 0;
    let opened = connect_with(deadline, &mut waiter, || {
        attempts += 1;
        match attempts {
            1 => Err(io::Error::from_raw_os_error(ERROR_FILE_NOT_FOUND as i32)),
            2 => Err(io::Error::from_raw_os_error(ERROR_PIPE_BUSY as i32)),
            _ => Ok("opened"),
        }
    })
    .unwrap();
    assert_eq!(opened, "opened");
    assert_eq!(waiter.slept, [LOOK, LOOK]);

    let mut waiter = FakeWaiter::new();
    let deadline = waiter.now + LOOK * 3;
    let failure = connect_with(deadline, &mut waiter, || Err::<(), _>(io::Error::from_raw_os_error(ERROR_FILE_NOT_FOUND as i32))).unwrap_err();
    assert!(matches!(failure, Failure::NotOpen), "{failure:?}");
    assert_eq!(waiter.slept, [LOOK, LOOK, LOOK]);

    let mut waiter = FakeWaiter::new();
    let deadline = waiter.now + PLENTY;
    let failure = connect_with(deadline, &mut waiter, || Err::<(), _>(io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32))).unwrap_err();
    assert!(matches!(failure, Failure::Denied), "{failure:?}");
    assert!(waiter.slept.is_empty());
}

#[test]
fn read_line_polls_until_data_or_deadline_and_fails_on_broken() {
    use std::{cell::RefCell, collections::VecDeque};

    let mut waiter = FakeWaiter::new();
    let deadline = Some(waiter.now + POLL * 10);
    let pieces = RefCell::new(VecDeque::from([b"".as_slice(), b"", b"{\"ok\":", b"", b"true}\r\n"]));
    let line = read_line_with(
        deadline,
        &mut waiter,
        || {
            let mut pieces = pieces.borrow_mut();
            if pieces.front().is_some_and(|p| p.is_empty()) {
                pieces.pop_front();
                return Ok(0);
            }
            Ok(pieces.front().map_or(0, |p| p.len() as u32))
        },
        |buf| {
            let piece = pieces.borrow_mut().pop_front().unwrap();
            buf[..piece.len()].copy_from_slice(piece);
            Ok(piece.len())
        },
    )
    .unwrap();
    assert_eq!(line, "{\"ok\":true}");
    assert_eq!(waiter.slept, [POLL, POLL, POLL]);

    let mut waiter = FakeWaiter::new();
    let deadline = Some(waiter.now + POLL * 4);
    let failure = read_line_with(deadline, &mut waiter, || Ok(0), |_| unreachable!()).unwrap_err();
    assert!(matches!(failure, Failure::TimedOut), "{failure:?}");
    assert_eq!(waiter.slept, [POLL, POLL, POLL, POLL]);

    let mut waiter = FakeWaiter::new();
    let failure = read_line_with(Some(waiter.now + PLENTY), &mut waiter, || Err(Failure::Broken), |_| unreachable!()).unwrap_err();
    assert!(matches!(failure, Failure::Broken), "{failure:?}");
    assert!(waiter.slept.is_empty());
}

#[test]
fn main_menu_retries_across_restarts_until_ready_stopped_or_deadline() {
    let mut waiter = FakeWaiter::new();
    let start = waiter.now;
    let deadline = start + Duration::from_secs(3);
    let mut look_deadlines = Vec::new();
    let mut looks = 0;
    let client = main_menu_with(
        deadline,
        &mut waiter,
        || Ok::<(), u32>(()),
        |until| {
            looks += 1;
            look_deadlines.push(until.duration_since(start));
            Ok((looks == 3).then_some("menu"))
        },
    )
    .unwrap();
    assert_eq!(client, "menu");
    assert_eq!(waiter.slept, [MENU_EVERY, MENU_EVERY]);
    assert_eq!(look_deadlines, [MENU_LOOK, MENU_EVERY + MENU_LOOK, MENU_EVERY * 2 + MENU_LOOK]);

    let mut waiter = FakeWaiter::new();
    let stopped = main_menu_with(waiter.now + PLENTY, &mut waiter, || Err(3), |_| Ok(Some("menu")));
    assert_eq!(stopped, Err(NoMainMenu::Stopped(3)));
    assert!(waiter.slept.is_empty());

    let mut waiter = FakeWaiter::new();
    let failed = main_menu_with(waiter.now + PLENTY, &mut waiter, || Ok::<(), u32>(()), |_| Err::<Option<&str>, _>("access denied".into()));
    assert_eq!(failed, Err(NoMainMenu::Failed("access denied".into())));
    assert!(waiter.slept.is_empty());

    let mut waiter = FakeWaiter::new();
    let start = waiter.now;
    let deadline = start + Duration::from_millis(1200);
    let mut capped = Vec::new();
    let timed_out = main_menu_with(
        deadline,
        &mut waiter,
        || Ok::<(), u32>(()),
        |until| {
            capped.push(until.duration_since(start));
            Ok(None::<()>)
        },
    );
    assert_eq!(timed_out, Err(NoMainMenu::TimedOut));
    assert_eq!(waiter.slept, [MENU_EVERY, MENU_EVERY, MENU_EVERY]);
    assert_eq!(capped, [MENU_LOOK, Duration::from_millis(1200), Duration::from_millis(1200), Duration::from_millis(1200)]);
}
