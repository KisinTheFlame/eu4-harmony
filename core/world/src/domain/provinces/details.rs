use super::*;
use crate::domain::{dialogs::hover::topbar::with_tooltip_aggregate, CheckedCall};
use eu4_harmony_core_native::{
    containers,
    layout::NativeObject,
    objects::{Building, EdictDefinition, GreatProject, Institution, ProvinceGeometry, PtrVec, ValVec},
    points::GameFunction,
};
use std::ffi::CString;

const CORE_ARRAY: usize = 0x1c3a580;
static IS_STATE: CheckedCall<2> = CheckedCall::direct(0x1351bcc, "e8 ff 00 0a ff", "area statehood for maintenance");
static MAINTENANCE: CheckedCall<4> = CheckedCall::direct(0x1351be5, "e8 26 f9 09 ff", "state maintenance");
static CORE_ALL: CheckedCall<5> = CheckedCall::direct(0x1349eba, "e8 a1 a2 0a ff", "affordable state cores in native order");
const AREA_IDS: usize = 0x88;
const LIST: usize = 0x10;
const EDICT_NUMBER: usize = 0x2d0;
const UPGRADE: usize = 0x60;
const MOVE_TO_CAPITAL: usize = 0x98;
const CAN_DESTROY: GameFunction<3> = GameFunction::at(0x32b460);
static OCCUPATION: CheckedCall<4> = CheckedCall::direct(0x136d6e9, "e8 f2 e5 06 ff", "eligible occupation recipients");
static MOTHBALL: CheckedCall<3> = CheckedCall::direct(0x137a2b7, "e8 e4 12 26 ff", "fort maintenance requirements");
static ADD: CheckedCall<3> = CheckedCall::direct(0x137c295, "e8 f6 e4 03 ff", "add to trade company");
static REMOVE: CheckedCall<3> = CheckedCall::direct(0x137c33e, "e8 ed e4 03 ff", "remove from trade company");
static TARGETS: CheckedCall<3> = CheckedCall::direct(0x1375006, "e8 a5 fa 69 ff", "eligible province cultures");
static CONVERT: CheckedCall<3> = CheckedCall::direct(0x137b56c, "e8 cf 04 01 ff", "culture requirements");
static COST: CheckedCall<5> = CheckedCall::direct(0x136763e, "e8 1d d8 6a ff", "culture price");
const CULTURE_CHANGE_TIP: GameFunction<4> = GameFunction::at(0x9dd920);
static INSTITUTIONS: CheckedCall<0> = CheckedCall::direct(0x134b61d, "e8 ae a4 50 ff", "province institutions");
static MANUFACTORY: CheckedCall<2> = CheckedCall::direct(0x1328726, "e8 e5 52 ec fe", "manufactory for the selected province trade good");
static BUILDINGS: CheckedCall<0> = CheckedCall::direct(0x1388fba, "e8 d1 c3 e5 fe", "province buildings");
static CAN_BUILD: CheckedCall<7> = CheckedCall::direct(0x1389084, "e8 27 1c fa fe", "province building requirements");
static PRICE: CheckedCall<4> = CheckedCall::direct(0x138909b, "e8 80 13 fa fe", "province building price");
static EDICTS: CheckedCall<0> = CheckedCall::direct(0x13bce25, "e8 d6 db 6f ff", "state edicts");
static AVAILABLE: CheckedCall<2> = CheckedCall::direct(0x13bce48, "e8 23 b7 6f ff", "state edict availability");
pub(in crate::domain) static ENACT: CheckedCall<3> = CheckedCall::direct(0x13bc581, "e8 2a 06 70 ff", "state edict requirements");
static FACTOR: CheckedCall<4> = CheckedCall::direct(0x1394385, "e8 66 9d 69 ff", "province governing cost factor");
static GOVERN: CheckedCall<4> = CheckedCall::direct(0x133ee14, "e8 d7 f8 6e ff", "province governing cost");

