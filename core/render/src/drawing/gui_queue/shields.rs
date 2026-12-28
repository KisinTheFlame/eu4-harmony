//! The button stores a signed country index. Resolve it in the displayed
//! publication before opening a page or moving the camera.
use super::*;
use eu4_harmony_core_native::objects::{camera::functions::LOOK_AT_POSITION, GuiElement};
use eu4_harmony_core_world::{domain::dialogs::finder::Destination, Tag};

const SET: GameFunction<8> = GameFunction::at(0x10b44b0);
use eu4_harmony_core_native::objects::campaign::functions::REBEL_FACTIONS;
const OPEN_REBEL: GameFunction<2> = GameFunction::at(0x8214e0);
const HELPER: usize = 0x58;
const INDEX: usize = 0x1c0;
const IN_GAME: usize = 0x388;
fn active() -> bool {
    panels::uses_ordered_inputs() && panels::on_gui_thread()
}
fn enabled(has_player: bool, known: Option<bool>) -> bool {
    !has_player || known == Some(true)
}
fn setup(m: &Memory, button: usize, tag: Tag, clickable: usize) -> Result<()> {
    let idler = panels::gui_idler_addr();
    if idler == 0 {
        return Ok(());
    }
    let helper = m.ptr(idler + HELPER)?;
    if helper != 0 {
        SET.call(m, [helper, button, tag.0 as usize, clickable, clickable, clickable, 1, 0])?;
    }
    if clickable != 0
        && panels::with_interface_session(|p| enabled(p.player().has_player, p.countries().find_by_tag(tag).map(|c| c.known_to_viewer)), || false) != Some(true)
    {
        m.call(m.vslot(button, GuiElement::DISABLE_INPUT)?, &[button])?;
    }
    Ok(())
}

macro_rules! shield {
    ($name:ident,$native:literal,$done:literal) => {
        mid_hook! {
            $name(ctx) -> Native = $native, Done = $done => {
                let m = hooked_memory();
                ctx.rdi = m.u8(ctx.rsp() + 0xb0).unwrap_or_default() as usize;
                if !active() {
                    return Exit::Native;
                }
                if let Err(e) = setup(&m, ctx.rsi, Tag(ctx.rbx as u64), ctx.rdi) {
                    log_once!("drawing: shield unavailable: {e}");
                }
                Exit::Done
            }
        }
    };
}
shield!(FIRST, 0x10a2335, 0x10a2477);
shield!(SECOND, 0x10a2635, 0x10a2777);

