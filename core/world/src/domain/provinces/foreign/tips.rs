//! The foreign window dispatches on the hit element, highlights the owner,
//! and moves two strings into the result. Only its text producers run here.
//! Each producer below writes one string or returns a borrowed name.
use super::*;
use crate::{
    domain::{
        development::technology,
        internal::{missionaries::PROGRESS_SEPARATOR, tooltip::trim},
    },
    economy::{localized, Value},
};
use eu4_harmony_core_native::{containers, objects::Technology};
use std::ffi::CString;

const KNOWN: usize = 8;
const STANCE_KEY: usize = 8;
const GROUP_NAME: usize = 8;
const CATEGORY_NAME: usize = 0x40;
const ANNEX_RATE: usize = 0x78;
static MILITARY: CheckedCall<2> = CheckedCall::direct(0x10d1700, "e8 bb 44 aa ff", "Military technology category by key");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x10d0ee4, "e8 a7 7c 6c ff", "Government type description");
static RANK: CheckedCall<7> = CheckedCall::direct(0x10d0f43, "e8 18 e2 6d ff", "Government rank modifiers for the owner");
static SUCCESSION: CheckedCall<3> = CheckedCall::direct(0x10d0fed, "e8 7e 78 24 ff", "Succession on monarch death");
static UNION: CheckedCall<1> = CheckedCall::direct(0x10d14d1, "e8 9a 84 99 ff", "Union with the senior partner");
static UNION_TEXT: CheckedCall<2> = CheckedCall::direct(0x10d14dd, "e8 4e 0c 99 ff", "Union duration");
static INTEGRATE: CheckedCall<2> = CheckedCall::direct(0x10d1649, "e8 02 1a 9a ff", "Integration progress");
static ANNEX: CheckedCall<2> = CheckedCall::direct(0x10d1685, "e8 26 02 9a ff", "Annexation progress");
static STOP_INTEGRATING: CheckedCall<2> = CheckedCall::direct(0x10d158e, "e8 3d 1c 9a ff", "Stop integration");
static STOP_ANNEXING: CheckedCall<2> = CheckedCall::direct(0x10d15e6, "e8 85 07 9a ff", "Stop annexation");

pub(super) fn points() -> Vec<Point> {
    vec![
        MILITARY.point(),
        DESCRIPTION.point(),
        RANK.point(),
        SUCCESSION.point(),
        UNION.point(),
        UNION_TEXT.point(),
        INTEGRATE.point(),
        ANNEX.point(),
        STOP_INTEGRATING.point(),
        STOP_ANNEXING.point(),
        Point::keep(0x10d0768, "ff 52 08", "Whether the diplomatic stance is known").uses(&[KNOWN]),
        Point::keep(0x10d07c7, "48 83 c0 08", "Diplomatic stance key").uses(&[STANCE_KEY]),
        Point::keep(0x10d19f6, "ff 50 08", "Localized idea group name").uses(&[GROUP_NAME]),
        Point::keep(0x10d1cae, "ff 50 40", "Localized technology category name").uses(&[CATEGORY_NAME]),
        Point::keep(0x10d143a, "4c 8b 49 78", "Annexation progress breakdown").uses(&[ANNEX_RATE]),
    ]
}

fn integer(m: &Memory, n: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| military::INTEGER.target().call(m, [out, n as usize]))?.1)
}

pub(super) fn shield(m: &Memory, owner: Country, page: &mut Page) -> GResult<()> {
    let Some(religion) = owner.state_religion(m)? else { return Ok(()) };
    let name = religion.name().read(m)?;
    let faith = localized(m, c"RELIGION_VAR", [(c"RELIGION", Value::Text(&name))])?;
    let stability = localized(m, c"STABILITY_VAL", [(c"VAL", Value::Fixed(owner.stability(m)?))])?;
    let groups = owner.idea_groups().read(m, 2048)?;
    let mut total = 0i32;
    let mut delayed = Vec::new();
    if !groups.is_empty() {
        delayed.extend(game_string::localized(m, c"IDEA_LIST".as_ptr() as usize)?);
        delayed.push(b'\n');
    }
    for entry in groups {
        let Some(group) = entry.group(m)? else { continue };
        let count = entry.count(m)?;
        if !group.free(m)? {
            total = total.wrapping_add(count);
        }
        let name = m.vslot(group.addr(), GROUP_NAME)?;
        let (_, label) = game_string::written(m, |out| m.call(name, &[group.addr(), out]))?;
        delayed.extend(b"   ");
        delayed.extend(label);
        delayed.extend(b": \xa7Y");
        delayed.extend(integer(m, count)?);
        delayed.extend(b"\xa7!\n");
    }
    let ideas = localized(m, c"NUM_OF_IDEAS", [(c"NUM", Value::Integer(total))])?;
    let mut main = Vec::new();
    for line in [faith, stability, ideas] {
        main.extend(line.as_bytes());
        main.push(b'\n');
    }
    technology_lines(m, owner, page, &mut main)?;
    page.explain_pair(Field::ForeignName, main, delayed)
}

