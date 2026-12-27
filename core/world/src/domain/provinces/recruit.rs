use super::*;
use crate::{
    domain::{self, CheckedCall},
    Country,
};
use eu4_harmony_core_native::{
    game_heap,
    objects::{army_rva::FIND_ID, Construction, RouteOptions, Technology, UnitType},
};
use std::ffi::CStr;

pub(in crate::domain) const GOLDEN: usize = 0x233ff34;
const FLAG_DAYS: usize = 0x233e11c;
pub(in crate::domain) const FLAG_MEN: usize = 0x233e114;
pub(in crate::domain) const FLAG_DB: usize = 0x242bc28;
const FLAG_MODIFIER: usize = 0x5330;
const MODIFIER_TEXT: usize = 0x50;
const LIBERTY_LIMIT: usize = 0x233d9e8;
const FACTION_LIMIT: usize = 5;
const FACTION_TYPE: usize = 0x10;
const FACTION_NAME: usize = 0x10;
const ALT_NAME: usize = 0x3b0;
const ALT_NAME_TRIGGER: usize = 0x338;
const ALT_NAME_LENGTH: usize = 0x3c0;
const NODE_SIZE: usize = 0x20;
const NEXT: usize = 0x10;
static ARMY: CheckedCall<2> = CheckedCall::direct(0xe228d3, "e8 08 cc bf ff", "Land unit types");
static NAVY: CheckedCall<2> = CheckedCall::direct(0xe1e523, "e8 48 17 c0 ff", "Ship types");
static PRICE: CheckedCall<7> = CheckedCall::direct(0xe22b40, "e8 eb 57 52 ff", "Unit cost and breakdown");
pub(in crate::domain) static DAYS: CheckedCall<5> = CheckedCall::direct(0xe22d71, "e8 4a 62 52 ff", "Unit build time and breakdown");
static LIMIT: CheckedCall<3> = CheckedCall::direct(0xe233bc, "e8 9f 72 52 ff", "Force limit text");
static CAN: CheckedCall<10> = CheckedCall::direct(0xe2357d, "e8 ee 2f 52 ff", "Recruitment requirements");
static SECURE: CheckedCall<2> = CheckedCall::direct(0xe21512, "e8 29 73 27 ff", "Province control for recruitment");
pub(in crate::domain) static FLAG_ALLOWED: CheckedCall<4> = CheckedCall::direct(0xe1deed, "e8 3e 30 92 ff", "Flagship availability");
pub(in crate::domain) static FLAG_HERE: CheckedCall<5> = CheckedCall::direct(0xe200e5, "e8 f6 13 92 ff", "Flagship requirements in this province");
static FLAG_COST: CheckedCall<2> = CheckedCall::direct(0xe1e1a7, "e8 94 59 8e 00", "Flagship price format");
static COMPANY: CheckedCall<2> = CheckedCall::direct(0xe21af8, "e8 b3 e1 ad ff", "Mercenary company name");
static DATE: CheckedCall<3> = CheckedCall::direct(0xe21c88, "e8 a3 3b 8c ff", "Construction completion date");
static CANCEL: CheckedCall<2> = CheckedCall::direct(0xe21ef8, "e8 63 fa 42 ff", "Cancel queued unit tooltip");
static INFO: CheckedCall<5> = CheckedCall::direct(0xe24c9e, "e8 ed 4d 52 ff", "Recruit unit details");
static UPKEEP: CheckedCall<6> = CheckedCall::direct(0xe247bb, "e8 b0 21 5a ff", "Regiment maintenance");
static SHIP_UPKEEP: CheckedCall<4> = CheckedCall::direct(0xe20cdc, "e8 2f 53 5a ff", "Ship maintenance");
static MONTHLY: CheckedCall<2> = CheckedCall::direct(0xe247cb, "e8 60 f6 8d 00", "Maintenance cost format");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0xe20aaa, "e8 91 31 8e 00", "Display tenths");
static LIBERTY: CheckedCall<5> = CheckedCall::direct(0xe24920, "e8 0b 58 5a ff", "Liberty desire for recruitment");
static AMOUNT: CheckedCall<4> = CheckedCall::direct(0xe207b2, "e8 19 d6 3c ff", "Fixed point localisation");
static INTEGER: CheckedCall<4> = CheckedCall::direct(0xe20a66, "e8 45 9b 38 ff", "Integer localisation");
static VERDICT: CheckedCall<2> = CheckedCall::direct(0xe24b22, "e8 d9 36 d7 ff", "Alternative faction name");
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xe1ffd2, "48 8b 0d 4f bc 60 01", "Flagship definitions").uses(&[FLAG_DB]),
        Point::keep(0xe210a9, "48 8d 53 10", "Faction name").uses(&[FACTION_NAME]),
        ARMY.point(),
        NAVY.point(),
        PRICE.point(),
        DAYS.point(),
        LIMIT.point(),
        CAN.point(),
        SECURE.point(),
        FLAG_ALLOWED.point(),
        FLAG_HERE.point(),
        FLAG_COST.point(),
        COMPANY.point(),
        DATE.point(),
        CANCEL.point(),
        INFO.point(),
        UPKEEP.point(),
        SHIP_UPKEEP.point(),
        MONTHLY.point(),
        DECIMAL.point(),
        LIBERTY.point(),
        AMOUNT.point(),
        INTEGER.point(),
        VERDICT.point(),
        Point::keep(0xe1e647, "8b 49 50", "Ship trade power").uses(&[UnitType::TRADE_POWER]),
        Point::keep(0xe1e7c3, "8b 49 34", "Ship hull").uses(&[UnitType::HULL]),
        Point::keep(0xe1e8bb, "8b 49 38", "Ship cannons").uses(&[UnitType::CANNONS]),
        Point::keep(0xe1e9a1, "8b 49 3c", "Ship speed").uses(&[UnitType::SPEED]),
        Point::keep(0xe1debc, "44 38 a3 87 00 00 00", "Flagship technology").uses(&[Technology::FLAGSHIP]),
        Point::keep(0xe1dea5, "48 8d 0d 88 20 52 01", "Golden Century").uses(&[GOLDEN]),
        Point::keep(0xe1e262, "8b 0d b4 fe 51 01", "Flagship build time").uses(&[FLAG_DAYS]),
        Point::keep(0xe1e374, "8b 0d 9a fd 51 01", "Flagship sailors").uses(&[FLAG_MEN]),
        Point::keep(0xe1ffd9, "48 81 c1 30 53 00 00", "Flagship modifier").uses(&[FLAG_MODIFIER]),
        Point::keep(0xe20000, "ff 50 50", "Flagship modifier description").uses(&[MODIFIER_TEXT]),
        Point::keep(0xe21fc9, "48 8d 8f 90 00 00 00", "Queued mercenary company").uses(&[Construction::COMPANY_ID]),
        Point::keep(0xe1f349, "48 83 be c0 00 00 00 00", "Queued flagship").uses(&[Construction::FLAGSHIP]),
        Point::keep(0xe2434e, "ff 50 50", "Unit type description").uses(&[UnitType::KIND_NAME]),
        Point::keep(0xe24ccb, "ff 50 58", "Regiment description").uses(&[UnitType::DESCRIPTION]),
        Point::keep(0xe233f0, "48 8b 59 10 ba 20 00 00 00", "Release recruitment list").uses(&[NEXT, NODE_SIZE]),
        Point::keep(0xe24bab, "3b 05 37 8e 51 01", "Subject construction limit").uses(&[LIBERTY_LIMIT]),
        Point::keep(0xe24b03, "48 8b 87 e8 21 00 00", "Ruling faction").uses(&[Country::RULING_FACTION]),
        Point::keep(0xe24b0a, "48 8b 58 10", "Faction definition").uses(&[FACTION_TYPE]),
        Point::keep(0xe24b0e, "4c 39 83 c0 03 00 00", "Alternative name present").uses(&[ALT_NAME_LENGTH]),
        Point::keep(0xe24b17, "48 8d 8b 38 03 00 00", "Alternative faction name condition").uses(&[ALT_NAME_TRIGGER]),
        Point::keep(0xe24b2b, "41 bd b0 03 00 00", "Alternative faction name").uses(&[ALT_NAME]),
        Point::keep(0xe24a9c, "ba 05 00 00 00", "Faction force limit").uses(&[FACTION_LIMIT]),
    ]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recruitment {
    pub army: RecruitmentPanel,
    pub navy: RecruitmentPanel,
    pub queue: Vec<QueuedUnit>,
    pub label: GameText,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecruitmentPanel {
    pub limit: GameText,
    pub headers: Vec<(&'static CStr, Tip)>,
    pub units: Vec<RecruitmentRow>,
    pub flagship: Option<RecruitmentRow>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedUnit {
    pub mercenary: bool,
    pub name: GameText,
    pub date: GameText,
    pub frame: i32,
    pub cancel: Action,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecruitmentRow {
    pub recruit: Option<Action>,
    pub enabled: bool,
    pub banner: Tip,
    pub values: Vec<(&'static CStr, RecruitmentValue, Tip)>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecruitmentValue {
    Frame(i32),
    Label(GameText),
}
impl Recruitment {
    pub(super) fn bytes(&self) -> usize {
        self.label.byte_len()
            + self.queue.capacity() * size_of::<QueuedUnit>()
            + self.queue.iter().map(|q| q.name.byte_len() + q.date.byte_len()).sum::<usize>()
            + [&self.army, &self.navy]
                .into_iter()
                .map(|p| {
                    p.limit.byte_len()
                        + p.headers.capacity() * size_of::<(&CStr, Tip)>()
                        + p.headers.iter().map(|h| h.1.bytes()).sum::<usize>()
                        + p.units.capacity() * size_of::<RecruitmentRow>()
                        + p.units
                            .iter()
                            .chain(&p.flagship)
                            .map(|row| {
                                row.banner.bytes()
                                    + row.values.capacity() * size_of::<(&CStr, RecruitmentValue, Tip)>()
                                    + row
                                        .values
                                        .iter()
                                        .map(|(_, v, t)| {
                                            t.bytes()
                                                + match v {
                                                    RecruitmentValue::Frame(_) => 0,
                                                    RecruitmentValue::Label(label) => label.byte_len(),
                                                }
                                        })
                                        .sum::<usize>()
                            })
                            .sum::<usize>()
                })
                .sum::<usize>()
    }
}

fn unit_text(m: &Memory, u: UnitType, method: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| m.call(m.vslot(u.addr(), method)?, &[u.addr(), out]))?.1)
}
pub(super) fn queued(m: &Memory, c: Construction, page: &mut Page) -> GResult<()> {
    let index = page.recruiting.queue.len();
    let unit = UnitType::from_addr(c.makes(m)?).ok_or_else(|| "Missing queued unit type".to_string())?;
    let company = FIND_ID.call(m, [c.addr() + Construction::COMPANY_ID])?;
    let name = if company != 0 {
        text(game_string::written(m, |out| COMPANY.target().call(m, [company, out]))?.1)?
    } else if c.flagship(m)? != 0 {
        details::name(m, "FLAGSHIP")?
    } else {
        unit_text(m, unit, UnitType::DISPLAY_NAME)?
    };
    let date = if index == 0 {
        text(game_string::written(m, |out| DATE.target().call(m, [c.addr() + Construction::END, out, 0]))?.1)?
    } else {
        details::name(m, "UNIT_QUEUED")?
    };
    let country = c.country(m)?;
    let cancel = Action::CancelQueued(index, c.start(m)?);
    if country == page.actor {
        let tip = game_string::written(m, |out| CANCEL.target().call(m, [c.addr(), out]))?.1;
        let written = construction::recruitment(m, page.actor, page.province.get(), &unit.name().key(m)?, index)
            .ok_or_else(|| "Missing unit cancellation fields".to_string())?;
        page.choice(cancel, tip, Some(written))?;
    } else {
        let who = details::country_name(m, country)?;
        page.choice(cancel, game_string::localized_with(m, c"CANT_CANCEL_CONSTRUCTION_BECAUSE_OTHERS".as_ptr() as usize, &[(c"WHO", &who)])?, None)?;
    }
    page.recruiting.queue.push(QueuedUnit { mercenary: company != 0, name, date, frame: unit.kind(m)? + 1, cancel });
    Ok(())
}

// Drain the entire native list before formatting any row, including types beyond the four windows.
fn unit_types(m: &Memory, p: Province, navy: bool) -> GResult<Vec<UnitType>> {
    let mut list = [0usize; 3];
    let call = if navy { &NAVY } else { &ARMY };
    let result = call.target().call(m, [p.addr(), list.as_mut_ptr() as usize]);
    let mut units = Vec::with_capacity(4);
    let mut failure = result.err();
    let mut node = list[0];
    while node != 0 {
        let next = m.ptr(node + NEXT);
        if units.len() < 4 {
            match m.ptr(node) {
                Ok(value) => units.extend(UnitType::from_addr(value)),
                Err(e) => failure = Some(e),
            }
        }
        if let Err(e) = game_heap::delete(m, node, NODE_SIZE) {
            failure = Some(e);
        }
        node = next?;
    }
    if let Some(e) = failure {
        return Err(e.into());
    }
    Ok(units)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if !page.overview.army && !page.overview.navy {
        return Ok(());
    }
    use crate::economy::{localized, Value::Integer};
    let count = page.recruiting.queue.len() as i32;
    page.recruiting.label = localized(m, c"QUEUE_SIZE", [(c"SIZE", Integer(count)), (c"VAL", Integer(count))])?;
    let site = Site { m, ctx, p, days: details::name(m, "DAYS")? };
    if page.overview.army {
        page.recruiting.army = site.panel(page, false)?
    }
    if page.overview.navy {
        page.recruiting.navy = site.panel(page, true)?
    }
    Ok(())
}
struct Site<'a> {
    m: &'a Memory,
    ctx: &'a Ctx,
    p: Province,
    days: GameText,
}

fn pair(m: &Memory, main: &str, delayed: &str) -> GResult<Tip> {
    Ok(Tip::new(details::name(m, main)?, details::name(m, delayed)?))
}
fn number(m: &Memory, key: &CStr, arg: &CStr, value: i32, fraction: bool) -> GResult<GameText> {
    let f = if fraction { &AMOUNT } else { &INTEGER };
    text(game_string::written(m, |out| f.target().call(m, [out, key.as_ptr() as usize, arg.as_ptr() as usize, &raw const value as usize]))?.1)
}
fn decimal(m: &Memory, n: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const n as usize, 1, 0]))?.1)
}
fn ship_number(n: i32, digits: usize) -> String {
    let n_abs = n.unsigned_abs();
    let fraction = n_abs % 1000 / if digits == 1 { 100 } else { 10 };
    format!("{}{}.{fraction:0digits$}", if n < 0 { "-" } else { "" }, n_abs / 1000)
}
pub(in crate::domain) fn flagship_modifiers(m: &Memory) -> GResult<Vec<u8>> {
    let db = m.ptr(m.at(FLAG_DB))?;
    if db == 0 {
        return Err("Missing flagship definitions".to_string().into());
    }
    let modifier = db + FLAG_MODIFIER;
    Ok(game_string::written(m, |out| m.call(m.vslot(modifier, MODIFIER_TEXT)?, &[modifier, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?.1)
}

pub(in crate::domain) fn flagship_tip(m: &Memory, reason: &[u8]) -> GResult<Tip> {
    let description = flagship_modifiers(m)?;
    let main = text(game_string::localized_with(m, c"BUILD_FLAGSHIP_DETAILS".as_ptr() as usize, &[(c"MODIFIER", &description)])?)?;
    let mut delayed = game_string::localized(m, c"BUILD_FLAGSHIP_FLAVOR".as_ptr() as usize)?;
    if !reason.is_empty() {
        if !delayed.is_empty() && !delayed.ends_with(b"\n") {
            delayed.extend(game_string::read(m, m.at(domain::internal::missionaries::PROGRESS_SEPARATOR))?);
        }
        delayed.extend(reason);
    }
    Ok(Tip::new(main, text(delayed)?))
}

fn sailors(n: i32) -> GResult<GameText> {
    let mut label = n.to_string().into_bytes();
    label.extend(b"\xa3icon_sailors\xa3");
    text(label)
}
impl Site<'_> {
    fn duration(&self, n: i32) -> GResult<GameText> {
        let mut label = format!("{n} ").into_bytes();
        label.extend(self.days.as_bytes());
        text(label)
    }
    fn panel(&self, page: &mut Page, navy: bool) -> GResult<RecruitmentPanel> {
        let m = self.m;
        let mut panel = RecruitmentPanel::default();
        let headers: &[(&CStr, &str, &str)] = if navy {
            &[
                (c"icon_trade_power", "TRADE_POWER", "UNIT_TRADE_POWER_DESC"),
                (c"icon_hull_size", "HULLSIZE", "HULLDESC"),
                (c"icon_ship_cannons", "CANNONS", "CANNONDESC"),
                (c"icon_ship_speed", "SAILSPEED", "SPEEDDESC"),
            ]
        } else {
            &[(c"icon_fire", "FIRE", "FIREDESCR"), (c"icon_shock", "SHOCK", "SHOCKDESCR"), (c"icon_morale", "MORALE", "MORALEDESCR")]
        };
        for &(name, main, why) in headers {
            panel.headers.push((name, pair(m, main, why)?))
        }
        let country = self.ctx.country;
        for (index, unit) in unit_types(m, self.p, navy)?.into_iter().enumerate() {
            panel.units.push(self.row(page, unit, navy, index as u8)?);
        }
        if navy && overview::dlc(m, GOLDEN)? && country.technology(m)?.map(|tech| tech.flagship(m)).transpose()?.unwrap_or(false) {
            panel.flagship = Some(self.flagship()?);
        }
        panel.limit = text(game_string::written(m, |out| LIMIT.target().call(m, [country.addr(), out, (!navy) as usize]))?.1)?;
        Ok(panel)
    }
    fn flagship(&self) -> GResult<RecruitmentRow> {
        use RecruitmentValue::*;
        let m = self.m;
        let a = self.ctx.country.addr();
        let p = self.p.addr();
        let eligible = FLAG_ALLOWED.target().call(m, [a, 0, 3, 0])? as u8 != 0;
        let (here, reason) = game_string::written(m, |out| FLAG_HERE.target().call(m, [a, p, 0, 3, out]))?;
        let banner = flagship_tip(m, if here as u8 == 0 { &reason } else { &[] })?;
        let mut price = 0i32;
        PRICE.target().call(m, [a, &raw mut price as usize, 0, 3, p, 1, 0])?;
        let mut cost = game_string::written(m, |out| FLAG_COST.target().call(m, [out, &raw const price as usize]))?.1;
        cost.push(0xa4);
        let mut values = vec![];
        for (name, value) in [
            (c"unit_name", Label(details::name(m, "MACRO_BUILD_FLAGSHIP")?)),
            (c"icon_type", Frame(10)),
            (c"unit_buildtime", Label(self.duration(m.i32(m.at(FLAG_DAYS))?)?)),
            (c"unit_cost", Label(text(cost)?)),
            (c"unit_men", Label(sailors(m.i32(m.at(FLAG_MEN))?)?)),
        ] {
            values.push((name, value, banner.clone()));
        }
        for name in [c"trade_power", c"size_value", c"cannons_value", c"speed_value"] {
            values.push((name, Label(text("?")?), banner.clone()));
        }
        Ok(RecruitmentRow { recruit: None, enabled: eligible && here as u8 != 0, banner, values })
    }

    fn row(&self, page: &mut Page, unit: UnitType, navy: bool, index: u8) -> GResult<RecruitmentRow> {
        use RecruitmentValue::*;
        let m = self.m;
        let a = self.ctx.country.addr();
        let p = self.p.addr();
        let kind = unit.kind(m)?;
        let recruit = Action::Recruit(navy, index);
        let allowed = CAN.target().call(m, [a, p, unit.addr(), 0, 0, 1, 0, 0, 0, 0])? as u8 != 0;
        let enabled = allowed && self.p.active_siege(m)? == 0 && SECURE.target().call(m, [p, page.owner.0 as usize])? as u8 != 0;
        let mut price = 0i32;
        let (_, breakdown) = game_string::written(m, |out| PRICE.target().call(m, [a, &raw mut price as usize, 0, kind as usize, p, 0, out]))?;
        let (days, time) = game_string::written(m, |out| DAYS.target().call(m, [a, kind as usize, p, 0, out]))?;
        let banner = if allowed { self.description(unit, navy)? } else { self.refusal(unit, navy, price)? };
        let written = if enabled {
            Some(write(
                "buildunit",
                Block::new().tag("country", page.actor.letters()).word("province", page.province.get()).quoted("unit", unit.name().key(m)?),
            ))
        } else {
            None
        };
        page.offer(recruit, banner.clone(), written, None)?;
        let mut cost = if navy { ship_number(price, 1) } else { format!("{:.1}", price as f32 / 1000.) }.into_bytes();
        cost.push(0xa4);
        let cost_tip = if allowed {
            let mut upkeep = 0i32;
            if navy {
                SHIP_UPKEEP.target().call(m, [a, &raw mut upkeep as usize, kind as usize, 0])?;
            } else {
                UPKEEP.target().call(m, [a, &raw mut upkeep as usize, kind as usize, 0, 0, 0])?;
            }
            let monthly = game_string::written(m, |out| MONTHLY.target().call(m, [out, &raw const upkeep as usize]))?.1;
            Tip::new(text(breakdown)?, text(game_string::localized_with(m, c"MACRO_MAINTENANCE_COST".as_ptr() as usize, &[(c"COST", &monthly)])?)?)
        } else {
            banner.clone()
        };
        let mut values = vec![
            (c"unit_name", Label(unit_text(m, unit, UnitType::DISPLAY_NAME)?), banner.clone()),
            (c"icon_type", Frame(kind + 1), unit_text(m, unit, UnitType::KIND_NAME)?.into()),
            (c"unit_cost", Label(text(cost)?), cost_tip),
            (c"unit_buildtime", Label(self.duration(days as i32)?), if allowed { text(time)?.into() } else { banner.clone() }),
        ];
        if navy {
            let power = unit.trade_power(m)?;
            let mut trade = game_string::localized(m, c"TRADE_POWER".as_ptr() as usize)?;
            trade.extend(b": \xa7Y");
            trade.extend(decimal(m, power)?);
            trade.extend(b"\xa7!");
            values.push((
                c"trade_power",
                Label(if power > 0 { text(ship_number(power, 1))? } else { GameText::empty() }),
                Tip::new(text(trade)?, details::name(m, "UNIT_TRADE_POWER_DESC")?),
            ));
            for (name, key, n, why, fraction) in [
                (c"size_value", c"HULL", unit.hull(m)?, "HULLDESC", false),
                (c"cannons_value", c"CANNON", unit.cannons(m)?, "CANNONDESC", false),
                (c"speed_value", c"SPEED", unit.speed(m)?, "SPEEDDESC", true),
            ] {
                let label = if fraction { ship_number(n, 2) } else { n.to_string() };
                values.push((name, Label(text(label)?), Tip::new(number(m, key, c"VALUE", n, fraction)?, details::name(m, why)?)));
            }
            values.push((c"unit_men", Label(sailors(unit.manpower_cost(m)? / 1000)?), banner.clone()));
        } else {
            for (name, key, n, why) in [
                (c"fire_offensive", c"OFFENSEFIRE", unit.fire_offensive(m)?, "FIREDESCR"),
                (c"fire_defensive", c"DEFENSEFIRE", unit.fire_defensive(m)?, "FIREDESCR"),
                (c"shock_offensive", c"OFFENSESHOCK", unit.shock_offensive(m)?, "SHOCKDESCR"),
                (c"shock_defensive", c"DEFENSESHOCK", unit.shock_defensive(m)?, "SHOCKDESCR"),
                (c"morale_offensive", c"OFFENSEMORALE", unit.morale_offensive(m)?, "MORALEDESCR"),
                (c"morale_defensive", c"DEFENSEMORALE", unit.morale_defensive(m)?, "MORALEDESCR"),
            ] {
                let tip = if n > 0 { Tip::new(number(m, key, c"VALUE", n, false)?, details::name(m, why)?) } else { Tip::default() };
                values.push((name, Frame(n + 1), tip));
            }
        }
        Ok(RecruitmentRow { recruit: Some(recruit), enabled, banner, values })
    }
    fn description(&self, unit: UnitType, navy: bool) -> GResult<Tip> {
        let m = self.m;
        let main = details::name(m, if navy { "RECRUIT_SHIP" } else { "RECRUIT_REGIMENT" })?;
        let mut delayed = game_string::written(m, |out| INFO.target().call(m, [self.ctx.country.addr(), out, unit.addr(), 0, self.p.addr()]))?.1;
        delayed.extend(b"\n--------------\n");
        let hint = match unit.kind(m)? {
            3 => details::name(m, "HINT_HEAVYSHIPS_TEXT")?,
            4 => details::name(m, "HINT_LIGHTSHIPS_TEXT")?,
            5 => details::name(m, "HINT_GALLEYS_TEXT")?,
            6 => details::name(m, "HINT_TRANSPORTS_TEXT")?,
            _ => unit_text(m, unit, UnitType::DESCRIPTION)?,
        };
        delayed.extend(hint.as_bytes());
        Ok(Tip::new(main, text(delayed)?))
    }
    fn refusal(&self, unit: UnitType, navy: bool, price: i32) -> GResult<Tip> {
        let m = self.m;
        let country = self.ctx.country;
        let a = country.addr();
        let (allowed, reason) = game_string::written(m, |out| CAN.target().call(m, [a, self.p.addr(), unit.addr(), 0, 0, 1, out, 0, 0, 0]))?;
        if navy && allowed as u8 == 0 {
            return Ok(text(reason)?.into());
        }
        let tag = self.p.controller(m)?;
        let controller = crate::country(m, self.ctx, tag)?;
        let subject = controller.overlord(m)? == self.ctx.player && (navy || overview::dlc(m, domain::internal::scales::ESTATES)?);
        let men = unit.manpower_cost(m)?;
        let main = if tag != self.ctx.player && !subject {
            details::name(m, "PROVINCE_OCCUPIED")?
        } else if navy && m.i32(a + domain::SAILORS)? < men {
            number(m, c"NOSAILORS", c"NUMBER", men / 1000, false)?
        } else if !navy && country.manpower(m)? < men {
            number(m, c"NOMANPOWER", c"NUMBER", men / 1000 * 1000, false)?
        } else if price > country.treasury(m)? {
            number(m, if navy { c"AFFORD_SHIP_COST" } else { c"AFFORD_REGIMENT" }, c"COST", price, true)?
        } else if crate::modifiers::has(m, a, FACTION_LIMIT)? {
            let faction = country.ruling_faction(m)?;
            if faction == 0 {
                return Ok(text(reason)?.into());
            }
            let def = m.ptr(faction + FACTION_TYPE)?;
            let mut scope = crate::conditions::Scope::new(m, Tag(RouteOptions::NO_TAG), 0)?;
            let alt = m.ptr(def + ALT_NAME_LENGTH)? != 0 && VERDICT.target().call(m, [def + ALT_NAME_TRIGGER, scope.address()])? as u8 != 0;
            let key = game_string::read(m, def + if alt { ALT_NAME } else { FACTION_NAME })?;
            let key = std::ffi::CString::new(key).map_err(|e| e.to_string())?;
            let name = game_string::localized(m, key.as_ptr() as usize)?;
            text(game_string::localized_with(m, c"FACTION_FORCE_LIMIT".as_ptr() as usize, &[(c"FACTION", &name)])?)?
        } else if subject {
            let mut liberty = 0i32;
            LIBERTY.target().call(m, [controller.addr(), &raw mut liberty as usize, 0, 0, 0])?;
            let limit = m.i32(m.at(LIBERTY_LIMIT))?;
            if liberty > limit {
                text(game_string::localized_with(
                    m,
                    c"LD_TOO_HIGH_FOR_CONSTRUCTION".as_ptr() as usize,
                    &[(c"MAX", &decimal(m, limit)?), (c"VAL", &decimal(m, liberty)?)],
                )?)?
            } else {
                text(reason)?
            }
        } else {
            text(reason)?
        };
        Ok(main.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_lists_release_all_nodes_even_when_only_four_units_fit() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn supply(province: usize, out: usize) -> usize {
            unsafe {
                *(out as *mut usize) = province;
            }
            out
        }
        extern "C" fn release(node: usize, size: usize) -> usize {
            unsafe {
                *(node as *mut usize) = size;
            }
            0
        }
        let image = Image::new();
        image
            .function(ARMY.target().rva(), supply as *const ())
            .function(NAVY.target().rva(), supply as *const ())
            .function(game_heap::DELETE.rva(), release as *const ());
        for navy in [false, true] {
            let storage = Object::new(Province::SIZE);
            for i in 0..6 {
                storage.set(i * NODE_SIZE, &(storage.at() + i).to_le_bytes());
                if i < 5 {
                    storage.set(i * NODE_SIZE + NEXT, &(storage.at() + (i + 1) * NODE_SIZE).to_le_bytes());
                }
            }
            let units = unit_types(image.memory(), Province::from_addr(storage.at()).unwrap(), navy).unwrap();
            assert_eq!(units.len(), 4);
            for (i, unit) in units.iter().enumerate() {
                assert_eq!(unit.addr(), storage.at() + i);
            }
            for i in 0..6 {
                assert_eq!(image.memory().ptr(storage.at() + i * NODE_SIZE).unwrap(), NODE_SIZE);
            }
        }
    }
    #[test]
    fn ship_values_truncate_and_sailors_keep_the_sprite() {
        assert_eq!(ship_number(1999, 1), "1.9");
        assert_eq!(ship_number(3019, 2), "3.01");
        assert_eq!(ship_number(-9, 2), "-0.00");
        assert_eq!(sailors(100).unwrap().as_bytes(), b"100\xa3icon_sailors\xa3");
    }
}
