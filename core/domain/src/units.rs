use super::MapUnitId;
use super::Tip;
use crate::economy::GameText;
use crate::internal::leaders as native_leaders;
use crate::{ConfirmPrompt, Tag};
pub use combat::BattleModifier;
pub use combat::BattleView;
pub use combat::Formation;
pub use combat::ShipDeployment;
pub use combat::Side;
pub use combat::ViewBinding;
pub use orders::missions::regions::MissionDialog;
pub use orders::missions::regions::MissionRegion;
pub use orders::Action;
pub use orders::Choice;
pub use orders::Command;
pub use orders::Mission;
pub use orders::MissionNode;
use std::collections::HashMap;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Query {
    pub combat: Option<ViewBinding>,
    pub leaders: bool,
    pub mission: Option<Mission>,
    pub areas: Box<[i32]>,
    /// The GUI supplies the entire selection in merge order.
    pub selected: Box<[MapUnitId]>,
    /// A local subset expires as soon as the source selection changes.
    pub basis: Box<[MapUnitId]>,
    /// The order of cards retained by the GUI. An empty slice follows the selection.
    pub cards: Box<[MapUnitId]>,
}

impl Query {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.areas) + size_of_val(&*self.cards) + size_of_val(&*self.basis) + size_of_val(&*self.selected)
    }

    pub fn select_cards<Unit>(&self, selected: &mut Vec<(MapUnitId, Unit)>) -> Box<[MapUnitId]> {
        let selection: Box<[_]> = selected.iter().map(|(id, _)| *id).collect();
        if self.basis == selection && !self.cards.is_empty() && self.cards.iter().all(|key| selection.contains(key)) {
            selected.retain(|(id, _)| self.cards.contains(id));
            selected.sort_by_key(|(id, _)| self.cards.iter().position(|key| key == id));
        }
        selection
    }

    pub fn gui_order<Unit>(&self, mut owned: HashMap<MapUnitId, Unit>) -> Vec<(MapUnitId, Unit)> {
        self.selected.iter().filter_map(|&id| owned.remove(&id).map(|unit| (id, unit))).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commander {
    pub id: u64,
    pub name: GameText,
    pub frame: i32,
    pub kind_tip: Tip,
    pub female: bool,
    pub personality: Option<native_leaders::Personality>,
    pub unassigned: bool,
    pub drilling: Option<Tip>,
    pub fire: i32,
    pub shock: i32,
    pub maneuver: i32,
    pub siege: i32,
}

impl Commander {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.kind_tip.bytes()
            + self.personality.as_ref().map_or(0, |p| p.texture.byte_len() + p.tip.bytes())
            + self.drilling.as_ref().map_or(0, Tip::bytes)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subunit {
    pub id: u64,
    pub name: GameText,
    pub model: GameText,
    /// The reorganization lists compare the unit type's content key.
    pub type_key: Box<[u8]>,
    pub help: GameText,
    pub delayed: GameText,
    pub kind: usize,
    pub strength: i32,
    pub morale: i32,
    pub drill: Option<i32>,
    pub special: usize,
    pub stolen: bool,
    pub amount: GameText,
    pub drill_tip: Tip,
    pub flagship_tip: Tip,
    pub modifications: Box<[native_leaders::Personality]>,
    pub flagship: bool,
    pub disengaged: bool,
    pub target: Option<u64>,
}

impl Subunit {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.model.byte_len()
            + self.type_key.len()
            + self.amount.byte_len()
            + self.drill_tip.bytes()
            + self.flagship_tip.bytes()
            + size_of_val(&*self.modifications)
            + self.modifications.iter().map(|p| p.texture.byte_len() + p.tip.bytes()).sum::<usize>()
            + self.help.byte_len()
            + self.delayed.byte_len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub display: display::Display,
    pub id: MapUnitId,
    pub next: Option<MapUnitId>,
    pub previous: Option<MapUnitId>,
    pub name: GameText,
    pub company: bool,
    pub yellow_morale: bool,
    pub leader_tip: Tip,
    pub locked: bool,
    pub exiled: bool,

    pub morale: i32,
    pub drill: Option<i32>,
    pub leader: Option<Commander>,
    pub rows: Box<[Subunit]>,
    pub choices: Box<[Choice]>,
}

impl Card {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.display.bytes()
            + self.leader_tip.bytes()
            + self.leader.as_ref().map_or(0, Commander::bytes)
            + size_of_val(&*self.rows)
            + self.rows.iter().map(Subunit::bytes).sum::<usize>()
            + choices_bytes(&self.choices)
    }
}

pub fn choices_bytes(choices: &[Choice]) -> usize {
    size_of_val(choices) + choices.iter().map(Choice::bytes).sum::<usize>()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub headers: [Tip; 4],
    pub desc: GameText,
    pub caption: GameText,
    pub no_leader: GameText,
    pub deselect_all: Tip,
    pub reorganize: Tip,
    pub reorg_select: Tip,
    pub reorg_tips: [GameText; 7],
    pub close_unit: Tip,
    pub center_unit: Tip,
    pub select_unit: Tip,
    pub selection: Box<[MapUnitId]>,
    pub cards: Box<[Card]>,
    pub leaders: Box<[Commander]>,
    pub actions: Box<[Choice]>,
    pub mission_nodes: Box<[MissionNode]>,
    pub mission_dialog: Option<Box<MissionDialog>>,
    pub node_sort_help: GameText,
    pub battle: Option<Box<BattleView>>,
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.selection)
            + self.headers.iter().map(Tip::bytes).sum::<usize>()
            + self.desc.byte_len()
            + self.caption.byte_len()
            + self.no_leader.byte_len()
            + self.deselect_all.bytes()
            + self.reorganize.bytes()
            + self.reorg_select.bytes()
            + self.reorg_tips.iter().map(GameText::byte_len).sum::<usize>()
            + self.close_unit.bytes()
            + self.center_unit.bytes()
            + self.select_unit.bytes()
            + size_of_val(&*self.cards)
            + self.cards.iter().map(Card::bytes).sum::<usize>()
            + size_of_val(&*self.leaders)
            + self.leaders.iter().map(Commander::bytes).sum::<usize>()
            + choices_bytes(&self.actions)
            + self.node_sort_help.byte_len()
            + size_of_val(&*self.mission_nodes)
            + self.mission_nodes.iter().map(MissionNode::bytes).sum::<usize>()
            + self.mission_dialog.as_deref().map_or(0, MissionDialog::bytes)
            + self.battle.as_ref().map_or(0, |b| size_of::<BattleView>() + b.bytes())
    }
}

pub mod combat;
pub mod display;
pub mod orders;

pub const MAX_SELECTED: usize = 256;
