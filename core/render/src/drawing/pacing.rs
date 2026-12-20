//! Interruptible display and normal frame pacing.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub(super) const UNLIMITED: u32 = u32::MAX;

/// Shared frame-rate limit and active/stopped state read across threads
/// (settings changes, simulation-thread gating, and dev performance reporting).
pub(super) struct FrameRateConfig {
    on: AtomicBool,
    stopped: AtomicBool,
    frame_rate_limit: AtomicU32,
    target_rate: AtomicU32,
}

impl FrameRateConfig {
    pub(super) const fn new() -> Self {
        Self { on: AtomicBool::new(false), stopped: AtomicBool::new(false), frame_rate_limit: AtomicU32::new(0), target_rate: AtomicU32::new(0) }
    }

    pub(super) fn resolve_rates(chosen: u32, display_rate: u32) -> (u32, u32) {
        match chosen {
            0 => (display_rate, display_rate),
            UNLIMITED => (0, display_rate),
            rate => (rate, rate),
        }
    }

    /// Target frame rate for full / main-menu / paused frames on the OS main
    /// thread, or `None` when no software wait should run:
    /// - `UNLIMITED`: never capped;
    /// - `vsync_active` with `Display` (`0`) or a cap `>= display_rate`:
    ///   hardware VSync already paces full frames at the display's exact
    ///   crystal without beat-frequency judder;
    /// - `!vsync_active` (any finite/display limit) or `vsync_active` with an
    ///   explicit cap strictly below `display_rate`: returns `Some(rate)`.
    pub(super) fn resolve_full_frame_rate(chosen: u32, display_rate: u32, vsync_active: bool) -> Option<u32> {
        match chosen {
            UNLIMITED => None,
            0 if vsync_active => None,
            0 => Some(display_rate.max(1)),
            rate if vsync_active && rate >= display_rate => None,
            rate => Some(rate),
        }
    }

    pub(super) fn is_running(&self) -> bool {
        self.on.load(Ordering::Relaxed) && eu4_harmony_core_base::sim_thread() != 0 && !self.stopped.load(Ordering::Acquire)
    }

    pub(super) fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    pub(super) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    pub(super) fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    pub(super) fn chosen_limit(&self) -> u32 {
        self.frame_rate_limit.load(Ordering::Relaxed)
    }

    pub(super) fn set_limit(&self, limit: eu4_harmony_core_base::settings::FrameRateLimit, display_rate: u32) {
        use eu4_harmony_core_base::settings::FrameRateLimit;
        let encoded = match limit {
            FrameRateLimit::Display => 0,
            FrameRateLimit::Hz(r) => r,
            FrameRateLimit::Unlimited => UNLIMITED,
        };
        self.frame_rate_limit.store(encoded, Ordering::Relaxed);
        let (perf_rate, _) = Self::resolve_rates(encoded, display_rate);
        self.target_rate.store(perf_rate, Ordering::Relaxed);
    }

    pub(super) fn set_target_rate(&self, rate: u32) {
        self.target_rate.store(rate, Ordering::Relaxed);
    }

