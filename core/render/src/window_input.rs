//! Mouse and keyboard for the framework UI. The game reads input through its
//! window procedure; the framework puts its own in front of it, and keeps a
//! message from the game when the framework UI takes it
//! (ADR framework-draws-its-own-ui): every input message while a modal window
//! is open, the input method's text included, and mouse messages over the
//! framework UI otherwise.
//!
//! Remote control's input (`crate::capabilities::game::input`) comes through here too, as
//! the messages Windows would send ([`inject`]); a message Windows sends
//! itself is first asked whether it hands the cursor back to the player.
use eu4_harmony_core_base::called_by_game;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Condvar, MutexGuard};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The window thread may be waiting on Present, directly or through a
/// producer waiting for device queue capacity. A driver or overlay can
/// synchronously send a window message before Present returns. Dispatch
/// only those messages, outside the lock, leaving posted input for the
/// game. As with a spurious wakeup, recheck the predicate on return.
pub(crate) fn wait_for_worker<'a, T>(wake: &Condvar, guard: MutexGuard<'a, T>, relock: impl FnOnce() -> MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    let (guard, timeout) = wake.wait_timeout(guard, std::time::Duration::from_millis(2)).unwrap_or_else(|e| e.into_inner());
    if !timeout.timed_out() {
        return guard;
    }
    drop(guard);
    let mut msg = std::mem::MaybeUninit::<MSG>::uninit();
    unsafe { PeekMessageW(msg.as_mut_ptr(), std::ptr::null_mut(), 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE) };
    relock()
}

/// What the framework UI hears from the window procedure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Move(f32, f32),
    Down(f32, f32),
    Up(f32, f32),
    /// The wheel turned, in notches (up is positive), with the mouse where
    /// it last moved.
    Wheel(i32),
    Escape,
    /// The game window lost keyboard focus (`WM_KILLFOCUS`): cancel any
    /// in-progress drag or slider capture so controls cannot stick.
    FocusLost,
}

static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
static DETACHED: AtomicBool = AtomicBool::new(false);
static INPUT: WindowInput = WindowInput::new();

pub struct InputHooks {
    pub is_modal: fn() -> bool,
    pub on_event: fn(Event) -> bool,
    pub on_wheel: fn(i16),
}

static HOOKS: std::sync::OnceLock<InputHooks> = std::sync::OnceLock::new();

pub(crate) fn set_hooks(hooks: InputHooks) {
    let _ = HOOKS.set(hooks);
}

pub(crate) fn is_wired() -> bool {
    HOOKS.get().is_some()
}

/// How far the wheel turns in a notch.
const WHEEL_DELTA: i32 = 120;

/// Mouse button bitmasks carried in `wParam` of Win32 mouse messages.
const MK_LBUTTON_MASK: WPARAM = 0x0001;
const MK_RBUTTON_MASK: WPARAM = 0x0002;
const MK_MBUTTON_MASK: WPARAM = 0x0010;
const MK_XBUTTON1_MASK: WPARAM = 0x0020;
const MK_XBUTTON2_MASK: WPARAM = 0x0040;
const XBUTTON1_ID: WPARAM = 1;
const XBUTTON2_ID: WPARAM = 2;

/// What the window procedure should do with a Windows message after the
/// framework UI has been offered its translated event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MessageRoute {
    /// Consume the message and return `0` without passing it to the game.
    Swallow,
    /// Pass IME composition or system key messages to `DefWindowProcW` while a
    /// modal window is open so typed text and shortcuts never reach SDL.
    DefaultProc,
    /// Forward the message to the game's original window procedure.
    ForwardToGame,
}

/// Internal seam between [`WindowInput`] and the Win32 window/framework hooks.
trait WindowOps {
    fn on_real_input(&self, _message: u32, _wparam: WPARAM) {}
    fn filter_real_input(&self, message: u32) -> bool;
    fn is_modal(&self) -> bool;
    fn ui_event(&self, event: Event) -> bool;
    fn on_wheel(&self, delta: i16);
    fn has_capture(&self) -> bool;
    /// Acquires Win32 mouse capture on the game window. Returns `true` when
    /// capture was newly acquired (the window did not already hold capture).
    fn set_capture(&self) -> bool;
    fn release_capture(&self);
    fn def_proc(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn call_original(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
}

/// RAII depth guard for re-entrant flags (`injecting`, `releasing_capture`).
struct DepthGuard<'a>(&'a AtomicU32);

impl<'a> DepthGuard<'a> {
    fn enter(counter: &'a AtomicU32) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self(counter)
    }
}

impl Drop for DepthGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Re-entrancy-safe window-input routing and Win32 capture state machine.
///
/// Each field is updated directly via atomics instead of copy-out/copy-back so
/// synchronous Win32 re-entry (such as `ReleaseCapture()` firing
/// `WM_CAPTURECHANGED` or a UI handler triggering a nested window message) can
/// never have its state transitions overwritten by an enclosing frame.
struct WindowInput {
    /// Precision-touchpad wheel remainder accumulated while a modal window is
    /// open.
    wheel_rest: AtomicI32,
    /// Whether a modal consumed `VK_ESCAPE` on key-down, so its auto-repeats
    /// and matching key-up are swallowed rather than leaking to the in-game
    /// menu.
    escape_swallowed: AtomicBool,
    /// Bitmask of mouse buttons whose press was swallowed by the framework UI,
    /// so their matching button-up messages are swallowed and their `MK_*` bits
    /// are stripped from forwarded mouse messages before SDL can synthesize a
    /// phantom press.
    swallowed_buttons: AtomicUsize,
    /// Whether the current Win32 mouse capture (`SetCapture`) was initiated by
    /// the framework UI rather than the game or an external overlay.
    capture_owned: AtomicBool,
    /// Nesting depth of messages currently being handed over by [`inject`].
    injecting: AtomicU32,
    /// Nesting depth of synchronous `ReleaseCapture()` calls initiated here, so
    /// the re-entrant `WM_CAPTURECHANGED` does not wipe other still-held
    /// suppression flags.
    releasing_capture: AtomicU32,
}

impl WindowInput {
    const fn new() -> Self {
        Self {
            wheel_rest: AtomicI32::new(0),
            escape_swallowed: AtomicBool::new(false),
            swallowed_buttons: AtomicUsize::new(0),
            capture_owned: AtomicBool::new(false),
            injecting: AtomicU32::new(0),
            releasing_capture: AtomicU32::new(0),
        }
    }

