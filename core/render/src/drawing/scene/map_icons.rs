//! Capture while the simulation owns the world. Camera projection, selection
//! priority and open macrobuilder pages belong to the GUI pass.
use super::*;
use crate::drawing::icons::values::*;
use capture::Source;
use eu4_harmony_core_native::objects::{Battle, Leader, Regiment};
use game::domain::{self, alerts::TradeNodeId, builders::Tab, foreign::trade as t, DomainCommand};

fn strength(n: i32, army: bool) -> String {
    if !army {
        return (n / 1000).to_string();
    }
    match n {
        0..=999 => n.to_string(),
        1000..=99999 if n % 1000 != 0 => format!("{}.{}k", n / 1000, n / 100 % 10),
        1_000_000.. => format!("{}.{}M", n / 1_000_000, n / 100_000 % 10),
        _ => format!("{}k", n / 1000),
    }
}
fn stars(m: &Memory, leader: Option<Leader>) -> Result<Option<i32>> {
    let Some(l) = leader else { return Ok(None) };
    if l.unit(m)?.is_none() {
        return Ok(None);
    }
    Ok(Some(GameFunction::at(points::LEADER_STARS).call(m, [l.addr()])? as u8 as i32))
}
fn employer(m: &Memory, u: usize, army: bool) -> Result<Option<Tag>> {
    if !army || method(m, u, 0x90)? as u8 == 0 {
        return Ok(None);
    }
    let mut tag = 0u64;
    GameFunction::at(functions::UNIT_HIRED_TAG_FN).call(m, [method(m, u, 0x68)?, &raw mut tag as usize])?;
    Ok(Tag(tag).valid().then_some(Tag(tag)))
}
fn relation(src: &Source, u: usize, owner: Tag, army: bool) -> Result<i32> {
    if owner.index() == src.viewer.index() {
        return Ok(1);
    }
    Ok(match units::allegiance(src, u, owner, army)? {
        1 => 2,
        2 => 4,
        _ if !owner.normal() => 5,
        _ => 3,
    })
}
fn combat(src: &Source, battle: Battle, id: ProvinceId, army: bool) -> Result<MapIcon> {
    let m = src.m;
    let marker = m.ptr(src.map + MARKERS)? + id.get() as usize * MARKER_SIZE;
    let a = position(m, marker + 0x378)?;
    let b = position(m, marker + 0x384)?;
    let mut icon = MapIcon::new(if army { 2 } else { 3 }, id, MapPoint(std::array::from_fn(|i| (a[i] + b[i]) * 0.5)));
    let mut action = Action::Province(id);
    for i in 0..2 {
        let Some(side) = battle.sides().get(m, i)? else { continue };
        let mut modifier = None;
        let mut node = m.ptr(side.addr() + 0x50)?;
        for _ in 0..4096 {
            if node == 0 {
                break;
            }
            let frame = m.u8(node + 0x44)?;
            if frame != 0 {
                modifier = Some(i32::from(frame));
            }
            node = m.ptr(node + 0x50)?;
        }
        if modifier.is_none()
            && m.i32(side.addr() + 0x12c)? > 0
            && matches!(GameFunction::at(points::COMBAT_TERRAIN).call(m, [m.ptr(battle.addr() + 0x30)?])? as u8, 1 | 2)
        {
            modifier = Some(5);
        }
        icon.sprite([c"attacker_combat_modifier_strip", c"defender_combat_modifier_strip"][i], modifier);
        let info = domain::units::map_side(m, side).map_err(|e| format!("{e:?}"))?;
        let mut total = 0i32;
        let mut hired = None;
        let mut frame = 4;
        for unit in side.units().read(m, 4096)? {
            let tag = unit.owner(m)?;
            if tag == src.viewer {
                if let Some(key) = game::commands::movement::identity(m, unit).map_err(|e| format!("{e:?}"))? {
                    icon.units.push(key);
                    action = Action::Unit(key);
                }
            }
            if tag == info.owner {
                frame = relation(src, unit.addr(), tag, army)?;
                hired = employer(m, unit.addr(), army)?;
            }
            for r in unit.regiments().slots(m, 16384)?.into_iter().flatten() {
                total = total.saturating_add(if army { m.i32(r.addr() + Regiment::STRENGTH)? } else { 1000 });
            }
        }
        icon.text([c"attacker_unit_strength", c"defender_unit_strength"][i], strength(total, army));
        icon.bar([c"attackar_panel_moral_bar", c"defender_panel_moral_bar"][i], Some(info.morale));
        icon.shield([c"attackar_shield", c"defender_shield"][i], Some(info.owner));
        icon.sprite([c"unit_attacker_panel_relation", c"unit_defender_panel_relation"][i], Some(frame));
        icon.shield([c"attacker_condottieri_shield", c"defender_condottieri_shield"][i], hired);
        icon.sprite([c"attacker_leader_stars", c"defender_leader_stars"][i], stars(m, info.leader)?);
    }
    icon.button(c"unit_panel_bg", Some(action));
    Ok(icon)
}

