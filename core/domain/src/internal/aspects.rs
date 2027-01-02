use super::*;
use crate::ConfirmPrompt;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Church {
    pub kind: Rite,
    pub religion: GameText,
    pub name: GameText,
    pub power: GameText,
    pub power_tip: Tip,
    pub view_tip: Tip,
    pub view_sprite: GameText,
    pub slots: Box<[Slot]>,
    pub candidates: Box<[Aspect]>,
    pub celebrate: Choice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub empty: bool,
    pub available: bool,
    pub texture: GameText,
    pub choice: Choice,
    pub remove: Option<Confirmation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aspect {
    pub id: u64,
    pub category: Option<usize>,
    pub texture: GameText,
    pub description: Tip,
    pub effect: GameText,
    pub pick: Choice,
    pub add: Option<Confirmation>,
}

impl Church {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.religion.byte_len()
            + self.name.byte_len()
            + self.power.byte_len()
            + self.power_tip.bytes()
            + self.view_tip.bytes()
            + self.view_sprite.byte_len()
            + self.celebrate.bytes()
            + std::mem::size_of_val(&*self.slots)
            + self.slots.iter().map(|s| s.texture.byte_len() + s.choice.bytes() + s.remove.as_ref().map_or(0, Confirmation::bytes)).sum::<usize>()
            + std::mem::size_of_val(&*self.candidates)
            + self
                .candidates
                .iter()
                .map(|a| a.texture.byte_len() + a.description.bytes() + a.effect.byte_len() + a.pick.bytes() + a.add.as_ref().map_or(0, Confirmation::bytes))
                .sum::<usize>()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmation {
    pub change: Change,
    pub prompt: ConfirmPrompt,
}

impl Confirmation {
    pub fn bytes(&self) -> usize {
        self.change.bytes() + self.prompt.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Change {
    pub religion: GameText,
    pub key: String,
    pub operation: Operation,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    Add,
    Remove,
    Category { category: usize, replace: Option<Replacement> },
    Celebrate,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Replacement {
    pub index: usize,
    pub previous: String,
}

impl Change {
    pub fn remove(&self) -> bool {
        self.operation == Operation::Remove
    }

    pub fn bytes(&self) -> usize {
        self.religion.byte_len()
            + self.key.len()
            + match &self.operation {
                Operation::Category { replace: Some(slot), .. } => slot.previous.len(),
                _ => 0,
            }
    }
}
