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

pub mod queues;
pub mod ring;
pub mod types;
pub mod units;
pub use units::*;

pub use queues::{DispatchedInput, EventBatch};
pub use ring::{CheckedOutBuild, PublicationLease, MAX_PUBLICATION_SLOTS};
pub use types::*;

pub use super::world::{
    BusMetrics, CommandsTask, Executor, ExplicitAccess, NormalLease, OrderedBatchTask, OrderedInputReport, PostedTicketUpdate, PublishError, PureDemandTask,
    Session, SimulationCompletion, SimulationDispatch, SimulationWork, TaskToken, TimeStepTask,
};

/// Returns the process-wide simulation and publication [`Executor`].
pub fn world_executor() -> &'static Executor {
    &super::WORLD_EXECUTOR
}
