//! The active construction tool or ledger page supplies one demand.
//! Country and province identities survive local sorting and filtering.
mod areas;
mod buildings;
use super::governance;
pub use areas::Area;
pub(in crate::domain) use buildings::generic as generic_manufactory;
pub use buildings::{BuildingMenu, BuildingSlot};
mod catalog;
mod diplomacy;
pub use diplomacy::{ActionId, ActionMenu, Candidate, Offer};
mod companies;
mod flagship;
pub use catalog::Table;
pub use companies::{Company, CompanyId};
pub use flagship::{Designer, FlagshipDesign, FlagshipModification, NavyMenu, NavyUnit};
mod improve;
pub use improve::{AutomatedDiplomat, ImproveRule};
mod investments;
mod land;
mod ledger;
pub(crate) use land::{can_recruit_special, recruit_special};
pub use land::{LandMenu, LandUnit};
mod metrics;
mod province;
mod templates;
use super::{CheckedCall, ConfirmPrompt, ProvinceId};
use crate::{
    commands::{self, Block, NativeCommand},
    economy::GameText,
    Country, GResult, Province, Tag, World,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{GameSession, ProvinceGeometry},
    points::Point,
};
pub use ledger::{Cell, Ledger, Line, Nation};
pub(super) use templates::{has_local_template, local_templates, ARMY_CLASS, NAVY_CLASS};
pub use templates::{Composition, Template};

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
    Train(Composition),
    Recruit(u8),
    Flagship,
    Design(FlagshipDesign),
    DesignName(FlagshipDesign),
    SpecialLand { kind: u8, category: u8 },
    SpecialNavy { kind: u8, category: u8 },
    Companies,
    Hire(CompanyId),
    Diplomacy(ActionId),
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
    Companies(Box<[Company]>),
    Templates(Box<[Template]>),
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
    fn bytes(&self) -> usize {
        self.label.byte_len()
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
    owner: Tag,
    actor: Tag,
    province: Option<ProvinceId>,
    action: Action,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Area(areas::Change),
    Estate(governance::Command),
    Train(Composition),
    Save(Template),
    Diplomatic { target: Tag, id: ActionId, key: GameText },
    Automate(improve::Order),
    Develop(u8),
    Core,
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
    Missionary { recall: bool },
    Culture(&'a GameText),
    CancelCulture,
}

impl Command {
    pub fn confirmation(&self) -> Option<Confirmation<'_>> {
        match &self.action {
            Action::Core => Some(Confirmation::Core),
            Action::Missionary(recall) => Some(Confirmation::Missionary { recall: *recall }),
            Action::Culture(key) => Some(Confirmation::Culture(key)),
            Action::CancelCulture => Some(Confirmation::CancelCulture),
            _ => None,
        }
    }

    pub fn estate(actor: Tag, choice: &governance::Action) -> Option<Self> {
        choice.enabled.then(|| Self { actor, owner: actor, province: None, action: Action::Estate(choice.command.clone()) })
    }
    fn bytes(&self) -> usize {
        match &self.action {
            Action::Save(template) => template.name.byte_len(),
            Action::Flagship(order) => order.bytes(),
            Action::Estate(governance::Command::Written(s)) => s.byte_len(),
            Action::Recruit { unit, .. }
            | Action::SpecialLand { unit, .. }
            | Action::SpecialNavy { unit, .. }
            | Action::Culture(unit)
            | Action::Diplomatic { key: unit, .. } => unit.byte_len(),
            _ => 0,
        }
    }
    fn written(&self) -> Option<String> {
        use super::development::PowerKind;
        let id = self.province?.get();
        let tag = self.actor.letters();
        let country = || Block::new().tag("country", tag);
        let key = |name: &GameText| {
            let s = std::str::from_utf8(name.as_bytes()).ok()?;
            (!s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))).then(|| s.to_owned())
        };
        Some(match &self.action {
            Action::Area(_) | Action::Estate(_) | Action::Save(_) | Action::Train(_) => return None,
            Action::Diplomatic { .. } | Action::Automate(_) => return None,
            Action::Develop(skill) => crate::power::written(tag, 7, *[PowerKind::Adm, PowerKind::Dip, PowerKind::Mil].get(*skill as usize)?, id as i32),
            Action::Core => crate::power::written(tag, 17, PowerKind::Adm, id as i32),
            Action::Exploit(skill) if *skill < 3 => {
                commands::write("exploit_development", Block::new().block("members", Block::new().tag("dummy", tag).word("dummy", skill).word("dummy", id)))
            }
            Action::Exploit(_) => return None,
            Action::Autonomy(raise) => {
                commands::write(if *raise { "increase_autonomy_command" } else { "decrease_autonomy_command" }, country().word("location", id))
            }
            Action::Missionary(recall) => super::internal::missionaries::written(self.owner, self.actor, id, *recall),
            Action::Culture(name) => commands::write("change_culture", Block::new().word("province", id).word("culture", key(name)?)),
            Action::CancelCulture => commands::write("cancel_change_culture", country().word("province", id)),
            Action::Build(index) | Action::Manufactory(index) => {
                commands::write("constructbuilding", Block::new().word("building", index).word("province", id).tag("builder", tag))
            }
            Action::Invest(index) => commands::write(
                "make_trade_company_investment",
                Block::new().block("members", Block::new().tag("dummy", tag).word("dummy", index).word("dummy", id)),
            ),
            Action::Recruit { unit, .. } => commands::write("buildunit", country().word("province", id).quoted("unit", key(unit)?)),
            Action::FlagshipPort => return None,
            Action::Flagship(order) => order.written(self.actor, self.province?)?,
            Action::SpecialLand { kind, category, .. } | Action::SpecialNavy { kind, category, .. } => {
                recruit_special(self.actor, self.province?, *kind, *category, 1)
            }
            Action::Hire(company) => commands::write("buildunit", country().word("province", id).block("mercenary", company.block()).word("category", 1)),
        })
    }
}

