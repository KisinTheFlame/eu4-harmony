use super::*;
use crate::domain::{
    dialogs::hover::topbar::describe,
    mechanics::parliament::{PARLIAMENT, PROVINCE_SEAT},
    CheckedCall,
};
use eu4_harmony_core_native::{
    objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions},
    points::GameFunction,
};
const EXPAND_INFRA_COST: GameFunction<2> = GameFunction::at(0xa2d6e0);
const INFRASTRUCTURE_MODIFIER: usize = 0x1100;
const RUNTIME_AREAS: usize = 0x1c88;
const AREA_NUMBER: usize = 0x10;
const AREA_STRIDE: usize = 0x98;
const AREA_BASE: usize = 0x18;
const RUNTIME: usize = 0x38;
const CONTENT: usize = 0x48;
const PASHA: usize = 0x31;
static CONCENTRATE: CheckedCall<8> = CheckedCall::direct(0x134a258, "e8 a3 8d 77 ff", "concentrate development eligibility");
static REFORMS: CheckedCall<1> = CheckedCall::direct(0x134ef32, "e8 99 b7 0b ff", "state government reforms");
static MAY_APPOINT: CheckedCall<1> = CheckedCall::direct(0x134ef3a, "e8 b1 e2 45 ff", "government permits a pasha");
const ADD_SEAT: usize = 0x258;
const REMOVE_SEAT: usize = 0x268;
const MODIFIER_LIST: usize = 8;
const MAY_REMOVE: usize = 0x249;
static HRE: CheckedCall<1> = CheckedCall::direct(0x137c02a, "e8 e1 c7 d1 fe", "imperial province");
static JOIN: CheckedCall<4> = CheckedCall::direct(0x137c0bd, "e8 7e b0 03 ff", "join empire requirements");
static LEAVE: CheckedCall<3> = CheckedCall::direct(0x137c075, "e8 06 b8 03 ff", "leave empire requirements");
static ACTIVE: CheckedCall<1> = CheckedCall::direct(0x1349a1e, "e8 7d 89 61 ff", "parliament active");
static RULES: CheckedCall<0> = CheckedCall::direct(0x1349a30, "e8 6b 39 78 ff", "parliament script rules");
static CHECK: CheckedCall<4> = CheckedCall::direct(0x1349a4c, "e8 9f 32 78 ff", "parliament seat script");
static MODIFIERS: CheckedCall<1> = CheckedCall::direct(0x1349bea, "e8 61 3b 5f ff", "parliament country modifiers");
static HAS: CheckedCall<2> = CheckedCall::direct(0x1349bf8, "e8 63 df 59 ff", "parliament seat removal modifier");
static INFRASTRUCTURE: CheckedCall<0> = CheckedCall::direct(0x13916ec, "e8 bf 3a 5e ff", "Infrastructure DLC");
static EXPAND: CheckedCall<3> = CheckedCall::direct(0x139410a, "e8 01 89 69 ff", "expand infrastructure requirements");
static REDUCE: CheckedCall<3> = CheckedCall::direct(0x1394208, "e8 93 8b 69 ff", "reduce infrastructure requirements");
static CENTRALIZE: CheckedCall<2> = CheckedCall::direct(0x134c88f, "e8 ec 90 f2 fe", "centralize a state");
static CONSECRATE: CheckedCall<2> = CheckedCall::direct(0x134f90e, "e8 4d f7 76 ff", "metropolitan requirements");

