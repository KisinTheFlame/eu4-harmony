use super::*;
use crate::ProvinceId;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Province,
    Capital,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    pub province: ProvinceId,
    pub place: Place,
    pub before: GameText,
    pub after: GameText,
}

impl Rename {
    pub const MAX_BYTES: usize = 256;
    pub fn changed(&self) -> bool {
        changed(&self.before, &self.after)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitChange {
    pub id: crate::MapUnitId,
    pub before: GameText,
    pub after: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subunit {
    pub unit: crate::MapUnitId,
    pub id: u64,
    pub before: GameText,
    pub after: GameText,
}

impl Subunit {
    pub fn changed(&self) -> bool {
        !self.after.as_bytes().is_empty() && changed(&self.before, &self.after)
    }
}

pub fn changed(before: &GameText, after: &GameText) -> bool {
    before != after
        && len(before) <= Rename::MAX_BYTES
        && len(after) <= Rename::MAX_BYTES
        && !after.as_bytes().iter().any(|b| b.is_ascii_control() || *b == b'"')
}