    /// Processes a Windows message through framework UI routing, mouse capture
    /// ownership, and `MK_*` flag sanitization.
    fn process_message(&self, ops: &impl WindowOps, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let injected = self.injecting.load(Ordering::Relaxed) > 0;
        if !injected {
            ops.on_real_input(message, wparam);
            if ops.filter_real_input(message) {
                return 0;
            }
        }
        if message == WM_CAPTURECHANGED && self.releasing_capture.load(Ordering::Relaxed) > 0 {
            self.capture_owned.store(false, Ordering::Relaxed);
            return ops.call_original(message, wparam, lparam);
        }
        if matches!(message, WM_KILLFOCUS | WM_CAPTURECHANGED | WM_CANCELMODE) {
            self.escape_swallowed.store(false, Ordering::Relaxed);
            self.swallowed_buttons.store(0, Ordering::Relaxed);
            let _ = ops.ui_event(Event::FocusLost);
            if !injected {
                if message == WM_CAPTURECHANGED {
                    self.capture_owned.store(false, Ordering::Relaxed);
                } else {
                    self.release_owned_capture(ops);
                }
            }
            return ops.call_original(message, wparam, lparam);
        }
        if wparam == 0x1b {
            if message == WM_KEYDOWN && self.escape_swallowed.load(Ordering::Relaxed) {
                return 0;
            }
            if message == WM_KEYUP && self.escape_swallowed.swap(false, Ordering::Relaxed) {
                return 0;
            }
        }

        let modal_before = ops.is_modal();
        let event = self.translate_message(message, wparam, lparam, modal_before);
        let (taken, modal_after) = match event {
            Some(e) => (ops.ui_event(e), ops.is_modal()),
            None => (false, modal_before),
        };

        if is_mouse_button_up(message) {
            let mask = mouse_button_mask(message, wparam);
            let route = if mask != 0 && (self.swallowed_buttons.fetch_and(!mask, Ordering::Relaxed) & mask) != 0 {
                MessageRoute::Swallow
            } else {
                MessageRoute::ForwardToGame
            };
            if !injected && self.swallowed_buttons.load(Ordering::Relaxed) == 0 {
                self.release_owned_capture(ops);
            }
            return self.finish_route(ops, route, message, wparam, lparam);
        }

        let route = route_message(message, taken, modal_after);
        if message == WM_KEYDOWN && wparam == 0x1b && route == MessageRoute::Swallow {
            self.escape_swallowed.store(true, Ordering::Relaxed);
        }
        if is_mouse_button_down(message) {
            let mask = mouse_button_mask(message, wparam);
            if route == MessageRoute::Swallow {
                if mask != 0 {
                    self.swallowed_buttons.fetch_or(mask, Ordering::Relaxed);
                }
                // Only mark capture as framework-owned when the window did not
                // already hold capture (e.g. SDL mid-drag), so releasing our
                // button does not prematurely drop the game's capture.
                if !injected && ops.set_capture() {
                    self.capture_owned.store(true, Ordering::Relaxed);
                }
            } else if mask != 0 {
                // A fresh game-bound press for this button proves any prior
                // swallowed bit was orphaned (e.g. released outside the window).
                self.swallowed_buttons.fetch_and(!mask, Ordering::Relaxed);
            }
        }
        self.finish_route(ops, route, message, wparam, lparam)
    }

    /// Processes a synthetic remote-control message as if Windows sent it,
    /// without handing real-input cursor ownership back or toggling capture.
    fn inject(&self, ops: &impl WindowOps, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let _guard = DepthGuard::enter(&self.injecting);
        self.process_message(ops, message, wparam, lparam)
    }

    fn release_owned_capture(&self, ops: &impl WindowOps) {
        if self.capture_owned.swap(false, Ordering::Relaxed) && ops.has_capture() {
            let _guard = DepthGuard::enter(&self.releasing_capture);
            ops.release_capture();
        }
    }

