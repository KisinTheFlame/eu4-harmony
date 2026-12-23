use super::*;
use eu4_harmony_core_world::Tag;
/// Transition reported in a FIFO [`CommandReceipt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiptTransition {
    Posted,
    Settled {
        outcome: TicketOutcome,
        postponed_count: u32,
        /// First revision that includes the executed time input.
        applied_revision: Option<Revision>,
        /// Native speed at the end of the session update.
        settled_speed: Option<GameSpeedStep>,
    },
}

/// FIFO receipt emitted for ticket delivery and terminal outcome transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandReceipt {
    pub ticket: Ticket,
    pub serial: InputSerial,
    pub transition: ReceiptTransition,
}

/// Graphical invalidation domain sent in [`WritebackKind::GraphicalInvalidation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidationKind {
    MapColors,
    Borders,
    Flags,
    Icons,
    Names,
}

/// Selection target communicated from simulation writeback to the OS main thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionTarget {
    Cleared,
    Unit(MapUnitId),
    Province(ProvinceId),
    Country(Tag),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EconomySliderWriteback {
    Colonial { actor: Tag, permille: Permille },
    RootOutCorruption { actor: Tag, permille: Permille },
    Missionary { actor: Tag, permille: Permille },
    LandNaval { actor: Tag, land: Permille, naval: Permille },
}

impl EconomySliderWriteback {
    pub const fn actor(self) -> Tag {
        match self {
            Self::Colonial { actor, .. } | Self::RootOutCorruption { actor, .. } | Self::Missionary { actor, .. } | Self::LandNaval { actor, .. } => actor,
        }
    }
}
impl std::hash::Hash for EconomySliderWriteback {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        self.actor().0.hash(state);
        match self {
            Self::Colonial { permille, .. } | Self::RootOutCorruption { permille, .. } | Self::Missionary { permille, .. } => permille.hash(state),
            Self::LandNaval { land, naval, .. } => (land, naval).hash(state),
        }
    }
}

use crate::drawing::panels::HostWindowId;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageGuiEffect {
    CloseMapViews,
    DismissPanelDialog,
    CloseSiegeView,
    Selection(SelectionTarget),
    LookAt { x: i32, y: i32 },
    OpenCountryPage(CountryPageIndex),
    ToggleMechanic(eu4_harmony_core_world::domain::mechanics::Window),
    Navigate(eu4_harmony_core_world::domain::dialogs::goto::Navigation),
}

/// Ordered simulation-to-GUI writeback and navigation notifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WritebackKind {
    MessageAction {
        close_window: Option<HostWindowId>,
        effects: Box<[MessageGuiEffect]>,
    },
    HeirNameSample {
        window: HostWindowId,
        name: GameText,
    },
    MessageSettingsSaved,
    ConsoleOutput {
        succeeded: bool,
        text: GameText,
        piped: Option<GameText>,
    },
    HideMissionStatusPanel(ArmyMissionKind),
    MissionCancelPrompt(MissionCancelPrompt),
    /// The original ticket ends here. Acceptance submits a new confirmed group.
    AutoTransportPrompt {
        ticket: Ticket,
        prompt: AutoTransportPrompt,
    },
    /// Original slider values sent back even when country settings clamped them.
    EconomySliders(EconomySliderWriteback),
    DirtyFlags {
        flags: DirtyDomainFlags,
    },
    ListChanged {
        list: ContentKey,
    },
    GraphicalInvalidation {
        kind: InvalidationKind,
    },
    SelectionChanged {
        target: SelectionTarget,
    },
    WindowChange {
        window: ContentKey,
        open: bool,
    },
    QuestionOpened {
        question: QuestionId,
    },
    Sound {
        sound_name: ContentKey,
    },
}

impl WritebackKind {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::MessageAction { effects, .. } => size_of_val(&**effects),
            Self::HeirNameSample { name, .. } => name.byte_len(),
            Self::MessageSettingsSaved => 0,
            Self::ConsoleOutput { text, piped, .. } => text.byte_len() + piped.as_ref().map_or(0, GameText::byte_len),
            Self::MissionCancelPrompt(prompt) => prompt.variable_bytes(),
            Self::AutoTransportPrompt { prompt, .. } => prompt.variable_bytes(),
            Self::ListChanged { list } => list.byte_len(),
            Self::WindowChange { window, .. } => window.byte_len(),
            Self::Sound { sound_name } => sound_name.byte_len(),
            Self::HideMissionStatusPanel(_)
            | Self::EconomySliders(_)
            | Self::DirtyFlags { .. }
            | Self::GraphicalInvalidation { .. }
            | Self::SelectionChanged { .. }
            | Self::QuestionOpened { .. } => 0,
        }
    }
}

/// Simulation-side writeback notification delivered in FIFO order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulationWriteback {
    pub root: Option<PublicationRoot>,
    pub kind: WritebackKind,
}

impl SimulationWriteback {
    pub fn variable_bytes(&self) -> usize {
        self.kind.variable_bytes()
    }
}

/// Ordered hover script result delivered together with its pinned [`PublicationRoot`].
///
/// Its matching immutable [`Publication`] remains pinned in the ring's `pickup`
/// slot and is read exclusively through [`super::PublicationLease`] (`Executor::acquire`),
/// so dropping the reader lease always runs under the mailbox lock and wakes
/// any waiting simulation build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedHoverEvent {
    pub ticket: Ticket,
    pub serial: InputSerial,
    pub target: HoverTargetId,
    pub intent: IntentSerial,
    pub binding: BindingLifetime,
    pub root: PublicationRoot,
    pub outcome: HoverRouteOutcome,
}

/// FIFO event consumed once via `take_events()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublicationEvent {
    Receipt(CommandReceipt),
    Writeback(SimulationWriteback),
    HoverResolved(Box<ResolvedHoverEvent>),
}

impl PublicationEvent {
    pub(super) fn variable_bytes(&self) -> usize {
        match self {
            Self::Receipt(_) => 0,
            Self::Writeback(wb) => wb.variable_bytes(),
            Self::HoverResolved(hover) => hover.outcome.variable_bytes(),
        }
    }
}
