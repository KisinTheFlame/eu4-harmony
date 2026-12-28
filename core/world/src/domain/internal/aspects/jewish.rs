//! Category buttons address the church's original vector, including gaps.
//! Publish their display order separately from the index used to replace one.
use super::*;
use crate::commands::{self, Block, COUNTRY_KEY as COUNTRY};
use crate::domain::internal::tooltip::trim;

const CHURCH_TYPE: usize = 0x116;
const JEWISH: u8 = 4;
const CHURCH_ENABLED: GameFunction<1> = GameFunction::at(0xa7e6b0);
const CATEGORY: usize = 0x35c;
const REPLACE: u8 = 2;
const MAY_REPLACE: GameFunction<2> = GameFunction::at(0x7f8ba0);
const LABELS: [&str; 3] = ["ND_ADMINISTRATIVE", "ND_DIPLOMATIC", "ND_MILITARY"];

const FESTIVAL: usize = 0x790;
const KEY: usize = 0x10;
const EXTRA_CONDITIONS: usize = 0xb0;
const COST: usize = 0x198;
const ALLOWED: GameFunction<2> = GameFunction::at(0x47c1e0);
const EFFECT: GameFunction<3> = GameFunction::at(0xa80650);
const CONDITIONS: GameFunction<3> = GameFunction::at(0xa806a0);
const CELEBRATE: u32 = 0x3c37;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xfeb0e3, "80 b8 16 01 00 00 04", "Church with categorized aspects").uses(&[CHURCH_TYPE, JEWISH as usize]),
        Point::keep(CHURCH_ENABLED, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Church power enabled by the religion and its DLC"),
        Point::keep(0xa7e7db, "3c 04 75 33 80 3d 66 17 8c 01 00", "Origins gate for categorized aspects").uses(&[JEWISH as usize]),
        Point::keep(0xff8a98, "44 39 a7 5c 03 00 00", "Church aspect category").uses(&[CATEGORY]),
        Point::keep(0xfdd385, "3c 02", "Church aspect replacement operation").uses(&[REPLACE as usize]),
        Point::keep(MAY_REPLACE, "48 89 5c 24 08 48 89 74 24 10 4c 89 44 24 18 55", "May replace a church aspect"),
        Point::keep(0xff65e2, "4c 8b b0 90 07 00 00", "Religion's festival").uses(&[FESTIVAL]),
        Point::keep(0x9ae3e, "48 8d 51 10", "Festival localisation key").uses(&[KEY]),
        Point::keep(0xfeb2b7, "8b b3 98 01 00 00", "Festival cost in church power").uses(&[COST]),
        Point::keep(ALLOWED, "48 83 c1 38 e9 17 c0 71 00", "Festival availability"),
        Point::keep(EFFECT, "40 53 48 83 ec 60 48 8b da 48 c7 44 24 58 0f 00", "Festival effects"),
        Point::keep(CONDITIONS, "48 8b c4 48 89 58 08 48 89 50 10 57 48 81 ec 80", "Festival condition lines"),
        Point::keep(0xff6755, "49 8b be b8 00 00 00 49 63 86 c4 00 00 00", "Additional conditions on the festival click")
            .uses(&[EXTRA_CONDITIONS + containers::ARRAY_DATA, EXTRA_CONDITIONS + containers::ARRAY_COUNT]),
        Point::keep(0xff677a, "ff 50 30", "Evaluate an additional festival condition").uses(&[EVALUATE]),
        Point::keep(0xff67e8, "c7 40 44 37 3c 00 00", "Celebrate a festival").uses(&[CELEBRATE as usize]),
    ]
}

pub(super) fn uses_categories(m: &Memory, faith: Faith) -> GResult<bool> {
    Ok(m.u8(faith.addr() + CHURCH_TYPE)? == JEWISH)
}

pub(super) fn enabled(m: &Memory, faith: Faith) -> GResult<bool> {
    Ok(CHURCH_ENABLED.call(m, [faith.addr()])? as u8 != 0)
}

pub(super) fn category(m: &Memory, aspect: ChurchAspect) -> GResult<Option<usize>> {
    let index = m.i32(aspect.addr() + CATEGORY)? as usize;
    Ok((index < LABELS.len()).then_some(index))
}

