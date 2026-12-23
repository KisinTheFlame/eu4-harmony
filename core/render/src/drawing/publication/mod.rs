//! Immutable publication bus, bounded FIFO input/event queues, and
//! explicit-ownership simulation [`Executor`] shared between the simulation
//! thread and the OS main thread.
//!
//! Four primary operations form the host contract on [`Executor`]:
//! - [`Executor::acquire`]: pin one immutable [`Publication`] for a GUI pass;
//! - [`Executor::request`]: replace desired pure reads by scope and operation;
//! - [`Executor::submit`] / [`Executor::submit_batch`]: admit ordered input(s) or refuse explicitly;
//! - [`Executor::take_events`]: consume FIFO receipts, writebacks, and root-bound
//!   hover results once, releasing capacity upon [`EventBatch::acknowledge`].

pub(in crate::drawing) mod demand;
mod events;
mod identity;
mod input;
pub mod queues;
pub(in crate::drawing) mod ring;
mod snapshot;
pub mod units;
pub use units::*;

pub(super) fn points() -> Vec<eu4_harmony_core_native::points::Point> {
    units::points()
}

pub use crate::input::HeldModifiers;
pub use eu4_harmony_core_world::domain::alerts::{AlertAction, AlertSlotId, PublishedAlerts};
pub use eu4_harmony_core_world::domain::outliner::{Order as OutlinerOrder, OutlinerRowKey, PublishedOutliner};
pub use eu4_harmony_core_world::ScriptedControlName as ScriptedName;
pub use eu4_harmony_core_world::{
    commands::{
        movement::{ArmyMissionKind, AutoTransportPrompt, MissionCancelKind, MissionCancelOrder, MissionCancelPrompt, MAX_ORDERED_INPUTS},
        ConfirmedTransport, DecisionSeed, EventNumber, EventOptionIndex, QuestionId, UnitMove,
    },
    domain::{DomainCommand, EnvoySlotTarget, MapUnitId, MapUnitKind, ProvinceId, ProvinceStateFlags, ProvinceVisibility, PublishedTopbar, RelationFlags},
    economy::{
        CountryPageIndex, CountryPageSelection, EconomyControlSlots, EconomySliders, GameText, MaintenanceSettings, Permille, SpriteFrame, MAX_GAME_TEXT_BYTES,
    },
    scripted_gui::{
        ClickCustomButton, CustomWindowGate, HoverFlags, NamedButtonEval, NamedIconEval, NamedTextBoxEval, ScriptedButtonAppearance, ScriptedButtonEval,
        ScriptedChildWindowEval, ScriptedChildWindowSpec, ScriptedControlKind, ScriptedControlName, ScriptedHostScope, ScriptedIconEval, ScriptedProvince,
        ScriptedTextBoxEval, ScriptedWindowTreeEval, ScriptedWindowTreeSpec, ShieldAtlasSlot, ShieldFlagColor, ShieldPatternTextureId, ShieldVisual,
        ShieldVisualMode, MAX_SCRIPTED_GUI_CONTROLS, MAX_SCRIPTED_GUI_DEPTH, MAX_SCRIPTED_NAME_LEN,
    },
    CapacityError, ScriptedNameError,
};
pub use queues::{DispatchedInput, EventBatch};
pub(in crate::drawing) use ring::CheckedOutBuild;
pub use ring::{PublicationLease, MAX_PUBLICATION_SLOTS};

pub use demand::*;
pub use events::*;
pub use identity::*;
pub use input::*;
pub use snapshot::*;

#[cfg(any(test, feature = "testing"))]
pub use super::world::PublishError;
pub use super::world::{BusMetrics, Executor};
pub(in crate::drawing) use super::world::{
    CommandsTask, OrderedBatchTask, OrderedInputReport, PostedTicketUpdate, PureDemandTask, Session, SimulationCompletion, SimulationWork, TimeStepTask,
};

/// Returns the process-wide simulation and publication [`Executor`].
pub fn world_executor() -> &'static Executor {
    &super::WORLD_EXECUTOR
}
