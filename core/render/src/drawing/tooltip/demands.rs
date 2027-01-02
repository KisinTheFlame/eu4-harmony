//! The precise hit supplies geometry only. The owner is stable across
//! movement within a province and changes lifetime with the logical key.
use super::routing::{modifiers, SnapshotHover};
use crate::{
    drawing::{
        meshes::picking,
        panels::{self, page_demand::PageDemands, DisplayedObjectId},
        publication::*,
    },
    input::GameCursor,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{gui::classes, Camera, GuiButton, GuiElement, GuiWindow, InGameIdler},
    points::{GameFunction, Point},
};
use eu4_harmony_core_world::{
    domain::{
        dialogs::{Hover, MapTarget, Modifiers, Query, Snapshot},
        MapUnitKind,
    },
    economy::GameText,
};

static ACTIVE: PageDemands<()> = PageDemands::new();
const MODE_ITEM: usize = 0x10;

const OVERLAY_WINDOW: usize = 0x38;
const MAIN_HASH: usize = 0x70;
const DELAYED_HASH: usize = 0x78;
const BUTTON_MENU: GameFunction<0> = GameFunction::at(0x14ef4a0);
const MENU_MAIN: GameFunction<3> = GameFunction::at(0x14ef280);
const MENU_DELAYED: GameFunction<3> = GameFunction::at(0x14ef320);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xe9880, "8b 41 10 c3", "map mode list button identity").uses(&[MODE_ITEM]),
        Point::keep(0x81f113, "48 8b 86 00 12 00 00 80 b8 f4 06 00 00 00", "Camera motion suppresses map tooltips")
            .uses(&[InGameIdler::CAMERA, Camera::MOVING]),
        Point::keep(0x81f127, "48 8b 86 78 16 00 00 48 8b 48 38 80 b9 f5 00 00 00 00", "Open ledger suppresses map tooltips").uses(&[
            InGameIdler::OVERLAY,
            OVERLAY_WINDOW,
            GuiWindow::OPEN,
        ]),
        Point::keep(0xb81ca8, "48 8d 4f 38 e8 2f 3a 51 ff", "Shield tooltip tag").uses(&[GuiElement::TOOLTIP_TAG]),
        Point::keep(0x155b830, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 4c 8b 8a b0 00 00 00", "GUI element definition tooltip hashes")
            .uses(&[GuiElement::DEFINITION]),
        Point::keep(0x155b853, "49 8b 51 70", "Main tooltip hash").uses(&[MAIN_HASH]),
        Point::keep(0x155b85c, "48 8b 0d bd c2 df 00 48 8b 09 e8 c5 f7 19 00", "Definition tooltip localisation lookup")
            .uses(const { &[game_string::LOCALISATION, game_string::FIND_TEXT.rva()] }),
        Point::keep(0x155b88f, "49 8b 51 78", "Delayed tooltip hash").uses(&[DELAYED_HASH]),
        Point::keep(BUTTON_MENU, "48 83 ec 28 48 8b 05 4d a0 e5 00 48 85 c0 75 1f", "Button menu"),
        Point::keep(MENU_MAIN, "40 53 48 83 ec 20 48 8b 81 88 00 00 00 48 8b da", "Button menu tooltip"),
        Point::keep(MENU_DELAYED, "40 53 48 83 ec 20 48 8b 81 88 00 00 00 48 8b da", "Button menu delayed tooltip"),
    ]
}

#[cfg(feature = "dev")]
pub(super) fn is_settled() -> bool {
    panels::with_active_lease(|lease| !ACTIVE.awaiting_publication(&(), lease)).unwrap_or(true)
}

fn definition(m: &Memory, hit: DisplayedObjectId, name: GameText) -> Result<Hover> {
    let at = hit.addr();
    let tag = game_string::read(m, at + GuiElement::TOOLTIP_TAG)?;
    if tag == b"DefaultShieldTooltip" && super::mounts_button_shortcut_method(m, hit)? {
        let index = m.i32(at + GuiButton::INDEX)?;
        if index != 0 {
            return Ok(Hover::Shield { index });
        }
    }
    let copied = |raw| GameText::from_vec(raw).map_err(|_| "control tooltip too long".to_string());
    if tag == b"ButtonMenuButton" && m.base != 0 {
        let menu = BUTTON_MENU.call(m, [])?;
        if menu != 0 {
            let get = |f: GameFunction<3>| copied(game_string::written(m, |out| f.call(m, [menu, out, at]))?.1);
            return Ok(Hover::Control { name: GameText::empty(), def_main: get(MENU_MAIN)?, def_delayed: get(MENU_DELAYED)? });
        }
    }
    let def = m.ptr(at + GuiElement::DEFINITION)?;
    let get = |offset: usize| {
        if def == 0 || m.base == 0 {
            return Ok(GameText::empty());
        }
        copied(game_string::unformatted_hash(m, m.u64(def + offset)?)?)
    };
    Ok(Hover::Control { name, def_main: get(MAIN_HASH)?, def_delayed: get(DELAYED_HASH)? })
}

