use super::*;
pub(super) fn high_res_timer() -> isize {
    use windows_sys::Win32::System::Threading::{CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS};
    thread_local! {
        static TIMER: isize = unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS) } as isize;
    }
    TIMER.with(|t| *t)
}

pub(super) fn wait_for_frame_cap(until: Instant) {
    use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{SetWaitableTimer, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, PeekMessageW, MSG, PM_NOREMOVE, QS_SENDMESSAGE};
    while let Some(remaining) = until.checked_duration_since(Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        let timer = high_res_timer();
        if timer == 0 {
            std::thread::sleep(remaining.min(Duration::from_millis(1)));
            continue;
        }
        let due = -((remaining.as_nanos() as i64 / 100).max(1));
        let ok = unsafe { SetWaitableTimer(timer as _, &due, 0, None, std::ptr::null(), 0) } != 0;
        if !ok {
            std::thread::sleep(remaining.min(Duration::from_millis(1)));
            continue;
        }
        let handle = timer as HANDLE;
        let result = unsafe { MsgWaitForMultipleObjectsEx(1, &handle, INFINITE, QS_SENDMESSAGE, 0) };
        if result == WAIT_OBJECT_0 + 1 {
            // Dispatch incoming synchronous `SendMessage` traffic (DWM,
            // activation, DPI/display changes) without dequeuing posted input
            // or breaking the frame-rate cap early.
            let mut msg = std::mem::MaybeUninit::<MSG>::zeroed();
            let _ = unsafe { PeekMessageW(msg.as_mut_ptr(), std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
        }
    }
}

pub(super) static MAIN_WAKE_EVENT: OnceLock<isize> = OnceLock::new();

pub(super) fn main_wake_event() -> isize {
    *MAIN_WAKE_EVENT.get_or_init(|| unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) as isize })
}

pub fn wake_main_loop() {
    let wake = main_wake_event();
    if wake != 0 {
        unsafe { windows_sys::Win32::System::Threading::SetEvent(wake as _) };
    }
}

pub(super) fn wait_for_frame_deadline(until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake {
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{SetWaitableTimer, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT, QS_HOTKEY, QS_KEY, QS_MOUSEBUTTON, QS_SENDMESSAGE,
    };
    let timer = high_res_timer();
    let (wake_mask, wait_flags) = match wake_mode {
        MsgWakeMode::AllInput => (QS_ALLINPUT, MWMO_INPUTAVAILABLE),
        MsgWakeMode::DiscreteInputOnly => (QS_KEY | QS_MOUSEBUTTON | QS_HOTKEY | QS_SENDMESSAGE, 0),
    };
    while Instant::now() < until {
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let idle_event = WORLD_EXECUTOR.pending_progress_event();
        let due = -((remaining.as_nanos() as i64 / 100).max(1));
        let armed = timer != 0 && unsafe { SetWaitableTimer(timer as _, &due, 0, None, std::ptr::null(), 0) } != 0;
        let mut handles: [windows_sys::Win32::Foundation::HANDLE; 3] = [std::ptr::null_mut(); 3];
        let mut count = 0;
        for handle in [if armed { timer } else { 0 }, main_wake_event(), idle_event] {
            if handle != 0 {
                handles[count] = handle as _;
                count += 1;
            }
        }
        let timeout = if armed { INFINITE } else { remaining.as_nanos().div_ceil(1_000_000).min((INFINITE - 1) as u128) as u32 };
        let result = unsafe { MsgWaitForMultipleObjectsEx(count as u32, handles.as_ptr(), timeout, wake_mask, wait_flags) };
        if result == WAIT_OBJECT_0 + count as u32 {
            return DeadlineWake::MessageArrived;
        }
        if armed && result == WAIT_OBJECT_0 {
            return DeadlineWake::Reached;
        }
        if result >= WAIT_OBJECT_0 + u32::from(armed) && result < WAIT_OBJECT_0 + count as u32 {
            return DeadlineWake::SimIdle;
        }
        if !armed && result == windows_sys::Win32::Foundation::WAIT_TIMEOUT {
            continue;
        }
        // `WAIT_FAILED` or unexpected status: yield briefly instead of spinning.
        std::thread::sleep(remaining.min(Duration::from_millis(1)));
    }
    DeadlineWake::Reached
}