pub(in crate::domain) const AREA_KEY: u32 = 0x2cc9;
pub(in crate::domain) const OWNER_KEY: u32 = 0x3282;
static PARLIAMENT_DLC: CheckedCall<0> = CheckedCall::direct(0x134985f, "e8 5c bf 62 ff", "Parliament DLC");
pub(super) fn points() -> Vec<Point> {
    vec![
        PARLIAMENT_DLC.point(),
        CONCENTRATE.point(),
        REFORMS.point(),
        MAY_APPOINT.point(),
        Point::keep(0x134a20a, "48 8b 90 88 1c 00 00", "world area manager").uses(&[RUNTIME_AREAS]),
        Point::keep(0x134a216, "48 63 41 10 48 69 c8 98 00 00 00 48 8b 42 18 48 8b 4c 01 38", "area record by definition").uses(&[
            AREA_NUMBER,
            AREA_STRIDE,
            AREA_BASE,
            RUNTIME,
        ]),
        Point::keep(0x5dd04e, "ba c9 2c 00 00", "concentration area key").uses(&[AREA_KEY as usize]),
        Point::keep(0x5dd056, "48 83 c3 48", "concentration area name").uses(&[CONTENT]),
        Point::keep(0x5dd08f, "ba 82 32 00 00", "concentration owner key").uses(&[OWNER_KEY as usize]),
        Point::keep(0x134ee8a, "0f b6 46 31", "state pasha").uses(&[PASHA]),
        Point::keep(0xab1110, "ba 52 2d 00 00", "pasha appointment key"),
        HRE.point(),
        JOIN.point(),
        LEAVE.point(),
        ACTIVE.point(),
        RULES.point(),
        CHECK.point(),
        MODIFIERS.point(),
        HAS.point(),
        INFRASTRUCTURE.point(),
        EXPAND.point(),
        Point::keep(EXPAND_INFRA_COST, "48 89 5c 24 20 48 89 4c 24 08 56 57 41 56 48 83", "Expand infrastructure cost"),
        Point::keep(0x1393fe0, "48 8b b8 00 11 00 00", "Infrastructure modifier").uses(&[INFRASTRUCTURE_MODIFIER]),
        REDUCE.point(),
        CENTRALIZE.point(),
        CONSECRATE.point(),
        Point::keep(0x1349a35, "48 8b 88 58 02 00 00", "give a seat").uses(&[ADD_SEAT]),
        Point::keep(0x1349c28, "48 8b 88 68 02 00 00", "take a seat").uses(&[REMOVE_SEAT]),
        Point::keep(0x1349bef, "48 8d 48 08 ba 49 02 00 00", "seat removal permission").uses(&[MODIFIER_LIST, MAY_REMOVE]),
    ]
}
fn concentrate(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let Some(geometry) = p.geometry(m)? else { return Ok(()) };
    let definition = m.ptr(geometry.addr() + reads::AREA)?;
    let manager = m.ptr(ctx.world.addr() + RUNTIME_AREAS)?;
    if definition == 0 || manager == 0 {
        return Ok(());
    }
    let number = m.i32(definition + AREA_NUMBER)?;
    let records = m.ptr(manager + AREA_BASE)?;
    if records == 0 || !(0..65536).contains(&number) {
        return Ok(());
    }
    let area = m.ptr(records + number as usize * AREA_STRIDE + RUNTIME)?;
    if area == 0 {
        return Ok(());
    }
    let (allowed, tip) = game_string::written(m, |out| CONCENTRATE.target().call(m, [area, page.actor.0 as usize, page.owner.0 as usize, 0, 0, 0, 0, out]))?;
    let key = game_string::key(m, definition + CONTENT)?;
    let verb = if let (Some(region), Some(owner)) = (crate::commands::type_name(m, AREA_KEY), crate::commands::type_name(m, OWNER_KEY)) {
        (allowed as u8 != 0).then(|| {
            write("concentrate_development_command", Block::new().quoted(&region, key).tag("country", page.actor.letters()).tag(&owner, page.owner.letters()))
        })
    } else {
        None
    };
    let (_, area_name) = prompts::area_and_name(m, p)?;
    let confirm = verb.is_some().then(|| prompts::concentrate(m, area, &area_name, page.actor, page.owner)).transpose()?;
    page.offer(Action::Concentrate, Tip::from(text(tip)?), verb, confirm)
}
fn pasha(m: &Memory, ctx: &Ctx, p: Province, at: usize, page: &mut Page) -> GResult<()> {
    let reforms = REFORMS.target().call(m, [ctx.country.addr()])?;
    let may_appoint = reforms != 0 && MAY_APPOINT.target().call(m, [reforms])? as u8 != 0;
    if !may_appoint && !page.state_views.contains(&StateView::Pasha) {
        return Ok(());
    }
    let appointed = m.u8(at + PASHA)? != 0;
    let (key, desc_key) = if appointed { (c"REMOVE_PASHA_TOOLTIP", c"REMOVE_PASHA_TOOLTIP_DESC") } else { (c"ADD_PASHA_TOOLTIP", c"ADD_PASHA_TOOLTIP_DESC") };
    let mut main = game_string::localized(m, key.as_ptr() as usize)?;
    let mut delayed = if may_appoint {
        game_string::localized(m, c"PASHA_CORRECT_GOVERNMENT".as_ptr() as usize)?
    } else {
        main.extend(game_string::localized(m, c"PASHA_WRONG_GOVERNMENT".as_ptr() as usize)?);
        Vec::new()
    };
    let (_, area_name) = prompts::area_and_name(m, p)?;
    let state_of = crate::economy::localized(m, c"STATE_OF", [(c"NAME", crate::economy::Value::Text(&area_name))])?;
    let (_, effect) = game_string::written(m, |out| prompts::PASHA_STATE_EFFECT.call(m, [at, out, usize::from(!appointed)]))?;
    delayed.extend(
        crate::economy::localized(
            m,
            desc_key,
            [(c"STATE", crate::economy::Value::Text(state_of.as_bytes())), (c"EFFECT", crate::economy::Value::Text(&effect))],
        )?
        .as_bytes(),
    );
    let order = (may_appoint && page.owner == page.actor)
        .then(|| {
            crate::commands::type_name(m, 0x2d52).map(|field| {
                write(
                    "add_pasha_command",
                    Block::new().tag("country", page.actor.letters()).word("province", page.province.get()).word(&field, if appointed { "no" } else { "yes" }),
                )
            })
        })
        .flatten();
    let confirm = order.is_some().then(|| prompts::pasha(m, at, &area_name, appointed)).transpose()?;
    page.offer(Action::Pasha(appointed), Tip::new(text(main)?, text(delayed)?), order, confirm)
}
fn country_order(page: &Page, verb: &str) -> String {
    write(verb, Block::new().tag("country", page.actor.letters()).word("province", page.province.get()))
}
fn infrastructure(verb: &str, id: ProvinceId, actor: Tag) -> String {
    // Both writers visit the province at +0x58 before the country at +0x50.
    let members = Block::new().word("dummy", id.get()).tag("dummy", actor.letters());
    write(verb, Block::new().block("members", members))
}
pub(super) fn infrastructure_choices(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if INFRASTRUCTURE.target().call(m, [])? as u8 == 0 {
        return Ok(());
    }
    let statics = STATIC_MODIFIERS.call(m, [])?;
    let modifier = m.ptr(statics + INFRASTRUCTURE_MODIFIER)?;
    let description = describe(m, modifier, Tag(RouteOptions::NO_TAG))?;
    let actor = ctx.player.0 as usize;
    let cost = EXPAND_INFRA_COST.call(m, [p.addr(), actor])? as i32;
    let mut expand =
        crate::economy::localized(m, c"EXPAND_INFRASTRUCTURE_COST_TOOLTIP", [(c"POWER_COST", crate::economy::Value::Integer(cost))])?.as_bytes().to_vec();
    if !expand.is_empty() && !expand.ends_with(b"\n") {
        expand.push(b'\n');
    }
    let values = [(c"MODIFIER", description.as_slice())];
    expand.extend(game_string::localized_with(m, c"EXPAND_INFRASTRUCTURE_TOOLTIP_MODIFIER".as_ptr() as usize, &values)?);
    let reduce = game_string::localized_with(m, c"REDUCE_INFRASTRUCTURE_TOOLTIP_MODIFIER".as_ptr() as usize, &values)?;
    for (action, verb, check, title, body) in [
        (Action::Expand, "upgrade_infrastructure", &EXPAND, c"EXPAND_INFRASTRUCTURE_TOOLTIP", expand),
        (Action::Reduce, "reduce_infrastructure", &REDUCE, c"REDUCE_INFRASTRUCTURE_TOOLTIP", reduce),
    ] {
        // The check may replace the entire description for a foreign province.
        let (allowed, delayed) = game_string::written(m, |out| {
            game_string::append_checked(m, out, &body)?;
            check.target().call(m, [p.addr(), actor, out])
        })?;
        let order = (page.owner == ctx.player && allowed as u8 != 0).then(|| infrastructure(verb, page.province, ctx.player));
        let confirm = order.is_some().then(|| prompts::infrastructure(m, page, action == Action::Expand, cost, &description)).transpose()?;
        page.offer(action, Tip::new(text(game_string::localized(m, title.as_ptr() as usize)?)?, text(delayed)?), order, confirm)?;
    }
    Ok(())
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if matches!(page.query.detail, Detail::State | Detail::Edicts) {
        concentrate(m, ctx, p, page)?;
    }
    let country = ctx.country.addr();
    if page.owner == page.actor {
        let member = HRE.target().call(m, [p.addr()])? as u8 != 0;
        let verb = if member { "remove_province_from_hre" } else { "add_province_to_hre" };
        let (allowed, tip) = game_string::written(m, |out| {
            if member {
                LEAVE.target().call(m, [country, p.addr(), out])
            } else {
                JOIN.target().call(m, [country, p.addr(), out, 0x3f])
            }
        })?;
        let enabled = allowed as u8 != 0;
        let confirm = enabled.then(|| prompts::empire(m, ctx, p, page, member)).transpose()?;
        page.offer(Action::Empire(member), Tip::from(text(tip)?), enabled.then(|| country_order(page, verb)), confirm)?;
        let state = p.state(m)?;
        if matches!(page.query.detail, Detail::State | Detail::Edicts) {
            if let Some(state) = state {
                let (_, area_name) = prompts::area_and_name(m, p)?;
                pasha(m, ctx, p, state.addr(), page)?;
                let (allowed, tip) = game_string::written(m, |out| CENTRALIZE.target().call(m, [state.addr(), out]))?;
                let enabled = allowed as u8 != 0;
                let confirm = enabled.then(|| prompts::centralize(m, ctx.country, state.addr(), &area_name)).transpose()?;
                page.offer(
                    Action::Centralize,
                    Tip::from(text(tip)?),
                    enabled.then(|| write("centralize_state", Block::new().word("province", page.province.get()))),
                    confirm,
                )?;
                let (allowed, tip) = game_string::written(m, |out| CONSECRATE.target().call(m, [state.addr(), out]))?;
                let enabled = allowed as u8 != 0;
                let confirm = enabled.then(|| prompts::metropolitan(m, &tip)).transpose()?;
                page.offer(Action::Metropolitan, Tip::from(text(tip)?), enabled.then(|| country_order(page, "consecrate_patriarch_command")), confirm)?;
            }
        }
    }
    let parliament = m.ptr(country + PARLIAMENT)?;
    if PARLIAMENT_DLC.target().call(m, [])? as u8 == 0 || parliament == 0 || ACTIVE.target().call(m, [parliament])? as u8 == 0 {
        return Ok(());
    }
    page.overview.parliament = true;
    let seat = m.ptr(p.addr() + PROVINCE_SEAT)? != 0;
    page.overview.seat = seat;
    if page.owner != page.actor || !p.is_city(m)? {
        return Ok(());
    }
    let (offset, verb, key) = if seat {
        let data = MODIFIERS.target().call(m, [ctx.country.modifiers().addr()])?;
        if data == 0 || HAS.target().call(m, [data + MODIFIER_LIST, MAY_REMOVE])? as u8 == 0 {
            return Ok(());
        }
        page.overview.seat = false;
        (REMOVE_SEAT, "remove_from_parliament_command", c"CONFIRM_REMOVE_SEAT_IN_PARLIAMENT_TITLE")
    } else {
        (ADD_SEAT, "add_to_parliament_command", c"ADD_SEAT_IN_PARLIAMENT_LONG")
    };
    let rules = RULES.target().call(m, [])?;
    if rules == 0 {
        return Ok(());
    }
    let rule = m.ptr(rules + offset)?;
    let allowed =
        (seat || p.state(m)?.is_some()) && (rule == 0 || CHECK.target().call(m, [rule, ctx.player.0 as usize, page.province.get() as usize, 0])? as u8 != 0);
    let tip = game_string::localized(m, key.as_ptr() as usize)?;
    let confirm = allowed.then(|| prompts::seat(m, ctx, p, page, parliament, seat)).transpose()?;
    page.offer(Action::Seat(seat), Tip::from(text(tip)?), allowed.then(|| country_order(page, verb)), confirm)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn infrastructure_writes_the_location_before_the_country() {
        let actor = Tag(u32::from_le_bytes(*b"FRA\0") as u64);
        let id = ProvinceId::new(183).unwrap();
        assert_eq!(infrastructure("upgrade_infrastructure", id, actor), r#"upgrade_infrastructure={ members={ dummy=183 dummy="FRA" } }"#);
    }
}