pub(super) fn clear() {
    ACTIVE.remove(&());
}

fn key(target: Hover, held: HeldModifiers) -> DemandKey {
    let modifiers = Modifiers { ctrl: held.ctrl, shift: held.shift, alt: held.alt };
    DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::Hover { target, modifiers }))
}

fn resolve(m: &Memory, hit: DisplayedObjectId, lease: &panels::PublicationLease<'_>, target: Hover) -> Result<SnapshotHover> {
    if ACTIVE.request((), lease.root(), key(target, modifiers())).is_err() {
        clear();
        return Ok(SnapshotHover::Dismiss);
    }
    let Some(ResolvedDemand::Dialogs(data)) = ACTIVE.read(&(), lease) else {
        // Holding the previous hit's text here could show a different province;
        // report `Pending` while awaiting publication so the prior tooltip hides
        // without discarding its active fade clock.
        return Ok(if ACTIVE.awaiting_publication(&(), lease) { SnapshotHover::Pending } else { SnapshotHover::Dismiss });
    };
    let Snapshot::Hover { main, delayed } = data.as_ref() else { return Ok(SnapshotHover::Dismiss) };
    if main.as_bytes().is_empty() && delayed.as_bytes().is_empty() && super::routing::read_element_shortcut_key(m, hit)?.is_empty() {
        return Ok(SnapshotHover::Dismiss);
    }
    Ok(SnapshotHover::Ready(HoverContent::new(main.clone(), delayed.clone()).into()))
}

pub(super) fn control(m: &Memory, hit: DisplayedObjectId) -> Result<SnapshotHover> {
    let ptr = m.call(m.vslot(hit.addr(), GuiElement::NAME)?, &[hit.addr()])?;
    let name = if ptr == 0 || m.u64(ptr + game_string::SIZE)? > 256 {
        GameText::empty()
    } else {
        GameText::from_vec(game_string::read(m, ptr)?).map_err(|_| "control name too long")?
    };
    let target = if name.as_bytes() == b"mapmode_button" {
        Hover::Mode { number: m.i32(hit.addr() + MODE_ITEM)?, shortcut: false }
    } else if name.as_bytes().starts_with(b"custom_mapmode_") && m.ptr(hit.addr())? == m.at(classes::BUTTON) {
        Hover::Mode { number: m.i32(hit.addr() + GuiButton::INDEX)?, shortcut: true }
    } else {
        definition(m, hit, name)?
    };
    panels::with_active_lease(|lease| resolve(m, hit, lease, target)).unwrap_or(Ok(SnapshotHover::Dismiss))
}

