//! The GUI supplies only a selection key. Resolve it in the current world
//! and publish values and orders with the exact same province identity.
use crate::domain::alerts::ReadTradeNode;
pub use eu4_harmony_core_domain::provinces::{
    Action, BuildingSlot, Category, Choice, Command, CountryRow, CultureRow, Detail, DiplomaticStatus, EdictRow, Field, HolyOrderRow, InstitutionRow,
    Integration, Investment, Modifier, ModifierIcon, NodeCompany, Order, Overview, Page, ProgressBar, Query, Row, Snapshot, StateHeader, StateProvinceRow,
    StateView, SupplyDepots, TradeColor, TradeShares, View,
};
mod actions;
pub(super) use actions::DEVELOP;
mod civic;
pub(super) use civic::{AREA_KEY, OWNER_KEY};
mod construction;
pub(in crate::domain) use construction::building_sprites;
pub(super) mod recruit;
pub(in crate::domain) use recruit::GOLDEN;
pub use recruit::{QueuedUnit, Recruitment, RecruitmentPanel, RecruitmentRow, RecruitmentValue};
mod clients;
pub use clients::ClientSetup;
mod economics;
mod minorities;
pub use minorities::{Expulsions, Minority, MinorityPicker};
mod military;
mod society;
mod values;
pub(in crate::domain) use construction::completion as construction_completion;
pub use construction::{map_constructions, map_progress_bars, MapConstruction, MapProgressBar, MapProgressKind};
pub use construction::{GridBuilding, GridOverlay, Plot, PlotKind};
pub use values::Revolution;
pub(super) mod cores;
pub use cores::{CoreShield, ShieldKind};
pub(in crate::domain) mod details;
pub(super) use details::ENACT;
mod projects;
pub use projects::{Boost, ProjectRow};
mod geography;
mod growth;
pub use geography::trade_modifier_images;
mod history;
pub use history::HistoryRow;
mod claim;
mod companies;
mod controls;
mod foreign;
mod hover;
mod overview;
pub(in crate::domain) mod prompts;
mod razing;
mod reads;
mod siege;
pub use siege::{SiegeArt, SiegeView};
mod status;
pub(super) use reads::{region_name, unrest};
mod state;
pub use state::BannerOrders;
pub(super) use state::PRICE;
mod trade;
pub use trade::{EnvoyOption, IncomingNode, MerchantChoice, PowerModifier, TradeDetails, TradePolicy};
mod tribal;
pub use tribal::Colony;

use super::{dialogs::hover::trim_tooltip_bytes, foreign::merchants, ConfirmPrompt, ProvinceId, Tip};
use crate::{
    commands::{write, Block, NativeCommand},
    economy::GameText,
    Ctx, GResult, Province, Tag, World,
};
use eu4_harmony_core_domain::provinces::KEYS;
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
use std::hash::BuildHasher;

