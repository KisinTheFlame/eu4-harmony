use super::*;
use crate::ConfirmPrompt;
use formatting::Tip;

use std::ffi::CStr;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Goal {
    Initial,
    NoCasusBelli,
    Offered { cb: GameText, kind: GameText, province: i32, country: Option<Tag> },
}

impl Goal {
    pub fn bytes(&self) -> usize {
        match self {
            Self::Offered { cb, kind, .. } => len(cb) + len(kind),
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclareWarDraft {
    pub sender: Tag,
    pub target: Tag,
    pub goal: Goal,
    pub colonial_war: bool,
    pub called: Vec<Tag>,
    pub promised: Vec<Tag>,
    pub co_belligerents: Vec<Tag>,
}

impl DeclareWarDraft {
    pub fn new(sender: Tag, target: Tag) -> Self {
        Self { sender, target, goal: Goal::Initial, colonial_war: false, called: vec![], promised: vec![], co_belligerents: vec![] }
    }
    pub fn variable_bytes(&self) -> usize {
        self.goal.bytes() + (self.called.len() + self.promised.len() + self.co_belligerents.len()) * size_of::<Tag>()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalRow {
    pub goal: Option<Goal>,
    pub name: GameText,
    pub sprite: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Participant {
    pub tag: Tag,
    pub name: GameText,
    pub call_frame: i32,
    pub can_call: bool,
    pub call_tip: Tip,
    pub land: bool,
    pub land_tip: Tip,
    pub acceptance: Option<i32>,
    pub acceptance_tip: Tip,
    pub coalition: Option<Tip>,
    pub favors: bool,
    pub cost_tip: Tip,
}

impl Participant {
    pub fn bytes(&self) -> usize {
        len(&self.name)
            + self.call_tip.bytes()
            + self.land_tip.bytes()
            + self.acceptance_tip.bytes()
            + self.coalition.as_ref().map_or(0, Tip::bytes)
            + self.cost_tip.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Force {
    pub label: &'static CStr,
    pub icon: &'static CStr,
    pub value: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evaluation {
    pub draft: DeclareWarDraft,
    pub title: GameText,
    pub description: GameText,
    pub left: GameText,
    pub right: GameText,
    pub allowed: bool,
    pub agree: Tip,
    pub confirm_prompt: Option<ConfirmPrompt>,
    pub expansion: Option<GameText>,
    pub expansion_tip: Tip,
    pub colonial: bool,
    pub colonial_enabled: bool,
    pub colonial_tip: Tip,
    pub allies_title: GameText,
    pub no_cb: bool,
    pub goals: Vec<GoalRow>,
    pub allies: Vec<Participant>,
    pub enemies: Vec<Participant>,
    pub cost: GameText,
    pub forces: Vec<Force>,
    pub incomplete: bool,
    pub fog: Tip,
}

impl Evaluation {
    pub fn variable_bytes(&self) -> usize {
        self.draft.variable_bytes()
            + len(&self.title)
            + len(&self.description)
            + len(&self.left)
            + len(&self.right)
            + self.agree.bytes()
            + self.confirm_prompt.as_ref().map_or(0, ConfirmPrompt::bytes)
            + self.expansion.as_ref().map_or(0, len)
            + self.expansion_tip.bytes()
            + self.colonial_tip.bytes()
            + len(&self.allies_title)
            + len(&self.cost)
            + self.fog.bytes()
            + self
                .goals
                .iter()
                .map(|r| size_of::<GoalRow>() + r.goal.as_ref().map_or(0, Goal::bytes) + len(&r.name) + len(&r.sprite) + r.tip.bytes())
                .sum::<usize>()
            + self.allies.iter().chain(&self.enemies).map(|r| size_of::<Participant>() + r.bytes()).sum::<usize>()
            + self.forces.iter().map(|r| size_of::<Force>() + len(&r.value) + r.tip.bytes()).sum::<usize>()
    }
}
