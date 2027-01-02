//! One registration per live page or caller key. A hidden page keeps its
//! binding until the host or viewer changes, including across a frozen publication.
use super::{next_intent_serial, on_gui_thread, panel_bus, BindingLifetime, HostWindowId, PublicationLease, PublicationRoot, ResolvedDemand};
#[cfg(test)]
use crate::host::PanelBus as _;
use crate::publication::{CapacityError, DemandError, DemandHandle, DemandKey, MAX_DEMAND_CONSUMERS};
use std::{collections::BTreeMap, sync::Mutex};

pub struct PageDemands<K = HostWindowId>(Mutex<BTreeMap<K, DemandHandle>>);

impl<K> PageDemands<K> {
    pub const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    pub fn reset(&self) {
        let retired = std::mem::take(&mut *self.0.lock().unwrap());
        for handle in retired.into_values() {
            panel_bus().invalidate_binding(handle.binding());
        }
    }
}

impl<K> Default for PageDemands<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K> Drop for PageDemands<K> {
    fn drop(&mut self) {
        self.reset();
    }
}

impl<K: Ord> PageDemands<K> {
    pub fn request(&self, owner: K, context: PublicationRoot, key: DemandKey) -> Result<BindingLifetime, DemandError> {
        if !on_gui_thread() {
            return Err(DemandError::Revoked);
        }
        let bus = panel_bus();
        if !bus.active_context().is_some_and(|active| context.same_context(&active.root())) {
            return Err(DemandError::Revoked);
        }
        let mut entries = self.0.lock().unwrap();
        if let Some(entry) = entries.get(&owner) {
            if entry.context.same_context(&context) && entry.key == key {
                return Ok(entry.binding());
            }
        }
        if let Some(old) = entries.remove(&owner) {
            bus.invalidate_binding(old.binding());
        }
        if entries.len() >= MAX_DEMAND_CONSUMERS {
            return Err(DemandError::ConsumerCapacityExceeded(CapacityError { limit: MAX_DEMAND_CONSUMERS, requested: entries.len() + 1 }));
        }
        let binding = bus.next_binding_lifetime();
        let handle = bus.register_demand(context, key, binding, next_intent_serial())?;
        entries.insert(owner, handle);
        Ok(binding)
    }

    pub fn read<'a>(&self, owner: &K, lease: &'a PublicationLease<'_>) -> Option<&'a ResolvedDemand> {
        let entries = self.0.lock().unwrap();
        let entry = entries.get(owner)?;
        if !on_gui_thread() || lease.is_revoked() || !entry.context.same_context(&lease.root()) {
            return None;
        }
        lease.read(entry)
    }

    pub fn remove(&self, owner: &K) {
        let retired = self.0.lock().unwrap().remove(owner);
        if let Some(old) = retired {
            panel_bus().invalidate_binding(old.binding());
        }
    }

    pub fn awaiting_publication(&self, owner: &K, lease: &PublicationLease<'_>) -> bool {
        self.0.lock().unwrap().get(owner).is_some_and(|entry| lease.awaiting_publication(entry))
    }

