//! Country pages evaluated with the simulation's world access. Native handles
//! stay within evaluation. The GUI receives text, identities and explicit orders.
use crate::{
    commands::{DecisionSeed, NativeCommand},
    economy::GameText,
    Ctx, GResult, ScriptedControlName, Tag, World,
};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
use std::ffi::CString;

// The capability registry still calls each shared points() exactly once.
pub use decisions::points as decisions_points;
pub use denominations::points as denominations_points;
pub use faith::points as faith_points;
pub use leaders::points as leaders_points;
pub use missionaries::points as missionaries_points;
pub use missions::points as missions_points;
pub use naval_doctrines::points as naval_doctrines_points;
pub use piety::points as piety_points;
pub use policies::points as policies_points;
pub use stability::points as stability_points;
pub mod ancestors;
pub mod aspects;
mod conversion;
pub(in crate::domain) mod council;
pub mod decisions;
pub mod denominations;
pub mod faith;
mod faith_stats;
pub(in crate::domain) mod highlights;
pub mod shinto;
pub use faith_stats::SubModifier;
pub(in crate::domain) mod scales;
pub use scales::{Gauge, Kind as GaugeKind};
mod forces;
mod forts;
pub use forts::Forts;
pub mod leader_prompt;
pub mod leaders;
pub mod missionaries;
pub mod missions;
pub mod naval_doctrines;
pub mod piety;
pub mod policies;
pub(in crate::domain) mod recruitment;
pub use recruitment::{UnitPicker, UnitRow};
mod rites;
pub mod stability;
pub use rites::{Options, Rite};
mod disasters;
pub mod expansion;
pub mod rebels;
pub(in crate::domain) mod tooltip;
mod tree;
pub use super::Tip;
use tooltip::{effect_lines, trim};
pub use tree::{Cell, Mission, MissionSignature, Tree};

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
    fn bytes(&self) -> usize {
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
}
impl Choice {
    fn new(title: GameText, detail: GameText, order: Option<String>) -> GResult<Self> {
        Ok(Self { title, detail, command: order.map(|s| text(s.into_bytes()).map(Command::Written)).transpose()? })
    }
    fn bytes(&self) -> usize {
        self.title.byte_len() + self.detail.byte_len() + self.command.as_ref().map_or(0, Command::bytes)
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
    fn bytes(&self) -> usize {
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
    fn bytes(&self) -> usize {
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
    fn bytes(&self) -> usize {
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
    fn bytes(&self) -> usize {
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

fn entries(rows: &[Entry]) -> usize {
    std::mem::size_of_val(rows) + rows.iter().map(Entry::bytes).sum::<usize>()
}
fn choices(items: &[Choice]) -> usize {
    items.iter().map(Choice::bytes).sum()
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
                    + s.rebels.iter().map(|f| f.name.byte_len() + f.progress.byte_len() + f.details.bytes() + rebels::action_bytes(&f.actions)).sum::<usize>()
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

pub fn points() -> Vec<Point> {
    [
        tree::points(),
        highlights::points(),
        ancestors::points(),
        shinto::points(),
        rebels::points(),
        tooltip::points(),
        aspects::points(),
        // The capability registry is absent from world-only tests.
        #[cfg(test)]
        denominations::points(),
        #[cfg(test)]
        missionaries::points(),
        #[cfg(test)]
        stability::points(),
        council::points(),
        forces::points(),
        forts::points(),
        recruitment::points(),
        recruitment::generals::points(),
        leader_prompt::points(),
        conversion::points(),
        faith_stats::points(),
        scales::points(),
        rites::points(),
        expansion::points(),
        disasters::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn text(bytes: Vec<u8>) -> GResult<GameText> {
    Ok(GameText::from_vec(bytes).map_err(|_| "country page text exceeds capacity".to_string())?)
}
fn number(value: impl ToString) -> GResult<GameText> {
    text(value.to_string().into_bytes())
}
fn percent(milli: i32) -> GResult<GameText> {
    number(format!("{:.1}%", f64::from(milli) / 10.0))
}
fn localized(m: &Memory, key: &str) -> GResult<GameText> {
    let key = CString::new(key).map_err(|e| e.to_string())?;
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
fn balance(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| super::mechanics::SIGNED_BALANCE.call(m, [out, &raw const value as usize, precision, 1, 0]))?.1)
}
fn subject_kind(m: &Memory, c: crate::Country) -> GResult<Option<eu4_harmony_core_native::objects::SubjectType>> {
    use eu4_harmony_core_native::objects::{campaign::functions::SUBJECT_TYPE, SubjectType};
    Ok(SubjectType::from_addr(SUBJECT_TYPE.call(m, [c.addr()])?))
}
fn province_name(m: &Memory, p: crate::Province) -> GResult<GameText> {
    match p.geometry(m)? {
        Some(g) => text(game_string::read(m, g.addr() + eu4_harmony_core_native::objects::ProvinceGeometry::NAME)?),
        None => number(p.id(m)?),
    }
}
fn modifier(m: &Memory, ctx: &Ctx, key: &str) -> GResult<i32> {
    let index = crate::modifiers::indices(m, &[key.to_owned()])?[0];
    crate::modifiers::value(m, crate::modifiers::values(m, ctx.country.addr())?, index)
}

pub fn evaluate(m: &Memory, world: &World, query: &Query) -> GResult<Snapshot> {
    let Some(player) = world.player.acting() else { return Ok(Snapshot::Empty) };
    if *query == Query::Empty {
        return Ok(Snapshot::Empty);
    }
    let ctx = Ctx { player, country: crate::country(m, world, player)?, world: world.world, countries: world.countries, date: world.date };
    Ok(match query {
        Query::Empty => Snapshot::Empty,
        Query::Missions(target) => Snapshot::Missions(tree::capture(m, &ctx, target.tag())?),
        Query::Decisions => Snapshot::Decisions(council::capture(m, &ctx, None)?),
        Query::BoundDecisions(binding) => Snapshot::Decisions(council::capture(m, &ctx, Some(*binding))?),
        Query::Religion | Query::ReligionWithSubjects => Snapshot::Religion(conversion::capture(m, &ctx, *query == Query::ReligionWithSubjects)?),
        Query::Stability | Query::StabilityWithSubjects => Snapshot::Stability(expansion::capture(m, &ctx, *query == Query::StabilityWithSubjects)?),
        Query::Military => Snapshot::Military(Box::new(forces::capture(m, &ctx)?)),
        Query::Leader(request) => leader_prompt::capture(m, &ctx, *request)?.map_or(Snapshot::Empty, |form| Snapshot::Leader(Box::new(form))),
    })
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let actor = actor.filter(|a| Some(*a) == ctx.player.acting())?;
    match command {
        Command::Leader(order) => order.build(m, ctx, actor),
        Command::PickAncestor(pick) => pick.build(m, ctx, actor).ok()?,
        Command::ClaimDefender { religion, holder } => {
            let country = crate::country(m, ctx, actor).ok()?;
            let viewer = Ctx { player: actor, country, world: ctx.world, countries: ctx.countries, date: ctx.date };
            if country.state_religion(m).ok()??.index(m).ok()? != *religion
                || faith::defender_of(m, &viewer).ok()? != *holder
                || faith::MAY_CLAIM.call(m, [country.addr(), 1, 0]).ok()? as u8 == 0
            {
                return None;
            }
            NativeCommand::from_written(m, &faith::command(actor)).ok()
        }
        Command::Rebel(order) => order.build(m, ctx, actor),
        Command::Written(text) => NativeCommand::from_written(m, std::str::from_utf8(text.as_bytes()).ok()?).ok(),
        Command::Aspect(change) => {
            let country = crate::country(m, ctx, actor).ok()?;
            let written = change.checked_order(m, country, actor).ok()??;
            NativeCommand::from_written(m, &written).ok()
        }
        Command::Decision { name, seed } => NativeCommand::execute_decision(m, ctx, actor, name, *seed).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn fixed_queries_charge_no_variable_storage() {
        for query in [
            Query::Empty,
            Query::Military,
            Query::Religion,
            Query::ReligionWithSubjects,
            Query::Stability,
            Query::StabilityWithSubjects,
            Query::Decisions,
            Query::Missions(MissionTarget::new(Tag(3))),
        ] {
            assert_eq!(query.variable_bytes(), 0);
        }
        assert_eq!(Snapshot::Empty.variable_bytes(), 0);
    }

    #[test]
    fn decision_seed_is_part_of_identity_but_not_variable_storage() {
        let cmd = |n| Command::Decision { name: ScriptedControlName::try_from_str("reform").unwrap(), seed: DecisionSeed(n) };
        assert_ne!(cmd(1), cmd(2));
        let row = Entry {
            id: 7,
            frame: 1,
            values: Box::new([number(123).unwrap()]),
            choice: Choice { title: number(12).unwrap(), detail: number(4).unwrap(), command: Some(cmd(2)) },
        };
        let mut policies = std::array::from_fn(|_| Category::default());
        policies[2].cost = number(10).unwrap();
        policies[1].active = Box::new([row.clone()]);
        policies[0].available = Box::new([row.clone()]);
        policies[1].count_tip = Tip::new(number(12).unwrap(), number(34).unwrap());
        let decision = decisions::Row { select: row.choice.clone(), title: number(42).unwrap(), info: Tip::from(number(123).unwrap()), ..Default::default() };
        let s = Snapshot::Decisions(Decisions {
            binding: Default::default(),
            policies: Box::new(policies),
            modifiers: Box::new([row]),
            decisions: Box::new([decision]),
            vacant: Tip::default(),
            vacant_free: Tip::from(number(9).unwrap()),
            no_policy: GameText::empty(),
        });
        assert_eq!(
            s.variable_bytes(),
            size_of::<[Category; 3]>()
                + 3 * (size_of::<Entry>() + size_of::<GameText>() + 3 + 2 + 1 + 6)
                + 2
                + 4
                + size_of::<decisions::Row>()
                + 2
                + 1
                + 6
                + 2
                + 3
                + 1
        );
    }

    #[test]
    fn mission_publication_counts_arrows_countries_tooltips_and_order_text() {
        use tree::MissionCountry;
        let choice = Choice::new(number(7).unwrap(), number(123).unwrap(), Some("complete".into())).unwrap();
        let node = Mission {
            targets: Box::new([super::super::ProvinceId::new(1).unwrap()]),
            key: number(12).unwrap(),
            icon: number(34).unwrap(),
            cell: Cell { column: 1, row: 1 },
            completed: false,
            eligible: true,
            unlocked: true,
            highlight: false,
            title: number(56).unwrap(),
            overview: choice,
            conditions: Tip::from(number(78).unwrap()),
            rewards: Tip::from(number(90).unwrap()),
            country: Some(Tip::from(number(12).unwrap())),
            requirements: Box::new([Cell::default()]),
        };
        let countries = [Tag(1), Tag(2)].map(|tag| MissionCountry { tag, tip: Tip { main: number(3).unwrap(), delayed: number(456).unwrap() } });
        let s = Snapshot::Missions(Tree {
            title: number(123).unwrap(),
            signature: Default::default(),
            target: Tag(1),
            countries: Box::new(countries),
            nodes: Box::new([node]),
            empty_cells: Box::new([Cell { column: 1, row: 0 }]),
        });
        assert_eq!(
            s.variable_bytes(),
            size_of::<Mission>() + 2 * size_of::<MissionCountry>() + 2 * size_of::<Cell>() + size_of::<super::super::ProvinceId>() + 35
        );
    }

    #[test]
    fn orders_keep_the_actor_target_and_toggle_direction() {
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let eng = Tag(u64::from_le_bytes(*b"ENG\0\0\0\0\0"));
        assert_eq!(forces::fort_order(fra, true), r#"mothball_all={ tag="FRA" mothball=yes }"#);
        assert_eq!(forces::fort_order(fra, false), r#"mothball_all={ tag="FRA" }"#);
        assert_eq!(missionaries::written(eng, fra, 18, true), r#"send_missionary={ country="ENG" owned_by="FRA" location=18 cancel=yes }"#);
        assert_eq!(stability::native_policy_written(eng, 3), r#"set_native_policy={ country="ENG" policy=3 }"#);
        assert!(Choice::new(GameText::empty(), GameText::empty(), None).unwrap().command.is_none());
    }
}