pub(super) struct UnitGroup {
    pub army: bool,
    pub progress: f32,
    pub moving: bool,
    pub members: Vec<game::domain::MapUnitId>,
}
pub(super) fn unit(src: &Source, p: usize, u: usize, slot: &PublishedUnitSlot, group: UnitGroup) -> Result<Option<MapIcon>> {
    let UnitGroup { army, progress, moving, members } = group;
    let m = src.m;
    let id = ProvinceId::new(m.u32(p + 0x20)?).ok_or("invalid unit province")?;
    let unit = Unit::from_addr(u).ok_or("missing unit")?;
    if matches!(slot.slot, 9 | 10) {
        return unit.battle(m)?.map(|b| combat(src, b, id, army)).transpose();
    }
    let mut icon = MapIcon::new(if army { 0 } else { 1 }, id, MapPoint(slot.pos));
    icon.key.index = slot.slot as usize;
    let key = game::commands::movement::identity(m, unit).map_err(|e| format!("{e:?}"))?;
    let action = key.map_or(Action::Province(id), Action::Unit);
    let morale = domain::units::map_morale(m, unit).map_err(|e| format!("{e:?}"))?;
    let total = slot.strengths.iter().copied().fold(0i32, i32::saturating_add);
    let country = src.country(slot.owner);
    let yellow = country != 0
        && unit.battle(m)?.is_none()
        && m.i32(country + if army { 0xe0c } else { 0xe10 })? < 1000
        && (slot.owner == src.viewer || m.u8(src.ctx.world.addr() + 0x1e67)? == 0);
    icon.text(c"unit_strength", strength(total, army));
    icon.bar(c"unit_panel_moral_bar", (!yellow).then_some(morale));
    icon.bar(c"unit_panel_moral_bar_yellow", yellow.then_some(morale));
    icon.shield(c"holder_shield", Some(slot.owner));
    icon.shield(c"condottieri_shield", employer(m, u, army)?);
    icon.sprite(c"unit_panel_relation", Some(relation(src, u, slot.owner, army)?));
    // Pips count the units sharing the slot, independently of regiment count.
    let pips = members.len().min(if army { 6 } else { 5 });
    icon.units = members;
    for (i, name) in
        [c"unitgroup_icon_1", c"unitgroup_icon_2", c"unitgroup_icon_3", c"unitgroup_icon_4", c"unitgroup_icon_5", c"unitgroup_icon_6"].into_iter().enumerate()
    {
        icon.show(name, i < pips);
    }
    let task = unit.task(m)?;
    let navy = if army { 0 } else { method(m, u, 0x78)? };
    icon.show(c"mothball", !army && unit.mothballed(m)?);
    icon.show(c"attrition_indicator", m.i32(u + 0x138)? != 0);
    icon.show(
        c"fleet_hiding_icon",
        navy != 0 && task != 0 && method(m, task, 0x60)? as u8 != 0 && GameFunction::at(points::FLEET_SHELTER).call(m, [task, navy])? as u8 != 0,
    );
    icon.show(c"retreat", m.u8(u + 0x203)? != 0);
    icon.show(c"shattered_retreat", m.u8(u + 0x204)? != 0);
    icon.show(c"exile", unit.exiled(m)?);
    icon.show(c"forced_march", army && m.u8(u + 0x201)? != 0);
    let viewer = src.country(src.viewer);
    icon.show(
        c"repair",
        !army
            && viewer != 0
            && !unit.mothballed(m)?
            && functions::COUNTRY_ACCESS.call(m, [viewer, slot.owner.0 as usize, 0, 0, 0])? as u8 != 0
            && GameFunction::at(points::FLEET_REPAIR).call(m, [navy])? as u8 != 0,
    );
    icon.show(c"connected_to_ship", m.u8(u + 0x20d)? != 0);
    icon.sprite(c"leader_stars", stars(m, unit.leader(m)?)?);
    icon.show(c"unit_low_morale_icon", morale < 25);
    let embark = if army { method(m, u, 0x68)? } else { 0 };
    let embarking = embark != 0 && m.u8(embark + 0x248)? != 0;
    let percent = if embarking {
        let day = |date| -> Result<i64> {
            Ok(GameFunction::at(functions::DATE_YEAR_FN).call(m, [date])? as i32 as i64 * 365
                + GameFunction::at(functions::DATE_DAY_OF_YEAR_FN).call(m, [date])? as i32 as i64)
        };
        let start = day(embark + 0x244)?;
        ((day(src.ctx.world.addr() + 0x1dd0)? - start) * 100 / (day(embark + 0x240)? - start).max(1)) as i32
    } else {
        (progress * 100.) as i32
    };
    let moving = moving || embarking;
    icon.bar(c"unit_progress", moving.then_some(percent));
    icon.show(c"unit_progressframe", moving);
    icon.show(c"relocation_icon", moving);
    let siege = unit.siege(m)?.map_or(0, |v| v.addr());
    let blockade = !army && m.u8(p + 0x958)? & 64 != 0;
    let show = siege != 0 || blockade;
    icon.show(c"seige_panel_extension", show);
    icon.sprite(c"seige_icon", show.then_some(if blockade { 2 } else { 1 }));
    icon.show(c"breach_icon", siege != 0 && m.i32(siege + 0x60)? > 0);
    icon.show(c"too_few_men", siege != 0 && GameFunction::at(points::SIEGE_SHORTAGE).call(m, [siege])? as u8 != 0);
    let mut chance = 0i32;
    let phase = if siege != 0 {
        GameFunction::at(points::SIEGE_CHANCE).call(m, [siege, &raw mut chance as usize, m.i32(siege + 0x5c)? as usize])?;
        let period = GameFunction::at(points::SIEGE_PERIOD).call(m, [siege, 0])? as i32;
        Some(m.i32(siege + 0x38)?.saturating_mul(100) / period.max(1))
    } else {
        None
    };
    icon.bar(c"siege_progress_bar", phase);
    icon.text(c"siege_progress", if siege != 0 { format!("{}%", chance / 1000) } else { String::new() });
    for name in [c"unit_panel_bg", c"unit_panel_relation", c"holder_shield"] {
        icon.button(name, Some(action.clone()));
    }
    Ok(Some(icon))
}