    fn translate_message(&self, message: u32, wparam: WPARAM, lparam: LPARAM, modal: bool) -> Option<Event> {
        match message {
            WM_MOUSEMOVE => Some(Event::Move(position(lparam).0, position(lparam).1)),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => Some(Event::Down(position(lparam).0, position(lparam).1)),
            WM_LBUTTONUP => Some(Event::Up(position(lparam).0, position(lparam).1)),
            WM_MOUSEWHEEL => {
                let mut rest = if modal { self.wheel_rest.load(Ordering::Relaxed) } else { 0 };
                let turned = notches(&mut rest, (wparam >> 16) as u16 as i16 as i32);
                self.wheel_rest.store(rest, Ordering::Relaxed);
                (turned != 0).then_some(Event::Wheel(turned))
            }
            WM_KEYDOWN if wparam == 0x1b => Some(Event::Escape),
            _ => None,
        }
    }

    fn finish_route(&self, ops: &impl WindowOps, route: MessageRoute, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match route {
            MessageRoute::Swallow => 0,
            MessageRoute::DefaultProc => ops.def_proc(message, wparam, lparam),
            MessageRoute::ForwardToGame => {
                if message == WM_MOUSEWHEEL {
                    ops.on_wheel((wparam >> 16) as u16 as i16);
                }
                let forwarded_wparam = sanitize_forwarded_wparam(message, wparam, self.swallowed_buttons.load(Ordering::Relaxed));
                ops.call_original(message, forwarded_wparam, lparam)
            }
        }
    }
}

/// The whole notches the wheel turned, `delta` in [`WHEEL_DELTA`]ths of one,
/// with what `rest` kept of a notch; `rest` keeps what is left. A turn the
/// other way starts from nothing.
fn notches(rest: &mut i32, delta: i32) -> i32 {
    if rest.signum() * delta.signum() < 0 {
        *rest = 0;
    }
    let turned = *rest + delta;
    *rest = turned % WHEEL_DELTA;
    turned / WHEEL_DELTA
}

/// Decides whether `message` is swallowed, sent to `DefWindowProcW`, or
/// forwarded to the game's window procedure.
fn route_message(message: u32, taken: bool, modal: bool) -> MessageRoute {
    // System key shortcuts (such as Alt+F4 or Alt+Space) stay responsive via
    // DefWindowProcW while a modal is open, without leaking to game hotkeys.
    if modal && matches!(message, WM_SYSKEYDOWN | WM_SYSKEYUP) {
        return MessageRoute::DefaultProc;
    }
    // Text the input method makes would reach the game's edit box through
    // SDL: Windows' own handling turns it into characters, which the modal
    // window keeps as it keeps typed ones.
    if modal && matches!(message, WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION | WM_IME_CHAR) {
        return MessageRoute::DefaultProc;
    }
    // Key-up and non-swallowed mouse-up messages are forwarded even while a
    // modal is open so keys/buttons held before the modal appeared never stick
    // inside SDL. Escape key-up and swallowed button releases are handled in
    // `WindowInput::process_message`.
    let modal_swallowed = matches!(
        message,
        WM_LBUTTONDOWN
            | WM_LBUTTONDBLCLK
            | WM_RBUTTONDOWN
            | WM_RBUTTONDBLCLK
            | WM_MBUTTONDOWN
            | WM_MBUTTONDBLCLK
            | WM_XBUTTONDOWN
            | WM_XBUTTONDBLCLK
            | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL
            | WM_KEYDOWN
            | WM_CHAR
            | WM_UNICHAR
    );
    if taken || (modal && modal_swallowed) {
        return MessageRoute::Swallow;
    }
    MessageRoute::ForwardToGame
}

fn position(lparam: LPARAM) -> (f32, f32) {
    ((lparam & 0xffff) as i16 as f32, ((lparam >> 16) & 0xffff) as i16 as f32)
}

fn mouse_button_mask(message: u32, wparam: WPARAM) -> WPARAM {
    match message {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP => MK_LBUTTON_MASK,
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_RBUTTONUP => MK_RBUTTON_MASK,
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_MBUTTONUP => MK_MBUTTON_MASK,
        WM_XBUTTONDOWN | WM_XBUTTONDBLCLK | WM_XBUTTONUP => match (wparam >> 16) & 0xffff {
            XBUTTON1_ID => MK_XBUTTON1_MASK,
            XBUTTON2_ID => MK_XBUTTON2_MASK,
            _ => 0,
        },
        _ => 0,
    }
}

fn is_mouse_button_down(message: u32) -> bool {
    matches!(
        message,
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_XBUTTONDOWN | WM_XBUTTONDBLCLK
    )
}

fn is_mouse_button_up(message: u32) -> bool {
    matches!(message, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP)
}

/// Strips `MK_*` flags of buttons currently swallowed by the framework UI from
/// forwarded mouse messages so SDL 2.0.4's `WIN_CheckWParamMouseButtons` does
/// not synthesize a phantom press during a 1 px mouse move before button-up.
fn sanitize_forwarded_wparam(message: u32, wparam: WPARAM, swallowed_buttons: WPARAM) -> WPARAM {
    if swallowed_buttons != 0 && (message == WM_MOUSEMOVE || is_mouse_button_down(message) || is_mouse_button_up(message)) {
        wparam & !swallowed_buttons
    } else {
        wparam
    }
}

struct LiveWindow(HWND);

impl WindowOps for LiveWindow {
    fn on_real_input(&self, message: u32, wparam: WPARAM) {
        eu4_harmony_core_native::probes::input_pumped(message, wparam);
    }

