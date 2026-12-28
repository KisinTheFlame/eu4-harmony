//! Search never publishes a province address or a hidden capital.
use super::*;
use crate::domain::{self, CheckedCall, ProvinceId, ProvinceVisibility};
pub use eu4_harmony_core_domain::dialogs::finder::{Destination, Match, MatchKind, Results, MAX_INPUT};
use eu4_harmony_core_native::{
    containers, game_string,
    objects::{Map, Province, ProvinceGeometry},
    points::Point,
};
use eu4_harmony_core_text::unicode::GotoMatcher;

const MAX_RESULTS: usize = 50;
const AREA_NAME: usize = 0x68;
const AREA_PROVINCES_BEGIN: usize = 0x88;
const AREA_PROVINCES_END: usize = 0x90;
const MAP_AREAS: usize = 0x508;
static DYNAMIC_PROVINCE_NAME: CheckedCall<3> = CheckedCall::direct(0x11414a3, "e8 d8 de 33 ff", "Dynamic province name for goto search");

pub(super) fn points() -> Vec<Point> {
    vec![
        DYNAMIC_PROVINCE_NAME.point(),
        Point::keep(0x11438b5, "80 b8 29 02 00 00 00", "Province map presence bit in goto search").uses(&[ProvinceGeometry::CLIMATE]),
        Point::keep(0x1143c19, "48 8b 8f 88 00 00 00 48 8b 87 90 00 00 00", "Area province ID vector in goto search")
            .uses(&[AREA_PROVINCES_BEGIN, AREA_PROVINCES_END]),
    ]
}

pub fn position(m: &Memory, ctx: &World, p: Province) -> GResult<Option<Destination>> {
    if domain::visibility(m, p, ctx.player.acting())? == ProvinceVisibility::TerraIncognita {
        return Ok(None);
    }
    let Some(g) = p.geometry(m)? else { return Ok(None) };
    // The province camera path reads one packed pair from its geometry.
    let xy = m.u32(g.addr() + 0x7c)?;
    Ok(Some(Destination { x: xy as i16, y: (xy >> 16) as i16 }))
}

fn visible_province(m: &Memory, ctx: &World, p: Province) -> GResult<Option<(ProvinceId, ProvinceGeometry)>> {
    let raw_id = p.id(m)?;
    let Some(id) = u32::try_from(raw_id).ok().and_then(ProvinceId::new) else { return Ok(None) };
    let Some(g) = p.geometry(m)? else { return Ok(None) };
    if (g.climate(m)? & 0x80) == 0 {
        return Ok(None);
    }
    if domain::visibility(m, p, ctx.player.acting())? == ProvinceVisibility::TerraIncognita {
        return Ok(None);
    }
    Ok(Some((id, g)))
}

fn dynamic_province_name(m: &Memory, p: Province) -> GResult<Vec<u8>> {
    let mut out = game_string::empty();
    let mut scratch = game_string::empty();
    let out_at = out.as_mut_ptr() as usize;
    let scratch_at = scratch.as_mut_ptr() as usize;
    let res = DYNAMIC_PROVINCE_NAME.target().call(m, [p.addr(), out_at, scratch_at]);
    let bytes = match res {
        Ok(flag) if (flag as u8) != 0 => game_string::read(m, out_at),
        Ok(_) => Ok(Vec::new()),
        Err(e) => {
            let _ = game_string::destroy_checked(m, scratch_at);
            let _ = game_string::destroy_checked(m, out_at);
            return Err(e.into());
        }
    };
    let _ = game_string::destroy_checked(m, scratch_at);
    let _ = game_string::destroy_checked(m, out_at);
    Ok(bytes?)
}

fn parse_numeric_id(raw: &[u8]) -> Option<usize> {
    let trimmed = std::str::from_utf8(raw).ok()?.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<usize>().ok().filter(|&id| id > 0)
}

fn format_country_row(tag: Tag, country_name: &[u8]) -> Vec<u8> {
    let letters = tag.letters();
    let mut out = Vec::with_capacity(2 + letters.len() + country_name.len());
    out.push(b'@');
    out.extend_from_slice(&letters);
    out.push(b' ');
    out.extend_from_slice(country_name);
    out
}

