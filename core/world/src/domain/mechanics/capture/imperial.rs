use super::*;
use eu4_harmony_core_native::objects::{campaign::functions::PERSON_FULL_NAME, world::scope};
use std::mem::offset_of;

const JOIN: GameFunction<3> = GameFunction::at(0x709610);
const LEAVE: GameFunction<2> = GameFunction::at(0x7f1690);
const LEAVE_EFFECTS: GameFunction<3> = GameFunction::at(0x7f1f20);
const CAN_ADD_ANY: GameFunction<0> = GameFunction::at(0x11620f0);
const ADD_ALL: GameFunction<3> = GameFunction::at(0x709ec0);
const FREE_PROVINCES: GameFunction<1> = GameFunction::at(0x1414d0);
const PROVINCE_ARRAY_TABLE: usize = 0x1c3df08;
const INLINE_PROVINCES: usize = 32;
const DISMANTLE: GameFunction<2> = GameFunction::at(0x377cb0);
const PRESTIGE: usize = 0x233df3c;
const FORMAT_PRESTIGE: GameFunction<4> = GameFunction::at(0x1703c40);
const SCRIPT_DATABASE: GameFunction<0> = GameFunction::at(0x9446e0);
const DISMANTLING_SCRIPT: usize = 0xe38;
const SCRIPT_EFFECTS: GameFunction<3> = GameFunction::at(0x943080);
const REGENCY: usize = 0x78;
const HEIR_TITLE: usize = 0x120;
const REFORM_TIP: GameFunction<3> = GameFunction::at(0x1165230);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(JOIN, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Check joining the Holy Roman Empire"),
        Point::keep(LEAVE, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8b", "Check leaving the Holy Roman Empire"),
        Point::keep(LEAVE_EFFECTS, "44 88 44 24 18 48 89 54 24 10 55 53 56 57 41 54", "Consequences of leaving the Holy Roman Empire"),
        Point::keep(CAN_ADD_ANY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Check for provinces that can join the Holy Roman Empire"),
        Point::keep(ADD_ALL, "4c 89 44 24 18 48 89 4c 24 08 55 53 56 57 41 54", "Collect provinces that can join the Holy Roman Empire"),
        Point::keep(0x115f5f9, "48 c7 85 40 01 00 00 20 00 00 00", "Inline imperial province capacity").uses(&[INLINE_PROVINCES]),
        Point::keep(0x70a36c, "49 89 75 08 45 89 65 10", "Grow the imperial province array")
            .uses(&[offset_of!(ProvinceArray, data), offset_of!(ProvinceArray, capacity)]),
        Point::keep(
            FREE_PROVINCES,
            "40 53 48 83 ec 20 48 8b d9 c7 41 14 00 00 00 00 48 8d 05 21 ca af 01 48 89 01 48 8b 49 08 48 8d 43 18 48 3b c8",
            "Release imperial province array",
        )
        .uses(&[PROVINCE_ARRAY_TABLE, offset_of!(ProvinceArray, count), offset_of!(ProvinceArray, inline)]),
        Point::keep(DISMANTLE, "48 89 5c 24 10 48 89 4c 24 08 55 56 57 41 54 41", "Check dismantling the Holy Roman Empire"),
        Point::keep(0x115f7f8, "8b 05 3e e7 1d 01", "Prestige for dismantling the Holy Roman Empire").uses(&[PRESTIGE]),
        Point::keep(FORMAT_PRESTIGE, "48 89 4c 24 08 53 48 83 ec 40 48 8b d9 33 c0 48", "Format prestige in the dismantling tooltip"),
        Point::keep(SCRIPT_DATABASE, "48 83 ec 28 48 8b 05 7d 76 ae 01 48 85 c0 75 37", "Find the imperial scripts"),
        Point::keep(0x115f867, "48 8b 88 38 0e 00 00", "Script for dismantling the Holy Roman Empire").uses(&[DISMANTLING_SCRIPT]),
        Point::keep(SCRIPT_EFFECTS, "48 8b c4 48 89 58 10 48 89 70 18 48 89 78 20 55", "Describe scripted consequences of dismantling the Holy Roman Empire"),
        Point::keep(0x11600eb, "48 83 78 78 00", "Check the emperor's regency").uses(&[REGENCY]),
        Point::keep(0x11600f9, "48 81 c2 20 01 00 00", "Emperor's name during a regency").uses(&[HEIR_TITLE]),
        Point::keep(REFORM_TIP, "48 89 5c 24 10 4c 89 44 24 18 48 89 4c 24 08 55", "Imperial reform tooltip"),
        Point::keep(0x116542c, "48 3b 7e 20", "Imperial reform toggle comparison").uses(&[offset_of!(ReformEntry, toggle)]),
        Point::keep(0x11653ac, "4c 8d 46 28", "Imperial reform country scope").uses(&[offset_of!(ReformEntry, scope)]),
        Point::keep(0x116527f, "48 8b 89 f8 00 00 00", "Imperial reform definition").uses(&[offset_of!(ReformEntry, reform)]),
    ]
}

pub(super) fn controls(m: &Memory, ctx: &World, p: &mut Page, at: usize) -> GResult<()> {
    let actor = p.actor.0 as usize;
    let c = country(m, ctx, p.actor)?;
    let members = m.ptr(ctx.world.addr() + empire::world_field::MEMBERS)?;
    let index = m.i32(c.addr() + empire::MEMBER_INDEX)?;
    p.is_member = members != 0 && index >= 0 && m.u8(members + index as usize)? != 0;
    if p.is_member {
        let (allowed, reasons) = game_string::written(m, |out| LEAVE.call(m, [actor, out]))?;
        p.can_change_membership = allowed as u8 != 0;
        let tip = if p.can_change_membership {
            let effects = game_string::written(m, |out| LEAVE_EFFECTS.call(m, [actor, out, 1]))?.1;
            Tip::new(localized(m, "HRE_LEAVE")?, text(effects)?)
        } else {
            text(reasons)?.into()
        };
        p.tips.push((Field::Leave, tip));
    } else {
        let (allowed, reasons) = game_string::written(m, |out| JOIN.call(m, [at, actor, out]))?;
        p.can_change_membership = allowed as u8 != 0;
        let title = if p.can_change_membership { localized(m, "JOIN_EMPIRE")? } else { format_text(m, c"CANNOT_JOIN_EMPIRE", &[(c"REASONS", &reasons)])? };
        p.tips.push((Field::Join, title.into()));
    }
    let count = if p.is_member && CAN_ADD_ANY.call(m, [])? as u8 != 0 { province_count(m, at, actor)? } else { 0 };
    p.can_add = count > 0;
    let add = if p.can_add {
        format_text(m, c"ADD_PROVINCES_TO_HRE_TOOLTIP", &[(c"NUM", count.to_string().as_bytes())])?
    } else {
        localized(m, "NO_PROVINCES_TO_ADD")?
    };
    p.tips.push((Field::AddAll, add.into()));
    let (allowed, reasons) = game_string::written(m, |out| DISMANTLE.call(m, [c.addr(), out]))?;
    p.can_dismantle = allowed as u8 != 0;
    let title = if p.can_dismantle { localized(m, "ALLOW_TO_DISSMANTLE")? } else { text(reasons)? };
    p.tips.push((Field::Dismantle, Tip::new(title, dismantling_effects(m, actor)?)));
    if let Some(tag) = p.ruler {
        let name = emperor_name(m, country(m, ctx, tag)?)?;
        let title = format_text(m, c"CURRENT_EMPEROR", &[(c"RULERNAME", &name)])?;
        p.tips.push((Field::Ruler, title.into()));
    }
    Ok(())
}

#[repr(C)]
struct ProvinceArray {
    methods: usize,
    data: usize,
    capacity: i32,
    count: i32,
    inline: [usize; INLINE_PROVINCES],
}

// The game repeats the adjacency check as new provinces join. The output
// contains pointers and can grow beyond its inline space on the game heap.
fn province_count(m: &Memory, at: usize, actor: usize) -> GResult<i32> {
    let mut array = ProvinceArray { methods: m.at(PROVINCE_ARRAY_TABLE), data: 0, capacity: INLINE_PROVINCES as i32, count: 0, inline: [0; INLINE_PROVINCES] };
    array.data = array.inline.as_mut_ptr() as usize;
    let addr = &raw mut array as usize;
    let result = ADD_ALL.call(m, [at, actor, addr]);
    let count = array.count;
    FREE_PROVINCES.call(m, [addr])?;
    result?;
    Ok(count)
}

fn dismantling_effects(m: &Memory, actor: usize) -> GResult<GameText> {
    let mut delayed = Vec::new();
    let prestige = m.i32(m.at(PRESTIGE))?;
    if prestige != 0 {
        let value = game_string::written(m, |out| FORMAT_PRESTIGE.call(m, [out, &raw const prestige as usize, 1, 0]))?.1;
        delayed = game_string::localized_with(m, c"DISMANTLE_HRE_PRESTIGE_DESC".as_ptr() as usize, &[(c"VAL", &value)])?;
    }
    let db = SCRIPT_DATABASE.call(m, [])?;
    if db != 0 {
        let script = m.ptr(db + DISMANTLING_SCRIPT)?;
        if script != 0 {
            let effects = game_string::written(m, |out| SCRIPT_EFFECTS.call(m, [script, out, actor]))?.1;
            if !effects.is_empty() && !delayed.is_empty() && !delayed.ends_with(b"\n") {
                delayed.push(b'\n');
            }
            delayed.extend(effects);
        }
    }
    text(delayed)
}

fn emperor_name(m: &Memory, c: Country) -> GResult<Vec<u8>> {
    let Some(ruler) = c.ruler(m)? else { return Ok(Vec::new()) };
    if m.ptr(ruler.addr() + REGENCY)? != 0 {
        if let Some(heir) = c.heir(m)? {
            let name = game_string::read(m, heir.addr() + HEIR_TITLE)?;
            if !name.is_empty() {
                return Ok(name);
            }
        }
    }
    Ok(game_string::written(m, |out| GameFunction::<2>::at(PERSON_FULL_NAME).call(m, [ruler.addr(), out]))?.1)
}

#[repr(C)]
struct ReformEntry {
    reserved: [u8; 0x20],
    toggle: usize,
    scope: [u64; scope::SIZE / 8],
    reform: usize,
}

pub(super) fn reform(m: &Memory, p: &Page, item: usize, row: &mut Row) -> GResult<()> {
    // The formatter compares its second argument to the toggle and appends
    // to the aggregate in its third. Neither identity is ever dereferenced.
    const BUTTON: usize = 1;
    const TOGGLE: usize = 2;
    let mut entry = ReformEntry { reserved: [0; 0x20], toggle: TOGGLE, scope: [0; scope::SIZE / 8], reform: item };
    let addr = &raw mut entry as usize;
    let scope = addr + offset_of!(ReformEntry, scope);
    // The scope points into itself and the formatter resets its cursors.
    conditions::SCOPE.call(m, [scope, p.actor.0 as usize, 0, 0])?;
    let tip = |hit| aggregate(m, |out| REFORM_TIP.call(m, [addr, hit, out]));
    let result = tip(BUTTON).and_then(|button| {
        row.choice.tooltip = button.main;
        row.choice.delayed = button.delayed;
        row.tips.push((Field::ReformToggle, tip(TOGGLE)?));
        Ok(())
    });
    conditions::SCOPE_DESTROY.call(m, [scope])?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Image;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn additions_use_the_inline_pointer_array_and_release_it_after_counting() {
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn collect(_: usize, actor: usize, out: usize) -> usize {
            if actor != 123 {
                return 0;
            }
            // The third argument points to the caller's writable array.
            let array = unsafe { &mut *(out as *mut ProvinceArray) };
            if array.capacity == 32 && array.data == out + 0x18 && array.count == 0 {
                array.count = 3;
            }
            1
        }
        extern "C" fn release(out: usize) -> usize {
            // The game's destructor clears the count.
            let array = unsafe { &mut *(out as *mut ProvinceArray) };
            RELEASED.store(array.count as usize, Ordering::Relaxed);
            array.count = 0;
            0
        }
        let image = Image::new();
        image.function(ADD_ALL.rva(), collect as *const ()).function(FREE_PROVINCES.rva(), release as *const ());
        assert_eq!(province_count(image.memory(), 0, 123).unwrap(), 3);
        assert_eq!(RELEASED.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn reform_hits_write_separate_pairs_in_one_live_scope() {
        static LIVE: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn create(at: usize, _: usize, _: usize, _: usize) -> usize {
            LIVE.store(at, Ordering::Relaxed);
            at
        }
        extern "C" fn describe(at: usize, hit: usize, out: usize) -> usize {
            if LIVE.load(Ordering::Relaxed) != at + 0x28 || out < 3 {
                return 0;
            }
            // The aggregate starts with two inline strings.
            unsafe {
                let selected = hit == (*(at as *const ReformEntry)).toggle;
                game_string::set_inline(out as *mut u8, if selected { b"vote" } else { b"reform" });
                game_string::set_inline((out + game_string::OBJECT) as *mut u8, if selected { b"support" } else { b"effects" });
            }
            1
        }
        extern "C" fn destroy(at: usize) -> usize {
            let _ = LIVE.compare_exchange(at, 0, Ordering::Relaxed, Ordering::Relaxed);
            0
        }
        let image = Image::new();
        image
            .function(conditions::SCOPE.rva(), create as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), destroy as *const ())
            .function(REFORM_TIP.rva(), describe as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let mut row = Row::new(Group::Reforms, 1, GameText::empty());
        reform(image.memory(), &Page::new(Window::Empire, Tag(0)), 1234, &mut row).unwrap();
        assert_eq!(LIVE.load(Ordering::Relaxed), 0);
        assert_eq!(row.choice.tooltip.as_bytes(), b"reform");
        assert_eq!(row.choice.delayed.as_bytes(), b"effects");
        assert_eq!(row.tips, [(Field::ReformToggle, Tip::new(text("vote").unwrap(), text("support").unwrap()))]);
    }
}
