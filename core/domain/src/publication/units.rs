use super::*;
use crate::{units::ViewBinding, Tag};
pub const MAX_PUBLISHED_ARROWS: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedUnitArrow {
    pub id: MapUnitId,
    pub style_name: Box<[u8]>,
    pub provinces: Box<[i32]>,
    pub path_points: Box<[[u32; 3]]>,
    pub anchor: [u32; 3],
    pub total_len: u32,
    pub place_offset: u32,
    pub at_origin: bool,
    pub target_progress: u32,
    pub raw_advance: u32,
    pub flag: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedMovementArrows {
    pub entries: Box<[PublishedUnitArrow]>,
}

impl PublishedMovementArrows {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.entries) + self.entries.iter().map(|a| a.style_name.len() + size_of_val(&*a.provinces) + size_of_val(&*a.path_points)).sum::<usize>()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnitSortKey {
    pub regiment_count: u32,
    pub strength_milli: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedMapUnit {
    pub id: MapUnitId,
    pub owner: Tag,
    pub province: ProvinceId,
    pub next_path_province: Option<ProvinceId>,
    pub in_combat: bool,
    pub displayable_battle: Option<ViewBinding>,
    pub displayable_siege: Option<SiegeIdentity>,
    pub stack_slot: u8,
    pub world_pos: [u32; 3],
    pub sort_key: UnitSortKey,
    pub selectable: bool,
    pub embarked: bool,
    pub retreating: bool,
    pub locked: bool,
    pub transport_capacity: u32,
    pub aboard: Box<[MapUnitId]>,
    /// Visibility filtering is intentional. Only capacity limits prevent a full landing.
    pub aboard_complete: bool,
}
impl PublishedMapUnit {
    pub fn siege(&self) -> Option<SiegeIdentity> {
        self.displayable_siege
    }

    /// Preserve the native cargo order for a single atomic submit_batch.
    pub fn unload_orders(&self, destination: ProvinceId, shift: bool) -> impl Iterator<Item = OrderedCommand> + '_ {
        self.aboard.iter().map(move |&army| OrderedCommand::MoveUnits {
            actor: self.owner,
            destination,
            order: UnitMove::Unload { fleet: self.id, army, shift },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedMapUnits {
    pub entries: Box<[PublishedMapUnit]>,
    pub complete: bool,
}

impl Default for PublishedMapUnits {
    fn default() -> Self {
        Self { entries: Box::default(), complete: true }
    }
}