fn technology_lines(m: &Memory, owner: Country, page: &mut Page, main: &mut Vec<u8>) -> GResult<()> {
    let Some(tech) = owner.technology(m)? else { return Ok(()) };
    let levels = tech.levels().read(m, technology::MOST)?;
    if let Some(&level) = levels.get(m.i32(m.at(Technology::MIL))? as usize) {
        page.put(Field::MilitaryTech, integer(m, level)?)?;
    }
    let db = m.ptr(m.at(technology::CATEGORIES))?;
    if db == 0 {
        return Ok(());
    }
    let military = game_string::with_string(m, b"mil_tech", |key| MILITARY.target().call(m, [db, key]))?;
    for category in containers::pointers(m, db + technology::CATEGORY_LIST, technology::MOST)? {
        let Some(&level) = levels.get(m.i32(category + technology::INDEX)? as usize) else { continue };
        let name = game_string::read(m, m.call(m.vslot(category, CATEGORY_NAME)?, &[category])?)?;
        let level = integer(m, level)?;
        let line = localized(m, c"CV_DIPLOMACY_TECH_LEVEL", [(c"NAME", Value::Text(&name)), (c"LEVEL", Value::Text(&level))])?;
        main.extend(line.as_bytes());
        main.push(b'\n');
        if category == military {
            let tip = domain::foreign::tech_tip(m, 2, &text(level)?)?;
            page.explain(Field::MilitaryTech, tip.as_bytes())?;
        }
    }
    Ok(())
}

pub(super) fn government(m: &Memory, owner: Country, reform: usize, page: &mut Page) -> GResult<()> {
    let name = domain::governance::government_title(m, owner)?;
    let mut main = localized(m, c"YELLOW_TEXT", [(c"NAME", Value::Text(&name))])?.into_bytes();
    let separator = game_string::read(m, m.at(PROGRESS_SEPARATOR))?;
    main.extend(&separator);
    main.extend(game_string::written(m, |out| DESCRIPTION.target().call(m, [reform, out]))?.1);
    let reforms = domain::REFORMS.target().call(m, [owner.addr()])?;
    let rank = owner.government_rank(m)?;
    // The seventh argument is the owner's tag. The three intervening
    // arguments are unused by the game in this call.
    let (_, modifiers) = game_string::written(m, |out| RANK.target().call(m, [reforms, out, rank as usize, 0, 0, 0, page.owner.0 as usize]))?;
    main.extend(&separator);
    main.extend(&separator);
    main.extend(trim(m, &modifiers)?.as_bytes());
    let mut disputed = 0usize;
    let (_, succession) = game_string::written(m, |out| SUCCESSION.target().call(m, [owner.addr(), out, &raw mut disputed as usize]))?;
    let mut delayed = Vec::new();
    if !succession.is_empty() {
        delayed.extend(separator);
        delayed.extend(game_string::localized(m, c"ON_MONARCH_DEATH".as_ptr() as usize)?);
        delayed.extend(b": \n");
        delayed.extend(succession);
    }
    page.explain_pair(Field::ForeignGovernment, main, delayed)
}

pub(super) fn stance(m: &Memory, base: usize, shown: usize, owner: &[u8], page: &mut Page) -> GResult<()> {
    let mut key =
        if base != 0 && m.call(m.vslot(base, KNOWN)?, &[base])? as u8 != 0 { game_string::read(m, shown + STANCE_KEY)? } else { b"attitude_unknown".to_vec() };
    let title = CString::new(key.as_slice()).map_err(|_| "invalid diplomatic stance".to_string())?;
    key.extend(b"_desc");
    let description = CString::new(key).map_err(|_| "invalid stance description".to_string())?;
    let actor = details::country_name(m, page.actor)?;
    let adjective = game_string::read(m, claim::ADJECTIVE.target().call(m, [&raw const page.owner.0 as usize])?)?;
    let mut main = localized(m, c"ATTITUDETO", [(c"ADJ", Value::Text(&adjective)), (c"NAME", Value::Text(&actor))])?.into_bytes();
    main.push(b' ');
    main.extend(game_string::localized(m, title.as_ptr() as usize)?);
    main.push(b'\n');
    let mut delayed = localized(m, &description, [(c"COUNTRY", Value::Text(owner)), (c"TARGET", Value::Text(&actor))])?.into_bytes();
    delayed.push(b'\n');
    page.explain_pair(Field::ForeignAttitude, main, delayed)
}

