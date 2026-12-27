use super::*;
use crate::domain::dialogs::hover::topbar::describe;
use crate::domain::{development, internal::expansion::PROVOKE_DLC, CheckedCall, ConfirmPrompt};
use crate::economy::{localized as substitute, Value};
use curia::Side;
use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions};
use eu4_harmony_core_native::objects::{Person, Religion};

const INDULGENCE_HEADER: GameFunction<3> = GameFunction::at(0xdbe2d0);
const PICK_GOLDEN_BULL_CHECK: GameFunction<3> = GameFunction::at(0xdbf5e0);
const PAPAL_ACTION_TIP: GameFunction<2> = GameFunction::at(0x12c7aa0);
const GOLDEN_BULL_ENTRY_TIP: GameFunction<2> = GameFunction::at(0x12c5b20);
const CHANCE_PERCENT: GameFunction<4> = GameFunction::at(0x14bc620);
use curia::{CONTROLLER_MODIFIER, HAS_BENEFITS};
const ACTION_OFFSET: usize = 0x18;
const BULL_OFFSET: usize = 0x60;
const PAPAL_TAG: usize = 0x58;
const CRUSADE: usize = 0xd8;
const CONCESSIONS: usize = 0x40;
const CONCESSION_KEY: usize = 0x10;
const CONCESSION_INDEX: usize = 0x30;
const PICKS: usize = 0x98;
const TITHE_LOW: usize = 0x233e658;
const TITHE_MEDIUM: usize = 0x233e654;
const TITHE_HIGH: usize = 0x233e5b4;
const TITHE_FULL: usize = 0x233e5b0;
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x12d3aaa, "e8 91 01 43 00", "Curia treasury fixed precision");
static INVEST_HEADER: CheckedCall<4> = CheckedCall::direct(0x12d21e4, "e8 27 27 00 00", "Papal investment amount and modified cost");
static BULL_COST: CheckedCall<4> = CheckedCall::direct(0x12d3e70, "e8 5b 9f f1 fe", "Golden bull price with a fixed-point localisation value");
static CAN_APPOINT: CheckedCall<4> = CheckedCall::direct(0x12d3ef3, "e8 e8 8c ae ff", "Papal cardinal appointment eligibility");
static CAN_PAY: CheckedCall<5> = CheckedCall::direct(0x12d3f10, "e8 7b 97 ae ff", "Papal cardinal appointment cost check");
static APPOINT_COST: CheckedCall<5> = CheckedCall::direct(0x12d16d9, "e8 f2 ba ae ff", "Cardinal cost and breakdown");
static APPOINT_DESC: CheckedCall<4> = CheckedCall::direct(0x12cbe0f, "e8 bc 86 00 00", "Cardinal appointment confirmation");
static APPOINT_WHY: CheckedCall<6> = CheckedCall::direct(0x12d18ae, "e8 0d 90 c4 ff", "Cardinal cost explanation");
static COUNCIL_DESC: CheckedCall<6> = CheckedCall::direct(0x12cc3b2, "e8 69 82 00 00", "Ecumenical council cost and investment");
static INDULGENCE_DESC: CheckedCall<10> = CheckedCall::direct(0x12cb9b6, "e8 75 59 af ff", "Indulgence confirmation");
static POSITION: CheckedCall<3> = CheckedCall::direct(0x12d1307, "e8 44 e1 13 ff", "Council position eligibility");
static SUPPORTERS: CheckedCall<3> = CheckedCall::direct(0x12d2ba7, "e8 94 35 ff fe", "Countries supporting a council position");
static CONCESSION: CheckedCall<4> = CheckedCall::direct(0x12c8d1b, "e8 40 6a 14 ff", "Council concession requirements");
static CONCESSION_PRICE: CheckedCall<5> = CheckedCall::direct(0x12c94f2, "e8 39 72 af ff", "Council concession price for a side");
static INFLUENCE: CheckedCall<4> = CheckedCall::direct(0x12d1e5e, "e8 ad ff 08 ff", "Papal influence gain and modifiers");
static TITHE: CheckedCall<3> = CheckedCall::direct(0x12d2f35, "e8 86 db ae ff", "Estimated monthly tithe and contributors");
static CRUSADE_DATE: CheckedCall<3> = CheckedCall::direct(0x12d1edf, "e8 4c 39 41 ff", "Crusade expiration date");
static MODIFIER_DB: CheckedCall<0> = CheckedCall::direct(0x12d1f82, "e8 b9 dc a5 ff", "Crusader modifier database");
static MODIFIER: CheckedCall<2> = CheckedCall::direct(0x12d1fa3, "e8 38 06 58 ff", "Look up the crusader modifier");
static CRUSADER: CheckedCall<7> = CheckedCall::direct(0x12d1fde, "e8 bd 5d 61 ff", "Crusader effects");
static INTERREGNUM: CheckedCall<1> = CheckedCall::direct(0x12c622b, "e8 b0 8f 78 ff", "Check the pope for an interregnum");
static POPE_TITLE: CheckedCall<3> = CheckedCall::direct(0x12c62cd, "e8 fe f7 04 ff", "Papal ruler title");
static BULL_EFFECTS: CheckedCall<2> = CheckedCall::direct(0x12c63e3, "e8 68 aa 51 ff", "Golden bull effects");
static BULL_DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x12d2897, "e8 84 23 ff ff", "Golden bull description");
static INDENT: CheckedCall<3> = CheckedCall::direct(0x12d293e, "e8 5d 29 43 00", "Indent a possible golden bull's effects");
static CANDIDATES: CheckedCall<4> = CheckedCall::direct(0x12d33a9, "e8 62 4a 77 ff", "Next cardinal candidates");
static CLEAR_CANDIDATES: CheckedCall<1> = CheckedCall::direct(0x12d3739, "e8 e2 15 14 ff", "Release the cardinal candidate list");

const TITHE_SHARE: usize = 0x233e5a8;
const INDULGENCE_DURATION: usize = 0x233e5bc;
const INDULGENCE_MODIFIER: usize = 0x60;
const INFLUENCE_GAIN: usize = 0x86;
const EXCOMMUNICATED: usize = 0x28a8;
const POSITIONS: usize = 0x30;
const COUNTRY_POSITION: usize = 0xf54;
const HARSH_SUPPORT: usize = 0xa8;
const CONCILIATORY_SUPPORT: usize = 0xc0;
const CARDINAL_COUNT: usize = 0x2000;
const HARSH_EFFECT: usize = 0x38;
const CONCILIATORY_EFFECT: usize = 0x1a8;
const DESIRE_SCALE: usize = 0xe8;
const CRUSADE_START: usize = 0xe0;
const CRUSADE_YEARS: usize = 0x233fb18;
const CANDIDATE_LIMIT: usize = 0x233e66c;
const NEXT: usize = 0x20;
const PROVINCE: usize = 0x10;
const SCORE: usize = 0x14;

