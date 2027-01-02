//! Only the text-producing calls of the province dialogs run here. Their
//! constructors also reach the interface and change map highlights.
use super::*;
use crate::{
    commands::movement::{HUNT_SETTING as DHARMA, SETTING},
    domain::{dialogs::hover::topbar::describe, CheckedCall},
    economy::{localized, Value},
    power::Spending,
    Country, NativeWorld,
};
use eu4_harmony_core_native::{
    game_heap,
    objects::{
        campaign::{functions::STATIC_MODIFIERS, globals::OPINION_MODIFIERS_GLOBAL},
        gui::functions::ADD_MONTHS,
        Building, EdictDefinition, GreatProject, GreatProjectDef, OpinionModifierType, ProvinceGeometry, RouteOptions, ValVec,
    },
    points::GameFunction,
};

const STATE_MAINT_INCREASE: GameFunction<3> = GameFunction::at(0x3f1a80);
const PROVINCE_STATE_MAINT: GameFunction<5> = GameFunction::at(0xa27d90);
static MAX_GOVERNING_CAP: CheckedCall<4> = CheckedCall::direct(0x133ee6e, "e8 9d 3f 0b ff", "Country maximum governing capacity");
const PROVINCE_TC_INVESTMENTS_LOST: GameFunction<3> = GameFunction::at(0xb41aa0);
const STATE_ABANDON_CORE_COST: GameFunction<3> = GameFunction::at(0x3f3f60);
const STATE_CAPITAL: GameFunction<1> = GameFunction::at(0xabbd40);
const FORMAT_PROVINCE_LIST: GameFunction<2> = GameFunction::at(0x423610);
pub(super) const PASHA_STATE_EFFECT: GameFunction<3> = GameFunction::at(0xac1580);
const HOLY_ORDER_TYPE_TITLE: GameFunction<2> = GameFunction::at(0x7ef8d0);
const BUILDING_BUILD_DAYS: GameFunction<3> = GameFunction::at(0x32a5f0);
const BUILDING_MONTHLY_MAINT: GameFunction<4> = GameFunction::at(0xa1ea80);
const FIXED_GOVERNMENT_RANK: GameFunction<1> = GameFunction::at(0x7adab0);
const CONCENTRATE_CALC: GameFunction<8> = GameFunction::at(0xac3000);
const INIT_CONCENTRATE_GAINED: GameFunction<1> = GameFunction::at(0xca120);
const INIT_HASH_BUCKETS: GameFunction<3> = GameFunction::at(0xc9b40);
static FREE_HASH_BUCKETS: CheckedCall<1> = CheckedCall::direct(0x133fddc, "e8 cf 05 d8 fe", "Free native hash buckets");
const FREE_STOLEN_NODES: GameFunction<1> = GameFunction::at(0xc07d0);
const FREE_GAINED_NODES: GameFunction<1> = GameFunction::at(0xc9c40);

const IN_STATE_MODIFIER: usize = 0x490;
const IN_STATE_GOV_COST_MOD: i32 = 0x19f;
const CENTRALIZED_COUNT: usize = 0x97c;
const HOLY_ORDER_KEY: usize = 0x10;
const HOLY_ORDER_ABANDON_EFFECT: usize = 0x88;
const CONCENTRATE_LIBERTY_DESIRE: usize = 0x233f4f0;
const CONCENTRATE_OPINION_MOD: usize = 0x1b8;
const EDICT_DURATION_MONTHS: usize = 0x233f2f4;
const EDICT_MAINT_INCREASE: usize = 0x233db10;
const PARLIAMENT_SEAT_MODIFIER: usize = 0x4b0;
const PARLIAMENT_SEAT_TOKEN: usize = 0x3e88;
const BUILDING_HAS_MAINT: usize = 0x778;
const COUNTRY_GOV_RANK: usize = 0x2860;
const RULER_NAME_OFFSET: usize = 0x38;
const AREA_DISPLAY_NAME: usize = 0x68;

static CULTURE_MONTHS: CheckedCall<3> = CheckedCall::direct(0x13677fe, "e8 2d 3d 02 ff", "culture conversion duration and reasons");
static BUILDING_NAME: CheckedCall<3> = CheckedCall::direct(0x1387a2a, "e8 61 88 e5 fe", "building name for the selected province");
static DESTROY_EFFECT: CheckedCall<4> = CheckedCall::direct(0x1387a13, "e8 58 aa e5 fe", "effects of destroying a building");
static CANCEL_EFFECT: CheckedCall<4> = CheckedCall::direct(0x138744a, "e8 f1 be e5 fe", "effects of canceling a building");
pub(super) const REFUND_THRESHOLD: usize = 0x233da5c;
const CANCEL_BEGIN: usize = 0x718;
const CANCEL_END: usize = 0x720;
pub(super) const PROJECT_NAME: usize = 0x30;
const UPGRADE_COST: usize = 0x70;
const UPGRADE_DAYS: usize = 0x68;
const UPGRADE_BENEFITS: usize = 0x88;