    fn filter_real_input(&self, message: u32) -> bool {
        eu4_harmony_core_base::guarded("input from Windows", || super::input::real(message))
    }

    fn is_modal(&self) -> bool {
        HOOKS.get().is_some_and(|h| (h.is_modal)())
    }

    fn ui_event(&self, event: Event) -> bool {
        match HOOKS.get() {
            Some(h) => eu4_harmony_core_base::guarded("framework UI input", || (h.on_event)(event)),
            None => false,
        }
    }

    fn on_wheel(&self, delta: i16) {
        eu4_harmony_core_base::guarded("wheel reversal reset", || {
            if let Some(h) = HOOKS.get() {
                (h.on_wheel)(delta);
            }
        });
    }

    fn has_capture(&self) -> bool {
        unsafe { GetCapture() == self.0 }
    }

    fn set_capture(&self) -> bool {
        unsafe { SetCapture(self.0) != self.0 }
    }

    fn release_capture(&self) {
        unsafe {
            ReleaseCapture();
        }
    }

    fn def_proc(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(self.0, message, wparam, lparam) }
    }

    fn call_original(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        super::drawing::note_forwarded_input(message, wparam, lparam);
        unsafe {
            let original: WNDPROC = std::mem::transmute(ORIGINAL.load(Ordering::Acquire));
            CallWindowProcW(original, self.0, message, wparam, lparam)
        }
    }
}

#[called_by_game]
unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if DETACHED.load(Ordering::Acquire) {
        let original = ORIGINAL.load(Ordering::Acquire);
        if original != 0 {
            let proc_fn: WNDPROC = std::mem::transmute(original);
            return CallWindowProcW(proc_fn, window, message, wparam, lparam);
        }
        return DefWindowProcW(window, message, wparam, lparam);
    }
    INPUT.process_message(&LiveWindow(window), message, wparam, lparam)
}

/// The class of the game's window, SDL's.
const GAME_CLASS: &str = "SDL_app";

/// Whether `window` is of the game's class.
unsafe fn of_game_class(window: HWND) -> bool {
    let mut class = [0u16; 64];
    let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
    len > 0 && String::from_utf16_lossy(&class[..len as usize]) == GAME_CLASS
}

struct FoundWindows {
    game: HWND,
    fallback: HWND,
}

/// The game's window: prefers an unowned window of this process with the game's
/// `"SDL_app"` class (visible, or hidden in an unattended run), falling back to
/// any visible unowned window of this process only if no `"SDL_app"` window is
/// found.
#[called_by_game]
unsafe extern "system" fn find(window: HWND, found: LPARAM) -> BOOL {
    let mut process = 0;
    GetWindowThreadProcessId(window, &mut process);
    if process != GetCurrentProcessId() || !GetWindow(window, GW_OWNER).is_null() {
        return 1;
    }
    let visible = IsWindowVisible(window) != 0;
    let is_game = of_game_class(window);
    let out = &mut *(found as *mut FoundWindows);
    if is_game && (visible || eu4_harmony_core_base::unattended()) {
        out.game = window;
        return 0;
    }
    if visible && out.fallback.is_null() {
        out.fallback = window;
    }
    1
}

/// The game's window, once the framework's procedure is in front of the
/// game's.
pub fn window() -> Option<HWND> {
    eu4_harmony_core_base::game_window()
}

/// Hands the window procedure a message as Windows would send it, on the
/// main thread: the framework UI has it first, then the game. False before
/// the procedure is in place.
pub fn inject(message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    if DETACHED.load(Ordering::Acquire) {
        return false;
    }
    let Some(window) = window() else { return false };
    INPUT.inject(&LiveWindow(window), message, wparam, lparam);
    true
}

/// Outcome of detaching the framework window procedure at shutdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetachOutcome {
    /// Already detached earlier (for example before `CApplication::Restart`).
    AlreadyDetached,
    /// No window procedure had been attached.
    NotAttached,
    /// The game window was already destroyed before detaching.
    WindowGone,
    /// Restored the original `GWLP_WNDPROC` because ours was still topmost.
    Restored,
    /// Another subclass (for example Steam Overlay) sits above ours, so
    /// `GWLP_WNDPROC` was left untouched and our procedure switched to direct
    /// passthrough so the external chain stays intact.
    PassthroughOnly,
}

fn plan_detach(current: isize, ours: isize, original: isize) -> DetachOutcome {
    if original == 0 {
        DetachOutcome::NotAttached
    } else if current == 0 {
        DetachOutcome::WindowGone
    } else if current == ours {
        DetachOutcome::Restored
    } else if current == original {
        DetachOutcome::AlreadyDetached
    } else {
        DetachOutcome::PassthroughOnly
    }
}