pub(super) fn points() -> Vec<Point> {
    vec![
        DECIMAL.point(),
        INVEST_HEADER.point(),
        BULL_COST.point(),
        CAN_APPOINT.point(),
        CAN_PAY.point(),
        APPOINT_COST.point(),
        APPOINT_DESC.point(),
        APPOINT_WHY.point(),
        COUNCIL_DESC.point(),
        INDULGENCE_DESC.point(),
        POSITION.point(),
        SUPPORTERS.point(),
        CONCESSION.point(),
        CONCESSION_PRICE.point(),
        INFLUENCE.point(),
        TITHE.point(),
        CRUSADE_DATE.point(),
        MODIFIER_DB.point(),
        MODIFIER.point(),
        CRUSADER.point(),
        INTERREGNUM.point(),
        POPE_TITLE.point(),
        BULL_EFFECTS.point(),
        BULL_DESCRIPTION.point(),
        INDENT.point(),
        CANDIDATES.point(),
        CLEAR_CANDIDATES.point(),
        Point::keep(0x12d0f07, "48 63 05 9a d6 06 01", "Share paid into the curia").uses(&[TITHE_SHARE]),
        Point::keep(0x12cb764, "f7 2d 52 2e 07 01", "Indulgence duration").uses(&[INDULGENCE_DURATION]),
        Point::keep(0x12cb77d, "4c 8b 40 60", "Indulgence modifier").uses(&[INDULGENCE_MODIFIER]),
        Point::keep(0x12cb7a6, "81 38 86 00 00 00", "Indulgence yearly influence").uses(&[INFLUENCE_GAIN]),
        Point::keep(0x12cba4a, "80 b9 a8 28 00 00 00", "Excommunication when buying indulgence").uses(&[EXCOMMUNICATED]),
        Point::keep(0x12cb201, "48 8b 41 30 48 8b 48 10", "Harsh position modifier").uses(&[POSITIONS, Side::Harsh as usize * 8]),
        Point::keep(0x12cb4b1, "48 8b 41 30 48 8b 48 08", "Conciliatory position modifier").uses(&[POSITIONS, Side::Conciliatory as usize * 8]),
        Point::keep(0x12d12fe, "ba 01 00 00 00", "Conciliatory council position").uses(&[Side::Conciliatory as usize]),
        Point::keep(0x12d142a, "ba 02 00 00 00", "Harsh council position").uses(&[Side::Harsh as usize]),
        Point::keep(0x12d14c7, "48 8b 41 30 48 8b 08", "Neutral council modifier").uses(&[POSITIONS]),
        Point::keep(0x12d1511, "83 b9 54 0f 00 00 00", "Current council position").uses(&[COUNTRY_POSITION]),
        Point::keep(0x12cf808, "49 8b bd a8 00 00 00 4d 8b a5 b0 00 00 00", "Harsh supporters").uses(&[HARSH_SUPPORT, HARSH_SUPPORT + 8]),
        Point::keep(0x12cfd3e, "48 8b b9 c0 00 00 00 4c 8b a1 c8 00 00 00", "Conciliatory supporters").uses(&[CONCILIATORY_SUPPORT, CONCILIATORY_SUPPORT + 8]),
        Point::keep(0x12d2c8e, "44 03 81 00 20 00 00", "Cardinals represented by a supporter").uses(&[CARDINAL_COUNT]),
        Point::keep(0x12c8b61, "bb 38 00 00 00 b8 a8 01 00 00", "Concession modifiers by side").uses(&[HARSH_EFFECT, CONCILIATORY_EFFECT]),
        Point::keep(0x12c8b9f, "ff 50 50", "Describe a council concession's effects"),
        Point::keep(0x12c8bab, "ff 52 40", "Name a council concession"),
        Point::keep(0x12d0e1a, "8b 86 e8 00 00 00", "Reform desire multiplier").uses(&[DESIRE_SCALE]),
        Point::keep(0x12d1eba, "69 05 54 dc 06 01 38 22 00 00 03 86 e0 00 00 00", "Crusade end date").uses(&[CRUSADE_YEARS, CRUSADE_START]),
        Point::keep(0x12c62c2, "4c 8b 81 80 12 00 00", "Papal ruler").uses(&[Country::RULER]),
        Point::keep(0x12c623b, "48 83 7f 38 00", "Pope's given name length").uses(&[Person::GIVEN_NAME + game_string::SIZE]),
        Point::keep(0x12c620a, "48 81 c6 b0 00 00 00", "Golden bull religion name").uses(&[Religion::NAME]),
        Point::keep(0x12d3397, "44 8b 05 ce b2 06 01", "Maximum candidate count").uses(&[CANDIDATE_LIMIT]),
        Point::keep(0xa47e47, "48 c7 02 00 00 00 00 48 c7 42 08 00 00 00 00 c7 42 10 00 00 00 00 c6 42 14 00", "Cardinal candidate list header"),
        Point::keep(0x12d33e3, "48 8b 7f 20 48 63 48 10", "Next candidate and province").uses(&[NEXT, PROVINCE]),
        Point::keep(0x12d33ca, "69 50 14 e8 03 00 00", "Cardinal candidate score").uses(&[SCORE]),
        Point::keep(0x12d345d, "49 8b 8d 68 04 00 00", "Cardinal candidate owner").uses(&[Province::OWNER]),
        Point::keep(0x12d3486, "4d 8b 7d 28 49 83 c7 10", "Cardinal candidate province name").uses(&[Province::GEOMETRY, ProvinceGeometry::NAME]),
        Point::keep(0x12d03e6, "49 8b 56 58", "Papal state in the cardinal list").uses(&[PAPAL_TAG]),
        Point::keep(0x12d1ee7, "48 8b 8e d8 00 00 00", "Crusade target tag").uses(&[CRUSADE]),
        Point::keep(0x12ce2cf, "4d 8b 74 24 48 49 63 44 24 54", "Papal council concessions")
            .uses(&[CONCESSIONS + containers::ARRAY_DATA, CONCESSIONS + containers::ARRAY_COUNT]),
        Point::keep(0x12c8881, "48 8d 56 10", "Council concession sprite key").uses(&[CONCESSION_KEY]),
        Point::keep(0x12ce2f3, "49 63 4f 30", "Council concession index").uses(&[CONCESSION_INDEX]),
        Point::keep(0x12ce2fb, "48 8b 80 98 00 00 00", "Chosen sides of council concessions").uses(&[PICKS]),
        Point::keep(0x12d3a5c, "48 8d 0d e1 c4 06 01", "Emperor papacy controls").uses(&[PROVOKE_DLC]),
        Point::keep(0x12d3ad2, "3b 05 80 ab 06 01", "Low treasury tithe threshold").uses(&[TITHE_LOW]),
        Point::keep(0x12d3ada, "3b 05 74 ab 06 01", "Medium treasury tithe threshold").uses(&[TITHE_MEDIUM]),
        Point::keep(0x12d3af1, "3b 05 bd aa 06 01", "High treasury tithe threshold").uses(&[TITHE_HIGH]),
        Point::keep(0x12d3b08, "3b 05 a2 aa 06 01", "Full treasury tithe threshold").uses(&[TITHE_FULL]),
        Point::keep(INDULGENCE_HEADER, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Indulgence cost and benefits"),
        Point::keep(PICK_GOLDEN_BULL_CHECK, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Golden bull selection requirements"),
        Point::keep(PAPAL_ACTION_TIP, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Papal action tooltip"),
        Point::keep(GOLDEN_BULL_ENTRY_TIP, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Golden bull tooltip"),
        Point::keep(CHANCE_PERCENT, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 54 41", "Colored election probability"),
        Point::keep(0x12d1acd, "48 8b 98 40 06 00 00", "Curia controller modifier").uses(&[CONTROLLER_MODIFIER]),
        Point::keep(0x12d1ada, "ff 90 90 00 00 00", "Curia controller benefits available").uses(&[HAS_BENEFITS]),
        Point::keep(0x12c7cc7, "48 8b 4e 18", "Papal action in the tooltip input").uses(&[ACTION_OFFSET]),
        Point::keep(0x12c5c2a, "49 8b 4d 60", "Golden bull in the tooltip input").uses(&[BULL_OFFSET]),
    ]
}

// Each native formatter only reads the content pointer at the checked offset.
#[repr(C)]
struct Entry<const OFFSET: usize> {
    padding: [u8; OFFSET],
    item: usize,
}

fn entry_tip<const OFFSET: usize>(m: &Memory, formatter: GameFunction<2>, item: usize) -> GResult<Tip> {
    let entry = Entry { padding: [0; OFFSET], item };
    aggregate(m, |out| formatter.call(m, [&raw const entry as usize, out]))
}

fn controller(m: &Memory, p: &Page, actions: &GameText) -> GResult<Tip> {
    let name = if p.ruler.is_some() {
        p.title.clone()
    } else if game_string::unformatted(m, "NO_CONTROLLER")?.is_empty() {
        localized(m, "none")?
    } else {
        localized(m, "NO_CONTROLLER")?
    };
    let main = format_text(m, c"PAPACY_CONTROLLER", &[(c"NAME", name.as_bytes()), (c"COUNTRY", name.as_bytes())])?;
    let db = STATIC_MODIFIERS.call(m, [])?;
    let mut delayed = Vec::new();
    if db != 0 {
        let modifier = m.ptr(db + CONTROLLER_MODIFIER)?;
        if modifier != 0 && m.call(m.vslot(modifier, HAS_BENEFITS)?, &[modifier])? as u8 != 0 {
            delayed.extend_from_slice(localized(m, "CURIA_BENEFIT")?.as_bytes());
            if !delayed.ends_with(b"\n") {
                delayed.push(b'\n');
            }
            delayed.extend(describe(m, modifier, Tag(RouteOptions::NO_TAG))?);
            delayed.extend_from_slice(b"\n\n");
        }
    }
    delayed.extend_from_slice(actions.as_bytes());
    Ok(Tip::new(main, text(delayed)?))
}

fn diplomatic_actions(m: &Memory) -> GResult<GameText> {
    let mut list = Vec::new();
    for key in ["CALL_CRUSADETITLE", "EXCOMMUNICATETITLE"] {
        list.extend_from_slice(localized(m, key)?.as_bytes());
        list.push(b'\n');
    }
    format_text(m, c"PAPAL_CONTROLLER_DIPACTIONS_DESC", &[(c"LIST", &list)])
}

fn with_reasons(header: &[u8], reasons: &[u8]) -> GResult<GameText> {
    if reasons.is_empty() {
        return text(header);
    }
    let mut bytes = header.to_vec();
    if !bytes.is_empty() {
        let before = header.iter().rev().take_while(|&&b| b == b'\n').count();
        let after = reasons.iter().take_while(|&&b| b == b'\n').count();
        bytes.extend(std::iter::repeat_n(b'\n', 2usize.saturating_sub(before + after)));
    }
    bytes.extend_from_slice(reasons);
    text(bytes)
}

fn appointment(m: &Memory, p: &Page, at: usize) -> GResult<Choice> {
    let actor = p.actor.0 as usize;
    let mut price = 0i32;
    let (_, why) = game_string::written(m, |out| APPOINT_COST.target().call(m, [at, &raw mut price as usize, actor, actor, out]))?;
    let cost = decimal(m, price, 2)?;
    let format =
        |key: &CStr| {
            game_string::with_string(m, cost.as_bytes(), |s| {
                Ok(game_string::written(m, |out| APPOINT_DESC.target().call(m, [out, key.as_ptr() as usize, 0, s]))?.1)
            })
        };
    let mut header = format(c"CURIA_APPOINT_CARDINAL_POPE")?;
    header.extend_from_slice(b"\n\n");
    let ((can_appoint, can_pay), reasons) = game_string::written(m, |out| {
        let allowed = CAN_APPOINT.target().call(m, [at, actor, actor, out])?;
        let affordable = CAN_PAY.target().call(m, [at, actor, actor, 0, out])?;
        Ok::<_, String>((allowed as u8 != 0, affordable as u8 != 0))
    })?;
    header.extend_from_slice(&reasons);
    if !reasons.is_empty() && !header.ends_with(b"\n") {
        header.push(b'\n');
    }
    header.extend(game_string::with_string(m, &why, |s| {
        Ok(game_string::written(m, |out| {
            APPOINT_WHY.target().call(m, [out, c"APPOINT_CARDINAL_COST_WHY".as_ptr() as usize, 0, &raw const price as usize, 0, s])
        })?
        .1)
    })?);
    let mut choice = p.choice("", can_appoint && can_pay, text(header)?, curia::appoint_text(p.actor))?;
    if choice.command.is_some() {
        choice.prompt =
            Some(ConfirmPrompt { title: localized(m, "CURIA_APPOINT_CARDINAL_SELF_TITLE")?, body: text(format(c"CURIA_APPOINT_CARDINAL_SELF_DESC")?)? });
    }
    Ok(choice)
}

// These native formatters move both strings into localisation values. Supply
// fresh owned strings for the heading and again for the confirmation.
fn contribution(m: &Memory, price: i32, format: impl FnOnce(usize, usize, usize) -> Result<usize, String>) -> GResult<GameText> {
    let share = (i64::from(price) * i64::from(m.i32(m.at(TITHE_SHARE))?) / 1000) as i32;
    let cost = decimal(m, price, 2)?;
    let treasury = decimal(m, share, 2)?;
    text(game_string::with_string(m, cost.as_bytes(), |cost| {
        game_string::with_string(m, treasury.as_bytes(), |treasury| Ok(game_string::written(m, |out| format(out, cost, treasury))?.1))
    })?)
}

fn council_description(m: &Memory, at: usize, key: &CStr) -> GResult<GameText> {
    let mut price = 0i32;
    curia::COUNCIL_PRICE.call(m, [at, &raw mut price as usize])?;
    contribution(m, price, |out, cost, treasury| COUNCIL_DESC.target().call(m, [out, key.as_ptr() as usize, 0, cost, 0, treasury]))
}

fn indulgence_confirmation(m: &Memory, at: usize, c: Country, actor: Tag) -> GResult<ConfirmPrompt> {
    let mut price = 0i32;
    curia::INDULGENCE_PRICE.call(m, [at, &raw mut price as usize, actor.0 as usize])?;
    let modifier = m.ptr(STATIC_MODIFIERS.call(m, [])? + INDULGENCE_MODIFIER)?;
    let influence = crate::modifiers::value(m, modifier, INFLUENCE_GAIN as i32)? / 1000;
    let years = m.i32(m.at(INDULGENCE_DURATION))? / 1000;
    let mut body = contribution(m, price, |out, cost, treasury| {
        INDULGENCE_DESC.target().call(
            m,
            [out, c"CURIA_BUY_INDULGENCE_DESC".as_ptr() as usize, 0, cost, 0, treasury, 0, &raw const influence as usize, 0, &raw const years as usize],
        )
    })?;
    if m.u8(c.addr() + EXCOMMUNICATED)? != 0 {
        body = combine(&body, localized(m, "EXCOMM_INDULG")?.as_bytes())?;
    }
    Ok(ConfirmPrompt { title: localized(m, "CURIA_BUY_INDULGENCE_TITLE")?, body })
}

fn controls(m: &Memory, p: &mut Page, at: usize, c: Country) -> GResult<()> {
    use curia::*;
    for (field, key) in [
        (Field::Name, "SORT_BY_LOYALTY"),
        (Field::Count, "SORT_BY_NCARDINALS"),
        (Field::Influence, "SORT_BY_PAPAL_INFLUENCE"),
        (Field::Invested, "SORT_BY_INVESTED"),
        (Field::Chance, "SORT_BY_CHANCE"),
    ] {
        p.tips.push((field, localized(m, key)?.into()));
    }
    let actions = diplomatic_actions(m)?;
    p.tips.push((Field::Ruler, controller(m, p, &actions)?));
    p.tips.push((Field::DiplomaticActions, actions.into()));
    let actor = p.actor.0 as usize;
    let mut cost = 0i32;
    INVEST_COST.call(m, [at, &raw mut cost as usize, actor])?;
    let raw = m.i32(m.at(INVEST_AMOUNT))?;
    let investment = text(game_string::written(m, |out| INVEST_HEADER.target().call(m, [out, 0, 0, &raw const cost as usize]))?.1)?;
    if !p.papacy.papal_state {
        let (may, reasons) = game_string::written(m, |out| MAY_INVEST.call(m, [at, actor, out]))?;
        p.actions.push((Action::Invest, p.choice("", may as u8 != 0, with_reasons(investment.as_bytes(), &reasons)?, invest_text(p.actor, raw))?));
    }
    if !p.papacy.emperor {
        return Ok(());
    }
    if p.papacy.papal_state {
        p.actions.push((Action::AppointCardinal, appointment(m, p, at)?));
        let mut header = council_description(m, at, c"CURIA_CALL_ECUMENICAL_COUNCIL")?.into_bytes();
        header.extend_from_slice(b"\n\n");
        let (may, reasons) = game_string::written(m, |out| MAY_CALL_COUNCIL.call(m, [at, actor, out]))?;
        header.extend_from_slice(&reasons);
        let mut choice = p.choice("", may as u8 != 0, text(header)?, members_text("call_ecumenical_council", p.actor))?;
        if choice.command.is_some() {
            choice.prompt = Some(ConfirmPrompt {
                title: localized(m, "CURIA_CALL_ECUMENICAL_COUNCIL_TITLE")?,
                body: council_description(m, at, c"CURIA_CALL_ECUMENICAL_COUNCIL_DESC")?,
            });
        }
        p.actions.push((Action::Council, choice));
    } else {
        let header = game_string::written(m, |out| INDULGENCE_HEADER.call(m, [at, out, actor]))?.1;
        let (may, reasons) = game_string::written(m, |out| MAY_BUY_INDULGENCE.call(m, [at, actor, out]))?;
        let mut choice = p.choice("", may as u8 != 0, with_reasons(&header, &reasons)?, members_text("buy_indulgence", p.actor))?;
        if choice.command.is_some() {
            choice.prompt = Some(indulgence_confirmation(m, at, c, p.actor)?);
        }
        p.actions.push((Action::Indulgence, choice));
    }
    let mut title = localized(m, "PICK_GOLDEN_BULL_TOOLTIP")?.as_bytes().to_vec();
    if !title.ends_with(b"\n") {
        title.push(b'\n');
    }
    let (may, main) = game_string::written(m, |out| {
        game_string::append_checked(m, out, &title)?;
        PICK_GOLDEN_BULL_CHECK.call(m, [at, actor, out])
    })?;
    p.can_pick_bull = may as u8 != 0;
    p.tips.push((Field::PickBull, Tip::new(text(main)?, localized(m, "PAPAL_BULL_EXPLANATION")?)));
    Ok(())
}

fn decimal(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const value as usize, precision, 0]))?.1)
}

fn chance_percent(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| CHANCE_PERCENT.call(m, [out, &raw const value as usize, precision, 1]))?.1)
}

