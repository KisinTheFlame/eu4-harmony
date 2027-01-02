pub use super::Tip;
use crate::commands::DecisionSeed;
use crate::economy::GameText;
use crate::ScriptedControlName;
use crate::Tag;
pub use faith_stats::SubModifier;
pub use forts::Forts;
pub use recruitment::UnitPicker;
pub use recruitment::UnitRow;
pub use rites::Options;
pub use rites::Rite;
pub use scales::Gauge;
pub use scales::Kind as GaugeKind;
pub use tree::Cell;
pub use tree::Mission;
pub use tree::MissionSignature;
pub use tree::Tree;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MissionTarget(u64);

impl MissionTarget {
    pub fn new(target: Tag) -> Self {
        Self(target.0)
    }
    pub fn tag(self) -> Tag {
        Tag(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Empty,
    Religion,
    ReligionWithSubjects,
    Missions(MissionTarget),
    Decisions,
    BoundDecisions(decisions::Binding),
    Stability,
    StabilityWithSubjects,
    Military,
    Leader(leader_prompt::Request),
}

impl Query {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Written(GameText),
    Leader(leader_prompt::Order),
    PickAncestor(ancestors::Pick),
    ClaimDefender { religion: i32, holder: Option<Tag> },
    Rebel(rebels::Order),
    Aspect(Box<aspects::Change>),
    Decision { name: ScriptedControlName, seed: DecisionSeed },
}

impl Command {
    pub fn bytes(&self) -> usize {
        match self {
            Self::Written(text) => text.byte_len(),
            Self::Leader(order) => order.bytes(),
            Self::PickAncestor(_) | Self::Rebel(_) | Self::ClaimDefender { .. } => 0,
            Self::Aspect(change) => size_of::<aspects::Change>() + change.bytes(),
            Self::Decision { name, .. } => name.as_bytes().len(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub title: GameText,
    pub detail: GameText,
    pub command: Option<Command>,
    pub confirm: Option<super::ConfirmPrompt>,
}

impl Choice {
    pub fn bytes(&self) -> usize {
        self.title.byte_len()
            + self.detail.byte_len()
            + self.command.as_ref().map_or(0, Command::bytes)
            + self.confirm.as_ref().map_or(0, super::ConfirmPrompt::bytes)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub choice: Choice,
    pub frame: i32,
    pub values: Box<[GameText]>,
}

impl Entry {
    pub fn bytes(&self) -> usize {
        self.choice.bytes() + std::mem::size_of_val(&*self.values) + self.values.iter().map(GameText::byte_len).sum::<usize>()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub maximum: usize,
    pub free: usize,
    pub capacity: GameText,
    pub cost: GameText,
    pub count: GameText,
    pub capacity_tip: Tip,
    pub cost_tip: Tip,
    pub count_tip: Tip,
    pub active: Box<[Entry]>,
    pub available: Box<[Entry]>,
}

impl Category {
    pub fn bytes(&self) -> usize {
        self.capacity.byte_len()
            + self.cost.byte_len()
            + self.count.byte_len()
            + self.capacity_tip.bytes()
            + self.cost_tip.bytes()
            + self.count_tip.bytes()
            + entries(&self.active)
            + entries(&self.available)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decisions {
    pub binding: decisions::Binding,
    pub policies: Box<[Category; 3]>,
    pub modifiers: Box<[Entry]>,
    pub decisions: Box<[decisions::Row]>,
    pub vacant: Tip,
    pub vacant_free: Tip,
    pub no_policy: GameText,
}

impl Decisions {
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&*self.policies)
            + self.policies.iter().map(Category::bytes).sum::<usize>()
            + std::mem::size_of_val(&*self.decisions)
            + self.decisions.iter().map(decisions::Row::bytes).sum::<usize>()
            + self.vacant.bytes()
            + self.vacant_free.bytes()
            + self.no_policy.byte_len()
            + entries(&self.modifiers)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversion {
    pub id: u64,
    pub months: i32,
    pub upkeep: i32,
    pub unity_change: i32,
    pub name: GameText,
    pub religion: Tip,
    pub frame: i32,
    pub unity: GameText,
    pub unity_tip: Tip,
    pub time: GameText,
    pub time_tip: Tip,
    pub caption: GameText,
    pub send: Choice,
    pub progress: Option<i32>,
    pub progress_tip: Tip,
}

impl Conversion {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.religion.bytes()
            + self.unity.byte_len()
            + self.unity_tip.bytes()
            + self.time.byte_len()
            + self.time_tip.bytes()
            + self.caption.byte_len()
            + self.send.bytes()
            + self.progress_tip.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Religion {
    pub shinto: Option<Box<shinto::Shinto>>,
    pub controller_capital: Option<super::ProvinceId>,
    pub header: Box<faith_stats::Header>,
    pub faith: GameText,
    pub church: Option<Box<aspects::Church>>,
    pub options: Box<[Options]>,
    pub icon: i32,
    pub unity: GameText,
    pub strength: GameText,
    pub tolerance: [GameText; 3],
    pub defender: faith::Defender,
    pub influence: Option<GameText>,
    pub gauge: Option<Box<Gauge>>,
    pub piety: Option<[Choice; 2]>,
    pub automatic: missionaries::Automatic,
    pub provinces: Box<[Conversion]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Faction {
    pub id: u64,
    pub name: GameText,
    pub progress: GameText,
    pub details: rebels::Details,
    pub actions: Box<[rebels::Action]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stability {
    pub stats: Box<expansion::Statistics>,
    pub stability: GameText,
    pub exhaustion: GameText,
    pub capacity: GameText,
    pub capacity_frame: i32,
    pub step: i32,
    pub efficiency: GameText,
    pub overextension: GameText,
    pub range: GameText,
    pub growth: GameText,
    pub unrest: GameText,
    pub boost: Choice,
    pub reduce: Choice,
    pub native: [Choice; 3],
    pub manage: Tip,
    pub show_subjects: Tip,
    pub rebels: Box<[Faction]>,
    pub disasters: Box<[disasters::Disaster]>,
    pub provinces: Box<[expansion::Core]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Military {
    pub has_drilling: bool,
    pub unit_headers: [Tip; 4],
    pub overview: forces::overview::Overview,
    pub land_morale: GameText,
    pub naval_morale: GameText,
    pub army_tradition: GameText,
    pub navy_tradition: GameText,
    pub army_limit: GameText,
    pub navy_limit: GameText,
    pub discipline: GameText,
    pub tactics: GameText,
    pub width: GameText,
    pub defense: GameText,
    pub siege: GameText,
    pub stats: forces::stats::MilitaryTips,
    pub professionalism_frame: i32,
    pub slackening: bool,
    pub slacken: Choice,
    pub forts: Forts,
    pub recruit: [Choice; 4],
    pub upkeep: [forces::stats::LeaderPool; 2],
    pub royal: [Choice; 3],
    pub available: [UnitPicker; 3],
    pub leaders: Box<[leaders::Row]>,
    pub leader_headers: [Tip; 4],
    pub doctrines: naval_doctrines::Chooser,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Religion(Religion),
    Missions(Tree),
    Decisions(Decisions),
    Stability(Stability),
    Military(Box<Military>),
    Leader(Box<leader_prompt::Form>),
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        let labels = |values: &[&GameText]| values.iter().map(|v| v.byte_len()).sum::<usize>();
        match self {
            Self::Empty => 0,
            Self::Religion(r) => {
                std::mem::size_of_val(&*r.options)
                    + r.church.as_deref().map_or(0, aspects::Church::bytes)
                    + r.shinto.as_deref().map_or(0, shinto::Shinto::bytes)
                    + r.options.iter().map(Options::bytes).sum::<usize>()
                    + labels(&[&r.faith, &r.unity, &r.strength])
                    + r.tolerance.iter().map(GameText::byte_len).sum::<usize>()
                    + r.header.bytes()
                    + r.gauge.as_deref().map_or(0, Gauge::bytes)
                    + r.defender.bytes()
                    + r.influence.as_ref().map_or(0, GameText::byte_len)
                    + r.piety.as_ref().map_or(0, |p| choices(p))
                    + std::mem::size_of_val(&*r.provinces)
                    + r.automatic.bytes()
                    + r.provinces.iter().map(Conversion::bytes).sum::<usize>()
            }
            Self::Missions(t) => t.bytes(),
            Self::Leader(form) => form.bytes(),
            Self::Decisions(d) => d.bytes(),
            Self::Stability(s) => {
                labels(&[&s.stability, &s.exhaustion, &s.capacity, &s.efficiency, &s.overextension, &s.range, &s.growth, &s.unrest])
                    + s.boost.bytes()
                    + s.reduce.bytes()
                    + choices(&s.native)
                    + s.manage.bytes()
                    + s.show_subjects.bytes()
                    + s.stats.bytes()
                    + std::mem::size_of_val(&*s.disasters)
                    + s.disasters.iter().map(disasters::Disaster::bytes).sum::<usize>()
                    + std::mem::size_of_val(&*s.rebels)
                    + s.rebels
                        .iter()
                        .map(|f| f.name.byte_len() + f.progress.byte_len() + f.details.bytes() + rebels::actions::action_bytes(&f.actions))
                        .sum::<usize>()
                    + std::mem::size_of_val(&*s.provinces)
                    + s.provinces.iter().map(expansion::Core::bytes).sum::<usize>()
            }
            Self::Military(s) => {
                std::mem::size_of::<Military>()
                    + s.overview.bytes()
                    + labels(&[
                        &s.land_morale,
                        &s.naval_morale,
                        &s.army_tradition,
                        &s.navy_tradition,
                        &s.army_limit,
                        &s.navy_limit,
                        &s.discipline,
                        &s.tactics,
                        &s.width,
                        &s.defense,
                        &s.siege,
                    ])
                    + s.stats.bytes()
                    + s.slacken.bytes()
                    + s.forts.bytes()
                    + choices(&s.recruit)
                    + s.upkeep.iter().map(|pool| pool.title.byte_len() + pool.tip.bytes()).sum::<usize>()
                    + choices(&s.royal)
                    + s.available.iter().map(UnitPicker::bytes).sum::<usize>()
                    + std::mem::size_of_val(&*s.leaders)
                    + s.leaders.iter().map(leaders::Row::bytes).sum::<usize>()
                    + s.unit_headers.iter().map(Tip::bytes).sum::<usize>()
                    + s.leader_headers.iter().map(Tip::bytes).sum::<usize>()
                    + s.doctrines.tip.bytes()
                    + entries(&s.doctrines.rows)
            }
        }
    }
}

pub mod ancestors;
pub mod aspects;
pub mod decisions;
pub mod denominations;
pub mod disasters;
pub mod expansion;
pub mod faith;
pub mod faith_stats;
pub mod forces;
pub mod forts;
pub mod leader_prompt;
pub mod leaders;
pub mod missionaries;
pub mod naval_doctrines;
pub mod rebels;
pub mod recruitment;
pub mod rites;
pub mod scales;
pub mod shinto;
pub mod tree;

pub fn entries(rows: &[Entry]) -> usize {
    std::mem::size_of_val(rows) + rows.iter().map(Entry::bytes).sum::<usize>()
}

pub fn choices(items: &[Choice]) -> usize {
    items.iter().map(Choice::bytes).sum()
}
