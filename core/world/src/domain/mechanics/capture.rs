use super::*;
mod celestial;
mod imperial;
mod papal;
mod powers;
pub(super) mod religion;
use crate::{
    conditions::{self, Scope},
    country,
    domain::date_text,
    power, Country,
};
use eu4_harmony_core_native::{
    containers, game_string,
    objects::{campaign::functions::COUNTRY_NAME, Province, ProvinceGeometry},
    points::GameFunction,
};
use eu4_harmony_remote::choices::PowerKind;
use std::ffi::{CStr, CString};
#[cfg(test)]
use {imperial::league_choice, powers::select_advancement};
const GP_TECH_COST: GameFunction<3> = GameFunction::at(0x7cb730);
const CONTINENT_NAME: usize = 0x48;
const AGE_ABILITY_EFFECTS: GameFunction<3> = GameFunction::at(0x8b400);
const ABILITY_POTENTIAL: usize = 0x20;
const POSSESSIVE: GameFunction<1> = GameFunction::at(0x289600);
const COUNT_TIERS: GameFunction<1> = GameFunction::at(0x7b1b50);
const CAN_START: GameFunction<1> = GameFunction::at(0x960a00);
const CAN_RESET: GameFunction<2> = GameFunction::at(0x964260);
const DEBATE_YEARS: usize = 0x233f75c;
const DEBATE_PRESTIGE: usize = 0x233f778;
const AGE_ABSOLUTISM_FACTORS: GameFunction<2> = GameFunction::at(0x8ca30);
const AGE_ICON_TOOLTIP: GameFunction<2> = GameFunction::at(0x8d1a0);
pub(in crate::domain) const AGE_ABSOLUTISM: usize = 0xe8;
const AGE_RELIGIOUS_CONFLICT: usize = 0xe9;
const OBJECTIVE_LINES: usize = 0x50;
pub(in crate::domain) const SIGNED_BALANCE: GameFunction<5> = GameFunction::at(0x14bca50);
const DEVELOPMENT: GameFunction<4> = GameFunction::at(0x7cf0c0);
const AUTHORITY: GameFunction<4> = GameFunction::at(0x707aa0);
const MANDATE: GameFunction<3> = GameFunction::at(0x713e30);
const WIN: GameFunction<1> = GameFunction::at(0x962fe0);
const END: GameFunction<2> = GameFunction::at(0x962ee0);
const FEDERATION_NAME: GameFunction<2> = GameFunction::at(0x731010);
pub(in crate::domain) const POWERS: usize = 0x1e58;
const RANK_STRIDE: usize = 12;
const RATING: usize = 0x2298;
const INSTITUTIONS: usize = 0xc68;
const OBJECTIVES: usize = 0xb0;
const OBJECTIVE_KEY: usize = 0xf0;
const PROGRESS: usize = 0x60;
const CONTROLLER: usize = eu4_harmony_core_native::objects::country::Curia::CONTROLLER;
const NATIVE_STATE: usize = 0x9a78;
const FEDERATION: usize = 0x48;
const AGE_MONTHS: usize = 0x233e554;
const OBJECTIVE_MET: usize = 0x30;
const AGE_TITLE: GameFunction<2> = GameFunction::at(0x8b9b0);
const OBJECTIVE_TITLE: GameFunction<2> = GameFunction::at(0x8b230);
const CONDITION_MARK: GameFunction<4> = GameFunction::at(0x14bf690);
const AGE_LINES: GameFunction<6> = GameFunction::at(0xb98260);
static AGE_LIST: CheckedCall<1> = CheckedCall::direct(0xb8538b, "e8 90 55 51 ff", "Ages in database order");
static AGE_TRIGGER: CheckedCall<1> = CheckedCall::direct(0xb8544a, "e8 41 7d 50 ff", "Age start condition");
const AGE_DESCRIPTION: GameFunction<2> = GameFunction::at(0x8b9e0);
const ELECTORS: usize = 0x80;
const NEXT_ELECTOR: usize = 0x10;
const VOTE: usize = 0x1880;
const FREE_CITY: GameFunction<1> = GameFunction::at(0x40a790);
const DEBATE_EFFECTS: GameFunction<4> = GameFunction::at(0x967420);
const PAPAL_CHANCE: GameFunction<3> = GameFunction::at(0xdb7b20);
const FINISHED: GameFunction<0> = GameFunction::at(0x12cdeb0);
const COUNCIL: GameFunction<0> = GameFunction::at(0x12cdfb0);
const FED_MEMBERS: usize = 0x28;
const LEADER: usize = 0x20;
const COHESION: usize = 0x40;
const UNIFIED: usize = 0x9a80;
use eu4_harmony_core_native::objects::country::{Cardinal, Curia};
const INVESTED: usize = 0x60;
const MONTHLY_SPLENDOR: usize = 0x8b;
const INCIDENT_EVENT: GameFunction<1> = GameFunction::at(0x6ee1d0);
use crate::domain::CheckedCall;
static TRIBUTE: CheckedCall<1> = CheckedCall::direct(0xe271d9, "e8 f2 b3 cf ff", "Tributary subject type in the celestial empire");
const OBJECTIVE_DESCRIPTION: GameFunction<2> = GameFunction::at(0x8b270);
const LEADS: GameFunction<2> = GameFunction::at(0xa7f470);
const POTENTIAL: usize = 0x68;
const OFFICIAL: usize = 0x60;
const HERETIC: usize = 0x68;
const JOIN_LEAGUE: GameFunction<2> = GameFunction::at(0x3b9400);
const LEAVE_LEAGUE: GameFunction<2> = GameFunction::at(0x3b9b40);
const LEAGUE_STATE: usize = 0x241c;
const LEAGUE_COUNTRIES: usize = 0x628;
const MAY_ADVANCE: GameFunction<4> = GameFunction::at(0x7314c0);
const ADVANCEMENT_EFFECTS: GameFunction<3> = GameFunction::at(0x733020);
const ADVANCEMENTS_DB: usize = 0x242bc18;
const ADVANCEMENT_KEY: usize = 0x10;
const ADVANCEMENT_SPRITE: usize = 0x30;
const ADVANCEMENTS: usize = 0x20;
const ADOPTED: usize = 0x48;

