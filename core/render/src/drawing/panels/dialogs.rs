//! War overview, peace negotiation, diplomatic offer, confirmation, and edit-box projection from pinned publications.
use super::PublicationLease;
use eu4_harmony_core_native::{memory::Memory, points::Point};

pub(super) fn points() -> Vec<Point> {
    Vec::new()
}

pub(super) fn reset() {}

pub(super) fn reproject(_m: &Memory, _idler: usize, _lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    valid()
}
