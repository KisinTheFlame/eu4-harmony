use super::ages::NO_GOLDEN_ERA as NO_REIGN_DATE;
use super::*;
use eu4_harmony_core_native::objects::{
    army_rva::FIND_ID,
    campaign::functions::{DATE_YEAR_FN, PERSON_FULL_NAME},
};

const CELESTIAL_RULER_NAME: GameFunction<2> = GameFunction::at(0xe25910);
const REFORM_EFFECTS: GameFunction<3> = GameFunction::at(0x800480);
const DECREE_HEADER: GameFunction<2> = GameFunction::at(0x478930);
const DECREE_EFFECTS: GameFunction<2> = GameFunction::at(0x478a20);
const TRIBUTARY_TIP: GameFunction<3> = GameFunction::at(0xe299b0);
const EXCLUSIVE_KEY: usize = 0xc08;
static OTHER_REFORM: CheckedCall<2> = CheckedCall::direct(0xe2902e, "e8 bd 59 26 ff", "Find the opposing celestial reform");
static TOP_OVERLORD: CheckedCall<2> = CheckedCall::direct(0xe2714c, "e8 0f 0a 5b ff", "Resolve the ultimate overlord of a tributary");
static DECIMAL: CheckedCall<2> = CheckedCall::direct(0xe25880, "e8 eb 09 8e 00", "Celestial meritocracy integer");
const HISTORY: usize = 0x38;
const MONARCH_NUMBER: usize = 0x10;
const MONARCH_KIND: usize = 0x30;
const REIGN_COUNTRY: usize = 0x14;
const REIGN_START: usize = 0x1c;