pub(super) fn may_replace(m: &Memory, church: usize, aspect: ChurchAspect) -> GResult<bool> {
    Ok(MAY_REPLACE.call(m, [church, aspect.addr()])? as u8 != 0)
}

#[derive(Clone, Copy)]
struct Occupant {
    index: usize,
    aspect: ChurchAspect,
}

pub(super) struct Categories([Option<Occupant>; LABELS.len()]);

impl Categories {
    pub(super) fn read(m: &Memory, active: &[usize]) -> GResult<Self> {
        let mut slots = [None; LABELS.len()];
        for (index, &at) in active.iter().enumerate() {
            let Some(aspect) = ChurchAspect::from_addr(at) else { continue };
            if m.call(m.vslot(at, VALID)?, &[at])? as u8 != 0 {
                if let Some(category) = category(m, aspect)? {
                    slots[category] = Some(Occupant { index, aspect });
                }
            }
        }
        Ok(Self(slots))
    }

    pub(super) fn operation(&self, m: &Memory, category: usize) -> GResult<Operation> {
        let replace = match self.0[category] {
            Some(slot) => Some(Replacement { index: slot.index, previous: slot.aspect.key().key(m)? }),
            None => None,
        };
        Ok(Operation::Category { category, replace })
    }

    pub(super) fn slots(&self, m: &Memory, church: usize, actor: Tag, terms: &Terms) -> GResult<Box<[Slot]>> {
        let mut slots = Vec::with_capacity(LABELS.len());
        for (entry, label) in self.0.iter().zip(LABELS) {
            let category = localized(m, label)?;
            let filter = economy::localized(
                m,
                c"SHOW_FILTERED_ASPECTS",
                [(c"ASPECTS_LONG", Value::Text(terms.long.as_bytes())), (c"ADMDIPMIL", Value::Text(category.as_bytes()))],
            )?;
            let Some(Occupant { aspect, .. }) = *entry else {
                slots.push(Slot {
                    empty: true,
                    available: true,
                    texture: text(b"GFX_jewish_aspects_icon".to_vec())?,
                    choice: Choice { title: filter, ..Choice::default() },
                    remove: None,
                });
                continue;
            };
            let mut lines = written(m, DESCRIPTION, aspect.addr())?.into_bytes();
            lines.push(b'\n');
            lines.extend(game_string::written(m, |out| ASPECT_EFFECT.call(m, [aspect.addr(), out, actor.0 as usize, RouteOptions::NO_TAG as usize]))?.1);
            lines.push(b'\n');
            lines.extend(filter.as_bytes());
            slots.push(Slot {
                empty: false,
                available: d::MAY_CHANGE_ASPECTS.call(m, [church, 0])? as u8 != 0,
                texture: texture(m, aspect)?,
                choice: Choice::new(trim(m, &aspect.name().read(m)?)?, trim(m, &lines)?, None)?,
                remove: None,
            });
        }
        Ok(slots.into())
    }
}

pub(super) fn festival(m: &Memory, church: usize, actor: Tag, faith: Faith, terms: &Terms) -> GResult<Choice> {
    let at = m.ptr(faith.addr() + FESTIVAL)?;
    if at == 0 {
        return Ok(Choice::default());
    }
    let key = game_string::key(m, at + KEY)?;
    let cost = m.i32(at + COST)?;
    let enough = m.i32(church + d::CHURCH_POWER)? >= cost;
    let (_from, mut scope) = Scope::with_country_from(m, actor, actor)?;
    let allowed = ALLOWED.call(m, [at, scope.address()])? as u8 != 0;
    let mut title = b"\xa7Y".to_vec();
    title.extend(localized(m, &key)?.as_bytes());
    title.extend(b"\xa7W\n");
    let cost_line = |label| economy::localized(m, label, [(c"COST", Value::Fixed(cost))]);
    if cost > 0 {
        title.extend(cost_line(c"CHURCH_POWER_COST")?.as_bytes());
    }
    title.extend(game_string::written(m, |out| EFFECT.call(m, [at, out, scope.address()]))?.1);
    let mut detail = game_string::written(m, |out| CONDITIONS.call(m, [at, out, scope.address()]))?.1;
    if !allowed {
        detail.push(b'\n');
        detail.extend(localized(m, "PAPAL_NOT_ALLOW")?.as_bytes());
    }
    if !enough {
        detail.push(b'\n');
        detail.extend(cost_line(c"CHURCH_POWER_NOT_ENOUGH")?.as_bytes());
    }
    let command = (allowed && enough).then(|| Command::Aspect(Box::new(Change { religion: terms.religion.clone(), key, operation: Operation::Celebrate })));
    Ok(Choice { title: trim(m, &title)?, detail: trim(m, &detail)?, command, confirm: None })
}

