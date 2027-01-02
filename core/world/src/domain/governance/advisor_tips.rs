//! Publish the advisor's two modifier sets separately. The selection row
//! displays the first and its hover explains the second.
use super::{
    advisors::{self as a, advisor, kind},
    court::{occupant, FEMALE_ADVISOR},
    *,
};
use crate::domain::CheckedCall;
use crate::{
    domain::{bar, development::institutions::scaled_sources, dialogs::hover::topbar::describe},
    economy::{
        localized,
        Value::{Fixed, Integer, Text},
    },
    modifiers,
};
use eu4_harmony_core_native::objects::{
    campaign::functions::{COUNTRY_NAME, DATE_YEAR_FN},
    Culture, ModifierSet, ModifierType, Religion, RouteOptions, StructVec,
};
use eu4_harmony_core_native::{containers, points::GameFunction};

const CAN_HIRE: GameFunction<2> = GameFunction::at(0x1ad3f0);
const DISMISS: GameFunction<3> = GameFunction::at(0x3564f0);
const PROMOTION_SETTING: usize = 0xece53a;
static ENABLED: CheckedCall<1> = CheckedCall::direct(0xece541, "e8 2a 17 20 ff", "Advisor promotion DLC");
static MODIFIER_LINE: CheckedCall<4> = CheckedCall::direct(0xecd632, "e8 c9 c8 a1 ff", "Advisor modifier line");
static POWER_NAME: CheckedCall<2> = CheckedCall::direct(0xecc3f6, "e8 f5 cd b7 ff", "Power adjective for an advisor");
static GAIN: CheckedCall<3> = CheckedCall::direct(0xececa4, "e8 87 0b 4b ff", "Power gain on the court page");
static INCOME: CheckedCall<3> = CheckedCall::direct(0xecd883, "e8 68 1d 4b ff", "Monthly power income in the court");
static SPENDING: CheckedCall<3> = CheckedCall::direct(0xecd893, "e8 c8 71 4b ff", "Monthly power spending in the court");
static CHANCE: CheckedCall<4> = CheckedCall::direct(0xecf7be, "e8 7d 44 83 00", "Advisor death chance percentage");
pub(super) static ICON_KEY: CheckedCall<3> = CheckedCall::direct(0x8efcac, "e8 ef fd ff ff", "Choose a modifier icon for a signed value");
pub(super) static ICON_VALUE: CheckedCall<3> = CheckedCall::direct(0x8efc8a, "e8 01 7e ff ff", "Read a modifier by its position in the set");
const START: usize = 0x2a8;
const ORIGIN: usize = 0x2b4;
const DEATH_AFTER: usize = 0x233d9f0;
const DEATH_YEARS: usize = 0x233d9f4;
const FLAVOR: usize = 0x80;
const DISPLAY: usize = 0x48;
const BENEFITS: usize = 0x1d8;
const ADVISOR_POOL_MODIFIER: i32 = 0x74;
const SKILL_MODIFIERS: [usize; 3] = [0x11e, 0x11f, 0x120];

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(CAN_HIRE, "40 53 48 83 ec 20 48 8b da 4c 8b c2 48 8d 54 24", "Advisor affordability"),
        Point::keep(DISMISS, "48 89 5c 24 08 48 89 74 24 10 55 57 41 56 48 8b", "Retire a candidate from the advisor pool"),
        ENABLED.point(),
        MODIFIER_LINE.point(),
        POWER_NAME.point(),
        GAIN.point(),
        INCOME.point(),
        SPENDING.point(),
        CHANCE.point(),
        ICON_KEY.point(),
        ICON_VALUE.point(),
        Point::keep(PROMOTION_SETTING, "48 8d 0d e3 19 47 01", "Advisor promotion DLC setting"),
        Point::keep(0xecaf8eusize, "8b 91 a8 02 00 00", "Advisor start date").uses(&[START]),
        Point::keep(0xecb0f4usize, "48 63 91 b4 02 00 00", "Advisor birthplace").uses(&[ORIGIN]),
        Point::keep(0xecf732usize, "2b 0d b8 e2 46 01", "Advisor death risk starts after these years").uses(&[DEATH_AFTER]),
        Point::keep(0xecf74cusize, "69 05 9e e2 46 01 e8 03 00 00", "Advisor death risk scale").uses(&[DEATH_YEARS]),
        Point::keep(0xecba1dusize, "49 81 c1 b0 00 00 00", "Advisor religion name").uses(&[Religion::NAME]),
        Point::keep(0xecc98busize, "8b 92 70 05 00 00", "Advisor religion icon frame").uses(&[Religion::ICON]),
        Point::keep(0xecbfcausize, "ff 90 80 00 00 00", "Advisor type description").uses(&[FLAVOR]),
        Point::keep(0xecae79usize, "49 8b 4f 48", "Advisor selection modifier").uses(&[DISPLAY]),
        Point::keep(0xecbf65usize, "48 81 c1 d8 01 00 00", "Advisor tooltip modifier").uses(&[BENEFITS]),
        Point::keep(0xec8f86usize, "83 38 74", "Advisor pool size modifier").uses(&[ADVISOR_POOL_MODIFIER as usize]),
        Point::keep(0xecedb6usize, "41 be 1e 01 00 00", "Administrative skill modifier").uses(&[SKILL_MODIFIERS[0]]),
        Point::keep(0xecedd5usize, "41 be 1f 01 00 00", "Diplomatic skill modifier").uses(&[SKILL_MODIFIERS[1]]),
        Point::keep(0xecedcdusize, "41 be 20 01 00 00", "Military skill modifier").uses(&[SKILL_MODIFIERS[2]]),
    ]
}

