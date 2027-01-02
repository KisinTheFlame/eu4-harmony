use super::*;
use crate::domain::{
    dialogs::hover::topbar::{describe, with_tooltip_aggregate},
    governance::cultures,
    CheckedCall,
};
use eu4_harmony_core_native::{
    containers,
    layout::NativeObject,
    objects::{list, EdictDefinition, Institution, ProvinceGeometry, PtrVec, RouteOptions, ValVec},
    points::GameFunction,
};
use std::ffi::CString;

pub(in crate::domain) const CORE_ARRAY: usize = 0x1c3a580;
static IS_STATE: CheckedCall<2> = CheckedCall::direct(0x1351bcc, "e8 ff 00 0a ff", "area statehood for maintenance");
static MAINTENANCE: CheckedCall<4> = CheckedCall::direct(0x1351be5, "e8 26 f9 09 ff", "state maintenance");
pub(in crate::domain) static CORE_ALL: CheckedCall<5> = CheckedCall::direct(0x1349eba, "e8 a1 a2 0a ff", "affordable state cores in native order");
pub(super) const AREA_IDS: usize = 0x88;
const LIST: usize = 0x10;
const EDICT_NUMBER: usize = 0x2d0;
static SHARED_WAR: CheckedCall<3> = CheckedCall::direct(0x1375c9a, "e8 01 ed ff fe", "War shared with the occupying subject");
static TOP_OVERLORD: CheckedCall<3> = CheckedCall::direct(0x1375cdd, "e8 1e 1f 06 ff", "Senior overlord of the occupying country");
static OCCUPATION: CheckedCall<4> = CheckedCall::direct(0x136d6e9, "e8 f2 e5 06 ff", "eligible occupation recipients");
pub(super) static MOTHBALL: CheckedCall<3> = CheckedCall::direct(0x137a2b7, "e8 e4 12 26 ff", "fort maintenance requirements");
pub(super) static ADD: CheckedCall<3> = CheckedCall::direct(0x137c295, "e8 f6 e4 03 ff", "add to trade company");
static REMOVE: CheckedCall<3> = CheckedCall::direct(0x137c33e, "e8 ed e4 03 ff", "remove from trade company");
static TARGETS: CheckedCall<3> = CheckedCall::direct(0x1375006, "e8 a5 fa 69 ff", "eligible province cultures");
static CONVERT: CheckedCall<3> = CheckedCall::direct(0x137b56c, "e8 cf 04 01 ff", "culture requirements");
static COST: CheckedCall<5> = CheckedCall::direct(0x136763e, "e8 1d d8 6a ff", "culture price");
const CULTURE_CHANGE_TIP: GameFunction<4> = GameFunction::at(0x9dd920);
static INSTITUTIONS: CheckedCall<0> = CheckedCall::direct(0x134b61d, "e8 ae a4 50 ff", "province institutions");
static EDICTS: CheckedCall<0> = CheckedCall::direct(0x13bce25, "e8 d6 db 6f ff", "state edicts");
static AVAILABLE: CheckedCall<2> = CheckedCall::direct(0x13bce48, "e8 23 b7 6f ff", "state edict availability");
pub(in crate::domain) static ENACT: CheckedCall<3> = CheckedCall::direct(0x13bc581, "e8 2a 06 70 ff", "state edict requirements");
pub(super) static FACTOR: CheckedCall<4> = CheckedCall::direct(0x1394385, "e8 66 9d 69 ff", "province governing cost factor");
pub(super) static GOVERN: CheckedCall<4> = CheckedCall::direct(0x133ee14, "e8 d7 f8 6e ff", "province governing cost");

