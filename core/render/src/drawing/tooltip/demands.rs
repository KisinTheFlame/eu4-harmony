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
    objects::{gui::classes, GuiButton, GuiElement, InGameIdler},
    points::Point,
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

pub(super) fn mode_point() -> Point {
    Point::keep(0xe9880, "8b 41 10 c3", "map mode list button identity").uses(&[MODE_ITEM])
}

pub(super) fn clear() {
    ACTIVE.remove(&());
}

fn key(target: Hover, held: HeldModifiers) -> DemandKey {
    let modifiers = Modifiers { ctrl: held.ctrl, shift: held.shift, alt: held.alt };
    DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::Hover { target, modifiers }))
}

fn resolve(m: &Memory, hit: DisplayedObjectId, lease: &PublicationLease<'_>, target: Hover) -> Result<SnapshotHover> {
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
        Hover::Control(name)
    };
    panels::with_active_lease(|lease| resolve(m, hit, lease, target)).unwrap_or(Ok(SnapshotHover::Dismiss))
}

pub(super) fn map(m: &Memory, pos: GameCursor) -> Result<SnapshotHover> {
    super::coordinator::leave_hover();
    let Some(idler) = InGameIdler::from_addr(panels::gui_idler_addr()) else {
        clear();
        return Ok(SnapshotHover::Dismiss);
    };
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
        resolve(m, DisplayedObjectId::NONE, lease, Hover::Map { target, mode: idler.mode(m)? })
    })
    .unwrap_or(Ok(SnapshotHover::Dismiss))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::{domain::ProvinceId, Tag};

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
        let map = |id, mode| Hover::Map { target: MapTarget::Province(ProvinceId::new(id).unwrap()), mode };
        let a = register(map(183, 1), false);
        assert_eq!(a, register(map(183, 1), false));
        let b = register(map(183, 2), false);
        let c = register(map(183, 2), true);
        let d = register(map(184, 2), true);
        let hud = || Hover::Control(GameText::from_bytes("minimap").unwrap());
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
}