fn power_name(m: &Memory, index: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| POWER_NAME.target().call(m, [out, index]))?.1)
}

pub(super) fn seat(m: &Memory, c: &Ctx, index: usize) -> GResult<Seat> {
    let at = c.country.addr();
    let income = INCOME.target().call(m, [at, index, 1])? as i32;
    let spending = SPENDING.target().call(m, [at, index, 0])? as i32;
    let net = income - spending;
    let color = if net < 0 {
        b'R'
    } else if spending > 0 {
        b'Y'
    } else {
        b'W'
    };
    let monthly = text([&[0xa7, color][..], net.to_string().as_bytes(), b"\xa7!"].concat())?;
    let points = crate::power::points_of(m, at, a::POWERS[index])?;
    let (_, mut main) = game_string::written(m, |out| GAIN.target().call(m, [at, out, index]))?;
    while main.last().is_some_and(u8::is_ascii_whitespace) {
        main.pop();
    }
    let cap = bar::POWER_CAP.target().call(m, [at, index])? as i32;
    let max = loc(m, c"MAX_POWER_STORE", &[(c"MAX", cap.to_string().as_bytes())])?;
    let progress = Tip::new(text(main)?, max);
    let mut gain = progress.clone();
    let sources = scaled_sources(m, modifiers::values(m, at)?, SKILL_MODIFIERS[index], false)?;
    if !sources.is_empty() {
        let detail = loc(m, c"MONARCH_ABILITY_MODIFIED_BY", &[(c"DESC", sources.as_bytes())])?;
        gain.delayed = text([progress.delayed.as_bytes(), b"\n\n", detail.as_bytes()].concat())?;
    }
    let name = loc(m, c"NO_ADVISOR_HIRED", &[(c"POWER", &power_name(m, index)?)])?;
    let button = lines(&[local(m, "RECRUIT_ADVISOR")?.as_bytes(), name.as_bytes()])?;
    Ok(Seat {
        monthly,
        power: loc(m, c"CV_COURT_POWER", &[(c"POWER", points.to_string().as_bytes())])?,
        progress_frame: points.saturating_mul(100).checked_div(cap).unwrap_or(0).clamp(1, 100),
        gain,
        progress,
        name: name.into(),
        button: button.into(),
        culture: local(m, "NO_ADVISOR_CULTURE")?.into(),
        religion: local(m, "NO_ADVISOR_RELIGION")?.into(),
    })
}

