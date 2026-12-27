//! Totemist ancestors. Only the simulation resolves monarchs and personalities.
use super::*;
use crate::{
    commands::{write, Block},
    domain::{dialogs::hover::topbar::describe, CheckedCall},
    economy::{
        localized as fill,
        Value::{Integer, Text},
    },
    Country,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::classes::POINTER_ARRAY as ARRAY_CLASS, Person, Religion as Faith, RouteOptions},
    points::GameFunction,
};
use std::mem::size_of_val;

const HAS_ANCESTORS: GameFunction<1> = GameFunction::at(0xa80020);
const CHOSEN: usize = 0x9ac0;
const NAME: usize = 0x20;
const PERSONALITY: usize = 0x40;
const ICON: usize = 0x158;
pub(super) const MONARCH_ID: usize = 0x10;
const TRAITS: usize = 0x80;
const DESCRIBE_SCALED: usize = 0x58;
const ARRAY_SIZE: usize = 0x18;
const SET_SIZE: usize = 0x150;
const SET_CLASS: usize = 0x1c3d730;
const COMMAND_CLASS: usize = 0x1c39728;
static POTENTIAL: CheckedCall<2> = CheckedCall::direct(0x10615f1, "e8 1a 1c 3b ff", "Former rulers eligible as ancestors");
static CAN_PICK: CheckedCall<3> = CheckedCall::direct(0x1060a77, "e8 44 23 3b ff", "Check an ancestor and describe failures");
static COST: CheckedCall<1> = CheckedCall::direct(0x1061e17, "e8 24 13 3b ff", "Diplomatic cost of an ancestor");
static COPY: CheckedCall<2> = CheckedCall::direct(0x106114a, "e8 a1 cf 18 ff", "Copy an ancestor's personality modifiers");
static EMPTY: CheckedCall<1> = CheckedCall::direct(0x1061172, "e8 a9 d8 0b ff", "Empty modifiers for a ruler without a personality");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(HAS_ANCESTORS, "80 b9 d0 07 00 00 00 75 03 32 c0 c3 48 8d 0d ed 4a 55 01", "Religion and DLC permit choosing ancestors"),
        Point::keep(0x1062490, "49 8b 85 c8 9a 00 00", "Country's chosen ancestors").uses(&[CHOSEN + containers::ARRAY_DATA]),
        Point::keep(0x106243b, "4d 63 bd d4 9a 00 00", "Number of chosen ancestors").uses(&[CHOSEN + containers::ARRAY_COUNT]),
        Point::keep(0x10610df, "48 83 c2 20 48 83 7a 18 10", "Chosen ancestor's name").uses(&[NAME]),
        Point::keep(0x1061129, "48 8b 58 40 b9 50 01 00 00", "Ancestor personality and modifier set size").uses(&[PERSONALITY, SET_SIZE]),
        Point::keep(0x106101b, "48 81 c2 58 01 00 00 4c 8b 42 10", "Ancestor personality icon").uses(&[ICON]),
        Point::keep(0x106264d, "48 83 c0 10", "Monarch identity in the ancestor command").uses(&[MONARCH_ID]),
        Point::keep(0x1061d77, "48 8d 56 28", "Former ruler's given name").uses(&[Person::GIVEN_NAME]),
        Point::keep(0x1060d94, "48 8b b8 80 00 00 00 48 8b 88 88 00 00 00", "Former ruler's personalities").uses(&[TRAITS, TRAITS + 8]),
        Point::keep(0x1060dca, "4c 8b 52 58 c7 84 24 c0 00 00 00 e8 03 00 00", "Potential ancestor effects at full scale").uses(&[DESCRIBE_SCALED, 1000]),
        Point::keep(0x1060deb, "48 c7 44 24 28 2d 2d 2d 00", "Ancestor effects without a country").uses(&[RouteOptions::NO_TAG as usize]),
        POTENTIAL.point(),
        CAN_PICK.point(),
        COST.point(),
        Point::keep(0x41323d, "48 8d 05 04 51 82 01 48 89 02 48 89 4a 08 48 89 4a 10", "Potential ancestor array").uses(&[ARRAY_CLASS, containers::ARRAY_DATA]),
        Point::keep(0x41334f, "8b 46 14 8d 68 01", "Potential ancestor count").uses(&[containers::ARRAY_COUNT]),
        Point::keep(0x979ac, "ba 18 00 00 00", "Potential ancestor array size").uses(&[ARRAY_SIZE]),
        Point::method(ARRAY_CLASS, 0, 0x97970, "Release the potential ancestor array"),
        COPY.point(),
        EMPTY.point(),
        Point::keep(0x1ee117, "48 8d 05 12 f6 a4 01", "Copied personality modifier set").uses(&[SET_CLASS]),
        Point::keep(0x11ea62, "48 8d 05 c7 ec b1 01", "Default personality modifier set").uses(&[SET_CLASS]),
        Point::method(SET_CLASS, 0, 0x11e950, "Release the ancestor's modifier set"),
        Point::method(SET_CLASS, 0x50, 0x8e7da0, "Describe the ancestor's modifier set"),
        Point::keep(0x10626ac, "48 8d 05 75 70 bd 00 48 89 01", "Select ancestor command").uses(&[COMMAND_CLASS]),
        Point::keep(0x1062690, "c7 41 44 99 3b 00 00", "Select ancestor command token").uses(&[0x3b99]),
        Point::method(COMMAND_CLASS, 0x10, 0xc3180, "Write ancestor command members"),
        Point::method(COMMAND_CLASS, 0x20, 0xc3130, "Read ancestor command members"),
        Point::keep(0xc3130, "48 83 ec 48 41 81 f8 a9 2a 00 00", "Ancestor command members token").uses(&[0x2aa9]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ancestors {
    pub chosen: Box<[Ancestor]>,
    pub add_tip: Tip,
    pub candidates: Box<[Candidate]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ancestor {
    pub sprite: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub id: u64,
    pub name: GameText,
    pub effect: GameText,
    pub tip: Tip,
    pub pick: Choice,
}

impl Ancestors {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.add_tip.bytes()
            + size_of_val(&*self.chosen)
            + self.chosen.iter().map(|a| a.sprite.byte_len() + a.tip.bytes()).sum::<usize>()
            + size_of_val(&*self.candidates)
            + self.candidates.iter().map(|c| c.name.byte_len() + c.effect.byte_len() + c.tip.bytes() + c.pick.bytes()).sum::<usize>()
    }
}

// The native list handles regencies, exclusions, duplicate rulers and traits,
// and the Rights of Man rule for missing traits. It also refreshes cached
// monarch pointers on ancestors, so even this read belongs to the simulation.
fn potential(m: &Memory, country: Country) -> GResult<Vec<Person>> {
    let mut array = [0usize; ARRAY_SIZE / 8];
    let at = array.as_mut_ptr() as usize;
    let result = POTENTIAL.target().call(m, [country.addr(), at]).and_then(|_| containers::array(m, at, containers::MOST));
    // The builder installs the vtable before growing the array. A guarded
    // failure while walking the history can leave allocated storage here.
    if array[0] != 0 {
        m.call(m.vslot(at, 0)?, &[at, 0])?;
    }
    Ok(result?.into_iter().filter_map(Person::from_addr).collect())
}

fn chosen(m: &Memory, ancestor: usize) -> GResult<Ancestor> {
    let name = text(game_string::read(m, ancestor + NAME)?)?;
    let personality = m.ptr(ancestor + PERSONALITY)?;
    let mut set = [0usize; SET_SIZE / 8];
    let at = set.as_mut_ptr() as usize;
    let sprite = if personality == 0 {
        EMPTY.target().call(m, [at])?;
        GameText::empty()
    } else {
        let sprite = text([b"GFX_".as_slice(), &game_string::read(m, personality + ICON)?].concat())?;
        COPY.target().call(m, [at, personality])?;
        sprite
    };
    let lines = describe(m, at, Tag(RouteOptions::NO_TAG));
    m.call(m.vslot(at, 0)?, &[at, 0])?;
    Ok(Ancestor { sprite, tip: Tip::new(name, text(lines?)?) })
}

fn effect(m: &Memory, person: Person) -> GResult<Option<GameText>> {
    let traits = person.addr() + TRAITS;
    let start = m.ptr(traits)?;
    if containers::span(start, m.ptr(traits + 8)?, 8, containers::MOST)? == 0 {
        return Ok(None);
    }
    let first = m.ptr(start)?;
    let describe = m.vslot(first, DESCRIBE_SCALED)?;
    let scale = 1000i32;
    let (_, lines) = game_string::written(m, |out| m.call(describe, &[first, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0, &raw const scale as usize]))?;
    Ok(Some(text(lines)?))
}

fn candidate(m: &Memory, country: Country, person: Person, slot: usize, cost: i32) -> GResult<Candidate> {
    let id = m.u64(person.addr() + MONARCH_ID)?;
    let monarch = person.given_name().read(m)?;
    let name = text([b"\xa7Y".as_slice(), &monarch, b"\xa7!"].concat())?;
    let effect = effect(m, person)?;
    let (allowed, reason) = game_string::written(m, |out| CAN_PICK.target().call(m, [country.addr(), person.addr(), out]))?;
    let (tip, pick) = if allowed as u8 == 0 {
        (text(reason)?, Choice::default())
    } else {
        // The row's tooltip at 0x1060aff uses WHO. The confirmation uses MONARCH.
        let tip = fill(m, c"CLICK_TO_PICK_ANCESTOR", [(c"WHO", Text(&monarch)), (c"MONARCH", Text(&monarch))])?;
        let fallback;
        let lines = match &effect {
            Some(lines) => lines,
            None => {
                fallback = localized(m, "CELESTIAL_EMPIRE_NO_DIPLOMATIC_ACTIONS")?;
                &fallback
            }
        };
        let title = localized(m, "CONFIRM_PICK_ANCESTOR")?;
        let detail = fill(m, c"CONFIRM_PICK_ANCESTOR_DESC", [(c"MONARCH", Text(&monarch)), (c"EFFECT", Text(lines.as_bytes())), (c"COST", Integer(cost))])?;
        let command = Some(Command::PickAncestor(Pick { id, slot, cost }));
        (tip, Choice { title, detail, command })
    };
    Ok(Candidate { id, name, effect: effect.unwrap_or_default(), tip: tip.into(), pick })
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Option<Box<Ancestors>>> {
    if HAS_ANCESTORS.call(m, [faith.addr()])? as u8 == 0 {
        return Ok(None);
    }
    let country = ctx.country;
    let chosen = containers::array(m, country.addr() + CHOSEN, containers::MOST)?.into_iter().map(|a| chosen(m, a)).collect::<GResult<Box<[_]>>>()?;
    let people = potential(m, country)?;
    let mut candidates = Vec::with_capacity(people.len());
    let add_tip = if people.is_empty() {
        Tip::from(localized(m, "NO_POTENTIAL_ANCESTOR")?)
    } else {
        let cost = COST.target().call(m, [country.addr()])? as i32;
        for person in people {
            candidates.push(candidate(m, country, person, chosen.len(), cost)?);
        }
        Tip::new(localized(m, "PICK_ANCESTOR")?, localized(m, "PICK_ANCESTOR_DESC")?)
    };
    Ok(Some(Box::new(Ancestors { chosen, add_tip, candidates: candidates.into_boxed_slice() })))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    id: u64,
    slot: usize,
    cost: i32,
}

impl Pick {
    fn checked_order(&self, m: &Memory, country: Country, actor: Tag) -> GResult<Option<String>> {
        let Some(faith) = country.state_religion(m)? else { return Ok(None) };
        if HAS_ANCESTORS.call(m, [faith.addr()])? as u8 == 0
            || m.i32(country.addr() + CHOSEN + containers::ARRAY_COUNT)? as usize != self.slot
            || COST.target().call(m, [country.addr()])? as i32 != self.cost
        {
            return Ok(None);
        }
        for person in potential(m, country)? {
            if m.u64(person.addr() + MONARCH_ID)? == self.id && CAN_PICK.target().call(m, [country.addr(), person.addr(), 0])? as u8 != 0 {
                // The writer (0xc79e0) and reader (0xc7820) both take the tag
                // before the monarch ID. The native check resolves the ID again.
                let members = Block::new().tag("dummy", actor.letters()).id("dummy", self.id);
                return Ok(Some(write("select_ancestor", Block::new().block("members", members))));
            }
        }
        Ok(None)
    }

    pub(super) fn build<'m>(&self, m: &'m Memory, world: &World, actor: Tag) -> GResult<Option<NativeCommand<'m>>> {
        let country = crate::country(m, world, actor)?;
        let Some(order) = self.checked_order(m, country, actor)? else { return Ok(None) };
        Ok(NativeCommand::from_written(m, &order).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use std::sync::atomic::{AtomicUsize, Ordering};

    extern "C" fn yes(_: usize) -> usize {
        1
    }
    extern "C" fn no(_: usize) -> usize {
        0
    }
    extern "C" fn enough(_: usize, _: usize, _: usize) -> usize {
        1
    }
    extern "C" fn short(_: usize, _: usize, out: usize) -> usize {
        if out != 0 {
            unsafe { game_string::set_inline(out as *mut u8, b"DIP") };
        }
        0
    }

    #[test]
    fn confirmation_rechecks_the_slot_cost_monarch_and_native_permission() {
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn release(_: usize, flags: usize) -> usize {
            if flags == 0 {
                RELEASED.fetch_add(1, Ordering::Relaxed);
            }
            0
        }
        extern "C" fn list(country: &[usize; 3], out: &mut [usize; 3]) -> usize {
            *out = *country;
            out.as_ptr() as usize
        }
        let image = Image::new();
        image
            .function(HAS_ANCESTORS.rva(), yes as *const ())
            .function(COST.target().rva(), yes as *const ())
            .function(POTENTIAL.target().rva(), list as *const ())
            .function(CAN_PICK.target().rva(), enough as *const ());
        let actor = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let pick = Pick { id: (123 << 32) | 47, cost: 1, slot: 2 };
        let person = Object::new(MONARCH_ID + 8).u64(MONARCH_ID, pick.id);
        let owner = Object::new(CHOSEN + ARRAY_SIZE)
            .points_to(Country::STATE_RELIGION, Object::new(8))
            .points_to(0, Object::new(8).u64(0, release as *const () as u64))
            .vector(containers::ARRAY_DATA, &[person.at() as u64])
            .i32(containers::ARRAY_COUNT, 1)
            .i32(CHOSEN + containers::ARRAY_COUNT, 2);
        let country = Country::from_addr(owner.at()).unwrap();
        let m = image.memory();
        let check = |pick: Pick| pick.checked_order(m, country, actor).unwrap();
        assert_eq!(check(pick).unwrap(), r#"select_ancestor={ members={ dummy="FRA" dummy={ id=123 type=47 } } }"#);
        assert!(check(Pick { slot: 1, ..pick }).is_none());
        assert!(check(Pick { cost: 2, ..pick }).is_none());
        assert!(check(Pick { id: pick.id + 1, ..pick }).is_none());
        image.function(CAN_PICK.target().rva(), short as *const ());
        assert!(check(pick).is_none());
        owner.set(containers::ARRAY_COUNT, &(-1i32).to_le_bytes());
        assert!(potential(m, country).is_err());
        image.function(HAS_ANCESTORS.rva(), no as *const ());
        assert!(check(pick).is_none());
        assert_eq!(RELEASED.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn candidates_have_distinct_row_confirmation_and_failure_text() {
        extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, args: usize, count: usize) -> usize {
            let value = |i| unsafe { game_string::text((args + i * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
            let label: &[u8] = match (unsafe { std::ffi::CStr::from_ptr(key) }.to_bytes(), count) {
                (b"CELESTIAL_EMPIRE_NO_DIPLOMATIC_ACTIONS", 0) => b"none",
                (b"CLICK_TO_PICK_ANCESTOR", 2) => value(0),
                (b"CONFIRM_PICK_ANCESTOR", 0) => b"confirm",
                (b"CONFIRM_PICK_ANCESTOR_DESC", 3) if value(0) == b"Louis" && unsafe { *((args + 2 * game_string::VALUE + 0x60) as *const i32) } == 13 => {
                    value(1)
                }
                _ => b"?",
            };
            unsafe { game_string::set_inline(out as *mut u8, label) };
            out
        }
        extern "C" fn describe(_: usize, out: usize, _: usize, _: usize, _: usize, tag: usize, _: usize, scale: &i32) -> usize {
            if *scale == 1000 && tag == RouteOptions::NO_TAG as usize {
                unsafe { game_string::set_inline(out as *mut u8, b"effect") };
            }
            out
        }
        let image = Image::new();
        image
            .function(CAN_PICK.target().rva(), enough as *const ())
            .function(game_string::VALUE_NEW.rva(), no as *const ())
            .function(game_string::VALUE_DESTROY.rva(), no as *const ())
            .function(game_string::DESTROY_AT.rva(), no as *const ())
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ());
        let m = image.memory();
        let owner = Object::new(8);
        let country = Country::from_addr(owner.at()).unwrap();
        let personality = Object::new(8).points_to(0, Object::new(0x60).u64(DESCRIBE_SCALED, describe as *const () as u64));
        let person = Object::new(TRAITS + 24).u64(MONARCH_ID, 101).string(Person::GIVEN_NAME, "Louis");
        let read = |p: &Object| candidate(m, country, Person::from_addr(p.at()).unwrap(), 2, 13).unwrap();
        let row = read(&person);
        assert_eq!(row.name.as_bytes(), b"\xa7YLouis\xa7!");
        assert_eq!(row.tip.main.as_bytes(), b"Louis");
        assert!(row.effect.is_empty());
        assert_eq!(row.pick.title.as_bytes(), b"confirm");
        assert_eq!(row.pick.detail.as_bytes(), b"none");
        assert_eq!(row.pick.command, Some(Command::PickAncestor(Pick { id: 101, slot: 2, cost: 13 })));
        let person = person.vector(TRAITS, &[personality.at() as u64, 0]);
        let row = read(&person);
        assert_eq!(row.effect.as_bytes(), b"effect");
        assert_eq!(row.pick.detail, row.effect);
        image.function(CAN_PICK.target().rva(), short as *const ());
        let row = read(&person);
        assert!(row.pick.command.is_none());
        assert_eq!(row.tip.main.as_bytes(), b"DIP");
        assert_eq!(row.effect.as_bytes(), b"effect");
    }

    #[test]
    fn chosen_ancestor_uses_the_stored_personality_and_releases_the_temporary_set() {
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn release(_: usize, flags: usize) -> usize {
            if flags == 0 {
                RELEASED.fetch_add(1, Ordering::Relaxed);
            }
            0
        }
        extern "C" fn copy(set: &mut usize, personality: &usize) -> usize {
            *set = *personality;
            0
        }
        extern "C" fn lines(_: usize, out: usize, _: usize, _: usize, _: usize, tag: usize, _: usize) -> usize {
            if tag == RouteOptions::NO_TAG as usize {
                unsafe { game_string::set_inline(out as *mut u8, b"modifiers") };
            }
            out
        }
        let image = Image::new();
        image.function(COPY.target().rva(), copy as *const ()).function(game_string::DESTROY_AT.rva(), no as *const ());
        let class = Object::new(0x58).u64(0, release as *const () as u64).u64(crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT, lines as *const () as u64);
        let personality = Object::new(ICON + game_string::OBJECT).u64(0, class.at() as u64).string(ICON, "custom");
        let ancestor = Object::new(PERSONALITY + 8).string(NAME, "Name").points_to(PERSONALITY, personality);
        let item = chosen(image.memory(), ancestor.at()).unwrap();
        assert_eq!(item.sprite.as_bytes(), b"GFX_custom");
        assert_eq!(item.tip.main.as_bytes(), b"Name");
        assert_eq!(item.tip.delayed.as_bytes(), b"modifiers");
        assert_eq!(RELEASED.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn publication_accounts_for_all_ancestor_text_and_row_storage() {
        let chosen = Ancestor { sprite: number(123).unwrap(), tip: Tip::new(number(1).unwrap(), number(2).unwrap()) };
        let row = Candidate {
            id: 1,
            name: number(12).unwrap(),
            effect: number(34).unwrap(),
            tip: number(56).unwrap().into(),
            pick: Choice { title: number(78).unwrap(), detail: number(90).unwrap(), command: Some(Command::PickAncestor(Pick { id: 1, slot: 1, cost: 5 })) },
        };
        let ancestors = Ancestors { chosen: Box::new([chosen]), add_tip: Tip::new(number(3).unwrap(), number(4).unwrap()), candidates: Box::new([row]) };
        assert_eq!(ancestors.bytes(), size_of::<Ancestors>() + size_of::<Ancestor>() + size_of::<Candidate>() + 17);
    }
}
