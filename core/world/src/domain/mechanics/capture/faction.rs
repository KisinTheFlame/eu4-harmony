use super::*;
use eu4_harmony_remote::choices::PowerKind;
use factions::*;

const PREVIOUS: usize = 0x1c;
const OVERRIDE_TRIGGER: usize = 0x338;
const OVERRIDE_KEY: usize = 0x3b0;
const ROW_ENTRY: usize = 0x138;
const VALUE: usize = 0x140;
const FACTION_ICON: usize = 0x158;
const ARROW: usize = 0x160;
const BOOST: usize = 0x178;
const HELP: GameFunction<3> = GameFunction::at(0x10c4780);
static FORMAT: CheckedCall<4> = CheckedCall::direct(0x10c5264, "e8 d7 e9 63 00", "Format faction influence");

pub(super) fn points() -> Vec<Point> {
    vec![
        FORMAT.point(),
        Point::keep(0x10c4586, "81 ff a0 86 01 00 0f 9c c0 c6 44 30 02 00", "Precision at full influence").uses(&[MOST_INFLUENCE as usize]),
        Point::keep(0x10c463d, "49 39 81 e8 21 00 00", "Compare the ruling faction with this entry").uses(&[Country::RULING_FACTION]),
        Point::keep(0x10c465d, "44 8b 40 1c", "Previous faction influence").uses(&[PREVIOUS]),
        Point::keep(0x10c3ed2, "41 bc b0 03 00 00 49 83 bf c0 03 00 00 00", "Faction override key and length")
            .uses(&[OVERRIDE_KEY, OVERRIDE_KEY + game_string::SIZE]),
        Point::keep(0x10c55ba, "48 8d 8e 38 03 00 00", "Faction override trigger").uses(&[OVERRIDE_TRIGGER]),
        Point::keep(HELP, "48 8b c4 48 89 58 10 48 89 70 18 48 89 78 20 55", "Faction row tooltip"),
        Point::keep(0x10c48c6, "4c 3b 81 60 01 00 00 0f 85 32 04 00 00 48 8b 81 38 01 00 00", "Faction change and entry").uses(&[ARROW, ROW_ENTRY]),
        Point::keep(0x10c4d05, "4c 3b 81 58 01 00 00", "Faction icon tooltip").uses(&[FACTION_ICON]),
        Point::keep(0x10c5235, "4c 3b 81 40 01 00 00", "Faction influence tooltip").uses(&[VALUE]),
        Point::keep(0x10c5522, "4c 3b 81 78 01 00 00", "Faction boost tooltip").uses(&[BOOST]),
    ]
}

// The writer compares the hit to four stored pointers. None of the four
// branches dereferences the control, and only the entry is live game data.
fn help(m: &Memory, entry: usize, field: usize) -> GResult<Tip> {
    let mut source = [0usize; BOOST / 8 + 1];
    source[ROW_ENTRY / 8] = entry;
    let hit = std::ptr::from_ref(&source[field / 8]) as usize;
    source[field / 8] = hit;
    aggregate(m, |out| HELP.call(m, [source.as_ptr() as usize, out, hit]))
}