const TRADE_COMPANY_NODE: usize = 0x130;
pub(in crate::domain) trait QueryExt: Sized {
    fn siege_province(&self, m: &Memory, array: crate::ProvinceArray) -> GResult<Option<Province>>;
}
impl QueryExt for Query {
    // A combat can end between the GUI selection and this read. Only
    // the simulation's live provinces can supply a siege to inspect.
    fn siege_province(&self, m: &Memory, array: crate::ProvinceArray) -> GResult<Option<Province>> {
        for p in (1..array.count).filter_map(|i| array.get(i)) {
            if self.matches(p.active_siege(m)?) {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }
}

pub(in crate::domain) trait CapturePage: Sized {
    fn put(&mut self, field: Field, value: impl AsRef<[u8]>) -> GResult<()>;
    fn explain(&mut self, field: Field, tip: impl AsRef<[u8]>) -> GResult<()>;
    fn explain_pair(&mut self, field: Field, main: impl AsRef<[u8]>, delayed: impl AsRef<[u8]>) -> GResult<()>;
    fn choice(&mut self, action: Action, tip: impl AsRef<[u8]>, written: Option<String>) -> GResult<()>;
    fn choice_pair(&mut self, action: Action, main: impl AsRef<[u8]>, delayed: impl AsRef<[u8]>, written: Option<String>) -> GResult<()>;
    fn offer(&mut self, action: Action, tip: Tip, written: Option<String>, confirm: Option<ConfirmPrompt>) -> GResult<()>;
    fn offer_order(&mut self, action: Action, tip: Tip, order: Option<Order>, confirm: Option<ConfirmPrompt>) -> GResult<()>;
}
impl CapturePage for Page {
    fn put(&mut self, field: Field, value: impl AsRef<[u8]>) -> GResult<()> {
        self.values.push((field, text(value)?));
        Ok(())
    }
    fn explain(&mut self, field: Field, tip: impl AsRef<[u8]>) -> GResult<()> {
        self.explain_pair(field, tip, [])
    }
    fn explain_pair(&mut self, field: Field, main: impl AsRef<[u8]>, delayed: impl AsRef<[u8]>) -> GResult<()> {
        if !main.as_ref().is_empty() || !delayed.as_ref().is_empty() {
            self.explanations.push((field, Tip::new(text(main)?, text(delayed)?)));
        }
        Ok(())
    }
    fn choice(&mut self, action: Action, tip: impl AsRef<[u8]>, written: Option<String>) -> GResult<()> {
        self.choice_pair(action, tip, [], written)
    }
    fn choice_pair(&mut self, action: Action, main: impl AsRef<[u8]>, delayed: impl AsRef<[u8]>, written: Option<String>) -> GResult<()> {
        self.offer(action, Tip::new(text(main)?, text(delayed)?), written, None)
    }
    fn offer(&mut self, action: Action, tip: Tip, written: Option<String>, confirm: Option<ConfirmPrompt>) -> GResult<()> {
        let order = written.map(|s| text(s).map(Order::Written)).transpose()?;
        self.offer_order(action, tip, order, confirm)
    }
    fn offer_order(&mut self, action: Action, tip: Tip, order: Option<Order>, confirm: Option<ConfirmPrompt>) -> GResult<()> {
        let needs_dialog = matches!(
            action,
            Action::Claim
                | Action::Core
                | Action::State
                | Action::Territory
                | Action::Concentrate
                | Action::Centralize
                | Action::Enact(_)
                | Action::Metropolitan
                | Action::Pasha(_)
                | Action::HolyOrder(_)
                | Action::Expand
                | Action::Reduce
                | Action::MoveCapital
                | Action::MovePort
                | Action::Seat(_)
                | Action::StopCore(_)
                | Action::StopConversion(_)
                | Action::Missionary
                | Action::Build(_)
                | Action::Exploit(_)
                | Action::Raze
                | Action::Empire(_)
                | Action::Sortie
                | Action::Frontier
                | Action::Company(_)
                | Action::RaiseBanners
                | Action::RaiseCawa
                | Action::CreateJanissaries
                | Action::StopIntegration(_)
                | Action::TradePost
                | Action::JoinCompany
                | Action::LeaveCompany
                | Action::Invest(_)
                | Action::Policy(_)
                | Action::Abandon
                | Action::AbandonColony
                | Action::Settle
                | Action::SettlementGrowth { .. }
                | Action::Migrate
                | Action::AddTribalLand
                | Action::Return(_)
                | Action::Convert(_)
                | Action::CenterUpgrade(_)
                | Action::CenterDowngrade(_)
                | Action::Destroy(_)
                | Action::Cancel(..)
                | Action::BuildProject(_)
                | Action::CancelProject { .. }
                | Action::BoostProject { .. }
                | Action::Upgrade(..)
                | Action::Move(..)
        );
        if (needs_dialog && order.is_some()) != confirm.is_some() {
            return Err("province dialog does not match its order".to_string().into());
        }
        self.publish_choice(action, tip, order, confirm);
        Ok(())
    }
}
fn tooltip(m: &Memory, write: impl FnOnce(usize) -> eu4_harmony_core_base::Result<usize>) -> GResult<Tip> {
    let (main, delayed) = super::dialogs::hover::topbar::with_tooltip_aggregate(m, |out| write(out).map(|_| ()))?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}
fn text(bytes: impl AsRef<[u8]>) -> GResult<GameText> {
    Ok(GameText::from_bytes(bytes).map_err(|_| "province text exceeds capacity".to_string())?)
}
pub fn points() -> Vec<Point> {
    [
        vec![
            Point::keep(0x13d1323, "38 98 30 01 00 00", "trade company node").uses(&[TRADE_COMPANY_NODE]),
            Point::keep(0x139c94f, "48 8b 46 28 f6 80 29 02 00 00 08", "Reject wasteland provinces in province view").uses(&[
                Province::GEOMETRY,
                eu4_harmony_core_native::objects::ProvinceGeometry::CLIMATE,
                eu4_harmony_core_native::objects::ProvinceGeometry::IMPASSABLE as usize,
            ]),
        ],
        prompts::points(),
        hover::points(),
        controls::points(),
        razing::points(),
        values::points(),
        economics::points(),
        minorities::points(),
        military::points(),
        society::points(),
        state::points(),
        actions::points(),
        construction::points(),
        civic::points(),
        cores::points(),
        details::points(),
        projects::points(),
        geography::points(),
        growth::points(),
        history::points(),
        reads::points(),
        siege::points(),
        overview::points(),
        clients::points(),
        recruit::points(),
        foreign::points(),
        status::points(),
        claim::points(),
        trade::points(),
        tribal::points(),
        companies::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
pub fn evaluate(m: &Memory, world: &World, query: &Query) -> GResult<Snapshot> {
    capture(m, world, query, None)
}
fn capture(m: &Memory, world: &World, query: &Query, admitted: Option<ProvinceId>) -> GResult<Snapshot> {
    let Some(actor) = world.player.acting() else { return Ok(Snapshot::Empty) };
    let ctx = Ctx { country: crate::country(m, world, actor)?, player: actor, world: world.world, countries: world.countries, date: world.date };
    let array = crate::province_array(m, ctx.world)?;
    let mut node = None;
    let selected = if query.view == View::Trade {
        use super::foreign::trade as t;
        let first = ctx.world.read_at::<usize>(m, t::NODES)?;
        let count = eu4_harmony_core_native::containers::bounded(ctx.world.read_at::<i32>(m, t::NODE_COUNT)?, t::MOST)?;
        let Some(index) = query.slot(first, count, t::NODE_SIZE) else { return Ok(Snapshot::Empty) };
        let address = first + index * t::NODE_SIZE;
        let definition = m.ptr(address + t::DEFINITION)?;
        if definition == 0 || m.i32(definition + t::INDEX)? as usize != index {
            return Ok(Snapshot::Empty);
        }
        let n = merchants::Node { address, definition, key: game_string::key(m, definition + t::KEY)? };
        let location = m.i32(n.definition + merchants::LOCATION)?;
        node = Some(n);
        array.get(location as usize)
    } else if query.view == View::Siege {
        if let Some(id) = admitted {
            array.get(id.get() as usize)
        } else {
            query.siege_province(m, array)?
        }
    } else {
        query.slot(array.first, array.count, Province::SIZE).and_then(|i| array.get(i))
    };
    let Some(p) = selected else { return Ok(Snapshot::Empty) };
    let Some(id) = ProvinceId::new(p.id(m)? as u32) else { return Ok(Snapshot::Empty) };
    if array.get(id.get() as usize) != Some(p) {
        return Ok(Snapshot::Empty);
    }
    let visibility = super::visibility(m, p, Some(actor))?;
    if visibility == super::ProvinceVisibility::TerraIncognita || (query.view == View::Siege && visibility != super::ProvinceVisibility::Visible) {
        return Ok(Snapshot::Empty);
    }
    let owner = p.owner(m)?;
    if matches!(query.view, View::Province | View::Colony) {
        let habitable = match p.geometry(m)? {
            Some(g) => {
                g.terrain(m)? & eu4_harmony_core_native::objects::ProvinceGeometry::LAND != 0
                    && g.climate(m)? & eu4_harmony_core_native::objects::ProvinceGeometry::IMPASSABLE == 0
            }
            None => false,
        };
        let Some(target) = province_view(habitable, owner.valid(), p.is_city(m)?, p.colony_size(m)?) else { return Ok(Snapshot::Empty) };
        if target != query.view {
            return Ok(Snapshot::Redirect(target));
        }
    }
    let mut page = Page::new(*query, actor, id, owner, p.controller(m)?);
    if let Some(n) = node {
        page.trade_company_node = m.u8(n.address + TRADE_COMPANY_NODE)? != 0;
        trade::capture(m, &ctx, p, &n, &mut page)?;
        if page.trade_company_node {
            companies::capture(m, &ctx, array, &n, &mut page)?;
        }
    } else if query.view == View::Siege {
        let siege = p.active_siege(m)?;
        if !query.matches(siege) || !reads::siege(m, siege, &mut page)? {
            return Ok(Snapshot::Empty);
        }
        reads::fort(m, p, &mut page)?;
        actions::siege(m, &ctx, p, siege, &mut page)?;
        siege::capture(m, &ctx, p, siege, &mut page)?;
    } else {
        if let Some(trade) = p.trade_node(m)? {
            page.trade_node = super::alerts::TradeNodeId::identify(m, ctx.world, trade.addr())?;
        }
        reads::province(m, &ctx, p, &mut page)?;
        hover::capture(m, p, &mut page)?;
        geography::capture(m, world, p, &array, &mut page)?;
        if query.view == View::Colony {
            actions::colony(m, &ctx, p, &mut page)?;
            tribal::colony_details(m, &ctx, p, &mut page)?;
            overview::colony_tips(m, &ctx, p, &mut page)?;
            economics::colony(m, &ctx, p, &mut page)?;
            society::colony(m, p, &mut page)?;
        } else {
            actions::province(m, &ctx, p, &mut page)?;
            civic::capture(m, &ctx, p, &mut page)?;
            details::capture(m, &ctx, p, &mut page)?;
            overview::capture(m, &ctx, p, &mut page)?;
            growth::capture(m, &ctx, p, &mut page)?;
            clients::capture(m, &ctx, p, &mut page)?;
            if query.detail.has_buildings() {
                values::capture(m, &ctx, p, &mut page)?;
                trade::center(m, &ctx, p, &mut page)?;
            }
            construction::capture(m, &ctx, p, &mut page)?;
            controls::capture(m, &ctx, p, &mut page)?;
            if page.overview.raze {
                razing::capture(m, &ctx, p, &mut page)?;
            }
            actions::core_buttons(m, &ctx, p, &mut page)?;
            military::capture(m, &ctx, p, &mut page)?;
            economics::capture(m, &ctx, p, &mut page)?;
            society::capture(m, &ctx, p, &mut page)?;
            if query.history && admitted.is_none() {
                page.history = history::capture(m, p)?;
            }
        }
    }
    Ok(Snapshot::Page(Box::new(page)))
}
fn province_view(habitable: bool, owned: bool, city: bool, size: i32) -> Option<View> {
    if !habitable {
        return None;
    }
    match (owned, city, size > 0) {
        (false, true, _) => None,
        (false, false, _) | (true, false, true) => Some(View::Colony),
        _ => Some(View::Province),
    }
}
pub fn build_command<'m>(m: &'m Memory, world: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor != Some(command.actor) || actor != world.player.acting() {
        return None;
    }
    if let Order::Cancel(written) = &command.order {
        let p = crate::province_array(m, world.world).ok()?.get(command.province.get() as usize)?;
        if command.owner != command.actor && crate::country(m, world, command.owner).ok()?.overlord(m).ok()? != command.actor {
            return None;
        }
        if !map_constructions(m, p, command.actor).ok()?.iter().any(|item| item.cancel.as_ref() == Some(command)) {
            return None;
        }
        return NativeCommand::from_written(m, std::str::from_utf8(written.as_bytes()).ok()?).ok();
    }
    if command.action == Action::MergeSiegeUnits {
        let p = crate::province_array(m, world.world).ok()?.get(command.province.get() as usize)?;
        let siege = p.active_siege(m).ok()?;
        if !command.query.matches(siege) || super::units::CAN_DISPLAY.call(m, [siege]).ok()? as u8 == 0 {
            return None;
        }
    }
    let Snapshot::Page(page) = capture(m, world, &command.query, Some(command.province)).ok()? else { return None };
    if let Order::TradingCity(Some(name)) | Order::CreateClientState { name: Some(name), .. } = &command.order {
        let setup = &page.client_setup;
        let initial = Command {
            order: match command.order {
                Order::CreateClientState { government, local_dynasty, .. } => {
                    if government > 2 || (government == 2 && !setup.revolution_available) || (!local_dynasty && !setup.own_dynasty_available) {
                        return None;
                    }
                    setup.initial()
                }
                _ => Order::TradingCity(None),
            },
            ..command.clone()
        };
        if !page.choices.iter().any(|c| c.command.as_ref() == Some(&initial)) {
            return None;
        }
        let manager = eu4_harmony_core_native::objects::CountryManager::current(m).ok()??;
        let count = manager.named_count(m).ok()?;
        if !(0..=manager.count(m).ok()?).contains(&count) {
            return None;
        }
        for index in 0..count as usize {
            if index != command.actor.index() as usize {
                let tag = world.countries.get(m, index).ok()??.tag(m).ok()?;
                if details::country_name(m, tag).ok()? == name.as_bytes() {
                    return None;
                }
            }
        }
        let p = crate::province_array(m, world.world).ok()?.get(command.province.get() as usize)?;
        if let Order::CreateClientState { government, local_dynasty, .. } = command.order {
            return NativeCommand::create_client_state(m, command.actor, p, name.as_bytes(), government, local_dynasty).ok();
        }
        return NativeCommand::trading_city(m, command.actor, p, name.as_bytes()).ok();
    }
    if !page.choices.iter().any(|c| c.command.as_ref() == Some(command)) {
        return None;
    }
    match &command.order {
        Order::Cancel(_) | Order::TradingCity(_) | Order::CreateClientState { .. } | Order::Banners { .. } => None,
        Order::AddClientState(tag) => clients::add(m, *tag, command.province),
        Order::Written(s) => NativeCommand::from_written(m, std::str::from_utf8(s.as_bytes()).ok()?).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn selection() -> Query {
        Query::selected(View::Province, 27).unwrap()
    }
    #[test]
    fn colony_completion_changes_the_destination() {
        assert_eq!(province_view(false, false, false, 0), None);
        assert_eq!(province_view(false, true, true, 1000), None);
        assert_eq!(province_view(true, false, false, 0), Some(View::Colony));
        assert_eq!(province_view(true, true, false, 999), Some(View::Colony));
        assert_eq!(province_view(true, true, true, 1000), Some(View::Province));
        assert_eq!(province_view(true, true, false, 0), Some(View::Province));
        assert_eq!(province_view(true, false, true, 0), None);
    }
    #[test]
    fn sea_lakes_and_wastelands_produce_an_empty_province_snapshot() {
        use crate::{player::Player, CountryTable, NativeWorld};
        use eu4_harmony_core_native::{
            objects::{campaign::globals, Country, Map, ProvinceGeometry},
            test_image::{Image, Object},
        };
        let image = Image::new();
        let m = image.memory();
        let actor = Tag(0x0100_0001_0041_5246);
        let country = Object::new(Country::TAG + 8).u64(Country::TAG, actor.0);
        let table = Object::new(16).points_to(8, country);
        let sea_geom = Object::new(ProvinceGeometry::CLIMATE + 4).u8(ProvinceGeometry::TERRAIN, 0).u8(ProvinceGeometry::CLIMATE, 0);
        let wasteland_geom = Object::new(ProvinceGeometry::CLIMATE + 4)
            .u8(ProvinceGeometry::TERRAIN, ProvinceGeometry::LAND)
            .u8(ProvinceGeometry::CLIMATE, ProvinceGeometry::IMPASSABLE);
        let provinces = Object::new(3 * Province::SIZE)
            .i32(Province::SIZE + Province::ID, 1)
            .points_to(Province::SIZE + Province::GEOMETRY, sea_geom)
            .i32(2 * Province::SIZE + Province::ID, 2)
            .points_to(2 * Province::SIZE + Province::GEOMETRY, wasteland_geom);
        let first = provinces.at();
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 3 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64);
        let native = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
        let world = World {
            world: NativeWorld::from_addr(native.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
            player: Player::Plays(actor),
            date: 0,
        };
        for slot in [1, 2] {
            for view in [View::Province, View::Colony] {
                let query = Query::selected(view, first + slot * Province::SIZE).unwrap();
                assert_eq!(evaluate(m, &world, &query).unwrap(), Snapshot::Empty);
            }
        }
    }
    #[test]
    fn only_a_live_province_can_supply_the_selected_siege() {
        use crate::{player::Player, CountryTable, NativeWorld};
        use eu4_harmony_core_native::{
            objects::{campaign::globals, Country, Map},
            test_image::{Image, Object},
        };
        let image = Image::new();
        let m = image.memory();
        let actor = Tag(0x0100_0001_0041_5246);
        let country = Object::new(Country::TAG + 8).u64(Country::TAG, actor.0);
        let table = Object::new(16).points_to(8, country);
        let combat = Object::new(8);
        let slot = 2 * Province::SIZE + Province::ACTIVE_SIEGE;
        let provinces = Object::new(3 * Province::SIZE)
            .u64(Province::ACTIVE_SIEGE, combat.at() as u64)
            .u64(Province::SIZE + Province::ACTIVE_SIEGE, 1)
            .u64(slot, combat.at() as u64);
        let first = provinces.at();
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 3 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64);
        let native = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
        let world = World {
            world: NativeWorld::from_addr(native.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
            player: Player::Plays(actor),
            date: 0,
        };
        let query = Query::selected(View::Siege, combat.at()).unwrap();
        let array = crate::province_array(m, world.world).unwrap();
        assert_eq!(query.siege_province(m, array).unwrap(), array.get(2));
        provinces.set(slot, &0usize.to_ne_bytes());
        drop(combat);
        assert_eq!(query.siege_province(m, array).unwrap(), None);
        assert_eq!(evaluate(m, &world, &query).unwrap(), Snapshot::Empty);
    }
    #[test]
    fn combat_requires_the_original_reference() {
        let q = Query::selected(View::Siege, 37).unwrap();
        assert!(!q.matches(0));
        assert!(!q.matches(37 + (1usize << 32)));
        assert!(q.matches(37));
    }
    #[test]
    fn selections_require_one_live_match() {
        let q = selection();
        assert!(Query::selected(View::Province, 0).is_none());
        assert_eq!(q.variable_bytes(), 0);
        assert_eq!(q.slot(7, 3, 10), Some(2));
        assert_eq!(q.slot(7, 2, 10), None);
        assert_eq!(q.slot(8, 4, 10), None);
        assert_eq!(q.slot(27, 4, 10), None);
        assert_eq!(q.slot((1usize << 32) + 7, 3, 10), None);
        let first = (1usize << 32) - Province::SIZE;
        let last = Query::selected(View::Province, first + 49999 * Province::SIZE).unwrap();
        assert_eq!(last.slot(first, 50000, Province::SIZE), Some(49999));
        assert_eq!(last.slot(first, usize::MAX, Province::SIZE), None);
    }
    #[test]
    fn province_orders_requiring_a_dialog_cannot_be_published_for_immediate_execution() {
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(1), Tag(1));
        for action in [Action::Convert(2), Action::Cancel(3, 47), Action::Destroy(3), Action::Upgrade(4, 2), Action::Move(4, 2)] {
            assert!(page.choice(action, [], Some("order".into())).is_err());
            page.choice(action, [], None).unwrap();
            assert!(page.choices.last().unwrap().command.is_none());
            let dialog = ConfirmPrompt::new(text("title").unwrap(), text("body").unwrap());
            page.offer(action, Tip::default(), Some("order".into()), Some(dialog.clone())).unwrap();
            let choice = page.choices.last().unwrap();
            assert_eq!(choice.confirm.as_ref(), Some(&dialog));
            assert_eq!(choice.command.as_ref().unwrap().action, action);
        }
        assert_eq!(page.bytes(), page.choices.capacity() * size_of::<Choice>() + 5 * (5 + 4 + 5));
    }
    #[test]
    fn delayed_only_help_survives_without_a_command() {
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(2), Tag(3));
        page.explain_pair(Field::RecruitArmy, [], b"under siege").unwrap();
        page.explain_pair(Field::BuildNavy, [], []).unwrap();
        page.choice_pair(Action::Reduce, [], b"foreign province", None).unwrap();
        assert_eq!(page.explanations.len(), 1);
        assert_eq!(page.explanations[0].1.delayed.as_bytes(), b"under siege");
        assert!(page.choices[0].tip.is_empty());
        assert_eq!(page.choices[0].delayed.as_bytes(), b"foreign province");
        assert!(page.choices[0].command.is_none());
    }
    #[test]
    fn count_capacity_and_each_owned_text() {
        assert_eq!(Snapshot::Empty.variable_bytes(), 0);
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(2), Tag(3));
        page.put(Field::Name, b"Rome").unwrap();
        page.explain_pair(Field::Name, b"Capital", b"city").unwrap();
        page.choice_pair(Action::Assault, b"tip", b"reason", Some("order".into())).unwrap();
        page.rows.push(Row {
            identity: 7,
            name: text(b"entry").unwrap(),
            amount: text(b"12").unwrap(),
            effect: text(b"fx").unwrap(),
            progress: 0,
            choice: None,
        });
        page.countries.push(CountryRow {
            color: None,
            tag: Tag(1),
            name: text(b"Spain").unwrap(),
            power: 0,
            income: 0,
            ships: 0,
            province: 0,
            indicator: 1,
            income_modifier: 0,
            power_modifier: 0,
            merchant: false,
        });
        page.modifiers.push(Modifier {
            tip: Tip::new(text("fee").unwrap(), GameText::empty()),
            icon: ModifierIcon::Texture(text("asset").unwrap()),
            enabled: true,
        });
        page.cores.reserve(11);
        page.claims.push(Tag(4));
        page.state_views.push(StateView::Investments);
        page.categories.push(Category { id: 3, label: text("market").unwrap(), items: vec![Investment { index: 4, made: false, price: text("10").unwrap() }] });
        page.slots.push(BuildingSlot { identity: 2, key: text("mill").unwrap(), manufactory: true, base_cost: 100 });
        page.shields.push(CoreShield { tag: Tag(4), kind: ShieldKind::Claim, active: true, tip: Tip::new(text("core").unwrap(), text("date").unwrap()) });
        page.cultures.push(CultureRow {
            token: 23,
            name: text("French").unwrap(),
            cost: text("15").unwrap(),
            acceptance: None,
            cost_tip: text("cost").unwrap(),
            origin_tip: text("origin").unwrap(),
        });
        page.grid_buildings.push(GridBuilding {
            toggle_key: text("temple").unwrap(),
            sprite_key: text("temple").unwrap(),
            gold_manufactory: false,
            cost: text("100").unwrap(),
            enabled: true,
            left_click: true,
            action: Some(Action::Build(1)),
            overlay: GridOverlay::None,
            tip: Tip::new(text("church").unwrap(), text("tax").unwrap()),
        });
        page.state_header.edict_icon = Some(ModifierIcon::Sprite(text("icon").unwrap()));
        page.state_header.supply_depots = Some(SupplyDepots { frame: 1, tip: Tip::new(text("depot").unwrap(), GameText::empty()) });
        page.state_provinces.push(StateProvinceRow {
            id: ProvinceId::new(1).unwrap(),
            name: text("Kent").unwrap(),
            owner: Tag(1),
            owner_name: text("England").unwrap(),
            owner_tip: text("ENG").unwrap(),
            has_actor_core: true,
            core_tip: text("core").unwrap(),
            in_trade_company: false,
            trade_company_tip: GameText::empty(),
            development_raw: 12000,
            development: text("12").unwrap(),
            development_tip: text("dev").unwrap(),
            religion_frame: 1,
            religion_name: text("Catholic").unwrap(),
            religion_tip: text("rel").unwrap(),
            culture: text("English").unwrap(),
            culture_tip: Tip::new(text("cul").unwrap(), GameText::empty()),
            unrest_raw: 0,
            unrest: text("0%").unwrap(),
            unrest_tip: Tip::new(text("unr").unwrap(), GameText::empty()),
            fort_level_raw: 0,
            fort_level: text("0").unwrap(),
            fort_tip: GameText::empty(),
            devastation_raw: 0,
            devastation: text("0%").unwrap(),
            devastation_tip: Tip::default(),
        });
        page.edicts.push(EdictRow {
            identity: 1,
            action: Action::Enact(Some(0)),
            caption: text("edict").unwrap(),
            effect: text("spread").unwrap(),
            icon: ModifierIcon::Sprite(text("gfx").unwrap()),
            tip: Tip::new(text("main").unwrap(), text("sub").unwrap()),
        });
        page.institutions.push(InstitutionRow {
            index: 0,
            sprite: text("inst").unwrap(),
            appeared: true,
            embraced: true,
            progress: 100,
            name: text("Feudal").unwrap(),
            status: text("Done").unwrap(),
            monthly_growth: Some(text("+1").unwrap()),
            name_tip: Tip::new(text("nt").unwrap(), GameText::empty()),
            progress_tip: Tip::new(text("pt").unwrap(), text("pd").unwrap()),
            growth_tip: Tip::default(),
        });
        let extra = page.grid_buildings.capacity() * size_of::<GridBuilding>()
            + page.grid_buildings[0].bytes()
            + page.state_header.bytes()
            + page.state_provinces.capacity() * size_of::<StateProvinceRow>()
            + page.state_provinces[0].bytes()
            + page.edicts.capacity() * size_of::<EdictRow>()
            + page.edicts[0].bytes()
            + page.institutions.capacity() * size_of::<InstitutionRow>()
            + page.institutions[0].bytes();
        let allocations = page.slots.capacity() * size_of::<BuildingSlot>()
            + 4
            + page.cultures.capacity() * size_of::<CultureRow>()
            + 8
            + 4
            + 6
            + page.shields.capacity() * size_of::<CoreShield>()
            + 8
            + page.state_views.capacity() * size_of::<StateView>()
            + page.categories.capacity() * size_of::<Category>()
            + page.categories[0].items.capacity() * size_of::<Investment>()
            + 8
            + page.modifiers.capacity() * size_of::<Modifier>()
            + page.explanations.capacity() * size_of::<(Field, Tip)>()
            + 7
            + 4
            + page.values.capacity() * size_of::<(Field, GameText)>()
            + page.choices.capacity() * size_of::<Choice>()
            + 6
            + page.rows.capacity() * size_of::<Row>()
            + page.countries.capacity() * size_of::<CountryRow>()
            + (page.cores.capacity() + page.claims.capacity()) * size_of::<Tag>()
            + extra;
        assert_eq!(Snapshot::Page(Box::new(page)).variable_bytes(), size_of::<Page>() + allocations + 4 + 3 + 5 + 5 + 2 + 2 + 5 + 3 + 5);
    }
    #[test]
    fn identical_order_text_cannot_retarget_a_different_siege_or_owner() {
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(2), Tag(3));
        let mut capture = |combat, owner| {
            page.combat = combat;
            page.owner = Tag(owner);
            page.choice(Action::Assault, b"", Some("order".into())).unwrap();
            page.choices.pop().unwrap().command.unwrap()
        };
        let press = capture(41, 2);
        assert_ne!(press, capture(42, 2));
        assert_ne!(press, capture(41, 3));
        assert_eq!(press, capture(41, 2));
    }
    #[test]
    fn newly_confirmed_province_actions_reject_unconfirmed_orders() {
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(1), Tag(1));
        let prompt = ConfirmPrompt::new(text("Title").unwrap(), text("Body").unwrap());
        for action in [
            Action::Core,
            Action::State,
            Action::Territory,
            Action::Concentrate,
            Action::Centralize,
            Action::Enact(Some(0)),
            Action::Enact(None),
            Action::Metropolitan,
            Action::Pasha(false),
            Action::HolyOrder(1),
            Action::Expand,
            Action::Reduce,
            Action::MoveCapital,
            Action::MovePort,
            Action::Seat(false),
            Action::StopCore(1),
            Action::StopConversion(1),
            Action::Missionary,
            Action::Build(1),
            Action::Exploit(0),
            Action::Raze,
            Action::Empire(false),
            Action::Sortie,
            Action::Frontier,
            Action::Company(false),
            Action::AbandonColony,
            Action::Invest(3),
            Action::Policy(1),
        ] {
            assert!(page.choice(action, b"tip", Some("order".into())).is_err(), "{action:?} must require ConfirmPrompt");
            page.offer(action, Tip::default(), Some("order".into()), Some(prompt.clone())).unwrap();
        }
    }
}