pub(super) fn search(m: &Memory, ctx: &World, query: &GameText, exact: bool) -> GResult<Snapshot> {
    if len(query) > MAX_INPUT {
        return Err("search input too long".to_owned().into());
    }
    let mut result = Results::default();
    if let Some(actor) = ctx.player.acting() {
        if let Some(home) = crate::country(m, ctx, actor)?.capital(m)? {
            result.home = visible_province(m, ctx, home)?.map(|(id, _)| id);
        }
    }
    let raw = query.as_bytes();
    if raw.is_empty() {
        return Ok(Snapshot::Find(result));
    }
    let provinces = crate::province_array(m, ctx.world)?;
    if let Some(id) = parse_numeric_id(raw) {
        if let Some(p) = provinces.get(id) {
            if let Some((prov_id, g)) = visible_province(m, ctx, p)? {
                result.has_exact_match = true;
                result.entries = Box::new([Match { name: text(g.name().read(m)?)?, province: prov_id, kind: MatchKind::Province }]);
            }
        }
        return Ok(Snapshot::Find(result));
    }
    let Some(mut matcher) = GotoMatcher::for_player(raw, exact) else {
        return Ok(Snapshot::Find(result));
    };
    let mut scored: Vec<(i32, usize, Match)> = Vec::new();
    let mut order = 0usize;
    let mut consider =
        |matcher: &mut GotoMatcher, score_name: &[u8], dynamic: &[u8], display_name: Vec<u8>, province: ProvinceId, kind: MatchKind| -> GResult<()> {
            let (score, is_exact) = matcher.score(score_name, dynamic);
            if is_exact {
                result.has_exact_match = true;
            }
            if let Some(score) = score {
                scored.push((score, order, Match { name: text(display_name)?, province, kind }));
                order += 1;
            }
            Ok(())
        };
    for id in 1..provinces.count {
        let Some(p) = provinces.get(id) else { continue };
        let Some((prov_id, g)) = visible_province(m, ctx, p)? else { continue };
        let name = g.name().read(m)?;
        let dynamic = dynamic_province_name(m, p)?;
        consider(&mut matcher, &name, &dynamic, name.clone(), prov_id, MatchKind::Province)?;
    }
    for tag in crate::countries(m, ctx)? {
        let Some(cap) = crate::country(m, ctx, tag)?.capital(m)? else { continue };
        let Some((cap_id, _)) = visible_province(m, ctx, cap)? else { continue };
        let name = country_name(m, ctx, tag)?;
        let row_text = format_country_row(tag, name.as_bytes());
        consider(&mut matcher, name.as_bytes(), b"", row_text, cap_id, MatchKind::Country)?;
    }
    if let Some(map) = Map::current(m)? {
        for area in containers::pointers(m, map.addr() + MAP_AREAS, 4096)?.into_iter().filter(|&a| a != 0) {
            let begin = m.ptr(area + AREA_PROVINCES_BEGIN)?;
            let end = m.ptr(area + AREA_PROVINCES_END)?;
            if end.saturating_sub(begin) < 4 || begin == 0 {
                continue;
            }
            let first_id = m.i32(begin)?;
            if first_id <= 0 {
                continue;
            }
            let Some(first_prov) = provinces.get(first_id as usize) else { continue };
            let Some((prov_id, g)) = visible_province(m, ctx, first_prov)? else { continue };
            if (g.terrain(m)? & ProvinceGeometry::LAND) == 0 {
                continue;
            }
            let area_name = game_string::read(m, area + AREA_NAME)?;
            if area_name.is_empty() {
                continue;
            }
            consider(&mut matcher, &area_name, b"", area_name.clone(), prov_id, MatchKind::Area)?;
        }
    }
    scored.sort_by_key(|(score, idx, _)| (*score, *idx));
    scored.truncate(MAX_RESULTS);
    result.entries = scored.into_iter().map(|(_, _, item)| item).collect();
    Ok(Snapshot::Find(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_ids_country_prefixes_and_variable_bytes_follow_goto_box_rules() {
        assert_eq!(parse_numeric_id(b"151"), Some(151));
        assert_eq!(parse_numeric_id(b" 1816 "), Some(1816));
        assert_eq!(parse_numeric_id(b"0"), None);
        assert_eq!(parse_numeric_id(b"15a"), None);
        let fra = Tag(0x0100_0001_0041_5246);
        assert_eq!(format_country_row(fra, b"France"), b"@FRA France");
        let name = text(b"@FRA France".to_vec()).unwrap();
        assert_eq!(Query::Find { input: name.clone(), exact: false }.variable_bytes(), 11);
        let hit = Match { name, province: ProvinceId::new(183).unwrap(), kind: MatchKind::Country };
        assert_eq!(Snapshot::Find(Results { home: None, has_exact_match: true, entries: Box::new([hit]) }).variable_bytes(), size_of::<Match>() + 11);
    }
}