pub(super) fn read(m: &Memory, c: Country, p: &mut Page) -> GResult<()> {
    let ruling = c.ruling_faction(m)?;
    for entry in containers::chain(m, m.ptr(c.addr() + FACTIONS)?, ENTRY_NEXT, MOST)? {
        let ty = m.ptr(entry + ENTRY_TYPE)?;
        let skill = match m.i32(ty + TYPE_POWER)? {
            0 => PowerKind::Adm,
            1 => PowerKind::Dip,
            2 => PowerKind::Mil,
            _ => continue,
        };
        let index = m.i32(ty + TYPE_INDEX)?;
        // The trigger changes only the two localisation keys. Sprites and
        // the spending still identify the faction by its definition.
        let key = game_string::key(m, ty + TYPE_KEY)?;
        let display = if m.u64(ty + OVERRIDE_KEY + game_string::SIZE)? != 0 && conditions::holds(m, ty + OVERRIDE_TRIGGER, p.actor, 0)? {
            game_string::key(m, ty + OVERRIDE_KEY)?
        } else {
            key.clone()
        };
        let mut row = Row::new(Group::Factions, index as u64, localized(m, &display)?);
        row.detail = localized(m, &format!("{display}_FACTION_DESC"))?;
        row.sprite = text(&key)?;
        row.selected = ruling == entry;
        let value = m.i32(entry + ENTRY_INFLUENCE)?;
        let precision = if value < MOST_INFLUENCE { 2 } else { 1 };
        row.value = text(game_string::written(m, |out| FORMAT.target().call(m, [out, &raw const value as usize, precision, 0]))?.1)?;
        row.progress = match value.cmp(&m.i32(entry + PREVIOUS)?) {
            std::cmp::Ordering::Greater => 1,
            std::cmp::Ordering::Less => 2,
            std::cmp::Ordering::Equal => 3,
        };
        row.tips.push((Field::FactionChange, help(m, entry, ARROW)?));
        row.tips.push((Field::FactionIcon, help(m, entry, FACTION_ICON)?));
        row.tips.push((Field::Influence, help(m, entry, VALUE)?));
        let can = power::Spending::new(m, BOOST_FACTION, skill, index)?.allowed(m, p.actor)?;
        row.choice = p.choice(&key, can, help(m, entry, BOOST)?, power::written(p.actor.letters(), BOOST_FACTION, skill, index))?;
        p.rows.push(row);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn faction_changes_keep_the_definition_and_separate_all_four_hits() {
        extern "C" fn destroy(_: usize) {}
        extern "C" fn seed(scope: &mut usize, actor: usize, _: usize, _: usize) {
            *scope = actor;
        }
        extern "C" fn matches(trigger: &usize, scope: &usize) -> usize {
            usize::from(trigger == scope)
        }
        extern "C" fn localize(out: *mut u8, key: *const std::ffi::c_char, _: usize, _: usize) {
            let name = match unsafe { CStr::from_ptr(key) }.to_bytes() {
                b"base" => b"base name".as_slice(),
                b"alt" => b"new name",
                b"base_FACTION_DESC" => b"base details",
                b"alt_FACTION_DESC" => b"new details",
                _ => b"",
            };
            unsafe { game_string::set_inline(out, name) }
        }
        extern "C" fn allowed(_: usize, _: usize) -> usize {
            1
        }
        extern "C" fn value(out: *mut u8, raw: &i32, digits: usize, _: usize) {
            let label = match (*raw, digits) {
                (100_000, 1) => b"100.0".as_slice(),
                (36_129, 2) => b"36.12",
                _ => b"",
            };
            unsafe { game_string::set_inline(out, label) }
        }
        extern "C" fn tooltip(source: &[usize; BOOST / 8 + 1], out: usize, hit: usize) -> usize {
            if hit != 0 && source[ROW_ENTRY / 8] != 0 {
                let body: &[u8] = if source[VALUE / 8] == hit {
                    b"influence".as_slice()
                } else if source[FACTION_ICON / 8] == hit {
                    b"icon"
                } else if source[ARROW / 8] == hit {
                    b"change"
                } else if source[BOOST / 8] == hit {
                    b"boost"
                } else {
                    b""
                };
                unsafe {
                    game_string::set_inline(out as *mut u8, body);
                    game_string::set_inline((out + game_string::OBJECT) as *mut u8, b"details");
                }
            }
            out
        }
        let image = Image::new();
        image
            .u64(power::NO_ID, 0)
            .function(conditions::SCOPE.rva(), seed as *const ())
            .function(conditions::EVALUATE.rva(), matches as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), destroy as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ())
            .function(FORMAT.target().rva(), value as *const ())
            .function(power::CHECK.rva(), allowed as *const ())
            .function(HELP.rva(), tooltip as *const ());
        let actor = Tag(0x0100_0001_0047_4152);
        let ty = Object::new(TYPE_POWER + 8)
            .string(TYPE_KEY, "base")
            .string(OVERRIDE_KEY, "alt")
            .u64(OVERRIDE_TRIGGER, actor.0)
            .i32(TYPE_POWER, 1)
            .i32(TYPE_INDEX, 5);
        let entry = Object::new(ENTRY_NEXT + 8).u64(ENTRY_TYPE, ty.at() as u64).i32(ENTRY_INFLUENCE, 36_129);
        let country = Object::new(Country::RULING_FACTION + 8).u64(FACTIONS, entry.at() as u64).u64(Country::RULING_FACTION, entry.at() as u64);
        let capture = |actor, previous: i32| {
            entry.set(PREVIOUS, &previous.to_le_bytes());
            let mut p = Page::new(Window::Factions, actor);
            read(image.memory(), Country::from_addr(country.at()).unwrap(), &mut p).unwrap();
            p.rows.pop().unwrap()
        };
        let row = capture(actor, 36_128);
        assert_eq!(row.name.as_bytes(), b"new name");
        assert_eq!(row.detail.as_bytes(), b"new details");
        assert_eq!(row.sprite.as_bytes(), b"base");
        assert_eq!(row.value.as_bytes(), b"36.12");
        assert!(row.selected);
        assert_eq!(row.progress, 1);
        assert_eq!(row.choice.tooltip.as_bytes(), b"boost");
        assert_eq!(row.choice.command.unwrap().written.as_bytes(), br#"spend_power_command={ country="RAG" power={ data=5 category=23 skill=1 } }"#);
        for (field, label) in [(Field::FactionChange, b"change".as_slice()), (Field::FactionIcon, b"icon"), (Field::Influence, b"influence")] {
            let (_, tip) = row.tips.iter().find(|(key, _)| *key == field).unwrap();
            assert_eq!(tip.main.as_bytes(), label);
            assert_eq!(tip.delayed.as_bytes(), b"details");
        }
        country.set(Country::RULING_FACTION, &0u64.to_le_bytes());
        let alternate = capture(Tag(0x0100_0002_0041_5246), 36_130);
        assert_eq!(alternate.name.as_bytes(), b"base name");
        assert_eq!(alternate.detail.as_bytes(), b"base details");
        assert!(!alternate.selected);
        assert_eq!(alternate.progress, 2);
        entry.set(ENTRY_INFLUENCE, &100_000i32.to_le_bytes());
        ty.set(OVERRIDE_KEY + game_string::SIZE, &0u64.to_le_bytes());
        let full = capture(actor, 100_000);
        assert_eq!(full.name.as_bytes(), b"base name");
        assert_eq!(full.progress, 3);
        assert_eq!(full.value.as_bytes(), b"100.0");
    }
}
