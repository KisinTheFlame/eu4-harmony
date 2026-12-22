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
mod conversion;
mod council;
pub mod decisions;
pub mod denominations;
pub mod faith;
mod forces;
pub mod leaders;
pub mod missionaries;
pub mod missions;
pub mod naval_doctrines;
pub mod piety;
pub mod policies;
mod recruitment;
mod rites;
pub mod stability;
pub use rites::{Options, Rite};
mod disasters;
pub mod expansion;
mod tree;
pub use tree::{Cell, Mission, Tree};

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
    Stability,
    Military,
}
impl Query {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Written(GameText),
    Decision { name: ScriptedControlName, seed: DecisionSeed },
}

impl Command {
    fn bytes(&self) -> usize {
        match self {
            Self::Written(text) => text.byte_len(),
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
    pub active: Box<[Entry]>,
    pub available: Box<[Entry]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decisions {
    pub policies: [Category; 3],
    pub decisions: Box<[Entry]>,
    pub notices: Box<[Choice]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversion {
    pub row: Entry,
    pub progress: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Religion {
    pub faith: GameText,
    pub options: Box<[Options]>,
    pub icon: i32,
    pub unity: GameText,
    pub strength: GameText,
    pub tolerance: [GameText; 3],
    pub defender: Option<Tag>,
    pub claim: Choice,
    pub influence: Option<GameText>,
    pub piety: Option<[Choice; 2]>,
    pub provinces: Box<[Conversion]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Faction {
    pub id: u64,
    pub name: GameText,
    pub progress: GameText,
    pub actions: Box<[Entry]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stability {
    pub stability: GameText,
    pub exhaustion: GameText,
    pub capacity: GameText,
    pub capacity_frame: i32,
    pub stability_frame: i32,
    pub efficiency: GameText,
    pub overextension: GameText,
    pub range: GameText,
    pub colonists: GameText,
    pub growth: GameText,
    pub unrest: GameText,
    pub boost: Choice,
    pub reduce: Choice,
    pub native: [Choice; 3],
    pub rebels: Box<[Faction]>,
    pub disasters: Box<[Entry]>,
    pub provinces: Box<[Entry]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Military {
    pub units: [GameText; 7],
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
    pub professionalism: GameText,
    pub professionalism_frame: i32,
    pub slackening: bool,
    pub slacken: Choice,
    pub forts: [Choice; 2],
    pub recruit: [Choice; 4],
    pub upkeep: [Choice; 2],
    pub royal: [Choice; 3],
    pub available: [Box<[Entry]>; 3],
    pub leaders: Box<[Entry]>,
    pub doctrines: Box<[Entry]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Religion(Religion),
    Missions(Tree),
    Decisions(Decisions),
    Stability(Stability),
    Military(Box<Military>),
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
                    + r.options.iter().map(|o| entries(&o.items)).sum::<usize>()
                    + labels(&[&r.faith, &r.unity, &r.strength])
                    + r.tolerance.iter().map(GameText::byte_len).sum::<usize>()
                    + r.claim.bytes()
                    + r.influence.as_ref().map_or(0, GameText::byte_len)
                    + r.piety.as_ref().map_or(0, |p| choices(p))
                    + std::mem::size_of_val(&*r.provinces)
                    + r.provinces.iter().map(|p| p.row.bytes()).sum::<usize>()
            }
            Self::Missions(t) => t.bytes(),
            Self::Decisions(d) => {
                std::mem::size_of_val(&*d.notices)
                    + choices(&d.notices)
                    + entries(&d.decisions)
                    + d.policies.iter().map(|c| c.capacity.byte_len() + c.cost.byte_len() + entries(&c.active) + entries(&c.available)).sum::<usize>()
            }
            Self::Stability(s) => {
                labels(&[&s.stability, &s.exhaustion, &s.capacity, &s.efficiency, &s.overextension, &s.range, &s.colonists, &s.growth, &s.unrest])
                    + s.boost.bytes()
                    + s.reduce.bytes()
                    + choices(&s.native)
                    + entries(&s.disasters)
                    + std::mem::size_of_val(&*s.rebels)
                    + s.rebels.iter().map(|f| f.name.byte_len() + f.progress.byte_len() + entries(&f.actions)).sum::<usize>()
                    + entries(&s.provinces)
            }
            Self::Military(s) => {
                std::mem::size_of::<Military>()
                    + s.units.iter().map(GameText::byte_len).sum::<usize>()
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
                        &s.professionalism,
                    ])
                    + s.slacken.bytes()
                    + choices(&s.forts)
                    + choices(&s.recruit)
                    + choices(&s.upkeep)
                    + choices(&s.royal)
                    + s.available.iter().map(|list| entries(list)).sum::<usize>()
                    + entries(&s.leaders)
                    + entries(&s.doctrines)
            }
        }
    }
}

pub fn points() -> Vec<Point> {
    [
        tree::points(),
        council::points(),
        forces::points(),
        recruitment::points(),
        conversion::points(),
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
        Query::Decisions => Snapshot::Decisions(council::capture(m, &ctx)?),
        Query::Religion | Query::ReligionWithSubjects => Snapshot::Religion(conversion::capture(m, &ctx, *query == Query::ReligionWithSubjects)?),
        Query::Stability => Snapshot::Stability(expansion::capture(m, &ctx)?),
        Query::Military => Snapshot::Military(Box::new(forces::capture(m, &ctx)?)),
    })
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let actor = actor.filter(|a| Some(*a) == ctx.player.acting())?;
    match command {
        Command::Written(text) => NativeCommand::from_written(m, std::str::from_utf8(text.as_bytes()).ok()?).ok(),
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
        let s = Snapshot::Decisions(Decisions { policies, decisions: Box::new([row]), notices: Box::default() });
        assert_eq!(s.variable_bytes(), 3 * (size_of::<Entry>() + size_of::<GameText>() + 3 + 2 + 1 + 6) + 2);
    }

    #[test]
    fn mission_snapshot_counts_arrows_countries_and_order_text() {
        let choice = Choice::new(number(7).unwrap(), number(123).unwrap(), Some("complete".into())).unwrap();
        let node = Mission {
            key: number(12).unwrap(),
            icon: number(34).unwrap(),
            cell: Cell { column: 1, row: 1 },
            completed: false,
            eligible: true,
            unlocked: true,
            highlight: false,
            choice,
            requirements: Box::new([Cell::default()]),
        };
        let s = Snapshot::Missions(Tree { target: Tag(1), countries: Box::new([Tag(1), Tag(2)]), nodes: Box::new([node]) });
        assert_eq!(s.variable_bytes(), size_of::<Mission>() + 2 * size_of::<Tag>() + size_of::<Cell>() + 16);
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