fn construction(src: &Source, p: Province, id: ProvinceId, value: &PublishedProvinceScene, center: MapPoint, out: &mut Vec<MapIcon>) -> Result<()> {
    let m = src.m;
    if m.ptr(p.addr() + Province::CONSTRUCTIONS)? == 0 {
        return Ok(());
    }
    let Some(owner) = value.owner else { return Ok(()) };
    if owner != src.viewer {
        let c = src.country(owner);
        if c == 0 || Tag(m.u64(c + 0x18f0)?) != src.viewer {
            return Ok(());
        }
    }
    let items = domain::provinces::map_constructions(m, p, src.viewer).map_err(|e| format!("{e:?}"))?;
    for (i, item) in items.iter().enumerate() {
        use Tab::*;
        if item.index < 4 {
            if let Some(city) = value.city_entities.iter().filter(|c| c.list == city::CityEntityList::Construction).nth(item.index) {
                let mut icon = MapIcon::new(4, id, MapPoint(city.pos));
                icon.key.index = item.index;
                for (name, show) in [
                    (c"army_progress_bar", item.tab == Land),
                    (c"naval_progress_bar", item.tab == Navy),
                    (c"construction_progress_bar", !matches!(item.tab, Land | Navy)),
                ] {
                    icon.bar(name, show.then_some(i32::from(item.percent)));
                }
                out.push(icon);
            }
        }
        if items[..i].iter().any(|v| v.tab == item.tab) {
            continue;
        }
        let mut icon = MapIcon::new(9, id, center);
        icon.tab = Some(item.tab);
        for (name, show) in [
            (c"unit_type", matches!(item.tab, Land | Navy)),
            (c"building_type", item.tab == Buildings),
            (c"core_type", item.tab == Cores),
            (c"missionary_type", item.tab == Missionaries),
            (c"culture_type", item.tab == Culture),
        ] {
            icon.sprite(name, show.then_some(item.frame));
        }
        icon.text(c"construction_info", format!("{}%", item.percent));
        let count = items.iter().filter(|v| v.tab == item.tab).count();
        icon.text(c"queue_info", if count > 1 { count.to_string() } else { String::new() });
        icon.button(c"cancel_button", item.cancel.clone().map(|c| Action::Order(src.viewer, Box::new(DomainCommand::Provinces(c)))));
        out.push(icon);
    }
    Ok(())
}

