//! Only GUI identities contain addresses. The executor owns all shared types.
pub use crate::drawing::publication::{
    world_executor, ArmyMissionKind, AutoTransportPrompt, BindingLifetime, ConfirmedTransport, CountryPageIndex, CountrySummary, EconomyPreviewInput,
    EconomyPricingAction, GameSpeedStep, GameText, InputPayload, InputSerial, IntentSerial, MapUnitId, MapUnitKind, MissionCancelKind, MissionCancelOrder,
    MissionCancelPrompt, NamedButtonEval, OrderedCommand, OrderedInput, PauseInput, PauseSnapshot, PressStamp, ProvinceId, Publication, PublicationEvent,
    PublicationLease, PublicationRoot, PublicationSeq, PublishedMapUnit, PublishedPlayerState, PublishedTime, ReceiptTransition, ResolvedDemand, Revision,
    ScriptedButtonAppearance, ScriptedButtonEval, ScriptedControlName as ControlName, ScriptedHostScope, ScriptedName, ScriptedProvince,
    ScriptedWindowTreeEval, SessionDate, SessionId, ShieldVisual, SimulationWriteback, SpeedPermissions, SpeedStepDirection, SpriteFrame, SubmitRefusal,
    Ticket as BusTicket, TicketOutcome, UnitMove, UnitSortKey, Viewer, WarTaxesSnapshot, WindowHoldId, WorldIncarnation, WritebackKind, MAX_INPUT_BATCH_PREFIX,
    MAX_ORDERED_INPUTS, MAX_OUTPUT_EVENTS, MAX_WINDOW_HOLDS,
};

/// Address of the in-game idler that received a time control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdlerId(usize);

impl IdlerId {
    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub(in crate::drawing) const fn addr(self) -> usize {
        self.0
    }
}

/// Comparison-only identity of a displayed GUI element or control object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DisplayedObjectId(usize);

impl DisplayedObjectId {
    pub const NONE: Self = Self(0);

    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub const fn addr(self) -> usize {
        self.0
    }

    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// Comparison-only identity of a control's host root window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostWindowId(usize);

impl HostWindowId {
    pub const NONE: Self = Self(0);

    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub const fn addr(self) -> usize {
        self.0
    }

    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// Address of the GUI-owned shield receiver helper (`[idler + 0x58]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShieldHelperId(usize);

impl ShieldHelperId {
    pub const NONE: Self = Self(0);

    pub const fn from_addr(addr: usize) -> Self {
        Self(addr)
    }

    pub const fn addr(self) -> usize {
        self.0
    }

    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}