fn desire_color(desire: i32) -> u8 {
    match desire {
        500.. => b'R',
        250.. => b'Y',
        _ => b'W',
    }
}

fn tithe_frame(treasury: i32, levels: [i32; 4]) -> i32 {
    levels.iter().rposition(|&level| treasury >= level).map_or(1, |i| i as i32 + 2)
}

fn position(m: &Memory, ctx: &World, c: Country, p: &mut Page, papacy: usize, at: usize, side: Side) -> GResult<()> {
    let (support, title, desc, info) = match side {
        Side::Harsh => (HARSH_SUPPORT, "COUNCIL_HARSH_TITLE", c"COUNCIL_HARSH_DESC", c"HARSH_INFO_TOOLTIP"),
        Side::Conciliatory => (CONCILIATORY_SUPPORT, "COUNCIL_CONCILATORY_TITLE", c"COUNCIL_CONCILATORY_DESC", c"CONCIL_INFO_TOOLTIP"),
    };
    let mut count = 0i32;
    let entries = containers::entries(m, at + support, 8, 4096)?;
    for &entry in &entries {
        let tag = Tag(m.u64(entry)?);
        let cardinals = m.i32(country(m, ctx, tag)?.addr() + CARDINAL_COUNT)?;
        count = count.saturating_add(cardinals);
        let mut row = Row::new(Group::CouncilSupport(side), tag.0, nation(m, tag)?);
        row.country = Some(tag);
        row.choice.tooltip = text([b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7!"].concat())?;
        row.choice.delayed =
            substitute(m, c"CARDINAL_TOOLTIP_AMOUNT", [(c"COUNTRY", Value::Text(row.name.as_bytes())), (c"AMOUNT", Value::Integer(cardinals))])?;
        p.rows.push(row);
    }
    let who = if entries.is_empty() {
        localized(m, "NO_CURRENT_COUNTRIES_IN_THIS_LIST")?
    } else {
        text(game_string::written(m, |out| SUPPORTERS.target().call(m, [out, at + support, RouteOptions::NO_TAG as usize]))?.1)?
    };
    let modifier = m.ptr(m.ptr(papacy + POSITIONS)? + side as usize * 8)?;
    let impact = development::modifier_lines(m, modifier, false)?;
    let mut row = Row::new(Group::CouncilPosition(side), side as u64, localized(m, title)?);
    row.value = substitute(m, c"NUM_COUNCIL_CARDINALS", [(c"NUM", Value::Integer(count))])?;
    let help = substitute(m, info, [(c"VAL", Value::Integer(count)), (c"WHO", Value::Text(who.as_bytes())), (c"EFFECT", Value::Text(impact.as_bytes()))])?;
    row.tips.push((Field::CouncilSide, help.into()));
    let (may, reason) = game_string::written(m, |out| POSITION.target().call(m, [c.addr(), side as usize, out]))?;
    let header = [b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7!"].concat();
    row.choice = p.choice("", may as u8 != 0, with_reasons(&header, &reason)?, curia::council_text(p.actor, side, None))?;
    if row.choice.command.is_some() {
        row.choice.prompt = Some(ConfirmPrompt { title: row.name.clone(), body: format_text(m, desc, &[(c"IMPACT", impact.as_bytes())])? });
    }
    p.rows.push(row);
    Ok(())
}

fn concessions(m: &Memory, papacy: usize, at: usize, c: Country, p: &mut Page) -> GResult<()> {
    let picks = m.ptr(at + PICKS)?;
    if picks == 0 {
        return Ok(());
    }
    let definitions = containers::array(m, papacy + CONCESSIONS, 4096)?;
    // Both lists walk the papacy definitions. Vanilla provides four slots.
    for &item in &definitions {
        let index = m.i32(item + CONCESSION_INDEX)? as usize;
        if index >= definitions.len() {
            continue;
        }
        let picked = m.i32(picks + index * 4)?;
        let key = game_string::key(m, item + CONCESSION_KEY)?;
        for side in [Side::Harsh, Side::Conciliatory] {
            let selected = picked == side as i32;
            let group = match p.council {
                Council::Active => Group::CouncilConcessions(side),
                Council::Finished if selected => Group::Concessions,
                _ => continue,
            };
            let (suffix, offset) = match side {
                Side::Harsh => ("harsh", HARSH_EFFECT),
                Side::Conciliatory => ("concilatory", CONCILIATORY_EFFECT),
            };
            let mut row = Row::new(group, index as u64, development::modifier_name(m, item + offset)?);
            row.selected = selected;
            row.sprite = text(format!("GFX_{key}_{suffix}"))?;
            let impact = development::modifier_lines(m, item + offset, false)?;
            // The selected icon only names and describes the modifier. The
            // action button additionally explains eligibility after a delay.
            let main = text([b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7!\n", impact.as_bytes()].concat())?;
            if selected {
                row.choice.tooltip = main;
            } else {
                let (may, lines) = game_string::written(m, |out| CONCESSION.target().call(m, [c.addr(), item, side as usize, out]))?;
                let help = Tip::new(main, text(lines)?);
                row.choice = p.choice(&key, may as u8 != 0, help, curia::council_text(p.actor, side, Some(index)))?;
                if row.choice.command.is_some() {
                    let mut price = 0i32;
                    CONCESSION_PRICE.target().call(m, [at, &raw mut price as usize, item, side as usize, 0])?;
                    let body = substitute(
                        m,
                        c"COUNCIL_CONCESSION_C_DESC",
                        [(c"IMPACT", Value::Text(impact.as_bytes())), (c"NAME", Value::Text(row.name.as_bytes())), (c"COST", Value::Fixed(price))],
                    )?;
                    row.choice.prompt = Some(ConfirmPrompt { title: localized(m, "COUNCIL_CONCESSION_C_TITLE")?, body });
                }
            }
            p.rows.push(row);
        }
    }
    Ok(())
}

fn pope_name(m: &Memory, ctx: &World, pope: Tag) -> GResult<GameText> {
    let state = country(m, ctx, pope)?;
    let Some(ruler) = state.ruler(m)? else { return localized(m, "INTERREGNUM") };
    let mut name = ruler.given_name().read(m)?;
    if name.is_empty() && INTERREGNUM.target().call(m, [ruler.addr()])? as u8 != 0 {
        name = localized(m, "INTERREGNUM")?.as_bytes().to_vec();
    }
    let title = game_string::written(m, |out| POPE_TITLE.target().call(m, [state.addr(), out, ruler.addr()]))?.1;
    format_text(m, c"POPE_ENTRY", &[(c"TITLE", &title), (c"NAME", &name)])
}

fn bull_prompt(m: &Memory, name: &GameText, price: i32, effects: &[u8], pope: &GameText, religion: Religion) -> GResult<ConfirmPrompt> {
    let body = format_text(
        m,
        c"CURIA_PICK_GOLDEN_BULL_DESC",
        &[
            (c"COST", decimal(m, price, 2)?.as_bytes()),
            (c"NAME", name.as_bytes()),
            (c"DESCRIPTION", effects),
            (c"POPE", pope.as_bytes()),
            (c"RELIGION", &religion.name().read(m)?),
        ],
    )?;
    Ok(ConfirmPrompt { title: localized(m, "CURIA_PICK_GOLDEN_BULL_TITLE")?, body })
}

fn candidate_share(score: i32, total: i64) -> i32 {
    if total == 0 {
        -1
    } else {
        (i64::from(score) * 1000 / total) as i32
    }
}

fn candidates(m: &Memory, ctx: &World, papacy: usize) -> GResult<GameText> {
    let mut output = localized(m, "PAPACY_NEXT_CARDINALS")?.as_bytes().to_vec();
    output.extend_from_slice(b"\n\n");
    let limit = m.i32(m.at(CANDIDATE_LIMIT))?;
    if limit <= 0 {
        return text(output);
    }
    let provinces = crate::province_array(m, ctx.world)?;
    // The game's linked list belongs to the caller. Keep the header alive
    // through cleanup even if copying or localizing a candidate fails.
    let mut header = [0usize; 3];
    let list = header.as_mut_ptr() as usize;
    let result = (|| -> GResult<GameText> {
        CANDIDATES.target().call(m, [papacy, list, limit as usize, RouteOptions::NO_TAG as usize])?;
        let entries = containers::chain(m, header[0], NEXT, 4096)?;
        let mut total = 0i64;
        for &entry in &entries {
            total += i64::from(m.i32(entry + SCORE)?);
        }
        for entry in entries {
            let Some(province) = provinces.get(m.i32(entry + PROVINCE)? as usize) else { continue };
            let Some(geometry) = province.geometry(m)? else { continue };
            let owner = province.owner(m)?;
            let share = candidate_share(m.i32(entry + SCORE)?, total);
            let line = format_text(
                m,
                c"CARDINALLIST",
                &[(c"PROVINCE", &geometry.name().read(m)?), (c"COUNTRY", nation(m, owner)?.as_bytes()), (c"SCORE", chance_percent(m, share, 2)?.as_bytes())],
            )?;
            output.push(b'@');
            output.extend_from_slice(&owner.letters());
            output.extend_from_slice(line.as_bytes());
        }
        text(output)
    })();
    CLEAR_CANDIDATES.target().call(m, [list])?;
    result
}

fn crusade(m: &Memory, at: usize, target: Tag) -> GResult<Tip> {
    let date = m.i32(at + CRUSADE_START)?.wrapping_add(m.i32(m.at(CRUSADE_YEARS))?.wrapping_mul(365 * 24));
    let end = game_string::written(m, |out| CRUSADE_DATE.target().call(m, [&raw const date as usize, out, 0]))?.1;
    let desc = format_text(m, c"CRUSADE_DESC", &[(c"NAME", nation(m, target)?.as_bytes()), (c"DATE", &end)])?;
    let main = combine(&localized(m, "CRUSADE")?, desc.as_bytes())?;
    let db = MODIFIER_DB.target().call(m, [])?;
    let modifier = game_string::with_string(m, b"crusader", |key| MODIFIER.target().call(m, [db, key]))?;
    let delayed = if modifier == 0 {
        GameText::empty()
    } else {
        let effects = game_string::written(m, |out| CRUSADER.target().call(m, [modifier, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?.1;
        format_text(m, c"CRUSADER_BENEFIT", &[(c"WHAT", &effects)])?
    };
    Ok(Tip::new(main, delayed))
}

fn header_tips(m: &Memory, p: &mut Page, at: usize, c: Country, chance: i32, treasury: i32) -> GResult<()> {
    let influence = if p.papacy.papal_state {
        localized(m, "PAPAL_STATE_NO_INFLUENCE")?.into()
    } else {
        let mut amount = 0i32;
        let (delayed, main) = game_string::written(m, |main| {
            game_string::written(m, |delayed| INFLUENCE.target().call(m, [c.addr(), &raw mut amount as usize, main, delayed])).map(|(_, lines)| lines)
        })?;
        Tip::new(text(main)?, text(delayed)?)
    };
    p.tips.push((Field::PapalInfluence, influence));
    let help =
        format_text(m, c"CARDINAL_TOOLTIP_CHANCE", &[(c"COUNTRY", nation(m, p.actor)?.as_bytes()), (c"AMOUNT", chance_percent(m, chance, 2)?.as_bytes())])?;
    p.tips.push((Field::PapalChance, help.into()));
    let scale = m.i32(at + DESIRE_SCALE)?;
    let delayed = if scale > 1000 { substitute(m, c"REFORM_DESIRE_SCALE_TOOLTIP", [(c"SCALE", Value::Fixed(scale - 1000))])? } else { GameText::empty() };
    p.tips.push((Field::ReformDesire, Tip::new(localized(m, "REFORM_DESIRE_TOOLTIP")?, delayed)));
    if p.papacy.emperor {
        let mut increment = 0i32;
        let why = game_string::written(m, |out| TITHE.target().call(m, [at, &raw mut increment as usize, out]))?.1;
        let header = substitute(m, c"CURIA_TREASURY", [(c"VALUE", Value::Fixed(treasury))])?;
        let detail = substitute(m, c"CURIA_TREASURY_DESC", [(c"INCREMENT", Value::Fixed(increment)), (c"WHY", Value::Text(&why))])?;
        p.tips.push((Field::Tithe, combine(&header, detail.as_bytes())?.into()));
    }
    if let Some(target) = p.papacy.crusade {
        p.tips.push((Field::Crusade, crusade(m, at, target)?));
    }
    Ok(())
}

pub(super) fn papacy(m: &Memory, ctx: &World, c: Country, p: &mut Page) -> GResult<()> {
    use curia::*;
    let Some(curia::PapacyContext { papacy, curia: at }) = curia::papacy(m, c)? else { return Ok(()) };
    if at == 0 || m.u8(at + CURIA_ACTIVE)? == 0 {
        return Ok(());
    }
    let actor = p.actor.0 as usize;
    p.ruler(m, Tag(m.u64(at + CONTROLLER)?))?;
    let influence = c.papal_influence(m)?;
    let treasury = m.i32(at + CURIA_TREASURY)?;
    let pope = Tag(m.u64(papacy + PAPAL_TAG)?);
    let target = Tag(m.u64(at + CRUSADE)?);
    let emperor = crate::commands::movement::SETTING.call(m, [m.at(PROVOKE_DLC)])? as u8 != 0;
    p.papacy = PapacyState {
        emperor,
        papal_state: pope.index() == p.actor.index(),
        crusade: target.valid().then_some(target),
        tithe_frame: tithe_frame(treasury, [m.i32(m.at(TITHE_LOW))?, m.i32(m.at(TITHE_MEDIUM))?, m.i32(m.at(TITHE_HIGH))?, m.i32(m.at(TITHE_FULL))?]),
    };
    p.value = if p.papacy.papal_state { text(b"-")? } else { decimal(m, influence, 2)? };
    p.secondary = decimal(m, treasury, 2)?;
    let desire = m.i32(at + DESIRE)?;
    p.growth = text([&[0xa7, desire_color(desire)][..], decimal(m, desire.wrapping_mul(100), 0)?.as_bytes(), b"%\xa7!"].concat())?;
    let mut chance = 0i32;
    PAPAL_CHANCE.call(m, [at, &raw mut chance as usize, actor])?;
    p.description = chance_percent(m, chance, 0)?;
    p.breakdown = localized(m, "NO_PICKED_BULL")?;
    p.council = if FINISHED.call(m, [])? as u8 != 0 {
        Council::Finished
    } else if COUNCIL.call(m, [])? as u8 != 0 {
        Council::Active
    } else {
        Council::Absent
    };
    controls(m, p, at, c)?;
    header_tips(m, p, at, c, chance, treasury)?;
    p.tips.push((Field::NextCardinals, candidates(m, ctx, papacy)?.into()));
    let mut counts = std::collections::BTreeMap::new();
    let curia = Curia::from_addr(at).ok_or_else(|| "missing curia".to_owned())?;
    for cardinal in curia.cardinals().read(m, 4096)? {
        if let Some(province) = cardinal.province(m)? {
            let owner = province.owner(m)?;
            if owner.normal() {
                *counts.entry(owner.0).or_insert(0usize) += 1;
            }
        }
    }
    // Vanilla adds the papal state even if none of its provinces has a
    // cardinal. The viewer has no such exemption.
    counts.entry(pope.0).or_default();
    let investments = m.ptr(at + INVESTED)?;
    let religion = c.state_religion(m)?;
    for (raw, count) in counts {
        let tag = Tag(raw);
        if !tag.normal() || investments == 0 {
            continue;
        }
        let owner = country(m, ctx, tag)?;
        if tag.index() != pope.index() && owner.state_religion(m)? != religion {
            continue;
        }
        let mut row = Row::new(Group::Cardinals, tag.0, nation(m, tag)?);
        row.country = Some(tag);
        row.rank = number(count)?;
        let influence = owner.papal_influence(m)?;
        row.value = development::number(m, influence)?;
        let invested = m.i32(investments + tag.index() as usize * 4)?.wrapping_mul(1000);
        row.detail = development::number(m, invested)?;
        let mut chance = 0i32;
        PAPAL_CHANCE.call(m, [at, std::ptr::from_mut(&mut chance) as usize, tag.0 as usize])?;
        row.tech = chance_percent(m, chance, 1)?;
        row.cardinals = CardinalValues { count: count as i32, chance, influence, invested };
        row.choice.tooltip = text([b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7!"].concat())?;
        let percent = chance_percent(m, chance, 2)?;
        let investment = decimal(m, invested, 2)?;
        let influence = decimal(m, influence, 2)?;
        for (field, key, value) in [
            (Field::Count, c"CARDINAL_TOOLTIP_AMOUNT", row.rank.as_bytes()),
            (Field::Influence, c"CARDINAL_TOOLTIP_PAPAL", influence.as_bytes()),
            (Field::Invested, c"CARDINAL_TOOLTIP_INVESTED", investment.as_bytes()),
            (Field::Chance, c"CARDINAL_TOOLTIP_CHANCE", percent.as_bytes()),
        ] {
            let main = format_text(m, key, &[(c"COUNTRY", row.name.as_bytes()), (c"AMOUNT", value), (c"VAL", value), (c"NUM", value)])?;
            row.tips.push((field, main.into()));
        }
        p.rows.push(row);
    }
    // The default loyalty comparator uses the localized country name in
    // descending byte order, not the country tag or the shield index.
    p.rows.sort_by(|a, b| b.name.as_bytes().cmp(a.name.as_bytes()));
    if p.council != Council::Absent {
        let title = localized(m, "COUNCIL_OF_TRENT_EXPLANATION")?;
        let neutral = m.ptr(m.ptr(papacy + POSITIONS)?)?;
        let key = if m.i32(c.addr() + COUNTRY_POSITION)? == 0 { c"WE_ARE_NEUTRAL_IN_COUNCIL" } else { c"OTHERS_ARE_NEUTRAL_IN_COUNCIL" };
        let detail = format_text(m, key, &[(c"EFFECT", development::modifier_lines(m, neutral, false)?.as_bytes())])?;
        p.tips.push((Field::CouncilTitle, Tip::new(title, detail)));
        if p.council == Council::Active {
            for side in [Side::Harsh, Side::Conciliatory] {
                position(m, ctx, c, p, papacy, at, side)?;
            }
        }
        concessions(m, papacy, at, c, p)?;
    }
    if let (true, Some(age), Some(faith)) = (emperor, ctx.world.age(m)?, religion) {
        let value = i64::from(m.i32(age.addr() + CURIA_BASE_VALUE)?) * i64::from(m.i32(m.at(BULL_COST_FACTOR))?);
        let price = (value / 1000) as i32;
        let cost = text(
            game_string::written(m, |out| {
                BULL_COST.target().call(m, [out, c"GOLDEN_BULL_COST".as_ptr() as usize, c"COST".as_ptr() as usize, &raw const price as usize])
            })?
            .1,
        )?;
        let picked = m.ptr(at + CURIA_BULL)?;
        let mut overview = if picked == 0 { localized(m, "PAPAL_BULL_POSSIBLE")?.as_bytes().to_vec() } else { vec![] };
        let mut pontiff = None;
        for (i, (key, bull)) in bulls(m)?.into_iter().enumerate() {
            let mut row = Row::new(Group::Bulls, i as u64, localized(m, &key)?);
            row.sprite = text(format!("GFX_{key}"))?;
            row.value = cost.clone();
            row.selected = picked == bull;
            let effects = game_string::written(m, |out| BULL_EFFECTS.target().call(m, [bull, out]))?.1;
            if row.selected {
                overview.extend_from_slice(b"\xa7Y");
                overview.extend_from_slice(row.name.as_bytes());
                overview.extend_from_slice(b"\xa7!\n");
                overview.extend_from_slice(&effects);
                overview.push(b'\n');
                overview.extend(game_string::written(m, |out| BULL_DESCRIPTION.target().call(m, [bull, out]))?.1);
            } else if picked == 0 {
                overview.extend_from_slice(row.name.as_bytes());
                overview.push(b'\n');
                overview.extend(game_string::with_string(m, &effects, |s| Ok(game_string::written(m, |out| INDENT.target().call(m, [s, out, 4]))?.1))?);
                overview.push(b'\n');
            }
            let may = p.can_pick_bull && MAY_PICK_BULL.call(m, [at, bull, actor, 0])? as u8 != 0;
            let tip = entry_tip::<BULL_OFFSET>(m, GOLDEN_BULL_ENTRY_TIP, bull)?;
            row.choice = p.choice(&key, may, tip, bull_text(p.actor, &key))?;
            if row.choice.command.is_some() {
                let pope_name = match &pontiff {
                    Some(name) => name,
                    None => pontiff.insert(pope_name(m, ctx, pope)?),
                };
                row.choice.prompt = Some(bull_prompt(m, &row.name, price, &effects, pope_name, faith)?);
            }
            p.rows.push(row);
        }
        p.tips.push((Field::GoldenBulls, Tip::new(text(overview)?, localized(m, "PAPAL_BULL_EXPLANATION")?)));
    }
    for a in containers::array(m, papacy + PAPACY_ACTIONS, 4096)? {
        if !conditions::holds(m, a + ACTION_POTENTIAL, p.actor, 0)? {
            continue;
        }
        let index = m.i32(a + ACTION_INDEX)?;
        let key = game_string::key(m, a + ACTION_KEY)?;
        let mut row = Row::new(Group::Actions, index as u64, localized(m, &key)?);
        let mut cost = 0i32;
        let mut dues = 0i32;
        ACTION_COST.call(m, [a, std::ptr::from_mut(&mut cost) as usize, actor])?;
        ACTION_TREASURY_COST.call(m, [a, std::ptr::from_mut(&mut dues) as usize, actor])?;
        let mut scope = Scope::new(m, p.actor, 0)?;
        let may = scope.holds(a + ACTION_ALLOW)? && influence >= cost && (dues <= 0 || treasury >= dues);
        let help = entry_tip::<ACTION_OFFSET>(m, PAPAL_ACTION_TIP, a)?;
        row.choice = p.choice(&key, may, help, papal_action_text(p.actor, index))?;
        p.rows.push(row);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appointment_needs_both_native_checks_and_shows_the_same_cost_in_the_prompt() {
        use eu4_harmony_core_native::test_image::Image;

        extern "C" fn cost(_: usize, value: &mut i32, actor: usize, target: usize, why: *mut u8) {
            *value = if actor == target { 1234 } else { 0 };
            unsafe { game_string::set_inline(why, b"B") }
        }
        extern "C" fn decimal(out: *mut u8, value: &i32, precision: usize) {
            unsafe { game_string::set_inline(out, if (*value, precision) == (1234, 2) { b"1.23" } else { b"?" }) }
        }
        extern "C" fn desc(out: *mut u8, _: usize, _: usize, value: *const u8) {
            unsafe { game_string::set_inline(out, game_string::text(value)) }
        }
        extern "C" fn why(out: *mut u8, _: usize, _: usize, _: usize, _: usize, value: *const u8) {
            unsafe { game_string::set_inline(out, game_string::text(value)) }
        }
        extern "C" fn appoint(flags: usize, _: usize, _: usize, _: usize) -> usize {
            flags & 1
        }
        extern "C" fn pay(flags: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
            flags & 2
        }
        extern "C" fn title(out: *mut u8, _: usize, _: usize, _: usize) {
            unsafe { game_string::set_inline(out, b"T") }
        }
        extern "C" fn unused(_: usize) {}
        let image = Image::new();
        image
            .function(APPOINT_COST.target().rva(), cost as *const ())
            .function(DECIMAL.target().rva(), decimal as *const ())
            .function(APPOINT_DESC.target().rva(), desc as *const ())
            .function(APPOINT_WHY.target().rva(), why as *const ())
            .function(CAN_APPOINT.target().rva(), appoint as *const ())
            .function(CAN_PAY.target().rva(), pay as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ())
            .function(game_string::LOCALIZE_AT.rva(), title as *const ());
        let page = Page::new(Window::Papacy, Tag(0x0100_0001_0050_4150));
        for flags in 0..4 {
            let choice = appointment(image.memory(), &page, flags).unwrap();
            assert_eq!(choice.tooltip.as_bytes(), b"1.23\n\nB");
            assert_eq!(choice.command.is_some(), flags == 3);
            assert_eq!(choice.prompt.is_some(), flags == 3);
            if let Some(prompt) = choice.prompt {
                assert_eq!(prompt.title.as_bytes(), b"T");
                assert_eq!(prompt.body.as_bytes(), b"1.23");
            }
        }
    }

    #[test]
    fn candidates_use_relative_weight_in_thousandths() {
        assert_eq!(candidate_share(0, 0), -1);
        assert_eq!(candidate_share(1, 3), 333);
        assert_eq!(candidate_share(400_000, 1_000_000), 400);
    }

    #[test]
    fn the_papal_page_rechecks_the_same_country_side_slot_and_action_after_confirmation() {
        let tag = Tag(0x0100_0001_0050_4150);
        let mut page = Page::new(Window::Papacy, tag);
        let choice = page.choice("", true, Tip::default(), curia::appoint_text(tag)).unwrap();
        let appointment = choice.command.clone().unwrap();
        page.actions.push((Action::AppointCardinal, choice));
        let mut row = Row::new(Group::CouncilConcessions(Side::Harsh), 0, GameText::empty());
        row.choice = page.choice("key", true, Tip::default(), curia::council_text(tag, Side::Harsh, Some(0))).unwrap();
        let concession = row.choice.command.clone().unwrap();
        page.rows.push(row);
        assert!(appointment.current(&page));
        assert!(concession.current(&page));
        page.actor = Tag(0x0100_0002_0041_5246);
        assert!(!appointment.current(&page));
        assert!(!concession.current(&page));
        page.actor = tag;
        page.actions.clear();
        assert!(!appointment.current(&page));
        for (side, index, enabled) in [(Side::Harsh, 0, false), (Side::Harsh, 1, true), (Side::Conciliatory, 0, true)] {
            page.rows[0].choice = page.choice("key", enabled, Tip::default(), curia::council_text(tag, side, Some(index))).unwrap();
            assert!(!concession.current(&page));
        }
    }

    #[test]
    fn papal_desire_and_tithe_change_at_the_native_boundaries() {
        assert_eq!([0, 249, 250, 499, 500, 1980].map(desire_color), *b"WWYYRR");
        let levels = [100_000, 200_000, 300_000, 400_000];
        assert_eq!([0, 99_999, 100_000, 150_000, 200_000, 300_000, 400_000].map(|n| tithe_frame(n, levels)), [1, 1, 2, 2, 3, 4, 5]);
    }

    #[test]
    fn papal_requirements_preserve_the_heading_and_use_one_paragraph_break() {
        for header in [b"Cost".as_slice(), b"Cost\n", b"Cost\n\n"] {
            assert_eq!(with_reasons(header, b"Rule").unwrap().as_bytes(), b"Cost\n\nRule");
        }
        assert_eq!(with_reasons(b"Cost\n", b"\nRule").unwrap().as_bytes(), b"Cost\n\nRule");
        assert_eq!(with_reasons(b"Cost", b"").unwrap().as_bytes(), b"Cost");
        assert_eq!(with_reasons(b"", b"Rule").unwrap().as_bytes(), b"Rule");
    }
}
