use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingUnlock {
    pub index: i32,
    pub tooltip: GameText,
    pub sprite: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ability {
    pub index: usize,
    pub name: GameText,
    pub sprite: GameText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CurrentUnit {
    pub name: GameText,
    pub tooltip: Tip,
}
