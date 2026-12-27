use crate::{self as domain, MapUnitId, MapUnitKind, ProvinceId, Tag};
use std::collections::HashSet;
pub const MAX_GROUP: usize = MAX_ORDERED_INPUTS;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmedTransport {
    armies: Box<[MapUnitId]>,
    fleets: Box<[MapUnitId]>,
    pub force: bool,
    pub shift: bool,
}
impl ConfirmedTransport {
    pub fn new(armies: &[MapUnitId], fleets: &[MapUnitId], force: bool, shift: bool) -> Option<Self> {
        Self::valid_groups(armies, fleets).then(|| Self { armies: armies.into(), fleets: fleets.into(), force, shift })
    }
    pub fn valid_groups(armies: &[MapUnitId], fleets: &[MapUnitId]) -> bool {
        let mut seen = HashSet::new();
        [(armies, MapUnitKind::Army), (fleets, MapUnitKind::Navy)]
            .into_iter()
            .all(|(group, kind)| !group.is_empty() && group.len() <= MAX_GROUP && group.iter().all(|u| u.kind == kind && seen.insert(u.id)))
    }
    pub fn armies(&self) -> &[MapUnitId] {
        &self.armies
    }
    pub fn fleets(&self) -> &[MapUnitId] {
        &self.fleets
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoTransportPrompt {
    pub text: domain::ConfirmPrompt,
    pub actor: Tag,
    pub destination: ProvinceId,
    pub shift: bool,
    pub force: bool,
    pub armies: Box<[MapUnitId]>,
    pub candidate_fleets: Box<[MapUnitId]>,
}

impl AutoTransportPrompt {
    pub fn variable_bytes(&self) -> usize {
        self.text.bytes() + (self.armies.len() + self.candidate_fleets.len()) * std::mem::size_of::<MapUnitId>()
    }
}
/// A confirmed move and its cancellations must fit in the ordered input queue.
pub const MAX_ORDERED_INPUTS: usize = 256;

/// One command per ticket. Expand a group or a fleet's cargo at submission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitMove {
    /// Capture the modifier at input time. Only AutoTransport can authorize a transport command.
    Direct {
        unit: MapUnitId,
        shift: bool,
        force_transport: bool,
    },
    Unload {
        fleet: MapUnitId,
        army: MapUnitId,
        shift: bool,
    },
    AutoTransport(ConfirmedTransport),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmyMissionKind {
    Drilling,
    RebelHunt,
    CarpetSiege,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionCancelKind {
    Drilling,
    RebelHunt,
    CarpetSiege,
    DrillingLoad,
}

impl MissionCancelKind {
    pub fn mission(self) -> ArmyMissionKind {
        match self {
            Self::Drilling | Self::DrillingLoad => ArmyMissionKind::Drilling,
            Self::RebelHunt => ArmyMissionKind::RebelHunt,
            Self::CarpetSiege => ArmyMissionKind::CarpetSiege,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MissionCancelOrder {
    Direct { unit: MapUnitId, shift: bool, force_transport: bool },
    Unload { fleet: MapUnitId, armies: Box<[MapUnitId]>, shift: bool },
}

impl MissionCancelOrder {
    pub fn moves(&self) -> impl Iterator<Item = UnitMove> + '_ {
        let units = match self {
            Self::Direct { unit, .. } => std::slice::from_ref(unit),
            Self::Unload { armies, .. } => armies.as_ref(),
        };
        units.iter().map(|&unit| match *self {
            Self::Direct { shift, force_transport, .. } => UnitMove::Direct { unit, shift, force_transport },
            Self::Unload { fleet, shift, .. } => UnitMove::Unload { fleet, army: unit, shift },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCancelPrompt {
    pub text: domain::ConfirmPrompt,
    pub actor: Tag,
    pub destination: ProvinceId,
    pub order: MissionCancelOrder,
    pub kind: MissionCancelKind,
    pub cancel_armies: Box<[MapUnitId]>,
}

impl MissionCancelPrompt {
    pub fn variable_bytes(&self) -> usize {
        let cargo = match &self.order {
            MissionCancelOrder::Direct { .. } => 0,
            MissionCancelOrder::Unload { armies, .. } => size_of_val(&**armies),
        };
        self.text.bytes() + size_of_val(&*self.cancel_armies) + cargo
    }
}