    /// Whether `owner` already has a registered demand for `lease`'s viewer
    /// context whose initial publication has arrived.
    pub fn ready_to_reveal(&self, owner: &K, lease: &PublicationLease<'_>) -> bool {
        if !on_gui_thread() || lease.is_revoked() {
            return false;
        }
        self.0.lock().unwrap().get(owner).is_some_and(|entry| entry.context.same_context(&lease.root()) && !lease.awaiting_publication(entry))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{panels::test_publication_lock, publication::*};
    use eu4_harmony_core_domain::{self as domain, Tag};
    use std::{
        collections::{BTreeSet, HashSet},
        hash::{DefaultHasher, Hash, Hasher},
    };

    #[test]
    fn a_panel_lease_keeps_its_results_until_the_world_revokes_it() {
        use eu4_harmony_core_domain::publication::panel::DemandOutcome;
        let _guard = test_publication_lock();
        let bus = panel_bus();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let key = DemandKey::new(DemandScope::Viewer, PureOperation::Development(domain::development::Query::Empty));
        let value = ResolvedDemand::Development(Box::new(domain::development::Snapshot::Empty));
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let first = crate::host().acquire().unwrap();
        let root = bus.publish_initial(Revision::new(2), |b| b.insert_demand(key.clone(), value.clone())).unwrap();
        let initial = first.sequence();
        let nested = crate::host().acquire().unwrap();
        assert!(std::ptr::eq(first.publication(), nested.publication()));
        drop(first);
        assert_eq!(nested.demand(&key), DemandOutcome::Pending);
        drop(nested);
        let second = crate::host().acquire().unwrap();
        assert_ne!(initial, second.sequence());
        assert_eq!(second.root(), root);
        assert_eq!(second.demand(&key), DemandOutcome::Ready(&value));
        bus.reset_world(true);
        assert_eq!(second.demand(&key), DemandOutcome::Revoked);
    }

    #[test]
    fn page_queries_round_trip_and_retired_bindings_cannot_read_even_a_pinned_result() {
        let _guard = test_publication_lock();
        let bus = panel_bus();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let demands = PageDemands::new();
        let cases = [
            (PureOperation::Development(domain::development::Query::Empty), ResolvedDemand::Development(Box::new(domain::development::Snapshot::Empty))),
            (PureOperation::Governance(domain::governance::Query::Empty), ResolvedDemand::Governance(Box::new(domain::governance::Snapshot::Empty))),
            (PureOperation::Foreign(domain::foreign::Query::Empty), ResolvedDemand::Foreign(Box::new(domain::foreign::Snapshot::Empty))),
            (PureOperation::Internal(domain::internal::Query::Empty), ResolvedDemand::Internal(Box::new(domain::internal::Snapshot::Empty))),
            (PureOperation::Mechanic(domain::mechanics::Query::Empty), ResolvedDemand::Mechanic(Box::new(domain::mechanics::Snapshot::Empty))),
        ]
        .map(|(q, value)| (DemandKey::new(DemandScope::Viewer, q), value));
        let mut sorted = BTreeSet::new();
        let mut hashes = HashSet::new();
        for (i, (key, _)) in cases.iter().enumerate() {
            assert!(sorted.insert(key));
            let mut h = DefaultHasher::new();
            key.hash(&mut h);
            assert!(hashes.insert(h.finish()));
            let binding = demands.request(i, root, key.clone()).unwrap();
            assert_eq!(demands.request(i, root, key.clone()), Ok(binding));
        }
        bus.publish_initial(Revision::new(1), |b| {
            assert_eq!(b.insert_demand(cases[0].0.clone(), cases[1].1.clone()), Err(DemandWriteError::KindMismatch));
            for (key, value) in &cases {
                b.insert_demand(key.clone(), value.clone())?;
            }
            Ok(())
        })
        .unwrap();
        let lease = bus.acquire().unwrap();
        for (i, (_, value)) in cases.iter().enumerate() {
            assert_eq!(demands.read(&i, &lease), Some(value));
            assert!(!demands.awaiting_publication(&i, &lease));
        }
        let old = demands.0.lock().unwrap().get(&0).unwrap().clone();
        demands.request(0, root, cases[1].0.clone()).unwrap();
        assert!(lease.read(&old).is_none());
        assert!(!lease.awaiting_publication(&old));
        assert!(demands.read(&0, &lease).is_none());
        assert!(demands.awaiting_publication(&0, &lease));
        demands.remove(&1);
        assert!(!demands.awaiting_publication(&1, &lease));
        assert!(demands.read(&1, &lease).is_none());
        let old = demands.0.lock().unwrap().get(&2).unwrap().clone();
        demands.reset();
        assert!(lease.read(&old).is_none());
    }
}
