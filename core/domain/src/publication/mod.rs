//! Immutable publications, bounded input and event queues, and demand tracking.
mod demand;
mod events;
mod identity;
mod input;
pub mod panel;
pub mod queues;
pub mod ring;
mod snapshot;
mod stored;
mod units;
pub use crate::alerts::{AlertAction, AlertSlotId, PublishedAlerts};
pub use crate::input::HeldModifiers;
pub use crate::outliner::{Order as OutlinerOrder, OutlinerRowKey, PublishedOutliner};
pub use crate::ScriptedControlName as ScriptedName;
pub use crate::{
    commands::{
        movement::{ArmyMissionKind, AutoTransportPrompt, MissionCancelKind, MissionCancelOrder, MissionCancelPrompt, MAX_ORDERED_INPUTS},
        ConfirmedTransport, DecisionSeed, EventNumber, EventOptionIndex, QuestionId, UnitMove,
    },
    economy::{
        CountryPageIndex, CountryPageSelection, EconomyControlSlots, EconomySliders, GameText, MaintenanceSettings, Permille, SpriteFrame, MAX_GAME_TEXT_BYTES,
    },
    scripted_gui::{
        ClickCustomButton, CustomWindowGate, HoverFlags, NamedButtonEval, NamedIconEval, NamedTextBoxEval, ScriptedButtonAppearance, ScriptedButtonEval,
        ScriptedChildWindowEval, ScriptedChildWindowSpec, ScriptedControlKind, ScriptedControlName, ScriptedHostScope, ScriptedIconEval, ScriptedProvince,
        ScriptedTextBoxEval, ScriptedWindowTreeEval, ScriptedWindowTreeSpec, ShieldAtlasSlot, ShieldFlagColor, ShieldPatternTextureId, ShieldVisual,
        ShieldVisualMode, MAX_SCRIPTED_GUI_CONTROLS, MAX_SCRIPTED_GUI_DEPTH, MAX_SCRIPTED_NAME_LEN,
    },
    CapacityError, DomainCommand, EnvoySlotTarget, MapUnitId, MapUnitKind, ProvinceId, ProvinceStateFlags, ProvinceVisibility, PublishedTopbar, RelationFlags,
    ScriptedNameError,
};

pub use demand::*;
pub use events::*;
pub use identity::*;
pub use input::*;
pub use panel::{LeaseHandle, PanelLease};
pub use queues::*;
pub use ring::*;
pub use snapshot::*;
pub use stored::*;
pub use units::*;
