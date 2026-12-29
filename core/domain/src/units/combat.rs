use super::*;
use std::hash::BuildHasher;
use std::hash::RandomState;
use std::sync::LazyLock;
/// A window can name its current binding without following it. This equality
/// test only matches battles already reached through the viewer.
/// It never identifies a command target or grants access to a battle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ViewBinding(u64);

impl ViewBinding {
    pub fn from_binding(value: usize) -> Option<Self> {
        static KEY: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        (value != 0).then(|| Self(KEY.hash_one(value)))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Formation {
    pub front: Box<[Option<usize>]>,
    pub back: Box<[Option<usize>]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct ShipDeployment {
    pub engaged: i32,
    pub reserve: i32,
    pub disengaged: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleModifier {
    pub key: GameText,
    pub value: i32,
    pub tip: Tip,
}

impl BattleModifier {
    pub fn bytes(&self) -> usize {
        self.key.byte_len() + self.tip.bytes()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub engagement_width: i32,
    pub ships: [ShipDeployment; 4],
    pub captured_ships: usize,
    pub captured_ships_tip: Tip,
    pub country: Option<Tag>,
    pub morale_percent: i32,
    pub max_morale: i32,
    pub discipline: i32,
    pub tactics: i32,
    pub discipline_help: GameText,
    pub leader: Option<Commander>,
    pub leader_tip: Tip,
    pub roll: i32,
    pub insufficient_support: bool,
    pub nomad_shock: Option<bool>,
    pub modifiers: Box<[BattleModifier]>,
    pub formation: Formation,
    pub troops: Box<[Subunit]>,
}

impl Side {
    pub fn bytes(&self) -> usize {
        size_of_val(&*self.formation.front)
            + size_of_val(&*self.formation.back)
            + size_of_val(&*self.troops)
            + self.troops.iter().map(Subunit::bytes).sum::<usize>()
            + size_of_val(&*self.modifiers)
            + self.modifiers.iter().map(BattleModifier::bytes).sum::<usize>()
            + self.leader.as_ref().map_or(0, Commander::bytes)
            + self.leader_tip.bytes()
            + self.captured_ships_tip.bytes()
            + self.discipline_help.byte_len()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BattleView {
    pub number: u32,
    pub naval: bool,
    pub inland_sea: bool,
    pub location: GameText,
    pub no_commander: GameText,
    pub terrain_sprite: GameText,
    pub terrain_tip: Tip,
    pub phase: i32,
    pub phase_name: GameText,
    pub morale_label: GameText,
    pub may_retreat: bool,
    pub retreat_help: GameText,
    pub width_help: GameText,
    pub duration: i32,
    pub attacker: Side,
    pub defender: Side,
}

impl BattleView {
    pub fn bytes(&self) -> usize {
        self.width_help.byte_len()
            + self.retreat_help.byte_len()
            + self.location.byte_len()
            + self.no_commander.byte_len()
            + self.terrain_sprite.byte_len()
            + self.terrain_tip.bytes()
            + self.phase_name.byte_len()
            + self.morale_label.byte_len()
            + self.attacker.bytes()
            + self.defender.bytes()
    }
}
