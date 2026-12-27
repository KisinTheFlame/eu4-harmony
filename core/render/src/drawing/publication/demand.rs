use super::*;
/// Evaluates `request(demand)` against `ring` and `demands` under the mailbox lock.
pub(in crate::drawing) fn handle_demand_request(
    ring: &mut PublicationRing,
    demands: &mut DemandTable,
    context: Option<&WorldContext>,
    request: DemandRequest,
) -> Result<DemandEvaluation, DemandError> {
    let Some(ctx) = context else {
        return Err(DemandError::Revoked);
    };
    let preserve_replaced_uncaptured = ring.is_slot_space_exhausted();
    let current_pub = ring.current_revision_publication(ctx);
    let current_root = current_pub.map(Publication::root);
    let all_satisfied = demands.apply(request, current_pub, preserve_replaced_uncaptured)?;
    if all_satisfied {
        if let Some(root) = current_root {
            return Ok(DemandEvaluation { outcome: DemandOutcome::Ready { root }, wake_worker: false });
        }
    }
    let should_wake_worker = demands.is_dirty() || ring.dirty_revision().is_some();
    Ok(DemandEvaluation { outcome: DemandOutcome::Pending, wake_worker: should_wake_worker })
}