pub(super) fn points() -> Vec<Point> {
    use crate::domain::governance::reforms;
    let mut points = vec![
        Point::keep(0xdea3bc, "48 8b 58 28 48 63 40 34", "Age ability scope conditions")
            .uses(&[ABILITY_POTENTIAL + containers::ARRAY_DATA, ABILITY_POTENTIAL + containers::ARRAY_COUNT]),
        Point::keep(POSSESSIVE, "40 53 48 83 ec 20 48 8b 11 48 8b d9", "Country adjective for golden eras and parliament"),
        Point::keep(COUNT_TIERS, "48 83 ec 08 4c 8b 49 30 45 33 c0 4c 8b 51 38 4f", "Count reforms that advance the tier"),
        Point::keep(0x1435a08, "49 63 bf 68 9a 00 00 4c 8d 68 38", "Top bar reform progress and reform stack")
            .uses(&[reforms::REFORM_PROGRESS, reforms::STACK]),
        Point::keep(0x1435a73, "41 39 44 24 74", "Final government reform tier").uses(&[reforms::TIERS + containers::ARRAY_COUNT]),
        Point::keep(CAN_START, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 51", "Check parliament debate cooldown"),
        Point::keep(CAN_RESET, "48 89 5c 24 10 48 89 74 24 18 57 48 81 ec c0 00", "Check parliament reset and describe blockers"),
        Point::keep(0x12bfe13, "8b 05 43 f9 07 01", "Usual parliament debate length").uses(&[DEBATE_YEARS]),
        Point::keep(0x12bfe31, "8b 05 41 f9 07 01", "Prestige at stake in a debate").uses(&[DEBATE_PRESTIGE]),
        Point::keep(GP_TECH_COST, "48 89 5c 24 10 55 56 57 41 56 41 57 48 8d 6c 24", "Great power technology cost"),
        Point::keep(0x115246e, "48 8b 98 60 05 00 00 48 83 c3 48", "Capital continent and name").uses(&[Province::CONTINENT, CONTINENT_NAME]),
        Point::keep(AGE_ABILITY_EFFECTS, "48 89 5c 24 18 48 89 54 24 10 55 56 57 48 8d 6c", "Age ability effects"),
        Point::keep(AGE_ABSOLUTISM_FACTORS, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "Age absolutism factors"),
        Point::keep(AGE_ICON_TOOLTIP, "48 89 5c 24 18 48 89 74 24 20 48 89 54 24 10 55", "Age icon tooltip"),
        Point::keep(0xdecbde, "44 38 80 e8 00 00 00", "Age allows absolutism").uses(&[AGE_ABSOLUTISM]),
        Point::keep(0xdecac8, "44 38 80 e9 00 00 00", "Age allows religious conflict").uses(&[AGE_RELIGIOUS_CONFLICT]),
        Point::keep(0xde8d80, "48 89 5c 24 08 48 89 7c 24 10 55 48 8d 6c 24 e0", "Age objective trigger tooltip"),
        Point::keep(0xde8e98, "ff 50 50", "Describe the age objective conditions").uses(&[OBJECTIVE_LINES]),
        Point::keep(SIGNED_BALANCE, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Signed monthly balance"),
        AGE_LIST.point(),
        AGE_TRIGGER.point(),
        Point::keep(0xb85471, "8b 15 dd 90 7b 01", "Months until the next age").uses(&[AGE_MONTHS]),
        Point::keep(0xb85226, "ff 50 30", "Age objective verdict").uses(&[OBJECTIVE_MET]),
        Point::keep(AGE_TITLE, "40 53 48 83 ec 20 48 83 79 28 10 48 8b da 48 8d", "Age name"),
        Point::keep(OBJECTIVE_TITLE, "40 53 48 83 ec 20 48 8b da 48 8d 91 f0 00 00 00", "Age objective name").uses(&[OBJECTIVE_KEY]),
        Point::keep(CONDITION_MARK, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 57", "Condition verdict icon"),
        Point::keep(AGE_LINES, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 55", "Age start condition lines"),
        Point::keep(OBJECTIVE_DESCRIPTION, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20 48", "Age objective description"),
        Point::keep(JOIN_LEAGUE, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Check entry to a religious league"),
        Point::keep(LEAVE_LEAGUE, "48 89 5c 24 08 48 89 74 24 10 55 57 41 55 41 56", "Check departure from a religious league"),
        Point::keep(LEADS, "48 89 5c 24 08 57 48 83 ec 20 48 8b da 48 8b f9", "Leader of a religious league"),
        Point::keep(0xdeb427, "49 8b 5d 70 49 63 45 7c", "Age objective potential trigger").uses(&[POTENTIAL + containers::ARRAY_DATA]),
        Point::keep(0x115cd23, "4c 8b 68 60", "Official faith").uses(&[OFFICIAL]),
        Point::keep(0x115cd30, "4c 8b 78 68", "Opposing faith").uses(&[HERETIC]),
        Point::keep(0x115cd49, "83 b8 1c 24 00 00 01", "Religious leagues active").uses(&[LEAGUE_STATE]),
        Point::keep(0x115d0e9, "4d 8b b4 24 28 06 00 00 49 8b 84 24 30 06 00 00", "League members").uses(&[LEAGUE_COUNTRIES]),
        TRIBUTE.point(),
        Point::keep(INCIDENT_EVENT, "40 53 48 83 ec 20 48 8b d9 e8 f2 6e 01 01 84 c0", "Resolve an imperial incident event by script name"),
        Point::keep(FREE_CITY, "40 53 48 83 ec 20 48 8b 99 20 14 00 00 48 85 db", "Free city government attribute"),
        Point::keep(DEBATE_EFFECTS, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Format current debate effects"),
        Point::keep(PAPAL_CHANCE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 48", "Curia election odds"),
        Point::keep(FINISHED, "48 89 5c 24 08 57 48 83 ec 20 48 8b 05 b7 1f 07", "Council of Trent finished"),
        Point::keep(COUNCIL, "40 53 48 83 ec 20 48 8b 05 bb 1e 07 01 80 b8 66", "Council of Trent active"),
        Point::keep(0xf4a8c9, "48 8b 42 30 48 2b 42 28", "Federation member tags").uses(&[FED_MEMBERS]),
        Point::keep(0xf4a8dd, "48 8b 4a 20", "Federation leader").uses(&[LEADER]),
        Point::keep(0xf4a90a, "f7 6a 40", "Federation cohesion").uses(&[COHESION]),
        Point::keep(0xf4abf4, "80 b9 80 9a 00 00 00", "Unified federation").uses(&[UNIFIED]),
        Point::keep(0x12d02b0, "4c 8b 45 48", "Active cardinals").uses(&[Curia::CARDINALS + containers::ARRAY_DATA]),
        Point::keep(0x12d02b8, "49 8b 4e 20", "Cardinal province").uses(&[Cardinal::PROVINCE]),
        Point::keep(0x12c5049, "48 8b 47 60 69 0c 90 e8 03 00 00", "Influence invested by tag index").uses(&[INVESTED]),
        Point::keep(0xdec599, "41 b8 8b 00 00 00", "Monthly splendor modifier").uses(&[MONTHLY_SPLENDOR]),
        Point::keep(AGE_DESCRIPTION, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20 48", "Localized current age description"),
        Point::keep(0x115ddfa, "49 8b be 80 00 00 00", "Imperial elector chain").uses(&[ELECTORS]),
        Point::keep(0x115de45, "48 8b 47 10", "Next imperial elector").uses(&[NEXT_ELECTOR]),
        Point::keep(0x1168a02, "48 8b 80 80 18 00 00", "Preferred candidate tag").uses(&[VOTE]),
        Point::keep(DEVELOPMENT, "44 88 4c 24 20 4c 89 44 24 18 48 89 4c 24 08 55", "Great power development with subjects"),
        Point::keep(AUTHORITY, "48 89 5c 24 08 44 88 4c 24 20 55 56 57 41 54 41", "Monthly imperial authority"),
        Point::keep(MANDATE, "4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Monthly mandate"),
        Point::keep(WIN, "48 8b 41 50 48 85 c0 74 27 69 40 1c 2c 01 00 00", "Debate support percentage"),
        Point::keep(END, "48 89 5c 24 18 57 48 83 ec 20 48 8b da 4c 8b 41", "Debate end date"),
        Point::keep(MAY_ADVANCE, "48 89 5c 24 20 4c 89 44 24 18 48 89 54 24 10 48", "Check federation advancement"),
        Point::keep(ADVANCEMENT_EFFECTS, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 56 41", "Federation advancement effects"),
        Point::keep(0x7334ca, "48 8b 05 47 87 cf 01", "Federation advancement database").uses(&[ADVANCEMENTS_DB]),
        Point::keep(0xf4d09f, "48 83 c7 10", "Advancement key").uses(&[ADVANCEMENT_KEY]),
        Point::keep(0xf4947f, "48 83 c2 30", "Advancement icon").uses(&[ADVANCEMENT_SPRITE]),
        Point::keep(0xf4ce52, "4c 63 60 34", "Advancement count").uses(&[ADVANCEMENTS + containers::ARRAY_COUNT]),
        Point::keep(0xf4ce60, "49 8b 4f 28", "Advancement definitions").uses(&[ADVANCEMENTS + containers::ARRAY_DATA]),
        Point::keep(0xf497dd, "48 63 48 5c", "Adopted advancement count").uses(&[ADOPTED + containers::ARRAY_COUNT]),
        Point::keep(0xf497ee, "48 8b 40 50", "Adopted advancements").uses(&[ADOPTED + containers::ARRAY_DATA]),
        Point::keep(FEDERATION_NAME, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48", "Federation name"),
        Point::keep(0x115354e, "4c 8b b5 58 1e 00 00 49 8b 7e 10", "Great power table").uses(&[POWERS]),
        Point::keep(0x1153566, "49 3b 7e 18 73 57 48 8b 1f 48 83 c7 0c", "Great power record stride").uses(&[RANK_STRIDE]),
        Point::keep(0x1152973, "8b 8a 98 22 00 00", "Institution-adjusted score").uses(&[RATING]),
        Point::keep(0x1152b81, "49 8b 90 68 0c 00 00 49 8b 80 70 0c 00 00", "Embraced institutions").uses(&[INSTITUTIONS]),
        Point::keep(0xdeb3fd, "49 8b 8e b0 00 00 00 49 8b 86 b8 00 00 00", "Current age objectives").uses(&[OBJECTIVES]),
        Point::keep(0xde8b5b, "48 8d 96 f0 00 00 00", "Age objective localisation key").uses(&[OBJECTIVE_KEY]),
        Point::keep(0xde9133, "ff 50 60", "Objective progress in country scope").uses(&[PROGRESS]),
        Point::keep(0x12d320a, "49 8b 47 24", "Curia controller tag").uses(&[CONTROLLER]),
        Point::keep(0x12d3877, "41 6b 9f e4 00 00 00 64", "Reform desire").uses(&[curia::DESIRE]),
        Point::keep(0xf4a5ac, "4c 8b b9 78 9a 00 00", "Native country state").uses(&[NATIVE_STATE]),
        Point::keep(0xf4a5c9, "4d 8b 7f 48", "Current federation").uses(&[FEDERATION]),
    ];
    points.extend(celestial::points());
    points.extend(imperial::points());
    points.extend(powers::points());
    points.extend(religion::points());
    points.extend(papal::points());
    points
}

fn aggregate(m: &Memory, f: impl FnOnce(usize) -> Result<usize, String>) -> GResult<Tip> {
    let (main, delayed) = crate::domain::dialogs::hover::topbar::with_tooltip_aggregate(m, |out| f(out).map(|_| ()))?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn format_text(m: &Memory, key: &CStr, args: &[(&CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, args)?)
}

fn text(bytes: impl AsRef<[u8]>) -> GResult<GameText> {
    GameText::from_bytes(bytes).map_err(|_| "mechanic text exceeds the publication limit".to_string().into())
}
pub(super) fn number(value: impl std::fmt::Display) -> GResult<GameText> {
    text(value.to_string())
}
pub(super) fn localized(m: &Memory, key: &str) -> GResult<GameText> {
    let name = CString::new(key).map_err(|e| e.to_string())?;
    text(game_string::localized(m, name.as_ptr() as usize)?)
}
pub(super) fn nation(m: &Memory, tag: Tag) -> GResult<GameText> {
    let name = COUNTRY_NAME.call(m, [std::ptr::from_ref(&tag.0) as usize, 0, 0, 0])?;
    text(game_string::read(m, name)?)
}
fn combine(label: &GameText, detail: &[u8]) -> GResult<GameText> {
    if detail.is_empty() {
        return Ok(label.clone());
    }
    text([label.as_bytes(), b"\n", detail].concat())
}
fn fixed(value: i32) -> GResult<GameText> {
    text(format!("{:.2}", crate::thousandths(value)))
}
impl Page {
    fn new(window: Window, actor: Tag) -> Self {
        Self {
            debating: false,
            enacted: false,
            can_start: false,
            can_reset: false,
            empire: Default::default(),
            papacy: Default::default(),
            is_member: false,
            can_change_membership: false,
            can_add: false,
            can_dismantle: false,
            can_pick_bull: false,
            tips: vec![],
            age_icons: vec![],
            era: Era::Available,
            unified: false,
            cohesion: 0,
            age_key: GameText::empty(),
            council: Council::Absent,
            window,
            actor,
            ruler: None,
            title: GameText::empty(),
            value: GameText::empty(),
            secondary: GameText::empty(),
            growth: GameText::empty(),
            description: GameText::empty(),
            breakdown: GameText::empty(),
            rows: vec![],
            actions: vec![],
        }
    }
    fn choice(&self, id: &str, allowed: bool, tooltip: impl Into<Tip>, written: String) -> GResult<Choice> {
        let command = if allowed && self.actor.normal() {
            Some(Command { window: self.window, actor: self.actor, identity: text(id)?, written: text(written)? })
        } else {
            None
        };
        let Tip { main: tooltip, delayed } = tooltip.into();
        Ok(Choice { tooltip, delayed, command })
    }
    fn ruler(&mut self, m: &Memory, tag: Tag) -> GResult<()> {
        if tag.normal() {
            self.ruler = Some(tag);
            self.title = nation(m, tag)?
        }
        Ok(())
    }
}

pub(super) fn read(m: &Memory, ctx: &World, window: Window) -> GResult<Page> {
    let mut p = Page::new(window, ctx.player.seen_as());
    let c = country(m, ctx, p.actor)?;
    match window {
        Window::Ages => age(m, ctx, c, &mut p)?,
        Window::Empire | Window::Celestial => imperial::empire_page(m, ctx, &mut p)?,
        Window::Parliament => debate(m, c, &mut p)?,
        Window::Factions => faction_page(m, c, &mut p)?,
        Window::GreatPowers => powers::ranking(m, ctx, &mut p)?,
        Window::Papacy => papal::papacy(m, ctx, c, &mut p)?,
        Window::Natives => powers::natives(m, c, &mut p)?,
        Window::ReligiousReforms | Window::Blessings => religion::read(m, ctx, c, &mut p)?,
    }
    if p.rows.len() > 4096 {
        return Err("mechanic row limit exceeded".to_string().into());
    }
    Ok(p)
}
pub(super) fn government_reforms(m: &Memory, ctx: &World) -> GResult<ReformStatus> {
    use crate::domain::governance::reforms;
    let tag = ctx.player.seen_as();
    if tag.kind() == 7 || !tag.normal() {
        return Ok(ReformStatus::default());
    }
    let c = country(m, ctx, tag)?;
    let government = c.government(m)?;
    if government == 0 {
        return Ok(ReformStatus::default());
    }
    let kind = m.ptr(government + reforms::TYPE)?;
    if kind == 0 {
        return Ok(ReformStatus::default());
    }
    let tiers = COUNT_TIERS.call(m, [government + reforms::STACK])? as i32;
    let mut cost = 0i32;
    reforms::SELECT_COST.call(m, [government, &raw mut cost as usize, tiers as usize])?;
    let full = m.i32(kind + reforms::TIERS + containers::ARRAY_COUNT)? == tiers;
    let progress = reform_frame(m.i32(c.addr() + reforms::REFORM_PROGRESS)?, cost, full);
    let blocked = if let Some(religion) = c.state_religion(m)? {
        m.u8(religion.addr() + strip::REFORMS)? != 0 && strip::REFORM_DLC.call(m, [])? as u8 != 0 && m.u8(c.addr() + strip::REFORMED)? == 0
    } else {
        false
    };
    Ok(ReformStatus { enabled: !blocked, progress: Some(progress) })
}

fn reform_frame(value: i32, cost: i32, full: bool) -> i32 {
    if full || cost <= 0 {
        100
    } else {
        ((i64::from(value) * 1000 / i64::from(cost)) as i32).wrapping_mul(100) / 1000
    }
}

fn progress(value: i32, required: i32) -> u8 {
    if required <= 0 {
        return 0;
    }
    (i64::from(value) * 100 / i64::from(required)).clamp(0, 100) as u8
}

pub(in crate::domain) fn current_age_tooltip(m: &Memory, ctx: &World) -> GResult<(Vec<u8>, Vec<u8>)> {
    use eu4_harmony_core_native::objects::{Age, RouteOptions};
    let Some(age) = ctx.world.age(m)? else { return Ok(Default::default()) };
    let title = |at| -> GResult<Vec<u8>> {
        let name = game_string::written(m, |out| AGE_TITLE.call(m, [at, out]))?.1;
        Ok([b"\xa7Y".as_slice(), &name, b"\xa7!\n"].concat())
    };
    let mut main = title(age.addr())?;
    let tag = ctx.player.seen_as();
    if tag.normal() && m.u8(m.at(ages::MANDATE_OF_HEAVEN))? != 0 {
        let mut scope = Scope::new(m, tag, 0)?;
        for obj in containers::pointers(m, age.addr() + OBJECTIVES, ages::MOST)? {
            if !scope.holds(obj + POTENTIAL)? {
                continue;
            }
            let met = m.call(m.vslot(obj, OBJECTIVE_MET)?, &[obj, scope.address()])? as u8;
            main.extend(game_string::written(m, |out| CONDITION_MARK.call(m, [out, met as usize, 0, 0]))?.1);
            main.extend(game_string::written(m, |out| OBJECTIVE_TITLE.call(m, [obj, out]))?.1);
            main.push(b'\n');
        }
        let splendor = country(m, ctx, tag)?.splendor(m)? / 1000;
        main.push(b'\n');
        main.extend(game_string::localized_with(m, c"CURR_SPLENDOR_AGE_TT".as_ptr() as usize, &[(c"VAL", splendor.to_string().as_bytes())])?);
    } else {
        main.extend(game_string::written(m, |out| AGE_DESCRIPTION.call(m, [age.addr(), out]))?.1);
    }
    let mut delayed = Vec::new();
    let db = ages::AGES.call(m, [])?;
    if db == 0 {
        return Ok((main, delayed));
    }
    let list = AGE_LIST.target().call(m, [db])?;
    let months = m.i32(m.at(AGE_MONTHS))?.to_string();
    let frame = age.frame(m)?;
    for ptr in containers::pointers(m, list, ages::MOST)? {
        let Some(next) = Age::from_addr(ptr) else { continue };
        if next.frame(m)? <= frame {
            continue;
        }
        delayed.extend(title(ptr)?);
        let mut scope = Scope::new(m, Tag(RouteOptions::NO_TAG), 0)?;
        let trigger = AGE_TRIGGER.target().call(m, [ptr])?;
        let lines = game_string::written(m, |out| AGE_LINES.call(m, [trigger, out, scope.address(), 0, 0, 0]))?.1;
        delayed.extend(game_string::localized_with(m, c"AGE_X_MONTHS_AFTER".as_ptr() as usize, &[(c"MONTH", months.as_bytes())])?);
        delayed.push(b'\n');
        delayed.extend(lines);
        delayed.push(b'\n');
    }
    Ok((main, delayed))
}

fn age_heading(name: &GameText) -> Vec<u8> {
    [b"\xa7Y".as_slice(), name.as_bytes(), b"\xa7!\n"].concat()
}

fn age_main(bytes: &[u8]) -> GResult<GameText> {
    text(bytes.strip_suffix(b"\n").unwrap_or(bytes))
}

fn age_rules(m: &Memory, p: &mut Page, age: usize) -> GResult<()> {
    let rules = localized(m, if m.u8(age + AGE_ABSOLUTISM)? != 0 { "ABSOLUTISM_RULES_ON" } else { "ABSOLUTISM_NOT_YET_TOOLTIP" })?;
    let factors = game_string::written(m, |out| AGE_ABSOLUTISM_FACTORS.call(m, [age, out]))?.1;
    p.tips.push((Field::Absolutism, age_main(&[rules.as_bytes(), &factors].concat())?.into()));
    let religion = if m.u8(age + AGE_RELIGIOUS_CONFLICT)? != 0 { "RELIGIOUS_CONFLICT_RULES_ON" } else { "RELIGIOUS_CONFLICT_RULES_OFF" };
    p.tips.push((Field::ReligiousConflict, localized(m, religion)?.into()));
    let db = ages::AGES.call(m, [])?;
    if db != 0 {
        let list = AGE_LIST.target().call(m, [db])?;
        for at in containers::pointers(m, list, ages::MOST)? {
            let Some(item) = eu4_harmony_core_native::objects::Age::from_addr(at) else { continue };
            let name = text(format!("icon_{}", item.key().key(m)?))?;
            let mut tip = aggregate(m, |out| AGE_ICON_TOOLTIP.call(m, [at, out]))?;
            tip.main = age_main(tip.main.as_bytes())?;
            p.age_icons.push((name, tip));
        }
    }
    Ok(())
}

fn age(m: &Memory, ctx: &World, c: Country, p: &mut Page) -> GResult<()> {
    use ages::*;
    use eu4_harmony_core_native::objects::campaign::functions::MONTH_YEAR;
    let Some(age) = ctx.world.age(m)? else { return Ok(()) };
    let id = age.key().key(m)?;
    p.age_key = text(&id)?;
    p.title = localized(m, &id)?;
    age_rules(m, p, age.addr())?;
    let start = c.golden_era_start(m)?;
    if start > NO_GOLDEN_ERA {
        let mut end = start.saturating_add(GOLDEN_ERA_YEARS.read(m)?.saturating_mul(YEAR));
        eu4_harmony_core_native::objects::gui::functions::ADD_MONTHS.call(m, [std::ptr::from_mut(&mut end) as usize, c.golden_era_months(m)? as usize])?;
        p.era = if end > ctx.date { Era::Active } else { Era::Past };
        let whos = game_string::read(m, POSSESSIVE.call(m, [&raw const p.actor.0 as usize])?)?;
        let year = GameFunction::<1>::at(eu4_harmony_core_native::objects::campaign::functions::DATE_YEAR_FN);
        if p.era == Era::Active {
            p.secondary = format_text(m, c"IN_GOLDEN_AGE_TEXT", &[(c"WHOS", &whos)])?;
            let until = game_string::written(m, |out| GameFunction::<3>::at(MONTH_YEAR).call(m, [&raw const end as usize, out, 0]))?.1;
            let main = text(age_heading(&localized(m, "GOLDEN_ERA")?))?;
            let delayed = format_text(m, c"IN_GOLDEN_ERA_DESC", &[(c"UNTIL", &until)])?;
            p.tips.push((Field::GoldenEra, Tip::new(main, delayed)));
        } else {
            let from = year.call(m, [&raw const start as usize])? as i32;
            let to = year.call(m, [&raw const end as usize])? as i32;
            p.secondary =
                format_text(m, c"AFTER_GOLDEN_AGE_TEXT", &[(c"WHOS", &whos), (c"START", from.to_string().as_bytes()), (c"END", to.to_string().as_bytes())])?;
        }
    }
    p.description = text(game_string::written(m, |out| AGE_DESCRIPTION.call(m, [age.addr(), out]))?.1)?;
    p.value = number(c.splendor(m)? / 1000)?;
    let values = crate::modifiers::values(m, c.addr())?;
    let monthly = crate::modifiers::value(m, values, MONTHLY_SPLENDOR as i32)?;
    p.growth = text(game_string::written(m, |out| SIGNED_BALANCE.call(m, [out, &raw const monthly as usize, 2, 1, 0]))?.1)?;
    let mut breakdown = age_heading(&localized(m, "splendor")?);
    breakdown.extend(game_string::localized_with(m, c"SPLENDOR_MONTHLY_GAIN".as_ptr() as usize, &[(c"VAL", p.growth.as_bytes())])?);
    let scale = 1000i32;
    breakdown.extend(
        game_string::written(m, |out| crate::economy::FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, MONTHLY_SPLENDOR, &raw const scale as usize, 0, 0]))?.1,
    );
    p.breakdown = text(breakdown)?;
    let (may, help) = game_string::written(m, |out| MAY_ENACT_GOLDEN_ERA.call(m, [c.addr(), out]))?;
    p.actions.push((Action::GoldenEra, p.choice(&id, may as u8 != 0, text(help)?, golden_era_command(p.actor))?));
    let mut scope = Scope::new(m, p.actor, 0)?;
    for (index, obj) in containers::pointers(m, age.addr() + OBJECTIVES, MOST)?.into_iter().enumerate() {
        if !scope.holds(obj + POTENTIAL)? {
            continue;
        }
        let name = game_string::key(m, obj + OBJECTIVE_KEY)?;
        let mut row = Row::new(Group::Objectives, index as u64, localized(m, &name)?);
        row.sprite = text(format!("GFX_{name}"))?;
        let mut current = 0i32;
        let mut required = 0i32;
        m.call(m.vslot(obj, PROGRESS)?, &[obj, scope.address(), std::ptr::from_mut(&mut current) as usize, std::ptr::from_mut(&mut required) as usize])?;
        row.selected = current >= required;
        row.progress = progress(current, required);
        row.value = text(format!("{current}/{required}"))?;
        row.detail = text(game_string::written(m, |out| OBJECTIVE_DESCRIPTION.call(m, [obj, out]))?.1)?;
        // The row's objective is already in hand. Its virtual method
        // formats the objective's own conditions in country scope.
        let lines = m.vslot(obj, OBJECTIVE_LINES)?;
        row.choice.tooltip = text(game_string::written(m, |out| m.call(lines, &[obj, out, scope.address(), 0, 0, 0]))?.1)?;
        p.rows.push(row);
    }
    let had = taken(m, c)?;
    let cost = number(m.i32(m.at(ABILITY_COST))? / 1000)?;
    for ab in all_abilities(m)? {
        if ab.age(m)? != Some(age) {
            continue;
        }
        let key = ab.key().key(m)?;
        let index = ab.index(m)?;
        let mut row = Row::new(Group::Abilities, index as u64, localized(m, &key)?);
        row.sprite = text(format!("GFX_{key}"))?;
        row.selected = had.contains(&ab);
        row.value = cost.clone();
        let mut title = age_heading(&row.name);
        title.extend(game_string::written(m, |out| AGE_ABILITY_EFFECTS.call(m, [ab.addr(), out, p.actor.0 as usize]))?.1);
        let (may, help) = if row.selected {
            (false, title)
        } else {
            game_string::with_string(m, &title, |out| {
                let may = CAN_TAKE.call(m, [c.addr(), ab.addr(), out])? as u8 != 0;
                Ok((may, game_string::read(m, out)?))
            })?
        };
        row.applicable = row.selected || may || scope.holds(ab.addr() + ABILITY_POTENTIAL)?;
        row.choice = p.choice(&key, may, age_main(&help)?, command(p.actor, index))?;
        p.rows.push(row);
    }
    Ok(())
}

fn growth(m: &Memory, p: &mut Page, call: impl FnOnce(usize, usize) -> Result<usize, String>) -> GResult<()> {
    let mut value = 0i32;
    let (_, lines) = game_string::written(m, |out| call(std::ptr::from_mut(&mut value) as usize, out))?;
    p.growth = text(game_string::written(m, |out| SIGNED_BALANCE.call(m, [out, &raw const value as usize, 2, 1, 0]))?.1)?;
    p.breakdown = text(lines)?;
    Ok(())
}

fn faction_page(m: &Memory, c: Country, p: &mut Page) -> GResult<()> {
    use factions::*;
    for entry in containers::chain(m, m.ptr(c.addr() + FACTIONS)?, ENTRY_NEXT, MOST)? {
        let ty = m.ptr(entry + ENTRY_TYPE)?;
        let key = game_string::key(m, ty + TYPE_KEY)?;
        let skill = match m.i32(ty + TYPE_POWER)? {
            0 => PowerKind::Adm,
            1 => PowerKind::Dip,
            2 => PowerKind::Mil,
            _ => continue,
        };
        let index = m.i32(ty + TYPE_INDEX)?;
        let mut row = Row::new(Group::Factions, index as u64, localized(m, &key)?);
        let value = m.i32(entry + ENTRY_INFLUENCE)?;
        row.value = text(format!("{:.1}%", crate::thousandths(value)))?;
        let cost = power::cost(m, p.actor, BOOST_FACTION, skill, index)?;
        let can = value < MOST_INFLUENCE && cost <= power::points_of(m, c.addr(), skill)?;
        let help = combine(&row.name, format!("{cost}").as_bytes())?;
        row.choice = p.choice(&key, can, help, power::written(p.actor.letters(), BOOST_FACTION, skill, index))?;
        p.rows.push(row);
    }
    Ok(())
}

fn debate(m: &Memory, c: Country, p: &mut Page) -> GResult<()> {
    use parliament::*;
    let at = m.ptr(c.addr() + PARLIAMENT)?;
    if at == 0 {
        return Ok(());
    }
    let issue = debating(m, at)?;
    p.debating = issue.is_some();
    p.enacted = m.ptr(at + ENACTED)? != 0;
    p.can_start = !p.debating && CAN_START.call(m, [at])? as u8 != 0;
    let (can_reset, reason) = game_string::written(m, |out| CAN_RESET.call(m, [at, out]))?;
    p.can_reset = can_reset as u8 != 0;
    let reset = if p.can_reset { localized(m, "RESET_DEBATE_DELAYED")? } else { text(reason)? };
    p.tips.push((Field::ResetDebate, Tip::new(localized(m, "RESET_DEBATE")?, reset)));
    if p.can_start {
        let years = m.i32(m.at(DEBATE_YEARS))?.to_string();
        let prestige = m.i32(m.at(DEBATE_PRESTIGE))?.to_string();
        let delayed = format_text(m, c"START_DEBATE_TOOLTIP_DELAYED", &[(c"YEARS", years.as_bytes()), (c"PRESTIGE", prestige.as_bytes())])?;
        p.tips.push((Field::StartDebate, Tip::new(localized(m, "START_DEBATE_TOOLTIP")?, delayed)));
    }
    if let Some(key) = &issue {
        p.title = localized(m, key)?;
        let issue = m.ptr(m.ptr(at + DEBATE)? + ISSUE_KEY)?;
        let mut scope = Scope::new(m, Tag(0x2d2d2d), 0)?;
        p.description = text(game_string::written(m, |out| DEBATE_EFFECTS.call(m, [issue, out, p.actor.0 as usize, scope.address()]))?.1)?;
        p.value = text(format!("{}%", WIN.call(m, [at])? as u32))?;
        let mut end = 0i32;
        END.call(m, [at, std::ptr::from_mut(&mut end) as usize])?;
        p.secondary = date_text(m, end)?;
    } else {
        for (i, entry) in offered(m, at)?.into_iter().enumerate() {
            let key = game_string::key(m, entry + ISSUE_KEY)?;
            let mut row = Row::new(Group::Issues, i as u64, localized(m, &key)?);
            let allow = m.ptr(entry + ISSUE_ALLOW)?;
            let mut scope = Scope::new(m, p.actor, 0)?;
            let may = allow == 0 || scope.holds(allow)?;
            let help = if allow == 0 { row.name.clone() } else { combine(&row.name, &scope.formatted_lines(allow)?)? };
            row.choice = p.choice(&key, may, help, written_debate(p.actor, &key))?;
            p.rows.push(row);
        }
    }
    let seats = containers::array(m, at + SEATS, 4096)?;
    let name = game_string::written(m, |out| strip::PARLIAMENT_NAME.call(m, [at, out]))?.1;
    p.growth = format_text(m, c"PARL_NUM_SEATS", &[(c"NAME", &name), (c"NUM", seats.len().to_string().as_bytes())])?;
    let adjective = game_string::read(m, POSSESSIVE.call(m, [&raw const p.actor.0 as usize])?)?;
    p.breakdown = format_text(m, c"PARL_TITLE_TEXT", &[(c"NAME", &name), (c"ADJ", &adjective)])?;
    for at in seats {
        let Some(province) = Province::from_addr(m.ptr(at + SEAT_PROVINCE)?) else { continue };
        let id = province.id(m)? as u32;
        let name = match province.geometry(m)? {
            Some(g) => text(game_string::read(m, g.addr() + ProvinceGeometry::NAME)?)?,
            None => number(id)?,
        };
        let mut row = Row::new(Group::Seats, u64::from(id), name);
        row.selected = !p.debating || m.u8(at + SEAT_BACKS)? != 0;
        let bribe = seat_bribe(m, at)?;
        if let Some(issue) = &issue {
            if bribe != 0 && !row.selected {
                let key = game_string::key(m, bribe + BRIBE_KEY)?;
                let name = localized(m, &key)?;
                let trigger = m.ptr(bribe + BRIBE_SCRIPT)?;
                let (_from, mut scope) = Scope::with_province_from(m, p.actor, id)?;
                let may = trigger == 0 || scope.holds(trigger)?;
                let help = if trigger == 0 { name } else { combine(&name, &scope.formatted_lines(trigger)?)? };
                row.choice = p.choice(&format!("{issue}/{key}"), may, help, written_bribe(p.actor, id))?;
            }
        }
        p.rows.push(row);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const FRA: Tag = Tag(u64::from_le_bytes([b'F', b'R', b'A', 0, 1, 0, 0, 1]));
    const ENG: Tag = Tag(u64::from_le_bytes([b'E', b'N', b'G', 0, 2, 0, 0, 1]));

    #[test]
    fn reform_progress_uses_the_next_paid_tier() {
        assert_eq!(reform_frame(44_999, 100_000, false), 44);
        assert_eq!(reform_frame(0, 0, false), 100);
        assert_eq!(reform_frame(20_000, 100_000, true), 100);
        assert_eq!(reform_frame(3_000_000, 5_000_000, false), 60);
    }

    #[test]
    fn age_tooltip_preserves_embedded_lines_and_color_bytes() {
        assert_eq!(age_main(b"\xa7Yx\xa7!\ny\n").unwrap().as_bytes(), b"\xa7Yx\xa7!\ny");
        assert_eq!(age_main(b"").unwrap().as_bytes(), b"");
        assert_eq!(age_main(b"x").unwrap().as_bytes(), b"x");
    }

    #[test]
    fn progress_is_bounded_for_modded_objectives_and_cohesion() {
        assert_eq!(progress(12, 0), 0);
        assert_eq!(progress(-1, 1), 0);
        assert_eq!(progress(2, 3), 66);
        assert_eq!(progress(80_999, 100_000), 80);
        assert_eq!(progress(i32::MAX, 1), 100);
    }

    #[test]
    fn only_owned_variable_storage_is_charged() {
        for query in [Query::Empty, Query::Strip, Query::Window(Window::Empire)] {
            assert_eq!(query.variable_bytes(), 0)
        }
        assert_eq!(Snapshot::Empty.variable_bytes(), 0);
        let slot = Slot {
            kind: StripKind::Panel(Window::Empire),
            frame: 3,
            number: number(99).unwrap(),
            main_tooltip: text(b"HRE").unwrap(),
            delayed_tooltip: text(b"20").unwrap(),
            glow: true,
        };
        assert_eq!(Snapshot::Strip { slots: vec![slot].into_boxed_slice(), reforms: Default::default() }.variable_bytes(), size_of::<Slot>() + 7);
        let mut page = Page::new(Window::Ages, FRA);
        page.title = text([0xa7, 0xe0]).unwrap();
        page.actions.reserve(4);
        page.rows.reserve(5);
        let command = ages::command(FRA, 3);
        let mut row = Row::new(Group::Abilities, 3, text("abc").unwrap());
        row.sprite = text("GFX_test").unwrap();
        row.branch = text("xyz").unwrap();
        let pair = Tip::new(text("tip").unwrap(), text("detail").unwrap());
        page.tips.push((Field::GoldenEra, pair.clone()));
        page.age_icons.push((text("icon_age").unwrap(), pair.clone()));
        row.tips.push((Field::ReformToggle, pair.clone()));
        row.choice = page.choice("id", true, pair, command.clone()).unwrap();
        let field_bytes = size_of::<(Field, Tip)>() * (page.tips.capacity() + row.tips.capacity());
        let icon_bytes = size_of::<(GameText, Tip)>() * page.age_icons.capacity();
        page.rows.push(row);
        page.actions.push((Action::GoldenEra, page.choice("", false, text("locked").unwrap(), String::new()).unwrap()));
        let allocated = size_of::<Page>() + size_of::<Row>() * page.rows.capacity() + size_of::<(Action, Choice)>() * page.actions.capacity();
        let strings = 8 + 2 + 3 + 3 + 2 + command.len() + 6 + 8 + 4 * 9;
        assert_eq!(Snapshot::Window(Box::new(page)).variable_bytes(), allocated + field_bytes + icon_bytes + strings);
    }

    #[test]
    fn province_alone_cannot_authorize_a_replacement_bribe() {
        let mut page = Page::new(Window::Parliament, FRA);
        let order = parliament::written_bribe(FRA, 183);
        assert_eq!(order, r#"bribe={ country="FRA" province=183 }"#);
        let mut row = Row::new(Group::Seats, 183, GameText::empty());
        row.choice = page.choice("tax/gold", true, GameText::empty(), order.clone()).unwrap();
        let held = row.choice.command.clone().unwrap();
        page.rows.push(row);
        assert!(held.current(&page));
        page.actor = ENG;
        assert!(!held.current(&page));
        page.actor = FRA;
        for replacement in ["war/gold", "tax/prestige"] {
            page.rows[0].choice = page.choice(replacement, true, GameText::empty(), order.clone()).unwrap();
            assert!(!held.current(&page));
        }
        page.rows[0].choice = page.choice("tax/gold", false, GameText::empty(), order).unwrap();
        assert!(!held.current(&page));
    }

    #[test]
    fn a_pending_join_cannot_leave_the_league() {
        let mut p = Page::new(Window::Empire, FRA);
        let choice = league_choice(&p, "catholic", false, true, GameText::empty()).unwrap();
        let join = choice.command.clone().unwrap();
        assert_eq!(join.written.as_bytes(), br#"join_religion_league={ country="FRA" religion=catholic }"#);
        p.actions.push((Action::OfficialLeague, choice));
        assert!(join.current(&p));
        p.actions[0].1 = league_choice(&p, "catholic", true, true, GameText::empty()).unwrap();
        assert!(!join.current(&p));
    }

    #[test]
    fn advancement_requires_the_same_leader_and_available_option() {
        let mut page = Page::new(Window::Natives, FRA);
        let written = select_advancement(FRA, "example");
        assert_eq!(written, r#"select_federation_advancement={ members={ dummy="example" dummy="FRA" } }"#);
        let mut row = Row::new(Group::Advancements, 0, GameText::empty());
        row.choice = page.choice("1/example", true, GameText::empty(), written.clone()).unwrap();
        let held = row.choice.command.clone().unwrap();
        page.rows.push(row);
        assert!(held.current(&page));
        page.rows[0].choice = page.choice("2/example", true, GameText::empty(), written.clone()).unwrap();
        assert!(!held.current(&page));
        page.rows[0].choice = page.choice("1/example", false, GameText::empty(), written).unwrap();
        assert!(!held.current(&page));
    }

    #[test]
    fn only_displayed_actor_choices_are_orders() {
        let mut page = Page::new(Window::Ages, FRA);
        let written = ages::golden_era_command(FRA);
        assert_eq!(written, r#"enact_golden_age={ country="FRA" }"#);
        assert_eq!(ages::command(FRA, 7), r#"age_ability_command={ country="FRA" which=7 }"#);
        assert_eq!(empire::written_pass("reform"), r#"enact_imperial_reform={ which="reform" }"#);
        assert_eq!(curia::invest_text(FRA, 5), r#"invest_papal_influence_command={ country="FRA" index=5 }"#);
        let choice = page.choice("era", true, GameText::empty(), written.clone()).unwrap();
        let held = choice.command.clone().unwrap();
        assert!(!held.current(&page));
        page.actions.push((Action::GoldenEra, choice));
        assert!(held.current(&page));
        page.window = Window::Papacy;
        assert!(!held.current(&page));
        page.actor = Tag(0);
        assert!(page.choice("era", true, GameText::empty(), written).unwrap().command.is_none());
    }
}