fn celebrate(m: &Memory, change: &Change, church: usize, actor: Tag, faith: Faith) -> GResult<Option<String>> {
    let at = m.ptr(faith.addr() + FESTIVAL)?;
    if at == 0 || game_string::key(m, at + KEY)? != change.key || m.i32(church + d::CHURCH_POWER)? < m.i32(at + COST)? {
        return Ok(None);
    }
    let (_from, mut scope) = Scope::with_country_from(m, actor, actor)?;
    if ALLOWED.call(m, [at, scope.address()])? as u8 == 0 {
        return Ok(None);
    }
    // The button tests only the first block. The click tests both, before
    // posting a country-only order (writer 0x2a4d40, reader 0x2a4e10).
    for trigger in containers::array(m, at + EXTRA_CONDITIONS, containers::MOST)? {
        if m.call(m.vslot(trigger, EVALUATE)?, &[trigger, scope.address()])? as u8 == 0 {
            return Ok(None);
        }
    }
    let Some(kind) = commands::type_name(m, CELEBRATE) else { return Ok(None) };
    let Some(country) = commands::type_name(m, COUNTRY) else { return Ok(None) };
    Ok(Some(commands::write(&kind, Block::new().tag(&country, actor.letters()))))
}

pub(super) fn checked_order(m: &Memory, change: &Change, church: usize, actor: Tag, faith: Faith) -> GResult<Option<String>> {
    if change.operation == Operation::Celebrate {
        return celebrate(m, change, church, actor, faith);
    }
    let Operation::Category { category: wanted, replace } = &change.operation else { return Ok(None) };
    let active = containers::pointers(m, church + d::CHURCH_SLOTS, containers::MOST)?;
    if Categories::read(m, &active)?.operation(m, *wanted)? != change.operation {
        return Ok(None);
    }
    for at in containers::pointers(m, faith.addr() + d::RELIGION_ASPECTS, containers::MOST)? {
        let Some(aspect) = ChurchAspect::from_addr(at) else { continue };
        if active.contains(&at) || category(m, aspect)? != Some(*wanted) || aspect.key().key(m)? != change.key {
            continue;
        }
        if !offered(m, aspect, Scope::new(m, actor, 0)?.as_mut())? {
            return Ok(None);
        }
        if let Some(slot) = replace {
            if d::MAY_CHANGE_ASPECTS.call(m, [church, 0])? as u8 == 0 || !may_replace(m, church, aspect)? {
                return Ok(None);
            }
            let fields = Block::new().word("index", slot.index).quoted("aspect", &change.key).tag("country", actor.letters()).word("operation", REPLACE);
            return Ok(Some(commands::write("change_church_aspect", fields)));
        }
        if d::MAY_ADD_ASPECT.call(m, [church, at, 0])? as u8 != 0 {
            return Ok(Some(d::aspect_text(actor, &change.key, d::ADD)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{conditions, Country};
    use eu4_harmony_core_native::test_image::{Image, Object};

    const ACTOR: Tag = Tag(0x0100_0001_0041_5246);

    extern "C" fn yes(_: usize) -> usize {
        1
    }

    extern "C" fn no(_: usize) -> usize {
        0
    }

    fn image() -> Image {
        let image = Image::new();
        tooltip::install_test_trim(&image);
        image
            .function(CHURCH_ENABLED.rva(), yes as *const ())
            .function(conditions::SCOPE.rva(), yes as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), yes as *const ())
            .function(game_string::VALUE_NEW.rva(), yes as *const ())
            .function(game_string::VALUE_DESTROY.rva(), yes as *const ());
        image
    }

    fn valid(size: usize) -> Object {
        Object::new(size).points_to(0, Object::new(VALID + 8).u64(VALID, yes as *const () as u64))
    }

    fn owner(faith: &Object, church: &Object) -> Object {
        Object::new(0x1000).u64(Country::STATE_RELIGION, faith.at() as u64).u64(Country::CHURCH, church.at() as u64)
    }

    #[test]
    fn category_slots_keep_the_empty_filter_and_the_occupied_description_and_effect() {
        extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, args: usize, _: usize) -> usize {
            let key = unsafe { std::ffi::CStr::from_ptr(key) }.to_bytes();
            let value: &[u8] = match key {
                b"ND_ADMINISTRATIVE" => b"A",
                b"ND_DIPLOMATIC" => b"D",
                b"ND_MILITARY" => b"M\n",
                b"SHOW_FILTERED_ASPECTS" => unsafe { game_string::text((args + game_string::VALUE + game_string::VALUE_TEXT) as *const u8) },
                _ => b"?",
            };
            unsafe { game_string::set_inline(out as *mut u8, value) };
            out
        }
        extern "C" fn description(_: usize, out: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"Description") };
            out
        }
        extern "C" fn effect(_: usize, out: usize, actor: usize, from: usize) -> usize {
            if actor == ACTOR.0 as usize && from == RouteOptions::NO_TAG as usize {
                unsafe { game_string::set_inline(out as *mut u8, b"Effect") };
            }
            out
        }
        let image = image();
        let m = image.memory();
        image
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(DESCRIPTION.rva(), description as *const ())
            .function(TEXTURE.rva(), description as *const ())
            .function(ASPECT_EFFECT.rva(), effect as *const ())
            .function(d::MAY_CHANGE_ASPECTS.rva(), no as *const ());
        let aspect = valid(0x360).string(ChurchAspect::NAME, " Name\n").i32(CATEGORY, 2);
        let church = valid(0x40);
        let terms = Terms { religion: text(b"custom".to_vec()).unwrap(), long: text(b"Long".to_vec()).unwrap(), short: GameText::default() };
        let slots = Categories::read(m, &[aspect.at()]).unwrap().slots(m, church.at(), ACTOR, &terms).unwrap();
        assert_eq!(slots.len(), 3);
        assert!(slots[0].empty && slots[0].available);
        assert_eq!(slots[0].texture.as_bytes(), b"GFX_jewish_aspects_icon");
        assert_eq!(slots[0].choice.title.as_bytes(), b"A");
        assert_eq!(slots[1].choice.title.as_bytes(), b"D");
        assert!(!slots[2].empty && !slots[2].available);
        assert_eq!(slots[2].choice.title.as_bytes(), b"Name");
        assert_eq!(slots[2].choice.detail.as_bytes(), b"Description\nEffect\nM");
    }

    #[test]
    fn confirmation_retains_the_vector_index_and_rechecks_the_occupant_category_and_dlc() {
        let image = image();
        let m = image.memory();
        image
            .function(MAY_REPLACE.rva(), yes as *const ())
            .function(d::MAY_CHANGE_ASPECTS.rva(), yes as *const ())
            .function(d::MAY_ADD_ASPECT.rva(), no as *const ());
        let previous = valid(0x360).string(ChurchAspect::KEY, "old").i32(CATEGORY, 0);
        let candidate = valid(0x360).string(ChurchAspect::KEY, "new").i32(CATEGORY, 0);
        let church = valid(0x40).vector(d::CHURCH_SLOTS, &[0, 0, previous.at() as u64]);
        let faith = Object::new(0x800).string(Faith::KEY, "custom").u8(CHURCH_TYPE, JEWISH).vector(d::RELIGION_ASPECTS, &[candidate.at() as u64]);
        let owner = owner(&faith, &church);
        let country = Country::from_addr(owner.at()).unwrap();
        let slots = Categories::read(m, &[0, 0, previous.at()]).unwrap();
        let mut change = Change { religion: text(b"custom".to_vec()).unwrap(), key: "new".into(), operation: slots.operation(m, 0).unwrap() };
        let order = |change: &Change| change.checked_order(m, country, ACTOR).unwrap();
        assert_eq!(order(&change).as_deref(), Some(r#"change_church_aspect={ index=2 aspect="new" country="FRA" operation=2 }"#));
        assert_eq!(change.bytes(), 6 + 3 + 3);
        previous.set(ChurchAspect::KEY, b"alt");
        assert!(order(&change).is_none());
        previous.set(ChurchAspect::KEY, b"old");
        image.function(MAY_REPLACE.rva(), no as *const ());
        assert!(order(&change).is_none());
        image.function(MAY_REPLACE.rva(), yes as *const ());
        candidate.set(CATEGORY, &1i32.to_le_bytes());
        assert!(order(&change).is_none());
        change.operation = slots.operation(m, 1).unwrap();
        assert!(order(&change).is_none());
        image.function(d::MAY_ADD_ASPECT.rva(), yes as *const ());
        assert_eq!(order(&change), Some(d::aspect_text(ACTOR, "new", d::ADD)));
        image.function(CHURCH_ENABLED.rva(), no as *const ());
        assert!(order(&change).is_none());
    }

    #[test]
    fn festival_explains_both_failures_and_rechecks_the_click_conditions_and_power() {
        extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            let value: &[u8] = match unsafe { std::ffi::CStr::from_ptr(key) }.to_bytes() {
                b"festival_key" => b"Name",
                b"CHURCH_POWER_COST" => b"Cost",
                b"PAPAL_NOT_ALLOW" => b"Denied",
                b"CHURCH_POWER_NOT_ENOUGH" => b"Too low\n",
                _ => b"?",
            };
            unsafe { game_string::set_inline(out as *mut u8, value) };
            out
        }
        extern "C" fn lines(_: usize, out: usize, _: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"Lines") };
            out
        }
        let image = image();
        let m = image.memory();
        let names = Object::new((CELEBRATE as usize + 1) * game_string::OBJECT)
            .string(CELEBRATE as usize * game_string::OBJECT, "celebrate")
            .string(COUNTRY as usize * game_string::OBJECT, "country");
        image
            .i32(commands::TOKENS_READY, 1)
            .i32(commands::TOKENS_LAST, CELEBRATE as i32)
            .u64(commands::TOKEN_NAMES, names.at() as u64)
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(ALLOWED.rva(), no as *const ())
            .function(EFFECT.rva(), lines as *const ())
            .function(CONDITIONS.rva(), lines as *const ());
        let extra = Object::new(EVALUATE + 8).u64(EVALUATE, no as *const () as u64);
        let event = Object::new(COST + 4)
            .string(KEY, "festival_key")
            .i32(COST, 5000)
            .i32(EXTRA_CONDITIONS + containers::ARRAY_COUNT, 1)
            .points_to(EXTRA_CONDITIONS + containers::ARRAY_DATA, Object::new(8).points_to(0, Object::new(8).u64(0, extra.at() as u64)));
        let faith = Object::new(0x800).string(Faith::KEY, "custom").u8(CHURCH_TYPE, JEWISH).u64(FESTIVAL, event.at() as u64);
        let church = valid(0x40).i32(d::CHURCH_POWER, 4999);
        let owner = owner(&faith, &church);
        let country = Country::from_addr(owner.at()).unwrap();
        let terms = Terms { religion: text(b"custom".to_vec()).unwrap(), long: GameText::default(), short: GameText::default() };
        let capture = || festival(m, church.at(), ACTOR, Faith::from_addr(faith.at()).unwrap(), &terms).unwrap();
        let choice = capture();
        assert_eq!(choice.title.as_bytes(), b"\xa7YName\xa7W\nCostLines");
        assert_eq!(choice.detail.as_bytes(), b"Lines\nDenied\nToo low");
        assert!(choice.command.is_none());
        image.function(ALLOWED.rva(), yes as *const ());
        assert!(capture().command.is_none());
        church.set(d::CHURCH_POWER, &5000i32.to_le_bytes());
        let Some(Command::Aspect(change)) = capture().command else { panic!("expected a festival order") };
        let order = || change.checked_order(m, country, ACTOR).unwrap();
        assert!(order().is_none());
        extra.set(EVALUATE, &(yes as *const () as u64).to_le_bytes());
        assert_eq!(order().as_deref(), Some(r#"celebrate={ country="FRA" }"#));
        church.set(d::CHURCH_POWER, &4999i32.to_le_bytes());
        assert!(order().is_none());
        faith.set(FESTIVAL, &0u64.to_le_bytes());
        assert_eq!(capture(), Choice::default());
    }
}