const SPREAD_CONDITIONS: usize = 0x138;
static INSTITUTION_AMOUNT: CheckedCall<4> = CheckedCall::direct(0x134afa4, "e8 c7 2d 17 00", "Institution progress as a percentage");
static SPREAD: CheckedCall<7> = CheckedCall::direct(0x13845d8, "e8 63 01 4d ff", "institution spread and contributing factors");
static TITLE: CheckedCall<2> = CheckedCall::direct(0x1158520, "e8 db 66 36 00", "Title of a religious community");
static BENEFITS: CheckedCall<4> = CheckedCall::direct(0x115858a, "e8 21 74 69 ff", "Benefits from a religious community");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x115859a, "e8 41 34 f3 fe", "Description of a religious community");
const POWER_KEY: usize = 0x318;
const WORLD_AREAS: usize = 0x1c88;
const AREA_INDEX: usize = 0x10;
const AREA_STATE_STRIDE: usize = 0x98;
const AREA_STATES: usize = 0x18;
const DEPOTS: usize = 0x28;
const DEPOT_COUNT: usize = 0x34;
const DEPOT_STRIDE: usize = 0x28;
const DEPOT_OWNER: usize = 0x1c;
const FRIENDLY_DEPOT_TAGS: usize = 0x1b88;
const LOCAL_SPREAD_MOD: i32 = 0xd1;
const GLOBAL_SPREAD_MOD: i32 = 0xd2;
const TRUE_FAITH_SPREAD_MOD: i32 = 0x10f;
const FORT_LEVEL_MOD: i32 = 0x66;
const SUPPLY_DEPOT_TIP: GameFunction<2> = GameFunction::at(0xaee610);
const STATE_DEVASTATED: GameFunction<2> = GameFunction::at(0xabc470);
const STATE_PROSPERITY_ACTIVE: GameFunction<1> = GameFunction::at(0xabc610);
const HAS_CORE: GameFunction<2> = GameFunction::at(0x98840);
const IN_TRADE_COMPANY: GameFunction<2> = GameFunction::at(0xb3bda0);
const CULTURE_TIP: GameFunction<3> = GameFunction::at(0x9de250);
const UNREST_TIP: GameFunction<2> = GameFunction::at(0xa075a0);
const DEVASTATION_TIP: GameFunction<3> = GameFunction::at(0xa2bac0);
const TRUE_FAITH_SPREAD_APPLIES: GameFunction<1> = GameFunction::at(0xa1d770);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x3f1310, "4c 8b 95 88 00 00 00 48 8b 85 90 00 00 00", "governing cost area members").uses(&[AREA_IDS]),
        TITLE.point(),
        BENEFITS.point(),
        DESCRIPTION.point(),
        Point::keep(0x115884b, "48 8d 91 18 03 00 00", "Power spent on a religious community").uses(&[POWER_KEY]),
        IS_STATE.point(),
        MAINTENANCE.point(),
        CORE_ALL.point(),
        Point::keep(0x1349e8c, "48 8d 35 ed 06 8f 00", "state core candidates array").uses(&[CORE_ARRAY]),
        SHARED_WAR.point(),
        TOP_OVERLORD.point(),
        OCCUPATION.point(),
        MOTHBALL.point(),
        ADD.point(),
        REMOVE.point(),
        TARGETS.point(),
        CONVERT.point(),
        COST.point(),
        Point::keep(CULTURE_CHANGE_TIP, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Province culture change tooltip"),
        INSTITUTIONS.point(),
        SPREAD.point(),
        INSTITUTION_AMOUNT.point(),
        Point::keep(0x1384611, "48 81 c1 38 01 00 00", "conditions for local spread").uses(&[SPREAD_CONDITIONS]),
        EDICTS.point(),
        AVAILABLE.point(),
        ENACT.point(),
        FACTOR.point(),
        GOVERN.point(),
        Point::keep(0x13bce2a, "4c 8b 70 10", "edict list").uses(&[LIST]),
        Point::keep(0x2bd435, "44 8b 80 d0 02 00 00", "edict order number").uses(&[EDICT_NUMBER]),
        Point::keep(0x1346fb2, "48 8b 8a 88 1c 00 00 49 63 46 10 4c 69 c0 98 00 00 00 4c 03 41 18 4d 63 48 34", "Area supply depot count").uses(&[
            WORLD_AREAS,
            AREA_INDEX,
            AREA_STATE_STRIDE,
            AREA_STATES,
            DEPOT_COUNT,
        ]),
        Point::keep(0x1347018, "4d 8b 40 28", "Area supply depot entries").uses(&[DEPOTS]),
        Point::keep(0x1347029, "4c 8b 8a 88 1b 00 00", "Friendly supply depot tags").uses(&[FRIENDLY_DEPOT_TAGS]),
        Point::keep(0x1347038, "49 8b 50 1c", "Supply depot owner tag").uses(&[DEPOT_OWNER]),
        Point::keep(SUPPLY_DEPOT_TIP, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Area supply depot tooltip"),
        Point::keep(STATE_DEVASTATED, "48 89 5c 24 10 48 89 7c 24 20 55 48 8b ec 48 83 ec 60", "State devastation check"),
        Point::keep(STATE_PROSPERITY_ACTIVE, "48 89 5c 24 20 55 56 48 8b 41 10 45 32 c9 48 8b 51 1c", "State prosperity growth check"),
        Point::keep(HAS_CORE, "4c 8b 81 98 04 00 00 48 8b 81 90 04 00 00 49 3b c0", "Province core membership"),
        Point::keep(IN_TRADE_COMPANY, "48 89 5c 24 08 48 8b 59 28 45 33 c0 4c 8b 49 30", "Province trade company membership"),
        Point::keep(CULTURE_TIP, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41 55", "State row culture tooltip"),
        Point::keep(UNREST_TIP, "48 89 5c 24 20 48 89 54 24 10 55 56 57 41 54 41 55", "State row unrest tooltip"),
        Point::keep(DEVASTATION_TIP, "48 89 5c 24 20 55 56 57 41 54 41 55 41 56 41 57", "State row devastation tooltip"),
        Point::keep(TRUE_FAITH_SPREAD_APPLIES, "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", "True faith institution spread eligibility"),
    ]
}
pub(super) fn name(m: &Memory, key: &str) -> GResult<GameText> {
    let k = CString::new(key).map_err(|e| e.to_string())?;
    text(game_string::localized(m, k.as_ptr() as usize)?)
}
fn definitions<T: NativeObject>(m: &Memory, db: &CheckedCall<0>) -> GResult<Vec<Option<T>>> {
    let at = db.target().call(m, [])?;
    if at == 0 {
        return Ok(vec![]);
    }
    Ok(PtrVec::<T>::from_addr(at + LIST).unwrap().slots(m, 4096)?)
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    occupation(m, ctx, p, page)?;
    page.cores = p.cores().read(m, 32768)?;
    page.claims = p.claims().read(m, 32768)?;
    page.shields = cores::shields(m, ctx, p, page)?;
    recruitment(m, p, page)?;
    institutions(m, ctx, p, page)?;
    let actor = ctx.player;
    let id = page.province.get();
    let c = ctx.country.addr();
    if actor == page.owner {
        let member = p.hidden(m)? & Province::TRADE_COMPANY_BIT != 0;
        let (check, verb) = if member { (&REMOVE, "remove_from_trade_company") } else { (&ADD, "add_to_trade_company") };
        let (allowed, tip) = game_string::written(m, |out| check.target().call(m, [c, p.addr(), out]))?;
        let enabled = allowed as u8 != 0;
        let confirm = enabled.then(|| prompts::trade_company(m, ctx, p, page, member)).transpose()?;
        page.offer(
            Action::Company(member),
            Tip::from(text(tip)?),
            enabled.then(|| write(verb, Block::new().tag("country", actor.letters()).word("province", id))),
            confirm,
        )?;
        conversions(m, ctx, p, page)?;
    }
    if page.query.detail.has_buildings() {
        projects::capture(m, ctx, p, page)?;
        construction::buildings(m, ctx, p, page)?;
    }
    if page.query.detail.has_state() {
        state_members(m, ctx, p, page)?;
        state::capture(m, ctx, p, page)?;
        if page.state_views.contains(&StateView::HolyOrders) {
            if let Some(state) = p.state(m)? {
                holy_orders(m, ctx, p, state.addr(), page)?;
            }
        }
    }
    if page.query.detail.has_edicts() {
        edicts(m, p, page)?;
    }
    Ok(())
}
fn recruitment(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let siege = p.active_siege(m)? != 0;
    let core = page.cores.iter().any(|tag| tag.index() == page.owner.index());
    for (field, key, core_key) in [(Field::RecruitArmy, c"TIP_CONSTR_UNIT", c"ARMY_CORE_ONLY"), (Field::BuildNavy, c"TIP_CONSTR_NAVY", c"NAVY_CORE_ONLY")] {
        let mut delayed = Vec::new();
        if siege {
            delayed.extend(game_string::localized(m, c"CANT_BUILD_UNDER_SIEGE".as_ptr() as usize)?);
            delayed.push(b'\n');
        }
        if siege || !core {
            delayed.extend(game_string::localized(m, core_key.as_ptr() as usize)?);
        }
        page.explain_pair(field, game_string::localized(m, key.as_ptr() as usize)?, delayed)?;
    }
    let delayed = if siege { game_string::localized(m, c"CANT_BUILD_MERC_SIEGE".as_ptr() as usize)? } else { Vec::new() };
    page.explain_pair(Field::HireMercenaries, game_string::localized(m, c"TIP_CONSTR_MERC".as_ptr() as usize)?, delayed)
}
pub(super) fn province_name(page: &Page) -> &[u8] {
    page.values.iter().find(|(field, _)| *field == Field::Name).map_or(&[], |(_, name)| name.as_bytes())
}
pub(super) fn country_name(m: &Memory, tag: Tag) -> GResult<Vec<u8>> {
    use eu4_harmony_core_native::objects::campaign::functions::COUNTRY_NAME;
    let at = COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?;
    Ok(game_string::read(m, at)?)
}
fn conversions(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use crate::domain::governance::cultures;
    use eu4_harmony_core_native::{game_heap, objects::Culture};
    let (allowed, reasons) = game_string::written(m, |out| CONVERT.target().call(m, [ctx.country.addr(), p.addr(), out]))?;
    page.offer(Action::CultureOptions, actions::culture_tip(m, ctx, p, reasons)?, None, None)?;
    if allowed as u8 == 0 {
        return Ok(());
    }
    let mut targets = [0usize; 3];
    let at = targets.as_mut_ptr() as usize;
    let items = TARGETS.target().call(m, [p.addr(), ctx.player.0 as usize, at]).and_then(|_| containers::pointers(m, at, 4096));
    game_heap::free_vector(m, targets)?;
    let available = ctx.country.power_dip(m)?;
    for item in items? {
        let Some(culture) = Culture::from_addr(item) else { continue };
        if p.culture(m)? == Some(culture) {
            continue;
        }
        let token = culture.token(m)?;
        let Some(key) = crate::commands::type_name(m, token) else { continue };
        let mut kind = 0i32;
        let (raw, cost_tip) = game_string::written(m, |out| COST.target().call(m, [p.addr(), ctx.player.0 as usize, item, out, &raw mut kind as usize]))?;
        let (main, delayed) = with_tooltip_aggregate(m, |out| CULTURE_CHANGE_TIP.call(m, [p.addr(), ctx.player.0 as usize, item, out]).map(|_| ()))?;
        let cost = raw as i32;
        let action = Action::Convert(token);
        let label = game_string::read(m, item + cultures::culture::NAME)?;
        let origin_tip = match kind {
            1 => {
                let country = country_name(m, ctx.player)?;
                game_string::localized_with(m, c"PRIMARY_CULTURE_IN".as_ptr() as usize, &[(c"X", &country), (c"COUNTRY", &country)])?
            }
            2 | 3 => {
                let key = if kind == 2 { c"ORIGINAL_CULTURE_OF" } else { c"CULTURE_ADJACENT_TO" };
                let province = province_name(page);
                game_string::localized_with(m, key.as_ptr() as usize, &[(c"X", province), (c"PROVINCE", province)])?
            }
            _ => Vec::new(),
        };
        let written =
            (cost >= 0 && available >= cost).then(|| write("change_culture", Block::new().word("province", page.province.get()).word("culture", key)));
        let confirm = written.as_ref().map(|_| prompts::culture(m, ctx, p, page, &label, cost)).transpose()?;
        page.offer(action, Tip::new(text(main)?, text(delayed)?), written, confirm)?;
        page.cultures.push(CultureRow {
            token,
            name: text(match kind {
                1 => reads::colored(b'O', &label),
                2 => reads::colored(b'G', &label),
                3 => reads::colored(b'Y', &label),
                _ => label,
            })?,
            cost: text(cost.to_string())?,
            acceptance: reads::acceptance(m, ctx.country, culture)?,
            cost_tip: text(cost_tip)?,
            origin_tip: text(origin_tip)?,
        });
    }
    Ok(())
}
fn can_manage_holy_orders(m: &Memory, ctx: &Ctx, viewer: Tag, owner: Tag) -> GResult<bool> {
    use crate::domain::internal::denominations as orders;
    if owner.index() == viewer.index() {
        return Ok(true);
    }
    let Ok(owner_country) = crate::country(m, ctx, owner) else {
        return Ok(false);
    };
    let overlord = owner_country.overlord(m)?;
    if !overlord.valid() || overlord.index() != viewer.index() {
        return Ok(false);
    }
    Ok(orders::SUBJECT_BLOCKS_OVERLORD_ORDER.call(m, [owner_country.addr()])? as u8 == 0)
}

fn holy_orders(m: &Memory, ctx: &Ctx, p: Province, state: usize, page: &mut Page) -> GResult<()> {
    use crate::domain::internal::denominations as orders;
    let viewer = ctx.player;
    let can_manage = can_manage_holy_orders(m, ctx, viewer, page.owner)?;
    let current = m.ptr(state + orders::STATE_ORDER)?;
    let founder = Tag(m.u64(state + orders::STATE_ORDER_FOUNDER)?);
    let eval_tag = if current != 0 {
        founder
    } else if can_manage {
        viewer
    } else {
        page.owner
    };
    if !eval_tag.valid() {
        return Ok(());
    }
    page.holy_order_founder = if current != 0 && founder.valid() {
        let founder_name = country_name(m, founder)?;
        Some(text(game_string::localized_with(m, c"HOLY_ORDER_ESTABLISHED_BY".as_ptr() as usize, &[(c"COUNTRY", &founder_name)])?)?)
    } else {
        None
    };

    let selectable = current == 0 && can_manage;
    let (_, area_name) = if selectable { prompts::area_and_name(m, p)? } else { (0, Vec::new()) };
    let (allowed, reasons) =
        if selectable { game_string::written(m, |out| orders::MAY_ORDER_STATE.call(m, [state, viewer.0 as usize, out]))? } else { (0, Vec::new()) };
    let viewer_can_use_orders = if !selectable && can_manage {
        let db = orders::HOLY_ORDERS_DB.call(m, [])?;
        db != 0 && orders::COUNTRY_HAS_HOLY_ORDERS.call(m, [db, viewer.0 as usize])? as u8 != 0
    } else {
        false
    };
    let separator = game_string::read(m, m.at(crate::domain::internal::missionaries::PROGRESS_SEPARATOR))?;

    for (key, order) in orders::holy_orders(m)? {
        if order == 0 || !crate::conditions::holds(m, order + orders::ORDER_TRIGGER, eval_tag, 0)? {
            continue;
        }
        let identity = KEYS.hash_one(&key);
        let sprite = text(game_string::read(m, order + orders::ORDER_SPRITE)?)?;
        let mod_set = order + orders::ORDER_MODIFIERS;
        let (_, mod_summary) = game_string::written(m, |out| m.call(m.vslot(mod_set, orders::ORDER_MODIFIER_SUMMARY)?, &[mod_set, out, 0, 0, 0, 0x2d2d2d, 0]))?;
        let description = text(mod_summary)?;
        let label = name(m, &key)?;
        let main = game_string::with_string(m, label.as_bytes(), |s| game_string::written(m, |out| TITLE.target().call(m, [out, s])))?.1;
        let actor = viewer.0 as usize;

        if selectable {
            let action = Action::HolyOrder(identity);
            let (cost, modifiers) = game_string::written(m, |out| orders::ORDER_COST.call(m, [order, actor, out]))?;
            let (_, benefits) = game_string::written(m, |out| BENEFITS.target().call(m, [order, out, actor, 1]))?;
            let (_, mut delayed) = game_string::written(m, |out| DESCRIPTION.target().call(m, [order, out]))?;
            delayed.extend(&separator);
            delayed.extend(&separator);
            delayed.extend(modifiers);
            delayed.extend(&separator);
            delayed.extend(&benefits);
            let power = match m.u32(order + orders::ORDER_POWER)? {
                1 => ctx.country.power_dip(m)?,
                2 => ctx.country.power_mil(m)?,
                _ => ctx.country.power(m)?,
            };
            let refusal = if allowed as u8 == 0 {
                reasons.clone()
            } else if power < cost as i32 {
                let short = name(m, &format!("{}_short", game_string::key(m, order + POWER_KEY)?))?;
                game_string::localized_with(m, c"HOLY_ORDER_CANNOT_AFFORD".as_ptr() as usize, &[(c"TYPESHORT", short.as_bytes())])?
            } else {
                Vec::new()
            };
            if !refusal.is_empty() {
                delayed.extend(&separator);
                delayed.extend(&separator);
                delayed.extend(refusal);
            }
            let enabled = allowed as u8 != 0 && power >= cost as i32;
            let confirm = enabled.then(|| prompts::holy_order(m, order, label.as_bytes(), &area_name, &benefits)).transpose()?;
            page.offer(
                action,
                Tip::new(text(main)?, text(delayed)?),
                enabled.then(|| orders::holy_order_text(page.actor, page.province.get(), &key)),
                confirm,
            )?;
            page.holy_orders.push(HolyOrderRow {
                identity,
                sprite,
                description,
                icon_frame: if enabled { 1 } else { 4 },
                selectable: true,
                action: Some(action),
                icon_tip: None,
            });
        } else {
            let is_established = current == order;
            let (_, benefits) = game_string::written(m, |out| BENEFITS.target().call(m, [order, out, actor, usize::from(viewer_can_use_orders)]))?;
            let (_, mut delayed) = game_string::written(m, |out| DESCRIPTION.target().call(m, [order, out]))?;
            delayed.extend(&separator);
            delayed.extend(&separator);
            delayed.extend(&benefits);
            let icon_frame = if !is_established {
                if viewer_can_use_orders {
                    delayed.extend(&separator);
                    delayed.extend(&separator);
                    delayed.extend(game_string::localized(m, c"HOLY_ORDER_ALREADY_ESTABLISHED".as_ptr() as usize)?);
                }
                4
            } else {
                let active = orders::STATE_ORDER_ACTIVE.call(m, [state])? as u8 != 0;
                let (owns_all, not_owning) = game_string::written(m, |out| orders::STATE_ORDER_OWNS_ALL.call(m, [state, out]))?;
                if owns_all as u8 == 0 && !not_owning.is_empty() {
                    delayed.extend(&separator);
                    delayed.extend(&separator);
                    delayed.extend(not_owning);
                }
                if active && owns_all as u8 != 0 {
                    2
                } else {
                    3
                }
            };
            page.holy_orders.push(HolyOrderRow {
                identity,
                sprite,
                description,
                icon_frame,
                selectable: false,
                action: None,
                icon_tip: Some(Tip::new(text(main)?, text(delayed)?)),
            });
        }
    }
    Ok(())
}
fn edict_icon(m: &Memory, set: usize) -> GResult<ModifierIcon> {
    let path = crate::domain::governance::modifier_texture(m, set, 0)?;
    let path = if path.is_empty() { text("gfx/interface/ideas_EU4/unknown.dds")? } else { path };
    Ok(ModifierIcon::Texture(path))
}
fn governing(m: &Memory, p: Province, owner: Tag) -> GResult<i32> {
    let mut factor = 0i32;
    let mut cost = 0i32;
    let tag = &raw const owner.0 as usize;
    FACTOR.target().call(m, [p.addr(), &raw mut factor as usize, tag, 0])?;
    GOVERN.target().call(m, [p.addr(), &raw mut cost as usize, tag, &raw mut factor as usize])?;
    Ok(cost)
}
fn active_modifier_breakdown(m: &Memory, set: usize, mod_id: i32) -> GResult<Vec<u8>> {
    let scale = 1000i32;
    Ok(game_string::written(m, |out| crate::economy::FORMAT_MODIFIER_BREAKDOWN.call(m, [set, out, mod_id as usize, &raw const scale as usize, 0, 0]))?.1)
}

fn state_supply_depots(m: &Memory, ctx: &Ctx, area: usize) -> GResult<Option<SupplyDepots>> {
    if area == 0 || !overview::dlc(m, crate::domain::development::DRILLING)? {
        return Ok(None);
    }
    let world_areas = ctx.world.read_at::<usize>(m, WORLD_AREAS)?;
    if world_areas == 0 {
        return Ok(None);
    }
    let area_index = m.i32(area + AREA_INDEX)?;
    let area_states = m.ptr(world_areas + AREA_STATES)?;
    if area_index < 0 || area_states == 0 {
        return Ok(None);
    }
    let area_state = area_states + (area_index as usize) * AREA_STATE_STRIDE;
    let count = containers::bounded(m.i32(area_state + DEPOT_COUNT)?, 1024)?;
    if count == 0 {
        return Ok(None);
    }
    let depots = m.ptr(area_state + DEPOTS)?;
    let friendly_nodes = containers::chain(m, m.ptr(ctx.country.addr() + FRIENDLY_DEPOT_TAGS)?, list::NEXT, 1024)?;
    let mut friendly_tags = Vec::with_capacity(friendly_nodes.len());
    for node in friendly_nodes {
        friendly_tags.push(Tag(m.u64(node + list::ITEM)?).index());
    }
    let mut friendly = false;
    if depots != 0 {
        for i in 0..count {
            let depot_owner = Tag(m.u64(depots + i * DEPOT_STRIDE + DEPOT_OWNER)?).index();
            if friendly_tags.contains(&depot_owner) {
                friendly = true;
                break;
            }
        }
    }
    let (_, main) = game_string::written(m, |out| SUPPLY_DEPOT_TIP.call(m, [area_state + 0x10, out]))?;
    Ok(Some(SupplyDepots { frame: if friendly { 2 } else { 1 }, tip: text(main)?.into() }))
}

fn capture_state_header(m: &Memory, ctx: &Ctx, p: Province, area: usize, page: &mut Page) -> GResult<()> {
    let owner_country = crate::country(m, ctx, page.owner)?;
    let provinces = crate::province_array(m, ctx.world)?;
    let area_label = page.values.iter().find(|(f, _)| *f == Field::Area).map_or(&[][..], |(_, v)| v.as_bytes()).to_vec();
    let capital_area = provinces
        .get(owner_country.capital_id(m)? as usize)
        .map(|cap| cap.geometry(m))
        .transpose()?
        .flatten()
        .map(|cg| m.ptr(cg.addr() + reads::AREA))
        .transpose()?
        .unwrap_or(0);
    let state = p.state(m)?;
    let state_key = if state.is_none() {
        c"TERRITORY_OF"
    } else if capital_area == area {
        c"CAPITAL_STATE_OF"
    } else {
        c"STATE_OF"
    };
    page.put(Field::StateName, game_string::localized_with(m, state_key.as_ptr() as usize, &[(c"NAME", &area_label)])?)?;
    let owner_letters = page.owner.letters();
    let owner_end = owner_letters.iter().position(|&b| b == 0).unwrap_or(owner_letters.len());
    let owner_code = &owner_letters[..owner_end];
    page.put(Field::StateIncomeLabel, game_string::localized_with(m, c"STATE_INCOME_LABEL".as_ptr() as usize, &[(c"OWNER", owner_code)])?)?;
    let mut cap_label = game_string::localized(m, c"GOVERNING_CAPACITY".as_ptr() as usize)?;
    cap_label.push(b':');
    page.put(Field::GoverningCapacityLabel, cap_label)?;
    let mandate = overview::dlc(m, crate::domain::mechanics::ages::MANDATE_OF_HEAVEN)?;
    let show_edict_overlay = mandate && state.is_some();
    let show_edicts = show_edict_overlay && owner_country.native(m)? == 0;
    let mut edict_icon = None;
    let mut prosperity_frame = 1;
    if let Some(st) = state {
        if show_edict_overlay {
            let prosperity = st.prosperity(m)?;
            prosperity_frame = if prosperity >= 100_000 {
                4
            } else if STATE_DEVASTATED.call(m, [st.addr(), 0])? as u8 != 0 {
                3
            } else if prosperity > 0 && STATE_PROSPERITY_ACTIVE.call(m, [st.addr()])? as u8 != 0 {
                2
            } else {
                1
            };
        }
        if show_edicts {
            if let Some(def) = st.edict(m)?.map(|e| e.definition(m)).transpose()?.flatten() {
                let effect = describe(m, def.addr() + state::EDICT_EFFECT, Tag(RouteOptions::NO_TAG))?;
                page.put(Field::CurrentEdictEffect, effect)?;
                edict_icon = Some(self::edict_icon(m, def.addr() + state::EDICT_EFFECT)?);
            } else {
                page.put(Field::CurrentEdictEffect, [])?;
                edict_icon = Some(ModifierIcon::Sprite(text("GFX_no_edict")?));
            }
        }
    }
    page.state_header = StateHeader {
        show_edict_overlay,
        show_edicts,
        can_view_edicts: show_edicts && page.owner.index() == page.actor.index(),
        edict_icon,
        prosperity_frame,
        supply_depots: state_supply_depots(m, ctx, area)?,
    };
    Ok(())
}

fn state_province_row(m: &Memory, member: Province, id: ProvinceId, actor: Tag) -> GResult<Option<StateProvinceRow>> {
    let Some(geometry) = member.geometry(m)? else { return Ok(None) };
    let prov_name = game_string::read(m, geometry.addr() + ProvinceGeometry::NAME)?;
    let member_owner = member.owner(m)?;
    let owner_name = if member_owner.valid() { country_name(m, member_owner)? } else { Vec::new() };
    let owner_tip = if owner_name.is_empty() { Vec::new() } else { reads::colored(b'Y', &owner_name) };
    let has_actor_core = HAS_CORE.call(m, [member.addr(), actor.0 as usize])? as u8 != 0;
    let core_tip = if has_actor_core { game_string::localized_with(m, c"PROV_IS_OUR_CORE".as_ptr() as usize, &[(c"NAME", &prov_name)])? } else { Vec::new() };
    let tc_region = m.ptr(member.addr() + state::TRADE_COMPANY)?;
    let in_trade_company = tc_region != 0 && IN_TRADE_COMPANY.call(m, [tc_region, member.addr()])? as u8 != 0;
    let trade_company_tip = if tc_region != 0 && member_owner.valid() && controls::MEMBER.target().call(m, [tc_region, member_owner.0 as usize])? as u8 != 0 {
        let company_at = controls::COMPANY.target().call(m, [tc_region, member_owner.0 as usize])?;
        let tc_name = if company_at != 0 { game_string::read(m, company_at)? } else { Vec::new() };
        game_string::localized_with(m, c"PART_OF_TRADE_COMPANY".as_ptr() as usize, &[(c"PROV", &prov_name), (c"NAME", &tc_name)])?
    } else {
        Vec::new()
    };
    let d = super::super::development(m, member)?;
    let development_raw = d.tax.saturating_add(d.production).saturating_add(d.manpower);
    let development_tip = [
        game_string::localized(m, c"LEDGER_BASE_TAX".as_ptr() as usize)?.as_slice(),
        b": \xa7Y",
        &economics::decimal(m, d.tax, 0)?,
        b"\xa7!\xa4 \n",
        &game_string::localized(m, c"LEDGER_PRODUCTION".as_ptr() as usize)?,
        b": \xa7Y",
        &economics::decimal(m, d.production, 0)?,
        b"\xa7!\xa3icon_production_in_text \n",
        &game_string::localized(m, c"LEDGER_MANPOWER".as_ptr() as usize)?,
        b": \xa7Y",
        &economics::decimal(m, d.manpower, 0)?,
        b"\xa7!\xa3icon_manpower_in_text \n",
    ]
    .concat();
    let rel = member.religion(m)?;
    let religion_frame = rel.map(|r| r.icon(m)).transpose()?.unwrap_or(0);
    let religion_name = rel.map(|r| r.name().read(m)).transpose()?.unwrap_or_default();
    let religion_tip = if religion_name.is_empty() { Vec::new() } else { reads::colored(b'Y', &religion_name) };
    let culture = member.culture(m)?.map(|c| game_string::read(m, c.addr() + cultures::culture::NAME)).transpose()?.unwrap_or_default();
    let culture_tip = tooltip(m, |out| CULTURE_TIP.call(m, [member.addr(), actor.0 as usize, out]))?;
    let hidden = member.fogged(m)? & Province::FOGGED_BIT != 0 && member.hidden(m)? & Province::HIDDEN_BIT != 0;
    let (unrest_raw, unrest_bytes) = if hidden {
        (i32::MIN, b"\xa7Y---\xa7!".to_vec())
    } else {
        let raw = reads::unrest(m, member)?;
        (raw, game_string::written(m, |out| reads::PERCENT.target().call(m, [out, &raw const raw as usize, 0, 0]))?.1)
    };
    let (_, unrest_why) = game_string::written(m, |out| UNREST_TIP.call(m, [member.addr(), out]))?;
    let fort_level_raw = member.fort_level(m)?;
    let fort_tip = active_modifier_breakdown(m, member.modifiers().addr(), FORT_LEVEL_MOD)?;
    let devastation_raw = member.devastation(m)?;
    let (_, devastation_bytes) = game_string::written(m, |out| reads::PERCENT.target().call(m, [out, &raw const devastation_raw as usize, 0, 0]))?;
    let mut scratch = 0u64;
    let devastation_tip = tooltip(m, |out| DEVASTATION_TIP.call(m, [member.addr(), &raw mut scratch as usize, out]))?;
    Ok(Some(StateProvinceRow {
        id,
        name: text(prov_name)?,
        owner: member_owner,
        owner_name: text(owner_name)?,
        owner_tip: text(owner_tip)?,
        has_actor_core,
        core_tip: text(core_tip)?,
        in_trade_company,
        trade_company_tip: text(trade_company_tip)?,
        development_raw,
        development: text((development_raw / 1000).to_string())?,
        development_tip: text(development_tip)?,
        religion_frame,
        religion_name: text(religion_name)?,
        religion_tip: text(religion_tip)?,
        culture: text(culture)?,
        culture_tip,
        unrest_raw,
        unrest: text(unrest_bytes)?,
        unrest_tip: text(unrest_why)?.into(),
        fort_level_raw,
        fort_level: text(fort_level_raw.to_string())?,
        fort_tip: text(fort_tip)?,
        devastation_raw,
        devastation: text(devastation_bytes)?,
        devastation_tip,
    }))
}

fn state_members(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let Some(g) = p.geometry(m)? else { return Ok(()) };
    let area = m.ptr(g.addr() + reads::AREA)?;
    if area == 0 || !page.owner.valid() {
        return Ok(());
    }
    capture_state_header(m, ctx, p, area, page)?;
    let mut total = 0i64;
    let mut annual = 0i64;
    let mut income = state::income_header(m, page)?;
    let provinces = crate::province_array(m, ctx.world)?;
    let members = ValVec::<i32>::from_addr(area + AREA_IDS).unwrap().read(m, 4096)?;
    if page.actor == page.owner && !members.is_empty() && members.iter().all(|&id| id > 0 && provinces.get(id as usize).is_some()) {
        state_cores(m, ctx, page, area, &members)?;
    }
    for id in members {
        let Some(member) = provinces.get(id as usize) else { continue };
        if member.owner(m)? == page.owner {
            total += i64::from(governing(m, member, page.owner)?);
            annual += reads::annual_income(m, member)?;
            state::income_line(m, member, &mut income)?;
        }
        if super::super::visibility(m, member, Some(page.actor))? != super::super::ProvinceVisibility::TerraIncognita {
            if let Some(pid) = ProvinceId::new(id as u32) {
                if let Some(row) = state_province_row(m, member, pid, page.actor)? {
                    page.rows.push(Row {
                        identity: id as u64,
                        name: row.name.clone(),
                        amount: row.development.clone(),
                        effect: GameText::empty(),
                        progress: 0,
                        choice: None,
                    });
                    page.state_provinces.push(row);
                }
            }
        }
    }
    let mut maintenance = 0i32;
    income.push(b'\n');
    income.extend(game_string::localized(m, c"STATE_INCOME_DEDUCTIONS".as_ptr() as usize)?);
    income.push(b'\n');
    let mut expenses = game_string::localized(m, c"CV_EXPENSES".as_ptr() as usize)?;
    expenses.push(b'\n');
    if let Ok(country) = crate::country(m, ctx, page.owner) {
        if IS_STATE.target().call(m, [country.addr(), area])? as u8 != 0 {
            let (_, lines) = game_string::written(m, |out| MAINTENANCE.target().call(m, [country.addr(), &raw mut maintenance as usize, area, out]))?;
            income.extend(lines);
        }
    }
    page.put(Field::Maintenance, reads::decimal(maintenance, 2))?;
    page.explain_pair(Field::StateIncome, income, expenses)?;
    let monthly_gross = ((annual * 1000) / 12000) as i32;
    let net_income = monthly_gross.wrapping_sub(maintenance);
    page.put(Field::StateIncome, [reads::decimal(net_income, 2).as_bytes(), b"\xa4"].concat())?;
    page.put(Field::StateCost, reads::decimal(total as i32, 2))
}
// The game appends at most one candidate per area member. Reserve the entire
// input length so the game never needs to resize the borrowed storage.
#[repr(C)]
pub(in crate::domain) struct CoreCandidates {
    pub(in crate::domain) table: usize,
    pub(in crate::domain) data: *mut usize,
    pub(in crate::domain) capacity: i32,
    pub(in crate::domain) count: i32,
}
fn state_cores(m: &Memory, ctx: &Ctx, page: &mut Page, area: usize, members: &[i32]) -> GResult<()> {
    let mut storage = vec![0usize; members.len()];
    let mut candidates = CoreCandidates { table: m.at(CORE_ARRAY), data: storage.as_mut_ptr(), capacity: members.len() as i32, count: 0 };
    let mut total = 0i32;
    let mut eligible = 0i32;
    CORE_ALL.target().call(m, [ctx.country.addr(), area, &raw mut candidates as usize, &raw mut total as usize, &raw mut eligible as usize])?;
    let count = containers::bounded(candidates.count, members.len())?;
    let provinces = crate::province_array(m, ctx.world)?;
    if candidates.data != storage.as_mut_ptr() || eligible < candidates.count {
        return Err("invalid state core candidates".to_string().into());
    }
    page.put(Field::CoreCost, format!("{count}/{eligible}  {total} ADM"))?;
    if count > 0 {
        let area_name = game_string::read(m, area + 0x68)?;
        page.state_cores_confirm = Some(prompts::core_all_state(m, &area_name, &raw const candidates as usize, count as i32, eligible, total)?);
    }
    let mut area_ids = members.iter().copied().collect::<std::collections::HashSet<_>>();
    for &address in &storage[..count] {
        let Some(id) = Query::selected(View::Province, address)
            .and_then(|q| q.slot(provinces.first, provinces.count, Province::SIZE))
            .filter(|&index| area_ids.remove(&(index as i32)))
            .and_then(|index| ProvinceId::new(index as u32))
        else {
            return Err("state core candidate outside selected area".to_string().into());
        };
        page.choice(Action::StateCore(id), b"", Some(actions::spend(page.actor, id, 17, 0)))?;
    }
    Ok(())
}
fn growth_modifier(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let owner = crate::country(m, ctx, page.owner)?;
    let prov_mods = p.modifiers().addr();
    let country_mods = crate::modifiers::values(m, owner.addr())?;
    let same_faith = owner.state_religion(m)? == p.religion(m)? && TRUE_FAITH_SPREAD_APPLIES.call(m, [p.addr()])? as u8 != 0;
    let total = crate::modifiers::value(m, prov_mods, LOCAL_SPREAD_MOD)?
        .wrapping_add(crate::modifiers::value(m, country_mods, GLOBAL_SPREAD_MOD)?)
        .wrapping_add(if same_faith { crate::modifiers::value(m, country_mods, TRUE_FAITH_SPREAD_MOD)? } else { 0 });
    let (_, formatted) = game_string::written(m, |out| crate::domain::foreign::PERCENTAGE.call(m, [out, &raw const total as usize, 1, 1, 1]))?;
    let mut label = game_string::localized(m, c"PW_GROWTH".as_ptr() as usize)?;
    label.push(b' ');
    label.extend(formatted);
    page.put(Field::GrowthModifier, label)?;
    let mut breakdown = active_modifier_breakdown(m, prov_mods, LOCAL_SPREAD_MOD)?;
    breakdown.extend(active_modifier_breakdown(m, country_mods, GLOBAL_SPREAD_MOD)?);
    if same_faith {
        breakdown.extend(active_modifier_breakdown(m, country_mods, TRUE_FAITH_SPREAD_MOD)?);
    }
    let tip = if breakdown.is_empty() {
        game_string::localized(m, c"NO_MODIFIER_ON_INSTIGROW".as_ptr() as usize)?
    } else {
        let mut head = game_string::localized(m, c"INSTRI_GROWS_BY_LOCAL".as_ptr() as usize)?;
        head.extend(breakdown);
        head
    };
    page.explain(Field::GrowthModifier, tip)
}

fn institutions(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use crate::{conditions::Scope, domain::development::institutions as national};
    if page.query.detail.has_institutions() && page.owner.valid() {
        growth_modifier(m, ctx, p, page)?;
    }
    let owner = page.owner.valid().then(|| crate::country(m, ctx, page.owner)).transpose()?;
    let mut main = game_string::localized(m, c"OPEN_CLOSE_INSTITUTIONS".as_ptr() as usize)?;
    main.push(b'\n');
    let mut growing = Vec::new();
    let mut present = Vec::new();
    let mut scope = Scope::new(m, Tag(RouteOptions::NO_TAG), page.province.get())?;
    let appeared = ctx.world.institutions().read(m, 4096)?;
    let progress = p.institutions().read(m, 4096)?;
    for it in definitions::<Institution>(m, &INSTITUTIONS)?.into_iter().flatten() {
        let i = it.index(m)? as usize;
        let is_appeared = appeared.get(i).copied().unwrap_or(0) != 0;
        let raw = progress.get(i).copied().unwrap_or(0);
        let key = it.key().key(m)?;
        let raw_label = name(m, &key)?;
        let conditions = it.addr() + SPREAD_CONDITIONS;
        let possible = is_appeared && raw < 100_000 && scope.holds(conditions)?;
        let mut yearly = 0i32;
        if is_appeared {
            if raw >= 100_000 {
                if present.is_empty() {
                    present.extend(game_string::localized(m, c"HEADER_PRESENT_INSTITUTIONS".as_ptr() as usize)?);
                    present.push(b'\n');
                }
                present.extend(raw_label.as_bytes());
                present.push(b'\n');
            } else if possible {
                if growing.is_empty() {
                    growing.extend(game_string::localized(m, c"HEADER_GROWING_INSTITUTIONS".as_ptr() as usize)?);
                    growing.push(b'\n');
                }
                SPREAD.target().call(m, [it.addr(), &raw mut yearly as usize, scope.address(), 0, p.addr(), 0, 1])?;
                let monthly = yearly / 12;
                let speed = game_string::written(m, |out| crate::domain::mechanics::SIGNED_BALANCE.call(m, [out, &raw const monthly as usize, 1, 1, 0]))?.1;
                growing.extend(game_string::localized_with(
                    m,
                    c"GROWING_INSTITUTION".as_ptr() as usize,
                    &[(c"NAME", raw_label.as_bytes()), (c"VAL", &institution_amount(m, raw)?), (c"PER_MONTH", &speed)],
                )?);
                growing.push(b'\n');
            }
        }
        if !page.query.detail.has_institutions() {
            continue;
        }
        let prog = (raw / 1000).clamp(0, 100) as u8;
        let embraced = match owner {
            Some(c) => c.embraced().get(m, i, national::MOST)?.unwrap_or_default() != 0,
            None => false,
        };
        let display_name = if !is_appeared {
            text(reads::colored(b'g', raw_label.as_bytes()))?
        } else if !embraced {
            text(reads::colored(b'Y', raw_label.as_bytes()))?
        } else {
            raw_label.clone()
        };
        let status = if !is_appeared {
            name(m, "NOT_CREATED")?
        } else if embraced {
            name(m, "EMBRACED")?
        } else if prog < 100 {
            GameText::empty()
        } else {
            name(m, "PRESENT")?
        };
        let amount = institution_amount(m, raw)?;
        let mut rate = 0i32;
        SPREAD.target().call(m, [it.addr(), &raw mut rate as usize, scope.address(), 0, p.addr(), 0, 1])?;
        let (monthly_growth, growth_tip) = if !is_appeared || prog == 100 {
            (None, Tip::default())
        } else {
            let mut monthly = ((i64::from(rate) * 1000) / 12000) as i32;
            if monthly.abs() < 10 {
                monthly = 0;
            }
            let num = reads::decimal(monthly.abs(), 2);
            let per_month = game_string::localized_with(m, c"X_PER_MONTH".as_ptr() as usize, &[(c"VAL", num.as_bytes()), (c"X", num.as_bytes())])?;
            let formatted = if monthly == 0 {
                reads::colored(b'W', &per_month)
            } else if monthly < 0 {
                reads::colored(b'R', &[b"-".as_slice(), &per_month].concat())
            } else {
                reads::colored(b'G', &[b"+".as_slice(), &per_month].concat())
            };
            let tip = if scope.holds(conditions)? {
                let (_, why) =
                    game_string::written(m, |out| SPREAD.target().call(m, [it.addr(), &raw mut yearly as usize, scope.address(), out, p.addr(), 1, 1]))?;
                let speed_monthly = ((i64::from(yearly) * 1000) / 12000) as i32;
                let speed = institution_amount(m, speed_monthly)?;
                let mut body = game_string::localized_with(m, c"MBRACE_INSTITUTI".as_ptr() as usize, &[(c"SPEED", &speed)])?;
                body.push(b'\n');
                body.extend(why);
                Tip::new(text(body)?, name(m, "INSTITUTION_SPREAD_HELP")?)
            } else {
                let mut body = vec![b'\n'];
                body.extend(game_string::localized_with(m, c"MBRACE_INSTITUTI_NOT_POSS".as_ptr() as usize, &[(c"WHY", &scope.formatted_lines(conditions)?)])?);
                text(body)?.into()
            };
            (Some(text(formatted)?), tip)
        };
        let (name_tip, progress_tip) =
            institution_tips(m, ctx, page, InstitutionEntry { it, raw_label: raw_label.as_bytes(), is_appeared, embraced, amount: &amount, raw, rate })?;
        page.institutions.push(InstitutionRow {
            index: i as u32,
            sprite: text(format!("GFX_icon_institution_{key}"))?,
            appeared: is_appeared,
            embraced,
            progress: prog,
            name: display_name,
            status,
            monthly_growth,
            name_tip,
            progress_tip,
            growth_tip,
        });
    }
    if !growing.is_empty() {
        growing.push(b'\n');
    }
    growing.extend(present);
    page.explain_pair(Field::Institutions, main, growing)
}

fn institution_amount(m: &Memory, amount: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| INSTITUTION_AMOUNT.target().call(m, [out, &raw const amount as usize, 2, 1]))?.1)
}