fn routes(src: &Source, scene: &PublishedScene, out: &mut Vec<MapIcon>) -> Result<()> {
    let m = src.m;
    let world = src.ctx.world.addr();
    let routes = containers::pointers(m, src.map + 0x4b8, containers::MOST)?;
    for (index, (&route, value)) in routes.iter().zip(&scene.routes).enumerate() {
        if !value.visible {
            continue;
        }
        let from = m.ptr(route + 0x78)?;
        let link = m.ptr(route + 0x80)?;
        if from == 0 || link == 0 {
            continue;
        }
        let Some(id) = ProvinceId::new(m.u32(from + 0xdc)?) else { continue };
        if !scene.provinces.get(id.get() as usize).is_some_and(|s| s.discovered) {
            continue;
        }
        let to = m.ptr(link + t::LINK_TO)?;
        if to == 0 {
            continue;
        }
        let target = m.u32(to + t::INDEX)? as usize;
        if target >= m.u32(world + t::NODE_COUNT)? as usize {
            continue;
        }
        let node = m.ptr(world + t::NODES)? + target * t::NODE_SIZE;
        let mut amount = 0;
        for incoming in span(m, node + t::INCOMING, t::INCOMING_SIZE)? {
            if m.ptr(incoming + t::INCOMING_FROM)? == from {
                amount = m.i32(incoming + t::INCOMING_VALUE)?;
                break;
            }
        }
        let mut icon = MapIcon::new(11, id, MapPoint(position(m, route + 0xc8)?));
        icon.route = Some(crate::drawing::routes::Bounds::read(m, route)?);
        icon.key.index = index;
        icon.text(c"branch_income", format!("{:.2}", amount as f64 / 1000.));
        out.push(icon);
    }
    Ok(())
}

fn depot(src: &Source, p: usize, shape: usize) -> Result<Option<i32>> {
    let m = src.m;
    let c = src.country(src.viewer);
    let area = m.ptr(shape + 0x40)?;
    let areas = m.ptr(src.ctx.world.addr() + 0x1c88)?;
    if area == 0 || areas == 0 || c == 0 {
        return Ok(None);
    }
    let index = m.u32(area + 0x10)? as usize;
    if index >= containers::MOST {
        return Ok(None);
    }
    let row = m.ptr(areas + 0x18)? + index * 0x98;
    let entries = m.ptr(row + 0x28)?;
    for i in 0..containers::bounded(m.i32(row + 0x34)?, 4096)? {
        let at = entries + i * 0x28;
        if m.ptr(at + 0x10)? == p && GameFunction::at(points::DEPOT).call(m, [at, c])? as u8 != 0 {
            let owner = Tag(m.u64(at + 0x1c)?);
            let mut n = m.ptr(c + 0x1b88)?;
            for _ in 0..4096 {
                if n == 0 {
                    break;
                }
                if Tag(m.u64(n)?).index() == owner.index() {
                    return Ok(Some(2));
                }
                n = m.ptr(n + 16)?;
            }
            return Ok(Some(1));
        }
    }
    Ok(None)
}

