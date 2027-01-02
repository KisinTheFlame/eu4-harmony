use crate::MapUnitId;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SiegeArt {
    #[default]
    Default,
    Native,
    Asian,
    Muslim,
    Indian,
    Polynesian,
    African,
}

impl SiegeArt {
    pub fn from_key(key: &[u8]) -> Self {
        match key {
            b"northamericagfx" | b"southamericagfx" => Self::Native,
            b"muslimgfx" => Self::Muslim,
            b"asiangfx" => Self::Asian,
            b"indiangfx" => Self::Indian,
            b"polynesiangfx" => Self::Polynesian,
            b"africangfx" => Self::African,
            _ => Self::Default,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiegeView {
    pub art: SiegeArt,
    pub town_frame: Option<i32>,
    pub assault: bool,
    pub breach: bool,
    pub attacker_rebel_shield: Option<i32>,
    pub defender_rebel_shield: Option<i32>,
    pub attacker_morale: u8,
    pub defender_morale: u8,
    pub defender_status: i32,
    pub attacker_units: Box<[MapUnitId]>,
}
