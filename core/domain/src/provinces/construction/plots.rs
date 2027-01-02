use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plot {
    pub key: GameText,
    pub sprites: Vec<GameText>,
    pub kind: PlotKind,
    pub tip: Tip,
}

impl Plot {
    pub fn bytes(&self) -> usize {
        self.key.byte_len() + self.tip.bytes() + self.sprites.capacity() * size_of::<GameText>() + self.sprites.iter().map(GameText::byte_len).sum::<usize>()
    }

    pub fn vacant(kind: PlotKind, tip: Tip) -> Self {
        Self { key: GameText::empty(), sprites: vec![], kind, tip }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotKind {
    Constructing { percent: u8, cancel: Option<Action> },
    Built { upgrade: Option<Action>, destroy: Option<Action> },
    Empty,
    Locked { required: i32, available: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridOverlay {
    None,
    AlreadyBuilt,
    CannotSelect,
    CannotAfford,
    Obsolete { cannot_afford: bool },
    Built,
    GoldManufactory { can_select: bool, can_afford: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridBuilding {
    pub toggle_key: GameText,
    pub sprite_key: GameText,
    pub gold_manufactory: bool,
    pub cost: GameText,
    pub enabled: bool,
    pub left_click: bool,
    pub action: Option<Action>,
    pub overlay: GridOverlay,
    pub tip: Tip,
}

impl GridBuilding {
    pub fn bytes(&self) -> usize {
        self.toggle_key.byte_len() + self.sprite_key.byte_len() + self.cost.byte_len() + self.tip.bytes()
    }
}