fn loot(src: &Source, p: usize, owner: Tag) -> Result<Option<Vec<u8>>> {
    let m = src.m;
    if owner.index() < 0 || !src.viewer.valid() {
        return Ok(None);
    }
    let Ok(c) = game::country(m, src.ctx, src.viewer) else { return Ok(None) };
    let Some(r) = c.relations().get(m, owner.index() as usize, 32768)? else { return Ok(None) };
    if r.diplomacy(m)?.is_none() || GameFunction::at(points::LOOTABLE).call(m, [r.addr()])? as u8 == 0 {
        return Ok(None);
    }
    let mut maximum = 0i32;
    GameFunction::at(points::LOOT_VALUE).call(m, [p, &raw mut maximum as usize, src.viewer.0 as usize])?;
    let remaining = i64::from(maximum) * i64::from(m.i32(p + 0x8c8)?) / 1000;
    let mut text = format!("{}.{}", remaining / 1000, remaining.abs() / 100 % 10).into_bytes();
    text.push(0xa4);
    Ok(Some(text))
}

fn fort(src: &Source, p: Province, id: ProvinceId, marker: usize, enabled: bool) -> Result<Fort> {
    let m = src.m;
    let inactive = p.fort_level_mothballed(m)?;
    let city = m.u8(p.addr() + 0x2dd8)? != 0;
    let mothballed = p.mothball(m)? == 2;
    let level = if mothballed { inactive } else { p.fort_level(m)? };
    let c = src.country(src.viewer);
    let owner = p.owner(m)?;
    let listed = |offset| -> Result<bool> {
        if c == 0 {
            return Ok(false);
        }
        let mut node = m.ptr(c + offset)?;
        for _ in 0..4096 {
            if node == 0 {
                break;
            }
            if Tag(m.u64(node)?).index() == owner.index() {
                return Ok(true);
            }
            node = m.ptr(node + list::NEXT)?;
        }
        Ok(false)
    };
    let allied = (level > 0 && listed(0x1bc0)?) || (inactive > 0 && listed(0x1b88)?);
    let in_range = !mothballed && !city && inactive <= 0 && GameFunction::at(points::IN_FORT_RANGE).call(m, [p.addr()])? as u8 != 0;
    let hostile = c != 0 && functions::PROVINCE_FORT_ZOC.call(m, [p.addr(), src.viewer.0 as usize])? != 0;
    let own = src.viewer.valid() && owner.index() == src.viewer.index();
    let mut shared = false;
    if enabled && c != 0 && (in_range || city || level > 0) {
        for tag in span(m, c + 0x1a30, 8)? {
            if functions::PROVINCE_FORT_ZOC.call(m, [p.addr(), m.u64(tag)? as usize])? != 0 {
                shared = true;
                break;
            }
        }
    }
    let visible = allied || enabled && (city || level > 0) && (own || hostile);
    let with_army = enabled && (city || level > 0 || in_range) && (own || hostile || shared);
    let own_control = own && (!hostile || GameFunction::at(functions::HIGHEST_FORT).call(m, [p.addr()])? != 0);
    let base = if mothballed {
        2 + i32::from(inactive > 0)
    } else if !city && inactive > 0 {
        3
    } else if in_range && own_control {
        6
    } else if in_range && hostile {
        5
    } else {
        1
    };
    Ok(Fort {
        province: id,
        anchor: MapPoint(position(m, marker + 0x510)?),
        visible,
        with_army,
        base,
        in_range,
        own_control,
        shared,
        origin: m.u32(p.addr() + 0x8ec)? == id.get(),
    })
}