pub(super) fn integration(m: &Memory, owner: Country, record: usize, integrating: bool, page: &mut Page) -> GResult<Tip> {
    let progress = if integrating { &INTEGRATE } else { &ANNEX };
    page.explain(Field::ForeignProgress, game_string::written(m, |out| progress.target().call(m, [record, out]))?.1)?;
    let delayed = if integrating {
        let senior = owner.overlord(m)?;
        let link = if senior.valid() { owner.relations().get(m, senior.index() as usize, 32768)? } else { None };
        if let Some(link) = link {
            let union = UNION.target().call(m, [link.addr()])?;
            if union != 0 {
                page.explain(Field::ForeignSubject, game_string::written(m, |out| UNION_TEXT.target().call(m, [union, out]))?.1)?;
            }
        }
        GameText::empty()
    } else {
        let actor = details::country_name(m, page.actor)?;
        page.explain(Field::ForeignSubject, localized(m, c"AMVASSAL", [(c"LIST", Value::Text(&actor))])?.as_bytes())?;
        let mut rate = 0i32;
        let method = m.vslot(record, ANNEX_RATE)?;
        text(game_string::written(m, |out| m.call(method, &[record, &raw mut rate as usize, out]))?.1)?
    };
    let cancel = if integrating { &STOP_INTEGRATING } else { &STOP_ANNEXING };
    Ok(Tip::new(text(game_string::written(m, |out| cancel.target().call(m, [record, out]))?.1)?, delayed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::campaign::functions::COUNTRY_NAME,
        test_image::{Image, Object},
    };

    #[test]
    fn only_canceling_annexation_has_the_delayed_breakdown() {
        extern "C" fn progress(_: usize, out: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"Progress") };
            out
        }
        extern "C" fn cancel(_: usize, out: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"Cancel") };
            out
        }
        extern "C" fn rate(_: usize, value: usize, out: usize) -> usize {
            unsafe {
                (value as *mut i32).write(500);
                game_string::set_inline(out as *mut u8, b"Rate");
            }
            value
        }
        extern "C" fn country(tag: *const usize, _: usize, _: usize, _: usize) -> usize {
            unsafe { *tag }
        }
        extern "C" fn localize(out: usize, _: usize, _: usize, _: usize) -> usize {
            unsafe { game_string::set_inline(out as *mut u8, b"Subject") };
            out
        }
        extern "C" fn unused(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image
            .function(INTEGRATE.target().rva(), progress as *const ())
            .function(ANNEX.target().rva(), progress as *const ())
            .function(STOP_INTEGRATING.target().rva(), cancel as *const ())
            .function(STOP_ANNEXING.target().rva(), cancel as *const ())
            .function(COUNTRY_NAME.rva(), country as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ());
        let actor = Object::new(game_string::OBJECT).string(0, "ENG");
        let owner = Object::new(Country::OVERLORD + 8);
        let record = Object::new(8).points_to(0, Object::new(ANNEX_RATE + 8).u64(ANNEX_RATE, rate as *const () as u64));
        for integrating in [true, false] {
            let query = Query::selected(View::Province, 1).unwrap();
            let mut page = Page::new(query, Tag(actor.at() as u64), ProvinceId::new(1).unwrap(), Tag(2), Tag(2));
            let tip = integration(image.memory(), Country::from_addr(owner.at()).unwrap(), record.at(), integrating, &mut page).unwrap();
            assert_eq!(page.explanations[0].0, Field::ForeignProgress);
            assert_eq!(page.explanations[0].1.main.as_bytes(), b"Progress");
            assert!(page.explanations[0].1.delayed.is_empty());
            assert_eq!(tip.main.as_bytes(), b"Cancel");
            assert_eq!(tip.delayed.as_bytes(), if integrating { b"".as_slice() } else { b"Rate" });
        }
    }
}