pub(super) fn points() -> Vec<Point> {
    vec![
        OTHER_REFORM.point(),
        TOP_OVERLORD.point(),
        DECIMAL.point(),
        Point::keep(TRIBUTARY_TIP, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "Tributary type, tribute and liberty desire"),
        Point::keep(0xe29024, "48 8d 97 08 0c 00 00", "Mutually exclusive reform key").uses(&[EXCLUSIVE_KEY]),
        Point::keep(CELESTIAL_RULER_NAME, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 57", "Celestial emperor's name"),
        Point::keep(REFORM_EFFECTS, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54 41", "Imperial reform effects"),
        Point::keep(DECREE_HEADER, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20 48", "Decree title"),
        Point::keep(DECREE_EFFECTS, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 55", "Decree effects"),
        Point::keep(0xe27e6d, "48 63 4f 4c", "Celestial emperor history length").uses(&[HISTORY + containers::ARRAY_COUNT]),
        Point::keep(0xe27ec3, "48 8b 47 40", "Celestial emperor history records").uses(&[HISTORY + containers::ARRAY_DATA]),
        Point::keep(0xe27f0b, "8b 46 10 c7 45 18 30 00 00 00 89 45 1c", "Reign monarch lookup").uses(&[MONARCH_NUMBER, MONARCH_KIND]),
        Point::keep(0xe281a7, "48 8d 4e 14", "Reign country").uses(&[REIGN_COUNTRY]),
        Point::keep(0xe27f52, "8b 46 1c 89 45 80 3d f8 77 9c 02", "Reign start date").uses(&[REIGN_START, NO_REIGN_DATE as usize]),
    ]
}

fn year(m: &Memory, entry: usize) -> GResult<Option<i32>> {
    let date = m.i32(entry + REIGN_START)?;
    if date <= NO_REIGN_DATE {
        return Ok(None);
    }
    Ok(Some(GameFunction::<1>::at(DATE_YEAR_FN).call(m, [std::ptr::from_ref(&date) as usize])? as i32))
}

fn monarch(m: &Memory, entry: usize) -> GResult<usize> {
    // The registry key starts with the kind. Its lookup returns the person itself.
    let key = [MONARCH_KIND as u32, m.u32(entry + MONARCH_NUMBER)?];
    Ok(FIND_ID.call(m, [key.as_ptr() as usize])?)
}

fn history(m: &Memory, at: usize) -> GResult<GameText> {
    let mut lines = localized(m, "CELESTIAL_EMPIRE_PAST_EMPERORS")?.into_bytes();
    let count = containers::bounded(m.i32(at + HISTORY + containers::ARRAY_COUNT)?, containers::MOST)?;
    let data = m.ptr(at + HISTORY + containers::ARRAY_DATA)?;
    for i in count.saturating_sub(10)..count {
        let entry = m.ptr(data + i * 8)?;
        let country = nation(m, Tag(m.u64(entry + REIGN_COUNTRY)?))?;
        if !lines.is_empty() {
            lines.push(b'\n');
        }
        lines.extend(b"\xa7Y");
        lines.extend(country.as_bytes());
        lines.extend(b"\xa7!");
        let person = monarch(m, entry)?;
        if person != 0 {
            lines.extend(b" - \xa7Y");
            lines.extend(game_string::written(m, |out| GameFunction::<2>::at(PERSON_FULL_NAME).call(m, [person, out]))?.1);
            lines.extend(b"\xa7!");
        }
        lines.extend(b", ");
        if let Some(start) = year(m, entry)? {
            lines.extend(start.to_string().as_bytes());
            if i + 1 < count {
                let next = m.ptr(data + (i + 1) * 8)?;
                if let Some(end) = year(m, next)? {
                    lines.extend(b" - ");
                    if monarch(m, next)? != 0 {
                        lines.extend(end.to_string().as_bytes());
                    }
                }
            }
        }
    }
    text(lines)
}

fn with_line(mut title: Vec<u8>, detail: &[u8]) -> GResult<GameText> {
    if !title.is_empty() && !title.ends_with(b"\n") && !detail.starts_with(b"\n") {
        title.push(b'\n');
    }
    title.extend(detail);
    text(title)
}

pub(super) fn controls(m: &Memory, p: &mut Page, at: usize) -> GResult<()> {
    let title = localized(m, "CELESTIAL_EMPEROR_BENEFIT")?;
    let detail = localized(m, "CELESTIAL_EMPEROR_BENEFIT_DESC")?;
    p.tips.push((Field::Benefits, with_line(title.into_bytes(), detail.as_bytes())?.into()));

    let key = if game_string::unformatted(m, "establish_tributary_state_title")?.is_empty() { "TRIBUTARYTITLE" } else { "establish_tributary_state_title" };
    let mut list = localized(m, key)?.into_bytes();
    // Vanilla colors the list through $LIST|Y$. Some translations use a plain $LIST$.
    if game_string::unformatted(m, "CELESTIAL_EMPEROR_DIPLOMATIC_ACTIONS_DESC")?.windows(6).any(|s| s == b"$LIST$") {
        list = [b"\xa7Y".as_slice(), &list, b"\xa7!"].concat();
    }
    let actions = format_text(m, c"CELESTIAL_EMPEROR_DIPLOMATIC_ACTIONS_DESC", &[(c"LIST", &list)])?;
    p.tips.push((Field::DiplomaticActions, actions.into()));

    let name = if p.ruler.is_some() { game_string::written(m, |out| CELESTIAL_RULER_NAME.call(m, [out, at]))?.1 } else { Vec::new() };
    p.title = format_text(m, c"CELESTIAL_EMPEROR", &[(c"EMPERORNAME", &name)])?;
    let main =
        if name.is_empty() { localized(m, "CELESTIAL_EMPIRE_NO_EMPEROR")? } else { format_text(m, c"CURRENT_CELESTIAL_EMPEROR", &[(c"RULERNAME", &name)])? };
    let delayed = if p.ruler.is_some() { history(m, at)? } else { GameText::empty() };
    p.tips.push((Field::Ruler, Tip::new(main, delayed)));
    Ok(())
}

fn integer(m: &Memory, value: i32) -> GResult<GameText> {
    let mut buf = [0u8; 12];
    DECIMAL.target().call(m, [value as usize, buf.as_mut_ptr() as usize])?;
    text(CStr::from_bytes_until_nul(&buf).map_err(|e| e.to_string())?.to_bytes())
}

pub(super) fn details(m: &Memory, ctx: &World, p: &mut Page, at: usize, emperor: Tag) -> GResult<()> {
    use celestial_empire as ce;
    let court = country(m, ctx, emperor)?;
    p.secondary = integer(m, court.meritocracy(m)? / 1000)?;
    let mut count = 0;
    for tag in court.subjects().read(m, 4096)? {
        if !tag.normal() {
            continue;
        }
        let subject = country(m, ctx, tag)?;
        let lord = subject.overlord(m)?;
        if !lord.normal() || Tag(TOP_OVERLORD.target().call(m, [country(m, ctx, lord)?.addr(), 1])? as u64).index() != emperor.index() {
            continue;
        }
        let kind = eu4_harmony_core_native::objects::campaign::functions::SUBJECT_TYPE.call(m, [subject.addr()])?;
        if kind == 0 || TRIBUTE.target().call(m, [kind])? as u8 == 0 {
            continue;
        }
        // The provider tests the hit by equality only. A null hit and a
        // null button let it operate on the country without a GUI object.
        let mut source = [0u64; ce::tributary::SIZE / 8];
        source[ce::tributary::TAG / 8] = tag.0;
        let tip = aggregate(m, |out| TRIBUTARY_TIP.call(m, [source.as_ptr() as usize, 0, out]))?;
        let mut row = Row::new(Group::Tributaries, tag.0, GameText::empty());
        row.tips.push((Field::Name, tip));
        row.country = Some(tag);
        p.rows.push(row);
        count += 1;
    }
    p.description = format_text(m, c"CELESTIAL_TRIBUTARIES", &[(c"NUM", integer(m, count)?.as_bytes())])?;

    // The court determines which versions appear. Only the viewer's own
    // permission check can bind an order, even when observing another court.
    let in_force = m.ptr(at + ce::IN_FORCE)?;
    for (i, (key, item)) in ce::offered_decrees(m, emperor)?.into_iter().enumerate() {
        let mut row = Row::new(Group::Decrees, i as u64, localized(m, &key)?);
        row.selected = in_force == item;
        let (may, help) = game_string::written(m, |out| ce::MAY_ENACT.call(m, [item, p.actor.0 as usize, out]))?;
        row.choice = p.choice(&key, may as u8 != 0 && p.actor == emperor, GameText::empty(), ce::written_enact(&key))?;
        decree(m, item, help, &mut row)?;
        p.rows.push(row);
    }
    Ok(())
}

fn mutually_exclusive(m: &Memory, emperor: Tag, item: usize) -> GResult<bool> {
    let key = item + EXCLUSIVE_KEY;
    if m.u64(key + game_string::SIZE)? == 0 {
        return Ok(false);
    }
    let db = m.ptr(m.at(empire::REFORMS))?;
    if db == 0 {
        return Ok(false);
    }
    let other = OTHER_REFORM.target().call(m, [db, key])?;
    Ok(other != 0 && conditions::holds(m, other + empire::reform::POTENTIAL, emperor, 0)?)
}

pub(super) fn reform(m: &Memory, p: &Page, item: usize, reasons: Vec<u8>, row: &mut Row) -> GResult<()> {
    let emperor = p.ruler.unwrap_or(p.actor);
    row.mutually_exclusive = mutually_exclusive(m, emperor, item)?;
    let mut scope = Scope::new(m, emperor, 0)?;
    let effects = text(game_string::written(m, |out| REFORM_EFFECTS.call(m, [item, out, scope.address()]))?.1)?;
    if reasons.is_empty() {
        row.choice.tooltip = effects;
    } else {
        row.choice.tooltip = text(reasons)?;
        row.choice.delayed = effects;
    }
    if row.selected {
        row.tips.push((Field::Enacted, localized(m, "CELESTIAL_DECISION_ALREADY_ENACTED")?.into()));
    }
    Ok(())
}

fn decree(m: &Memory, item: usize, reasons: Vec<u8>, row: &mut Row) -> GResult<()> {
    let mut header = game_string::written(m, |out| DECREE_HEADER.call(m, [item, out]))?.1;
    if !header.is_empty() {
        header.push(b'\n');
    }
    header.extend(reasons);
    row.choice.tooltip = text(header)?;
    let effects = game_string::written(m, |out| DECREE_EFFECTS.call(m, [item, out]))?.1;
    let mut delayed = localized(m, "ENACT_DECREE_ONLY_ONE")?.into_bytes();
    delayed.extend(effects);
    row.choice.delayed = text(delayed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn exclusive_marker_requires_an_opposing_reform_that_the_court_can_see() {
        extern "C" fn find(db: usize, _: usize) -> usize {
            db
        }
        extern "C" fn seed(scope: *mut usize, tag: usize, _: usize, _: usize) {
            unsafe { *scope = tag };
        }
        extern "C" fn visible(condition: *const usize, scope: *const usize) -> usize {
            usize::from(unsafe { *condition == *scope })
        }
        extern "C" fn destroy(_: usize) {}

        let image = Image::new();
        let opposing = Object::new(empire::reform::POTENTIAL + 8).u64(empire::reform::POTENTIAL, 42);
        let reform = Object::new(EXCLUSIVE_KEY + game_string::OBJECT).string(EXCLUSIVE_KEY, "other");
        image
            .u64(empire::REFORMS, opposing.at() as u64)
            .function(OTHER_REFORM.target().rva(), find as *const ())
            .function(conditions::SCOPE.rva(), seed as *const ())
            .function(conditions::EVALUATE.rva(), visible as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), destroy as *const ());
        let m = image.memory();
        assert!(mutually_exclusive(m, Tag(42), reform.at()).unwrap());
        assert!(!mutually_exclusive(m, Tag(41), reform.at()).unwrap());
        reform.set(EXCLUSIVE_KEY + game_string::SIZE, &0u64.to_le_bytes());
        assert!(!mutually_exclusive(m, Tag(42), reform.at()).unwrap());
    }

    #[test]
    fn previous_emperors_use_the_registry_person_and_the_next_start_year() {
        extern "C" fn heading(out: *mut u8, _: usize, _: usize, _: usize) {
            unsafe { game_string::set_inline(out, b"Past") }
        }
        extern "C" fn country(tag: *const usize, _: usize, _: usize, _: usize) -> usize {
            unsafe { *tag }
        }
        extern "C" fn lookup(key: *const [u32; 2]) -> u32 {
            let [kind, number] = unsafe { *key };
            if kind == 0x30 {
                number
            } else {
                0
            }
        }
        extern "C" fn name(person: usize, out: *mut u8) {
            unsafe { game_string::set_inline(out, if person == 42 { b"J\xf6" } else { b"Yu" }) }
        }
        extern "C" fn date_year(date: *const i32) -> i32 {
            unsafe { *date - NO_REIGN_DATE }
        }
        extern "C" fn destroy(_: usize) {}
        let image = Image::new();
        image
            .function(game_string::LOCALIZE_AT.rva(), heading as *const ())
            .function(COUNTRY_NAME.rva(), country as *const ())
            .function(FIND_ID.rva(), lookup as *const ())
            .function(PERSON_FULL_NAME, name as *const ())
            .function(DATE_YEAR_FN, date_year as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let reign =
            |number, country, year| Object::new(0x20).u32(0x10, number).points_to(0x14, Object::new(0x20).string(0, country)).i32(0x1c, NO_REIGN_DATE + year);
        let records = Object::new(16).points_to(0, reign(42, "Mongolia", 1260)).points_to(8, reign(57, "Ming", 1368));
        let empire = Object::new(0x50).points_to(0x40, records).i32(0x4c, 2);
        assert_eq!(
            history(image.memory(), empire.at()).unwrap().as_bytes(),
            b"Past\n\xa7YMongolia\xa7! - \xa7YJ\xf6\xa7!, 1260 - 1368\n\xa7YMing\xa7! - \xa7YYu\xa7!, 1368"
        );
    }
}
