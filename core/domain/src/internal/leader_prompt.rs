use super::GameText;
use crate::MapUnitId;
use crate::MapUnitKind;
use std::hash::Hash;
use std::hash::{DefaultHasher, Hasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Request {
    // Four recruit buttons followed by ruler, heir and consort.
    pub index: usize,
    pub unit: Option<MapUnitId>,
    pub previous: u64,
    pub clicked: u32,
}

impl Request {
    pub fn new(index: usize, unit: Option<MapUnitId>) -> Option<Self> {
        (index < 7 && unit.is_none_or(|u| (u.kind == MapUnitKind::Navy) == matches!(index, 1 | 3))).then(|| Self {
            index,
            unit,
            previous: fingerprint(&[]),
            clicked: 0,
        })
    }

    // Use the instant of the click for every evaluation of the same demand.
    pub fn at_click(self, time: std::time::SystemTime) -> Self {
        Self { clicked: time.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as u32, ..self }
    }

    pub fn reroll(self, previous: &[u8]) -> Self {
        Self { previous: fingerprint(previous), ..self }
    }

    pub fn kind(self) -> usize {
        self.index.min(4)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub title: GameText,
    pub description: GameText,
    pub random_tip: GameText,
    pub name_tip: GameText,
    pub order: Order,
}

impl Form {
    pub fn bytes(&self) -> usize {
        size_of::<Self>() + self.title.byte_len() + self.description.byte_len() + self.random_tip.byte_len() + self.name_tip.byte_len() + self.order.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub request: Request,
    pub royal: Option<u64>,
    pub name: Option<GameText>,
    pub female: bool,
}

impl Order {
    pub fn request(&self) -> Request {
        self.request
    }

    pub fn bytes(&self) -> usize {
        self.name.as_ref().map_or(0, GameText::byte_len)
    }
}

pub fn fingerprint(name: &[u8]) -> u64 {
    let mut hash = DefaultHasher::new();
    name.hash(&mut hash);
    hash.finish()
}
