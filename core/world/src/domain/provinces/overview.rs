use super::*;
mod tips;
use crate::{
    commands::movement,
    domain::{self, CheckedCall},
    Country,
};
use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, Country as NativeCountry, Religion, War};
const WEALTH: usize = 0x233ff50;
const TRADE_POST: usize = 0xa0;
pub(super) const VALID_NODE: usize = 0x40;
const EMPIRE: u8 = 0x20;
const TRIBAL_OWNER: usize = 0x488;
const TRIBE: usize = 0x10;
const SETTLED: usize = 0x18;
static STATE_TOOLS: CheckedCall<0> = CheckedCall::direct(0x134a1ca, "e8 e1 af 62 ff", "State tools DLC");
static POST_DLC: CheckedCall<0> = CheckedCall::direct(0x1374cc0, "e8 9b 0d 60 ff", "Trade post DLC");
pub(super) static POST: CheckedCall<3> = CheckedCall::direct(0x1374d52, "e8 29 39 06 ff", "Trade post requirements");
pub(super) static OBJECTIVE: CheckedCall<3> = CheckedCall::direct(0x1371bd8, "e8 93 ee 6a ff", "Assigned ally");
static OBJECTIVE_WAR: CheckedCall<2> = CheckedCall::direct(0x1371ad3, "e8 58 e4 69 ff", "War for allied objectives");
static SEE_PROGRESS: CheckedCall<1> = CheckedCall::direct(0x137009d, "e8 ce ac 6f ff", "Construction visibility");
static REFORMS: CheckedCall<1> = CheckedCall::direct(0x1374844, "e8 87 5e 09 ff", "Province government reforms");
static RAZE: CheckedCall<1> = CheckedCall::direct(0x137484c, "e8 3f 80 43 ff", "Government permits razing");
static RAZE_DLC: CheckedCall<0> = CheckedCall::direct(0x1374855, "e8 06 10 60 ff", "Razing DLC");
pub(super) static ABANDON: CheckedCall<3> = CheckedCall::direct(0x1374a70, "e8 4b 1d 6b ff", "Abandon core availability");
static CLIENT_DLC: CheckedCall<0> = CheckedCall::direct(0x13735fe, "e8 fd 1c 60 ff", "Client state DLC");
pub(super) static CLIENT: CheckedCall<3> = CheckedCall::direct(0x137382d, "e8 3e 9a 06 ff", "Client state requirements");
static REFORM_DB: CheckedCall<0> = CheckedCall::direct(0x137d545, "e8 76 9e 42 ff", "Government reform definitions");
static REFORM_BY_NAME: CheckedCall<2> = CheckedCall::direct(0x137d568, "e8 d3 a6 42 ff", "Trading city government reform");
static CITY_RULE: CheckedCall<2> = CheckedCall::direct(0x1373719, "e8 92 b7 43 ff", "Trading city rule");
pub(super) static CITY: CheckedCall<3> = CheckedCall::direct(0x13737b4, "e8 e7 0f 11 ff", "Trading city requirements");
static JOIN: CheckedCall<4> = CheckedCall::direct(0x13735ec, "e8 4f 3b 04 ff", "Imperial eligibility");
static COMPANY: CheckedCall<2> = CheckedCall::direct(0x1373661, "e8 ba 4f 68 ff", "Trade company region");
static SETTLE_COST: CheckedCall<4> = CheckedCall::direct(0x1373f17, "e8 f4 32 5a ff", "Settlement costs");
static TRIBAL_DEV: CheckedCall<4> = CheckedCall::direct(0x1373f6a, "e8 41 31 5a ff", "Tribal development");
pub(super) static OBJECTIVE_AVAILABLE: CheckedCall<2> = CheckedCall::direct(0x1371aaf, "e8 5c e4 69 ff", "Allied objective availability");
pub(super) fn points() -> Vec<Point> {
    let mut all = tips::points();
    all.extend([
        OBJECTIVE_AVAILABLE.point(),
        STATE_TOOLS.point(),
        POST_DLC.point(),
        POST.point(),
        OBJECTIVE.point(),
        OBJECTIVE_WAR.point(),
        SEE_PROGRESS.point(),
        REFORMS.point(),
        RAZE.point(),
        RAZE_DLC.point(),
        ABANDON.point(),
        CLIENT_DLC.point(),
        CLIENT.point(),
        REFORM_DB.point(),
        REFORM_BY_NAME.point(),
        CITY_RULE.point(),
        CITY.point(),
        JOIN.point(),
        COMPANY.point(),
        Point::keep(0x1365058, "4c 63 bd 00 01 00 00", "Countries checked for duplicate names")
            .uses(&[eu4_harmony_core_native::objects::CountryManager::NAMED_COUNT]),
        SETTLE_COST.point(),
        TRIBAL_DEV.point(),
        Point::keep(0x134a55f, "0f b7 15 ea 59 ff 00", "Main trade port DLC").uses(&[WEALTH]),
        Point::keep(0x1374cd6, "4c 8b 88 a0 00 00 00", "Trade post modifier").uses(&[TRADE_POST]),
        Point::keep(0x1374c1b, "ff 52 40", "Valid trade node").uses(&[VALID_NODE]),
        Point::keep(0x1387ef3, "4d 8d 88 90 00 00 00", "Religion key").uses(&[Religion::KEY]),
        Point::keep(0x138805b, "49 83 c1 18", "Religion group key").uses(&[Religion::GROUP_KEY]),
        Point::keep(0x1388132, "4c 8d 48 18", "Graphical culture key").uses(&[NativeCountry::GRAPHICS_KEY]),
        Point::keep(0x1372cf9, "48 8b b1 90 18 00 00", "Owner graphical culture").uses(&[NativeCountry::GRAPHICAL_CULTURE]),
        Point::keep(0x1373ec3, "48 8b 80 88 04 00 00", "Tribal land holder").uses(&[TRIBAL_OWNER]),
        Point::keep(0x1373eca, "49 8b 56 10", "Tribe tag").uses(&[TRIBE]),
        Point::keep(0x1373ed6, "41 83 7e 18 01", "Settlement status").uses(&[SETTLED]),
    ]);
    all
}

