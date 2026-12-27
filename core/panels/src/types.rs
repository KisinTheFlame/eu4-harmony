//! Only GUI identities contain addresses. The executor owns all shared types.
pub use crate::publication::{
    ArmyMissionKind, AutoTransportPrompt, BindingLifetime, ConfirmedTransport, CountryPageIndex, CountrySummary, DomainCommand, EconomyPreviewInput,
    EconomyPricingAction, GameSpeedStep, GameText, InputPayload, InputSerial, IntentSerial, MapUnitId, MapUnitKind, MissionCancelKind, MissionCancelOrder,
    MissionCancelPrompt, NamedButtonEval, OrderedCommand, OrderedInput, PauseInput, PauseSnapshot, PressStamp, ProvinceId, Publication, PublicationEvent,
    PublicationLease, PublicationRoot, PublicationSeq, PublishedMapUnit, PublishedPlayerState, PublishedTime, ReceiptTransition, ResolvedDemand, Revision,
    ScriptedButtonAppearance, ScriptedButtonEval, ScriptedControlName as ControlName, ScriptedHostScope, ScriptedName, ScriptedProvince,
    ScriptedWindowTreeEval, SessionDate, SessionId, ShieldVisual, SimulationWriteback, SpeedPermissions, SpeedStepDirection, SpriteFrame, SubmitRefusal,
    Ticket as BusTicket, TicketOutcome, UnitMove, UnitSortKey, Viewer, WindowHoldId, WorldIncarnation, WritebackKind, MAX_INPUT_BATCH_PREFIX,
    MAX_ORDERED_INPUTS, MAX_OUTPUT_EVENTS, MAX_WINDOW_HOLDS,
};

pub use eu4_harmony_core_domain::input::{DisplayedObjectId, HostWindowId, IdlerId, ShieldHelperId};

use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::{
    dialogs::{offers::OfferId, SuccessionWarKey},
    input::GuiPos,
    Tag,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitSelection {
    Select(MapUnitId),
    Remove(MapUnitId),
}

impl UnitSelection {
    pub fn apply(self, units: &mut Vec<MapUnitId>) -> bool {
        let (Self::Select(id) | Self::Remove(id)) = self;
        if !units.contains(&id) {
            return false;
        }
        match self {
            Self::Select(_) => units.retain(|&u| u == id),
            Self::Remove(_) => units.retain(|&u| u != id),
        }
        true
    }
}

/// A native callback can retire the input list, even while rechecking
/// a binding. Use the command queue's world generation before touching
/// the dispatcher's old event or receiver again.
pub fn input_lifetime() -> impl Fn() -> Result<()> {
    let epoch = crate::actions::generation();
    move || {
        if crate::actions::generation() == epoch {
            Ok(())
        } else {
            Err("native input list retired".into())
        }
    }
}

#[derive(Clone, Copy)]
pub struct ShieldHighlight {
    pub tag: Tag,
    pub show_cores: bool,
}

/// The two original game strings before the tooltip clock selects one
/// or both for layout, with their native placement information.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TooltipContent {
    pub main: Vec<u8>,
    pub delayed: Vec<u8>,
    pub flags: [u8; 4],
    pub position: GuiPos,
}

pub fn trim_tooltip_whitespace(bytes: &[u8]) -> &[u8] {
    let is_ws = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    let start = bytes.iter().position(|&b| !is_ws(b)).unwrap_or(bytes.len());
    let end = bytes[start..].iter().rposition(|&b| !is_ws(b)).map_or(start, |i| start + i + 1);
    &bytes[start..end]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostedDialog {
    Action(OfferId),
    SuccessionWar(SuccessionWarKey),
}

use eu4_harmony_core_domain::publication::HoverContent;
impl From<HoverContent> for TooltipContent {
    fn from(content: HoverContent) -> Self {
        Self { main: content.main.into_bytes(), delayed: content.delayed.into_bytes(), flags: content.flags.to_raw(), position: GuiPos::new(0, 0) }
    }
}
