use super::*;
use eu4_harmony_core_world::Tag;
use std::num::NonZeroU64;
/// Usual dispatch limit. A single movement submission can require the entire queue.
pub const MAX_INPUT_BATCH_PREFIX: usize = 32;

/// Maximum number of writeback notifications one simulation task may emit.
pub const MAX_TASK_WRITEBACKS: usize = 64;

/// Maximum number of unread, unacknowledged, and pre-reserved output event
/// slots in the FIFO event queue.
pub const MAX_OUTPUT_EVENTS: usize = 1536;

/// A mission cancellation can both post a command and prompt for transport.
pub const MAX_EXTRA_EVENTS_PER_INPUT: usize = 2;

/// Maximum number of recent input serials retained per world/viewer context to
/// deduplicate retried submissions while preserving distinct native repeats.
pub const MAX_RECENT_INPUT_SERIALS: usize = 512;

/// Maximum number of tickets retained in the status ledger at once.
pub const MAX_TRACKED_TICKETS: usize = 512;

/// Maximum number of active sequenced window pause holds at once.
pub const MAX_WINDOW_HOLDS: usize = 4096 + MAX_ORDERED_INPUTS + MAX_INPUT_BATCH_PREFIX;

// Compile-time guarantee that even when all tracked tickets hold permanent
// terminal receipt reservations, enough free output event slots remain to
// dispatch a full ordered input prefix plus its maximum task writeback budget.
const _: () = assert!(MAX_ORDERED_INPUTS * MAX_EXTRA_EVENTS_PER_INPUT + MAX_TASK_WRITEBACKS + MAX_TRACKED_TICKETS <= MAX_OUTPUT_EVENTS);

impl OrderedCommand {
    /// Submit the whole sequence with one submit_batch. The session can still
    /// see the old task when the move is constructed.
    pub fn confirmed_mission_move(prompt: &MissionCancelPrompt) -> impl Iterator<Item = Self> + '_ {
        let kind = prompt.kind.mission();
        let actor = prompt.actor;
        let cancellations = prompt.cancel_armies.iter().map(move |&army| Self::CancelUnitMission { actor, army, kind });
        cancellations.chain(prompt.order.moves().map(move |order| Self::MoveUnits { actor, destination: prompt.destination, order }))
    }
}

/// Identities captured while the native confirmation is being built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionMoveConfirmation {
    pub actor: Tag,
    pub moving_unit: MapUnitId,
    pub armies: Box<[(MapUnitId, ArmyMissionKind)]>,
    pub destination: ProvinceId,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedStepDirection {
    Faster,
    Slower,
}

impl SpeedStepDirection {
    pub fn predict(self, speed: GameSpeedStep) -> GameSpeedStep {
        GameSpeedStep::new(match self {
            Self::Faster => speed.get() + 1,
            Self::Slower => speed.get().saturating_sub(1),
        })
    }
}

/// Pure-value semantic command payload admitted 1:1 with a [`Ticket`] through
/// `submit` or `submit_batch`.
///
/// Economy slider commits expand on the GUI thread in native order (colonies,
/// corruption, missionaries, then armies and fleets together when both exist)
/// and submit atomically via `Executor::submit_batch`, giving each native
/// `CCommand*` instance its own 1:1 [`Ticket`] lifecycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderedCommand {
    AiPreferences {
        actor: Tag,
        preferences: Box<[u8; 0x54]>,
    },
    Domain {
        actor: Option<Tag>,
        command: DomainCommand,
    },
    Outliner {
        actor: Tag,
        key: OutlinerRowKey,
        order: OutlinerOrder,
    },
    ConfirmMissionCancelMove(MissionMoveConfirmation),
    ChangeSpeed(SpeedStepDirection),
    CancelUnitMission {
        actor: Tag,
        army: MapUnitId,
        kind: ArmyMissionKind,
    },
    MoveUnits {
        actor: Tag,
        destination: ProvinceId,
        order: UnitMove,
    },
    SelectEventOption {
        actor: Tag,
        pending_id: QuestionId,
        /// Numeric definition ID captured from the bound event window.
        event_id: EventNumber,
        seed: i32,
        option: EventOptionIndex,
    },
    ExecuteDecision {
        actor: Tag,
        decision_name: ScriptedName,
        seed: DecisionSeed,
    },
    /// War taxes toggle targeting the explicit opposite setting of the bound actor.
    WarTaxes {
        actor: Tag,
        expected_raised: bool,
        target_raised: bool,
    },
    /// Colonial maintenance slider post (`0x5d9d50`, permille `0..=1000`).
    ColonialMaintenance {
        actor: Tag,
        permille: Permille,
    },
    /// Root-out-corruption slider post (`0x5dbfd0`, permille `0..=1000`).
    RootOutCorruption {
        actor: Tag,
        permille: Permille,
    },
    /// Missionary maintenance slider post (`0x5da120`, permille `0..=1000`).
    MissionaryMaintenance {
        actor: Tag,
        permille: Permille,
    },
    /// Combined land and naval maintenance slider post (`change_maintenance`
    /// `0x5d9880`), emitted only when both army and fleet slider controls are
    /// present on the economy page (`0..=1000`).
    LandNavalMaintenance {
        actor: Tag,
        land_permille: Permille,
        naval_permille: Permille,
    },
    CustomButton(ClickCustomButton),
    /// Serialized written game command constructed via `read` + `came_back`.
    Written {
        actor: Option<Tag>,
        written: GameText,
    },
}