/// Switches the framework window procedure into direct passthrough before
/// window destruction and restores `GWLP_WNDPROC` when ours is still topmost.
/// Idempotent across restart and normal exit, and never overwrites an external
/// subclass layered above ours (such as Steam Overlay's input hook).
pub fn detach() -> DetachOutcome {
    if DETACHED.swap(true, Ordering::AcqRel) {
        return DetachOutcome::AlreadyDetached;
    }
    INPUT.escape_swallowed.store(false, Ordering::Relaxed);
    INPUT.swallowed_buttons.store(0, Ordering::Relaxed);
    let held_capture = INPUT.capture_owned.swap(false, Ordering::AcqRel);
    let original = ORIGINAL.load(Ordering::Acquire);
    let Some(window) = window() else {
        return DetachOutcome::NotAttached;
    };
    if unsafe { IsWindow(window) } == 0 {
        return DetachOutcome::WindowGone;
    }
    if held_capture && unsafe { GetCapture() } == window {
        unsafe { ReleaseCapture() };
    }
    let ours = procedure as *const () as isize;
    let current = unsafe { GetWindowLongPtrW(window, GWLP_WNDPROC) };
    let outcome = plan_detach(current, ours, original);
    match outcome {
        DetachOutcome::Restored => {
            if unsafe { SetWindowLongPtrW(window, GWLP_WNDPROC, original) } != 0 {
                log!("framework UI: restored original window procedure for {window:?}");
                DetachOutcome::Restored
            } else {
                log!("framework UI: SetWindowLongPtrW restore failed for {window:?}: {}; staying in passthrough", std::io::Error::last_os_error());
                DetachOutcome::PassthroughOnly
            }
        }
        DetachOutcome::PassthroughOnly => {
            log!("framework UI: left external window subclass intact for {window:?}; switched to passthrough");
            DetachOutcome::PassthroughOnly
        }
        other => other,
    }
}

