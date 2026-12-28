use super::{effect_tip, format_text, loc, text, Command, Institution, Offer};
use crate::{
    conditions::Scope,
    domain::{
        dialogs::hover::topbar::{describe, with_tooltip_aggregate},
        CheckedCall, ProvinceId, Tip,
    },
    economy::{localized, GameText, Value::Text},
    Country, GResult, Province, ProvinceArray, Tag,
};
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{world::scope, Institution as NativeInstitution, ProvinceGeometry, RouteOptions},
    points::{GameFunction, Point},
};
use std::mem::offset_of;

/// `(country, institution, reasons, with the cost) -> bool`: whether the
/// country may embrace the institution, writing why not into the
/// `std::string` reasons, as the institutions view and the command's check
/// ask it.
pub const CAN_EMBRACE: GameFunction<4> = GameFunction::at(0x3f6340);
/// `(country, out, institution, province or null)`: what embracing the
/// institution costs the country, i32 thousandths of a ducat into `out`.
pub const COST: GameFunction<4> = GameFunction::at(0x3f6b50);
/// `(country, out, institution, tooltip or null)`: share of development in
/// thousandths, optionally writing both the summary and the province costs.
pub const SHARE: GameFunction<4> = GameFunction::at(0x3f5510);
pub const MOST: usize = 1_000;
pub(in crate::domain) const BONUS: usize = 0x1d8;
const EMBRACED_EFFECT: usize = 0x3c0;
pub(in crate::domain) const SOURCES: GameFunction<3> = GameFunction::at(0x8e8ca0);
const SPREAD_ENTRY: usize = 0x854740;
const SPREAD: GameFunction<7> = GameFunction::at(SPREAD_ENTRY);
static ORIGIN_LINES: CheckedCall<6> = CheckedCall::direct(0x1016e52, "e8 09 14 b8 ff", "Institution origin conditions in province scope");
const ORIGIN_TRIGGER: usize = 0xc0;
const COUNT_CONDITIONS: usize = 0x60;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(SPREAD, "4c 89 4c 24 20 4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08", "Institution spread and its factors"),
        Point::keep(0x1017000, "e8 3b d7 83 ff", "Capital spread tooltip").uses(&[SPREAD_ENTRY]),
        Point::keep(0x1016f6b, "4d 8b 95 b0 14 00 00", "Capital for institution spread").uses(&[Country::CAPITAL]),
        Point::keep(0x1016fad, "41 8b 42 20", "Capital province scope").uses(&[Province::ID]),
        Point::keep(0x1016ceb, "41 8b b5 b8 14 00 00", "Default institution candidate").uses(&[Country::CAPITAL_ID]),
        Point::keep(0x1016cf5, "4d 8b bd 38 13 00 00 49 63 85 44 13 00 00", "Owned provinces in candidate order").uses(&[Country::OWNED, Country::OWNED_COUNT]),
        Point::keep(0x1016e35, "49 8d 8e c0 00 00 00", "Institution origin trigger").uses(&[ORIGIN_TRIGGER]),
        Point::keep(0x1016d58, "49 63 be d4 00 00 00", "Institution origin condition count").uses(&[ORIGIN_TRIGGER + containers::ARRAY_COUNT]),
        Point::keep(0x1016d70, "49 8b 86 c8 00 00 00", "Institution origin conditions").uses(&[ORIGIN_TRIGGER + containers::ARRAY_DATA]),
        Point::keep(0x1016d90, "ff 50 60", "Count passed and total institution conditions").uses(&[COUNT_CONDITIONS]),
        ORIGIN_LINES.point(),
        Point::keep(CAN_EMBRACE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "embrace institution check"),
        Point::keep(COST, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "institution embrace cost"),
        Point::keep(SHARE, "4c 89 4c 24 20 4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08", "institution share of development"),
        Point::keep(0x1018bb0usize, "4c 8d 92 d8 01 00 00", "Institution bonus modifier").uses(&[BONUS]),
        Point::keep(0x1016863usize, "49 8d 8e c0 03 00 00", "Institution effect on embracement").uses(&[EMBRACED_EFFECT]),
        Point::keep(SOURCES, "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", "Active sources of a country modifier"),
        Point::keep(0x8e8cf0usize, "49 8d 40 10", "Modifier source output pointer").uses(&[offset_of!(SourceDescription, total)]),
        Point::keep(0x8e9242usize, "41 8b 44 24 04 89 45 24 41 0f b6 44 24 0c", "Modifier source scale and total mode")
            .uses(&[offset_of!(SourceDescription, scale), offset_of!(SourceDescription, include_total)]),
        Point::keep(
            0x8e925eusize,
            "41 0f b6 44 24 18 88 45 38 49 8b 44 24 20 48 89 45 40 41 0f b6 44 24 28 88 45 48 41 8b 44 24 08",
            "Modifier source options",
        )
        .uses(&[
            offset_of!(SourceDescription, check_visibility),
            offset_of!(SourceDescription, filter),
            offset_of!(SourceDescription, flags),
            offset_of!(SourceDescription, indent),
        ]),
        // The country's save writer writes the embraced institutions.
        Point::keep(0x2dc992usize, "4d 8d 87 68 0c 00 00 ba 47 34 00 00", "embraced institutions").uses(&[Country::EMBRACED]),
    ]
}