struct InstitutionEntry<'a> {
    it: Institution,
    raw_label: &'a [u8],
    is_appeared: bool,
    embraced: bool,
    amount: &'a [u8],
    raw: i32,
    rate: i32,
}

fn institution_tips(m: &Memory, ctx: &Ctx, page: &Page, entry: InstitutionEntry<'_>) -> GResult<(Tip, Tip)> {
    use crate::domain::development::institutions as national;
    let InstitutionEntry { it, raw_label, is_appeared, embraced, amount, raw, rate } = entry;
    let mut name_body = reads::colored(b'Y', raw_label);
    name_body.push(b'\n');
    if is_appeared {
        let gains = describe(m, it.addr() + national::BONUS, Tag(RouteOptions::NO_TAG))?;
        name_body.extend(game_string::localized_with(m, c"INSTI_PROVIDES".as_ptr() as usize, &[(c"BONUS", &gains)])?);
    } else {
        name_body.extend(game_string::localized(m, c"INSTI_NOT_YET".as_ptr() as usize)?);
    }
    let mut progress = vec![b'\n'];
    progress.extend(if raw >= 100_000 {
        game_string::localized_with(m, c"EMBRACE_DONE".as_ptr() as usize, &[(c"PROVINCE_NAME", province_name(page))])?
    } else if rate > 0 {
        let remaining = (100_000 - i64::from(raw)) * 1000 / i64::from(rate);
        let year = i64::from(eu4_harmony_remote::Date(ctx.date).ymd().0) + (remaining + 999) / 1000;
        game_string::localized_with(m, c"EMBRACE_DONE_WHEN".as_ptr() as usize, &[(c"PROGRESS", amount), (c"YEAR", year.to_string().as_bytes())])?
    } else {
        game_string::localized_with(m, c"EMBRACE_STALLED_AT".as_ptr() as usize, &[(c"PROGRESS", amount)])?
    });
    let mut delayed = Vec::new();
    if embraced && page.owner.valid() {
        let owner = crate::country(m, ctx, page.owner)?;
        let mut share = 0i32;
        national::SHARE.call(m, [owner.addr(), &raw mut share as usize, it.addr(), 0])?;
        let key = if share < 1000 { c"PROV_VIEW_EMBRACED_INSTITUTION" } else { c"PROV_VIEW_EMBRACED_INSTITUTION_2" };
        delayed = game_string::localized_with(
            m,
            key.as_ptr() as usize,
            &[(c"WHO", &country_name(m, page.owner)?), (c"NAME", raw_label), (c"ADJ", &state::adjective(m, page.owner)?)],
        )?;
    }
    Ok((text(name_body)?.into(), Tip::new(text(progress)?, text(delayed)?)))
}
pub(super) fn building_order(action: Action, actor: Tag, id: u32) -> Option<String> {
    let tag = actor.letters();
    Some(match action {
        Action::Build(n) => write("constructbuilding", Block::new().word("building", n).word("province", id).tag("builder", tag)),
        Action::Destroy(n) => write("destroybuilding", Block::new().word("building", n).tag("country", tag).word("province", id)),
        Action::Cancel(n, _) => write("cancel_building", Block::new().tag("country", tag).word("province", id).word("building", n)),
        _ => return None,
    })
}
fn edicts(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    if page.owner != page.actor {
        return Ok(());
    }
    let Some(state) = p.state(m)? else { return Ok(()) };
    let area_label = page.values.iter().find(|(f, _)| *f == Field::Area).map_or(&[][..], |(_, v)| v.as_bytes()).to_vec();
    let state_of = if area_label.is_empty() { Vec::new() } else { game_string::localized_with(m, c"STATE_OF".as_ptr() as usize, &[(c"NAME", &area_label)])? };
    let title = game_string::localized_with(m, c"SELECT_EDICT_FOR_PROVINCE".as_ptr() as usize, &[(c"PROVINCE", &state_of)])?;
    page.put(Field::EdictsTitle, title)?;
    for edict in definitions::<EdictDefinition>(m, &EDICTS)?.into_iter().flatten() {
        if AVAILABLE.target().call(m, [edict.addr(), state.addr()])? as u8 == 0 {
            continue;
        }
        let number = m.u32(edict.addr() + EDICT_NUMBER)?;
        let (allowed, tip) = game_string::written(m, |out| ENACT.target().call(m, [state.addr(), edict.addr(), out]))?;
        let action = Action::Enact(Some(number));
        let body = Block::new().tag("country", page.actor.letters()).word("province", page.province.get()).word("which", number);
        let enabled = allowed as u8 != 0;
        let confirm = enabled.then(|| prompts::edict(m, &area_label, Some(edict))).transpose()?;
        page.offer(action, Tip::from(text(tip)?), enabled.then(|| write("enact_edict", body)), confirm)?;
        let caption = name(m, &edict.key().key(m)?)?;
        let raw_effect = describe(m, edict.addr() + state::EDICT_EFFECT, Tag(RouteOptions::NO_TAG))?;
        let trimmed = raw_effect.trim_ascii();
        let icon = edict_icon(m, edict.addr() + state::EDICT_EFFECT)?;
        let item_tip = Tip::new(text(reads::colored(b'Y', caption.as_bytes()))?, text(&raw_effect)?);
        page.edicts.push(EdictRow { identity: u64::from(number) + 1, action, caption, effect: text(trimmed)?, icon, tip: item_tip });
    }
    let (allowed, tip) = game_string::written(m, |out| ENACT.target().call(m, [state.addr(), 0, out]))?;
    let clear = Action::Enact(None);
    let body = Block::new().tag("country", page.actor.letters()).word("province", page.province.get());
    let enabled = allowed as u8 != 0;
    let confirm = enabled.then(|| prompts::edict(m, &area_label, None)).transpose()?;
    page.offer(clear, Tip::from(text(tip)?), enabled.then(|| write("enact_edict", body)), confirm)?;
    let no_edict_tip = reads::colored(b'Y', &game_string::localized(m, c"NO_EDICT_PLAIN".as_ptr() as usize)?);
    page.edicts.push(EdictRow {
        identity: 0,
        action: clear,
        caption: name(m, "NO_EDICT")?,
        effect: GameText::empty(),
        icon: ModifierIcon::Sprite(text("GFX_no_edict")?),
        tip: text(no_edict_tip)?.into(),
    });
    Ok(())
}
fn occupation(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use eu4_harmony_core_native::{game_heap, objects::list};
    if page.controller == page.owner {
        return Ok(());
    }
    if page.controller != ctx.player {
        if !page.controller.normal() {
            return Ok(());
        }
        let controller = crate::country(m, ctx, page.controller)?;
        if controller.overlord(m)? != ctx.player {
            let mut senior = 0u64;
            TOP_OVERLORD.target().call(m, [controller.addr(), &raw mut senior as usize, 1])?;
            if Tag(senior) != ctx.player {
                return Ok(());
            }
        }
        if SHARED_WAR.target().call(m, [ctx.country.addr(), page.controller.0 as usize, page.owner.0 as usize])? as u8 == 0 {
            return Ok(());
        }
    }
    let mut allies = [0u64; list::SIZE / 8];
    let at = allies.as_mut_ptr() as usize;
    let checked = game_string::written(m, |out| OCCUPATION.target().call(m, [ctx.country.addr(), p.addr(), at, out]));
    // The native list owns its nodes even when the explanation was rejected.
    let first = m.ptr(at + list::HEAD)?;
    let nodes = containers::chain(m, first, list::NEXT, 1000)?;
    let tags = nodes.iter().map(|&n| m.u64(n + list::ITEM).map(Tag)).collect::<eu4_harmony_core_base::Result<Vec<_>>>();
    for node in nodes {
        game_heap::delete(m, node, list::NODE_SIZE)?
    }
    let (may, tip) = checked?;
    let tip = if may as u8 != 0 { [b"\n".as_slice(), &game_string::localized(m, c"TRANSFER_OCCUPATION_SHIELD_DESC".as_ptr() as usize)?].concat() } else { tip };
    page.choice(Action::Occupation, tip, None)?;
    page.put(Field::TransferTitle, game_string::localized(m, c"TRANSFER_OCCUPATION_TITLE".as_ptr() as usize)?)?;
    if may as u8 == 0 {
        return Ok(());
    }
    let mut recipients = Vec::new();
    for tag in tags? {
        if !tag.valid() || !tag.normal() || tag == ctx.player {
            continue;
        }
        recipients.push((country_name(m, tag)?, tag))
    }
    recipients.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1 .0.cmp(&b.1 .0)));
    for (name, tag) in recipients {
        let order = write(
            "transfer_controller_command",
            Block::new().tag("country", tag.letters()).word("province", page.province.get()).tag("commander", ctx.player.letters()),
        );
        page.choice(Action::HandOver(tag), name, Some(order))?
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn construction_operations_use_their_native_field_order() {
        let actor = Tag(u32::from_le_bytes(*b"CAS\0") as u64);
        assert_eq!(building_order(Action::Build(12), actor, 217).unwrap(), r#"constructbuilding={ building=12 province=217 builder="CAS" }"#);
        assert_eq!(building_order(Action::Cancel(12, 91), actor, 217).unwrap(), r#"cancel_building={ country="CAS" province=217 building=12 }"#);
        assert_eq!(building_order(Action::Destroy(12), actor, 217).unwrap(), r#"destroybuilding={ building=12 country="CAS" province=217 }"#);
        assert_eq!(building_order(Action::Core, actor, 217), None);
    }
}
