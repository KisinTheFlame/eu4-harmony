use super::*;
use crate::ProvinceId;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Destination {
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    Province,
    Country,
    Area,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub name: GameText,
    pub province: ProvinceId,
    pub kind: MatchKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub home: Option<ProvinceId>,
    pub has_exact_match: bool,
    pub entries: Box<[Match]>,
}

impl Results {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(self.entries.as_ref()) + self.entries.iter().map(|r| len(&r.name)).sum::<usize>()
    }
}

pub const MAX_INPUT: usize = 256;
