use super::*;
use crate::{
    commands::{movement::SETTING, write, Block},
    domain::{bar::ordinal, internal::expansion::PROVOKE_DLC},
};
use eu4_harmony_core_native::objects::GuiElement;

const TRIBAL_ADMIN: usize = 0x1c;
const TRIBAL_DIPLOMACY: usize = 0x20;
const TRIBAL_MILITARY: usize = 0x24;
const TRIBAL_VALUE: GameFunction<4> = GameFunction::at(0x244d80);
const NATIVE_VIEWER: usize = 0xa8;
const GREAT_POWER_LIMIT: usize = 0x233f8d4;
const HEGEMON_DB: usize = 0x242bca0;
const HEGEMON_DEFINITIONS: usize = 0x10;
const HEGEMON_ROW_DEFINITION: usize = 0x50;
const HEGEMON_KEY: usize = 0x10;
const HEGEMON_INDEX: usize = 0x580;
const HEGEMONY_STATES: usize = 0x2278;
const HEGEMONY_HOLDER: usize = 0x18;
const HEGEMONY_PROGRESS: usize = 0x20;
const HELD_HEGEMONY: usize = 0x22a0;
const CAN_CLAIM: GameFunction<2> = GameFunction::at(0x7e2770);
const HEGEMON_HELP: GameFunction<3> = GameFunction::at(0x1151070);
const HEGEMONY_HELP: GameFunction<2> = GameFunction::at(0x7e4cb0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf4b508, "4c 8d 4f 1c", "Tribal administrative development").uses(&[TRIBAL_ADMIN]),
        Point::keep(0xf4b54d, "4c 8d 4f 20", "Tribal diplomatic development").uses(&[TRIBAL_DIPLOMACY]),
        Point::keep(0xf4b592, "4c 8d 4f 24", "Tribal military development").uses(&[TRIBAL_MILITARY]),
        Point::keep(TRIBAL_VALUE, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "Localize a fixed-point VAL"),
        Point::method(0x1d42278, 0x38, NATIVE_HELP.rva(), "Tribal and federation tooltip writer"),
        Point::keep(0xf4bc47, "48 8b 89 a0 00 00 00 e8 2d f3 54 00", "Skip the scripted tree for a private tribal selector"),
        Point::keep(0xf4c076, "ff 90 a0 00 00 00", "Read tribal tooltip selector name").uses(&[GuiElement::NAME]),
        Point::keep(0xf4c0d8, "48 8b 8b a8 00 00 00", "Viewer of the native window").uses(&[NATIVE_VIEWER]),
        Point::keep(0x115259e, "8b 05 30 d3 1e 01", "Great power limit in the rank tooltip").uses(&[GREAT_POWER_LIMIT]),
        Point::keep(0x7e2d4a, "48 8b 05 4f 8f c4 01", "Hegemon database").uses(&[HEGEMON_DB]),
        Point::keep(0x11530dc, "48 8b 70 10 4c 8b 60 18", "Hegemon definitions in display order").uses(&[HEGEMON_DEFINITIONS]),
        Point::keep(0x1150cee, "48 8b 41 50 48 63 90 80 05 00 00 49 8b 80 78 22 00 00 48 8b 1c d0 48 8b 53 18", "Hegemony by definition index").uses(&[
            HEGEMON_ROW_DEFINITION,
            HEGEMON_INDEX,
            HEGEMONY_STATES,
            HEGEMONY_HOLDER,
        ]),
        Point::keep(0x1150d78, "8b 4b 20", "Hegemony progress").uses(&[HEGEMONY_PROGRESS]),
        Point::keep(0x1150fa9, "48 83 be a0 22 00 00 00", "Hegemony already held by the viewer").uses(&[HELD_HEGEMONY]),
        Point::keep(0x11511bc, "49 8b 54 24 50 48 83 c2 10", "Hegemon tooltip name").uses(&[HEGEMON_ROW_DEFINITION, HEGEMON_KEY]),
        Point::keep(0x11510ab, "ff 90 a0 00 00 00", "Hegemon tooltip checks the element name").uses(&[GuiElement::NAME]),
        Point::keep(CAN_CLAIM, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Hegemon claim conditions"),
        Point::keep(HEGEMON_HELP, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "Hegemon conditions and effects"),
        Point::keep(HEGEMONY_HELP, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Hegemony progression tooltip"),
    ]
}
pub(super) fn natives(m: &Memory, c: Country, p: &mut Page) -> GResult<()> {
    p.unified = m.u8(c.addr() + UNIFIED)? != 0;
    let state = m.ptr(c.addr() + NATIVE_STATE)?;
    if state != 0 {
        // All four development hits reach the same branch. These three
        // selectors read just the viewer tag after the scripted lookup.
        let mut owner = [0usize; NATIVE_VIEWER / 8 + 1];
        owner[NATIVE_VIEWER / 8] = p.actor.0 as usize;
        let help = |name: &CStr| crate::domain::dialogs::formatting::native(m, NATIVE_HELP, owner.as_ptr() as usize, name);
        let value = |key: &CStr, offset| text(game_string::written(m, |out| TRIBAL_VALUE.call(m, [out, key.as_ptr() as usize, 0, state + offset]))?.1);
        let mut development = Row::new(Group::TribalDevelopment, 0, value(c"TRIBE_ADM_DEV", TRIBAL_ADMIN)?);
        development.tips.push((Field::Development, help(c"adm_dev")?));
        development.value = value(c"TRIBE_DIP_DEV", TRIBAL_DIPLOMACY)?;
        development.detail = value(c"TRIBE_MIL_DEV", TRIBAL_MILITARY)?;
        p.rows.push(development);
        let fed = m.ptr(state + FEDERATION)?;
        if fed != 0 {
            p.ruler(m, Tag(m.u64(fed + LEADER)?))?;
            if p.ruler.is_none() {
                return Ok(());
            }
            p.title = text(game_string::written(m, |out| FEDERATION_NAME.call(m, [fed, out]))?.1)?;
            p.tips.push((Field::Ruler, help(c"federation_leader")?));
            p.tips.push((Field::Cohesion, help(c"cohesion_progress")?));
            p.unified = false;
            let cohesion = m.i32(fed + COHESION)?;
            p.value = fixed(cohesion)?;
            p.cohesion = progress(cohesion, 100_000);
            let mut members = vec![];
            for entry in containers::entries(m, fed + FED_MEMBERS, 8, 4096)? {
                let tag = Tag(m.u64(entry)?);
                if tag.normal() {
                    let mut row = Row::new(Group::Federation, tag.0, nation(m, tag)?);
                    members.push(row.name.clone());
                    row.country = Some(tag);
                    p.rows.push(row);
                }
            }
            p.breakdown = text(members.iter().map(GameText::as_bytes).collect::<Vec<_>>().join(&b'\n'))?;
        }
        // The grid is populated from the database even without a federation.
        advancements(m, fed, p)?;
    }
    Ok(())
}
// The command's tuple writer emits the key before the tag, even though
// the tag precedes the string in the command's native storage.
pub(super) fn select_advancement(actor: Tag, key: &str) -> String {
    write("select_federation_advancement", Block::new().block("members", Block::new().quoted("dummy", key).tag("dummy", actor.letters())))
}
fn advancements(m: &Memory, fed: usize, p: &mut Page) -> GResult<()> {
    let db = m.ptr(m.at(ADVANCEMENTS_DB))?;
    if db == 0 {
        return Ok(());
    }
    let taken = if fed == 0 { Vec::new() } else { containers::array(m, fed + ADOPTED, 4096)? };
    let actor = p.actor.0 as usize;
    for (index, item) in containers::array(m, db + ADVANCEMENTS, 4096)?.into_iter().enumerate() {
        if item == 0 {
            continue;
        }
        let key = game_string::key(m, item + ADVANCEMENT_KEY)?;
        let mut row = Row::new(Group::Advancements, index as u64, localized(m, &key)?);
        row.sprite = text(game_string::read(m, item + ADVANCEMENT_SPRITE)?)?;
        row.selected = taken.contains(&item);
        // Native hover keeps the localized name separate and appends the
        // requirements directly to the effect description's output string.
        let ((allowed, effect_len), mut delayed) = game_string::written(m, |out| -> GResult<_> {
            ADVANCEMENT_EFFECTS.call(m, [item, out, actor])?;
            let effect_len = m.u64(out + game_string::SIZE)? as usize;
            let allowed = fed != 0 && !row.selected && MAY_ADVANCE.call(m, [fed, item, actor, out])? as u8 != 0;
            Ok((allowed, effect_len))
        })?;
        if fed == 0 {
            delayed.extend_from_slice(localized(m, "FEDERATION_ADVANCEMENT_NO_FEDERATION")?.as_bytes());
        }
        let leader = p.ruler.unwrap_or(Tag::NONE);
        let allowed = allowed && leader == p.actor;
        if allowed {
            let effects = delayed.get(..effect_len).ok_or_else(|| "missing advancement effects".to_string())?;
            row.value = localized(m, "CONFIRM_FEDERATION_ADVANCEMENT")?;
            row.detail = format_text(m, c"CONFIRM_FEDERATION_ADVANCEMENT_DESC", &[(c"NAME", row.name.as_bytes()), (c"EFFECT", effects)])?;
        }
        let help = Tip::new(row.name.clone(), text(delayed)?);
        row.choice = p.choice(&format!("{}/{}", leader.0, key), allowed, help, select_advancement(p.actor, &key))?;
        p.rows.push(row);
    }
    Ok(())
}

