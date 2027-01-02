//! The active construction tool or ledger page supplies one demand.
//! Country and province identities survive local sorting and filtering.
pub use eu4_harmony_core_domain::builders::{rows_bytes, Action, Choice, Command, Confirmation, ProvincePage, Query, Row, Selection, Snapshot, Tab};
use {companies::CompanyIdExt, flagship::OrderExt};
mod areas;
mod buildings;
use super::governance;
pub use areas::Area;
pub(in crate::domain) use buildings::generic as generic_manufactory;
pub use buildings::{BuildingMenu, BuildingSlot};
mod catalog;
mod diplomacy;
pub use diplomacy::{ActionId, ActionMenu, Candidate, DiplomacyGroup, Offer};
mod companies;
mod flagship;
use catalog::TableSource;
pub use catalog::{IdentifyTable, Table};
pub use companies::{Company, CompanyId, CompanyMenu};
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
pub use templates::{Composition, Template, TemplateSummary};

pub(in crate::domain) trait BuildCommand: Sized {
    fn written(&self) -> Option<String>;
}
impl BuildCommand for Command {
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
            Action::Area(_) | Action::Estate(_) | Action::Save(_) | Action::DeleteTemplate(_) | Action::Train(_) | Action::Automate(_) => return None,
            Action::Develop(skill) => crate::power::written(tag, 7, *[PowerKind::Adm, PowerKind::Dip, PowerKind::Mil].get(*skill as usize)?, id as i32),
            Action::Core => crate::power::written(tag, 17, PowerKind::Adm, id as i32),
            Action::CancelCore => commands::write("cancel_build_core", country().word("province", id)),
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
    if matches!(query, Query::Companies | Query::Hire(_)) {
        let country = crate::country(m, ctx, actor)?;
        let (title, limit, production, _) = land::header_limits(m, country)?;
        let items = companies::list(m, ctx, country)?;
        let destinations = match *query {
            Query::Hire(id) if items.iter().any(|c| c.id == id && c.available) => {
                let Snapshot::Provinces(page) = province::capture(m, ctx, actor, *query)? else { return Ok(Snapshot::Empty) };
                page.rows
            }
            _ => Box::default(),
        };
        return Ok(Snapshot::Companies(Box::new(CompanyMenu { title, limit, production, items, destinations })));
    }
    if matches!(query, Query::Tab(Tab::Land) | Query::Recruit(0..=2) | Query::SpecialLand { .. } | Query::Train(Composition { fleet: false, .. })) {
        let mut menu = land::capture(m, crate::country(m, ctx, actor)?)?;
        let active = match query {
            Query::Recruit(0..=2) | Query::SpecialLand { .. } => menu.units.iter().any(|u| u.query() == *query),
            Query::Train(plan) => !plan.fleet && menu.templates.iter().any(|t| t.plan == *plan),
            _ => false,
        };
        if active {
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
        return templates::page(m, crate::country(m, ctx, actor)?, Composition::new(*tab == Tab::FleetTemplate));
    }
    if let Query::TemplateEditor(plan) = query {
        return templates::page(m, crate::country(m, ctx, actor)?, *plan);
    }
    if matches!(query, Query::Tab(Tab::Diplomacy) | Query::DiplomacyGroup(_) | Query::Diplomacy(_, _)) {
        return diplomacy::capture(m, ctx, actor, *query).map(Snapshot::Diplomacy);
    }
    province::capture(m, ctx, actor, *query)
}
pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor != Some(command.actor) || ctx.player.acting() != actor {
        return None;
    }
    if let Action::Automate(order) = command.action {
        let country = crate::country(m, ctx, command.actor).ok()?;
        return improve::build(m, country, command.actor, order).ok().flatten();
    }
    if let Action::Estate(choice) = &command.action {
        let governance::Snapshot::Estates(s) = governance::evaluate(m, ctx, &governance::Query::Estates).ok()? else { return None };
        let mut valid =
            s.interactions.iter().map(|v| &v.action).chain(
                s.estates.iter().flat_map(|e| e.privileges.iter().flat_map(|v| std::iter::once(&v.action).chain(v.picker.as_deref().map(|p| &p.action)))),
            );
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
    if let Action::DeleteTemplate(template) = &command.action {
        let country = crate::country(m, ctx, command.actor).ok()?;
        let written = templates::delete(m, country, command.actor, template)?;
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