// Resolve only the key here. The game's complete icon getter also accesses
// the scene, which belongs to the main thread.
pub(in crate::domain) fn texture(m: &Memory, set: usize, position: usize) -> GResult<GameText> {
    let Some(modifiers) = ModifierSet::from_addr(set) else { return Ok(GameText::empty()) };
    if position >= containers::bounded(modifiers.count(m)?, 4096)? {
        return Ok(GameText::empty());
    }
    let index = m.u32(modifiers.pairs(m)? + position * ModifierSet::PAIR)? as usize;
    let Some(types) = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)) else { return Ok(GameText::empty()) };
    let Some(def) = types.get(m, index, 4096)? else { return Ok(GameText::empty()) };
    let mut value = 0i32;
    ICON_VALUE.target().call(m, [set, &raw mut value as usize, position])?;
    let (_, key) = game_string::written(m, |out| ICON_KEY.target().call(m, [out, def.addr(), &raw const value as usize]))?;
    text([&b"gfx/interface/ideas_EU4/"[..], &key, b".dds"].concat())
}

fn modifier_rows(m: &Memory, set: usize) -> GResult<Box<[AdvisorModifier]>> {
    let Some(modifiers) = ModifierSet::from_addr(set) else { return Ok(Box::new([])) };
    let mut rows = Vec::new();
    let scale = 1000i32;
    for position in 0..containers::bounded(modifiers.count(m)?, 4096)? {
        let index = m.u32(modifiers.pairs(m)? + position * ModifierSet::PAIR)? as usize;
        let (_, line) = game_string::written(m, |out| MODIFIER_LINE.target().call(m, [set, out, index, &raw const scale as usize]))?;
        rows.push(AdvisorModifier { text: text(line)?, texture: texture(m, set, position)? });
    }
    Ok(rows.into_boxed_slice())
}

fn age_tip(m: &Memory, years: i32) -> GResult<Tip> {
    let scale = m.i32(m.at(DEATH_YEARS))?;
    let elapsed = years.saturating_sub(m.i32(m.at(DEATH_AFTER))?).max(0);
    let mut risk = elapsed.saturating_mul(1000).checked_div(scale).unwrap_or(0);
    if years < 60 {
        risk /= 10;
    }
    let percent = risk.clamp(0, 1000) * 100;
    let (_, chance) = game_string::written(m, |out| CHANCE.target().call(m, [out, &raw const percent as usize, 0, 0]))?;
    Ok(loc(m, c"ADVISOR_DEATH_CHANCE", &[(c"CHANCE", &chance)])?.into())
}

fn sack(m: &Memory, name: &GameText, command: Command, can: bool, tip: GameText) -> GResult<Action> {
    Ok(Action::new(can, tip, command).confirmed(local(m, "CONFIRMSACKGMTITLE")?, loc(m, c"CONFIRMSACKGMDESC", &[(c"NAME", name.as_bytes())])?))
}

fn hire(m: &Memory, c: &Ctx, row: &mut Advisor, at: usize, current: Option<u32>, salary: i32) -> GResult<()> {
    let command = |order| Command::Advisor { seat: row.seat, occupant: current, order };
    let now = a::cost(m, a::HIRE_COST, at, c.player)?;
    let (can, why) = game_string::written(m, |out| DISMISS.call(m, [c.country.addr(), at, out]))?;
    if can as u8 != 0 || !why.is_empty() {
        let dismiss_cost = format!("{}{}.{:02}", if now < 0 { "-" } else { "" }, now.unsigned_abs() / 1000, now.unsigned_abs() % 1000 / 10);
        let pool_size = (modifiers::value(m, modifiers::values(m, c.country.addr())?, ADVISOR_POOL_MODIFIER)? / 1000).to_string();
        let dismiss_body =
            loc(m, c"CONFIRMDISMISSDESC", &[(c"NAME", row.name.as_bytes()), (c"COST", dismiss_cost.as_bytes()), (c"SIZE", pool_size.as_bytes())])?;
        row.fire =
            Some(Action::new(can as u8 != 0, text(why)?, command(AdvisorOrder::Dismiss(row.id))).confirmed(local(m, "CONFIRMDISMISSTITLE")?, dismiss_body));
    }
    let price = now as f32 / 1000.;
    let cost = format!("{price:.1}");
    row.price = text([cost.as_bytes(), b"\xa4"].concat())?;
    let mut body = localized(m, c"CONFIRMGMDESC", [(c"NAME", Text(row.name.as_bytes())), (c"NOW", Fixed(now)), (c"LATER", Fixed(salary))])?;
    let (can, why) = if current.is_some() {
        let active = m.ptr(c.country.addr() + a::SEATS + row.seat * 8)?;
        let old = game_string::read(m, active + advisor::NAME)?;
        let fire = loc(m, c"CONFIRM_ADVISOR_FIRE", &[(c"OLD", &old), (c"NEW", row.name.as_bytes())])?;
        body = lines(&[body.as_bytes(), fire.as_bytes()])?;
        game_string::written(m, |out| a::MAY_FIRE.call(m, [active, out]))?
    } else {
        (1, Vec::new())
    };
    let affordable = CAN_HIRE.call(m, [at, c.player.0 as usize])? as u8 != 0;
    let tooltip = if can as u8 == 0 {
        text(why)?.into()
    } else if !affordable {
        loc(m, c"RECRUIT_CANT_AFFORD", &[(c"COST", cost.as_bytes()), (c"TYPE", &power_name(m, row.seat)?)])?.into()
    } else {
        row.effect_tip.clone()
    };
    row.hire = Some(Action::new(can as u8 != 0 && affordable, tooltip, command(AdvisorOrder::Hire(row.id))).confirmed(local(m, "CONFIRMGMTITLE")?, body));
    Ok(())
}

