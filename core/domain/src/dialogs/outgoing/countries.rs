use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Picker {
    Ally,
    Relations,
    Enforce,
    Intervene,
}

impl Picker {
    pub fn for_token(token: u32) -> Option<Self> {
        match token {
            0x3375 | 0x3bcb => Some(Self::Ally),
            0x3bcd => Some(Self::Relations),
            0x2dda => Some(Self::Enforce),
            0x343e => Some(Self::Intervene),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub tag: Tag,
    pub name: GameText,
    pub enabled: bool,
    pub reason: GameText,
}
