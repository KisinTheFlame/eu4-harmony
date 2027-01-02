use super::*;
use capture::Source;
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(in crate::drawing) enum UnitAnimState {
    Idle,
    Walk,
    Move,
    Retreat,
    Attack,
    Siege,
}
#[derive(Debug, PartialEq)]
pub(in crate::drawing) struct PublishedUnitSlot {
    pub slot: u8,
    pub entity_desc: Option<Address>,
    pub owner: Tag,
    pub pos: [f32; 3],
    pub facing: f32,
    pub primary_anim: UnitAnimState,
    pub fallback_anim: UnitAnimState,
    pub strengths: [i32; 4],
}
#[derive(Clone, Copy, Default)]
struct Candidate {
    unit: usize,
    priority: usize,
    own: bool,
    moving: bool,
    progress: f32,
    army: bool,
}
#[derive(Default)]
struct Stack {
    winner: Option<Candidate>,
    strengths: [i32; 4],
}
impl Stack {
    fn group(&self, representative: Candidate) -> map_icons::UnitGroup {
        // The model uses all four totals. The label takes only the
        // representative's priority bucket, even in a mixed fleet.
        map_icons::UnitGroup { army: representative.army, strength: self.strengths[representative.priority] }
    }

    fn add(&mut self, c: Candidate, strength: i32) {
        self.strengths[c.priority] = self.strengths[c.priority].wrapping_add(strength);
        if let Some(old) = &mut self.winner {
            if !(c.moving && c.progress > old.progress) {
                if c.priority < old.priority || c.priority == old.priority && !c.own {
                    return;
                }
                if old.own && !c.own {
                    old.priority = c.priority;
                    return;
                }
            }
        }
        self.winner = Some(c);
    }
}
fn visibility(src: &Source, p: usize, visible: bool) -> Result<u8> {
    if visible {
        return Ok(3);
    }
    let m = src.m;
    let mut mode = 0;
    let mut node = m.ptr(p + Province::UNITS)?;
    for _ in 0..containers::MOST {
        if node == 0 {
            return Ok(mode);
        }
        let u = m.ptr(node)?;
        node = m.ptr(node + list::NEXT)?;
        let own = Tag(m.u64(u + Unit::OWNER)?).index() == src.viewer.index();
        let battle = m.ptr(u + Unit::BATTLE)? != 0;
        if m.u8(u + Unit::SELECTED)? != 0 || own && m.u8(src.ctx.world.addr() + 0x7484)? != 0 {
            mode = if own && battle { 1 } else { 2 };
        } else if !battle {
            let place = m.ptr(u + 0x1a8)?;
            if place == 0 {
                continue;
            }
            let path = m.ptr(place + 0x58)?;
            if m.ptr(place + 0x60)?.saturating_sub(path) >= 4 {
                let i = m.u32(path)? as usize;
                if i < src.count {
                    let to = src.provinces + i * Province::SIZE;
                    if (m.u8(to + 0x959)? & 32 == 0 || m.u8(to + 0x958)? & 2 == 0) && src.discovered(to)? {
                        return Ok(3);
                    }
                }
            }
        }
    }
    Err("invalid unit list".into())
}
pub(super) fn allegiance(src: &Source, u: usize, owner: Tag, army: bool) -> Result<usize> {
    let m = src.m;
    let viewer = src.viewer;
    if owner.index() == viewer.index() {
        return Ok(2 + usize::from(m.u8(u + Unit::SELECTED)? != 0));
    }
    let c = src.country(viewer);
    if c == 0 {
        return Ok(0);
    }
    if functions::COUNTRY_ACCESS.call(m, [c, owner.0 as usize, 0, 0, 0])? as u8 != 0 {
        return Ok(1);
    }
    let friendly = |tag: Tag| -> Result<bool> {
        let other = src.country(tag);
        if other == 0 || tag.index() == viewer.index() {
            return Ok(false);
        }
        if GameFunction::at(points::RELATIONSHIP).call(m, [other + 0x14f8, viewer.0 as usize])? as u8 != 0 {
            return Ok(true);
        }
        for global in eu4_harmony_core_native::objects::campaign::globals::SPECIAL_COUNTRIES {
            let index = m.i32(m.at(global))?;
            if index == viewer.index() as i32 || index == tag.index() as i32 {
                return Ok(true);
            }
        }
        Ok(false)
    };
    if friendly(owner)? {
        return Ok(2);
    }
    if army && method(m, u, 0x90)? as u8 != 0 {
        let mut tag = 0u64;
        GameFunction::at(functions::UNIT_HIRED_TAG_FN).call(m, [method(m, u, 0x68)?, std::ptr::from_mut(&mut tag) as usize])?;
        if friendly(Tag(tag))? {
            return Ok(2);
        }
    }
    Ok(0)
}
pub(super) fn select(
    src: &Source,
    p: usize,
    visible: bool,
    pass: &mut PlacePass,
    icons: &mut crate::drawing::icons::values::PublishedMapIcons,
) -> Result<Vec<PublishedUnitSlot>> {
    let m = src.m;
    let mut node = m.ptr(p + Province::UNITS)?;
    if node == 0 {
        return Ok(vec![]);
    }
    let mode = visibility(src, p, visible)?;
    if mode == 0 {
        return Ok(vec![]);
    }
    let mut stacks: [Stack; UNIT_COUNT] = Default::default();
    for _ in 0..containers::MOST {
        if node == 0 {
            break;
        }
        let u = m.ptr(node)?;
        node = m.ptr(node + list::NEXT)?;
        let owner = Tag(m.u64(u + Unit::OWNER)?);
        let own = owner.index() == src.viewer.index();
        if mode == 1 && m.ptr(u + Unit::BATTLE)? == 0 || mode == 2 && !own {
            continue;
        }
        let place = m.ptr(u + 0x1a8)?;
        if place == 0 {
            continue;
        }
        if let Some(dt) = pass.dt {
            if super::super::publication::units::simulating() && pass.stepped.insert(u) {
                let before = float(m, place + 0x30)?;
                let before_spline = m.ptr(place + 8)?;
                let advance: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(place::UPDATE)) };
                unsafe { advance(place, dt) };
                let after = float(m, place + 0x30)?;
                let after_spline = m.ptr(place + 8)?;
                pass.settling |= after.is_finite() && ((after - before).abs() > 1e-4 || (after_spline != 0 && after_spline != before_spline));
            }
        }
        let regiments = containers::pointers(m, u + Unit::REGIMENTS, containers::MOST)?;
        if regiments.is_empty() {
            continue;
        }
        let slot = place::SLOT.call(m, [u])? as u32 as usize;
        let Some(stack) = stacks.get_mut(slot) else { continue };
        let land = m.u8(m.ptr(m.ptr(u + Unit::LOCATION)? + 0x28)? + 0x228)? & 8 != 0;
        let army = method(m, u, 0x80)? as u8 != 0;
        if !land && ((army && !(11..19).contains(&slot)) || (m.i32(u + 0x128)? > 0 && m.i32(u + 0x110)? == 0)) {
            continue;
        }
        if army {
            let fleet = m.ptr(method(m, u, 0x68)? + Unit::FLEET)?;
            if fleet != 0 && (land || moving(m, m.ptr(fleet + 0x1a8)?)?) {
                continue;
            }
        }
        let priority = allegiance(src, u, owner, army)?;
        let strength = if method(m, u, 0x88)? as u8 != 0 {
            regiments.len() as i32 * 1000
        } else {
            let mut strength = 0i32;
            for r in regiments {
                strength = strength.wrapping_add(m.i32(r + 0x28)?);
            }
            strength
        };
        if own && army {
            if let Some(id) = game::commands::movement::identity(m, Unit::from_addr(u).ok_or("missing unit")?).map_err(|e| format!("{e:?}"))? {
                let previous = m.ptr(u + 0xf8)?;
                let location = m.ptr(u + Unit::LOCATION)?;
                let back = if previous != 0 && location != 0 && functions::PROVINCE_FORT_ZOC.call(m, [location, owner.0 as usize])? != 0 {
                    ProvinceId::new(m.u32(previous + 0x20)?)
                } else {
                    None
                };
                icons.armies.insert(id, crate::drawing::icons::values::ArmyPosition { return_province: back });
            }
        }
        stack.add(Candidate { unit: u, priority, own, army, moving: moving(m, place)?, progress: float(m, place + 0x30)? }, strength);
    }
    if node != 0 {
        return Err("unit list too long".into());
    }
    let mut result = vec![];
    for (slot, stack) in stacks.into_iter().enumerate() {
        let Some(c) = stack.winner else { continue };
        let u = c.unit;
        let place = m.ptr(u + 0x1a8)?;
        let entity_desc = Address::new(GameFunction::at(points::UNIT_MODEL).call(m, [0, u])?);
        let mut pos = [0f32; 3];
        place::POSITION.call(m, [place, pos.as_mut_ptr() as usize])?;
        let facing: unsafe extern "C" fn(usize) -> f32 = unsafe { std::mem::transmute(m.at(points::FACING)) };
        let facing = unsafe { facing(place) };
        if !facing.is_finite() || !pos.iter().all(|f| f.is_finite()) {
            return Err("invalid unit pose".into());
        }
        let mission = m.ptr(u + Unit::TASK)?;
        let attack = mission != 0 && method(m, mission, 0x50)? as u32 == 15;
        let siege = m.ptr(u + Unit::SIEGE)?;
        use UnitAnimState::*;
        let (primary_anim, fallback_anim) = match slot {
            0 | 19 if attack => (Attack, Idle),
            0 if c.army && siege != 0 && m.u8(siege + 0x74)? != 0 => (Siege, Idle),
            0 | 19 => (Idle, Idle),
            9 | 10 => (Attack, Idle),
            _ => (if m.u8(u + 0x204)? != 0 { Retreat } else { Walk }, Walk),
        };
        result.push(PublishedUnitSlot {
            slot: slot as u8,
            entity_desc,
            owner: Tag(m.u64(u + Unit::OWNER)?),
            pos,
            facing,
            primary_anim,
            fallback_anim,
            strengths: stack.strengths,
        });
        let group = stack.group(c);
        if let Some(icon) = map_icons::unit(src, p, u, result.last().unwrap(), group)? {
            icons.items.push(icon);
        }
    }
    Ok(result)
}
fn moving(m: &Memory, place: usize) -> Result<bool> {
    Ok(m.ptr(place + 16)?.saturating_sub(m.ptr(place + 8)?) >= 20)
}

