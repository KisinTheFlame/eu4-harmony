use super::*;
use crate::{
    domain::{
        development::{self, institutions::SOURCES},
        governance::FILES,
        CheckedCall,
    },
    NativeWorld,
};
use eu4_harmony_core_native::{
    containers,
    objects::{
        campaign::functions::{COUNTRY_MODIFIERS, COUNTRY_NAME, STATIC_MODIFIERS},
        Adjacency, ProvinceGeometry,
    },
    points::GameFunction,
};
use std::ffi::CString;

const STRAITS: usize = 0x1b0;
const EXISTS: usize = 0x30;
const STATE: usize = 0x28;
const STATE_FLAGS: usize = 0x229;
const STATE_SLOT: usize = 0x40;
const SLOT_DATE: usize = 0x18;
const SIEGE_STATUS: usize = 0x580;
const INLINE_MODIFIER: usize = 0xcb8;
const INLINE_PAIRS: usize = 0xd80;
const INLINE_PAIRS_END: usize = 0xd88;
const TRIGGERED_LIST: usize = 0x308;
const TRIGGERED_HIDDEN: usize = 0x2d8;
const CORE_COST: usize = 0x520;
const CORE_COST_TAG: usize = 0x524;
const CORE_COST_REASON: usize = 0x530;
const PROVINCE_MODIFIERS: usize = 0x998;
const WORLD_DATE: usize = 0x1dd0;

const NAMED_TIP: GameFunction<3> = GameFunction::at(0x1341fd0);
const SET_TIP: GameFunction<3> = GameFunction::at(0x1342750);
const TRIGGERED_TIP: GameFunction<3> = GameFunction::at(0x1342f90);
const ACTIVE_DATE: GameFunction<2> = GameFunction::at(0xa5ab80);
const STATE_KIND: GameFunction<1> = GameFunction::at(0xa41340);
const TRIGGERED_VISIBLE: GameFunction<2> = GameFunction::at(0xdb2a00);
const TRIGGERED_ACTIVE: GameFunction<3> = GameFunction::at(0xdb2c70);

