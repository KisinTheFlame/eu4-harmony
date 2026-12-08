//! Process-level Windows power throttling (EcoQoS) opt-out.
//!
//! Windows 11 applies EcoQoS to processes whose windows are minimized,
//! occluded, hidden, or in the background: throttling execution speed onto
//! efficiency cores and ignoring timer-resolution requests. Opting the game
//! process out at bootstrap keeps daily updates, frame pacing, and background
//! play responsive regardless of window visibility.
use std::io;
use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
};

#[derive(Debug)]
enum Outcome {
    /// Both execution-speed throttling and timer-resolution ignoring are disabled (Windows 11+).
    Full,
    /// Only execution-speed throttling is disabled; timer-resolution control is unsupported (Windows 10).
    ExecutionSpeedOnly,
    /// `SetProcessInformation` refused the request.
    Failed(io::Error),
}

/// Requests disabling both execution-speed throttling and timer-resolution
/// ignoring (supported on Windows 11 and later).
fn not_throttled_full() -> PROCESS_POWER_THROTTLING_STATE {
    PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0,
    }
}

/// Requests disabling execution-speed throttling only (fallback for Windows 10
/// or compatibility layers that reject
/// `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION` with
/// `ERROR_INVALID_PARAMETER` or `ERROR_NOT_SUPPORTED`).
fn not_throttled_execution_speed() -> PROCESS_POWER_THROTTLING_STATE {
    PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 }
}

fn opt_out_with<F>(mut apply: F) -> Outcome
where
    F: FnMut(&PROCESS_POWER_THROTTLING_STATE) -> io::Result<()>,
{
    match apply(&not_throttled_full()) {
        Ok(()) => Outcome::Full,
        Err(err) if matches!(err.raw_os_error(), Some(code) if code == ERROR_INVALID_PARAMETER as i32 || code == ERROR_NOT_SUPPORTED as i32) => {
            match apply(&not_throttled_execution_speed()) {
                Ok(()) => Outcome::ExecutionSpeedOnly,
                Err(fallback_err) => Outcome::Failed(fallback_err),
            }
        }
        Err(err) => Outcome::Failed(err),
    }
}

fn apply_to_current_process(state: &PROCESS_POWER_THROTTLING_STATE) -> io::Result<()> {
    let size = std::mem::size_of_val(state) as u32;
    if unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (state as *const PROCESS_POWER_THROTTLING_STATE).cast(), size) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Opts the current process out of Windows power throttling (EcoQoS) for all
/// launches; falls back to execution-speed-only on Windows 10 and logs the
/// result.
pub fn opt_out_of_throttling() {
    match opt_out_with(apply_to_current_process) {
        Outcome::Full => log!("power: opted out of Windows power throttling (execution speed and timer resolution)"),
        Outcome::ExecutionSpeedOnly => log!("power: opted out of Windows power throttling (execution speed only)"),
        Outcome::Failed(err) => log!("power: Windows power throttling stays: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;

    #[test]
    fn throttling_states_set_expected_masks() {
        let full = not_throttled_full();
        assert_eq!((full.Version, full.ControlMask, full.StateMask), (1, 1 | 4, 0));

        let exec_only = not_throttled_execution_speed();
        assert_eq!((exec_only.Version, exec_only.ControlMask, exec_only.StateMask), (1, 1, 0));
    }

    #[test]
    fn opt_out_succeeds_on_first_try_without_fallback() {
        let mut seen = Vec::new();
        let outcome = opt_out_with(|state| {
            seen.push((state.ControlMask, state.StateMask));
            Ok(())
        });
        assert!(matches!(outcome, Outcome::Full));
        assert_eq!(seen, vec![(1 | 4, 0)]);
    }

    #[test]
    fn opt_out_falls_back_to_execution_speed_on_invalid_parameter() {
        let mut seen = Vec::new();
        let outcome = opt_out_with(|state| {
            seen.push((state.ControlMask, state.StateMask));
            if seen.len() == 1 {
                Err(io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER as i32))
            } else {
                Ok(())
            }
        });
        assert!(matches!(outcome, Outcome::ExecutionSpeedOnly));
        assert_eq!(seen, vec![(1 | 4, 0), (1, 0)]);
    }

    #[test]
    fn opt_out_falls_back_to_execution_speed_on_not_supported() {
        let mut seen = Vec::new();
        let outcome = opt_out_with(|state| {
            seen.push((state.ControlMask, state.StateMask));
            if seen.len() == 1 {
                Err(io::Error::from_raw_os_error(ERROR_NOT_SUPPORTED as i32))
            } else {
                Ok(())
            }
        });
        assert!(matches!(outcome, Outcome::ExecutionSpeedOnly));
        assert_eq!(seen, vec![(1 | 4, 0), (1, 0)]);
    }

    #[test]
    fn opt_out_reports_fallback_failure() {
        let mut seen = Vec::new();
        let outcome = opt_out_with(|state| {
            seen.push(state.ControlMask);
            if seen.len() == 1 {
                Err(io::Error::from_raw_os_error(ERROR_INVALID_PARAMETER as i32))
            } else {
                Err(io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32))
            }
        });
        assert_eq!(seen, vec![1 | 4, 1]);
        match outcome {
            Outcome::Failed(err) => assert_eq!(err.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32)),
            other => panic!("expected Failed, got {other:?}"),
        }
    }

    #[test]
    fn opt_out_does_not_retry_non_invalid_parameter_errors() {
        let mut calls = 0;
        let outcome = opt_out_with(|_| {
            calls += 1;
            Err(io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32))
        });
        assert_eq!(calls, 1);
        match outcome {
            Outcome::Failed(err) => assert_eq!(err.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32)),
            other => panic!("expected Failed, got {other:?}"),
        }
    }
}
