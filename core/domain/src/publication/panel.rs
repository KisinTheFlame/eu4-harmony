//! A GUI pass shares the original lease, including its epoch and release on drop.
use super::{DemandHandle, DemandKey, PublicationData, PublicationLease, ResolvedDemand, Visuals};
use std::ops::Deref;

pub trait LeaseHandle: std::fmt::Debug {
    fn publication(&self) -> &PublicationData;
    fn is_revoked(&self) -> bool;
    fn read(&self, handle: &DemandHandle) -> Option<&ResolvedDemand>;
    fn awaiting_publication(&self, handle: &DemandHandle) -> bool;
    /// Only the host that supplied the lease knows its visual types.
    fn as_any(&self) -> &dyn std::any::Any;
}

impl<V: Visuals + 'static> LeaseHandle for PublicationLease<'static, V> {
    fn publication(&self) -> &PublicationData {
        self.publication()
    }
    fn is_revoked(&self) -> bool {
        self.is_revoked()
    }
    fn read(&self, handle: &DemandHandle) -> Option<&ResolvedDemand> {
        self.read(handle)
    }
    fn awaiting_publication(&self, handle: &DemandHandle) -> bool {
        self.awaiting_publication(handle)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub type PanelLease<'a> = dyn LeaseHandle + 'a;

impl Deref for PanelLease<'_> {
    type Target = PublicationData;
    fn deref(&self) -> &PublicationData {
        self.publication()
    }
}

/// A lookup in one pinned publication. The bus reports demand registration
/// separately, since a newer publication may already exist.
#[derive(Debug, PartialEq, Eq)]
pub enum DemandOutcome<'a> {
    Ready(&'a ResolvedDemand),
    Pending,
    Revoked,
}

impl PanelLease<'_> {
    /// Window-bound reads must also validate their handle with read().
    pub fn demand(&self, key: &DemandKey) -> DemandOutcome<'_> {
        if self.is_revoked() {
            return DemandOutcome::Revoked;
        }
        match self.get_demand(key) {
            Some(entry) => DemandOutcome::Ready(&entry.value),
            None => DemandOutcome::Pending,
        }
    }
}