fn predicted_battle(m: &Memory, p: usize) -> Result<Option<i32>> {
    let mut outputs = [0u64; 7];
    let at = outputs.as_mut_ptr() as usize;
    let predicted = GameFunction::at(points::PREDICT_BATTLE).call(m, [p, at, at + 8, at + 16, at + 24, at + 32, at + 40, at + 48])?;
    Ok((predicted as u8 != 0).then_some(outputs[3] as i32))
}

fn institution(src: &Source, id: ProvinceId) -> Result<Option<Vec<u8>>> {
    let m = src.m;
    let births = m.ptr(src.ctx.world.addr() + 0x2288)?;
    if births == 0 {
        return Ok(None);
    }
    let db = eu4_harmony_core_native::objects::campaign::functions::INSTITUTIONS.call(m, [])?;
    for def in containers::pointers(m, db + 0x10, 4096)?.into_iter().rev() {
        let index = m.u32(def + 0x10)? as usize;
        if index < 4096 && m.u32(births + index * 4)? == id.get() {
            let mut key = b"GFX_icon_institution_".to_vec();
            key.extend(game_string::read(m, def + 0x18)?);
            return Ok(Some(key));
        }
    }
    Ok(None)
}

pub(super) fn capture(src: &Source, scene: &mut PublishedScene) -> Result<()> {
    let m = src.m;
    let mut icons = std::mem::take(&mut scene.icons);
    let mut combat = HashSet::new();
    icons.items.retain(|item| match item.key.pool.0 {
        0 => !matches!(scene.map_mode, 4 | 0x17),
        1 => scene.map_mode != 0x17,
        _ => combat.insert(item.key.province),
    });
    icons.centers.resize(src.count, None);
    let markers = m.ptr(src.map + MARKERS)?;
    let returns: HashSet<_> = icons.armies.values().filter_map(|army| army.return_province).collect();
    let out = &mut icons.items;
    if scene.map_mode == 4 {
        routes(src, scene, out)?;
    }
    for (i, value) in scene.provinces.iter().enumerate().skip(1) {
        if !value.discovered {
            continue;
        }
        let id = ProvinceId::new(i as u32).unwrap();
        let p = src.provinces + i * Province::SIZE;
        let shape = m.ptr(p + 0x28)?;
        let [x, z] = icons.geometry[i].center.map(f32::from);
        let y = if x == 0. && z == 0. {
            19.
        } else {
            let cell = meshes::picking::HEIGHT.call(m, [src.data + meshes::picking::HEIGHTS, x as i16 as usize, z as i16 as usize])?;
            (f32::from(m.u8(cell)?) * 0.2).max(19.)
        };
        let center = MapPoint([x, y + 2., z]);
        icons.centers[i] = Some(center);
        let marker = markers + i * MARKER_SIZE;
        if value.under_fog {
            continue;
        }
        let flags = m.u64(marker)?;
        let bit = |b: u32| flags & (1u64 << b) != 0;
        let province = Province::from_addr(p).unwrap();
        construction(src, province, id, value, center, out)?;
        if bit(28) {
            let node = m.ptr(p + 0xe8)?;
            if node != 0 {
                let def = m.ptr(node + t::DEFINITION)?;
                if def != 0 && m.u32(def + 0xdc)? == id.get() {
                    let mut icon = MapIcon::new(10, id, MapPoint(position(m, marker + 0x414)?).offset(-2., -2.));
                    let mut total = m.i32(node + t::LOCAL_VALUE)?.saturating_sub(m.i32(node + 0xbc)?);
                    for entry in span(m, node + t::INCOMING, t::INCOMING_SIZE)? {
                        total = total.saturating_add(m.i32(entry + t::INCOMING_VALUE)?);
                    }
                    icon.text(c"total_value", format!("{:.2}", total as f64 / 1000.));
                    let viewer = src.viewer.index() as usize;
                    let entries = m.ptr(node + t::ENTRIES)?;
                    if entries != 0 && viewer < m.u32(node + 0x24)? as usize {
                        let entry = entries + viewer * t::ENTRY_SIZE;
                        let cap = (i64::from(m.i32(entry + t::MAX_POWER)?) * i64::from(m.i32(entry + t::MAX_DEMAND)?) / 1000).max(0);
                        let power = cap.min(i64::from(m.i32(entry + t::OWN_POWER)?)) + i64::from(m.i32(entry + t::GOT)?) - i64::from(m.i32(entry + t::GIVEN)?);
                        let share = (power * 100).checked_div(i64::from(m.i32(node + t::TOTAL_POWER)?)).unwrap_or(0);
                        let precision = if power >= 100000 {
                            0
                        } else if power >= 10000 {
                            1
                        } else {
                            2
                        };
                        icon.text(c"influence", format!("{:.*} ({}%)", precision, power as f64 / 1000., share));
                        icon.show(c"merchant", m.u8(entry + t::HAS_MERCHANT)? != 0);
                    } else {
                        icon.text(c"influence", "");
                        icon.show(c"merchant", false);
                    }
                    if let Some(node) = TradeNodeId::identify(m, src.ctx.world, node).map_err(|e| format!("{e:?}"))? {
                        icon.button(c"expand_interface", Some(Action::Node(node)));
                    }
                    out.push(icon);
                }
            }
            if bit(41) && (m.ptr(p + 0x960)? != 0 || m.ptr(p + 0x2f0)? != m.ptr(p + 0x2f8)?) {
                let sprite = if let Some(data) = province.center_of_trade(m)?.map(|c| c.data(m)).transpose()?.flatten() {
                    Some(game_string::written(m, |out| GameFunction::at(points::CENTER_IMAGE).call(m, [data.addr(), out]))?.1)
                } else {
                    None
                };
                let images = domain::provinces::trade_modifier_images(m, province).map_err(|e| format!("{e:?}"))?;
                if sprite.is_some() || !images.is_empty() {
                    let mut icon = MapIcon::new(15, id, center);
                    icon.fields.push(Field::TradeModifiers { center: sprite, images });
                    out.push(icon);
                }
            }
        }
        if bit(38) && value.land && m.u8(shape + 0x229)? & 8 == 0 {
            if let Some(good) = province.trade_good(m)? {
                let mut icon = MapIcon::new(12, id, center);
                icon.sprite(c"trade_goods_icon", Some(m.i32(good.addr() + 0x78)?));
                out.push(icon);
            }
        }
        if bit(39) {
            let converting = m.ptr(p + 0x838)?;
            let source = m.ptr(p + 0x840)?;
            if converting != 0 || m.u8(p + 0x959)? & 1 != 0 {
                let mut icon = MapIcon::new(13, id, center);
                let religion = if source != 0 {
                    m.ptr(source + 0x28)?
                } else if converting != 0 {
                    m.ptr(converting + 0x28)?
                } else {
                    0
                };
                icon.bar(c"reformation_conversion_progress", (converting != 0).then_some(m.i32(p + 0x830)? / 1000));
                icon.show(c"reformation_conversion_progressframe", converting != 0);
                icon.show(c"religious_conversion_center_frames", source != 0);
                icon.sprite(c"reformation_conversion_icon", if religion != 0 { Some(m.i32(religion + 0x570)?) } else { None });
                out.push(icon);
            }
        }
        if bit(40) && m.u8(shape + 0x228)? & 32 != 0 {
            let mut icon = MapIcon::new(14, id, center);
            icon.fields.push(Field::Wind(m.i32(shape + 0x19c)?));
            out.push(icon);
        }
        if value.land && (bit(46) || returns.contains(&id) || province.fort_level(m)? > 0 || province.fort_level_mothballed(m)? > 0) {
            let fort = fort(src, province, id, marker, bit(46))?;
            if fort.visible || fort.with_army || returns.contains(&id) {
                icons.forts.push(fort);
            }
        }
        let flip = m.i32(p + 0x8e8)?;
        if flip > 0 {
            let mut icon = MapIcon::new(20, id, center);
            icon.bar(c"fort_flip_progress_bar", Some(flip / m.i32(m.at(points::FLIP_DAYS))?.max(1) / 10));
            out.push(icon);
        }
        if bit(48) && m.ptr(p + 0x380)? == 0 {
            if let Some(modifier) = predicted_battle(m, p)? {
                let mut icon = MapIcon::new(21, id, center.offset(7., -2.));
                icon.sprite(c"icon", Some(if value.land { 1 } else { 2 }));
                icon.sprite(c"attacker_combat_mod", (modifier > 0).then_some(modifier));
                out.push(icon);
            }
        }
        if let Some(amount) = value.owner.filter(|_| bit(49) && value.land).map(|owner| loot(src, p, owner)).transpose()?.flatten() {
            let mut icon = MapIcon::new(22, id, center);
            icon.text(c"current_loot", amount);
            out.push(icon);
        }
        if bit(50) && value.land {
            if let Some(key) = institution(src, id)? {
                let mut icon = MapIcon::new(23, id, center);
                icon.fields.push(Field::Image(c"institution_icon", key));
                out.push(icon);
            }
        }
        if bit(51) && src.viewer.valid() {
            let mut tag = 0u64;
            GameFunction::at(points::OBJECTIVE).call(m, [p, &raw mut tag as usize, src.viewer.0 as usize])?;
            if Tag(tag).valid() {
                let mut icon = MapIcon::new(24, id, center);
                icon.shield(c"country_flag", Some(Tag(tag)));
                out.push(icon);
            }
        }
        if bit(52) {
            if let Some(frame) = depot(src, p, shape)? {
                let mut icon = MapIcon::new(25, id, center.offset(-5., -2.));
                icon.sprite(c"icon", Some(frame));
                out.push(icon);
            }
        }
        if bit(53) && value.capital_indicator {
            let c = value.owner.map_or(0, |owner| src.country(owner));
            let school = if c != 0 { m.ptr(c + 0x28b8)? } else { 0 };
            if school != 0 && method(m, school, 0x88)? as u8 != 0 {
                let mut icon = MapIcon::new(26, id, center);
                icon.fields.push(Field::Image(c"icon", game_string::read(m, school + 0x110)?));
                out.push(icon);
            }
        }
        if bit(55) && value.owner == Some(src.viewer) && m.u8(p + 0x958)? & 16 != 0 {
            let colony = m.ptr(p + 0x970)?;
            if colony != 0 {
                let mut icon = MapIcon::new(28, id, center);
                icon.bar(c"minority_expulsion_progress", Some(m.i32(colony + 0x3f8)? / 10000));
                out.push(icon);
            }
        }
        if bit(56) && m.ptr(p + 0x848)? != 0 {
            out.push(MapIcon::new(29, id, center));
        }
        if bit(57) {
            let manager = m.ptr(src.ctx.world.addr() + 0x7470)?;
            if manager != 0 {
                let revolution = m.ptr(manager + 0x20)?;
                if revolution != 0 {
                    let is_center = m.ptr(revolution)? == p;
                    let targets = m.ptr(revolution + 0x10)?;
                    let count = containers::bounded(m.i32(revolution + 0x1c)?, 4096)?;
                    if is_center || (0..count).any(|j| m.ptr(targets + j * 8).and_then(|entry| m.ptr(entry + 0x10)) == Ok(p)) {
                        let mut icon = MapIcon::new(30, id, center);
                        icon.show(c"revolution_center_icon", is_center);
                        icon.show(c"revolution_spread_icon", !is_center);
                        out.push(icon);
                    }
                }
            }
        }
        if bit(58) {
            for item in containers::pointers(m, p + 0x9d0, 4096)? {
                if method(m, item, 0x70)? as u8 != 0 {
                    out.push(MapIcon::new(31, id, center));
                    break;
                }
            }
        }
    }
    scene.icons = icons;
    Ok(())
}

#[test]
fn unit_counts_keep_ship_and_land_units_distinct() {
    assert_eq!(strength(8300, true), "8.3k");
    assert_eq!(strength(100000, true), "100k");
    assert_eq!(strength(1250000, true), "1.2M");
    assert_eq!(strength(83000, false), "83");
}
