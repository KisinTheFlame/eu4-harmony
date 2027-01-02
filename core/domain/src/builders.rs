use super::governance;
use super::ConfirmPrompt;
use super::ProvinceId;
use crate::economy::GameText;
use crate::Tag;
pub use areas::Area;
pub use buildings::BuildingMenu;
pub use buildings::BuildingSlot;
pub use catalog::Table;
pub use companies::Company;
pub use companies::CompanyId;
pub use companies::CompanyMenu;
pub use companies::CompanyModifier;
pub use diplomacy::ActionId;
pub use diplomacy::ActionMenu;
pub use diplomacy::Candidate;
pub use diplomacy::DiplomacyGroup;
pub use diplomacy::Offer;
pub use flagship::Designer;
pub use flagship::FlagshipDesign;
pub use flagship::FlagshipModification;
pub use flagship::NavyMenu;
pub use flagship::NavyUnit;
pub use improve::AutomatedDiplomat;
pub use improve::ImproveRule;
pub use land::LandMenu;
pub use land::LandUnit;
pub use ledger::Cell;
pub use ledger::Ledger;
pub use ledger::Line;
pub use ledger::Nation;
pub use templates::Composition;
pub use templates::Template;
pub use templates::TemplateSummary;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Tab {
    Land,
    Navy,
    Buildings,
    Cores,
    Missionaries,
    Autonomy,
    Culture,
    ArmyTemplate,
    FleetTemplate,
    Development,
    States,
    Diplomacy,
    Exploit,
}