pub(super) fn spread_tip(m: &Memory, c: Country, it: NativeInstitution) -> GResult<GameText> {
    let Some(capital) = c.capital(m)? else { return Ok(GameText::empty()) };
    let Some(id) = ProvinceId::new(capital.id(m)? as u32) else { return Ok(GameText::empty()) };
    let mut scope = Scope::new(m, Tag(RouteOptions::NO_TAG), id.get())?;
    let mut amount = 0i32;
    let (_, lines) = game_string::written(m, |out| SPREAD.call(m, [it.addr(), &raw mut amount as usize, scope.address(), out, capital.addr(), 0, 0]))?;
    text(lines)
}

// The native hover reuses one private scope throughout the walk. Only the
// province and country are rebound, preserving the scope's script cursors.
fn bind_province(m: &Memory, scope: &mut Scope<'_>, id: ProvinceId) -> GResult<()> {
    let at = scope.address();
    m.write(at + scope::PROVINCE, &id.get().to_le_bytes())?;
    m.write(at + scope::COUNTRY, &RouteOptions::NO_TAG.to_le_bytes())?;
    Ok(())
}

fn score(passed: i32, total: i32) -> i32 {
    // Both counts become fixed point before the game divides them.
    let denominator = total.wrapping_mul(1000);
    if denominator == 0 {
        return -1;
    }
    (i64::from(passed.wrapping_mul(1000)) * 1000 / i64::from(denominator)) as i32
}

fn candidate(m: &Memory, c: Country, trigger: usize, scope: &mut Scope<'_>, map: ProvinceArray) -> GResult<Option<ProvinceId>> {
    let valid = |raw| ProvinceId::new(raw).filter(|id| map.get(id.get() as usize).is_some());
    let mut best = valid(c.capital_id(m)? as u32);
    let mut highest = 0;
    let mut conditions = Vec::new();
    for child in containers::array(m, trigger, containers::MOST)? {
        conditions.push((child, m.vslot(child, COUNT_CONDITIONS)?));
    }
    if conditions.is_empty() {
        return Ok(best);
    }
    let owned = c.owned(m)?;
    for n in 0..containers::bounded(c.owned_count(m)?, map.count)? {
        let id = valid(m.u32(owned + 4 * n)?).ok_or_else(|| "invalid institution candidate".to_string())?;
        bind_province(m, scope, id)?;
        let mut passed = 0i32;
        let mut total = 0i32;
        for &(child, count) in &conditions {
            m.call(count, &[child, scope.address(), &raw mut passed as usize, &raw mut total as usize])?;
        }
        let value = score(passed, total);
        // The capital survives all-zero scores. Ties keep the first winner.
        if value > highest {
            best = Some(id);
            highest = value;
        }
    }
    Ok(best)
}

