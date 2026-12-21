//! One sequence of speed and pause inputs for buttons and shortcuts.
//! Only admitted changes participate in the next toggle or step.
mod controls;
use super::{
    panels::{
        self, world_executor, BusTicket, GameSpeedStep, IdlerId, InputPayload, OrderedCommand, OrderedInput, PauseInput, PressStamp, PublicationRoot,
        PublishedTime, SpeedStepDirection, WindowHoldId,
    },
    BoundAction, Refusal,
};
use crate::drawing::APP_SESSION;

pub(in crate::drawing) use controls::{hide_banners, invalidate, project};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiWindow, InGameIdler},
    points::Point,
};

use std::{
    collections::{BTreeSet, VecDeque},
    sync::{LazyLock, Mutex},
};

const TIMELINE: i32 = 0x25;

pub(super) fn points() -> Vec<Point> {
    controls::points()
}

// The character paths at 0x816dd9 and 0x816e16 skip the host flags
// entirely in single player. Button registration is a separate test.
fn local_session(m: &Memory, idler: IdlerId) -> Option<usize> {
    if idler.addr() == 0 || m.u8(idler.addr() + InGameIdler::MULTIPLAYER) != Ok(0) {
        return None;
    }
    let app = m.ptr(idler.addr() + InGameIdler::APPLICATION).ok().filter(|&app| app != 0)?;
    m.ptr(app + APP_SESSION).ok().filter(|&session| session != 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeControl {
    Toggle,
    Faster,
    Slower,
}

// Project only the values that can change with pending input. The formatted
// date stays in the pinned publication.
#[derive(Clone, Copy)]
pub(super) struct ControlState {
    pause_settled_through: Option<BusTicket>,
    speed_settled_through: Option<BusTicket>,
    speed: GameSpeedStep,
    pause: panels::PauseSnapshot,
}

impl From<&PublishedTime> for ControlState {
    fn from(time: &PublishedTime) -> Self {
        Self { speed: time.speed, pause: time.pause, pause_settled_through: time.pause_settled_through, speed_settled_through: time.speed_settled_through }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeShortcutRefusal {
    Full,
}

const MAX_DEFERRED_SHORTCUTS: usize = 16;

// The native idler disposes of the raw event after TIME_KEY. Retain only
// its semantic action and the context in which it was pressed.
static DEFERRED_TIME_SHORTCUTS: Mutex<VecDeque<(PublicationRoot, TimeControl)>> = Mutex::new(VecDeque::new());

impl TimeControl {
    pub fn defer_shortcut(self) {
        let Some(root) = panels::ordered_root() else { return };
        let mut queue = DEFERRED_TIME_SHORTCUTS.lock().unwrap();
        if queue.len() == MAX_DEFERRED_SHORTCUTS {
            eu4_harmony_core_base::log_once!("drawing: deferred time shortcut queue full");
        } else {
            queue.push_back((root, self));
        }
    }

    /// Retry in arrival order. Keep the head when the executor is still full.
    pub fn retry_deferred(m: &Memory, idler: IdlerId) -> Result<(), TimeShortcutRefusal> {
        if DEFERRED_TIME_SHORTCUTS.lock().unwrap().is_empty() {
            return Ok(());
        }
        if !menu_closed(m, idler) {
            DEFERRED_TIME_SHORTCUTS.lock().unwrap().clear();
            return Ok(());
        }
        loop {
            // Native click sounds may reenter the GUI after admission.
            let Some((root, control)) = DEFERRED_TIME_SHORTCUTS.lock().unwrap().pop_front() else { return Ok(()) };
            if !panels::ordered_root().is_some_and(|current| current.same_context(&root)) || !control.routes_input(m, idler) {
                continue;
            }
            if let Err(full) = control.try_shortcut(m, idler) {
                DEFERRED_TIME_SHORTCUTS.lock().unwrap().push_front((root, control));
                return Err(full);
            }
        }
    }

    /// Timeline playback exits through the next native world frame.
    pub fn routes_input(self, m: &Memory, idler: IdlerId) -> bool {
        panels::uses_ordered_inputs() && !multiplayer(m, idler.addr()) && !self.timeline(m, idler)
    }

    fn timeline(self, m: &Memory, idler: IdlerId) -> bool {
        self == Self::Toggle && idler.addr() != 0 && m.i32(idler.addr() + InGameIdler::MODE) == Ok(TIMELINE)
    }

    /// On display frames a full queue leaves the event for the next owner.
    pub fn try_shortcut(self, m: &Memory, idler: IdlerId) -> Result<bool, TimeShortcutRefusal> {
        if !self.routes_input(m, idler) {
            return Ok(false);
        }
        // A revoked GUI pass has no root and cannot issue input for its successor.
        // A newly installed world has a root before it has a publication.
        if let Some(root) = panels::ordered_root() {
            if menu_closed(m, idler) && panels::with_interface_session(|p| p.root().same_context(&root), || false) != Some(true) {
                return Err(TimeShortcutRefusal::Full);
            }
            click(m, idler, self, None)?;
        }
        Ok(true)
    }

    #[cfg(test)]
    pub fn shortcut(self, m: &Memory, idler: IdlerId) -> bool {
        self.try_shortcut(m, idler).unwrap()
    }
}

pub(in crate::drawing) fn multiplayer(m: &Memory, idler: usize) -> bool {
    idler != 0 && m.u8(idler + InGameIdler::MULTIPLAYER) != Ok(0)
}

enum TimePrediction {
    Pause { input: PauseInput, through: Option<WindowHoldId> },
    Speed(SpeedStepDirection),
}

struct Prediction {
    ticket: BusTicket,
    change: TimePrediction,
}

// Independent effects can be separated by an intermediate publication.
#[derive(Default)]
struct SettledState {
    speed: Option<(panels::Revision, GameSpeedStep)>,
    resumed_revision: Option<panels::Revision>,
    player_paused: Option<(panels::Revision, bool)>,
    released: Option<(panels::Revision, u32)>,
}

impl SettledState {
    fn retire_pause(&mut self, through: panels::Revision) {
        self.resumed_revision = self.resumed_revision.filter(|&rev| rev > through);
        self.player_paused = self.player_paused.filter(|&(rev, _)| rev > through);
        self.released = self.released.filter(|&(rev, _)| rev > through);
    }
}

#[derive(Default)]
struct Pending {
    settled: SettledState,
    base_speed: GameSpeedStep,
    native_resumed_through: Option<panels::Revision>,
    native_resumed_after_ticket: Option<BusTicket>,
    root: Option<PublicationRoot>,
    inputs: Vec<Prediction>,
    holds: BTreeSet<WindowHoldId>,
}

impl Pending {
    fn context(&mut self, root: PublicationRoot) {
        if self.root.is_none_or(|previous| !previous.same_context(&root)) {
            *self = Self::default();
        }
        self.root = Some(root);
        self.refresh_resume();
    }

    fn refresh_resume(&mut self) {
        let resume = world_executor().resume_state();
        self.native_resumed_through = resume.native_resumed_through;
        self.native_resumed_after_ticket = resume.native_resumed_after_ticket;
        self.holds.retain(|id| id.get() > resume.cleared_through);
        if let Some(rev) = self.native_resumed_through {
            self.settled.retire_pause(rev);
        }
    }

    // Constructors see executor revisions. Only an actual publication retires predictions.
    fn update(&mut self, root: PublicationRoot) {
        self.context(root);
        self.settled.speed = self.settled.speed.filter(|&(rev, _)| rev > root.revision);
        self.settled.retire_pause(root.revision);
    }

    fn settle(&mut self, index: usize, revision: Option<panels::Revision>, settled_speed: Option<GameSpeedStep>) {
        let prediction = self.inputs.remove(index);
        self.refresh_resume();
        let state = &mut self.settled;
        let (input, through) = match prediction.change {
            TimePrediction::Speed(dir) => {
                if let Some(rev) = revision {
                    let base = state.speed.map_or(self.base_speed, |(_, speed)| speed);
                    state.speed = Some((rev, settled_speed.unwrap_or_else(|| dir.predict(base))));
                }
                return;
            }
            TimePrediction::Pause { input, through } => (input, through),
        };
        let released = matches!(input, PauseInput::ReleaseWindowHold(id) if self.holds.remove(&id));
        let Some(rev) = revision else { return };
        if self.native_resumed_after_ticket.is_some_and(|after| prediction.ticket <= after) || self.native_resumed_through.is_some_and(|through| rev <= through)
        {
            return;
        }
        match input {
            PauseInput::SetPlayerPaused(paused) => state.player_paused = Some((rev, paused)),
            PauseInput::ResumeAll => {
                self.holds.retain(|id| Some(*id) > through);
                state.resumed_revision = Some(rev);
                state.player_paused = Some((rev, false));
                state.released = None;
            }
            PauseInput::ReleaseWindowHold(_) => {
                if released {
                    let count = state.released.map_or(0, |(_, count)| count);
                    state.released = Some((rev, count.saturating_add(1)));
                }
            }
        }
    }

    fn submit_speed(&mut self, input: OrderedInput, dir: SpeedStepDirection) -> Result<BusTicket, Refusal> {
        self.admit(input, TimePrediction::Speed(dir))
    }

    fn submit(&mut self, input: OrderedInput, op: PauseInput) -> Result<BusTicket, Refusal> {
        let through = if op == PauseInput::ResumeAll { self.holds.last().copied() } else { None };
        self.admit(input, TimePrediction::Pause { input: op, through })
    }

    fn admit(&mut self, input: OrderedInput, change: TimePrediction) -> Result<BusTicket, Refusal> {
        // Receipts may still await a GUI pass after the queue has freed space.
        if self.inputs.len() >= panels::MAX_ORDERED_INPUTS + panels::MAX_INPUT_BATCH_PREFIX {
            world_executor().note_full_input();
            return Err(Refusal::Full);
        }
        let ticket = world_executor().submit(input)?;
        self.inputs.push(Prediction { ticket, change });
        Ok(ticket)
    }

    fn expected(&self, mut time: ControlState) -> ControlState {
        let state = &self.settled;
        let resumed = self.native_resumed_through;
        let stale = self.root.is_some_and(|root| resumed.is_some_and(|rev| root.revision <= rev));
        let pause_released = state.released.map_or(0, |(_, count)| count);
        // The GUI retains a released hold until its receipt arrives. Do not
        // reintroduce it through the local count after publication.
        let covered_releases = self
            .inputs
            .iter()
            .take_while(|p| Some(p.ticket) <= time.pause_settled_through)
            .filter(|p| matches!(p.change, TimePrediction::Pause{input:PauseInput::ReleaseWindowHold(id),..} if self.holds.contains(&id)))
            .count();
        let holds = self.holds.len().saturating_sub(covered_releases) as u32;
        if stale || state.resumed_revision.is_some() {
            time.pause.player_paused = false;
            time.pause.native_window_holds = 0;
            time.pause.ordered_window_holds = holds;
        } else {
            time.pause.ordered_window_holds = time.pause.ordered_window_holds.saturating_sub(pause_released).max(holds);
        }
        if let Some((_, speed)) = state.speed {
            time.speed = speed;
        }
        if let Some((_, paused)) = state.player_paused {
            time.pause.player_paused = paused;
        }
        let mut through = None;
        for prediction in &self.inputs {
            // The worker can publish between draining receipts and acquiring
            // the GUI lease. The new state already includes these inputs.
            let settled = match prediction.change {
                TimePrediction::Pause { .. } => time.pause_settled_through,
                TimePrediction::Speed(_) => time.speed_settled_through,
            };
            if Some(prediction.ticket) <= settled {
                continue;
            }
            let (input, resume_through) = match prediction.change {
                TimePrediction::Speed(dir) => {
                    time.speed = dir.predict(time.speed);
                    continue;
                }
                TimePrediction::Pause { input, through } => (input, through),
            };
            if self.native_resumed_after_ticket.is_some_and(|after| prediction.ticket <= after) {
                continue;
            }
            match input {
                PauseInput::ResumeAll => {
                    through = resume_through;
                    time.pause.player_paused = false;
                    time.pause.native_window_holds = 0;
                    time.pause.ordered_window_holds = self.holds.iter().filter(|id| Some(**id) > through).count() as u32;
                }
                PauseInput::SetPlayerPaused(value) => time.pause.player_paused = value,
                PauseInput::ReleaseWindowHold(id) => {
                    if Some(id) > through && self.holds.contains(&id) {
                        time.pause.ordered_window_holds = time.pause.ordered_window_holds.saturating_sub(1);
                    }
                }
            }
        }
        time
    }
}

// Event windows can close on the simulation thread. Serialize submission
// and prediction together so even an immediate receipt finds its matching ticket.
static PENDING: LazyLock<Mutex<Pending>> = LazyLock::new(|| Mutex::new(Pending::default()));

pub(super) fn expected_control_state(root: PublicationRoot, time: &PublishedTime) -> ControlState {
    let mut pending = PENDING.lock().unwrap();
    pending.update(root);
    pending.expected(ControlState::from(time))
}

pub(super) fn reset() {
    DEFERRED_TIME_SHORTCUTS.lock().unwrap().clear();
    *PENDING.lock().unwrap() = Pending::default();
    if panels::on_gui_thread() {
        controls::invalidate();
    }
}

pub(in crate::drawing) fn published(root: PublicationRoot) {
    PENDING.lock().unwrap().update(root);
}

pub(in crate::drawing) fn settled(
    ticket: BusTicket,
    outcome: panels::TicketOutcome,
    applied_revision: Option<panels::Revision>,
    settled_speed: Option<GameSpeedStep>,
) {
    let mut pending = PENDING.lock().unwrap();
    let Some(index) = pending.inputs.iter().position(|p| p.ticket == ticket) else { return };
    let executed = matches!(outcome, panels::TicketOutcome::Executed | panels::TicketOutcome::ExecutedDisplayDropped);
    pending.settle(index, applied_revision.filter(|_| executed), settled_speed);
}

pub(super) fn reserve() -> Option<WindowHoldId> {
    let mut pending = PENDING.lock().unwrap();
    let bus = world_executor();
    let root = bus.active_context()?.root();
    let id = bus.reserve_window_hold()?;
    pending.context(root);
    pending.holds.insert(id);
    Some(id)
}

pub(super) fn replace(reclaimed: WindowHoldId) -> Option<WindowHoldId> {
    let mut pending = PENDING.lock().unwrap();
    pending.holds.remove(&reclaimed);
    let bus = world_executor();
    let root = bus.active_context()?.root();
    let id = bus.replace_window_hold(reclaimed)?;
    pending.context(root);
    pending.holds.insert(id);
    Some(id)
}

pub(super) fn cancel(id: WindowHoldId) {
    let mut pending = PENDING.lock().unwrap();
    world_executor().release_window_hold(id);
    pending.holds.remove(&id);
}

pub(super) fn release(id: WindowHoldId) -> Result<(), Refusal> {
    let mut pending = PENDING.lock().unwrap();
    let bus = world_executor();
    let root = bus.active_context().ok_or(Refusal::Expired)?.root();
    let op = PauseInput::ReleaseWindowHold(id);
    let input = OrderedInput::new(panels::next_input_serial(), root.session, root.incarnation, root.viewer_serial, InputPayload::Pause(op));
    pending.context(root);
    pending.submit(input, op)?;
    Ok(())
}

fn enqueue(control: TimeControl, stamp: PressStamp) -> Result<BusTicket, Refusal> {
    enqueue_serial(control, stamp, panels::next_input_serial())
}

pub(super) fn enqueue_serial(control: TimeControl, stamp: PressStamp, serial: panels::InputSerial) -> Result<BusTicket, Refusal> {
    if !panels::on_gui_thread() {
        return Err(Refusal::Expired);
    }
    let (root, time, unpause_allowed) = panels::with_interface_session(
        |p| {
            let time = p.time();
            (control == TimeControl::Toggle || time.permissions.can_change).then(|| (p.root(), ControlState::from(time), time.permissions.unpause_allowed))
        },
        || None,
    )
    .flatten()
    .ok_or(Refusal::Expired)?;
    let mut pending = PENDING.lock().unwrap();
    pending.update(root);
    pending.base_speed = time.speed;
    let dir = match control {
        TimeControl::Faster => Some(SpeedStepDirection::Faster),
        TimeControl::Slower => Some(SpeedStepDirection::Slower),
        TimeControl::Toggle => None,
    };
    if let Some(dir) = dir {
        let payload = InputPayload::Command { binding: stamp.binding, command: OrderedCommand::ChangeSpeed(dir) };
        let input = OrderedInput::new(serial, root.session, root.incarnation, root.viewer_serial, payload).with_press(stamp);
        return pending.submit_speed(input, dir);
    }
    let op = if pending.expected(time).pause.is_paused() { PauseInput::ResumeAll } else { PauseInput::SetPlayerPaused(true) };
    if op == PauseInput::ResumeAll && !unpause_allowed {
        return Err(Refusal::Expired);
    }
    let input = OrderedInput::new(serial, root.session, root.incarnation, root.viewer_serial, InputPayload::Pause(op)).with_press(stamp);
    pending.submit(input, op)
}

fn menu_closed(m: &Memory, idler: IdlerId) -> bool {
    idler.addr() != 0 && m.ptr(idler.addr() + InGameIdler::MENU).is_ok_and(|menu| menu == 0 || m.u8(menu + GuiWindow::OPEN) == Ok(0))
}

pub(super) struct ButtonPress<'a> {
    pub order: &'a BoundAction,
    pub stamp: Option<PressStamp>,
    pub serial: panels::InputSerial,
}

pub(super) fn click(m: &Memory, idler: IdlerId, control: TimeControl, button: Option<ButtonPress<'_>>) -> Result<(), TimeShortcutRefusal> {
    if control.timeline(m, idler) || !menu_closed(m, idler) || (control != TimeControl::Toggle && local_session(m, idler).is_none()) {
        return Ok(());
    }
    let admitted = match button {
        Some(ButtonPress { order, stamp, serial }) => order.enqueue_serial(stamp, serial).map(|_| ()),
        None => world_executor().capture_press(panels::BindingLifetime::NONE).ok_or(Refusal::Expired).and_then(|s| enqueue(control, s)).map(|_| ()),
    };
    match admitted {
        Err(Refusal::Full) => {
            eu4_harmony_core_base::log_once!("drawing: time control input queue full");
            return Err(TimeShortcutRefusal::Full);
        }
        Ok(()) if control != TimeControl::Toggle => {
            let _ = super::taxes::click(m);
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests;
