pub use super::Tip;
use crate::economy::GameText;
use crate::Tag;
pub use capture::religion::Site;
pub use strip::FactionLayout;
pub use strip::Slot;
pub use strip::StripKind;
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

pub fn tips_bytes(tips: &Vec<(Field, Tip)>) -> usize {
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
    pub fn new(group: Group, key: u64, name: GameText) -> Self {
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
    pub fn bytes(&self) -> usize {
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
    pub fn bytes(&self) -> usize {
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
    pub window: Window,
    pub actor: Tag,
    pub identity: GameText,
    pub written: GameText,
}

impl Command {
    pub fn bytes(&self) -> usize {
        self.written.byte_len() + self.identity.byte_len()
    }
    pub fn current(&self, page: &Page) -> bool {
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

pub mod capture;
pub mod curia;
pub mod empire;
pub mod hints;
pub mod parliament;
pub mod strip;

impl Page {
    pub fn new(window: Window, actor: Tag) -> Self {
        Self {
            debating: false,
            enacted: false,
            can_start: false,
            can_reset: false,
            parliament: Default::default(),
            empire: Default::default(),
            papacy: Default::default(),
            is_member: false,
            can_pick_bull: false,
            tips: vec![],
            age_icons: vec![],
            era: Era::Available,
            unified: false,
            cohesion: 0,
            age_key: GameText::empty(),
            council: Council::Absent,
            window,
            actor,
            ruler: None,
            title: GameText::empty(),
            value: GameText::empty(),
            secondary: GameText::empty(),
            growth: GameText::empty(),
            description: GameText::empty(),
            breakdown: GameText::empty(),
            rows: vec![],
            actions: vec![],
        }
    }
}
