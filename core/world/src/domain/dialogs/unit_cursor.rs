//! The movement predicates of 0x116e910, evaluated on the simulation thread.
//! Only the cursor index crosses back to the GUI.
use super::MapTarget;
use crate::{
    commands::movement::{self, BLOCKED, CAN_MOVE, CAN_TRANSPORT, EXPLORATION_RULE, EXPLORATION_SLOT, KNOWN_TARGET, RETREAT_SLOT, UNLOAD},
    domain::{self, MapUnitId, MapUnitKind},
    Country, GResult, Province, Tag, World,
};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{army_rva::FIND_ID, campaign::classes, ProvinceGeometry, RouteOptions, Unit},
    points::Point,
};

static CAN_ENTER_PROVINCE: domain::CheckedCall<4> = domain::CheckedCall::direct(0xd41f2e, "e8 2d 3d 00 00", "Unit can enter destination province");
static MAY_CARRY: domain::CheckedCall<3> = domain::CheckedCall::direct(0x116f286, "e8 65 ba 79 ff", "Fleet may take selected army aboard");

pub(super) fn points() -> Vec<Point> {
    vec![CAN_ENTER_PROVINCE.point(), MAY_CARRY.point()]
}

fn find(m: &Memory, id: MapUnitId) -> GResult<Option<Unit>> {
    let holder = FIND_ID.call(m, [std::ptr::from_ref(&id.id) as usize])?;
    let Some(unit) = holder.checked_sub(Unit::ID_HOLDER).and_then(Unit::from_addr) else { return Ok(None) };
    Ok((movement::identity(m, unit)? == Some(id)).then_some(unit))
}

struct Viewer {
    tag: Tag,
    country: Country,
}

impl Viewer {
    fn hostile(&self, m: &Memory, other: Tag) -> GResult<bool> {
        let own = i32::from(self.tag.index());
        let other = i32::from(other.index());
        if other == own || other <= 0 {
            return Ok(false);
        }
        let count = self.country.hostile_count(m)? as usize;
        if count > domain::TAGS {
            return Err("invalid hostile country count".to_owned().into());
        }
        let base = self.country.hostile(m)?;
        for i in 0..count {
            if m.i32(base + i * Country::HOSTILE_SIZE)? == other {
                return Ok(true);
            }
        }
        let special = crate::special_countries(m)?;
        Ok(special.contains(&own) || special.contains(&other))
    }
}

pub(super) fn evaluate(m: &Memory, ctx: &World, unit_id: MapUnitId, target: MapTarget) -> GResult<u8> {
    let tag = ctx.player.seen_as();
    if !tag.normal() {
        return Ok(4);
    }
    let viewer = Viewer { tag, country: crate::country(m, ctx, tag)? };
    let Some(selected) = find(m, unit_id)? else { return Ok(4) };
    let navy = unit_id.kind == MapUnitKind::Navy;
    let province = match target {
        MapTarget::Stack { unit, fleet, .. } => {
            let kind = if fleet { MapUnitKind::Navy } else { MapUnitKind::Army };
            let Some(target) = find(m, MapUnitId { id: unit, kind })? else { return Ok(4) };
            let owner = target.owner(m)?;
            if owner.index() == tag.index() {
                return Ok(4);
            }
            return Ok(if navy == fleet && viewer.hostile(m, owner)? { 7 } else { 5 });
        }
        MapTarget::Province(id) => id,
    };
    let Some(prov) = crate::province_array(m, ctx.world)?.get(province.get() as usize) else { return Ok(4) };
    let Some(geom) = prov.geometry(m)? else { return Ok(4) };
    if !domain::discovered(m, prov, tag)? && KNOWN_TARGET.call(m, [prov.addr(), tag.0 as usize])? as u8 == 0 {
        // The failed discovery check above still holds throughout this read.
        let allowed = if navy {
            m.call(m.vslot(selected.addr(), EXPLORATION_SLOT)?, &[selected.addr()])? as u8 != 0 && EXPLORATION_RULE.call(m, [ctx.world.addr()])? as u8 == 0
        } else {
            can_enter(m, selected, prov)?
        };
        return Ok(if allowed { 6 } else { 5 });
    }
    let land = geom.terrain(m)? & ProvinceGeometry::LAND != 0;
    if navy {
        fleet_cursor(m, &viewer, selected, prov, land)
    } else {
        army_cursor(m, &viewer, selected, prov, land)
    }
}

