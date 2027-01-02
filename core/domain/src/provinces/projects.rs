use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boost {
    Manpower,
    Money,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRow {
    pub name: GameText,
    pub sprite: GameText,
    pub picture: Tip,
    pub present: bool,
    pub tier: Option<u8>,
    pub tiers: [Tip; 4],
    pub build: Option<Action>,
    pub relocate: Option<Action>,
    pub money: Option<Action>,
    pub manpower: Option<Action>,
    pub progress: Option<ProgressBar>,
}

impl ProjectRow {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.sprite.byte_len()
            + self.picture.bytes()
            + self.tiers.iter().map(Tip::bytes).sum::<usize>()
            + self.progress.as_ref().map_or(0, |bar| bar.tip.bytes() + bar.cancel_tip.byte_len())
    }
}

pub mod descriptions;