const SPREAD_CONDITIONS: usize = 0x138;
static SPREAD: CheckedCall<7> = CheckedCall::direct(0x13845d8, "e8 63 01 4d ff", "institution spread and contributing factors");
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x3f1310, "4c 8b 95 88 00 00 00 48 8b 85 90 00 00 00", "governing cost area members").uses(&[AREA_IDS]),
        IS_STATE.point(),
        MAINTENANCE.point(),
        CORE_ALL.point(),
        Point::keep(0x1349e8c, "48 8d 35 ed 06 8f 00", "state core candidates array").uses(&[CORE_ARRAY]),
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
        Point::keep(0x1384611, "48 81 c1 38 01 00 00", "conditions for local spread").uses(&[SPREAD_CONDITIONS]),
        MANUFACTORY.point(),
        BUILDINGS.point(),
        CAN_BUILD.point(),
        PRICE.point(),
        EDICTS.point(),
        AVAILABLE.point(),
        ENACT.point(),
        FACTOR.point(),
        GOVERN.point(),
        Point::keep(0x1388fc2, "48 8b 40 10", "building list").uses(&[LIST]),
        Point::keep(0x13bce2a, "4c 8b 70 10", "edict list").uses(&[LIST]),
        Point::keep(0x2bd435, "44 8b 80 d0 02 00 00", "edict order number").uses(&[EDICT_NUMBER]),
        Point::keep(0x1399de2, "ff 50 60", "great project upgrade requirements").uses(&[UPGRADE]),
        Point::keep(0x1399d9f, "ff 90 98 00 00 00", "great project move requirements").uses(&[MOVE_TO_CAPITAL]),
        Point::keep(CAN_DESTROY, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 4d 8b c8", "building destruction requirements"),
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
    page.core_tips = cores::tips(m, ctx, p, page)?;
    recruitment(m, p, page)?;
    institutions(m, ctx, p, page)?;
    let actor = ctx.player;
    let id = page.province.get();
    let c = ctx.country.addr();
    if actor == page.owner {
        let (allowed, tip) = game_string::written(m, |out| MOTHBALL.target().call(m, [actor.0 as usize, id as usize, out]))?;
        page.choice(
            Action::Mothball(p.is_mothballed(m)?),
            tip,
            (allowed as u8 != 0).then(|| write("mothball_fort", Block::new().word("province", id).tag("country", actor.letters()))),
        )?;
        let member = p.hidden(m)? & Province::TRADE_COMPANY_BIT != 0;
        let (check, verb) = if member { (&REMOVE, "remove_from_trade_company") } else { (&ADD, "add_to_trade_company") };
        let (allowed, tip) = game_string::written(m, |out| check.target().call(m, [c, p.addr(), out]))?;
        page.choice(
            Action::Company(member),
            tip,
            (allowed as u8 != 0).then(|| write(verb, Block::new().tag("country", actor.letters()).word("province", id))),
        )?;
        conversions(m, ctx, p, page)?;
    }
    match page.query.detail {
        Detail::Main | Detail::Institutions => Ok(()),
        Detail::Buildings => {
            if page.owner.valid() {
                let cost = governing(m, p, page.owner)?;
                page.put(Field::GoverningCost, format!("{:.2}", crate::thousandths(cost)))?;
            }
            projects(m, ctx, page)?;
            if actor == page.owner {
                buildings(m, ctx, p, page)?
            }
            Ok(())
        }
        Detail::State | Detail::Edicts => {
            state_members(m, ctx, p, page)?;
            if page.query.detail == Detail::State {
                state::capture(m, ctx, p, page)?;
            }
            if page.state_views.contains(&StateView::HolyOrders) && actor == page.owner {
                if let Some(state) = p.state(m)? {
                    holy_orders(m, ctx, state.addr(), page)?;
                }
            }
            if page.query.detail == Detail::Edicts {
                edicts(m, p, page)?
            }
            Ok(())
        }
    }
}
fn recruitment(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let siege = p.active_siege(m)? != 0;
    let core = page.owner.normal() && page.cores.contains(&page.owner);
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
    page.choice(Action::CultureOptions, reasons, None)?;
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
            name: text(label)?,
            cost: text(cost.to_string())?,
            accepted: cultures::accepts(m, ctx.country, culture)?,
            cost_tip: text(cost_tip)?,
            origin_tip: text(origin_tip)?,
        });
    }
    Ok(())
}
fn holy_orders(m: &Memory, ctx: &Ctx, state: usize, page: &mut Page) -> GResult<()> {
    use crate::domain::internal::denominations as orders;
    let current = m.ptr(state + orders::STATE_ORDER)?;
    let (allowed, reasons) = game_string::written(m, |out| orders::MAY_ORDER_STATE.call(m, [state, ctx.player.0 as usize, out]))?;
    for (key, order) in orders::holy_orders(m)? {
        if order == 0 || (current != 0 && current != order) {
            continue;
        }
        let identity = KEYS.hash_one(&key);
        let action = Action::HolyOrder(identity);
        let label = name(m, &key)?;
        let mut tip = label.as_bytes().to_vec();
        let mut written = None;
        if current == 0 {
            let choice = orders::order_choice(m, ctx.player, ctx.country, order)?;
            for cost in &choice.cost {
                tip.extend_from_slice(format!("  {} {:?}", cost.amount, cost.resource).as_bytes());
            }
            tip.extend_from_slice(&reasons);
            for reason in choice.reasons {
                tip.push(b'\n');
                tip.extend_from_slice(reason.as_bytes());
            }
            if allowed as u8 != 0 && choice.can {
                written = Some(orders::holy_order_text(page.actor, page.province.get(), &key));
            }
        }
        page.choice(action, tip, written)?;
        page.rows.push(Row { identity, name: label, amount: GameText::empty(), progress: 0, choice: Some(action) });
    }
    Ok(())
}
fn governing(m: &Memory, p: Province, owner: Tag) -> GResult<i32> {
    let mut factor = 0i32;
    let mut cost = 0i32;
    let tag = &raw const owner.0 as usize;
    FACTOR.target().call(m, [p.addr(), &raw mut factor as usize, tag, 0])?;
    GOVERN.target().call(m, [p.addr(), &raw mut cost as usize, tag, &raw mut factor as usize])?;
    Ok(cost)
}
fn state_members(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let Some(g) = p.geometry(m)? else { return Ok(()) };
    let area = m.ptr(g.addr() + reads::AREA)?;
    if area == 0 || !page.owner.valid() {
        return Ok(());
    }
    let mut total = 0i64;
    let mut annual = 0i64;
    let provinces = crate::province_array(m, ctx.world)?;
    let members = ValVec::<i32>::from_addr(area + AREA_IDS).unwrap().read(m, 4096)?;
    if page.actor == page.owner
        && page.query.detail == Detail::State
        && !members.is_empty()
        && members.iter().all(|&id| id > 0 && provinces.get(id as usize).is_some())
    {
        state_cores(m, ctx, page, area, &members)?;
    }
    for id in members {
        let Some(member) = provinces.get(id as usize) else { continue };
        if member.owner(m)? == page.owner {
            total += i64::from(governing(m, member, page.owner)?);
            annual += reads::annual_income(m, member)?;
        }
        if page.query.detail == Detail::State && super::super::visibility(m, member, Some(page.actor))? != super::super::ProvinceVisibility::TerraIncognita {
            let Some(geometry) = member.geometry(m)? else { continue };
            let d = super::super::development(m, member)?;
            let amount = d.tax.saturating_add(d.production).saturating_add(d.manpower) / 1000;
            page.rows.push(Row {
                identity: id as u64,
                name: text(game_string::read(m, geometry.addr() + ProvinceGeometry::NAME)?)?,
                amount: text(amount.to_string())?,
                progress: 0,
                choice: None,
            })
        }
    }
    let mut maintenance = 0i32;
    if let Ok(country) = crate::country(m, ctx, page.owner) {
        if IS_STATE.target().call(m, [country.addr(), area])? as u8 != 0 {
            MAINTENANCE.target().call(m, [country.addr(), &raw mut maintenance as usize, area, 0])?;
        }
    }
    page.put(Field::Maintenance, format!("{:.2}", crate::thousandths(maintenance)))?;
    page.put(Field::StateIncome, format!("{:.2}", (annual / 12 - i64::from(maintenance)) as f64 / 1000.))?;
    page.put(Field::StateCost, format!("{:.2}", total as f64 / 1000.))
}
// The game appends at most one candidate per area member. Reserve the entire
// input length so the game never needs to resize the borrowed storage.
#[repr(C)]
struct CoreCandidates {
    table: usize,
    data: *mut usize,
    capacity: i32,
    count: i32,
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
fn institutions(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use crate::{conditions::Scope, domain::development::institutions as national};
    let mut main = game_string::localized(m, c"OPEN_CLOSE_INSTITUTIONS".as_ptr() as usize)?;
    main.push(b'\n');
    let mut delayed = game_string::localized(m, c"HEADER_PRESENT_INSTITUTIONS".as_ptr() as usize)?;
    delayed.push(b'\n');
    let header_len = delayed.len();
    let mut scope = (page.query.detail == Detail::Institutions)
        .then(|| Scope::new(m, Tag(eu4_harmony_core_native::objects::RouteOptions::NO_TAG), page.province.get()))
        .transpose()?;
    let owner = crate::country(m, ctx, page.owner).ok();
    let appeared = ctx.world.institutions().read(m, 4096)?;
    let progress = p.institutions().read(m, 4096)?;
    for it in definitions::<Institution>(m, &INSTITUTIONS)?.into_iter().flatten() {
        let i = it.index(m)? as usize;
        if appeared.get(i).copied().unwrap_or(0) == 0 {
            continue;
        }
        let Some(&raw) = progress.get(i) else { continue };
        if raw < 100_000 && scope.is_none() {
            continue;
        }
        let label = name(m, &it.key().key(m)?)?;
        if raw >= 100_000 {
            delayed.extend(label.as_bytes());
            delayed.push(b'\n');
        }
        let Some(scope) = scope.as_mut() else { continue };
        let percent = crate::thousandths(raw);
        let field = Field::Spread(i as u32);
        let mut tip = label.as_bytes().to_vec();
        tip.extend_from_slice(format!("  {percent:.2}%").as_bytes());
        if raw < 100_000 {
            let conditions = it.addr() + SPREAD_CONDITIONS;
            let mut yearly = 0i32;
            let why = if scope.holds(conditions)? {
                game_string::written(m, |out| SPREAD.target().call(m, [it.addr(), &raw mut yearly as usize, scope.address(), out, p.addr(), 1, 1]))?.1
            } else {
                scope.formatted_lines(conditions)?
            };
            let speed = format!("{:+.2}", crate::thousandths(yearly / 12));
            let summary = if yearly != 0 {
                game_string::localized_with(m, c"MBRACE_INSTITUTI".as_ptr() as usize, &[(c"SPEED", speed.as_bytes())])?
            } else {
                game_string::localized_with(m, c"EMBRACE_STALLED_AT".as_ptr() as usize, &[(c"PROGRESS", format!("{percent:.2}%").as_bytes())])?
            };
            page.put(field, speed)?;
            tip.push(b'\n');
            tip.extend(summary);
            if !why.is_empty() {
                tip.push(b'\n');
                tip.extend(why);
            }
        }
        if let Some(country) = owner {
            let date = country.embraced().get(m, i, national::MOST)?.unwrap_or_default();
            if date != 0 {
                tip.push(b'\n');
                tip.extend(game_string::localized(m, c"EMBRACED".as_ptr() as usize)?);
                tip.push(b' ');
                tip.extend(crate::domain::date_text(m, date)?.as_bytes());
            } else if page.owner == ctx.player {
                let (_, why) = game_string::written(m, |out| national::CAN_EMBRACE.call(m, [country.addr(), it.addr(), out, 1]))?;
                if !why.is_empty() {
                    tip.push(b'\n');
                    tip.extend(why);
                }
            }
        }
        page.explain(field, tip)?;
        page.rows.push(Row { identity: i as u64, name: label, amount: text(format!("{percent:.2}%"))?, progress: percent.clamp(0., 100.) as u8, choice: None });
    }
    if delayed.len() == header_len {
        delayed.extend(game_string::localized(m, c"NONE".as_ptr() as usize)?);
        delayed.push(b'\n');
    }
    page.explain_pair(Field::Institutions, main, delayed)
}
fn projects(m: &Memory, ctx: &Ctx, page: &mut Page) -> GResult<()> {
    let Some(manager) = ctx.world.great_projects(m)? else { return Ok(()) };
    let data = manager.data(m)?;
    if data == 0 {
        return Ok(());
    }
    let id = page.province.get();
    for i in 0..containers::bounded(manager.count(m)?, 10000)? {
        let project = GreatProject::from_addr(data + i * GreatProject::SIZE).unwrap();
        if project.province(m)? != id as i32 {
            continue;
        }
        let Some(def) = project.definition(m)? else { continue };
        let key = def.key().key(m)?;
        let tier = project.tier(m)?;
        let action = Action::Upgrade(i as u32, tier);
        if page.owner == ctx.player || ctx.country.subjects().read(m, 4096)?.contains(&page.owner) {
            let (allowed, tip) = game_string::written(m, |out| m.call(m.vslot(project.addr(), UPGRADE)?, &[project.addr(), ctx.country.addr(), 0, out]))?;
            let command = |verb: &str, target: u32| {
                write(verb, Block::new().quoted("great_projects", &key).word("province", target).tag("builder", ctx.player.letters()))
            };
            let written = (allowed as u8 != 0 && tier < 3).then(|| command("upgrade_great_project", id));
            let confirm = written.as_ref().map(|_| prompts::upgrade(m, ctx, page, project, def)).transpose()?;
            page.offer(action, text(tip)?.into(), written, confirm)?;
            if let Some(capital) = ctx.country.capital(m)? {
                let destination = capital.id(m)? as u32;
                if destination != id {
                    let (allowed, tip) = game_string::written(m, |out| {
                        m.call(m.vslot(project.addr(), MOVE_TO_CAPITAL)?, &[project.addr(), ctx.country.addr(), capital.addr(), 0, out])
                    })?;
                    let written = (allowed as u8 != 0).then(|| command("move_great_project", destination));
                    let confirm = written.as_ref().map(|_| prompts::move_to_capital(m, capital, def)).transpose()?;
                    page.offer(Action::Move(i as u32, tier), text(tip)?.into(), written, confirm)?;
                }
            }
        }
        page.rows.push(Row { identity: i as u64, name: name(m, &key)?, amount: text(tier.to_string())?, progress: 0, choice: Some(action) });
    }
    Ok(())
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
fn buildings(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let country = ctx.country.addr();
    let mut orders = Vec::new();
    for construction in p.constructions().read(m, 4096)? {
        if crate::commands::type_name(m, construction.kind(m)?).as_deref() == Some("building_construction") && construction.builder(m)? == page.actor {
            orders.push((construction.makes(m)?, construction.start(m)?, construction::completion(m, construction)?));
        }
    }
    let db = BUILDINGS.target().call(m, [])?;
    if db == 0 {
        return Ok(());
    }
    let manufactory = match p.trade_good(m)? {
        Some(good) => MANUFACTORY.target().call(m, [db, good.addr()])?,
        None => 0,
    };
    for b in definitions::<Building>(m, &BUILDINGS)?.into_iter().flatten() {
        let index = b.index(m)?;
        if index <= 0 {
            continue;
        }
        let exists = p.buildings().get(m, index as usize, 4096)?.map(|s| s.building(m)).transpose()?.flatten() == Some(b);
        let mut confirm = None;
        let (action, amount, mut tip, allowed, progress) = if let Some(&(_, start, raw)) = orders.iter().find(|j| j.0 == b.addr()) {
            let percent = (raw / 10).clamp(0, 100) as u8;
            confirm = Some(prompts::cancel(m, p, page, b, raw)?);
            (Action::Cancel(index, start), format!("{percent}%"), name(m, "CANCEL")?.as_bytes().to_vec(), true, percent)
        } else if exists {
            let allowed = CAN_DESTROY.call(m, [country, b.addr(), p.addr()])? as u8 != 0;
            if allowed {
                confirm = Some(prompts::destroy(m, p, page, b)?);
            }
            (Action::Destroy(index), String::new(), name(m, "DESTROY_BUILDING")?.as_bytes().to_vec(), allowed, 0)
        } else {
            let (may, reasons) = game_string::written(m, |out| CAN_BUILD.target().call(m, [country, b.addr(), p.addr(), out, 0, 0, 0]))?;
            let mut price = 0i32;
            PRICE.target().call(m, [country, &raw mut price as usize, b.addr(), p.addr()])?;
            (Action::Build(index), format!("{:.2}", crate::thousandths(price)), reasons, may as u8 != 0 && price >= 0 && price <= ctx.country.treasury(m)?, 0)
        };
        let key = b.name().key(m)?;
        let label = name(m, &format!("building_{key}"))?;
        page.slots.push(BuildingSlot { identity: index as u64, key: text(key)?, manufactory: manufactory == b.addr() });
        tip.extend_from_slice(b"\n");
        tip.extend_from_slice(label.as_bytes());
        let written = if allowed { building_order(action, page.actor, page.province.get()) } else { None };
        page.offer(action, text(tip)?.into(), written, confirm)?;
        page.rows.push(Row { identity: index as u64, name: label, amount: text(amount)?, progress, choice: Some(action) });
    }
    Ok(())
}
fn edicts(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    if page.owner != page.actor {
        return Ok(());
    }
    let Some(state) = p.state(m)? else { return Ok(()) };
    let active = state.edict(m)?.map(|e| e.definition(m)).transpose()?.flatten();
    for edict in definitions::<EdictDefinition>(m, &EDICTS)?.into_iter().flatten() {
        let cancel = active == Some(edict);
        if !cancel && AVAILABLE.target().call(m, [edict.addr(), state.addr()])? as u8 == 0 {
            continue;
        }
        let number = m.u32(edict.addr() + EDICT_NUMBER)?;
        let index = (!cancel).then_some(number);
        let (allowed, tip) = game_string::written(m, |out| ENACT.target().call(m, [state.addr(), if cancel { 0 } else { edict.addr() }, out]))?;
        let action = Action::Enact(index);
        let mut body = Block::new().tag("country", page.actor.letters()).word("province", page.province.get());
        if let Some(which) = index {
            body = body.word("which", which)
        }
        page.choice(action, tip, (allowed as u8 != 0).then(|| write("enact_edict", body)))?;
        page.rows.push(Row { identity: number as u64, name: name(m, &edict.key().key(m)?)?, amount: GameText::empty(), progress: 0, choice: Some(action) });
    }
    Ok(())
}
fn occupation(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use eu4_harmony_core_native::{game_heap, objects::list};
    if page.controller != ctx.player || page.owner == ctx.player {
        return Ok(());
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