fn can_enter(m: &Memory, unit: Unit, prov: Province) -> GResult<bool> {
    Ok(CAN_ENTER_PROVINCE.target().call(m, [unit.addr(), prov.addr(), 0, 0])? as u8 != 0)
}

fn fleet_cursor(m: &Memory, viewer: &Viewer, fleet: Unit, prov: Province, land: bool) -> GResult<u8> {
    if BLOCKED.call(m, [fleet.addr(), prov.addr()])? as u8 != 0 {
        return Ok(5);
    }
    if !land {
        for unit in prov.units().read(m, movement::MAX_UNITS)? {
            if viewer.hostile(m, unit.owner(m)?)? {
                return Ok(7);
            }
        }
        return Ok(6);
    }
    let owner = prov.owner(m)?;
    if !owner.valid() || prov.port(m)? == 0 {
        return Ok(5);
    }
    if owner.index() == viewer.tag.index() || (CAN_MOVE.call(m, [fleet.addr(), 0])? as u8 != 0 && can_enter(m, fleet, prov)?) {
        return Ok(6);
    }
    if fleet.aboard().count(m)? > 0 && UNLOAD.call(m, [fleet.addr(), prov.addr()])? as u8 != 0 {
        return Ok(if viewer.hostile(m, owner)? { 7 } else { 6 });
    }
    Ok(5)
}