    #[cfg(feature = "dev")]
    pub(super) fn target_interval(&self) -> Option<Duration> {
        let rate = self.target_rate.load(Ordering::Relaxed);
        (self.is_running() && rate != 0).then(|| Duration::from_secs_f64(1.0 / rate as f64))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MsgWakeMode {
    /// First wait for a deadline: `QS_ALLINPUT | MWMO_INPUTAVAILABLE`, which
    /// refreshes Windows' hung-window state (preventing 6 s DWM Ghost windows)
    /// and drains any input left behind when SDL's `WIN_PumpEvents` exits early.
    AllInput,
    /// Subsequent wait for the same deadline after `WM_MOUSEMOVE` already woke
    /// once: wake immediately on clicks, keys, hotkeys, and synchronous
    /// `SendMessage` (`QS_KEY | QS_MOUSEBUTTON | QS_HOTKEY | QS_SENDMESSAGE`),
    /// ignoring high-rate `WM_MOUSEMOVE` so mouse motion cannot busy-spin while
    /// clicks and keys never sleep behind the L1 frame interval.
    DiscreteInputOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeadlineWake {
    Reached,
    SimIdle,
    MessageArrived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WaitPlan {
    /// Draw immediately without sleeping (unlimited rate or deadline already reached).
    DrawNow,
    /// Return immediately without drawing (simulation idle).
    SkipDraw,
    /// Wait interruptibly until `until` using `wake_mode`.
    Wait { until: Instant, wake_mode: MsgWakeMode },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaceOutcome {
    Draw,
    SkipDraw,
}

pub(super) struct InputPacingPolicy {
    next_l1: Instant,
    last_msg_wake_until: Option<Instant>,
    display_rate: u32,
    display_checked: Option<Instant>,
}

impl InputPacingPolicy {
    pub(super) fn new(now: Instant) -> Self {
        Self { next_l1: now, last_msg_wake_until: None, display_rate: 60, display_checked: None }
    }

    pub(super) fn clear(&mut self) {
        self.last_msg_wake_until = None;
    }

    /// Take one reading before input or native work starts. An idle wait
    /// can end right at next_l1, so align a new turn to the same cadence as
    /// note_presented. An uncapped turn has no wait: use the display rate
    /// for optional work only.
    pub(super) fn resource_deadline(&mut self, chosen: u32, started: Instant, query_display: impl FnOnce() -> u32) -> Instant {
        let (_, rate) = self.refresh_display_rate(chosen, started, query_display);
        let interval = Duration::from_secs_f64(1.0 / rate.max(1) as f64);
        if chosen == UNLIMITED {
            started + interval
        } else if self.next_l1 > started {
            self.next_l1.min(started + interval)
        } else {
            advance_next_l1(self.next_l1, started, started, interval)
        }
    }

    fn refresh_display_rate(&mut self, chosen: u32, now: Instant, query_display: impl FnOnce() -> u32) -> (u32, u32) {
        if (chosen == 0 || chosen == UNLIMITED) && self.display_checked.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(1)) {
            self.display_rate = query_display();
            self.display_checked = Some(now);
        }
        FrameRateConfig::resolve_rates(chosen, self.display_rate)
    }

    fn refresh_display_rate_for_full(&mut self, chosen: u32, now: Instant, vsync_active: bool, query_display: impl FnOnce() -> u32) -> Option<u32> {
        if chosen == UNLIMITED {
            return None;
        }
        if (chosen == 0 || vsync_active) && self.display_checked.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(1)) {
            self.display_rate = query_display();
            self.display_checked = Some(now);
        }
        FrameRateConfig::resolve_full_frame_rate(chosen, self.display_rate, vsync_active)
    }

    /// Whether an unpaused staged full frame (either dispatching a new day or
    /// finishing between days before the next visual deadline) can skip
    /// redundant GPU presentation because `next_l1` has not been reached yet
    /// (preventing fast custom speeds and Speed 5 from exceeding
    /// `frame_rate_limit` without throttling simulation throughput).
    pub(super) fn should_skip_full_draw(
        &mut self,
        chosen: u32,
        now: Instant,
        vsync_active: bool,
        screenshot_active: bool,
        query_display: impl FnOnce() -> u32,
    ) -> bool {
        if screenshot_active {
            return false;
        }
        let Some(_) = self.refresh_display_rate_for_full(chosen, now, vsync_active, query_display) else {
            return false;
        };
        now < self.next_l1
    }

    /// Plans a software deadline wait after a normal main-thread application
    /// frame when simulation is idle (main menu, paused, between Speed 1–4
    /// days, or simulation on the main thread). Returns `Some(until)` when the
    /// thread should sleep until `until`, or `None` when no wait is needed.
    ///
    /// When `next_day_due` is `Some(day_due)` (unpaused single-player session),
    /// the returned sleep deadline is capped at `day_due` while keeping
    /// `self.next_l1` at the visual frame deadline so a low frame rate limit
    /// never delays a faster custom game speed.
    pub(super) fn plan_idle_frame_wait(
        &mut self,
        chosen: u32,
        now: Instant,
        vsync_active: bool,
        next_day_due: Option<Instant>,
        query_display: impl FnOnce() -> u32,
    ) -> Option<Instant> {
        let Some(rate) = self.refresh_display_rate_for_full(chosen, now, vsync_active, query_display) else {
            self.next_l1 = now;
            self.last_msg_wake_until = None;
            return None;
        };
        let interval = Duration::from_secs_f64(1.0 / rate.max(1) as f64);
        self.last_msg_wake_until = None;
        let visual_until = if self.next_l1 > now {
            // Already advanced by `note_presented` during this frame; clamp in
            // case the player raised the frame-rate cap.
            let cap = now + interval;
            if self.next_l1 > cap {
                self.next_l1 = cap;
            }
            Some(self.next_l1)
        } else if now.saturating_duration_since(self.next_l1) < interval {
            self.next_l1 += interval;
            Some(self.next_l1)
        } else {
            // First frame or recovery after a stall/long frame: re-anchor
            // without adding an extra sleep on top of an already-late frame.
            self.next_l1 = now;
            None
        }?;
        let effective = match next_day_due {
            Some(day_due) => visual_until.min(day_due),
            None => visual_until,
        };
        (effective > now).then_some(effective)
    }

    /// Computes whether the OS main thread should skip L1 drawing, draw
    /// immediately, or wait interruptibly with a chosen Win32 wake mode.
    /// Also returns the resolved `perf_rate` when `chosen != UNLIMITED`.
    ///
    /// When `chosen == UNLIMITED` and `held_back` is true (a simulation
    /// crossing invalidated the staged frame so L1 cannot present until the
    /// day ends), falls back to the display refresh interval so the
    /// Above-Normal OS main thread sleeps interruptibly instead of busy-spinning.
    pub(super) fn plan_wait(
        &mut self,
        chosen: u32,
        now: Instant,
        sim_busy: bool,
        held_back: bool,
        query_display: impl FnOnce() -> u32,
    ) -> (WaitPlan, Option<u32>) {
        if !sim_busy {
            return (WaitPlan::SkipDraw, None);
        }
        if chosen == UNLIMITED && !held_back {
            return (WaitPlan::DrawNow, None);
        }
        let (perf_rate, _) = self.refresh_display_rate(chosen, now, query_display);
        let reported_rate = (chosen != UNLIMITED).then_some(perf_rate);
        if self.next_l1 <= now {
            return (WaitPlan::DrawNow, reported_rate);
        }
        let until = self.next_l1;
        let wake_mode = if self.last_msg_wake_until == Some(until) { MsgWakeMode::DiscreteInputOnly } else { MsgWakeMode::AllInput };
        (WaitPlan::Wait { until, wake_mode }, reported_rate)
    }

    /// Applies the outcome of an interruptible OS wait and decides whether the
    /// L1 frame should proceed to draw or return immediately to pump messages /
    /// take a day boundary.
    pub(super) fn apply_wake(&mut self, until: Instant, wake_mode: MsgWakeMode, wake: DeadlineWake, sim_busy: bool) -> PaceOutcome {
        match wake {
            DeadlineWake::Reached => {}
            DeadlineWake::SimIdle => return PaceOutcome::SkipDraw,
            DeadlineWake::MessageArrived => {
                if matches!(wake_mode, MsgWakeMode::AllInput) {
                    self.last_msg_wake_until = Some(until);
                }
                return PaceOutcome::SkipDraw;
            }
        }
        if !sim_busy {
            PaceOutcome::SkipDraw
        } else {
            PaceOutcome::Draw
        }
    }

    /// Advances `next_l1` after any prepared frame (`L1` or full) has
    /// finished presenting—or after a held-back L1 turn under any limit—so the
    /// next L1 turn sleeps interruptibly before drawing instead of slamming into
    /// VSync or busy-spinning.
    pub(super) fn note_presented(
        &mut self,
        chosen: u32,
        draw_started: Instant,
        now: Instant,
        held_back: bool,
        query_display: impl FnOnce() -> u32,
    ) -> Option<u32> {
        if chosen == UNLIMITED && !held_back {
            self.next_l1 = now;
            self.last_msg_wake_until = None;
            return None;
        }
        let (perf_rate, pace_rate) = self.refresh_display_rate(chosen, now, query_display);
        let interval = Duration::from_secs_f64(1.0 / pace_rate.max(1) as f64);
        self.next_l1 = advance_next_l1(self.next_l1, draw_started, now, interval);
        self.last_msg_wake_until = None;
        (chosen != UNLIMITED).then_some(perf_rate)
    }
}

fn advance_next_l1(prev_next: Instant, draw_started: Instant, now: Instant, interval: Duration) -> Instant {
    let target =
        if prev_next <= draw_started && draw_started.saturating_duration_since(prev_next) < interval { prev_next + interval } else { draw_started + interval };
    target.max(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_display_bounded_and_unlimited_frame_rates() {
        assert_eq!(FrameRateConfig::resolve_rates(0, 144), (144, 144));
        assert_eq!(FrameRateConfig::resolve_rates(60, 144), (60, 60));
        assert_eq!(FrameRateConfig::resolve_rates(UNLIMITED, 144), (0, 144));

        // Full-frame pacing skips software waits when hardware VSync already
        // bounds the display rate (avoiding beat-frequency judder), while
        // enforcing caps below the display rate and every non-unlimited cap
        // when VSync is off.
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(0, 144, true), None);
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(144, 144, true), None);
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(240, 144, true), None);
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(60, 144, true), Some(60));
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(0, 144, false), Some(144));
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(60, 144, false), Some(60));
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(240, 144, false), Some(240));
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(UNLIMITED, 144, false), None);
        assert_eq!(FrameRateConfig::resolve_full_frame_rate(UNLIMITED, 144, true), None);
    }

    #[test]
    fn idle_frame_wait_and_full_draw_skip_pace_cleanly_without_drift() {
        let t0 = Instant::now();
        let mut policy = InputPacingPolicy::new(t0);
        let interval_60 = Duration::from_secs_f64(1.0 / 60.0);

        // First frame after a gap re-anchors without sleeping.
        let t1 = t0 + Duration::from_millis(100);
        assert_eq!(policy.plan_idle_frame_wait(60, t1, false, None, || 144), None);

        // Fast subsequent frames (2 ms draw) keep exact 60 Hz cadence without drift.
        let f2 = t1 + Duration::from_millis(2);
        assert_eq!(policy.plan_idle_frame_wait(60, f2, false, None, || 144), Some(t1 + interval_60));
        let f3 = t1 + interval_60 + Duration::from_millis(2);
        assert_eq!(policy.plan_idle_frame_wait(60, f3, false, None, || 144), Some(t1 + interval_60 + interval_60));

        // When a staged full frame already advanced `next_l1` into the future,
        // `plan_idle_frame_wait` waits for that deadline without double-advancing,
        // and clamps if the player raises the cap.
        let before_deadline = t1 + interval_60 + Duration::from_millis(4);
        assert_eq!(policy.plan_idle_frame_wait(60, before_deadline, false, None, || 144), Some(t1 + interval_60 + interval_60));
        let interval_144 = Duration::from_secs_f64(1.0 / 144.0);
        assert_eq!(policy.plan_idle_frame_wait(144, before_deadline, false, None, || 144), Some(before_deadline + interval_144));

        // Unpaused day due sooner than the visual frame deadline caps sleep at
        // `day_due` without pulling `next_l1` forward, so fast custom speeds
        // stay unthrottled while visual frames stay at the chosen FPS cap.
        let cap30_base = t1 + Duration::from_secs(1);
        let interval_30 = Duration::from_secs_f64(1.0 / 30.0);
        let _ = policy.note_presented(30, cap30_base, cap30_base + Duration::from_millis(2), false, || 144);
        let after_day = cap30_base + Duration::from_millis(5);
        let fast_day_due = cap30_base + Duration::from_millis(17);
        assert_eq!(policy.plan_idle_frame_wait(30, after_day, false, Some(fast_day_due), || 144), Some(fast_day_due));
        assert!(policy.should_skip_full_draw(30, fast_day_due, false, false, || 144));
        assert_eq!(policy.plan_idle_frame_wait(30, fast_day_due, false, Some(cap30_base + Duration::from_millis(50)), || 144), Some(cap30_base + interval_30));
        // An already-due day (e.g. unlimited speed) skips sleeping altogether.
        assert_eq!(policy.plan_idle_frame_wait(30, after_day, false, Some(after_day), || 144), None);

        // Fast Speed 5 full frames skip redundant draws before `next_l1`, but
        // draw once the deadline arrives, when a screenshot is active, or when
        // pacing is inactive (Unlimited / hardware VSync at display rate).
        let _ = policy.note_presented(60, t1, t1 + Duration::from_millis(1), false, || 144);
        let mid_interval = t1 + Duration::from_millis(4);
        assert!(policy.should_skip_full_draw(60, mid_interval, false, false, || 144));
        assert!(policy.should_skip_full_draw(60, mid_interval, true, false, || 144));
        assert!(!policy.should_skip_full_draw(60, mid_interval, false, true, || 144));
        assert!(!policy.should_skip_full_draw(0, mid_interval, true, false, || 144));
        assert!(!policy.should_skip_full_draw(UNLIMITED, mid_interval, false, false, || 144));
        assert!(!policy.should_skip_full_draw(60, t1 + interval_60, false, false, || 144));
    }

    #[test]
    fn l1_wait_plan_switches_wake_modes_and_reanchors_after_present() {
        let t0 = Instant::now();
        let mut policy = InputPacingPolicy::new(t0);
        let _ = policy.note_presented(60, t0, t0 + Duration::from_millis(1), false, || 60);
        let interval = Duration::from_secs_f64(1.0 / 60.0);
        let l1_deadline = t0 + interval;

        // First wait uses AllInput to keep Windows hung-window check happy.
        let t1 = t0 + Duration::from_millis(2);
        let (plan, rate) = policy.plan_wait(60, t1, true, false, || 60);
        assert_eq!(rate, Some(60));
        assert_eq!(plan, WaitPlan::Wait { until: l1_deadline, wake_mode: MsgWakeMode::AllInput });

        // Waking early on WM_MOUSEMOVE skips drawing and downgrades subsequent waits to DiscreteInputOnly.
        assert_eq!(policy.apply_wake(l1_deadline, MsgWakeMode::AllInput, DeadlineWake::MessageArrived, true), PaceOutcome::SkipDraw);
        let (plan2, _) = policy.plan_wait(60, t1 + Duration::from_millis(1), true, false, || 60);
        assert_eq!(plan2, WaitPlan::Wait { until: l1_deadline, wake_mode: MsgWakeMode::DiscreteInputOnly });
        // Presenting clears `last_msg_wake_until` and re-anchors after a long full frame.
        let full_start = t0 + Duration::from_millis(40);
        let _ = policy.note_presented(60, full_start, full_start + Duration::from_millis(2), false, || 60);
        let (reanchored, _) = policy.plan_wait(60, full_start + Duration::from_millis(3), true, false, || 60);
        assert_eq!(reanchored, WaitPlan::Wait { until: full_start + interval, wake_mode: MsgWakeMode::AllInput });

        assert_eq!(policy.plan_wait(60, full_start + Duration::from_millis(3), false, false, || 60).0, WaitPlan::SkipDraw);
        assert_eq!(policy.plan_wait(UNLIMITED, full_start + Duration::from_millis(3), true, false, || 60).0, WaitPlan::DrawNow);
    }

    #[test]
    fn optional_work_shares_the_visual_clock_without_advancing_it() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let mut policy = InputPacingPolicy::new(start);
        assert_eq!(policy.resource_deadline(24, start, || unreachable!()), start + Duration::from_secs_f64(1.0 / 24.0));
        policy.note_presented(100, start, start + ms(2), false, || unreachable!());
        assert_eq!(policy.resource_deadline(100, start + ms(7), || unreachable!()), start + ms(10));
        assert_eq!(policy.resource_deadline(100, start + ms(18), || unreachable!()), start + ms(20));
        assert_eq!(policy.next_l1, start + ms(10));
        let resumed = start + ms(100);
        assert_eq!(policy.resource_deadline(UNLIMITED, resumed, || 200), resumed + ms(5));
    }

    #[test]
    fn unlimited_mode_paces_at_display_rate_while_held_back_and_resumes_uncapped() {
        let t0 = Instant::now();
        let mut policy = InputPacingPolicy::new(t0);

        // Normal unlimited draw does not advance next_l1 and draws immediately.
        assert_eq!(policy.note_presented(UNLIMITED, t0, t0 + Duration::from_millis(1), false, || 120), None);
        assert_eq!(policy.plan_wait(UNLIMITED, t0 + Duration::from_millis(1), true, false, || 120), (WaitPlan::DrawNow, None));

        // When held back by a crossing, unlimited paces at the display refresh
        // rate instead of spinning at 100% CPU, while keeping perf_rate unset.
        let held_start = t0 + Duration::from_millis(20);
        assert_eq!(policy.note_presented(UNLIMITED, held_start, held_start + Duration::from_micros(200), true, || 120), None);
        let expected_until = held_start + Duration::from_secs_f64(1.0 / 120.0);
        assert_eq!(
            policy.plan_wait(UNLIMITED, held_start + Duration::from_millis(1), true, true, || 120),
            (WaitPlan::Wait { until: expected_until, wake_mode: MsgWakeMode::AllInput }, None)
        );

        // Once the crossing clears, unlimited draws immediately again.
        assert_eq!(policy.plan_wait(UNLIMITED, held_start + Duration::from_millis(1), true, false, || 120), (WaitPlan::DrawNow, None));

        // After a real uncapped present, stale `next_l1` and `last_msg_wake_until`
        // from an earlier held-back day are cleared so the next held-back day
        // starts fresh with `AllInput` and no leftover deadline.
        assert_eq!(policy.apply_wake(expected_until, MsgWakeMode::AllInput, DeadlineWake::MessageArrived, true), PaceOutcome::SkipDraw);
        let full_now = held_start + Duration::from_millis(3);
        assert_eq!(policy.note_presented(UNLIMITED, full_now, full_now, false, || 120), None);
        assert_eq!(policy.plan_wait(UNLIMITED, full_now + Duration::from_millis(1), true, true, || 120), (WaitPlan::DrawNow, None));
        let day2_held = full_now + Duration::from_millis(1);
        assert_eq!(policy.note_presented(UNLIMITED, day2_held, day2_held, true, || 120), None);
        let day2_until = full_now + Duration::from_secs_f64(1.0 / 120.0);
        assert_eq!(
            policy.plan_wait(UNLIMITED, day2_held + Duration::from_millis(1), true, true, || 120),
            (WaitPlan::Wait { until: day2_until, wake_mode: MsgWakeMode::AllInput }, None)
        );

        // Switching from a low cap (30 Hz) to UNLIMITED clears the old 33.3 ms
        // deadline on the first uncapped present before a subsequent crossing.
        let low_cap_t = day2_held + Duration::from_millis(30);
        let _ = policy.note_presented(30, low_cap_t, low_cap_t, false, || 120);
        let switched_t = low_cap_t + Duration::from_millis(2);
        assert_eq!(policy.note_presented(UNLIMITED, switched_t, switched_t, false, || 120), None);
        assert_eq!(policy.plan_wait(UNLIMITED, switched_t + Duration::from_millis(1), true, true, || 120), (WaitPlan::DrawNow, None));
    }
}