pub(super) fn origin_tip(m: &Memory, c: Country, it: NativeInstitution, map: ProvinceArray) -> GResult<GameText> {
    let date = loc(m, "DATE_EARLIERST_FOR_INSTI")?;
    let trigger = it.addr() + ORIGIN_TRIGGER;
    let mut scope = Scope::new(m, Tag(RouteOptions::NO_TAG), 0)?;
    let Some(id) = candidate(m, c, trigger, &mut scope, map)? else { return Ok(date) };
    bind_province(m, &mut scope, id)?;
    let (_, lines) = game_string::written(m, |out| ORIGIN_LINES.target().call(m, [trigger, out, scope.address(), 0, 0, 0]))?;
    if lines.is_empty() {
        return Ok(date);
    }
    let province = map.get(id.get() as usize).ok_or_else(|| "invalid institution candidate".to_string())?;
    let name = origin_name(m, province)?;
    let province = localized(m, c"INSTITUTION_CAN_APPEAR", [(c"PROVINCE", Text(&name))])?;
    text([date.as_bytes(), b"\n", province.as_bytes(), &lines].concat())
}

fn origin_name(m: &Memory, province: Province) -> GResult<Vec<u8>> {
    let geometry = province.geometry(m)?.ok_or_else(|| "missing institution origin geometry".to_string())?;
    Ok(game_string::read(m, geometry.addr() + ProvinceGeometry::NAME)?)
}

// The institutions and trade pages pass the same description, with the
// trade page indenting contributions under its technology line.
#[repr(C)]
#[derive(Default)]
struct SourceDescription {
    modifier: u32,
    scale: i32,
    indent: i32,
    include_total: u8,
    total: usize,
    check_visibility: u8,
    filter: usize,
    flags: u8,
}

pub(in crate::domain) fn scaled_sources(m: &Memory, values: usize, modifier: usize, indent: bool) -> GResult<GameText> {
    let spec = SourceDescription { modifier: modifier as u32, scale: 1000, indent: i32::from(indent), check_visibility: 1, ..Default::default() };
    text(game_string::written(m, |out| SOURCES.call(m, [values, out, std::ptr::from_ref(&spec) as usize]))?.1)
}

pub(super) fn sources(m: &Memory, values: usize, modifier: usize) -> GResult<GameText> {
    let description = scaled_sources(m, values, modifier, false)?;
    without_final_newline(description.as_bytes())
}

fn without_final_newline(value: &[u8]) -> GResult<GameText> {
    text(value.strip_suffix(b"\n").unwrap_or(value))
}

fn tab(m: &Memory, bonus: &GameText, name: &GameText, embraced: bool) -> GResult<GameText> {
    let description = if embraced { bonus.clone() } else { format_text(m, c"INSTI_PROVIDES", &[(c"BONUS", bonus.as_bytes())])? };
    text([b"\xa7Y", name.as_bytes(), b"\xa7!\n", description.as_bytes()].concat())
}

struct Progress {
    fraction: i32,
    tooltip: Tip,
}

fn development(m: &Memory, c: Country, it: NativeInstitution) -> GResult<Progress> {
    let mut fraction = 0;
    let (main, delayed) = with_tooltip_aggregate(m, |out| {
        SHARE.call(m, [c.addr(), std::ptr::from_mut(&mut fraction) as usize, it.addr(), out])?;
        Ok(())
    })?;
    Ok(Progress { fraction, tooltip: Tip::new(text(main)?, without_final_newline(&delayed)?) })
}