// The row tooltip reads only the definition pointer and the hovered control's
// name. Use the private selector so the simulation never observes a GUI object.
fn hegemon_help(m: &Memory, definition: usize) -> GResult<Tip> {
    let mut entry = [0usize; HEGEMON_ROW_DEFINITION / size_of::<usize>() + 1];
    entry[HEGEMON_ROW_DEFINITION / size_of::<usize>()] = definition;
    let help = crate::domain::dialogs::formatting::native(m, HEGEMON_HELP, entry.as_ptr() as usize, c"button")?;
    let main = match help.main.as_bytes().strip_suffix(b"\n") {
        Some(trimmed) => text(trimmed)?,
        None => help.main,
    };
    Ok(Tip::new(main, help.delayed))
}

fn claim_hegemony(actor: Tag, index: usize) -> String {
    // The native tuple writer emits the index before the tag.
    write("claim_hegemony", Block::new().block("members", Block::new().word("dummy", index).tag("dummy", actor.letters())))
}

fn hegemons(m: &Memory, ctx: &World, p: &mut Page) -> GResult<()> {
    let db = m.ptr(m.at(HEGEMON_DB))?;
    let states = m.ptr(ctx.world.addr() + HEGEMONY_STATES)?;
    if db == 0 || states == 0 {
        return Ok(());
    }
    let viewer = country(m, ctx, p.actor)?.addr();
    let can_claim = m.ptr(viewer + HELD_HEGEMONY)? == 0;
    let definitions = containers::pointers(m, db + HEGEMON_DEFINITIONS, 4096)?;
    for &definition in &definitions {
        if definition == 0 {
            continue;
        }
        let index = containers::bounded(m.i32(definition + HEGEMON_INDEX)?, definitions.len().saturating_sub(1))?;
        let state = m.ptr(states + index * size_of::<usize>())?;
        if state == 0 {
            continue;
        }
        let key = game_string::read(m, definition + HEGEMON_KEY)?;
        let mut row = Row::new(Group::Hegemons, index as u64, GameText::empty());
        row.sprite = text([b"GFX_icon_".as_slice(), &key].concat())?;
        let holder = Tag(m.u64(state + HEGEMONY_HOLDER)?);
        if holder.valid() {
            row.country = Some(holder);
            row.progress = ((m.i32(state + HEGEMONY_PROGRESS)?.clamp(0, 100_000) + 500) / 1000) as u8;
            row.tips.push((Field::Influence, aggregate(m, |out| HEGEMONY_HELP.call(m, [state, out]))?));
        }
        let allowed = can_claim && !holder.valid() && CAN_CLAIM.call(m, [definition, viewer])? as u8 != 0;
        if allowed {
            let name = game_string::localized(m, game_string::text_address(m, definition + HEGEMON_KEY)?)?;
            row.value = format_text(m, c"PROCLAIM_HEGEMONY_TITLE", &[(c"HEGEMONY", &name)])?;
            row.detail = localized(m, "PROCLAIM_HEGEMONY_DESC")?;
        }
        row.choice = p.choice(&eu4_harmony_core_native::game_text::to_utf8(&key), allowed, hegemon_help(m, definition)?, claim_hegemony(p.actor, index))?;
        p.rows.push(row);
    }
    Ok(())
}

