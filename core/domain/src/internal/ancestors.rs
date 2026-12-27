use super::*;
use std::mem::size_of_val;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ancestors {
    pub chosen: Box<[Ancestor]>,
    pub add_tip: Tip,
    pub candidates: Box<[Candidate]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ancestor {
    pub sprite: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub id: u64,
    pub name: GameText,
    pub effect: GameText,
    pub tip: Tip,
    pub pick: Choice,
}

impl Ancestors {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.add_tip.bytes()
            + size_of_val(&*self.chosen)
            + self.chosen.iter().map(|a| a.sprite.byte_len() + a.tip.bytes()).sum::<usize>()
            + size_of_val(&*self.candidates)
            + self.candidates.iter().map(|c| c.name.byte_len() + c.effect.byte_len() + c.tip.bytes() + c.pick.bytes()).sum::<usize>()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub id: u64,
    pub slot: usize,
    pub cost: i32,
}
