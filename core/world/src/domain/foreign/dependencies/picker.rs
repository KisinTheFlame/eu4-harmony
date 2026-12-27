//! The native picker holds a command while the player chooses a row. Publish
//! each row's command fields and preview instead. Recheck the same choice
//! against the current relationship before posting an order.
use super::super::{subjects::Interaction as Definition, Order};
use super::*;
use crate::commands::NativeCommand;
use eu4_harmony_core_native::{containers, game_heap, objects::CasusBelli};

const THIRD_PARTY: usize = 0x60;
const CONTENT_KEY: usize = 0x70;
const SUBJECT_DATABASE: usize = 0x233ffd8;
const TYPES: usize = 0x40;
const SELECTABLE: usize = 0x15f;
const WAR_SHIFT: usize = 4;
const CB: usize = 8;
const CB_INDEX: usize = 0x10;
const UPGRADE_DATA: usize = 0x48;
const UPGRADE_COUNT: usize = 0x54;
const UPGRADE_SIZE: usize = 0x428;
const UPGRADE_KEY: usize = 0x10;
const UPGRADE_NAME: usize = 0x30;
const LIMIT: usize = 4096;

static WARS: CheckedCall<2> = CheckedCall::direct(0x13bfaae, "e8 3d a0 74 ff", "Eligible colonial war targets and causes");
static UPGRADES: CheckedCall<0> = CheckedCall::direct(0x13c004e, "e8 7d 71 76 ff", "Subject upgrade definitions");
static HAS: CheckedCall<2> = CheckedCall::direct(0x13c00af, "e8 ac 79 01 ff", "Subject already has upgrade");
static ALLOWED: CheckedCall<4> = CheckedCall::direct(0x13c00c9, "e8 d2 53 76 ff", "Subject upgrade requirements");
static PRICE: CheckedCall<4> = CheckedCall::direct(0x13c00e8, "e8 a3 5c 76 ff", "Subject upgrade cost");
static TYPE_SUMMARY: CheckedCall<2> = CheckedCall::direct(0x13be6fb, "e8 f0 2f 76 ff", "Colonial type summary tooltip");
static TYPE_MODIFIERS: CheckedCall<3> = CheckedCall::direct(0x13be791, "e8 ba 30 76 ff", "Colonial type modifier tooltip");
static UPGRADE_AVAILABILITY: CheckedCall<4> = CheckedCall::direct(0x13be93d, "e8 ae 70 76 ff", "Subject upgrade hover availability");
static UPGRADE_MODIFIERS: CheckedCall<4> = CheckedCall::direct(0x13be9f8, "e8 93 80 76 ff", "Subject upgrade modifier tooltip");
static SET_KEY: CheckedCall<3> = CheckedCall::direct(0x13be5a5, "e8 66 6b cd fe", "Assign a subject interaction key");