pub(super) fn map(m: &Memory, pos: GameCursor) -> Result<SnapshotHover> {
    super::coordinator::leave_hover();
    let Some(idler) = InGameIdler::from_addr(panels::gui_idler_addr()) else {
        clear();
        return Ok(SnapshotHover::Dismiss);
    };
    if idler.camera(m)?.is_some_and(|cam| cam.moving(m).unwrap_or(false)) {
        clear();
        return Ok(SnapshotHover::Dismiss);
    }
    let overlay = idler.overlay(m)?;
    if overlay != 0 {
        let window = m.ptr(overlay + OVERLAY_WINDOW)?;
        if window != 0 && m.u8(window + GuiWindow::OPEN)? != 0 {
            clear();
            return Ok(SnapshotHover::Dismiss);
        }
    }
    panels::with_active_lease(|lease| {
        let hits = picking::hits(m, idler.addr(), pos, pos, false, lease)?;
        let stack = hits.and_then(|hits| lease.map_units().iter().find(|u| hits.contains(&u.id)));
        let target = if let Some(u) = stack {
            MapTarget::Stack { province: u.province, unit: u.id.id, fleet: u.id.kind == MapUnitKind::Navy }
        } else if let Some(id) = picking::province(m, idler.addr(), pos)? {
            MapTarget::Province(id)
        } else {
            clear();
            return Ok(SnapshotHover::Dismiss);
        };
        let selected = crate::drawing::interaction::gui_selected_units(lease).first().copied();
        resolve(m, DisplayedObjectId::NONE, lease, Hover::Map { target, mode: idler.mode(m)?, selected })
    })
    .unwrap_or(Ok(SnapshotHover::Dismiss))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::{domain::ProvinceId, Tag};

    #[test]
    fn definition_copies_both_hashes_and_shields_use_the_signed_index() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn find(table: usize, hash: usize) -> usize {
            match (table, hash) {
                (42, 0x100000001) => c"main".as_ptr() as usize,
                (42, 2) => c"later".as_ptr() as usize,
                _ => 0,
            }
        }
        let image = Image::new();
        let m = image.memory();
        let loc = Object::new(8).u64(0, 42);
        image.u64(game_string::LOCALISATION, loc.at() as u64).function(game_string::FIND_TEXT.rva(), find as *const ());
        let def = Object::new(0x80).u64(MAIN_HASH, 0x100000001).u64(DELAYED_HASH, 2);
        let button = Object::new(0x148).u64(0, m.at(classes::BUTTON) as u64).points_to(GuiElement::DEFINITION, def);
        let hit = DisplayedObjectId::from_addr(button.at());
        let name = GameText::from_bytes("next").unwrap();
        let tip = definition(m, hit, name.clone()).unwrap();
        assert_eq!(tip, Hover::Control { name, def_main: GameText::from_bytes("main").unwrap(), def_delayed: GameText::from_bytes("later").unwrap() });
        let tag = b"DefaultShieldTooltip";
        let _button = button
            .u64(GuiElement::TOOLTIP_TAG, tag.as_ptr() as u64)
            .u64(GuiElement::TOOLTIP_TAG + game_string::SIZE, tag.len() as u64)
            .u64(GuiElement::TOOLTIP_TAG + game_string::CAPACITY, tag.len() as u64)
            .i32(GuiButton::INDEX, -3);
        assert_eq!(definition(m, hit, GameText::empty()).unwrap(), Hover::Shield { index: -3 });
    }

    // The game path selection lasts for the entire process.
    #[cfg(feature = "dev")]
    #[test]
    fn game_path_does_not_probe_map_or_control_memory() {
        use eu4_harmony_core_native::{speed_up, test_image::Image};
        const CHILD: &str = "EU4_HARMONY_HOVER_REFERENCE_TEST";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("--exact")
                .arg(std::thread::current().name().unwrap())
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"), "{output:?}");
            return;
        }
        let _lock = panels::test_publication_lock();
        panels::world_executor().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        assert!(panels::uses_ordered_inputs());
        speed_up::init(&[&[&crate::drawing::SPEED_UP]], &["all".into()], &[]).unwrap();
        let image = Image::new();
        for hit in [DisplayedObjectId::NONE, DisplayedObjectId::from_addr(1)] {
            assert_eq!(super::super::routing::snapshot_hover(image.memory(), hit).unwrap(), SnapshotHover::Unmanaged);
        }
    }

    #[test]
    fn map_and_control_lifetimes_follow_identity_mode_and_modifiers() {
        let _lock = panels::test_publication_lock();
        let bus = panels::world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let owner = PageDemands::new();
        let register = |target, shift| owner.request((), root, key(target, HeldModifiers { shift, ctrl: false, alt: false })).unwrap();
        let map = |id, mode| Hover::Map { target: MapTarget::Province(ProvinceId::new(id).unwrap()), mode, selected: None };
        let a = register(map(183, 1), false);
        assert_eq!(a, register(map(183, 1), false));
        let b = register(map(183, 2), false);
        let c = register(map(183, 2), true);
        let d = register(map(184, 2), true);
        let hud = || Hover::Control { name: GameText::from_bytes("minimap").unwrap(), def_main: GameText::empty(), def_delayed: GameText::empty() };
        let e = register(hud(), true);
        assert_eq!(e, register(hud(), true));
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_ne!(c, d);
        assert_ne!(d, e);
        let mode = |number| Hover::Mode { number, shortcut: true };
        let first = register(mode(2), false);
        assert_eq!(first, register(mode(2), false));
        assert_ne!(first, register(mode(3), false));
        owner.reset();
        assert_ne!(e, register(hud(), true));
    }

    #[test]
    fn every_country_view_tab_button_has_a_verified_header_fallback_key() {
        for tab in panels::TABS {
            let name = tab.to_str().unwrap();
            let key = eu4_harmony_core_world::domain::dialogs::tab_fallback_key(name);
            assert!(key.is_some_and(|k| k.starts_with("HEADER_")), "missing HEADER_* fallback key for country view tab {name:?}: {key:?}");
        }
    }
}