pub(super) fn dlc(m: &Memory, setting: usize) -> GResult<bool> {
    Ok(movement::SETTING.call(m, [m.at(setting)])? as u8 != 0)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let owner = crate::country(m, ctx, page.owner)?;
    let own = page.actor == page.owner;
    let id = p.id(m)?;
    page.overview.capital = owner.capital_id(m)? == id;
    page.overview.move_capital = own && !page.overview.capital && p.is_city(m)?;
    let wealth = own && dlc(m, WEALTH)?;
    page.overview.trade_port = wealth && owner.trade_port_id(m)? == id;
    page.overview.move_port = wealth && !page.overview.trade_port && p.is_city(m)?;
    page.overview.editable = own || (page.owner.kind() == 1 && owner.overlord(m)? == page.actor);
    page.overview.state = p.state(m)?.is_some();
    page.overview.state_tools = STATE_TOOLS.target().call(m, [])? as u8 != 0;
    for &tag in page.cores.iter().chain(&page.claims) {
        if tag.kind() != 7 && crate::country(m, ctx, tag)?.owned_count(m)? == 0 {
            page.inactive_cores.push(tag)
        }
    }
    page.overview.siege = p.active_siege(m)? != 0;
    fort(m, p, owner, page)?;
    trade(m, ctx, p, page)?;
    military(m, ctx, p, owner, page)?;
    mechanics(m, ctx, p, owner, page)?;
    tips::capture(m, ctx, p, owner, page)?;
    if !own {
        super::foreign::capture(m, ctx, owner, page)?;
    }
    Ok(())
}

fn fort(m: &Memory, p: Province, owner: Country, page: &mut Page) -> GResult<()> {
    if p.has_fort(m)? {
        let mode = p.mothball(m)?;
        page.overview.maintenance = Some(mode);
    }
    for slot in p.buildings().read(m, 4096)? {
        let Some(b) = slot.building(m)? else { continue };
        if b.index(m)? != 0 && b.fort(m)? {
            page.overview.fort = true;
            if let Some(religion) = p.religion(m)? {
                page.put(Field::FortReligion, religion.key().read(m)?)?;
                let group = religion.group(m)?;
                if group != 0 {
                    page.put(Field::FortGroup, game_string::read(m, group + Religion::GROUP_KEY)?)?;
                }
            }
            let gfx = owner.graphical_culture(m)?;
            if gfx != 0 {
                page.put(Field::FortCulture, game_string::read(m, gfx + NativeCountry::GRAPHICS_KEY)?)?;
            }
            break;
        }
    }
    Ok(())
}

