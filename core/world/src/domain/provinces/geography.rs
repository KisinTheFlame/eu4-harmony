use super::*;
use crate::domain::CheckedCall;
use eu4_harmony_core_native::objects::{Adjacency, ProvinceGeometry};
use std::ffi::CString;

const STRAITS: usize = 0x1b0;
const LOOT: usize = 0x8c8;
static IMAGE: CheckedCall<2> = CheckedCall::direct(0x1341cdf, "e8 1c dc 5a ff", "resolve province modifier texture");
pub(super) fn points() -> Vec<Point> {
    vec![
        IMAGE.point(),
        Point::keep(0x1347ab5, "44 8b b6 b0 01 00 00", "province straits").uses(&[STRAITS]),
        Point::keep(0x13754da, "6b 89 c8 08 00 00 64", "loot progress").uses(&[LOOT]),
    ]
}
fn local(m: &Memory, key: &str) -> GResult<Vec<u8>> {
    let key = CString::new(key).map_err(|e| e.to_string())?;
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}
pub(super) fn capture(m: &Memory, p: Province, provinces: &crate::ProvinceArray, page: &mut Page) -> GResult<()> {
    if let Some(g) = p.geometry(m)? {
        if let Some(terrain) = g.terrain_type(m)? {
            let key = terrain.name().key(m)?;
            page.put(Field::Terrain, local(m, &key)?)?;
            page.put(Field::TerrainSprite, format!("GFX_combat_terrain_{key}"))?;
        }
        page.strait = m.i32(p.addr() + STRAITS)? > 0;
        for edge in g.adjacent().read(m, 4096)? {
            if edge.kind(m)? != Adjacency::RIVER {
                continue;
            }
            let Some(to) = provinces.get(edge.to(m)? as usize) else { continue };
            let Some(neighbor) = to.geometry(m)? else { continue };
            if neighbor.terrain(m)? & ProvinceGeometry::LAND != 0 && neighbor.climate(m)? & ProvinceGeometry::IMPASSABLE == 0 {
                page.river = true;
                break;
            }
        }
    }
    let loot = m.i32(p.addr() + LOOT)?.clamp(0, 1000);
    page.loot = (loot / 10) as u8;
    page.put(Field::Loot, format!("{:.1}%", f64::from(loot) / 10.))?;
    for modifier in p.named_modifiers().read(m, 4096)? {
        if modifier.hidden(m)? {
            continue;
        }
        let Some(set) = modifier.set(m)? else { continue };
        let name = local(m, &set.name().key(m)?)?;
        let (_, path) = game_string::written(m, |out| IMAGE.target().call(m, [set.addr(), out]))?;
        page.modifiers.push(Modifier { tip: text(name)?, image: text(path)? });
    }
    Ok(())
}