static MAY_RETURN: CheckedCall<2> = CheckedCall::direct(0x137491d, "e8 ce 95 68 ff", "Province return requirements");
static RECIPIENT: CheckedCall<3> = CheckedCall::direct(0x1380707, "e8 a4 db 67 ff", "Province return recipient");
static OPINION_TEXT: CheckedCall<4> = CheckedCall::direct(0x13806f1, "e8 ea e0 13 00", "Format opinion change");
static COST_APPLIES: CheckedCall<1> = CheckedCall::direct(0x1380788, "e8 53 cc 06 ff", "Province return cost applies");
static KARMA: CheckedCall<1> = CheckedCall::direct(0x13808d0, "e8 7b dd 6f ff", "Religion uses karma");
static KARMA_GAIN: CheckedCall<3> = CheckedCall::direct(0x138099c, "e8 ff 9b 07 ff", "Karma from province return");
static BASE_TAX: CheckedCall<4> = CheckedCall::direct(0x1380917, "e8 94 cd 68 ff", "Tax for karma");
static BASE_PRODUCTION: CheckedCall<4> = CheckedCall::direct(0x138092c, "e8 bf d6 68 ff", "Production for karma");
static BASE_MEN: CheckedCall<4> = CheckedCall::direct(0x1380942, "e8 09 d2 68 ff", "Manpower for karma");
pub(super) fn points() -> Vec<Point> {
    vec![
        MAY_RETURN.point(),
        RECIPIENT.point(),
        OPINION_TEXT.point(),
        COST_APPLIES.point(),
        KARMA.point(),
        KARMA_GAIN.point(),
        BASE_TAX.point(),
        BASE_PRODUCTION.point(),
        BASE_MEN.point(),
        Point::keep(0x13806a9, "48 8b 05 58 f8 fb 00", "Opinion modifier database")
            .uses(&[eu4_harmony_core_native::objects::campaign::globals::OPINION_MODIFIERS_GLOBAL]),
        Point::keep(0x13806d6, "48 8b 88 18 10 00 00", "Province return opinion modifier").uses(&[RETURN_MODIFIER]),
        Point::keep(0x13806e2, "8b 51 50", "Opinion change").uses(&[eu4_harmony_core_native::objects::OpinionModifierType::OPINION_CHANGE]),
        Point::keep(0x138079c, "48 63 0d 75 dd fb 00", "Province return cost").uses(&[RETURN_COST]),
        CULTURE_MONTHS.point(),
        BUILDING_NAME.point(),
        DESTROY_EFFECT.point(),
        CANCEL_EFFECT.point(),
        Point::keep(0x13872ce, "8b 0d 88 67 fb 00", "construction progress above which half is returned").uses(&[REFUND_THRESHOLD]),
        Point::keep(0x1387423, "48 8b 81 20 07 00 00 48 2b 81 18 07 00 00", "building cancellation effects").uses(&[CANCEL_END, CANCEL_BEGIN]),
        Point::keep(0x1397203, "4c 8b 48 10 49 83 c1 30", "great project name in the dialog").uses(&[GreatProject::DEFINITION, PROJECT_NAME]),
        Point::keep(0x13970c8, "ff 50 70", "great project upgrade cost").uses(&[UPGRADE_COST]),
        Point::keep(0x1397101, "4c 8b 52 68", "great project upgrade duration").uses(&[UPGRADE_DAYS]),
        Point::keep(0x139713c, "ff 90 88 00 00 00", "great project upgrade benefits").uses(&[UPGRADE_BENEFITS]),
        Point::keep(STATE_MAINT_INCREASE, "48 89 4c 24 08 55 53 56 41 54 41 55 41 57 48 8b", "State maintenance increase"),
        Point::keep(PROVINCE_STATE_MAINT, "48 89 5c 24 10 4c 89 4c 24 20 55 56 57 41 54 41", "Province state maintenance"),
        MAX_GOVERNING_CAP.point(),
        Point::keep(PROVINCE_TC_INVESTMENTS_LOST, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 70 49", "Trade company investments lost on single province leave"),
        Point::keep(STATE_ABANDON_CORE_COST, "4c 8b dc 55 56 57 41 54 41 56 48 83 ec 60 45 33", "Abandon state recoring cost"),
        Point::keep(STATE_CAPITAL, "40 53 55 56 57 41 54 41 55 41 56 41 57 48 83 ec", "State capital province"),
        Point::keep(FORMAT_PROVINCE_LIST, "48 89 5c 24 20 48 89 4c 24 08 55 56 57 41 54 41", "Format state core candidate list"),
        Point::keep(PASHA_STATE_EFFECT, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Pasha state effect text"),
        Point::keep(HOLY_ORDER_TYPE_TITLE, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20 48", "Holy order type title"),
        Point::keep(BUILDING_BUILD_DAYS, "48 89 5c 24 18 55 56 57 48 83 ec 20 49 8b e8 69", "Building construction duration in days"),
        Point::keep(BUILDING_MONTHLY_MAINT, "48 89 5c 24 10 48 89 6c 24 18 4c 89 4c 24 20 56", "Building monthly maintenance"),
        Point::keep(FIXED_GOVERNMENT_RANK, "40 53 48 83 ec 60 48 8b 59 78 48 85 db 74 45 44", "Fixed government rank check"),
        Point::keep(CONCENTRATE_CALC, "48 8b c4 48 89 58 08 48 89 68 10 48 89 70 18 57", "Concentrate development calculation"),
        Point::keep(INIT_CONCENTRATE_GAINED, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 57", "Initialize concentrate gained map"),
        Point::keep(INIT_HASH_BUCKETS, "4c 89 44 24 18 53 55 56 48 83 ec 20 48 8b 41 08", "Initialize native hash buckets"),
        FREE_HASH_BUCKETS.point(),
        Point::keep(FREE_STOLEN_NODES, "48 89 5c 24 10 56 48 83 ec 20 48 8b 19 48 8b f1", "Free concentrate stolen map nodes"),
        Point::keep(FREE_GAINED_NODES, "40 57 48 83 ec 20 48 8b 11 48 8b f9 48 8b 42 08", "Free concentrate gained map nodes"),
        Point::keep(0x133ed69, "4c 8b 80 90 04 00 00", "In-state static modifier").uses(&[IN_STATE_MODIFIER]),
        Point::keep(0x133ed94, "81 38 9f 01 00 00", "In-state governing cost modifier").uses(&[IN_STATE_GOV_COST_MOD as usize]),
        Point::keep(0x133ee4a, "8b bb 2c 0e 00 00", "Country used governing capacity").uses(&[Country::USED_GOVERNING_CAPACITY]),
        Point::keep(0x13405df, "83 b8 7c 09 00 00 00", "Province centralized state count").uses(&[CENTRALIZED_COUNT]),
        Point::keep(0x133fad8, "48 63 05 11 fa ff 00", "Concentrate development liberty desire define").uses(&[CONCENTRATE_LIBERTY_DESIRE]),
        Point::keep(0x133fb2f, "48 8b 80 b8 01 00 00", "Concentrate development opinion modifier").uses(&[CONCENTRATE_OPINION_MOD]),
        Point::keep(0x13418b5, "8b 05 41 c2 ff 00", "Centralize state governing cost reduction define").uses(&[state::REDUCTION]),
        Point::keep(0x13418d9, "8b 05 6d ca ff 00", "Centralize state duration years define").uses(&[state::YEARS]),
        Point::keep(0x13bba59, "8b 05 b1 20 f8 00", "State edict maintenance increase define").uses(&[EDICT_MAINT_INCREASE]),
        Point::keep(0x13bba97, "8b 0d 57 38 f8 00", "State edict minimum duration months define").uses(&[EDICT_DURATION_MONTHS]),
        Point::keep(0x133e1f0, "48 8b 88 b0 04 00 00", "Parliament seat static modifier").uses(&[PARLIAMENT_SEAT_MODIFIER]),
        Point::keep(0x133e3cb, "41 b8 88 3e 00 00", "Add parliament seat absolutism token").uses(&[PARLIAMENT_SEAT_TOKEN]),
        Point::keep(0x1386b59, "80 bb 78 07 00 00 00", "Building has monthly maintenance").uses(&[BUILDING_HAS_MAINT]),
        Point::keep(0x13690ae, "83 b9 60 28 00 00 01", "Country government rank on join HRE").uses(&[COUNTRY_GOV_RANK]),
        Point::keep(0x13690d0, "38 05 6a 6e fd 00", "Common Sense DLC active on join HRE").uses(&[crate::domain::development::DLC_RANK]),
    ]
}

pub(super) fn culture(m: &Memory, ctx: &Ctx, p: Province, page: &Page, culture: &[u8], cost: i32) -> GResult<ConfirmPrompt> {
    let mut body =
        localized(m, c"CONFIRMCHANGECULTURETEXT", [(c"PROV", Value::Text(details::province_name(page))), (c"CULTURE", Value::Text(culture))])?.into_bytes();
    if !body.is_empty() && !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    let power = localized(m, c"MON_DIP_LONG", [])?;
    let price = localized(m, c"CONFIRMCHANGECULTURECOST", [(c"COST", Value::Integer(cost)), (c"TYPE", Value::Text(power.as_bytes()))])?;
    let (months, reason) = game_string::written(m, |out| CULTURE_MONTHS.target().call(m, [ctx.country.addr(), p.addr(), out]))?;
    let time = localized(m, c"CUL_TIME_MONTHS", [(c"MONTHS", Value::Integer(months as i32)), (c"REASON", Value::Text(&reason))])?;
    body.extend_from_slice(price.as_bytes());
    body.push(b' ');
    body.extend_from_slice(time.as_bytes());
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMCHANGECULTURE", [])?, text(body)?))
}

pub(super) fn building_name(m: &Memory, building: Building, p: Province) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| BUILDING_NAME.target().call(m, [building.addr(), out, p.addr()]))?.1)
}

pub(super) fn destroy(m: &Memory, p: Province, page: &Page, building: Building) -> GResult<ConfirmPrompt> {
    let effect = game_string::written(m, |out| DESTROY_EFFECT.target().call(m, [building.addr(), out, p.addr(), page.actor.0 as usize]))?.1;
    let name = building_name(m, building, p)?;
    let body = localized(
        m,
        c"CONFIRM_BUILDING_DESTROY",
        [(c"PROVINCE", Value::Text(details::province_name(page))), (c"BUILDING", Value::Text(&name)), (c"EFFECT", Value::Text(&effect))],
    )?;
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRM_BUILDING_DESTROY_TITLE", [])?, body))
}

pub(super) fn refund(progress: i32, threshold: i32) -> i32 {
    if progress > threshold {
        500
    } else {
        1000
    }
}

pub(super) fn cancel(m: &Memory, p: Province, page: &Page, building: Building, progress: i32) -> GResult<ConfirmPrompt> {
    let returned = refund(progress, m.i32(m.at(REFUND_THRESHOLD))?);
    let name = building_name(m, building, p)?;
    let mut body = localized(
        m,
        c"CANCEL_BUILDING_PROGRESS",
        [(c"BUILDING", Value::Text(&name)), (c"PROVINCE", Value::Text(details::province_name(page))), (c"PERCENTAGE_RETURNED", Value::Fixed(returned))],
    )?
    .into_bytes();
    if m.ptr(building.addr() + CANCEL_END)?.saturating_sub(m.ptr(building.addr() + CANCEL_BEGIN)?) >= size_of::<usize>() {
        let effect = game_string::written(m, |out| CANCEL_EFFECT.target().call(m, [building.addr(), out, p.addr(), page.owner.0 as usize]))?.1;
        if !effect.is_empty() {
            body.extend_from_slice(b"\n\n");
            body.extend_from_slice(localized(m, c"ON_CONSTRUCTION_CANCELED", [])?.as_bytes());
            body.push(b'\n');
            body.extend_from_slice(&effect);
        }
    }
    Ok(ConfirmPrompt::new(localized(m, c"CANCEL_BUILDING", [])?, text(body)?))
}

pub(super) fn move_to_capital(m: &Memory, capital: Province, def: GreatProjectDef) -> GResult<ConfirmPrompt> {
    let name = game_string::read(m, def.addr() + PROJECT_NAME)?;
    let destination = capital.geometry(m)?.ok_or_else(|| "missing capital geometry".to_string())?.name().read(m)?;
    let body = localized(m, c"CONFIRMGREATPROJECT_MOVE_TEXT", [(c"GREATPROJECT", Value::Text(&name)), (c"PROVINCE", Value::Text(&destination))])?;
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMGREATPROJECT_MOVE_TITLE", [])?, body))
}

pub(super) fn upgrade(m: &Memory, ctx: &Ctx, page: &Page, project: GreatProject, def: GreatProjectDef) -> GResult<ConfirmPrompt> {
    let at = project.addr();
    let country = ctx.country.addr();
    let mut cost = 0i32;
    let mut days = 0i32;
    let cost_breakdown = game_string::written(m, |out| m.call(m.vslot(at, UPGRADE_COST)?, &[at, &raw mut cost as usize, country, out]))?.1;
    let time_breakdown = game_string::written(m, |out| m.call(m.vslot(at, UPGRADE_DAYS)?, &[at, &raw mut days as usize, country, out]))?.1;
    let benefits = game_string::written(m, |out| m.call(m.vslot(at, UPGRADE_BENEFITS)?, &[at, out, country]))?.1;
    let mut body = localized(
        m,
        c"CONFIRMGREATPROJECTUPGRADEDESC",
        [
            (c"BENEFITS", Value::Text(&benefits)),
            (c"COST", Value::Integer(cost / 1000)),
            (c"COST_BREAKDOWN", Value::Text(&cost_breakdown)),
            (c"UPGRADE_TIME_DAYS", Value::Integer(days / 1000)),
            (c"UPGRADE_TIME_DAYS_DESC", Value::Text(&time_breakdown)),
        ],
    )?
    .into_bytes();
    let name = game_string::read(m, def.addr() + PROJECT_NAME)?;
    let ledger = localized(
        m,
        c"CONFIRMGREATPROJECTUPGRADETEXTLEDGER",
        [(c"GREATPROJECT", Value::Text(&name)), (c"PROVINCE", Value::Text(details::province_name(page)))],
    )?;
    body.push(b'\n');
    body.extend_from_slice(ledger.as_bytes());
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMGREATPROJECTUPGRADETITLE", [])?, text(body)?))
}

const RETURN_MODIFIER: usize = 0x1018;

const RETURN_COST: usize = 0x233e518;

pub(super) fn total_development(m: &Memory, p: Province) -> GResult<i32> {
    let mut total = 0i32;
    for get in [&BASE_TAX, &BASE_PRODUCTION, &BASE_MEN] {
        let mut value = 0i32;
        get.target().call(m, [p.addr(), &raw mut value as usize, 1, 0])?;
        total = total.wrapping_add(value);
    }
    Ok(total)
}

pub(super) fn return_province(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use eu4_harmony_core_native::objects::campaign::globals::OPINION_MODIFIERS_GLOBAL;
    let (can, tip) = game_string::written(m, |s| MAY_RETURN.target().call(m, [p.addr(), s]))?;
    if can as u8 == 0 {
        return page.choice(Action::Return(page.owner), tip, None);
    }
    let mut recipient = 0u64;
    RECIPIENT.target().call(m, [p.addr(), &raw mut recipient as usize, 0])?;
    let recipient = Tag(recipient);
    let name = details::country_name(m, recipient)?;
    let db = m.ptr(m.at(OPINION_MODIFIERS_GLOBAL))?;
    let modifier = if db != 0 { m.ptr(db + RETURN_MODIFIER)? } else { 0 };
    let value = if modifier != 0 { m.i32(modifier + eu4_harmony_core_native::objects::OpinionModifierType::OPINION_CHANGE)? } else { 0 };
    let (_, amt) = game_string::written(m, |s| OPINION_TEXT.target().call(m, [s, value as usize, 1, 0]))?;
    let mut body = game_string::localized_with(
        m,
        c"RETURN_PROVINCE_DESC_1".as_ptr() as usize,
        &[(c"PROV", details::province_name(page)), (c"COUNTRY", &name), (c"AMT", &amt)],
    )?;
    if COST_APPLIES.target().call(m, [ctx.country.addr()])? as u8 != 0 {
        let cost = reads::decimal(m.i32(m.at(RETURN_COST))?.wrapping_neg(), 0);
        body.push(b' ');
        body.extend(game_string::localized_with(m, c"RETURN_PROVINCE_DESC_2".as_ptr() as usize, &[(c"COST", cost.as_bytes())])?);
    }
    if ctx.country.state_religion(m)?.map(|religion| KARMA.target().call(m, [religion.addr()])).transpose()?.is_some_and(|v| v as u8 != 0) {
        let total = total_development(m, p)?;
        let mut gain = 0i32;
        KARMA_GAIN.target().call(m, [ctx.country.addr(), &raw mut gain as usize, &raw const total as usize])?;
        body.push(b' ');
        body.extend(game_string::localized_with(m, c"KARMA_INCREASE".as_ptr() as usize, &[(c"VAL", reads::decimal(gain, 0).as_bytes())])?);
    }
    let title = game_string::localized(m, c"RETURN_PROVINCE_TITLE".as_ptr() as usize)?;
    let prompt = ConfirmPrompt::new(text(&title)?, text(body)?);
    let command = write("return_province_command", Block::new().tag("country", page.actor.letters()).word("province", page.province.get()));
    page.offer(Action::Return(recipient), Tip::new(text(title)?, text(tip)?), Some(command), Some(prompt))
}

pub(super) fn ask(page: &mut Page, kind: Action, title: Vec<u8>, body: Vec<u8>, command: String) -> GResult<()> {
    let prompt = ConfirmPrompt::new(text(&title)?, text(body)?);
    page.offer(kind, Tip::new(text(title)?, GameText::empty()), Some(command), Some(prompt))
}
pub(super) fn settle(m: &Memory, page: &mut Page, costs: [i32; 3], gains: [i32; 3], tip: Option<Tip>) -> GResult<()> {
    let title = game_string::localized(m, c"CONFIRM_SETTLE".as_ptr() as usize)?;
    let mut prices = Vec::new();
    for (key, cost) in [c"ADM", c"DIP", c"MIL"].into_iter().zip(costs) {
        if cost > 0 {
            let power = game_string::localized(m, key.as_ptr() as usize)?;
            prices.push(game_string::localized_with(
                m,
                c"CONFIRM_SETTLE_DESC_COST".as_ptr() as usize,
                &[(c"POWER", &power), (c"COST", cost.to_string().as_bytes())],
            )?);
        }
    }
    let [adm, dip, mil] = gains.map(|v| v.to_string());
    let cost = prices.join(b", ".as_slice());
    let body = game_string::localized_with(
        m,
        c"CONFIRM_SETTLE_DESC".as_ptr() as usize,
        &[(c"PROV", details::province_name(page)), (c"ADM", adm.as_bytes()), (c"DIP", dip.as_bytes()), (c"MIL", mil.as_bytes()), (c"COST", &cost)],
    )?;
    let name = crate::commands::type_name(m, 0x3b0c).ok_or_else(|| "missing settlement command".to_string())?;
    let members = Block::new().word("dummy", page.province.get()).tag("dummy", page.actor.letters()).word("dummy", "no");
    let prompt = ConfirmPrompt::new(text(title)?, text(body)?);
    let tip = tip.unwrap_or_else(|| Tip::new(prompt.title.clone(), GameText::empty()));
    page.offer(Action::Settle, tip, Some(write(&name, Block::new().block("members", members))), Some(prompt))
}
pub(super) fn abandon(m: &Memory, page: &mut Page) -> GResult<()> {
    let title = game_string::localized(m, c"ABANDON_CORE_TITLE".as_ptr() as usize)?;
    let cost = reads::decimal(m.i32(m.at(RETURN_COST))?.wrapping_neg(), 0);
    let body = game_string::localized_with(m, c"ABANDON_CORE_COST".as_ptr() as usize, &[(c"COST", cost.as_bytes())])?;
    let command = write("abandon_core_command", Block::new().tag("country", page.actor.letters()).word("province", page.province.get()));
    ask(page, Action::Abandon, title, body, command)
}
pub(super) fn trade_post(m: &Memory, p: Province, page: &mut Page, modifier: usize) -> GResult<()> {
    use eu4_harmony_core_native::objects::RouteOptions;
    let effects = crate::domain::dialogs::hover::topbar::describe(m, modifier, Tag(RouteOptions::NO_TAG))?;
    let title = game_string::localized(m, c"CONFIRCREATETRADEPOST".as_ptr() as usize)?;
    let mut body =
        game_string::localized_with(m, c"CONFIRCREATETRADEPOSTTEXT".as_ptr() as usize, &[(c"NAME", details::province_name(page)), (c"EFFECTS", &effects)])?;
    let cost = crate::power::Spending::about_province(m, 29, p.addr(), 0)?.cost(m, page.actor)?;
    let kind = game_string::localized(m, c"MON_ADM_LONG".as_ptr() as usize)?;
    body.push(b'\n');
    body.extend(game_string::localized_with(m, c"CONFIRCREATETRADEPOSTCOST".as_ptr() as usize, &[(c"COST", cost.to_string().as_bytes()), (c"TYPE", &kind)])?);
    ask(page, Action::TradePost, title, body, actions::spend(page.actor, page.province, 29, 0))
}

pub(super) fn area_and_name(m: &Memory, p: Province) -> GResult<(usize, Vec<u8>)> {
    let Some(g) = p.geometry(m)? else { return Ok((0, Vec::new())) };
    let area = m.ptr(g.addr() + reads::AREA)?;
    if area == 0 {
        return Ok((0, Vec::new()));
    }
    Ok((area, game_string::read(m, area + AREA_DISPLAY_NAME)?))
}

pub(super) fn tribal_land(m: &Memory, name: &[u8], tribe: usize, province: u32, cost_points: i32) -> GResult<ConfirmPrompt> {
    let key = if tribal::DISCONNECTED.target().call(m, [tribe, province as usize])? as u8 != 0 {
        c"CONFIRM_CANCEL_ADD_TRIBAL_LAND_ABANDON_DESC"
    } else {
        c"CONFIRM_CANCEL_ADD_TRIBAL_LAND_DESC"
    };
    let body = localized(m, key, [(c"PROV", Value::Text(name)), (c"COST", Value::Fixed(cost_points.wrapping_mul(1000)))])?;
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRM_CANCEL_ADD_TRIBAL_LAND", [])?, body))
}

pub(super) fn core(m: &Memory, ctx: &Ctx, p: Province, page: &Page) -> GResult<ConfirmPrompt> {
    let desc_key = if p.state(m)?.is_none() { c"CONFIRMAKETERRITORIALCORETEXT" } else { c"CONFIRMAKECORETEXT" };
    let mut body = localized(m, desc_key, [(c"PROV", Value::Text(details::province_name(page)))])?.into_bytes();
    if !body.is_empty() && !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    let cost = Spending::about_province(m, 17, p.addr(), 0)?.cost(m, page.actor)?;
    let power = localized(m, c"MON_ADM_LONG", [])?;
    body.extend_from_slice(localized(m, c"CONFIRMAKECORECOST", [(c"COST", Value::Integer(cost)), (c"TYPE", Value::Text(power.as_bytes()))])?.as_bytes());
    body.push(b' ');
    let months = actions::CORE_MONTHS.target().call(m, [ctx.country.addr(), p.addr()])? as i32;
    if months == 0 {
        body.extend_from_slice(localized(m, c"CORING_IS_INSTANT", [])?.as_bytes());
    } else {
        body.extend_from_slice(localized(m, c"TIME_MONTHS", [(c"MONTHS", Value::Integer(months))])?.as_bytes());
    }
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMAKECORE", [])?, text(body)?))
}

pub(in crate::domain) fn make_state(
    m: &Memory,
    world: NativeWorld,
    country: Country,
    actor: Tag,
    p: Province,
    area: usize,
    area_name: &[u8],
) -> GResult<ConfirmPrompt> {
    let owner = p.owner(m)?;
    let provinces = crate::province_array(m, world)?;
    let members = if area == 0 { Vec::new() } else { ValVec::<i32>::from_addr(area + details::AREA_IDS).unwrap().read(m, 4096)? };
    let statics = STATIC_MODIFIERS.call(m, [])?;
    let in_state_mod = m.ptr(statics + IN_STATE_MODIFIER)?;
    let delta = if in_state_mod == 0 { 0 } else { crate::modifiers::value(m, in_state_mod, IN_STATE_GOV_COST_MOD)? };
    let mut cap_inc = 0i32;
    let mut cost = 0i32;
    let tag_ptr = &raw const owner.0 as usize;
    for id in members {
        let Some(member) = provinces.get(id as usize) else { continue };
        if member.owner(m)?.index() != owner.index() {
            continue;
        }
        let mut base_factor = 0i32;
        let mut cur_gov = 0i32;
        let mut new_gov = 0i32;
        details::FACTOR.target().call(m, [member.addr(), &raw mut base_factor as usize, tag_ptr, 0])?;
        let mut new_factor = base_factor.wrapping_sub(delta);
        details::GOVERN.target().call(m, [member.addr(), &raw mut cur_gov as usize, tag_ptr, &raw mut base_factor as usize])?;
        details::GOVERN.target().call(m, [member.addr(), &raw mut new_gov as usize, tag_ptr, &raw mut new_factor as usize])?;
        cap_inc = cap_inc.wrapping_add(new_gov.wrapping_sub(cur_gov));
        let mut maint = 0i32;
        let zero = 0i32;
        PROVINCE_STATE_MAINT.call(m, [member.addr(), &raw mut maint as usize, 0, 0, &raw const zero as usize])?;
        cost = cost.wrapping_add(maint);
    }
    let used_cap = m.i32(country.addr() + Country::USED_GOVERNING_CAPACITY)?.wrapping_add(cap_inc);
    let mut max_cap = 0i32;
    MAX_GOVERNING_CAP.target().call(m, [country.addr(), &raw mut max_cap as usize, crate::modifiers::values(m, country.addr())?, 0])?;
    let mut inc = 0i32;
    if area != 0 {
        STATE_MAINT_INCREASE.call(m, [country.addr(), &raw mut inc as usize, area])?;
    }
    let key = if used_cap > max_cap { c"CONFIRMMAKESTATETEXT_OVER_CAP" } else { c"CONFIRMMAKESTATETEXT" };
    let mut body = localized(
        m,
        key,
        [
            (c"NAME", Value::Text(area_name)),
            (c"COST", Value::Fixed(cost)),
            (c"INC", Value::Fixed(inc)),
            (c"CAP", Value::Fixed(cap_inc)),
            (c"USED_CAP", Value::Fixed(used_cap)),
            (c"MAX_CAP", Value::Fixed(max_cap)),
        ],
    )?
    .into_bytes();
    if area != 0 && SETTING.call(m, [m.at(DHARMA)])? as u8 != 0 && m.ptr(p.addr() + companies::PROVINCE_REGION)? != 0 {
        body.extend(game_string::written(m, |out| state::INVESTMENTS.target().call(m, [actor.0 as usize, area, out]))?.1);
    }
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMAKESTATETITLE", [])?, text(body)?))
}

pub(in crate::domain) fn abandon_state(
    m: &Memory,
    world: NativeWorld,
    country: Country,
    owner: Tag,
    p: Province,
    area: usize,
    area_name: &[u8],
) -> GResult<ConfirmPrompt> {
    let provinces = crate::province_array(m, world)?;
    let members = if area == 0 { Vec::new() } else { ValVec::<i32>::from_addr(area + details::AREA_IDS).unwrap().read(m, 4096)? };
    let mut cost = 0i32;
    for id in members {
        let Some(member) = provinces.get(id as usize) else { continue };
        if member.owner(m)?.index() != owner.index() {
            continue;
        }
        let mut maint = 0i32;
        let zero = 0i32;
        PROVINCE_STATE_MAINT.call(m, [member.addr(), &raw mut maint as usize, 0, 0, &raw const zero as usize])?;
        cost = cost.wrapping_add(maint);
    }
    let mut body = localized(m, c"CONFIRMABANDONSTATETEXT", [(c"NAME", Value::Text(area_name)), (c"COST", Value::Fixed(cost))])?.into_bytes();
    let mut core_cost = 0i32;
    if area != 0 && (STATE_ABANDON_CORE_COST.call(m, [country.addr(), area, &raw mut core_cost as usize])? as i32) > 0 {
        body.extend_from_slice(b"\n\n");
        let formatted = (core_cost / 1000).to_string();
        body.extend_from_slice(localized(m, c"CONFIRMABANDONSTATECORECOST", [(c"COST", Value::Text(formatted.as_bytes()))])?.as_bytes());
    }
    if m.i32(p.addr() + CENTRALIZED_COUNT)? > 0 || construction::has_centralize_construction(m, p)? {
        body.extend_from_slice(b"\n\n");
        body.extend_from_slice(localized(m, c"CONFIRMABANDONSTATECENTRALIZED", [(c"STATE", Value::Text(area_name))])?.as_bytes());
    }
    if let Some(state) = p.state(m)? {
        let order = m.ptr(state.addr() + crate::domain::internal::denominations::STATE_ORDER)?;
        if order != 0 {
            let order_key = game_string::key(m, order + HOLY_ORDER_KEY)?;
            let order_name = details::name(m, &order_key)?;
            let (_, order_type) = game_string::written(m, |out| HOLY_ORDER_TYPE_TITLE.call(m, [order, out]))?;
            let mut scope = crate::conditions::Scope::new(m, owner, 0)?;
            let prefix = localized(m, c"EVERY_PROVINCE_IN_STATE", [])?;
            let effect = crate::domain::internal::tooltip::effect_lines_with_prefix(m, order + HOLY_ORDER_ABANDON_EFFECT, scope.address(), prefix.as_bytes())?;
            body.extend_from_slice(b"\n\n");
            body.extend_from_slice(
                localized(
                    m,
                    c"CONFIRM_ABANDON_HOLY_ORDER",
                    [(c"NAME", Value::Text(order_name.as_bytes())), (c"TYPE", Value::Text(&order_type)), (c"EFFECT", Value::Text(effect.as_bytes()))],
                )?
                .as_bytes(),
            );
        }
    }
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRABANDONSTATEITLE", [])?, text(body)?))
}

pub(in crate::domain) fn concentrate(m: &Memory, runtime_area: usize, area_name: &[u8], actor: Tag, owner: Tag) -> GResult<ConfirmPrompt> {
    let mut total_stolen = 0i32;
    let mut total_gained = 0i32;
    let mut subject_stolen = Vec::<(Tag, i32)>::new();
    if runtime_area != 0 {
        let head = game_heap::new(m, 0x60)?;
        m.write(head, &head.to_ne_bytes())?;
        m.write(head + 8, &head.to_ne_bytes())?;
        let mut stolen = [0x3f800000usize, head, 0, 0, 0, 0, 7, 8];
        let mut gained = [0usize; 9];
        let run = (|| -> GResult<()> {
            INIT_HASH_BUCKETS.call(m, [&raw mut stolen[3] as usize, 0x10, head])?;
            INIT_CONCENTRATE_GAINED.call(m, [&raw mut gained as usize])?;
            let result = (|| -> GResult<()> {
                CONCENTRATE_CALC.call(m, [runtime_area, actor.0 as usize, owner.0 as usize, 0, 0, &raw mut stolen as usize, &raw mut gained as usize, 0])?;
                total_gained = gained[0] as i32;
                let mut node = m.ptr(head)?;
                let mut guard = 0usize;
                while node != 0 && node != head && guard < 1024 {
                    guard += 1;
                    let tag = Tag(m.u64(node + 0x10)?);
                    let amt = m.i32(node + 0x18)?;
                    total_stolen = total_stolen.wrapping_add(amt);
                    if tag.index() != actor.index() {
                        subject_stolen.push((tag, amt));
                    }
                    node = m.ptr(node)?;
                }
                Ok(())
            })();
            let _ = FREE_HASH_BUCKETS.target().call(m, [&raw mut gained[4] as usize]);
            let _ = FREE_GAINED_NODES.call(m, [&raw mut gained[2] as usize]);
            result
        })();
        let _ = FREE_HASH_BUCKETS.target().call(m, [&raw mut stolen[3] as usize]);
        let _ = FREE_STOLEN_NODES.call(m, [&raw mut stolen[1] as usize]);
        run?;
    }
    let dev_str = (total_stolen / 1000).to_string();
    let gained_str = (total_gained / 1000).to_string();
    let mut body = localized(
        m,
        c"CONFIRM_CONSOLIDATE_DEVELOPMENT_TEXT",
        [(c"NAME", Value::Text(area_name)), (c"DEVELOPMENT", Value::Text(dev_str.as_bytes())), (c"DEVGAINED", Value::Text(gained_str.as_bytes()))],
    )?
    .into_bytes();
    if !subject_stolen.is_empty() {
        let ld_rate = i64::from(m.i32(m.at(CONCENTRATE_LIBERTY_DESIRE))?);
        let db = m.ptr(m.at(OPINION_MODIFIERS_GLOBAL))?;
        let op_mod = if db != 0 { m.ptr(db + CONCENTRATE_OPINION_MOD)? } else { 0 };
        let op_rate = i64::from(if op_mod != 0 { m.i32(op_mod + OpinionModifierType::OPINION_CHANGE)? } else { 0 }.wrapping_mul(1000));
        body.push(b'\n');
        body.extend_from_slice(localized(m, c"CONFIRM_CONSOLIDATE_DEVELOPMENT_SUBJECT", [])?.as_bytes());
        body.extend_from_slice(b"\n\n");
        for (subject, amt) in subject_stolen {
            let subject_name = details::country_name(m, subject)?;
            let ld = (((i64::from(amt) * ld_rate) / 1000) / 1000) as i32;
            let op = (((i64::from(amt) * op_rate) / 1000) / 1000) as i32;
            body.extend_from_slice(
                localized(
                    m,
                    c"CONFIRM_CONSOLIDATE_DEVELOPMENT_SUBJECT_EFFECT",
                    [(c"SUBJECT", Value::Text(&subject_name)), (c"LIBERTYDESIRE", Value::Integer(ld)), (c"OPINION", Value::Integer(op))],
                )?
                .as_bytes(),
            );
            body.extend_from_slice(b"\n\n");
        }
    }
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRM_CONSOLIDATE_DEVELOPMENT_TITLE", [])?, text(body)?))
}

pub(in crate::domain) fn centralize(m: &Memory, country: Country, state_addr: usize, area_name: &[u8]) -> GResult<ConfirmPrompt> {
    let state_of = localized(m, c"STATE_OF", [(c"NAME", Value::Text(area_name))])?;
    let title = localized(m, c"CONFIRM_CENTRALIZE_STATE", [(c"STATE", Value::Text(state_of.as_bytes()))])?;
    let cap_addr = STATE_CAPITAL.call(m, [state_addr])?;
    let cap_name = match Province::from_addr(cap_addr).map(|p| p.geometry(m)).transpose()?.flatten() {
        Some(g) => game_string::read(m, g.addr() + ProvinceGeometry::NAME)?,
        None => Vec::new(),
    };
    let power_cost = if cap_addr == 0 { 0 } else { state::POWER_PRICE.target().call(m, [country.addr(), cap_addr])? as i32 };
    let mut reform_cost = 0i32;
    if cap_addr != 0 {
        state::REFORM_PRICE.target().call(m, [country.addr(), &raw mut reform_cost as usize, cap_addr])?;
    }
    let body = localized(
        m,
        c"CONFIRM_CENTRALIZE_STATE_TEXT",
        [
            (c"COST", Value::Fixed(reform_cost)),
            (c"STATE", Value::Text(state_of.as_bytes())),
            (c"PROVINCE", Value::Text(&cap_name)),
            (c"REDUCTION", Value::Fixed(m.i32(m.at(state::REDUCTION))?)),
            (c"YEARS", Value::Fixed(m.i32(m.at(state::YEARS))?)),
            (c"POWER_COST", Value::Integer(power_cost)),
        ],
    )?;
    Ok(ConfirmPrompt::new(title, body))
}

pub(in crate::domain) fn core_all_state(
    m: &Memory,
    area_name: &[u8],
    candidates_addr: usize,
    count: i32,
    eligible: i32,
    total_cost: i32,
) -> GResult<ConfirmPrompt> {
    let title = localized(m, c"CONFIRM_CORE_ALL_TITLE", [(c"NAME", Value::Text(area_name))])?;
    let (_, provs) = game_string::written(m, |out| FORMAT_PROVINCE_LIST.call(m, [out, candidates_addr]))?;
    let body = localized(
        m,
        c"CONFIRM_CORE_ALL_TITLE_TEXT",
        [(c"COST", Value::Integer(total_cost)), (c"COUNT", Value::Integer(count)), (c"TOTAL", Value::Integer(eligible)), (c"PROVS", Value::Text(&provs))],
    )?;
    Ok(ConfirmPrompt::new(title, body))
}

pub(in crate::domain) fn edict(m: &Memory, area_name: &[u8], edict: Option<EdictDefinition>) -> GResult<ConfirmPrompt> {
    let title = localized(m, c"CONFIRSTATEEDICT", [])?;
    let body = match edict {
        None => localized(m, c"CONFIRSTATEEDICT_TEXT_N", [])?,
        Some(def) => {
            let edict_name = details::name(m, &def.key().key(m)?)?;
            let state_of = localized(m, c"STATE_OF", [(c"NAME", Value::Text(area_name))])?;
            let set = def.addr() + state::EDICT_EFFECT;
            let method = m.vslot(set, crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT)?;
            let (_, effect) = game_string::written(m, |out| m.call(method, &[set, out, 0, 0, 1, RouteOptions::NO_TAG as usize, 0]))?;
            let duration = m.i32(m.at(EDICT_DURATION_MONTHS))?.to_string();
            let raw_inc = m.i32(m.at(EDICT_MAINT_INCREASE))?;
            let (_, increase) = game_string::written(m, |out| crate::domain::foreign::PERCENTAGE.call(m, [out, &raw const raw_inc as usize, 2, 0, 1]))?;
            localized(
                m,
                c"CONFIRSTATEEDICT_TEXT",
                [
                    (c"EDICT", Value::Text(edict_name.as_bytes())),
                    (c"STATE", Value::Text(state_of.as_bytes())),
                    (c"EFFECT", Value::Text(&effect)),
                    (c"DURATION", Value::Text(duration.as_bytes())),
                    (c"INCREASE", Value::Text(&increase)),
                ],
            )?
        }
    };
    Ok(ConfirmPrompt::viewport_half_origin(title, body))
}

pub(super) fn metropolitan(m: &Memory, effect: &[u8]) -> GResult<ConfirmPrompt> {
    Ok(ConfirmPrompt::new(
        localized(m, c"CONFIRCONSECRATEPATRIARCh", [])?,
        localized(m, c"CONFIRCONSECRATEPATRIARCH_TEXT", [(c"EFFECT", Value::Text(effect))])?,
    ))
}

pub(super) fn pasha(m: &Memory, state_addr: usize, area_name: &[u8], appointed: bool) -> GResult<ConfirmPrompt> {
    let state_of = localized(m, c"STATE_OF", [(c"NAME", Value::Text(area_name))])?;
    let (_, effect) = game_string::written(m, |out| PASHA_STATE_EFFECT.call(m, [state_addr, out, usize::from(!appointed)]))?;
    let (title_key, body_key) = if appointed { (c"CONFIRMREMOVEPASHA", c"CONFIRMREMOVEPASHA_TEXT") } else { (c"CONFIRMADDPASHA", c"CONFIRMADDPASHA_TEXT") };
    Ok(ConfirmPrompt::new(
        localized(m, title_key, [])?,
        localized(m, body_key, [(c"STATE", Value::Text(state_of.as_bytes())), (c"EFFECT", Value::Text(&effect))])?,
    ))
}

pub(super) fn holy_order(m: &Memory, order: usize, label: &[u8], area_name: &[u8], benefits: &[u8]) -> GResult<ConfirmPrompt> {
    let (_, order_type) = game_string::written(m, |out| HOLY_ORDER_TYPE_TITLE.call(m, [order, out]))?;
    let state_of = localized(m, c"STATE_OF", [(c"NAME", Value::Text(area_name))])?;
    let title = localized(m, c"CONFIRM_ESTABLISH_HOLY_ORDER", [(c"TYPE", Value::Text(&order_type))])?;
    let body = localized(
        m,
        c"CONFIRM_ESTABLISH_HOLY_ORDER_DESC",
        [
            (c"ORDER", Value::Text(label)),
            (c"TYPE", Value::Text(&order_type)),
            (c"STATE", Value::Text(state_of.as_bytes())),
            (c"EFFECTS", Value::Text(benefits)),
        ],
    )?;
    Ok(ConfirmPrompt::country_message(title, body))
}

pub(super) fn infrastructure(m: &Memory, page: &Page, expand: bool, cost: i32, modifiers_desc: &[u8]) -> GResult<ConfirmPrompt> {
    if expand {
        let mut body = localized(m, c"EXPAND_INFRASTRUCTURE_COST_TOOLTIP", [(c"POWER_COST", Value::Integer(cost))])?.into_bytes();
        if !body.is_empty() && !body.ends_with(b"\n") {
            body.push(b'\n');
        }
        body.extend_from_slice(
            localized(m, c"EXPAND_INFRASTRUCTURE_DESC", [(c"NAME", Value::Text(details::province_name(page))), (c"MODIFIERS", Value::Text(modifiers_desc))])?
                .as_bytes(),
        );
        Ok(ConfirmPrompt::country_message(localized(m, c"EXPAND_INFRASTRUCTURE", [])?, text(body)?))
    } else {
        let body =
            localized(m, c"REDUCE_INFRASTRUCTURE_DESC", [(c"NAME", Value::Text(details::province_name(page))), (c"MODIFIERS", Value::Text(modifiers_desc))])?;
        Ok(ConfirmPrompt::country_message(localized(m, c"REDUCE_INFRASTRUCTURE", [])?, body))
    }
}

pub(super) fn move_capital_or_port(m: &Memory, p: Province, page: &Page, port: bool) -> GResult<ConfirmPrompt> {
    let (category, skill, title_key, body_key, cost_key) = if port {
        (28, 1, c"CONFIRMOVETRADEPORTTITLE", c"CONFIRMMOVETRADEPORTTEXT", c"CONFIRM_TRADE_COST")
    } else {
        (16, 0, c"CONFIRMOVECAPITALTITLE", c"CONFIRMMOVECAPITALTEXT", c"CONFIRM_CAP_COST")
    };
    let mut body = localized(m, body_key, [(c"PROV", Value::Text(details::province_name(page)))])?.into_bytes();
    if !body.is_empty() && !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    let cost = Spending::about_province(m, category, p.addr(), skill)?.cost(m, page.actor)?.to_string();
    body.extend_from_slice(localized(m, cost_key, [(c"AMOUNT", Value::Text(cost.as_bytes()))])?.as_bytes());
    Ok(ConfirmPrompt::new(localized(m, title_key, [])?, text(body)?))
}

pub(super) fn seat(m: &Memory, ctx: &Ctx, p: Province, page: &Page, parliament: usize, remove: bool) -> GResult<ConfirmPrompt> {
    let (_, parl_name) = game_string::written(m, |out| crate::domain::mechanics::PARLIAMENT_NAME.call(m, [parliament, out]))?;
    let statics = STATIC_MODIFIERS.call(m, [])?;
    let eff = describe(m, m.ptr(statics + PARLIAMENT_SEAT_MODIFIER)?, Tag(RouteOptions::NO_TAG))?;
    let (title_key, body_key) = if remove {
        (c"CONFIRM_REMOVE_SEAT_IN_PARLIAMENT_TITLE", c"CONFIRM_REMOVE_SEAT_IN_PARLIAMENT_TEXT")
    } else {
        (c"CONFIRADDSEATINPARLIAMENTITLE", c"CONFIRMADDSEATINPARLIAMENTTEXT")
    };
    let title = localized(m, title_key, [(c"NAME", Value::Text(&parl_name))])?;
    let mut body =
        localized(m, body_key, [(c"PROV", Value::Text(details::province_name(page))), (c"EFF", Value::Text(&eff)), (c"NAME", Value::Text(&parl_name))])?
            .into_bytes();
    if !remove {
        if let Some(age) = ctx.world.age(m)? {
            let mut change = 0i32;
            let scale = 1000i32;
            body = game_string::with_string(m, &body, |out| {
                crate::domain::internal::stability::ABSOLUTISM
                    .call(m, [age.addr(), &raw mut change as usize, PARLIAMENT_SEAT_TOKEN, ctx.country.addr(), p.addr(), &raw const scale as usize, out])?;
                game_string::read(m, out)
            })?;
        }
    }
    Ok(ConfirmPrompt::new(title, text(body)?))
}

pub(super) fn stop_core(m: &Memory, page: &Page) -> GResult<ConfirmPrompt> {
    Ok(ConfirmPrompt::new(
        localized(m, c"CONFIRMCANCELMAKECORE", [])?,
        localized(m, c"CONFIRMCANCELMAKECOREDESC", [(c"PROV", Value::Text(details::province_name(page)))])?,
    ))
}

pub(super) fn stop_conversion(m: &Memory, page: &Page) -> GResult<ConfirmPrompt> {
    Ok(ConfirmPrompt::new(
        localized(m, c"CONFIRMCANCELCHANGECULTURE", [])?,
        localized(m, c"CONFIRMCANCELCHANGECULTUREDESC", [(c"PROV", Value::Text(details::province_name(page)))])?,
    ))
}

pub(in crate::domain) fn missionary(m: &Memory, country: Country, p: Province, prov_name: &[u8], recall: bool) -> GResult<ConfirmPrompt> {
    if recall {
        return Ok(ConfirmPrompt::new(
            localized(m, c"CONFIRMCANCELMISSIONTITLE", [])?,
            localized(m, c"CONFIRMCANCELMISSIONTEXT", [(c"PROV", Value::Text(prov_name))])?,
        ));
    }
    let mut upkeep = 0i32;
    crate::domain::internal::missionaries::UPKEEP.call(m, [country.addr(), &raw mut upkeep as usize, p.addr()])?;
    let monthly = ((i64::from(upkeep) * i64::from(country.missionary_maintenance(m)?) / 1000) as i32) / 12;
    let cost = localized(m, c"CONFIRMMISSION_MAINTENANCE_COST", [(c"COST", Value::Fixed(monthly))])?;
    let mut duration = 0i32;
    let (_, mut body) = game_string::written(m, |out| {
        game_string::append_checked(m, out, cost.as_bytes())?;
        game_string::append_checked(m, out, b" ")?;
        society::DURATION.target().call(m, [country.addr(), &raw mut duration as usize, p.addr(), out, 0])
    })?;
    body.extend_from_slice(localized(m, c"CONFIRMMISSIONTEXT", [(c"PROV", Value::Text(prov_name))])?.as_bytes());
    body.push(b' ');
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMMISSIONTITLE", [])?, text(body)?))
}

pub(super) fn build_building(m: &Memory, ctx: &Ctx, p: Province, page: &Page, b: Building, raw_name: &[u8], price: i32) -> GResult<ConfirmPrompt> {
    let owner_country = crate::country(m, ctx, page.owner)?;
    let mut body =
        localized(m, c"CONFIRMBUILDTEXTLEDGER", [(c"BUILDING", Value::Text(raw_name)), (c"PROVINCE", Value::Text(details::province_name(page)))])?.into_bytes();
    body.push(b'\n');
    let rounded_price = (((price as f32 / 1000.0) * 1000.0 + 0.5).floor()) as i32;
    let amount = reads::decimal(rounded_price, 2);
    let days = (BUILDING_BUILD_DAYS.call(m, [ctx.country.addr(), b.addr(), p.addr()])? as i32).to_string();
    body.extend_from_slice(localized(m, c"BUILDING_COST2", [(c"AMOUNT", Value::Text(amount.as_bytes())), (c"TIME", Value::Text(days.as_bytes()))])?.as_bytes());
    if m.u8(b.addr() + BUILDING_HAS_MAINT)? != 0 {
        let mut maint = 0i32;
        BUILDING_MONTHLY_MAINT.call(m, [p.addr(), &raw mut maint as usize, b.addr(), 0])?;
        let maint_str = reads::decimal(maint, 2);
        body.push(b'\n');
        body.extend_from_slice(localized(m, c"BUILDING_MAINTENANCE_COST", [(c"AMOUNT", Value::Text(maint_str.as_bytes()))])?.as_bytes());
    }
    let (_, details) =
        game_string::written(m, |out| crate::domain::development::BUILDING_DETAILS.call(m, [b.addr(), out, 0, 0, p.addr(), owner_country.addr(), 1, 1, 0]))?;
    body.push(b'\n');
    body.extend_from_slice(&details);
    if !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMBUILDTITLE", [])?, text(body)?))
}

pub(super) fn exploit(m: &Memory, tip: &[u8]) -> GResult<ConfirmPrompt> {
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRM_EXPLOIT", [])?, text(tip)?))
}

pub(super) fn raze(m: &Memory, delayed: &[u8]) -> GResult<ConfirmPrompt> {
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRM_RAZE_TITLE", [])?, text(delayed)?))
}

pub(super) fn empire(m: &Memory, ctx: &Ctx, p: Province, page: &Page, leave: bool) -> GResult<ConfirmPrompt> {
    if leave {
        let (ruler_title, ruler_name) = if let Some(ruler) = ctx.country.ruler(m)? {
            let (_, title) = game_string::written(m, |out| crate::domain::mechanics::RULER_TITLE.call(m, [ctx.country.addr(), out, ruler.addr()]))?;
            let name = if crate::domain::dialogs::names::INTERREGNUM.call(m, [ruler.addr()])? as u8 != 0 {
                localized(m, c"INTERREGNUM", [])?.into_bytes()
            } else {
                game_string::read(m, ruler.addr() + RULER_NAME_OFFSET)?
            };
            (title, name)
        } else {
            (Vec::new(), Vec::new())
        };
        let body = localized(
            m,
            c"CONFIRMLEAVEHRETEXT",
            [(c"PROV", Value::Text(details::province_name(page))), (c"TITLE", Value::Text(&ruler_title)), (c"MONARCHNAME", Value::Text(&ruler_name))],
        )?;
        return Ok(ConfirmPrompt::new(localized(m, c"CONFIRMLEAVEHRE", [])?, body));
    }
    let mut body = localized(m, c"CONFIRMJOINHRETEXT", [(c"PROV", Value::Text(details::province_name(page)))])?.into_bytes();
    if ctx.country.capital(m)? == Some(p) {
        body.extend_from_slice(b"\n\n");
        let reforms = crate::domain::REFORMS.target().call(m, [ctx.country.addr()])?;
        let warn = m.i32(ctx.country.addr() + COUNTRY_GOV_RANK)? >= 2
            && (reforms == 0 || FIXED_GOVERNMENT_RANK.call(m, [reforms])? as i32 == 0)
            && SETTING.call(m, [m.at(crate::domain::development::DLC_RANK)])? as u8 != 0;
        if warn {
            let rank1 = localized(m, c"RANK_1", [])?;
            body.extend_from_slice(localized(m, c"CONFIRMJOINHREWOULDMEMBERWARN", [(c"RANK", Value::Text(rank1.as_bytes()))])?.as_bytes());
        } else {
            body.extend_from_slice(localized(m, c"CONFIRMJOINHREWOULDMEMBER", [])?.as_bytes());
        }
    }
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMJOINHRE", [])?, text(body)?))
}

pub(super) fn sortie(m: &Memory, p: Province, page: &Page) -> GResult<ConfirmPrompt> {
    let mut body = localized(m, c"CONFIRMSORTIESTEXT", [(c"PROV", Value::Text(details::province_name(page)))])?.into_bytes();
    body.push(b'\n');
    let cost = Spending::about_province(m, 30, p.addr(), 2)?.cost(m, page.actor)?;
    body.extend_from_slice(localized(m, c"SORTIES_DESC", [(c"COST", Value::Integer(cost))])?.as_bytes());
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRMSORTIES", [])?, text(body)?))
}

pub(super) fn frontier(m: &Memory, effect: &[u8]) -> GResult<ConfirmPrompt> {
    Ok(ConfirmPrompt::country_message(
        localized(m, c"CONFIRSIBERIANFRONTIER", [])?,
        localized(m, c"CONFIRSIBERIANFRONTIER_TEXT", [(c"EFFECT", Value::Text(effect))])?,
    ))
}

fn scaled_company_modifier(m: &Memory, source: usize, factor: i32) -> GResult<Vec<u8>> {
    if source == 0 {
        return Ok(Vec::new());
    }
    #[repr(align(16))]
    struct Storage([u8; 0x180]);
    let mut storage = Storage([0; 0x180]);
    let at = storage.0.as_mut_ptr() as usize;
    society::COPY_SET.target().call(m, [at, source])?;
    let result = (|| -> GResult<Vec<u8>> {
        tribal::SCALE_SET.target().call(m, [at, &raw const factor as usize])?;
        let scale = 1000i32;
        let method = m.vslot(at, 0x58)?;
        Ok(game_string::written(m, |out| m.call(method, &[at, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0, &raw const scale as usize]))?.1)
    })();
    let _ = society::DROP_SET.target().call(m, [at]);
    result
}

pub(super) fn trade_company(m: &Memory, ctx: &Ctx, p: Province, page: &Page, leave: bool) -> GResult<ConfirmPrompt> {
    let prov_name = details::province_name(page);
    let region = m.ptr(p.addr() + companies::PROVINCE_REGION)?;
    let actor = page.actor.0 as usize;
    if leave {
        let company = if region != 0 && controls::MEMBER.target().call(m, [region, actor])? as u8 != 0 {
            game_string::read(m, controls::COMPANY.target().call(m, [region, actor])?)?
        } else if region != 0 {
            companies::region_name(m, region)?
        } else {
            Vec::new()
        };
        let mut body =
            localized(m, c"CONFIRM_LEAVE_TRADE_COMPANY_DESC", [(c"PROVINCE", Value::Text(prov_name)), (c"COMPANY", Value::Text(&company))])?.into_bytes();
        let mut end = ctx.date;
        ADD_MONTHS.call(m, [&raw mut end as usize, m.i32(m.at(companies::MONTHS))? as usize])?;
        let (_, date) = game_string::written(m, |out| companies::DATE.target().call(m, [&raw const end as usize, out, 0]))?;
        let changes = companies::effects(m, false)?;
        body.push(b'\n');
        body.extend_from_slice(localized(m, c"TRADE_COMPANY_PENALTY", [(c"DATE", Value::Text(&date)), (c"EFFECT", Value::Text(&changes))])?.as_bytes());
        if SETTING.call(m, [m.at(DHARMA)])? as u8 != 0 {
            body.extend(game_string::written(m, |out| PROVINCE_TC_INVESTMENTS_LOST.call(m, [actor, p.addr(), out]))?.1);
        }
        return Ok(ConfirmPrompt::new(localized(m, c"CONFIRM_LEAVE_TRADE_COMPANY_TITLE", [])?, text(body)?));
    }
    let mut body = if region != 0 && controls::MEMBER.target().call(m, [region, actor])? as u8 != 0 {
        let company = game_string::read(m, controls::COMPANY.target().call(m, [region, actor])?)?;
        localized(m, c"CONFIRM_JOIN_TRADE_COMPANY_DESC", [(c"PROVINCE", Value::Text(prov_name)), (c"COMPANY", Value::Text(&company))])?
    } else {
        let reg_name = if region != 0 { companies::region_name(m, region)? } else { Vec::new() };
        localized(m, c"CONFIRM_JOIN_TRADE_COMPANY_DESC_NEW", [(c"PROVINCE", Value::Text(prov_name)), (c"REGION", Value::Text(&reg_name))])?
    }
    .into_bytes();
    let db = STATIC_MODIFIERS.call(m, [])?;
    body.extend_from_slice(b"\n\n");
    body.extend_from_slice(&describe(m, m.ptr(db + companies::JOIN[0])?, Tag(RouteOptions::NO_TAG))?);
    let autonomy =
        m.i32(p.addr() + Province::LOCAL_AUTONOMY)?.max(m.i32(p.addr() + Province::AUTONOMY_FLOOR)?).min(m.i32(p.addr() + Province::AUTONOMY_CEILING)?);
    let scaled_autonomy = ((i64::from(autonomy) * 1000) / 100_000) as i32;
    body.extend_from_slice(b"\n\n");
    body.extend_from_slice(localized(m, c"TRADE_COMPANY_AUTONOMY_MODIFIERS", [(c"AUTONOMY", Value::Fixed(scaled_autonomy))])?.as_bytes());
    for offset in [companies::JOIN[1], companies::JOIN[2]] {
        let lines = scaled_company_modifier(m, m.ptr(db + offset)?, scaled_autonomy)?;
        if !lines.is_empty() {
            if !body.ends_with(b"\n") {
                body.push(b'\n');
            }
            body.extend_from_slice(&lines);
        }
    }
    Ok(ConfirmPrompt::new(localized(m, c"CONFIRM_JOIN_TRADE_COMPANY_TITLE", [])?, text(body)?))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refund_uses_unrounded_progress_and_includes_the_last_full_refund_day() {
        assert_eq!(refund(500, 500), 1000);
        assert_eq!(refund(501, 500), 500);
    }
}
