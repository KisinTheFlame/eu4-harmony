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
pub mod units;

pub(super) fn points() -> Vec<eu4_harmony_core_native::points::Point> {
    units::points()
}

use eu4_harmony_core_domain::publication as contracts;
pub use eu4_harmony_core_domain::publication::*;

/// The ring samples mesh retirements at commit, after accepting the build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawingVisuals;
impl Visuals for DrawingVisuals {
    type Scene = super::scene::PublishedScene;
    type Flags = super::flags::Snapshot;
    type Layers = super::snapshot::PublishedLayers;
    type MeshStamp = super::meshes::MeshStamp;
    const PROVINCE_STRIDE: usize = eu4_harmony_core_native::objects::Province::SIZE;
    const NODE_STRIDE: usize = eu4_harmony_core_native::objects::world::trade_nodes::NODE_SIZE;
    fn mesh_stamp() -> Self::MeshStamp {
        super::meshes::mesh_stamp()
    }
    fn flag_bytes(flags: &Self::Flags) -> usize {
        flags.variable_bytes()
    }
}
pub type Publication = contracts::Publication<DrawingVisuals>;
pub type PublicationBuilder<'a> = contracts::PublicationBuilder<'a, DrawingVisuals>;
pub type PublicationLease<'a> = contracts::PublicationLease<'a, DrawingVisuals>;
pub type CheckedOutBuild = contracts::CheckedOutBuild<DrawingVisuals>;
pub type PublicationRing = contracts::PublicationRing<DrawingVisuals>;
pub type AcquiredSlot = contracts::AcquiredSlot<DrawingVisuals>;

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

pub(in crate::drawing) fn open_siege(m: &eu4_harmony_core_native::memory::Memory, view: usize, siege: SiegeIdentity) -> eu4_harmony_core_base::Result<()> {
    super::panels::provinces::OPEN_SIEGE.call(m, [view, siege.address()]).map(drop)
}
