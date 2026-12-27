//! Standalone windows. Identity and presentation data travel together. No
//! native address or deferred query crosses the publication boundary.
pub mod ages;
mod capture;
pub use capture::religion::Site;
pub mod hints;
pub(in crate::domain) use capture::{country_government_reforms, current_age_tooltip, AGE_ABSOLUTISM, POSSESSIVE, POWERS, SIGNED_BALANCE};
pub mod celestial_empire;
pub mod curia;
pub mod empire;
pub mod factions;
pub mod parliament;
mod strip;
pub use super::Tip;
pub(in crate::domain) use strip::REVOLUTION;
pub use strip::{FactionLayout, Slot, StripKind};

use crate::{commands::NativeCommand, economy::GameText, GResult, Tag, World};
use eu4_harmony_core_native::{memory::Memory, objects::GameSession, points::Point};

// The GUI hooks these same providers. Only a simulation-owned private
// selector can enter the native formatter in ordered play.
pub const COURT_HELP: eu4_harmony_core_native::points::GameFunction<3> = eu4_harmony_core_native::points::GameFunction::at(0xe27c90);
pub const NATIVE_HELP: eu4_harmony_core_native::points::GameFunction<3> = eu4_harmony_core_native::points::GameFunction::at(0xf4bba0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Window {
    Ages,
    Empire,
    Celestial,
    Papacy,
    Parliament,
    Factions,
    GreatPowers,
    Natives,
    Blessings,
    ReligiousReforms,
    TriggeredModifiers,
    CountryHistory,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Empty,
    Strip,
    Hints(Box<[u32]>),
    Window(Window),
}
impl Query {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Hints(indices) => size_of_val(indices.as_ref()),
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Hints(hints::Selection),
    Strip { slots: Box<[Slot]>, reforms: ReformStatus },
    Window(Box<Page>),
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ReformStatus {
    pub enabled: bool,
    pub progress: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    Objectives,
    Abilities,
    Reforms,
    Decrees,
    Seats,
    Issues,
    Factions,
    Ranking,
    Bulls,
    Actions,
    Members,
    FreeCities,
    League,
    Heretics,
    Electors,
    Cardinals,
    Concessions,
    CouncilPosition(curia::Side),
    CouncilSupport(curia::Side),
    CouncilConcessions(curia::Side),
    Tributaries,
    Incidents,
    Federation,
    Advancements,
    Hegemons,
    TribalDevelopment,
    PastIncidents,
    Blessings,
    HolySites,
    ReligiousReforms,
    AvailableBlessings,
    TriggeredModifiers,
    CountryHistory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    GoldenEra,
    Absolutism,
    ReligiousConflict,
    Ruler,
    Benefits,
    DiplomaticActions,
    Meritocracy,
    Cohesion,
    FactionIcon,
    FactionChange,
    Enacted,
    ReformToggle,
    ElectoralVote,
    Members,
    ImperialDiet,
    EmpireStatus,
    DietLocation,
    PickBull,
    GoldenBulls,
    Tithe,
    PapalInfluence,
    PapalChance,
    ReformDesire,
    Crusade,
    NextCardinals,
    CouncilTitle,
    CouncilSide,
    Count,
    Influence,
    Invested,
    Chance,
    Rank,
    Name,
    Rating,
    Development,
    Tech,
    Doom,
    Authority,
    SiteControl,
    SiteReligion,
    SiteDescription,
    StartDebate,
    DebateWin,
    DebateEnd,
    SeatBacking,
}

fn tips_bytes(tips: &Vec<(Field, Tip)>) -> usize {
    tips.capacity() * size_of::<(Field, Tip)>() + tips.iter().map(|(_, tip)| tip.bytes()).sum::<usize>()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub cardinals: curia::CardinalValues,
    pub applicable: bool,
    pub site: Site,
    pub imperial: empire::Entry,
    pub mutually_exclusive: bool,
    pub group: Group,
    pub key: u64,
    pub branch: GameText,
    pub sprite: GameText,
    pub country: Option<Tag>,
    pub target: Option<Tag>,
    pub name: GameText,
    pub value: GameText,
    pub detail: GameText,
    pub rank: GameText,
    pub tech: GameText,
    pub selected: bool,
    pub progress: u8,
    pub choice: Choice,
    pub tips: Vec<(Field, Tip)>,
}
impl Row {
    fn new(group: Group, key: u64, name: GameText) -> Self {
        Self {
            cardinals: Default::default(),
            applicable: true,
            imperial: Default::default(),
            site: Site::default(),
            mutually_exclusive: false,
            group,
            key,
            name,
            branch: GameText::empty(),
            sprite: GameText::empty(),
            country: None,
            target: None,
            value: GameText::empty(),
            detail: GameText::empty(),
            rank: GameText::empty(),
            tech: GameText::empty(),
            selected: false,
            progress: 0,
            choice: Choice::default(),
            tips: vec![],
        }
    }
    fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.value.byte_len()
            + self.tech.byte_len()
            + self.detail.byte_len()
            + self.rank.byte_len()
            + self.branch.byte_len()
            + self.sprite.byte_len()
            + self.imperial.bytes()
            + self.choice.bytes()
            + tips_bytes(&self.tips)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Choice {
    pub tooltip: GameText,
    pub delayed: GameText,
    pub command: Option<Command>,
    pub prompt: Option<super::ConfirmPrompt>,
}
impl Choice {
    fn bytes(&self) -> usize {
        self.tooltip.byte_len()
            + self.delayed.byte_len()
            + self.command.as_ref().map_or(0, Command::bytes)
            + self.prompt.as_ref().map_or(0, super::ConfirmPrompt::bytes)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ResetDebate,
    GoldenEra,
    JoinEmpire,
    LeaveEmpire,
    AddAll,
    Dismantle,
    OfficialLeague,
    HereticLeague,
    Invest,
    AppointCardinal,
    Council,
    Indulgence,
    ReformReligion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Era {
    Available,
    Active,
    Past,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Council {
    Absent,
    Active,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub debating: bool,
    pub enacted: bool,
    pub can_start: bool,
    pub can_reset: bool,
    pub parliament: parliament::View,
    pub empire: empire::View,
    pub papacy: curia::PapacyState,
    pub is_member: bool,
    pub can_pick_bull: bool,
    pub tips: Vec<(Field, Tip)>,
    pub age_icons: Vec<(GameText, Tip)>,
    pub unified: bool,
    pub cohesion: u8,
    pub council: Council,
    pub era: Era,
    pub age_key: GameText,
    pub window: Window,
    pub actor: Tag,
    pub title: GameText,
    pub ruler: Option<Tag>,
    pub value: GameText,
    pub growth: GameText,
    pub secondary: GameText,
    pub description: GameText,
    pub breakdown: GameText,
    pub actions: Vec<(Action, Choice)>,
    pub rows: Vec<Row>,
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty | Self::Hints(_) => 0,
            Self::Strip { slots, .. } => size_of_val(slots.as_ref()) + slots.iter().map(Slot::bytes).sum::<usize>(),
            Self::Window(p) => {
                size_of::<Page>()
                    + p.parliament.bytes()
                    + p.empire.bytes()
                    + tips_bytes(&p.tips)
                    + p.age_icons.capacity() * size_of::<(GameText, Tip)>()
                    + p.age_icons.iter().map(|(name, tip)| name.byte_len() + tip.bytes()).sum::<usize>()
                    + p.age_key.byte_len()
                    + p.title.byte_len()
                    + p.value.byte_len()
                    + p.growth.byte_len()
                    + p.secondary.byte_len()
                    + p.description.byte_len()
                    + p.breakdown.byte_len()
                    + p.actions.capacity() * size_of::<(Action, Choice)>()
                    + p.actions.iter().map(|(_, c)| c.bytes()).sum::<usize>()
                    + p.rows.capacity() * size_of::<Row>()
                    + p.rows.iter().map(Row::bytes).sum::<usize>()
            }
        }
    }
}

/// Recheck the displayed choice, including the issue and bribe behind a
/// province, before handing the written command to the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    window: Window,
    actor: Tag,
    identity: GameText,
    written: GameText,
}
impl Command {
    fn bytes(&self) -> usize {
        self.written.byte_len() + self.identity.byte_len()
    }
    fn current(&self, page: &Page) -> bool {
        self.window == page.window
            && self.actor == page.actor
            && page
                .actions
                .iter()
                .map(|(_, c)| c)
                .chain(page.empire.candidates.iter().map(|candidate| &candidate.vote))
                .chain(page.rows.iter().flat_map(|row| std::iter::once(&row.choice).chain(row.imperial.choices())))
                .any(|c| c.command.as_ref() == Some(self))
    }
}

pub fn points() -> Vec<Point> {
    [
        ages::points(),
        hints::points(),
        empire::points(),
        celestial_empire::points(),
        curia::points(),
        parliament::points(),
        factions::points(),
        strip::points(),
        capture::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub fn evaluate(m: &Memory, ctx: &World, query: &Query) -> GResult<Snapshot> {
    match query {
        Query::Empty => Ok(Snapshot::Empty),
        Query::Hints(indices) => Ok(Snapshot::Hints(hints::select(m, ctx, indices)?)),
        Query::Strip => Ok(Snapshot::Strip { slots: strip::read(m, ctx)?, reforms: capture::government_reforms(m, ctx)? }),
        Query::Window(window) => Ok(Snapshot::Window(Box::new(capture::read(m, ctx, *window)?))),
    }
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor != Some(command.actor) || ctx.player.acting() != actor || !command.current(&capture::read(m, ctx, command.window).ok()?) {
        return None;
    }
    NativeCommand::from_written(m, std::str::from_utf8(command.written.as_bytes()).ok()?).ok()
}