#[test]
fn mixed_fleet_keeps_foreign_ships_out_of_the_player_label() {
    let mut stack = Stack::default();
    stack.add(Candidate { unit: 1, ..Default::default() }, 13000);
    stack.add(Candidate { unit: 2, priority: 2, own: true, ..Default::default() }, 1000);
    assert_eq!(stack.group(stack.winner.unwrap()).strength, 1000);
    assert_eq!(stack.strengths, [13000, 0, 1000, 0]);
}

#[test]
fn representatives_compare_priority_then_ownership_and_a_farther_mover_can_win() {
    let mut stacks: [Stack; 21] = Default::default();
    for (i, stack) in stacks.iter_mut().enumerate() {
        let candidate = |unit, priority, own, moving, progress| Candidate { unit: unit + i * 10, priority, own, moving, progress, army: true };
        stack.add(candidate(1, 0, false, false, 1.), 50);
        stack.add(candidate(2, 2, false, false, 1.), 40);
        stack.add(candidate(3, 2, false, false, 2.), 30);
        assert_eq!(stack.winner.unwrap().unit, 2 + i * 10);
        stack.add(candidate(4, 2, true, false, 1.), 20);
        assert_eq!(stack.winner.unwrap().unit, 4 + i * 10);
        stack.add(candidate(5, 1, false, true, 2.), 10);
        assert_eq!(stack.winner.unwrap().unit, 5 + i * 10);
        assert_eq!(stack.strengths, [50, 10, 90, 0]);
    }
}
#[test]
fn fog_keeps_combat_own_units_and_units_emerging_into_view() {
    use eu4_harmony_core_native::test_image::{Image, Object};
    use game::{player::Player, CountryTable, NativeWorld};
    let image = Image::new();
    let world = Object::new(0x7500).u8(0x7484, 1);
    let ctx = game::World {
        world: NativeWorld::from_addr(world.at()).unwrap(),
        countries: CountryTable::from_addr(world.at()).unwrap(),
        date: 0,
        player: Player::Observes { own: Tag(0), in_view: None },
    };
    let provinces = Object::new(Province::SIZE * 2);
    let src = Source { m: image.memory(), ctx: &ctx, map: 0, data: 0, viewer: Tag(1 << 32), provinces: provinces.at(), count: 2, western: 0 };
    let mode = |owner, battle| {
        let unit = Object::new(0x200).u64(Unit::OWNER, owner).u64(Unit::BATTLE, battle).points_to(0x1a8, Object::new(0x70).vector(0x58, &[1]));
        let p = Object::new(Province::SIZE).list(Province::UNITS, vec![(unit, false)]);
        visibility(&src, p.at(), false).unwrap()
    };
    assert_eq!(mode(1 << 32, 1), 1);
    assert_eq!(mode(1 << 32, 0), 2);
    assert_eq!(mode(2 << 32, 0), 3);
    provinces.set(Province::SIZE + 0x958, &[2, 32]);
    assert_eq!(mode(2 << 32, 0), 0);
}