fn army_cursor(m: &Memory, viewer: &Viewer, army: Unit, prov: Province, land: bool) -> GResult<u8> {
    if army.attached_to(m)?.is_some() {
        return Ok(5);
    }
    let direct = CAN_MOVE.call(m, [army.addr(), prov.addr()])? as u8 != 0 && can_enter(m, army, prov)?;
    let transport =
        !direct && (CAN_TRANSPORT.call(m, [army.addr(), prov.addr(), 0, 0])? as u8 != 0 || CAN_TRANSPORT.call(m, [army.addr(), prov.addr(), 0, 1])? as u8 != 0);
    if !(direct || transport) || m.call(m.vslot(army.addr(), RETREAT_SLOT)?, &[army.addr()])? as u8 != 0 {
        return Ok(5);
    }
    let owner = prov.owner(m)?;
    if owner.index() == viewer.tag.index() {
        return Ok(6);
    }
    if viewer.hostile(m, owner)? {
        return Ok(7);
    }
    if !land {
        for fleet in prov.units().read(m, movement::MAX_UNITS)? {
            if m.ptr(fleet.addr())? == m.at(classes::FLEET)
                && fleet.owner(m)?.index() == viewer.tag.index()
                && MAY_CARRY.target().call(m, [fleet.addr(), army.addr(), u32::MAX as usize])? as u8 != 0
            {
                return Ok(8);
            }
        }
        return Ok(5);
    }
    if !owner.valid() {
        return Ok(9);
    }
    let access = m.call(m.vslot(army.addr(), Unit::CAN_ENTER)?, &[army.addr(), prov.addr(), 0, 0, 0, RouteOptions::NO_TAG as usize, 0, 0, 0])?;
    Ok(if access as u8 != 0 { 6 } else { 9 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{domain::ProvinceId, player::Player, CountryTable, NativeWorld};
    use eu4_harmony_core_native::{
        objects::{campaign::globals, list, Map},
        test_image::{Image, Object},
    };

    const OWN: Tag = Tag(0x0100_0001_0041_5246);
    const ENEMY: Tag = Tag(0x0100_0002_0047_4e45);
    const NEUTRAL: Tag = Tag(0x0100_0003_0054_4143);

    extern "C" fn yes(_: usize, _: usize) -> usize {
        1
    }
    extern "C" fn no(_: usize, _: usize) -> usize {
        0
    }
    extern "C" fn enter(_: usize, _: usize, a: usize, b: usize) -> usize {
        usize::from(a == 0 && b == 0)
    }
    extern "C" fn transport(_: usize, _: usize, _: usize, alternate: usize) -> usize {
        alternate
    }
    extern "C" fn disabled(_: usize) -> usize {
        0
    }
    extern "C" fn enabled(_: usize) -> usize {
        1
    }
    extern "C" fn carry(_: usize, _: usize, limit: usize) -> usize {
        usize::from(limit == u32::MAX as usize)
    }
    extern "C" fn access(_: usize, _: usize, _: usize, _: usize, _: usize, tag: usize, _: usize, _: usize, _: usize) -> usize {
        usize::from(tag == RouteOptions::NO_TAG as usize)
    }

    fn country() -> Object {
        Object::new(Country::HOSTILE_COUNT + 4)
            .u64(Country::TAG, OWN.0)
            .i32(Country::HOSTILE_COUNT, 2)
            .points_to(Country::HOSTILE, Object::new(2 * Country::HOSTILE_SIZE).i32(Country::HOSTILE_SIZE, i32::from(ENEMY.index())))
    }

    // Test units use their address as the lookup key.
    extern "C" fn lookup(key: usize) -> usize {
        (Memory { base: 0 }).ptr(key).unwrap() + Unit::ID_HOLDER
    }

    fn context(world: &Object) -> World {
        World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            countries: CountryTable::from_addr(world.at()).unwrap(),
            date: 0,
            player: Player::Observes { own: Tag::NONE, in_view: Some(OWN) },
        }
    }

    #[test]
    fn stack_requires_current_identities_and_matching_kinds() {
        let image = Image::new();
        let m = image.memory();
        image.function(FIND_ID.rva(), lookup as *const ()).i32(globals::SPECIAL_COUNTRIES[0], 7);
        let world = Object::new(16).points_to(8, country());
        let ctx = context(&world);
        let army = Object::new(0x100).u64(0, m.at(classes::ARMY) as u64);
        let unit = MapUnitId { kind: MapUnitKind::Army, id: army.at() as u64 };
        army.set(Unit::ID, &unit.id.to_le_bytes());
        let other = Object::new(0x100).u64(0, m.at(classes::ARMY) as u64).u64(Unit::OWNER, ENEMY.0);
        other.set(Unit::ID, &other.at().to_le_bytes());
        let cursor = |fleet| {
            let target = MapTarget::Stack { province: ProvinceId::new(1).unwrap(), unit: other.at() as u64, fleet };
            evaluate(m, &ctx, unit, target).unwrap()
        };
        assert_eq!(cursor(false), 7);
        assert_eq!(cursor(true), 4);
        other.set(0, &m.at(classes::FLEET).to_le_bytes());
        assert_eq!(cursor(true), 5);
        other.set(Unit::OWNER, &OWN.0.to_le_bytes());
        assert_eq!(cursor(true), 4);
        other.set(Unit::OWNER, &ENEMY.0.to_le_bytes());
        army.set(Unit::ID, &0u64.to_le_bytes());
        assert_eq!(cursor(true), 4);
    }

    #[test]
    fn unknown_sea_requires_both_fleet_eligibility_and_exploration_rules() {
        let image = Image::new();
        let m = image.memory();
        let offset = Province::SIZE;
        let provinces = Object::new(2 * offset)
            .points_to(offset + Province::GEOMETRY, Object::new(0x240))
            .u8(offset + Province::FOGGED, Province::UNDISCOVERED_BIT)
            .i32(offset + domain::DISCOVERY + domain::WORD_CAPACITY, 1)
            .i32(offset + domain::DISCOVERY + domain::WORD_COUNT, 1)
            .u32(offset + domain::DISCOVERY + domain::BIT_COUNT, 2)
            .points_to(offset + Province::DISCOVERED_BY, Object::new(4));
        let first = provinces.at() as u64;
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first).u64(Map::PROVINCES + 8, first + (2 * offset) as u64);
        let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first).points_to(8, country());
        let fleet = Object::new(0x100).u64(0, m.at(classes::FLEET) as u64);
        let unit = MapUnitId { kind: MapUnitKind::Navy, id: fleet.at() as u64 };
        fleet.set(Unit::ID, &unit.id.to_le_bytes());
        image
            .u64(globals::MAP, map.at() as u64)
            .function(FIND_ID.rva(), lookup as *const ())
            .function(KNOWN_TARGET.rva(), no as *const ())
            .function(EXPLORATION_RULE.rva(), enabled as *const ())
            .u64(classes::FLEET + EXPLORATION_SLOT, disabled as *const () as u64);
        let cursor = || evaluate(m, &context(&world), unit, MapTarget::Province(ProvinceId::new(1).unwrap())).unwrap();
        assert_eq!(cursor(), 5);
        image.u64(classes::FLEET + EXPLORATION_SLOT, enabled as *const () as u64);
        assert_eq!(cursor(), 5);
        image.function(EXPLORATION_RULE.rva(), disabled as *const ());
        assert_eq!(cursor(), 6);
    }

    #[test]
    fn army_uses_owner_attachment_access_and_friendly_transports() {
        let image = Image::new();
        let m = image.memory();
        image
            .i32(globals::SPECIAL_COUNTRIES[1], 7)
            .function(CAN_MOVE.rva(), yes as *const ())
            .function(CAN_ENTER_PROVINCE.target().rva(), enter as *const ())
            .function(CAN_TRANSPORT.rva(), transport as *const ())
            .function(MAY_CARRY.target().rva(), carry as *const ())
            .u64(classes::ARMY + RETREAT_SLOT, disabled as *const () as u64)
            .u64(classes::ARMY + Unit::CAN_ENTER, access as *const () as u64);
        let c = country();
        let viewer = Viewer { tag: OWN, country: Country::from_addr(c.at()).unwrap() };
        let army = Object::new(Unit::ATTACHED_TO + 8).u64(0, m.at(classes::ARMY) as u64);
        let fleet = Object::new(0x100).u64(0, m.at(classes::FLEET) as u64).u64(Unit::OWNER, OWN.0);
        let p = Object::new(Province::SIZE).list(Province::UNITS, vec![(fleet, false)]);
        let cursor = |owner: Tag, land| {
            p.set(Province::OWNER, &owner.0.to_le_bytes());
            army_cursor(m, &viewer, Unit::from_addr(army.at()).unwrap(), Province::from_addr(p.at()).unwrap(), land).unwrap()
        };
        assert_eq!(cursor(ENEMY, true), 7);
        assert_eq!(cursor(OWN, true), 6);
        assert_eq!(cursor(NEUTRAL, true), 6);
        assert_eq!(cursor(Tag::NONE, true), 9);
        image.function(CAN_MOVE.rva(), no as *const ());
        assert_eq!(cursor(Tag::NONE, false), 8);
        image.i32(globals::SPECIAL_COUNTRIES[2], i32::from(NEUTRAL.index()));
        assert_eq!(cursor(NEUTRAL, true), 7);
        army.set(Unit::ATTACHED_TO, &army.at().to_le_bytes());
        assert_eq!(cursor(OWN, true), 5);
        army.set(Unit::ATTACHED_TO, &0usize.to_le_bytes());
        image.u64(classes::ARMY + RETREAT_SLOT, enabled as *const () as u64);
        assert_eq!(cursor(OWN, true), 5);
    }

    #[test]
    fn fleets_attack_at_sea_but_need_a_port_and_cargo_to_unload() {
        let image = Image::new();
        let m = image.memory();
        image.function(BLOCKED.rva(), no as *const ()).function(CAN_MOVE.rva(), no as *const ()).function(UNLOAD.rva(), yes as *const ());
        let c = country();
        let viewer = Viewer { tag: OWN, country: Country::from_addr(c.at()).unwrap() };
        let fleet = Object::new(Unit::ABOARD + list::SIZE);
        let enemy = Object::new(0x100).u64(Unit::OWNER, ENEMY.0);
        let p = Object::new(Province::SIZE).u64(Province::OWNER, ENEMY.0).list(Province::UNITS, vec![(enemy, false)]);
        let cursor = |land| fleet_cursor(m, &viewer, Unit::from_addr(fleet.at()).unwrap(), Province::from_addr(p.at()).unwrap(), land).unwrap();
        assert_eq!(cursor(false), 7);
        assert_eq!(cursor(true), 5);
        p.set(Province::PORT, &1usize.to_le_bytes());
        assert_eq!(cursor(true), 5);
        fleet.set(Unit::ABOARD + list::COUNT, &1i32.to_le_bytes());
        assert_eq!(cursor(true), 7);
        image.function(BLOCKED.rva(), yes as *const ());
        assert_eq!(cursor(false), 5);
    }
}