/// Native economy page pricing path triggered on the GUI thread, preserving
/// seed-from-settings, row-refresh temporary `-1000` prices, ten-slot balance
/// guard, and tab visibility updates distinctly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EconomyPricingAction {
    /// Page open or post-step reopen (`0xeb7840`): seeds the four simulation
    /// prices from `actor`'s current simulation-side country settings without
    /// testing the ten control slots or nested update guard.
    SeedFromCountrySettings {
        actor: Tag,
    },
    /// Row refresh (`0xeb7cb0`): stores `-1000` temporary prices first, then
    /// recalculates the four simulation prices from `sliders` without checking
    /// the ten control slots.
    RowRefresh {
        actor: Tag,
        sliders: EconomySliders,
    },
    /// Recalculate only when all ten controls are present.
    BalanceUpdate {
        actor: Tag,
        controls: EconomyControlSlots,
        sliders: EconomySliders,
    },
    PageRecreated,
    /// Page open state or selected tab changed without recalculating prices.
    VisibilityOnly,
}

/// Economy page visibility, selected tab, and pricing action sent in the
/// ordered input stream before input and after the time step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EconomyPreviewInput {
    pub any_country_page_open: bool,
    pub selected_page: Option<CountryPageIndex>,
    pub action: EconomyPricingAction,
}

/// Side-effecting hover script evaluation submitted once in the ordered input
/// stream so `trigger_switch`, temporary event targets, and random state run
/// in native order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderedHoverInput {
    pub target: HoverTargetId,
    pub intent: IntentSerial,
    pub binding: BindingLifetime,
    pub route: HoverRoute,
    pub hit: HoverHitTarget,
    pub scope: DemandScope,
    pub modifiers: HeldModifiers,
}

/// Distinct player pause, and window hold operations applied in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseInput {
    SetPlayerPaused(bool),
    ReleaseWindowHold(WindowHoldId),
    /// Clears player pause and window holds reserved through admission.
    ResumeAll,
}

use crate::drawing::gui_queue::stored::StoredActionId;
use crate::drawing::panels::HostWindowId;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuiActionInput {
    CountryMessage { id: StoredActionId },
    MessagePopup { id: StoredActionId, window: HostWindowId },
    MessageLog { id: StoredActionId },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageSettingSlot(pub(in crate::drawing) usize);

/// Payload variants accepted by `submit` and `submit_batch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputPayload {
    SyncMapSelection { units: Box<[MapUnitId]>, province: Option<ProvinceId> },
    SetMapMode { mode: u32, arg: u8, force: u8 },
    StoredGuiAction(GuiActionInput),
    SampleHeirName { window: HostWindowId, current: GameText },
    UpdateMessageSettings { slot: MessageSettingSlot, onmap: bool, log: bool, popup: bool, pause: bool, icon: bool },
    ConsoleCommand { line: GameText },
    SetCountryInView { country: Tag },
    ClearCountryInView,
    Command { binding: BindingLifetime, command: OrderedCommand },
    EconomyPreview(EconomyPreviewInput),
    HoverScript(OrderedHoverInput),
    Pause(PauseInput),
}

