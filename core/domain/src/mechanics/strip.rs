use super::GameText;
use super::Window;
use crate::Tag;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripKind {
    Panel(Window),
    Factions(FactionLayout),
    Revolution { target: Tag, center: Option<crate::ProvinceId> },
    ReligiousReforms,
    Blessings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactionLayout {
    Country([u8; 3]),
    Merchant,
    Revolutionary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub kind: StripKind,
    pub frame: i32,
    pub number: GameText,
    pub main_tooltip: GameText,
    pub delayed_tooltip: GameText,
    pub glow: bool,
}

impl Slot {
    pub fn bytes(&self) -> usize {
        self.number.byte_len() + self.main_tooltip.byte_len() + self.delayed_tooltip.byte_len()
    }
}

impl FactionLayout {
    pub fn template(self) -> Vec<u8> {
        match self {
            Self::Country(tag) => [tag.as_slice(), b"_faction_view"].concat(),
            Self::Merchant => b"merchant_republic_faction_view".to_vec(),
            Self::Revolutionary => b"revolutionary_republic_faction_view".to_vec(),
        }
    }
}