pub(super) fn capture(
    m: &Memory,
    c: Country,
    it: NativeInstitution,
    appeared: bool,
    origin: Option<ProvinceId>,
    map: crate::ProvinceArray,
) -> GResult<Institution> {
    let index = it.index(m)?;
    let key = it.key().key(m)?;
    let name = loc(m, &key)?;
    let desc = loc(m, &format!("desc_{key}"))?;
    let sprite = text(format!("GFX_institution_tab_{key}"))?;
    let day = c.embraced().get(m, index as usize, MOST)?.unwrap_or_default();
    let embraced = day != 0;
    let bonus = text(describe(m, it.addr() + BONUS, Tag(RouteOptions::NO_TAG))?)?;
    let tab_tip = tab(m, &bonus, &name, embraced)?;
    let when = if embraced {
        text([b"\xa7Y", loc(m, "EMBRACED")?.as_bytes(), b"\xa7!:"].concat())?
    } else {
        text([loc(m, "WHEN_EMBRACED")?.as_bytes(), b":"].concat())?
    };
    let mut origin_discovered = false;
    let mut origin_tip = GameText::empty();
    let origin_name = if let Some(id) = origin {
        let province = map.get(id.get() as usize).ok_or_else(|| "invalid institution origin".to_string())?;
        let province_name = origin_name(m, province)?;
        let viewer = c.tag(m)?;
        origin_discovered = !viewer.normal() || crate::domain::discovered(m, province, viewer)?;
        if !origin_discovered {
            origin_tip = format_text(m, c"X_NOT_DISCOVERED_YET", &[(c"X", &province_name)])?;
        }
        format_text(m, c"ORIGIN_PROVINCE", &[(c"NAME", &province_name)])?
    } else {
        loc(m, &format!("{key}_date"))?
    };
    let Progress { fraction, tooltip: share_tip } = development(m, c, it)?;
    let progress = (fraction.saturating_add(5) / 10).clamp(0, 100);
    // The cost label tests eligibility without the treasury requirement.
    // The button below checks that the country can also pay.
    let cost = if embraced || CAN_EMBRACE.call(m, [c.addr(), it.addr(), 0, 0])? as u8 == 0 {
        GameText::empty()
    } else {
        let mut amount = 0i32;
        COST.call(m, [c.addr(), std::ptr::from_mut(&mut amount) as usize, it.addr(), 0])?;
        let value = super::economy::decimal(m, amount, 2)?;
        text([value.as_slice(), b" \xa4"].concat())?
    };
    let mut embrace = Offer { enabled: false, command: Command::Embrace(index), tooltip: GameText::empty(), delayed: GameText::empty(), confirm: None };
    if !embraced {
        // The check itself explains why an institution has yet to appear.
        let (allowed, reasons) = game_string::written(m, |out| CAN_EMBRACE.call(m, [c.addr(), it.addr(), out, 1]))?;
        embrace.enabled = allowed & 255 != 0;
        embrace.tooltip = text(reasons)?;
        embrace.delayed = effect_tip(m, c.tag(m)?, it.addr() + EMBRACED_EFFECT, c"INSTI_EMBRACED_EFFECT")?;
        if embrace.enabled {
            let title = format_text(m, c"CV_EMBRACE_INSTITUTION", &[(c"NAME", name.as_bytes())])?;
            let body = if embrace.delayed.is_empty() {
                embrace.tooltip.clone()
            } else {
                text([embrace.tooltip.as_bytes(), b"\n", embrace.delayed.as_bytes()].concat())?
            };
            embrace.confirm = Some(crate::domain::ConfirmPrompt::new(title, body));
        }
    }
    Ok(Institution {
        origin,
        origin_name,
        origin_discovered,
        origin_tip,
        when,
        bonus,
        sprite,
        index,
        name,
        desc,
        tab_tip,
        appeared,
        embraced,
        progress,
        share_tip,
        cost,
        embrace,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    fn tooltip_image() -> Image {
        extern "C" fn initialize(at: usize, tag: usize, id: u32, _: usize) -> usize {
            unsafe {
                ((at + scope::COUNTRY) as *mut usize).write_unaligned(tag);
                ((at + scope::PROVINCE) as *mut u32).write(id);
            }
            at
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = crate::domain::development::tests::localisation_image();
        image.function(crate::conditions::SCOPE.rva(), initialize as *const ()).function(crate::conditions::SCOPE_DESTROY.rva(), destroy as *const ());
        image
    }

    fn province_scope(at: usize) -> u32 {
        unsafe {
            if ((at + scope::COUNTRY) as *const u64).read_unaligned() != RouteOptions::NO_TAG {
                return 0;
            }
            ((at + scope::PROVINCE) as *const u32).read()
        }
    }

    #[test]
    fn spread_uses_the_capital_in_both_arguments_and_keeps_native_text() {
        extern "C" fn spread(it: usize, amount: &mut i32, scope: usize, out: usize, capital: usize, a: usize, b: usize) -> usize {
            let id = unsafe { *((capital + Province::ID) as *const u32) };
            if it == 5 && id == 17 && province_scope(scope) == id && a == 0 && b == 0 {
                *amount = 102;
                unsafe { game_string::set_inline(out as *mut u8, b"\xa7G+1.02\xa7!\n") };
            }
            amount as *mut i32 as usize
        }
        let image = tooltip_image();
        image.function(SPREAD.rva(), spread as *const ());
        let object = Object::new(Country::CAPITAL + 8);
        let c = Country::from_addr(object.at()).unwrap();
        let it = NativeInstitution::from_addr(5).unwrap();
        assert!(spread_tip(image.memory(), c, it).unwrap().is_empty());
        let _country = object.points_to(Country::CAPITAL, Object::new(Province::ID + 4).i32(Province::ID, 17));
        assert_eq!(spread_tip(image.memory(), c, it).unwrap().as_bytes(), b"\xa7G+1.02\xa7!\n");
    }

    #[test]
    fn origin_scores_in_owned_order_and_formats_the_winner_in_the_same_scope() {
        extern "C" fn count(_: usize, scope: usize, passed: &mut i32, total: &mut i32) -> usize {
            let id = province_scope(scope);
            *total += if id == 1 { 10 } else { 3 };
            *passed += if id == 1 { 5 } else { 2 };
            0
        }
        extern "C" fn lines(_: usize, out: usize, scope: usize, negated: usize, indent: usize, mode: usize) -> usize {
            if province_scope(scope) == 3 && negated == 0 && indent == 0 && mode == 0 {
                unsafe { game_string::set_inline(out as *mut u8, b"\n\xa3yes \n") };
            }
            out
        }
        let image = tooltip_image();
        let m = image.memory();
        image.function(ORIGIN_LINES.target().rva(), lines as *const ());
        let child = Object::new(8).points_to(0, Object::new(COUNT_CONDITIONS + 8).u64(COUNT_CONDITIONS, count as *const () as u64));
        let trigger = Object::new(ORIGIN_TRIGGER + containers::ARRAY_COUNT + 4)
            .points_to(ORIGIN_TRIGGER + containers::ARRAY_DATA, Object::new(8).points_to(0, child))
            .i32(ORIGIN_TRIGGER + containers::ARRAY_COUNT, 1);
        let it = NativeInstitution::from_addr(trigger.at()).unwrap();
        let object = Object::new(Country::CAPITAL_ID + 4)
            .i32(Country::CAPITAL_ID, 1)
            .points_to(Country::OWNED, Object::new(12).i32(0, 1).i32(4, 3).i32(8, 2))
            .i32(Country::OWNED_COUNT, 3);
        let c = Country::from_addr(object.at()).unwrap();
        let provinces = Object::new(4 * Province::SIZE).points_to(
            3 * Province::SIZE + Province::GEOMETRY,
            Object::new(ProvinceGeometry::NAME + game_string::OBJECT).string(ProvinceGeometry::NAME, "Kent"),
        );
        let map = ProvinceArray { first: provinces.at(), count: 4 };
        assert_eq!(origin_tip(m, c, it, map).unwrap().as_bytes(), b"date\nKent\n\xa3yes \n");
        trigger.set(ORIGIN_TRIGGER + containers::ARRAY_COUNT, &0i32.to_le_bytes());
        let mut scope = Scope::new(m, Tag(RouteOptions::NO_TAG), 0).unwrap();
        assert_eq!(candidate(m, c, it.addr() + ORIGIN_TRIGGER, &mut scope, map).unwrap(), ProvinceId::new(1));
        assert_eq!(origin_tip(m, c, it, map).unwrap().as_bytes(), b"date");
        assert_eq!(score(0, 0), -1);
        assert_eq!(score(2, 3), 666);
        assert_eq!(score(10_000, 12_000), 833);
    }

    #[test]
    fn share_keeps_the_native_fraction_summary_and_province_costs_together() {
        extern "C" fn share(country: usize, amount: usize, institution: usize, out: usize) -> usize {
            if country != 1 || institution != 2 || out == 0 {
                return 0;
            }
            // The caller supplies an i32 and two initialized inline strings.
            unsafe {
                *(amount as *mut i32) = 315;
                game_string::set_inline(out as *mut u8, b"31.5%");
                game_string::set_inline((out + game_string::OBJECT) as *mut u8, b"Bordeaux\nKent\n");
            }
            amount
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(SHARE.rva(), share as *const ()).function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let result = development(image.memory(), Country::from_addr(1).unwrap(), NativeInstitution::from_addr(2).unwrap()).unwrap();
        assert_eq!(result.fraction, 315);
        assert_eq!(result.tooltip.main.as_bytes(), b"31.5%");
        assert_eq!(result.tooltip.delayed.as_bytes(), b"Bordeaux\nKent");
    }
}