fn trade(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if let Some(node) = p.trade_node(m)? {
        if let Some(def) = node.definition(m)? {
            page.put(Field::NodeName, def.name().read(m)?)?;
            let location = m.i32(def.addr() + merchants::LOCATION)?;
            if m.call(m.vslot(node.addr(), VALID_NODE)?, &[node.addr()])? as u8 != 0 {
                if let Some(port) = crate::province_array(m, ctx.world)?.get(location as usize) {
                    page.overview.node_known = domain::discovered(m, port, page.actor)?;
                }
            }
        }
        let first = node.power_begin(m)?;
        if first != 0 && node.power_end(m)?.saturating_sub(first) >= 12 {
            let tag = Tag(m.u64(first)?);
            page.overview.trade_leader = tag.normal().then_some(tag);
        }
    }
    if POST_DLC.target().call(m, [])? as u8 != 0 {
        let post = m.ptr(STATIC_MODIFIERS.call(m, [])? + TRADE_POST)?;
        let mut present = false;
        for named in p.named_modifiers().read(m, 32768)? {
            if named.set(m)?.is_some_and(|s| s.addr() == post) {
                present = true;
                break;
            }
        }
        page.overview.trade_post = Some(present);
        let can = !present && POST.target().call(m, [ctx.country.addr(), p.addr(), 0])? as u8 != 0;
        if can {
            prompts::trade_post(m, p, page, post)?;
        }
    }
    Ok(())
}

fn military(m: &Memory, ctx: &Ctx, p: Province, owner: Country, page: &mut Page) -> GResult<()> {
    let own = page.owner == page.actor;
    let subject = owner.overlord(m)? == page.actor;
    let controlled = page.controller == page.actor;
    let cossacks = dlc(m, domain::internal::scales::ESTATES)?;
    let their_controller = cossacks && page.controller.normal() && crate::country(m, ctx, page.controller)?.overlord(m)? == page.actor;
    let core = page.cores.iter().any(|tag| tag.index() == page.owner.index());
    let peace = !page.overview.siege;
    page.overview.army = peace && core && (controlled || their_controller);
    page.overview.navy = peace && core && (own || cossacks && subject) && p.port(m)? != 0;
    page.overview.mercenaries = peace && (own || controlled || cossacks && subject || their_controller);
    let spy = if let Some(link) = ctx.country.relations().get(m, page.owner.index() as usize, 32768)? {
        SEE_PROGRESS.target().call(m, [link.addr()])? as u8 != 0
    } else {
        false
    };
    page.overview.progress = own || subject || spy;
    page.overview.queue = own;
    if dlc(m, movement::AUTO)? {
        if OBJECTIVE_AVAILABLE.target().call(m, [p.addr(), page.actor.0 as usize])? as u8 == 0 {
            page.overview.objective = Some(false);
            return page.put(Field::Objective, game_string::localized(m, c"NO_OBJECTIVE".as_ptr() as usize)?);
        }
        let mut assigned = 0u64;
        OBJECTIVE.target().call(m, [p.addr(), &raw mut assigned as usize, page.actor.0 as usize])?;
        let name = if Tag(assigned).valid() { details::country_name(m, Tag(assigned))? } else { game_string::localized(m, c"NO_OBJECTIVE".as_ptr() as usize)? };
        page.put(Field::Objective, name)?;
        let war = OBJECTIVE_WAR.target().call(m, [p.addr(), page.actor.0 as usize])?;
        let mut may = false;
        if let Some(war) = War::from_addr(war) {
            for side in [war.attackers(), war.defenders()] {
                let countries = side.read(m, 32768)?;
                if countries.contains(&page.actor) {
                    may = countries.len() > 1;
                    let humans = ctx.world.humans().read(m, 32768)?;
                    let from = crate::commands::type_name(m, 0x2ca3).ok_or_else(|| "missing objective sender key".to_string())?;
                    let to = crate::commands::type_name(m, 0x2ca5).ok_or_else(|| "missing objective ally key".to_string())?;
                    for tag in std::iter::once(Tag(eu4_harmony_core_native::objects::RouteOptions::NO_TAG)).chain(countries) {
                        if tag.index() == Tag(assigned).index() || tag.valid() && humans.get(tag.index() as usize) != Some(&0) {
                            continue;
                        }
                        let name = if tag.valid() {
                            let mut name = details::country_name(m, tag)?;
                            name.extend(b" @");
                            name.extend(tag.letters());
                            name
                        } else {
                            game_string::localized(m, c"NO_OBJECTIVE".as_ptr() as usize)?
                        };
                        let command = write(
                            "allied_objective",
                            Block::new().tag(&from, page.actor.letters()).tag(&to, tag.letters()).word("province", page.province.get()),
                        );
                        page.choice(Action::AlliedObjective(tag), name, Some(command))?;
                    }
                    break;
                }
            }
        }
        page.overview.objective = Some(may);
    }
    Ok(())
}