pub(super) fn capture(m: &Memory, c: &Ctx, at: usize, hired: bool) -> GResult<Advisor> {
    let seat = a::seat(a::power(m, at)?);
    let id = m.u32(at + advisor::NUMBER)?;
    let tag = c.player.0 as usize;
    let skill = m.i32(at + advisor::SKILL)?;
    let name = text(game_string::read(m, at + advisor::NAME)?)?;
    let kind = m.ptr(at + advisor::TYPE)?;
    let key = game_string::key(m, kind + kind::KEY)?;
    let title = text(game_string::read(m, m.call(m.vslot(kind, royal::NAME)?, &[kind])?)?)?;
    let (_, flavor) = game_string::written(m, |out| m.call(m.vslot(kind, FLAVOR)?, &[kind, out]))?;
    let benefits = describe(m, at + BENEFITS, Tag(RouteOptions::NO_TAG))?;
    let effect_tip = Tip::new(text([&b"\xa7Y"[..], title.as_bytes(), b"\xa7!\n", &benefits].concat())?, text(&flavor)?);
    let button_tip = text([title.as_bytes(), b"\n", &flavor].concat())?.into();
    // Regional portrait lookup consults the GUI manager.
    let suffix = if m.u8(at + FEMALE_ADVISOR)? != 0 { "_female" } else { "" };
    let sprite = text(format!("GFX_advisor_{key}{suffix}"))?;
    let culture = m.ptr(at + advisor::CULTURE)?;
    let religion = m.ptr(at + advisor::RELIGION)?;
    let culture_name = game_string::read(m, culture + cultures::culture::NAME)?;
    let religion_name = game_string::read(m, religion + Religion::NAME)?;
    let country = game_string::read(m, COUNTRY_NAME.call(m, [&raw const c.player.0 as usize, 0, 0, 0])?)?;
    let culture_type = Culture::from_addr(culture).ok_or("Missing advisor culture".to_string())?;
    let primary = c.country.primary_culture(m)?;
    let culture_frame = if primary == Some(culture_type) {
        5
    } else if cultures::accepts(m, c.country, culture_type)? {
        4
    } else if primary.is_some_and(|p| p.group(m) == culture_type.group(m)) {
        3
    } else {
        2
    };
    let accepted = if culture_frame >= 4 { c"IS_ACCEPTED_CULTURE_IN" } else { c"IS_NOT_ACCEPTED_CULTURE_IN" };
    let culture_tip =
        Tip::new(loc(m, c"ADVISOR_CULTURE", &[(c"CULTURE", &culture_name)])?, loc(m, accepted, &[(c"CULTURE", &culture_name), (c"COUNTRY", &country)])?);
    let name_tip = loc(m, c"ADVISOR_CULTURE_RELIGION", &[(c"NAME", name.as_bytes()), (c"REL", &religion_name), (c"CUL", &culture_name)])?.into();
    let skill_tip =
        localized(m, c"MONARCH_POWER_INFO", [(c"INCREASE", Integer(skill)), (c"NAME", Text(name.as_bytes())), (c"TYPE", Text(&power_name(m, seat)?))])?.into();
    let year = GameFunction::<1>::at(DATE_YEAR_FN);
    let years = year.call(m, [&raw const c.date as usize])? as i32 - year.call(m, [at + START])? as i32;
    let age = loc(m, c"ADVISOR_DESC", &[(c"AGE", (years + 30).to_string().as_bytes())])?;
    let origin = crate::province_array(m, c.world)?.get(m.u32(at + ORIGIN)? as usize);
    let home = if let Some(g) = origin.map(|p| p.geometry(m)).transpose()?.flatten() {
        loc(m, c"BORN_IN", &[(c"COUNTRY", &g.name().read(m)?)])?
    } else {
        GameText::empty()
    };
    let discount = m.i32(at + advisor::DISCOUNT)?;
    let wage = |level: i32, out| -> Result<i32, String> {
        let mut value = 0i32;
        a::SALARY.call(m, [&raw mut value as usize, tag, level as usize, seat, culture, religion, &raw const discount as usize, out])?;
        Ok(value)
    };
    let (salary, detail) = if hired { game_string::written(m, |out| wage(skill, out))? } else { (wage(skill, 0)?, Vec::new()) };
    let formatted = format!("{:.2}", ((salary.saturating_add(salary.signum() * 5)) / 10) as f32 / 100.);
    let salary_text = text([formatted.as_bytes(), b"\xa4 ", local(m, "COUVIEW_MCOST")?.as_bytes()].concat())?;
    let current = occupant(m, c, seat)?;
    let mut row = Advisor {
        name,
        title,
        sprite,
        seat,
        id,
        skill_level: skill,
        skill: text([&b"\xa7G+"[..], skill.to_string().as_bytes(), b"\xa7!"].concat())?,
        price: GameText::empty(),
        salary: salary_text,
        salary_tip: text(detail)?.into(),
        hire: None,
        fire: None,
        promote: None,
        culture: culture_tip,
        culture_frame,
        religion: loc(m, c"ADVISOR_RELIGION", &[(c"RELIGION", &religion_name)])?.into(),
        religion_frame: m.i32(religion + Religion::ICON)?,
        effect: text(describe(m, at + DISPLAY, Tag(RouteOptions::NO_TAG))?)?,
        texture: texture(m, at + DISPLAY, 0)?,
        modifiers: if hired { modifier_rows(m, at + DISPLAY)? } else { Box::new([]) },
        name_tip,
        button_tip,
        effect_tip,
        skill_tip,
        age,
        age_tip: if hired { age_tip(m, years)? } else { Tip::default() },
        home,
    };
    if hired {
        let command = |order| Command::Advisor { seat, occupant: current, order };
        let (can, why) = game_string::written(m, |out| a::MAY_FIRE.call(m, [at, out]))?;
        let main = if can as u8 != 0 { local(m, "ADVISOR_FIRE")? } else { text(why)? };
        row.fire = Some(sack(m, &row.name, command(AdvisorOrder::Fire), can as u8 != 0, main)?);
        // Resolve the shared drilling and promotion setting from the checked LEA.
        let next = m.at(PROMOTION_SETTING) + 7;
        let setting = next.wrapping_add_signed(m.i32(next - 4)? as isize);
        if ENABLED.target().call(m, [setting])? as u8 == 0 {
            return Ok(row);
        }
        let (can, why) = game_string::written(m, |out| a::MAY_PROMOTE.call(m, [at, tag, out]))?;
        let price = a::cost(m, a::PROMOTE_COST, at, c.player)?;
        let main = if can as u8 != 0 {
            localized(m, c"PROMOTE_ADVISOR", [(c"PROMOTE_COST", Fixed(price)), (c"NEW_WAGE_COST", Fixed(wage(skill + 1, 0)?))])?
        } else {
            text(why)?
        };
        // The promotion dialog truncates the thousandths digit.
        let cost = format!("{}{}.{:02}", if price < 0 { "-" } else { "" }, price.unsigned_abs() / 1000, price.unsigned_abs() % 1000 / 10);
        let desc = loc(m, c"CONFIRM_PROMOTE_ADVISOR", &[(c"NAME", row.name.as_bytes()), (c"PROMOTE_COST", cost.as_bytes())])?;
        row.promote = Some(Action::new(can as u8 != 0, main, command(AdvisorOrder::Promote)).confirmed(local(m, "CONFIRM_PROMOTE_ADVISOR_TITLE")?, desc));
    } else {
        hire(m, c, &mut row, at, current, salary)?;
    }
    Ok(row)
}