pub(super) fn points() -> Vec<Point> {
    vec![
        WARS.point(),
        UPGRADES.point(),
        HAS.point(),
        ALLOWED.point(),
        PRICE.point(),
        TYPE_SUMMARY.point(),
        TYPE_MODIFIERS.point(),
        UPGRADE_AVAILABILITY.point(),
        UPGRADE_MODIFIERS.point(),
        SET_KEY.point(),
        Point::keep(0xaf389b, "c7 43 44 d8 31 00 00", "Subject command token"),
        Point::keep(0x13be50c, "89 42 68 48 8b 51 08 48 8b 41 14 48 89 42 60", "Colonial war command fields").uses(&[COMMAND_INDEX, THIRD_PARTY]),
        Point::keep(0x13be83b, "48 8d 48 70", "Subject choice content key").uses(&[CONTENT_KEY]),
        Point::keep(0xb0fafd, "48 8b 43 58 48 c1 e8 30 45 33 c9 45 33 c0 3c 01", "Colony customization tooltip"),
        Point::keep(0x13bfabf, "4d 2b e7 49 c1 fc 04", "Colonial war entry size").uses(&[WAR_SHIFT]),
        Point::keep(0x13bfad6, "49 8b 1c c7 48 89 5d 77 4d 8b 6c c7 08", "Colonial target and casus belli").uses(&[CB]),
        Point::keep(0x13bfb4c, "49 8d 55 18", "Colonial casus belli name").uses(&[CasusBelli::KEY]),
        Point::keep(0x13bfbc4, "41 8b 55 10", "Colonial casus belli index").uses(&[CB_INDEX]),
        Point::keep(0x13bfe7a, "48 8b 0d 57 01 f8 00 48 8b 59 40 4c 8b 61 48", "Subject type vector").uses(&[SUBJECT_DATABASE, TYPES, TYPES + 8]),
        Point::keep(0x13bfe9c, "80 be 5f 01 00 00 00", "Colonial type selection flag").uses(&[SELECTABLE]),
        Point::keep(0x13bfee5, "48 8d 56 10", "Colonial type key").uses(&[SubjectType::KEY]),
        Point::keep(0x13c0053, "4c 8b 70 48 48 63 40 54 48 69 c0 28 04 00 00", "Inline subject upgrades").uses(&[UPGRADE_DATA, UPGRADE_COUNT, UPGRADE_SIZE]),
        Point::keep(0x13c0107, "8b 81 b0 0b 00 00 39 45 67", "Compare upgrade price with treasury").uses(&[Country::TREASURY]),
        Point::keep(0x13c014f, "49 8d 56 30", "Localized subject upgrade name").uses(&[UPGRADE_NAME]),
        Point::keep(0x13be81c, "48 83 c2 10", "Subject upgrade key").uses(&[UPGRADE_KEY]),
        Point::keep(0x13be80b, "38 41 18 0f 95 c0 89 42 68", "Rescinding sets index one").uses(&[COMMAND_INDEX]),
        Point::method(0x1ce6ea0, FOR_OVERLORD, 0x9751b0, "Leviathan enables colonial type changes"),
        Point::method(0x1ce6ee8, FOR_OVERLORD, 0x9751b0, "Leviathan enables subject upgrades"),
        Point::method(0x1ce6900, FOR_OVERLORD, 0xaf61b0, "Dharma enables subject customization"),
        Point::method(0x1ce6b88, FOR_OVERLORD, 0xaf61b0, "Dharma enables colonial wars"),
        Point::keep(0xaf61b0, "48 83 ec 28 80 3d 85 9d 84 01 00 74 09", "Dharma subject interaction check"),
        Point::keep(0x9751b0, "48 83 ec 28 80 3d 8d ad 9c 01 00 74 09", "Leviathan subject interaction check"),
        Point::method(0x1ce6ea0, CONDITIONS, 0xaf7c30, "Colonial type conditions"),
        Point::method(0x1ce6ee8, CONDITIONS, 0xaf8ee0, "Subject upgrade conditions"),
        Point::method(0x1ce6b88, CONDITIONS, 0xb096c0, "Colonial war conditions"),
        Point::method(0x1ce6ea0, DESCRIPTION, 0xaf89e0, "Colonial type description"),
        Point::method(0x1ce6ee8, DESCRIPTION, 0xaf90a0, "Subject upgrade description"),
        Point::method(0x1ce6b88, DESCRIPTION, 0xb09dd0, "Colonial war description"),
        Point::method(0x1ce6900, DESCRIPTION, 0xb0fad0, "Customize subject description"),
    ]
}

fn definition(key: &str) -> GResult<&'static Definition> {
    INTERACTIONS.iter().find(|i| i.key == key).ok_or_else(|| "unknown subject interaction".to_string().into())
}

