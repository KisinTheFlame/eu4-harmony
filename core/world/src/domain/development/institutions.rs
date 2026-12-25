use super::{effect_tip, format_text, loc, text, Command, Institution, Offer};
use crate::{
    domain::{
        dialogs::hover::topbar::{describe, with_tooltip_aggregate},
        ProvinceId, Tip,
    },
    economy::GameText,
    Country, GResult, Tag,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{Institution as NativeInstitution, ProvinceGeometry, RouteOptions},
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
const SOURCES: GameFunction<3> = GameFunction::at(0x8e8ca0);

pub(super) fn points() -> Vec<Point> {
    vec![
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
        let geometry = province.geometry(m)?.ok_or_else(|| "missing institution origin geometry".to_string())?;
        let province_name = game_string::read(m, geometry.addr() + ProvinceGeometry::NAME)?;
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
    use eu4_harmony_core_native::test_image::Image;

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