fn mechanics(m: &Memory, ctx: &Ctx, p: Province, owner: Country, page: &mut Page) -> GResult<()> {
    let own = page.owner == page.actor;
    let c = ctx.country.addr();
    let a = p.addr();
    let reforms = REFORMS.target().call(m, [c])?;
    page.overview.raze = RAZE.target().call(m, [reforms])? as u8 != 0 && RAZE_DLC.target().call(m, [])? as u8 != 0;
    page.overview.returnable = own && dlc(m, domain::development::DLC_RANK)?;
    if page.overview.returnable {
        prompts::return_province(m, ctx, p, page)?;
    }
    let native = ctx.country.native(m)?;
    page.overview.abandon = native == 0 && ABANDON.target().call(m, [a, page.actor.0 as usize, 0])? as u8 != 0;
    page.overview.core = native != 0 || own && !page.overview.abandon;
    if page.overview.abandon {
        prompts::abandon(m, page)?;
    } else if !page.overview.core {
        super::claim::capture(m, ctx, p, owner, page)?;
    }
    page.overview.client = own && CLIENT_DLC.target().call(m, [])? as u8 != 0;
    page.overview.client_allowed = page.overview.client && CLIENT.target().call(m, [c, a, 0])? as u8 != 0;
    let rule = if own { game_string::written(m, |s| CITY_RULE.target().call(m, [reforms, s]))?.1 } else { Vec::new() };
    if !rule.is_empty() {
        let (may, main) = game_string::written(m, |s| CITY.target().call(m, [c, a, s]))?;
        let allowed = may as u8 != 0;
        let db = REFORM_DB.target().call(m, [])?;
        let reform = game_string::with_string(m, &rule, |key| REFORM_BY_NAME.target().call(m, [db, key]))?;
        let delayed = if reform == 0 { Vec::new() } else { domain::governance::reform_tips::benefits(m, ctx.player, reform)? };
        page.explain_pair(Field::CityTip, main, delayed)?;
        page.overview.trading_city = Some(allowed);
        if allowed {
            page.client_setup.trading_city(m, reform)?;
            let title = text(game_string::localized(m, c"TRADING_CITY_NEW_TITLE".as_ptr() as usize)?)?;
            let body = text(game_string::localized_with(m, c"TRADING_CITY_NEW_DESC".as_ptr() as usize, &[(c"PROVINCE", details::province_name(page))])?)?;
            page.publish_choice(
                Action::TradingCity,
                Tip::new(title.clone(), GameText::empty()),
                Some(Order::TradingCity(None)),
                Some(ConfirmPrompt { title, body }),
            );
        }
    }
    let imperial = p.hidden(m)? & EMPIRE != 0;
    let capital = owner.capital(m)?;
    let imperial_capital = if let Some(capital) = capital { capital.hidden(m)? & EMPIRE != 0 } else { false };
    if imperial || imperial_capital && (!own || JOIN.target().call(m, [c, a, 0, 0x3f])? as u8 != 0) {
        page.overview.empire = Some(imperial);
    } else if COMPANY.target().call(m, [a, page.owner.0 as usize])? as u8 != 0 {
        page.overview.company = Some(p.hidden(m)? & Province::TRADE_COMPANY_BIT != 0);
    }
    if own && native != 0 && dlc(m, domain::foreign::CONQUEST_OF_PARADISE)? {
        let tag = Tag(m.u64(native + TRIBE)?);
        let tribe = crate::country(m, ctx, tag)?;
        let mut costs = [0i32; 3];
        let [adm, dip, mil] = costs.each_mut().map(|v| v as *mut i32 as usize);
        SETTLE_COST.target().call(m, [native, adm, dip, mil])?;
        let power = [tribe.power(m)?, tribe.power_dip(m)?, tribe.power_mil(m)?];
        let funded = costs.iter().zip(power).all(|(&price, available)| price <= 0 || price <= available);
        let mut gains = [0i32; 3];
        let [tax, prod, men] = gains.each_mut().map(|v| v as *mut i32 as usize);
        TRIBAL_DEV.target().call(m, [native, tax, prod, men])?;
        let allowed = funded && Tag(m.u64(a + TRIBAL_OWNER)?) == tag && m.i32(native + SETTLED)? == 1 && gains.into_iter().sum::<i32>() > 0;
        page.overview.settle = Some(allowed);
        if allowed {
            prompts::settle(m, page, costs, gains)?;
        }
    }
    Ok(())
}