pub(super) fn customize(m: &Memory, kind: SubjectType, actor: Tag, tag: Tag) -> GResult<Option<GameText>> {
    let interaction = object(m, definition("customize_subject")?)?;
    if !offered_for_type(m, actor, interaction, || Ok(Some(kind)))? {
        return Ok(None);
    }
    local(m, if tag.kind() == 1 { c"CUSTOMIZE_SUBJECT_LIGHT" } else { c"CUSTOMIZE_SUBJECT" }).map(Some)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubjectOption {
    pub name: GameText,
    pub description: GameText,
    pub tooltip: GameText,
    pub delayed_tooltip: GameText,
    pub enabled: bool,
    pub command: Option<Command>,
}

impl SubjectOption {
    pub(super) fn bytes(&self) -> usize {
        len(&self.name) + len(&self.description) + len(&self.tooltip) + len(&self.delayed_tooltip) + self.command.as_ref().map_or(0, Command::bytes)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::domain::foreign) enum Selection {
    War { target: Tag, cb: i32 },
    Change { from: GameText, to: GameText },
    Upgrade { key: GameText, rescind: bool },
}

impl Selection {
    pub(in crate::domain::foreign) fn bytes(&self) -> usize {
        match self {
            Self::War { .. } => 0,
            Self::Change { from, to } => len(from) + len(to),
            Self::Upgrade { key, .. } => len(key),
        }
    }

    fn interaction(&self) -> &'static str {
        match self {
            Self::War { .. } => "start_colonial_war",
            Self::Change { .. } => "change_colonial_type",
            Self::Upgrade { .. } => "upgrade_subject_type",
        }
    }

    // MAKE initializes the string empty and the index to -1.
    fn apply(&self, m: &Memory, at: usize) -> GResult<()> {
        let key = match self {
            Self::War { target, cb } => {
                m.write(at + THIRD_PARTY, &target.0.to_le_bytes())?;
                m.write(at + COMMAND_INDEX, &cb.to_le_bytes())?;
                return Ok(());
            }
            Self::Change { to, .. } => to,
            Self::Upgrade { key, rescind } => {
                m.write(at + COMMAND_INDEX, &i32::from(*rescind).to_le_bytes())?;
                key
            }
        };
        SET_KEY.target().call(m, [at + CONTENT_KEY, key.as_bytes().as_ptr() as usize, len(key)])?;
        Ok(())
    }
}

struct Candidate {
    name: GameText,
    tip: Tip,
    enabled: bool,
    selection: Selection,
}

fn upgrade_tip(m: &Memory, item: usize, tag: Tag, player: Tag, price: i32, rescind: bool) -> GResult<Tip> {
    use crate::economy::{localized, Value};
    let description = |key: &CStr| {
        let localized_upgrade = game_string::localized(m, game_string::text_address(m, item + UPGRADE_KEY)?)?;
        let cost_ducats = price / 1000;
        localized(m, key, [(c"SUBJECTTYPEUPGRADE", Value::Text(&localized_upgrade)), (c"COST", Value::Integer(cost_ducats))])
    };
    if rescind {
        return Ok(Tip::new(description(c"RESCIND_UPGRADE_SUBJECT_TYPE_SPECIFIC_DESC")?, GameText::empty()));
    }
    let (ok, mut main) = game_string::written(m, |out| UPGRADE_AVAILABILITY.target().call(m, [item, tag.0 as usize, player.0 as usize, out]))?;
    if ok as u8 != 0 {
        main.extend_from_slice(description(c"UPGRADE_SUBJECT_TYPE_SPECIFIC_DESC")?.as_bytes());
    }
    let delayed = written(m, |out| UPGRADE_MODIFIERS.target().call(m, [item, out, tag.0 as usize, player.0 as usize]))?;
    Ok(Tip::new(text(main)?, delayed))
}

// Rechecking a command needs the same choices, without evaluating hover text.
fn candidates(m: &Memory, ctx: &Ctx, tag: Tag, i: &Definition, at: usize, include_tooltips: bool) -> GResult<Vec<Candidate>> {
    let c = country(m, ctx, tag)?;
    let mut result = Vec::new();
    match i.key {
        "start_colonial_war" => {
            let mut vector = [0usize; 3];
            let output = vector.as_mut_ptr() as usize;
            let read = (|| -> GResult<()> {
                WARS.target().call(m, [output, at])?;
                for entry in containers::entries(m, output, 1 << WAR_SHIFT, LIMIT)? {
                    let target = Tag(m.u64(entry)?);
                    let kind = m.ptr(entry + CB)?;
                    let cb = m.i32(kind + CB_INDEX)?;
                    let title = name(m, country(m, ctx, target)?)?;
                    let cause = text(game_string::localized(m, game_string::text_address(m, kind + CasusBelli::KEY)?)?)?;
                    result.push(Candidate {
                        name: text([title.as_bytes(), b" ", cause.as_bytes()].concat())?,
                        tip: Tip::default(),
                        enabled: cb >= 0,
                        selection: Selection::War { target, cb },
                    });
                }
                Ok(())
            })();
            game_heap::free_vector(m, vector)?;
            read?;
        }
        "change_colonial_type" => {
            let current = functions::SUBJECT_TYPE.call(m, [c.addr()])?;
            let from = text(game_string::read(m, current + SubjectType::KEY)?)?;
            let database = m.ptr(m.at(SUBJECT_DATABASE))?;
            for kind in containers::pointers(m, database + TYPES, LIMIT)? {
                if kind == 0 || m.u8(kind + SELECTABLE)? == 0 {
                    continue;
                }
                let key = kind + SubjectType::KEY;
                let to = text(game_string::read(m, key)?)?;
                let localized_name = text(game_string::localized(m, game_string::text_address(m, key)?)?)?;
                let tip = if !include_tooltips {
                    Tip::default()
                } else if kind == current {
                    let line = localized(m, c"CANT_CHANGE_COLONIAL_TYPE_ALREADY_IS", &[(c"SUBJECTTYPE", localized_name.as_bytes())])?;
                    Tip::new(text([b"\xa7R- ".as_slice(), line.as_bytes(), b"\xa7!\n"].concat())?, GameText::empty())
                } else {
                    Tip::new(
                        written(m, |out| TYPE_SUMMARY.target().call(m, [kind, out]))?,
                        written(m, |out| TYPE_MODIFIERS.target().call(m, [kind, out, tag.0 as usize]))?,
                    )
                };
                result.push(Candidate {
                    name: localized_name,
                    tip,
                    enabled: kind != current && !to.is_empty(),
                    selection: Selection::Change { from: from.clone(), to },
                });
            }
        }
        "upgrade_subject_type" => {
            let database = UPGRADES.target().call(m, [])?;
            let first = m.ptr(database + UPGRADE_DATA)?;
            let count = containers::bounded(m.i32(database + UPGRADE_COUNT)?, LIMIT)?;
            let treasury = ctx.country.treasury(m)?;
            for index in 0..count {
                let item = first + UPGRADE_SIZE * index;
                let rescind = HAS.target().call(m, [c.addr(), item])? as u8 != 0;
                let mut price = 0i32;
                PRICE.target().call(m, [item, std::ptr::addr_of_mut!(price) as usize, tag.0 as usize, ctx.player.0 as usize])?;
                let enabled = rescind || (ALLOWED.target().call(m, [item, tag.0 as usize, ctx.player.0 as usize, 0])? as u8 != 0 && price <= treasury);
                let mut name = text(game_string::read(m, item + UPGRADE_NAME)?)?;
                if rescind {
                    name = localized(m, c"RESCIND_UPGRADE_SUBJECT_TYPE_NAME", &[(c"SUBJECTTYPEUPGRADE", name.as_bytes())])?;
                }
                let key = text(game_string::read(m, item + UPGRADE_KEY)?)?;
                result.push(Candidate {
                    name,
                    tip: if include_tooltips { upgrade_tip(m, item, tag, ctx.player, price, rescind)? } else { Tip::default() },
                    enabled: enabled && !key.is_empty(),
                    selection: Selection::Upgrade { key, rescind },
                });
            }
        }
        _ => return Err("unknown subject picker".to_string().into()),
    }
    Ok(result)
}

pub(super) fn read(m: &Memory, ctx: &Ctx, tag: Tag, i: &Definition, at: usize) -> GResult<Box<[SubjectOption]>> {
    let interaction = object(m, i)?;
    candidates(m, ctx, tag, i, at, true)?
        .into_iter()
        .map(|candidate| {
            let Candidate { name, tip, enabled, selection } = candidate;
            let mut row = SubjectOption { name, description: GameText::empty(), tooltip: tip.main, delayed_tooltip: tip.delayed, enabled, command: None };
            if enabled {
                with_command(m, ctx.player, tag, interaction, |preview| {
                    selection.apply(m, preview)?;
                    row.description = description(m, interaction, preview)?;
                    if CHECK.call(m, [preview, 0])? as u8 != 0 {
                        row.command = Some(Command { actor: ctx.player, subject: Some(tag), order: Order::SubjectChoice(Box::new(selection)) });
                    }
                    Ok(())
                })?;
            }
            Ok(row)
        })
        .collect()
}

pub(in crate::domain::foreign) fn build<'m>(m: &'m Memory, ctx: &Ctx, tag: Tag, selection: &Selection) -> GResult<Option<NativeCommand<'m>>> {
    let i = definition(selection.interaction())?;
    let interaction = object(m, i)?;
    let subject = country(m, ctx, tag)?;
    if !offered(m, ctx, subject, interaction)? {
        return Ok(None);
    }
    let mut at = 0;
    let order = NativeCommand::construct(m, SIZE, |storage| {
        at = storage;
        MAKE.call(m, [storage, interaction, ctx.player.0 as usize, tag.0 as usize])
    })?;
    if CHECK.call(m, [at, 0])? as u8 == 0 || !candidates(m, ctx, tag, i, at, false)?.iter().any(|entry| entry.enabled && entry.selection == *selection) {
        return Ok(None);
    }
    selection.apply(m, at)?;
    Ok((CHECK.call(m, [at, 0])? as u8 != 0).then_some(order))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn upgrade_hover_keeps_requirements_and_only_rescission_omits_modifiers() {
        extern "C" fn available(_: usize, subject: usize, actor: usize, out: *mut u8) -> usize {
            unsafe { game_string::set_inline(out, b"check ") };
            // The game tests AL. The upper bytes can still hold a pointer.
            0x100 | usize::from(subject == 2 && actor == 1)
        }
        extern "C" fn modifiers(_: usize, out: *mut u8, subject: usize, actor: usize) -> usize {
            unsafe { game_string::set_inline(out, &[subject as u8, actor as u8]) };
            out as usize
        }
        extern "C" fn localize(out: *mut u8, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            let key = unsafe { CStr::from_ptr(key) };
            let value: &[u8] = match key {
                k if k == c"UPGRADE_SUBJECT_TYPE_SPECIFIC_DESC" => b"buy",
                k if k == c"RESCIND_UPGRADE_SUBJECT_TYPE_SPECIFIC_DESC" => b"rescind",
                _ => b"name",
            };
            unsafe { game_string::set_inline(out, value) };
            out as usize
        }
        extern "C" fn unused(_: usize) {}
        let image = Image::new();
        image
            .function(UPGRADE_AVAILABILITY.target().rva(), available as *const ())
            .function(UPGRADE_MODIFIERS.target().rva(), modifiers as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ());
        let item = Object::new(UPGRADE_SIZE).string(UPGRADE_KEY, "upgrade");
        let tip = |tag, rescind| upgrade_tip(image.memory(), item.at(), Tag(tag), Tag(1), 125_900, rescind).unwrap();
        assert_eq!(tip(2, false), Tip::new(text("check buy").unwrap(), text([2, 1]).unwrap()));
        assert_eq!(tip(3, false), Tip::new(text("check ").unwrap(), text([3, 1]).unwrap()));
        assert_eq!(tip(2, true), Tip::new(text("rescind").unwrap(), GameText::empty()));
    }

    #[test]
    fn command_fields_distinguish_target_cb_type_and_upgrade_mode() {
        extern "C" fn assign(out: *mut u8, key: *const u8, length: usize) -> usize {
            // The test command has an empty inline string and short keys.
            unsafe { game_string::set_inline(out, std::slice::from_raw_parts(key, length)) };
            out as usize
        }
        let image = Image::new();
        image.function(SET_KEY.target().rva(), assign as *const ());
        let m = image.memory();
        let target = Tag(u64::from_le_bytes(*b"C01\0\x04\0\x01\x01"));
        let empty = Tag::NONE;
        let verify = |selection: Selection, token, third: Tag, index, key: &[u8]| {
            let command = Object::new(SIZE).u64(THIRD_PARTY, empty.0).i32(COMMAND_INDEX, -1).string(CONTENT_KEY, "");
            assert_eq!(definition(selection.interaction()).unwrap().token, token);
            selection.apply(m, command.at()).unwrap();
            assert_eq!(m.u64(command.at() + THIRD_PARTY).unwrap(), third.0);
            assert_eq!(m.i32(command.at() + COMMAND_INDEX).unwrap(), index);
            assert_eq!(game_string::read(m, command.at() + CONTENT_KEY).unwrap(), key);
        };
        verify(Selection::War { target, cb: 23 }, 0x3226, target, 23, b"");
        verify(Selection::Change { from: text("crown").unwrap(), to: text("self_governing").unwrap() }, 0x3bb4, empty, -1, b"self_governing");
        for (rescind, index) in [(false, 0), (true, 1)] {
            verify(Selection::Upgrade { key: text("custom_upgrade").unwrap(), rescind }, 0x3bb9, empty, index, b"custom_upgrade");
        }
    }

    #[test]
    fn a_customization_button_depends_on_dlc_subject_type_and_tag() {
        extern "C" fn available(_: usize, actor: usize) -> usize {
            usize::from(actor == 1)
        }
        extern "C" fn allows(kind: usize, _: usize) -> usize {
            usize::from(unsafe { *(kind as *const u8) } != 0)
        }
        extern "C" fn localize(out: *mut u8, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            let key = unsafe { CStr::from_ptr(key) };
            let value: &[u8] = if key == c"CUSTOMIZE_SUBJECT_LIGHT" {
                b"light"
            } else if key == c"CUSTOMIZE_SUBJECT" {
                b"full"
            } else {
                b"unknown"
            };
            unsafe { game_string::set_inline(out, value) };
            out as usize
        }
        extern "C" fn destroy(_: usize) {}
        let image = Image::new();
        let m = image.memory();
        let i = definition("customize_subject").unwrap();
        image
            .u64(i.object, m.at(i.class) as u64)
            .i32(i.object + 8, i.token as i32)
            .u64(i.class + FOR_OVERLORD, available as *const () as u64)
            .function(TYPE_ALLOWS.rva(), allows as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let data = Object::new(8);
        let kind = SubjectType::from_addr(data.at()).unwrap();
        let colony = Tag(0x0101_0002_0031_3043);
        let client = Tag(0x0102_0003_0031_304b);
        assert!(customize(m, kind, Tag(1), colony).unwrap().is_none());
        data.set(0, &[1]);
        assert!(customize(m, kind, Tag(2), colony).unwrap().is_none());
        assert_eq!(customize(m, kind, Tag(1), colony).unwrap().unwrap().as_bytes(), b"light");
        assert_eq!(customize(m, kind, Tag(1), client).unwrap().unwrap().as_bytes(), b"full");
    }
}
