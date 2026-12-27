//! Only GUI identities contain addresses. The executor owns all shared types.
pub use crate::drawing::publication::{
    world_executor, ArmyMissionKind, AutoTransportPrompt, BindingLifetime, ConfirmedTransport, CountryPageIndex, CountrySummary, DomainCommand,
    EconomyPreviewInput, EconomyPricingAction, GameSpeedStep, GameText, InputPayload, InputSerial, IntentSerial, MapUnitId, MapUnitKind, MissionCancelKind,
    MissionCancelOrder, MissionCancelPrompt, NamedButtonEval, OrderedCommand, OrderedInput, PauseInput, PauseSnapshot, PressStamp, ProvinceId, Publication,
    PublicationEvent, PublicationLease, PublicationRoot, PublicationSeq, PublishedMapUnit, PublishedPlayerState, PublishedTime, ReceiptTransition,
    ResolvedDemand, Revision, ScriptedButtonAppearance, ScriptedButtonEval, ScriptedControlName as ControlName, ScriptedHostScope, ScriptedName,
    ScriptedProvince, ScriptedWindowTreeEval, SessionDate, SessionId, ShieldVisual, SimulationWriteback, SpeedPermissions, SpeedStepDirection, SpriteFrame,
    SubmitRefusal, Ticket as BusTicket, TicketOutcome, UnitMove, UnitSortKey, Viewer, WindowHoldId, WorldIncarnation, WritebackKind, MAX_INPUT_BATCH_PREFIX,
    MAX_ORDERED_INPUTS, MAX_OUTPUT_EVENTS, MAX_WINDOW_HOLDS,
};

pub use eu4_harmony_core_domain::input::{DisplayedObjectId, HostWindowId, IdlerId, ShieldHelperId};