#[derive(Debug, PartialEq, Eq)]
enum Target {
    Country(Tag),
    Capital(Destination),
    Rebel(usize),
}
fn target(index: i32, has_player: bool, country: Option<&panels::CountrySummary>) -> Option<Target> {
    if index < 0 {
        return has_player.then_some(Target::Rebel((!index) as usize));
    }
    let c = country.filter(|c| c.tag.normal() && i32::from(c.tag.index()) == index)?;
    if has_player {
        c.known_to_viewer.then_some(Target::Country(c.tag))
    } else {
        c.capital_position.map(Target::Capital)
    }
}
pub(in crate::drawing) fn follow(m: &Memory, button: usize) -> Result<()> {
    click(m, button)
}
fn click(m: &Memory, button: usize) -> Result<()> {
    let idler = panels::gui_idler_addr();
    if button == 0 || idler == 0 {
        return Ok(());
    }
    let index = m.call(m.vslot(button, INDEX)?, &[button])? as i32;
    if index == 0 {
        return Ok(());
    }
    let dest = panels::with_interface_session(
        |p| {
            let c = i16::try_from(index).ok().and_then(|i| p.countries().by_index(i));
            target(index, p.player().has_player, c)
        },
        || None,
    )
    .flatten();
    let Some(dest) = dest else { return Ok(()) };
    if !matches!(dest, Target::Capital(_)) && m.call(m.vslot(idler, IN_GAME)?, &[idler])? as u8 == 0 {
        return Ok(());
    }
    match dest {
        Target::Country(tag) => panels::open_diplomacy(m, idler, tag)?,
        Target::Capital(pos) => {
            LOOK_AT_POSITION.call(m, [idler, pos.x as usize, pos.y as usize])?;
        }
        Target::Rebel(i) => {
            let table = REBEL_FACTIONS.call(m, [])?;
            if table != 0 {
                let base = m.ptr(table + 0x10)?;
                if base != 0 && i < m.ptr(table + 0x18)?.saturating_sub(base) / 8 {
                    let entry = m.ptr(base + 8 * i)?;
                    if entry != 0 {
                        OPEN_REBEL.call(m, [idler, entry])?;
                    }
                }
            }
        }
    }
    Ok(())
}
replace_hook! {
    CLICK(ctx) => {
        if !active() {
            return Replace::Original;
        }
        if let Err(e) = click(&hooked_memory(), ctx.rdx) {
            log_once!("drawing: shield destination unavailable: {e}");
        }
        Replace::Return
    }
}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x10a232d, "0f b6 bc 24 b0 00 00 00", "First shield clickability", &FIRST),
        Point::mid_hook(0x10a262d, "0f b6 bc 24 b0 00 00 00", "Second shield clickability", &SECOND),
        Point::keep(0x10a2335, "4c 8b c3", "First shield tag"),
        Point::keep(0x10a2635, "4c 8b c3", "Second shield tag"),
        Point::keep(0x10a2477, "45 88 a6 e8 0a 00 00", "Store first shield state"),
        Point::keep(0x10a2777, "45 88 a6 e9 0a 00 00", "Store second shield state"),
        Point::keep(0x10a2361, "48 8b 49 58 e8 46 21 01 00", "Shield helper").uses(&[HELPER]),
        Point::keep(SET, "48 89 5c 24 08 48 89 74 24 10", "Set a shield button"),
        Point::keep(0x10a237a, "80 b8 84 74 00 00 00", "Player present").uses(&[0x7484]),
        Point::keep(
            0x10a23f4,
            "4c 8d 04 c9 49 8b 89 10 15 00 00 4a 8d 14 c1 4a 8b 4c c1 10 48 c1 e9 20 48 0f bf c9 4c 8d 04 49 48 8b 0a 48 8b 51 38 42 83 7c c2 14 00",
            "Diplomacy records by country",
        )
        .uses(&[0x1510, 0x10, 0x38, 0x14]),
        Point::keep(0x10a2436, "4c 8b 82 b0 14 00 00 41 f6 80 59 09 00 00 10", "Capital discovery guard").uses(&[0x14b0, 0x959]),
        Point::keep(0x10a244f, "49 8b 80 e0 05 00 00", "Discovery words").uses(&[0x5e0]),
        Point::keep(0x10a2471, "ff 90 70 02 00 00", "Disable shield").uses(&[GuiElement::DISABLE_INPUT]),
        Point::replace_hook(0x10b4720, "48 85 d2 0f 84 3e 02 00 00", "Follow a published shield", &CLICK),
        Point::keep(0x10b4737, "ff 90 c0 01 00 00", "Shield index").uses(&[INDEX]),
        Point::keep(0x10b487f, "ff 90 88 03 00 00", "Shield in-game check").uses(&[IN_GAME]),
        Point::keep(0x10b48e0, "4c 8b 40 10 48 8b 48 18", "Rebel definition range").uses(&[0x10, 0x18]),
        Point::keep(OPEN_REBEL, "48 89 5c 24 08 48 89 6c 24 10", "Show rebel definition"),
    ]
}
#[test]
fn shield_requires_the_published_country_and_viewer() {
    let tag = Tag(0x0100_0001_0041_5246);
    let pos = Destination { x: 10, y: 20 };
    let mut c = panels::CountrySummary {
        tag,
        interesting_to_viewer: false,
        known_to_viewer: false,
        great_power: false,
        capital_position: Some(pos),
        capital: panels::ProvinceId::new(1),
        overlord: None,
        owned_provinces: 1,
        prestige_milli: 0,
        treasury_milli: 0,
        adm_power: 0,
        dip_power: 0,
        mil_power: 0,
        war_taxes_raised: false,
    };
    assert!(!enabled(true, Some(c.known_to_viewer)));
    assert_eq!(target(1, true, Some(&c)), None);
    assert_eq!(target(1, false, Some(&c)), Some(Target::Capital(pos)));
    c.known_to_viewer = true;
    assert_eq!(target(1, true, Some(&c)), Some(Target::Country(tag)));
    assert_eq!(target(2, true, Some(&c)), None);
    assert_eq!(target(-2, true, None), Some(Target::Rebel(1)));
}