impl Tab {
    pub const ALL: [Self; 13] = [
        Self::Land,
        Self::Navy,
        Self::Buildings,
        Self::Cores,
        Self::Missionaries,
        Self::Autonomy,
        Self::Culture,
        Self::ArmyTemplate,
        Self::FleetTemplate,
        Self::Development,
        Self::States,
        Self::Diplomacy,
        Self::Exploit,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Ledger { table: Table, columns: u16 },
    Tab(Tab),
    Building(u32),
    BuildingWithSubjects(u32),
    Manufactory,
    ManufactoryWithSubjects,
    DevelopmentWithSubjects,
    MissionariesWithSubjects,
    Investments,
    Edicts,
    PickEdict(u32),
    Estates,
    Cultures,
    Culture(u32),
    Invest(i32),
    TemplateEditor(Composition),
    Train(Composition),
    Recruit(u8),
    Flagship,
    Design(FlagshipDesign),
    DesignName(FlagshipDesign),
    SpecialLand { kind: u8, category: u8 },
    SpecialNavy { kind: u8, category: u8 },
    Companies,
    Hire(CompanyId),
    DiplomacyGroup(DiplomacyGroup),
    Diplomacy(DiplomacyGroup, ActionId),
}

impl Query {
    pub const fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Ledger(Ledger),
    Land(Box<LandMenu>),
    Navy(Box<NavyMenu>),
    Buildings(Box<BuildingMenu>),
    Designer(Box<Designer>),
    Areas(Box<[Area]>),
    Estates(governance::Snapshot),
    Provinces(ProvincePage),
    Menu(Box<[Selection]>),
    Companies(Box<CompanyMenu>),
    Templates(Box<TemplateSummary>),
    Diplomacy(ActionMenu),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProvincePage {
    pub title: GameText,
    pub overextension: GameText,
    pub rows: Box<[Row]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub query: Query,
    pub key: GameText,
    pub name: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub territory: bool,
    pub queued_recruitment: bool,
    pub map_icon: bool,
    pub province: ProvinceId,
    pub name: GameText,
    pub development: super::Development,
    pub autonomy: i32,
    pub autonomy_floor: i32,
    pub unrest: i32,
    pub unrest_text: GameText,
    pub rebel_name: GameText,
    pub autonomy_tooltip: GameText,
    pub culture_tooltip: GameText,
    pub culture_delayed: GameText,
    pub culture_status_frame: Option<i32>,
    pub free_slots: i32,
    pub icon: i32,
    pub progress: Option<i32>,
    pub detail: GameText,
    pub choices: Box<[Choice]>,
}

impl Choice {
    pub fn bytes(&self) -> usize {
        self.label.byte_len()
            + self.button_caption.byte_len()
            + self.confirm.as_ref().map_or(0, |p| size_of::<ConfirmPrompt>() + p.bytes())
            + self.delayed.byte_len()
            + self.modifier.byte_len()
            + self.modifier_delayed.byte_len()
            + self.tooltip.byte_len()
            + self.order.as_ref().map_or(0, Command::bytes)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub confirm: Option<Box<ConfirmPrompt>>,
    pub label: GameText,
    pub button_caption: GameText,
    pub delayed: GameText,
    pub modifier: GameText,
    pub modifier_delayed: GameText,
    pub cost: i32,
    pub gain: i32,
    pub improvement_value: i32,
    pub tooltip: GameText,
    pub order: Option<Command>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub owner: Tag,
    pub actor: Tag,
    pub province: Option<ProvinceId>,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Area(areas::Change),
    Estate(governance::Command),
    Train(Composition),
    Save(Template),
    DeleteTemplate(Template),
    Automate(improve::Order),
    Develop(u8),
    Core,
    CancelCore,
    Exploit(u8),
    Autonomy(bool),
    Missionary(bool),
    Culture(GameText),
    CancelCulture,
    Build(u32),
    Manufactory(u32),
    Invest(i32),
    Hire(CompanyId),
    Recruit { kind: u8, unit: GameText },
    FlagshipPort,
    Flagship(Box<flagship::Order>),
    SpecialLand { kind: u8, category: u8, unit: GameText },
    SpecialNavy { kind: u8, category: u8, unit: GameText },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Confirmation<'a> {
    Core,
    CancelCore,
    Missionary { recall: bool },
    Culture(&'a GameText),
    CancelCulture,
}

impl Command {
    pub fn confirmation(&self) -> Option<Confirmation<'_>> {
        match &self.action {
            Action::Core => Some(Confirmation::Core),
            Action::CancelCore => Some(Confirmation::CancelCore),
            Action::Missionary(recall) => Some(Confirmation::Missionary { recall: *recall }),
            Action::Culture(key) => Some(Confirmation::Culture(key)),
            Action::CancelCulture => Some(Confirmation::CancelCulture),
            _ => None,
        }
    }

    pub fn estate(actor: Tag, choice: &governance::Action) -> Option<Self> {
        choice.enabled.then(|| Self { actor, owner: actor, province: None, action: Action::Estate(choice.command.clone()) })
    }
    pub fn bytes(&self) -> usize {
        match &self.action {
            Action::Save(template) | Action::DeleteTemplate(template) => template.name.byte_len(),
            Action::Flagship(order) => order.bytes(),
            Action::Estate(governance::Command::Written(s)) => s.byte_len(),
            Action::Recruit { unit, .. } | Action::SpecialLand { unit, .. } | Action::SpecialNavy { unit, .. } | Action::Culture(unit) => unit.byte_len(),
            _ => 0,
        }
    }
}

impl Snapshot {
    pub fn rows(&self) -> Option<&[Row]> {
        match self {
            Self::Provinces(page) => Some(&page.rows),
            Self::Navy(menu) => Some(&menu.rows),
            Self::Buildings(menu) => Some(&menu.rows),
            Self::Land(menu) => Some(&menu.destinations),
            Self::Companies(menu) => Some(&menu.destinations),
            _ => None,
        }
    }

    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Ledger(l) => l.variable_bytes(),
            Self::Areas(a) => size_of_val(&**a) + a.iter().map(Area::bytes).sum::<usize>(),
            Self::Estates(s) => s.variable_bytes(),
            Self::Templates(summary) => size_of::<TemplateSummary>() + summary.bytes(),
            Self::Diplomacy(menu) => menu.variable_bytes(),
            Self::Companies(menu) => menu.variable_bytes(),
            Self::Land(menu) => menu.variable_bytes(),
            Self::Designer(designer) => designer.bytes(),
            Self::Navy(menu) => menu.bytes(),
            Self::Buildings(menu) => menu.bytes(),
            Self::Menu(items) => size_of_val(&**items) + items.iter().map(|s| s.key.byte_len() + s.name.byte_len()).sum::<usize>(),
            Self::Provinces(page) => page.title.byte_len() + page.overextension.byte_len() + rows_bytes(&page.rows),
        }
    }
}

pub fn rows_bytes(rows: &[Row]) -> usize {
    size_of_val(rows)
        + rows
            .iter()
            .map(|r| {
                r.name.byte_len()
                    + r.unrest_text.byte_len()
                    + r.rebel_name.byte_len()
                    + r.autonomy_tooltip.byte_len()
                    + r.culture_tooltip.byte_len()
                    + r.culture_delayed.byte_len()
                    + r.detail.byte_len()
                    + size_of_val(&*r.choices)
                    + r.choices.iter().map(Choice::bytes).sum::<usize>()
            })
            .sum::<usize>()
}

pub mod areas;
pub mod buildings;
pub mod catalog;
pub mod companies;
pub mod diplomacy;
pub mod flagship;
pub mod improve;
pub mod land;
pub mod ledger;
pub mod templates;