impl Snapshot {
    pub fn rows(&self) -> Option<&[Row]> {
        match self {
            Self::Provinces(page) => Some(&page.rows),
            Self::Navy(menu) => Some(&menu.rows),
            Self::Buildings(menu) => Some(&menu.rows),
            Self::Land(menu) => Some(&menu.destinations),
            _ => None,
        }
    }

    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Ledger(l) => l.variable_bytes(),
            Self::Areas(a) => size_of_val(&**a) + a.iter().map(Area::bytes).sum::<usize>(),
            Self::Estates(s) => s.variable_bytes(),
            Self::Templates(items) => size_of_val(&**items) + items.iter().map(|t| t.name.byte_len()).sum::<usize>(),
            Self::Diplomacy(menu) => menu.variable_bytes(),
            Self::Companies(items) => size_of_val(&**items) + items.iter().map(|c| c.name.byte_len() + c.tooltip.byte_len()).sum::<usize>(),
            Self::Land(menu) => menu.variable_bytes(),
            Self::Designer(designer) => designer.bytes(),
            Self::Navy(menu) => menu.bytes(),
            Self::Buildings(menu) => menu.bytes(),
            Self::Menu(items) => size_of_val(&**items) + items.iter().map(|s| s.key.byte_len() + s.name.byte_len()).sum::<usize>(),
            Self::Provinces(page) => page.title.byte_len() + page.overextension.byte_len() + rows_bytes(&page.rows),
        }
    }
}
fn rows_bytes(rows: &[Row]) -> usize {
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
fn text(bytes: impl AsRef<[u8]>) -> GResult<GameText> {
    Ok(GameText::from_bytes(bytes).map_err(|_| "builder text exceeds capacity".to_string())?)
}
fn name(m: &Memory, p: Province) -> GResult<GameText> {
    match p.geometry(m)? {
        Some(g) => text(game_string::read(m, g.addr() + ProvinceGeometry::NAME)?),
        None => text(p.id(m)?.to_string()),
    }
}

pub fn points() -> Vec<Point> {
    let mut p = catalog::points();
    p.extend(diplomacy::points());
    p.extend(improve::points());
    p.extend(companies::points());
    p.extend(flagship::points());
    p.extend(ledger::points());
    p.extend(land::points());
    p.extend(investments::points());
    p.extend(templates::points());
    p.extend(metrics::points());
    p.extend(areas::points());
    p.extend(buildings::points());
    p.extend(province::points());
    p
}

pub fn evaluate(m: &Memory, ctx: &World, query: &Query) -> GResult<Snapshot> {
    if let Query::Ledger { table, columns } = query {
        return ledger::capture(m, ctx, *table, *columns).map(Snapshot::Ledger);
    }
    let Some(actor) = ctx.player.acting() else { return Ok(Snapshot::Empty) };
    if matches!(query, Query::Tab(Tab::Buildings) | Query::Building(_) | Query::BuildingWithSubjects(_) | Query::Manufactory | Query::ManufactoryWithSubjects) {
        return buildings::capture(m, ctx, actor, *query);
    }
    if let Query::Design(design) | Query::DesignName(design) = query {
        return flagship::capture(m, ctx, actor, *design, matches!(query, Query::DesignName(_)));
    }
    if matches!(query, Query::Tab(Tab::States) | Query::Edicts | Query::PickEdict(_)) {
        return areas::capture(m, ctx, actor, *query);
    }
    if *query == Query::Estates {
        return governance::evaluate(m, ctx, &governance::Query::Estates).map(Snapshot::Estates);
    }
    if matches!(query, Query::Tab(Tab::Land) | Query::SpecialLand { .. }) {
        let mut menu = land::capture(m, crate::country(m, ctx, actor)?)?;
        if matches!(query, Query::SpecialLand { .. }) && menu.units.iter().any(|u| u.query() == *query) {
            let Snapshot::Provinces(page) = province::capture(m, ctx, actor, *query)? else { return Ok(Snapshot::Empty) };
            menu.destinations = page.rows;
        }
        return Ok(Snapshot::Land(Box::new(menu)));
    }
    if matches!(
        query,
        Query::Tab(Tab::Navy) | Query::Recruit(3..=6) | Query::Flagship | Query::SpecialNavy { .. } | Query::Train(Composition { fleet: true, .. })
    ) {
        let country = crate::country(m, ctx, actor)?;
        let rows = if *query == Query::Tab(Tab::Navy) {
            Box::default()
        } else {
            let Snapshot::Provinces(page) = province::capture(m, ctx, actor, *query)? else { return Ok(Snapshot::Empty) };
            page.rows
        };
        return flagship::navy(m, country, rows);
    }
    if let Query::Tab(tab @ (Tab::ArmyTemplate | Tab::FleetTemplate)) = query {
        return templates::page(m, crate::country(m, ctx, actor)?, *tab == Tab::FleetTemplate);
    }
    if matches!(query, Query::Tab(Tab::Diplomacy) | Query::Diplomacy(_)) {
        return diplomacy::capture(m, ctx, actor, *query).map(Snapshot::Diplomacy);
    }
    province::capture(m, ctx, actor, *query)
}
pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor != Some(command.actor) || ctx.player.acting() != actor {
        return None;
    }
    if let Action::Diplomatic { target, id, key } = &command.action {
        return diplomacy::build(m, ctx, command.actor, *target, *id, key).ok().flatten();
    }
    if let Action::Automate(order) = command.action {
        let country = crate::country(m, ctx, command.actor).ok()?;
        return improve::build(m, country, command.actor, order).ok().flatten();
    }
    if let Action::Estate(choice) = &command.action {
        let governance::Snapshot::Estates(s) = governance::evaluate(m, ctx, &governance::Query::Estates).ok()? else { return None };
        let mut valid = s.interactions.iter().map(|v| &v.action).chain(s.estates.iter().flat_map(|e| e.privileges.iter().map(|v| &v.action)));
        if !valid.any(|a| a.enabled && &a.command == choice) {
            return None;
        }
        return governance::build_command(m, ctx, _session, actor, choice);
    }
    if let Action::Save(template) = &command.action {
        let country = crate::country(m, ctx, command.actor).ok()?;
        let written = templates::save(m, country, command.actor, template)?;
        return NativeCommand::from_written(m, &written).ok();
    }
    let province = command.province?;
    let p = crate::province_array(m, ctx.world).ok()?.get(province.get() as usize)?;
    if p.owner(m).ok()? != command.owner || p.id(m).ok()? as u32 != province.get() {
        return None;
    }
    let country = crate::country(m, ctx, command.actor).ok()?;
    if command.owner != command.actor
        && (!matches!(command.action, Action::Develop(_) | Action::Build(_) | Action::Manufactory(_) | Action::Missionary(_))
            || !country.subjects().read(m, 4096).ok()?.contains(&command.owner))
    {
        return None;
    }
    if matches!(command.action, Action::Build(_) | Action::Manufactory(_)) {
        if !buildings::valid(m, ctx, country, p, command).ok()? {
            return None;
        }
        return NativeCommand::from_written(m, &command.written()?).ok();
    }
    if let Action::Area(change) = command.action {
        return NativeCommand::from_written(m, &areas::written(m, ctx, country, p, change)?).ok();
    }
    if let Action::SpecialLand { category, .. } | Action::SpecialNavy { category, .. } = command.action {
        if !land::unlocked(m, country, category).ok()? {
            return None;
        }
    }
    let choice = province::choice(m, country, p, command.clone()).ok()?;
    if choice.order.as_ref() != Some(command) {
        return None;
    }
    let written = match command.action {
        Action::Train(plan) => templates::train(m, command.actor, province, plan)?,
        _ => command.written()?,
    };
    NativeCommand::from_written(m, &written).ok()
}
#[cfg(test)]
mod tests;
