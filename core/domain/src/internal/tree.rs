use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub struct Cell {
    pub column: i32,
    pub row: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mission {
    pub key: GameText,
    pub icon: GameText,
    pub cell: Cell,
    pub completed: bool,
    pub eligible: bool,
    pub unlocked: bool,
    pub highlight: bool,
    pub targets: Box<[crate::ProvinceId]>,
    pub requirements: Box<[Cell]>,
    pub title: GameText,
    pub overview: Choice,
    pub conditions: Tip,
    pub rewards: Tip,
    pub country: Option<Tip>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCountry {
    pub tag: Tag,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub target: Tag,
    pub title: GameText,
    pub signature: MissionSignature,
    pub countries: Box<[MissionCountry]>,
    pub nodes: Box<[Mission]>,
    pub empty_cells: Box<[Cell]>,
}

/// Definition identity is local to this world. No native address leaves capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MissionSignature(pub u64);

impl Tree {
    pub fn bytes(&self) -> usize {
        self.title.byte_len()
            + std::mem::size_of_val(&*self.countries)
            + self.countries.iter().map(|entry| entry.tip.bytes()).sum::<usize>()
            + std::mem::size_of_val(&*self.nodes)
            + std::mem::size_of_val(&*self.empty_cells)
            + self
                .nodes
                .iter()
                .map(|n| {
                    n.key.byte_len()
                        + n.icon.byte_len()
                        + n.title.byte_len()
                        + n.overview.bytes()
                        + n.conditions.bytes()
                        + n.rewards.bytes()
                        + n.country.as_ref().map_or(0, Tip::bytes)
                        + std::mem::size_of_val(&*n.requirements)
                        + std::mem::size_of_val(&*n.targets)
                })
                .sum::<usize>()
    }
}