pub(super) fn ranking(m: &Memory, ctx: &World, p: &mut Page) -> GResult<()> {
    if SETTING.call(m, [m.at(PROVOKE_DLC)])? as u8 != 0 {
        hegemons(m, ctx, p)?;
    }
    for (field, key) in [
        (Field::Rank, "GREATPOWERWIN_RANK"),
        (Field::Name, "GREATPOWERWIN_NAME"),
        (Field::Rating, "GREATPOWERWIN_RATING"),
        (Field::Development, "GREATPOWERWIN_DEV"),
        (Field::Tech, "GREATPOWERWIN_TECH"),
    ] {
        p.tips.push((field, localized(m, key)?.into()));
    }
    let table = m.ptr(ctx.world.addr() + POWERS)?;
    if table == 0 {
        return Ok(());
    }
    let mut tags = Vec::new();
    for entry in containers::entries(m, table + 0x10, RANK_STRIDE, 4096)? {
        let tag = Tag(m.u64(entry)?);
        if tag.normal() {
            tags.push(tag)
        }
    }
    let ranked = tags.len();
    if p.actor.normal() && !tags.contains(&p.actor) {
        tags.push(p.actor)
    }
    let limit = m.i32(m.at(GREAT_POWER_LIMIT))?.to_string();
    let rank_help = format_text(m, c"GP_RANK_TT", &[(c"MAX", limit.as_bytes())])?;
    for (i, tag) in tags.into_iter().enumerate() {
        let c = country(m, ctx, tag)?;
        let mut row = Row::new(Group::Ranking, tag.0, nation(m, tag)?);
        row.country = Some(tag);
        row.rank = if i < ranked { text(ordinal(m, i + 1)?)? } else { text("-")? };
        row.tips.push((Field::Rank, rank_help.clone().into()));
        row.value = number(c.rating(m)? / 1000)?;
        let mut dev = 0i32;
        let development = game_string::written(m, |out| DEVELOPMENT.call(m, [&raw mut dev as usize, tag.0 as usize, out, 1]))?.1;
        row.tips.push((Field::Development, text(development)?.into()));
        row.detail = number(dev / 1000)?;
        let mut count = 0;
        for entry in containers::entries(m, c.addr() + INSTITUTIONS, 4, 1024)? {
            if m.i32(entry)? != 0 {
                count += 1
            }
        }
        row.tech = number(count)?;
        let mut penalty = 0i32;
        let tech = game_string::written(m, |out| GP_TECH_COST.call(m, [&raw mut penalty as usize, c.addr(), out]))?.1;
        row.tips.push((Field::Tech, text(tech)?.into()));
        let mut rating = localized(m, "GP_RATING_TT")?;
        if c.overlord(m)?.normal() {
            rating = combine(&rating, localized(m, "NO_SUBJECT_GREAT_POWERS")?.as_bytes())?;
        }
        row.tips.push((Field::Rating, rating.into()));
        let continent = match c.capital(m)? {
            Some(capital) => capital.continent(m)?,
            None => 0,
        };
        let place = if continent == 0 { vec![] } else { game_string::read(m, continent + CONTINENT_NAME)? };
        let key = if i < ranked { c"GP_NAME_TT" } else { c"GP_MINOR_NAME_TT" };
        row.choice.tooltip = format_text(m, key, &[(c"WHO", row.name.as_bytes()), (c"WHERE", &place)])?;
        p.rows.push(row)
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn destroy(_: usize) -> usize {
        0
    }

    #[test]
    fn federationless_advancements_keep_the_effects_and_reason_in_delayed_help() {
        extern "C" fn localize(out: usize, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            // The lookup passes a terminated key and an empty inline string.
            let label = match unsafe { CStr::from_ptr(key) }.to_bytes() {
                b"FEDERATION_ADVANCEMENT_NO_FEDERATION" => b"absent".as_slice(),
                _ => b"name",
            };
            unsafe { game_string::set_inline(out as *mut u8, label) };
            out
        }
        extern "C" fn effects(_: usize, out: usize, _: usize) -> usize {
            // The formatter writes to a fresh inline string.
            unsafe { game_string::set_inline(out as *mut u8, b"effect\n\n") };
            out
        }
        extern "C" fn native_help(owner: usize, out: usize, selector: usize) -> usize {
            let m = Memory { base: 0 };
            let name = m.vslot(selector, GuiElement::NAME).and_then(|method| m.call(method, &[selector])).and_then(|s| game_string::read(&m, s));
            if crate::domain::dialogs::formatting::formatting(owner, selector)
                && m.u64(owner + NATIVE_VIEWER) == Ok(0x0100_0001_0057_4150)
                && name.as_deref() == Ok(b"adm_dev".as_slice())
            {
                unsafe {
                    game_string::set_inline(out as *mut u8, b"migratory");
                    game_string::set_inline((out + game_string::OBJECT) as *mut u8, b"change");
                }
            }
            out
        }
        extern "C" fn tribal(out: usize, key: *const std::ffi::c_char, _: usize, value: &i32) -> usize {
            // Each key and its corresponding field are passed together.
            let label = match (unsafe { CStr::from_ptr(key) }.to_bytes(), *value) {
                (b"TRIBE_ADM_DEV", 1000) => b"1.00 \xa3adm\xa3".as_slice(),
                (b"TRIBE_DIP_DEV", 2000) => b"2.00 \xa3dip\xa3",
                (b"TRIBE_MIL_DEV", 3000) => b"3.00 \xa3mil\xa3",
                _ => b"",
            };
            unsafe { game_string::set_inline(out as *mut u8, label) };
            out
        }
        let image = Image::new();
        let item = Object::new(ADVANCEMENT_SPRITE + game_string::OBJECT).string(ADVANCEMENT_KEY, "example").string(ADVANCEMENT_SPRITE, "GFX_example");
        let db = Object::new(ADVANCEMENTS + 24)
            .points_to(ADVANCEMENTS + containers::ARRAY_DATA, Object::new(8).u64(0, item.at() as u64))
            .i32(ADVANCEMENTS + containers::ARRAY_COUNT, 1);
        image
            .u64(ADVANCEMENTS_DB, db.at() as u64)
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ())
            .function(TRIBAL_VALUE.rva(), tribal as *const ())
            .function(NATIVE_HELP.rva(), native_help as *const ())
            .function(ADVANCEMENT_EFFECTS.rva(), effects as *const ());
        let state = Object::new(FEDERATION + 8).i32(TRIBAL_ADMIN, 1000).i32(TRIBAL_DIPLOMACY, 2000).i32(TRIBAL_MILITARY, 3000);
        let nation = Object::new(UNIFIED + 1).points_to(NATIVE_STATE, state);
        let mut page = Page::new(Window::Natives, Tag(0x0100_0001_0057_4150));
        natives(image.memory(), Country::from_addr(nation.at()).unwrap(), &mut page).unwrap();
        let [development, row] = page.rows.as_slice() else { panic!("missing development or advancement") };
        assert_eq!(development.name.as_bytes(), b"1.00 \xa3adm\xa3");
        assert_eq!(development.tips, [(Field::Development, Tip::new(text("migratory").unwrap(), text("change").unwrap()))]);
        assert!(page.tips.is_empty());
        assert_eq!(development.value.as_bytes(), b"2.00 \xa3dip\xa3");
        assert_eq!(development.detail.as_bytes(), b"3.00 \xa3mil\xa3");
        assert_eq!(row.sprite.as_bytes(), b"GFX_example");
        assert_eq!(row.choice.tooltip.as_bytes(), b"name");
        assert_eq!(row.choice.delayed.as_bytes(), b"effect\n\nabsent");
        assert!(row.choice.command.is_none());
    }

    #[test]
    fn hegemony_help_reads_a_control_name_without_a_live_widget() {
        extern "C" fn help(entry: usize, out: usize, control: usize) -> usize {
            let m = Memory { base: 0 };
            let name = m.vslot(control, GuiElement::NAME).and_then(|method| m.call(method, &[control])).and_then(|s| game_string::read(&m, s));
            if m.ptr(entry + HEGEMON_ROW_DEFINITION) == Ok(42) && name.as_deref() == Ok(b"button".as_slice()) {
                // The game constructs both strings in the caller's aggregate.
                unsafe {
                    game_string::set_inline(out as *mut u8, b"effects\n");
                    game_string::set_inline((out + game_string::OBJECT) as *mut u8, b"more");
                }
            }
            out
        }
        let image = Image::new();
        image.function(game_string::DESTROY_AT.rva(), destroy as *const ()).function(HEGEMON_HELP.rva(), help as *const ());
        let tip = hegemon_help(image.memory(), 42).unwrap();
        assert_eq!(tip.main.as_bytes(), b"effects");
        assert_eq!(tip.delayed.as_bytes(), b"more");
    }

    #[test]
    fn hegemony_claim_is_bound_to_both_the_definition_and_the_index() {
        let actor = Tag(0x0100_0001_0041_5246);
        let mut page = Page::new(Window::GreatPowers, actor);
        assert_eq!(claim_hegemony(actor, 2), r#"claim_hegemony={ members={ dummy=2 dummy="FRA" } }"#);
        let mut row = Row::new(Group::Hegemons, 2, GameText::empty());
        row.choice = page.choice("military", true, Tip::default(), claim_hegemony(actor, 2)).unwrap();
        let claim = row.choice.command.clone().unwrap();
        page.rows.push(row);
        assert!(claim.current(&page));
        page.rows[0].choice = page.choice("naval", true, Tip::default(), claim_hegemony(actor, 2)).unwrap();
        assert!(!claim.current(&page));
        page.rows[0].choice = page.choice("military", true, Tip::default(), claim_hegemony(actor, 1)).unwrap();
        assert!(!claim.current(&page));
    }
}