/// Puts the framework's window procedure in front of the game's, once the
/// game has its window. Returns whether it is in place.
pub(super) fn attach() -> bool {
    if DETACHED.load(Ordering::Acquire) {
        return false;
    }
    if eu4_harmony_core_base::game_window().is_some() {
        return true;
    }
    let mut found = FoundWindows { game: std::ptr::null_mut(), fallback: std::ptr::null_mut() };
    unsafe { EnumWindows(Some(find), &mut found as *mut FoundWindows as LPARAM) };
    let used_fallback = found.game.is_null() && !found.fallback.is_null();
    let window = if !found.game.is_null() { found.game } else { found.fallback };
    if window.is_null() {
        return false;
    }
    // The game's procedure is known before a message can reach ours.
    let game = unsafe { GetWindowLongPtrW(window, GWLP_WNDPROC) };
    if game == 0 {
        log_once!("framework UI: GetWindowLongPtrW(GWLP_WNDPROC) failed for {window:?}: {}", std::io::Error::last_os_error());
        return false;
    }
    ORIGINAL.store(game, Ordering::Release);
    let previous = unsafe { SetWindowLongPtrW(window, GWLP_WNDPROC, procedure as *const () as isize) };
    if previous == 0 {
        log_once!("framework UI: SetWindowLongPtrW(GWLP_WNDPROC) failed for {window:?}: {}", std::io::Error::last_os_error());
        return false;
    }
    ORIGINAL.store(previous, Ordering::Release);
    eu4_harmony_core_base::set_game_window(window);
    if used_fallback {
        log!("framework UI: input attached to fallback window {window:?} (SDL_app window not found)");
    } else {
        log!("framework UI: input attached to window {window:?}");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Outcome {
        DefProc(u32, WPARAM, LPARAM),
        Original(u32, WPARAM, LPARAM),
    }

    type EventHook<'a> = Box<dyn FnMut(&FakeWindow<'a>, Event) -> bool + 'a>;

    struct FakeWindow<'a> {
        input: &'a WindowInput,
        modal: Cell<bool>,
        captured: Cell<bool>,
        filter_real: Cell<bool>,
        reenter_on_release: Cell<bool>,
        set_capture_calls: Cell<usize>,
        release_capture_calls: Cell<usize>,
        filter_calls: Cell<usize>,
        events: RefCell<Vec<Event>>,
        wheels: RefCell<Vec<i16>>,
        routed: RefCell<Vec<Outcome>>,
        on_event: RefCell<Option<EventHook<'a>>>,
    }

    impl<'a> FakeWindow<'a> {
        fn new(input: &'a WindowInput) -> Self {
            Self {
                input,
                modal: Cell::new(false),
                captured: Cell::new(false),
                filter_real: Cell::new(false),
                reenter_on_release: Cell::new(true),
                set_capture_calls: Cell::new(0),
                release_capture_calls: Cell::new(0),
                filter_calls: Cell::new(0),
                events: RefCell::new(Vec::new()),
                wheels: RefCell::new(Vec::new()),
                routed: RefCell::new(Vec::new()),
                on_event: RefCell::new(None),
            }
        }

        fn set_on_event(&self, hook: impl FnMut(&FakeWindow<'a>, Event) -> bool + 'a) {
            *self.on_event.borrow_mut() = Some(Box::new(hook));
        }

        fn send(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            self.input.process_message(self, message, wparam, lparam)
        }

        fn inject(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            self.input.inject(self, message, wparam, lparam)
        }

        fn take_routed(&self) -> Vec<Outcome> {
            std::mem::take(&mut *self.routed.borrow_mut())
        }

        fn take_events(&self) -> Vec<Event> {
            std::mem::take(&mut *self.events.borrow_mut())
        }
    }

    impl WindowOps for FakeWindow<'_> {
        fn filter_real_input(&self, _message: u32) -> bool {
            self.filter_calls.set(self.filter_calls.get() + 1);
            self.filter_real.get()
        }

        fn is_modal(&self) -> bool {
            self.modal.get()
        }

        fn ui_event(&self, event: Event) -> bool {
            self.events.borrow_mut().push(event);
            let hook = self.on_event.borrow_mut().take();
            match hook {
                Some(mut f) => {
                    let taken = f(self, event);
                    *self.on_event.borrow_mut() = Some(f);
                    taken
                }
                None => false,
            }
        }

        fn on_wheel(&self, delta: i16) {
            self.wheels.borrow_mut().push(delta);
        }

        fn has_capture(&self) -> bool {
            self.captured.get()
        }

        fn set_capture(&self) -> bool {
            self.set_capture_calls.set(self.set_capture_calls.get() + 1);
            !self.captured.replace(true)
        }

        fn release_capture(&self) {
            self.release_capture_calls.set(self.release_capture_calls.get() + 1);
            self.captured.set(false);
            if self.reenter_on_release.get() {
                self.input.process_message(self, WM_CAPTURECHANGED, 0, 0);
            }
        }

        fn def_proc(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            self.routed.borrow_mut().push(Outcome::DefProc(message, wparam, lparam));
            11
        }

        fn call_original(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            self.routed.borrow_mut().push(Outcome::Original(message, wparam, lparam));
            22
        }
    }

    fn wheel_wparam(delta: i16) -> WPARAM {
        ((delta as u16) as WPARAM) << 16
    }

    #[test]
    fn wheel_accumulates_fractions_only_while_modal_and_notifies_game_only_when_forwarded() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.modal.set(true);

        // Precision touchpad turns up, then reverses direction, then whole mouse notches.
        for delta in [40i16, 40, 30, 60, 8, -60, -60, 120, -360, -130] {
            assert_eq!(win.send(WM_MOUSEWHEEL, wheel_wparam(delta), 0), 0);
        }
        assert_eq!(win.take_events(), vec![Event::Wheel(1), Event::Wheel(-1), Event::Wheel(1), Event::Wheel(-3), Event::Wheel(-1)]);
        assert!(win.take_routed().is_empty());
        assert!(win.wheels.borrow().is_empty());

        // Closing the modal clears stale remainder and forwards unconsumed wheels to the game.
        win.modal.set(false);
        assert_eq!(win.send(WM_MOUSEWHEEL, wheel_wparam(60), 0), 22);
        assert!(win.take_events().is_empty());
        assert_eq!(*win.wheels.borrow(), vec![60]);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_MOUSEWHEEL, wheel_wparam(60), 0)]);

        // Re-opening the modal starts from the 60 carried from the previous turn and fires a notch on +60.
        win.modal.set(true);
        assert_eq!(win.send(WM_MOUSEWHEEL, wheel_wparam(60), 0), 0);
        assert_eq!(win.take_events(), vec![Event::Wheel(1)]);
    }

    #[test]
    fn modal_routing_swallows_input_defers_ime_and_syskeys_and_forwards_unconsumed_releases() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.modal.set(true);

        for msg in [WM_KEYDOWN, WM_CHAR, WM_UNICHAR, WM_MOUSEHWHEEL] {
            assert_eq!(win.send(msg, 0x41, 0), 0);
        }
        assert!(win.take_routed().is_empty());

        for msg in [WM_SYSKEYDOWN, WM_SYSKEYUP, WM_IME_STARTCOMPOSITION, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_CHAR] {
            assert_eq!(win.send(msg, 0, 0), 11);
        }
        assert_eq!(
            win.take_routed(),
            vec![
                Outcome::DefProc(WM_SYSKEYDOWN, 0, 0),
                Outcome::DefProc(WM_SYSKEYUP, 0, 0),
                Outcome::DefProc(WM_IME_STARTCOMPOSITION, 0, 0),
                Outcome::DefProc(WM_IME_COMPOSITION, 0, 0),
                Outcome::DefProc(WM_IME_ENDCOMPOSITION, 0, 0),
                Outcome::DefProc(WM_IME_CHAR, 0, 0),
            ]
        );

        // Releases without a prior swallowed press still reach SDL so held inputs cannot stick.
        for msg in [WM_KEYUP, WM_LBUTTONUP, WM_RBUTTONUP, WM_MBUTTONUP] {
            assert_eq!(win.send(msg, 0, 0), 22);
        }
        assert_eq!(
            win.take_routed(),
            vec![
                Outcome::Original(WM_KEYUP, 0, 0),
                Outcome::Original(WM_LBUTTONUP, 0, 0),
                Outcome::Original(WM_RBUTTONUP, 0, 0),
                Outcome::Original(WM_MBUTTONUP, 0, 0),
            ]
        );

        // Unconsumed mouse moves reach the game; consumed ones are swallowed.
        assert_eq!(win.send(WM_MOUSEMOVE, 0, 0), 22);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_MOUSEMOVE, 0, 0)]);

        win.set_on_event(|_, _| true);
        assert_eq!(win.send(WM_MOUSEMOVE, 0, 0), 0);
        assert!(win.take_routed().is_empty());

        // Outside a modal, IME messages go straight to the game.
        win.modal.set(false);
        win.set_on_event(|_, _| false);
        for msg in [WM_IME_STARTCOMPOSITION, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_CHAR] {
            assert_eq!(win.send(msg, 0, 0), 22);
        }
        assert_eq!(win.take_routed().len(), 4);
    }

    #[test]
    fn escape_closing_modal_swallows_repeats_and_matching_key_up_until_released_or_focus_lost() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.modal.set(true);
        win.set_on_event(|w, e| {
            if e == Event::Escape && w.modal.get() {
                w.modal.set(false);
                return true;
            }
            false
        });

        // First Escape closes the modal and is swallowed.
        assert_eq!(win.send(WM_KEYDOWN, 0x1b, 0), 0);
        assert!(win.take_routed().is_empty());
        assert_eq!(win.take_events(), vec![Event::Escape]);

        // Auto-repeat before release stays swallowed without invoking the UI handler.
        assert_eq!(win.send(WM_KEYDOWN, 0x1b, 1 << 30), 0);
        assert!(win.take_events().is_empty());
        assert!(win.take_routed().is_empty());

        // Matching key-up is swallowed and clears suppression.
        assert_eq!(win.send(WM_KEYUP, 0x1b, 0), 0);
        assert!(win.take_routed().is_empty());

        // Next Escape reaches the game (e.g. to close the in-game menu).
        assert_eq!(win.send(WM_KEYDOWN, 0x1b, 0), 22);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_KEYDOWN, 0x1b, 0)]);

        // Focus loss cancels pending Escape and button suppressions and releases owned capture.
        win.modal.set(true);
        win.set_on_event(|_, _| true);
        assert_eq!(win.send(WM_KEYDOWN, 0x1b, 0), 0);
        assert_eq!(win.send(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0), 0);
        assert!(win.captured.get());
        win.take_events();
        win.take_routed();

        assert_eq!(win.send(WM_KILLFOCUS, 0, 0), 22);
        assert_eq!(win.take_events(), vec![Event::FocusLost]);
        assert!(!win.captured.get());
        assert_eq!(win.release_capture_calls.get(), 1);
        // Synchronous WM_CAPTURECHANGED from ReleaseCapture and WM_KILLFOCUS both reached original.
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_CAPTURECHANGED, 0, 0), Outcome::Original(WM_KILLFOCUS, 0, 0)]);
        // Escape key-up now reaches the game because WM_KILLFOCUS cleared suppression.
        assert_eq!(win.send(WM_KEYUP, 0x1b, 0), 22);
    }

    #[test]
    fn closing_modal_on_down_strips_swallowed_mouse_bits_and_tracks_capture_through_release() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.modal.set(true);
        win.set_on_event(|w, e| {
            if matches!(e, Event::Down(_, _)) {
                w.modal.set(false);
                return true;
            }
            false
        });

        // Clicking Save/Close closes the modal on WM_LBUTTONDOWN and acquires capture.
        assert_eq!(win.send(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0), 0);
        assert!(win.captured.get());
        assert_eq!(win.set_capture_calls.get(), 1);
        assert!(win.take_routed().is_empty());

        // 1 px move and pre-modal right-button release reach SDL with MK_LBUTTON stripped.
        assert_eq!(win.send(WM_MOUSEMOVE, MK_LBUTTON_MASK | MK_RBUTTON_MASK, 0), 22);
        assert_eq!(win.send(WM_RBUTTONUP, MK_LBUTTON_MASK, 0), 22);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_MOUSEMOVE, MK_RBUTTON_MASK, 0), Outcome::Original(WM_RBUTTONUP, 0, 0),]);
        // Capture stays held while left button is still swallowed.
        assert!(win.captured.get());

        // Matching left-button release is swallowed and releases capture.
        assert_eq!(win.send(WM_LBUTTONUP, 0, 0), 0);
        assert!(!win.captured.get());
        assert_eq!(win.release_capture_calls.get(), 1);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_CAPTURECHANGED, 0, 0)]);

        // Side buttons are swallowed while a modal is open and paired on release.
        win.modal.set(true);
        let x1 = XBUTTON1_ID << 16;
        assert_eq!(win.send(WM_XBUTTONDOWN, x1 | MK_XBUTTON1_MASK, 0), 0);
        assert!(win.captured.get());
        assert_eq!(win.send(WM_XBUTTONUP, x1, 0), 0);
        assert!(!win.captured.get());
        win.take_routed();

        // An orphaned swallowed bit (released outside window without capture) clears on next press.
        win.reenter_on_release.set(false);
        win.modal.set(true);
        assert_eq!(win.send(WM_RBUTTONDOWN, MK_RBUTTON_MASK, 0), 0);
        win.modal.set(false);
        assert_eq!(win.send(WM_RBUTTONDOWN, MK_RBUTTON_MASK, 0), 22);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_RBUTTONDOWN, MK_RBUTTON_MASK, 0)]);
    }

    #[test]
    fn synchronous_capturechanged_on_our_release_preserves_other_swallowed_flags_while_external_clears_them() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.modal.set(true);
        win.set_on_event(|_, e| matches!(e, Event::Down(_, _) | Event::Escape));

        // Hold both Escape and left mouse button swallowed.
        assert_eq!(win.send(WM_KEYDOWN, 0x1b, 0), 0);
        assert_eq!(win.send(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0), 0);
        assert!(win.captured.get());
        win.take_events();
        win.take_routed();

        // Releasing left button calls ReleaseCapture() -> synchronous WM_CAPTURECHANGED.
        // That re-entrant message must NOT emit FocusLost or clear Escape suppression.
        assert_eq!(win.send(WM_LBUTTONUP, 0, 0), 0);
        assert!(!win.captured.get());
        assert_eq!(win.take_events(), vec![Event::Up(0.0, 0.0)]);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_CAPTURECHANGED, 0, 0)]);

        // Escape key-up is still swallowed because ReleaseCapture did not wipe it.
        assert_eq!(win.send(WM_KEYUP, 0x1b, 0), 0);
        assert!(win.take_routed().is_empty());

        // Now trigger an external WM_CAPTURECHANGED (e.g. another window stole capture).
        assert_eq!(win.send(WM_KEYDOWN, 0x1b, 0), 0);
        assert_eq!(win.send(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0), 0);
        win.take_events();
        win.take_routed();

        assert_eq!(win.send(WM_CAPTURECHANGED, 0, 0), 22);
        assert_eq!(win.take_events(), vec![Event::FocusLost]);
        assert_eq!(win.take_routed(), vec![Outcome::Original(WM_CAPTURECHANGED, 0, 0)]);
        // External capture loss cleared Escape suppression so WM_KEYUP forwards to game.
        assert_eq!(win.send(WM_KEYUP, 0x1b, 0), 22);
    }

    #[test]
    fn reentrant_message_inside_ui_handler_is_not_overwritten_by_enclosing_call() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.modal.set(true);
        win.set_on_event(|w, e| {
            if matches!(e, Event::Move(_, _)) {
                // Simulate a synchronous nested Escape message arriving while the UI handles Move.
                w.send(WM_KEYDOWN, 0x1b, 0);
            }
            false
        });

        assert_eq!(win.send(WM_MOUSEMOVE, 0, 0), 22);
        // The nested Escape suppression must survive the outer WM_MOUSEMOVE returning.
        assert_eq!(win.send(WM_KEYUP, 0x1b, 0), 0);
    }

    #[test]
    fn injected_messages_bypass_real_input_filter_and_win32_capture() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.filter_real.set(true);
        win.modal.set(true);

        // Real input is intercepted by the filter before reaching routing.
        assert_eq!(win.send(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0), 0);
        assert_eq!(win.filter_calls.get(), 1);
        assert!(win.take_events().is_empty());

        // Injected input bypasses filter_real_input and Win32 SetCapture/ReleaseCapture,
        // while still routing through framework UI and button pairing.
        assert_eq!(win.inject(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0), 0);
        assert_eq!(win.filter_calls.get(), 1);
        assert_eq!(win.set_capture_calls.get(), 0);
        assert!(!win.captured.get());
        assert_eq!(win.take_events(), vec![Event::Down(0.0, 0.0)]);

        assert_eq!(win.inject(WM_LBUTTONUP, 0, 0), 0);
        assert_eq!(win.release_capture_calls.get(), 0);
        assert!(win.take_routed().is_empty());

        // After inject returns, real input filtering is active again.
        assert_eq!(win.send(WM_MOUSEMOVE, 0, 0), 0);
        assert_eq!(win.filter_calls.get(), 2);

        // Nested inject preserves injecting depth until the outermost inject exits.
        win.set_on_event(|w, e| {
            if matches!(e, Event::Move(_, _)) {
                w.inject(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0);
            }
            false
        });
        assert_eq!(win.inject(WM_MOUSEMOVE, 0, 0), 22);
        assert_eq!(win.filter_calls.get(), 2, "neither outer nor nested inject should invoke real-input filter");
        assert_eq!(win.set_capture_calls.get(), 0);
        assert_eq!(win.send(WM_MOUSEMOVE, 0, 0), 0);
        assert_eq!(win.filter_calls.get(), 3, "outer inject restored injecting depth to 0");

        // Non-modal UI consuming Event::Wheel swallows the message without calling on_wheel.
        win.filter_real.set(false);
        win.modal.set(false);
        win.wheels.borrow_mut().clear();
        win.set_on_event(|_, e| matches!(e, Event::Wheel(_)));
        assert_eq!(win.send(WM_MOUSEWHEEL, wheel_wparam(120), 0), 0);
        assert!(win.wheels.borrow().is_empty());
    }

    #[test]
    fn existing_game_capture_is_not_claimed_or_released_by_swallowed_button() {
        let input = WindowInput::new();
        let win = FakeWindow::new(&input);
        win.modal.set(true);
        // Simulate SDL already holding mouse capture mid-drag before our UI swallows a button.
        win.captured.set(true);

        assert_eq!(win.send(WM_LBUTTONDOWN, MK_LBUTTON_MASK, 0), 0);
        assert_eq!(win.set_capture_calls.get(), 1);
        assert!(win.captured.get());

        // Releasing our swallowed button must not drop the game's pre-existing capture.
        assert_eq!(win.send(WM_LBUTTONUP, 0, 0), 0);
        assert_eq!(win.release_capture_calls.get(), 0);
        assert!(win.captured.get());
    }

    #[test]
    fn detach_plan_preserves_external_subclasses_layered_above_ours() {
        assert_eq!(plan_detach(0x2000, 0x2000, 0), DetachOutcome::NotAttached);
        assert_eq!(plan_detach(0, 0x2000, 0x1000), DetachOutcome::WindowGone);
        assert_eq!(plan_detach(0x2000, 0x2000, 0x1000), DetachOutcome::Restored);
        assert_eq!(plan_detach(0x1000, 0x2000, 0x1000), DetachOutcome::AlreadyDetached);
        assert_eq!(plan_detach(0x3000, 0x2000, 0x1000), DetachOutcome::PassthroughOnly);
    }
}
