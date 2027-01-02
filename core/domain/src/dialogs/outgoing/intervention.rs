use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participant {
    pub tag: Tag,
    pub name: GameText,
    pub shield_delayed: GameText,
    pub leader_tip: GameText,
    pub not_full_ally_tip: GameText,
    pub no_peace_tip: GameText,
    pub great_power: bool,
    pub leader: bool,
    pub no_full_ally: bool,
    pub no_peace: bool,
}

impl Participant {
    pub fn extra_bytes(&self) -> usize {
        len(&self.name) + len(&self.shield_delayed) + len(&self.leader_tip) + len(&self.not_full_ally_tip) + len(&self.no_peace_tip)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Intervention {
    pub name: GameText,
    pub score: GameText,
    pub goal: GameText,
    pub goal_delayed: GameText,
    pub progress: Option<i32>,
    pub allies: Box<[Participant]>,
    pub enemies: Box<[Participant]>,
}

impl Intervention {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + len(&self.name)
            + len(&self.score)
            + len(&self.goal)
            + len(&self.goal_delayed)
            + size_of_val(self.allies.as_ref())
            + size_of_val(self.enemies.as_ref())
            + self.allies.iter().chain(self.enemies.iter()).map(Participant::extra_bytes).sum::<usize>()
    }
}
