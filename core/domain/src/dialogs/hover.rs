use super::*;
use crate::MapUnitId;
use crate::ProvinceId;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapTarget {
    Province(ProvinceId),
    Stack { province: ProvinceId, unit: u64, fleet: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hover {
    Mode { number: i32, shortcut: bool },
    Map { target: MapTarget, mode: i32, selected: Option<MapUnitId> },
    Shield { index: i32 },
    Control { name: GameText, def_main: GameText, def_delayed: GameText },
}