impl InputPayload {
    /// Number of batch-immediate event slots + permanent terminal-receipt slot
    /// required before dispatching this ordered input.
    ///
    /// For commands that post without settling in the same batch, the second
    /// reserved slot transfers directly to the unsettled ticket so its later
    /// terminal `Settled` receipt can never be lost even when the event queue
    /// is otherwise full.
    pub const fn required_event_slots(&self) -> usize {
        match self {
            // 1 `Posted` receipt + 1 permanent `Settled` receipt slot.
            Self::Command { .. } => 2,
            // A message may post a command and also return GUI effects.
            Self::StoredGuiAction(_) => 3,
            // 1 input result + 1 `Settled` receipt slot.
            Self::HoverScript(_) | Self::SampleHeirName { .. } | Self::UpdateMessageSettings { .. } | Self::ConsoleCommand { .. } => 2,
            // 1 `Settled` receipt slot.
            Self::SyncMapSelection { .. }
            | Self::SetMapMode { .. }
            | Self::EconomyPreview(_)
            | Self::Pause(_)
            | Self::ClearCountryInView
            | Self::SetCountryInView { .. } => 1,
        }
    }

    pub const fn may_pin_hover_root(&self) -> bool {
        matches!(self, Self::HoverScript(_))
    }
}

/// Ordered input submission envelope carrying serial and expected context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderedInput {
    pub serial: InputSerial,
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer_serial: ViewerSerial,
    pub press: Option<PressStamp>,
    pub payload: InputPayload,
}

impl OrderedInput {
    pub fn new(serial: InputSerial, session: SessionId, incarnation: WorldIncarnation, viewer_serial: ViewerSerial, payload: InputPayload) -> Self {
        Self { serial, session, incarnation, viewer_serial, press: None, payload }
    }

    pub fn with_press(mut self, press: PressStamp) -> Self {
        self.press = Some(press);
        self
    }
}

/// Explicit refusal returned by `submit` / `submit_batch` before consumption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitRefusal {
    /// A scripted name is empty, exceeds its byte limit or contains a NUL.
    InvalidName,
    /// Bounded ordered input queue or unsettled ticket ledger is full.
    Full,
    /// Retried submission with an [`InputSerial`] already pending, running, or
    /// recently admitted in the active world and viewer context.
    Duplicate,
    /// Session, world incarnation, viewer serial, press stamp, or executor
    /// lifecycle has moved on.
    Expired,
}

/// Handle returned on `submit` tracking delivery and terminal outcome separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticket(NonZeroU64);

impl Ticket {
    pub(crate) const fn new(raw: u64) -> Self {
        match NonZeroU64::new(raw) {
            Some(v) => Self(v),
            None => unreachable!(),
        }
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

/// Admission and delivery tracking of an accepted [`Ticket`], separate from its
/// terminal execution outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketDelivery {
    /// Admitted into the bus FIFO queue, awaiting simulation dispatch.
    Queued,
    /// Picked up by the simulation thread.
    Dispatched,
    /// Pushed into the native session local command handler, accumulating how
    /// many native session checks postponed it before final execution.
    Posted { postponed_count: u32 },
    /// Refused before pushing into the native session handler.
    RefusedBeforePost,
}

/// Unique terminal outcome settled at most once per [`Ticket`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketOutcome {
    /// Passed session checks and executed (or completed ordered evaluation).
    Executed,
    /// Ordered evaluation and its effects ran, but the display output was
    /// dropped because the hover target or binding became obsolete or no
    /// publication root was available. Callers must not retry the input.
    ExecutedDisplayDropped,
    /// Failed target validation or native session command check.
    Rejected,
    /// Dropped/destroyed from the native command queue without executing.
    Discarded,
    /// Revoked by world reset, in-game load, viewer switch (if unposted), idler
    /// switch, or shutdown.
    Revoked,
}

/// Combined status snapshot of one [`Ticket`], keeping delivery separate from
/// terminal outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TicketStatus {
    pub serial: InputSerial,
    pub delivery: TicketDelivery,
    pub outcome: Option<TicketOutcome>,
}
