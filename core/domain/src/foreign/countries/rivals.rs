use super::OpinionValue;
use crate::foreign::len;
use crate::foreign::rows;
use crate::foreign::Command;

use crate::foreign::GameText;
use crate::foreign::Order;
use crate::ConfirmPrompt;
use crate::Tag;
use crate::Tip;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub tag: Tag,
    pub enabled: bool,
    pub tip: Tip,
    pub remove: Option<ConfirmPrompt>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strength {
    pub value: i64,
    pub label: GameText,
    pub tip: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub tag: Tag,
    pub name: GameText,
    pub opinion: OpinionValue,
    pub army: Strength,
    pub navy: Strength,
    pub hostile: bool,
    pub tip: GameText,
    pub confirm: Option<(Command, ConfirmPrompt)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rivals {
    pub excluded: bool,
    pub unavailable: bool,
    pub at_war: bool,
    pub rivals: Box<[Shield]>,
    pub enemies: Box<[Shield]>,
    pub rival_tip: Tip,
    pub enemy_tip: Tip,
    pub hostile_tip: GameText,
    pub candidates: Box<[Candidate]>,
}

impl Rivals {
    pub fn bytes(&self) -> usize {
        let shield = |s: &Shield| s.tip.bytes() + s.remove.as_ref().map_or(0, ConfirmPrompt::bytes);
        self.rival_tip.bytes()
            + self.enemy_tip.bytes()
            + len(&self.hostile_tip)
            + rows(&self.rivals, shield)
            + rows(&self.enemies, shield)
            + rows(&self.candidates, |c| {
                len(&c.name)
                    + c.opinion.bytes()
                    + len(&c.army.label)
                    + len(&c.army.tip)
                    + len(&c.navy.label)
                    + len(&c.navy.tip)
                    + len(&c.tip)
                    + c.confirm.as_ref().map_or(0, |(cmd, prompt)| cmd.bytes() + prompt.bytes())
            })
    }
}

impl Command {
    pub fn remove_rival(actor: Tag, tag: Tag) -> Self {
        Self { actor, subject: Some(tag), order: Order::Rival { previous: tag } }
    }
}