static IMAGE: CheckedCall<2> = CheckedCall::direct(0x1341cdf, "e8 1c dc 5a ff", "resolve province modifier texture");
pub(super) fn points() -> Vec<Point> {
    vec![
        IMAGE.point(),
        Point::keep(0x1347ab5, "44 8b b6 b0 01 00 00", "province straits").uses(&[STRAITS]),
        Point::keep(0x13754da, "6b 89 c8 08 00 00 64", "loot progress").uses(&[Province::LOOT_FRACTION]),
        Point::keep(NAMED_TIP, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "province named modifier tooltip"),
        Point::keep(SET_TIP, "48 89 5c 24 10 48 89 7c 24 18 55 48 8b ec 48 81", "province static modifier tooltip"),
        Point::keep(TRIGGERED_TIP, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8b", "province triggered modifier tooltip"),
        Point::keep(ACTIVE_DATE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "province state modifier active date"),
        Point::keep(STATE_KIND, "40 57 48 83 ec 20 48 8b f9 48 8d 15 d0 37 59 01", "province state modifier kind"),
        Point::keep(TRIGGERED_VISIBLE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "province triggered modifier visible"),
        Point::keep(TRIGGERED_ACTIVE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 4c", "province triggered modifier active"),
        Point::keep(0x1348588, "48 8b 48 28 f6 81 29 02 00 00 04", "province state modifier flags").uses(&[STATE, STATE_FLAGS]),
        Point::keep(0x1348719, "8b 88 80 05 00 00 83 f9 01", "province siege modifier status").uses(&[SIEGE_STATUS]),
        Point::keep(0x1348881, "48 8b 58 28 48 8b 43 40", "province state occupation slot").uses(&[STATE, STATE_SLOT]),
        Point::keep(0x1348a44, "48 8b 81 88 0d 00 00 48 2b 81 80 0d 00 00", "inline province modifier pairs").uses(&[INLINE_PAIRS_END, INLINE_PAIRS]),
        Point::keep(0x1348b08, "48 8b 7b 08 48 63 43 14", "triggered province modifier array"),
        Point::keep(0x1348ba7, "48 8b 83 24 05 00 00 48 89 45 50 48 8d 93 30 05 00 00", "province core creation cost increase")
            .uses(&[CORE_COST_TAG, CORE_COST_REASON]),
        Point::keep(0x1349031, "48 8b 81 70 04 00 00 48 8b 99 68 04 00 00", "province owner and controller for hostile attrition")
            .uses(&[Province::CONTROLLER, Province::OWNER]),
    ]
}

#[repr(C)]
struct Receiver {
    unused: [usize; 2],
    first: usize,
    second: usize,
}

#[repr(C)]
struct ModSpec {
    id: i32,
    scale: i32,
    pad0: [u64; 2],
    flag: u8,
    pad1: [u8; 23],
}

impl ModSpec {
    const fn new(id: i32) -> Self {
        Self { id, scale: 1000, pad0: [0; 2], flag: 1, pad1: [0; 23] }
    }
}

pub(super) fn modifier_texture(m: &Memory, set: usize) -> GResult<ModifierIcon> {
    let path = game_string::with_output(m, |out| -> GResult<_> {
        IMAGE.target().call(m, [set, out])?;
        let files = m.ptr(m.at(FILES))?;
        if files != 0 && m.call(m.vslot(files, EXISTS)?, &[files, out])? as u8 != 0 {
            text(game_string::read(m, out)?)
        } else {
            development::texture(m, set, 0)
        }
    })?;
    Ok(ModifierIcon::Texture(path))
}

fn receiver_tip(m: &Memory, formatter: GameFunction<3>, first: usize, second: usize) -> GResult<Tip> {
    let rec = Receiver { unused: [0; 2], first, second };
    let (main, delayed) = crate::domain::dialogs::hover::topbar::with_tooltip_aggregate(m, |out| {
        formatter.call(m, [std::ptr::from_ref(&rec) as usize, 0, out])?;
        Ok(())
    })?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn swap_red_green(bytes: &mut [u8]) {
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == 0xa7 {
            bytes[i + 1] = match bytes[i + 1] {
                b'R' => b'G',
                b'G' => b'R',
                other => other,
            };
            i += 2;
        } else {
            i += 1;
        }
    }
}

/// The center's own modifier has its own row. Only the seven trade
/// modifiers considered by the native map filler qualify for extra rows.
pub fn trade_modifier_images(m: &Memory, p: Province) -> GResult<Vec<Vec<u8>>> {
    let mut images = Vec::new();
    let center = match p.center_of_trade(m)? {
        Some(center) => center.data(m)?.map(|data| data.addr() + 0x18),
        None => None,
    };
    for modifier in p.named_modifiers().read(m, 4096)? {
        if modifier.hidden(m)? {
            continue;
        }
        let Some(set) = modifier.set(m)? else { continue };
        if Some(set.addr()) == center {
            continue;
        }
        for index in [0xe, 0x14, 0x15, 0x65, 0x70, 0x10, 0xf] {
            if crate::modifiers::value(m, set.addr(), index)? != 0 {
                let (_, image) = game_string::written(m, |out| IMAGE.target().call(m, [set.addr(), out]))?;
                images.push(image);
                break;
            }
        }
    }
    Ok(images)
}

fn local(m: &Memory, key: &str) -> GResult<Vec<u8>> {
    let key = CString::new(key).map_err(|e| e.to_string())?;
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}

fn push_set(m: &Memory, p: Province, set: usize, out: &mut Vec<Modifier>) -> GResult<()> {
    if set != 0 {
        out.push(Modifier { tip: receiver_tip(m, SET_TIP, set, p.addr())?, icon: modifier_texture(m, set)?, enabled: true });
    }
    Ok(())
}

fn capture_modifiers(m: &Memory, ctx: &World, p: Province, full: bool, out: &mut Vec<Modifier>) -> GResult<()> {
    for modifier in p.named_modifiers().read(m, 4096)? {
        if modifier.hidden(m)? {
            continue;
        }
        let Some(set) = modifier.set(m)? else { continue };
        out.push(Modifier { tip: receiver_tip(m, NAMED_TIP, modifier.addr(), p.addr())?, icon: modifier_texture(m, set.addr())?, enabled: true });
    }
    let sets = STATIC_MODIFIERS.call(m, [])?;
    let state = m.ptr(p.addr() + STATE)?;
    if sets != 0 && state != 0 {
        let flags = m.u8(state + STATE_FLAGS)?;
        for (bit, offset) in [(4u8, 0x1f0usize), (2, 0x1d0), (1, 0x1e0)] {
            if flags & bit != 0 {
                push_set(m, p, m.ptr(sets + offset)?, out)?;
            }
        }
    }
    if sets != 0 {
        let offset = match m.i32(p.addr() + SIEGE_STATUS)? {
            1 => Some(0x280usize),
            2 => Some(0x290),
            3 => Some(0x2a0),
            _ => None,
        };
        if let Some(offset) = offset {
            push_set(m, p, m.ptr(sets + offset)?, out)?;
        }
    }
    if sets != 0 && state != 0 {
        let slot = m.ptr(state + STATE_SLOT)?;
        let date_obj = if slot == 0 { 0 } else { m.ptr(slot + SLOT_DATE)? };
        if date_obj != 0 && ACTIVE_DATE.call(m, [date_obj, ctx.world.addr() + WORLD_DATE])? as u8 != 0 {
            let offset = match STATE_KIND.call(m, [state])? as i32 {
                1 => Some(0x2b0usize),
                2 => Some(0x2c0),
                3 => Some(0x2d0),
                _ => None,
            };
            if let Some(offset) = offset {
                push_set(m, p, m.ptr(sets + offset)?, out)?;
            }
        }
    }
    if !full {
        return Ok(());
    }
    if m.ptr(p.addr() + INLINE_PAIRS_END)?.saturating_sub(m.ptr(p.addr() + INLINE_PAIRS)?) >= 4 {
        push_set(m, p, p.addr() + INLINE_MODIFIER, out)?;
    }
    let list_base = p.addr() + TRIGGERED_LIST;
    let items = m.ptr(list_base + containers::ARRAY_DATA)?;
    let count = containers::bounded(m.i32(list_base + containers::ARRAY_COUNT)?, 4096)?;
    let pid = p.id(m)? as usize;
    for i in 0..count {
        let entry = m.ptr(items + 8 * i)?;
        if entry == 0 || m.u8(entry + TRIGGERED_HIDDEN)? != 0 {
            continue;
        }
        if TRIGGERED_VISIBLE.call(m, [entry, pid])? as u8 != 0 {
            let enabled = TRIGGERED_ACTIVE.call(m, [entry, pid, 0])? as u8 != 0;
            out.push(Modifier { tip: receiver_tip(m, TRIGGERED_TIP, p.addr(), entry)?, icon: modifier_texture(m, entry)?, enabled });
        }
    }
    let viewer = ctx.player.seen_as();
    if m.i32(p.addr() + CORE_COST)? > 0 {
        let tag = Tag(m.u64(p.addr() + CORE_COST_TAG)?);
        let mut reason = game_string::read(m, p.addr() + CORE_COST_REASON)?;
        let has_core = p.cores().read(m, 4096)?.iter().any(|c| c.index() == viewer.index());
        if !has_core {
            swap_red_green(&mut reason);
        }
        let country_ptr = COUNTRY_NAME.call(m, [std::ptr::from_ref(&tag.0) as usize, 0, 0, 0])?;
        let country_str = game_string::read(m, country_ptr)?;
        let mut main = game_string::localized_with(m, c"PROVINCECORECOSTINCREASE".as_ptr() as usize, &[(c"COUNTRY", &country_str)])?;
        main.extend_from_slice(&reason);
        main.push(b'\n');
        out.push(Modifier { tip: Tip::new(text(main)?, GameText::empty()), icon: ModifierIcon::Sprite(text("GFX_core_cost")?), enabled: true });
    }
    let owner = p.owner(m)?;
    if owner.index() == p.controller(m)?.index() {
        if let Ok(index) = usize::try_from(owner.index()) {
            if let Some(country) = ctx.countries.get(m, index)? {
                let prov_spec = ModSpec::new(0x55);
                let (_, prov_str) =
                    game_string::written(m, |out_s| SOURCES.call(m, [p.addr() + PROVINCE_MODIFIERS, out_s, std::ptr::from_ref(&prov_spec) as usize]))?;
                let cmods = COUNTRY_MODIFIERS.call(m, [country.addr() + eu4_harmony_core_native::objects::Country::MODIFIERS])?;
                let country_spec = ModSpec::new(0x4e);
                let (_, mut combined) =
                    game_string::written(m, |out_s| SOURCES.call(m, [cmods + crate::modifiers::VALUES, out_s, std::ptr::from_ref(&country_spec) as usize]))?;
                combined.extend_from_slice(&prov_str);
                if !combined.is_empty() {
                    if owner.index() != viewer.index() {
                        swap_red_green(&mut combined);
                    }
                    let mut main = local(m, "HOSTILE_ATTRITION")?;
                    main.push(b'\n');
                    main.extend_from_slice(&combined);
                    out.push(Modifier {
                        tip: Tip::new(text(main)?, GameText::empty()),
                        icon: ModifierIcon::Sprite(text("GFX_hostile_attrition")?),
                        enabled: true,
                    });
                }
            }
        }
    }
    let _ = NativeWorld::PROVINCES;
    Ok(())
}

pub(super) fn capture(m: &Memory, ctx: &World, p: Province, provinces: &crate::ProvinceArray, page: &mut Page) -> GResult<()> {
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
    let loot = p.loot_fraction(m)?.clamp(0, 1000);
    page.loot = (loot / 10) as u8;
    page.put(Field::Loot, format!("{:.1}%", f64::from(loot) / 10.))?;
    capture_modifiers(m, ctx, p, page.query.view == View::Province, &mut page.modifiers)?;
    Ok(())
}
