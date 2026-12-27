//! The idler builds every hint root hidden before play. The missing frame
//! call (0x814b45) both tests world triggers and edits GUI-owned windows and
//! lists, so running the whole call on either thread would race the other.
use super::{
    key, live_window, panels, tooltips, DisplayedObjectId, GameText, GuiWindow, HostWindowId, HoverContent, InGameIdler, Memory, PageDemands, Point,
    PublicationLease, PublicationRoot, Query, ResolvedDemand, Result, Snapshot, WidgetPass,
};
use crate::drawing::{
    panels::{
        actions::ApplyOutcome,
        local_actions::{self, PublishedLocalAction},
    },
    SETTINGS,
};
use eu4_harmony_core_native::{
    containers, game_string,
    objects::{list, GuiElement},
    points::GameFunction,
};
use eu4_harmony_core_world::domain::mechanics::hints::{definitions, manager, Selection};
use std::{cell::RefCell, collections::BTreeMap, ffi::CStr};

const DISABLED: usize = 0x29;
const PENDING: usize = 0x88;
const MINIMIZED: usize = 0xb8;
const CURRENT_HINT: usize = 0xc0;
const ROOT: usize = 0x10;
const ANCHOR: usize = 0x58;
const POSITION_AT_ANCHOR: usize = 0x80;
const EXCLUDED: usize = 0x81;
const ANCHOR_POSITION: usize = 0xd8;
const MINIMAP_BLOCKS_HINTS: usize = 0x78c;
const LINKED_KEYS: usize = 0x338;
const LINKED_BUTTONS: usize = 0x350;
const HINTS_ENABLED_SETTING: usize = 0x254;
// Same pointer-list erase operation as the inlined removal at 0x1155d83.
const ERASE_NODE: GameFunction<2> = GameFunction::at(0xdf1a0);
pub const SELECT_HINTS: GameFunction<1> = GameFunction::at(0x1157490);
const SET_HINTS_ENABLED: GameFunction<2> = GameFunction::at(0x1156430);
const LOOKUP_HINT_KEY: GameFunction<2> = GameFunction::at(0x11576d0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1155ba1, "45 38 46 29", "Hints disabled").uses(&[DISABLED]),
        Point::keep(0x115644e, "88 90 54 02 00 00", "System setting for hints enabled").uses(&[HINTS_ENABLED_SETTING]),
        Point::keep(0x115590f, "49 8b 9e 88 00 00 00", "Pending automatic hints").uses(&[PENDING]),
        Point::keep(0x1155bb3, "49 8b 8e b8 00 00 00", "Minimized hint window").uses(&[MINIMIZED]),
        Point::keep(0x1155cf2, "41 89 9e c0 00 00 00", "Current hint index").uses(&[CURRENT_HINT]),
        Point::keep(0x1155846, "4c 8b 43 10 45 38 b8 f5 00 00 00", "Hint window open").uses(&[ROOT, GuiWindow::OPEN]),
        Point::keep(0x115588e, "48 8b 43 58", "Hint anchor").uses(&[ANCHOR]),
        Point::keep(0x1155897, "44 38 b8 c5 00 00 00", "Hint anchor visibility").uses(&[GuiElement::VISIBLE]),
        Point::keep(0x1154543, "80 bb 80 00 00 00 00", "Hint follows its anchor").uses(&[POSITION_AT_ANCHOR]),
        Point::keep(0x115454c, "48 8b 01 48 8d 54 24 30 ff 90 d8 00 00 00", "Hint anchor position").uses(&[ANCHOR_POSITION]),
        Point::keep(0x1155a0b, "41 80 bd 81 00 00 00 00", "Individual hint exclusion").uses(&[EXCLUDED]),
        Point::keep(0x1155b82, "48 8b 81 e0 10 00 00 48 85 c0 74 0a 83 b8 8c 07 00 00 00", "Minimap suppression of minimized hints")
            .uses(&[InGameIdler::MINIMAP, MINIMAP_BLOCKS_HINTS]),
        Point::keep(0x1155d83, "41 80 be 9c 00 00 00 00 74 06 c6 41 18 01", "Defer pending hint removal during iteration")
            .uses(&[PENDING + list::CHANGING, list::REMOVED]),
        Point::keep(ERASE_NODE, "40 53 48 83 ec 20 48 8b c2 48 8b d9 48 85 d2", "Erase a consumed hint list node"),
        Point::keep(SELECT_HINTS, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 57 48 83", "Toggle interactive hint selection mode"),
        Point::keep(SET_HINTS_ENABLED, "48 89 5c 24 08 57 48 83 ec 20 0f b6 c2 48 8b d9", "Synchronize hint manager enabled state and exclusions"),
        Point::keep(LOOKUP_HINT_KEY, "48 89 5c 24 08 57 48 83 ec 30 48 83 7a 18 10 48", "Look up linked hint definition by key"),
    ]
}

static DEMAND: PageDemands<()> = PageDemands::new();

struct HintActions {
    context: Option<PublicationRoot>,
    bindings: BTreeMap<(HostWindowId, DisplayedObjectId), PublishedLocalAction>,
}

thread_local! {
    static TIP_HOSTS: RefCell<Vec<HostWindowId>> = const { RefCell::new(Vec::new()) };
    static HINT_ACTIONS: RefCell<HintActions> = const { RefCell::new(HintActions { context: None, bindings: BTreeMap::new() }) };
}

fn retire_tips() {
    TIP_HOSTS.with_borrow_mut(|hosts| hosts.drain(..).for_each(tooltips::retire_host));
}

#[cfg(feature = "dev")]
pub(super) fn inspection_roots(m: &Memory) -> Result<Vec<usize>> {
    let mut roots = Vec::new();
    let owner = manager(m)?;
    if owner == 0 {
        return Ok(roots);
    }
    let minimized = m.ptr(owner + MINIMIZED)?;
    if live_window(m, minimized)? {
        roots.push(minimized);
    }
    for entry in definitions(m, owner)?.into_iter().filter(|&e| e != 0) {
        let root = m.ptr(entry + ROOT)?;
        if live_window(m, root)? {
            roots.push(root);
        }
    }
    Ok(roots)
}

pub(super) fn reset() {
    retire_tips();
    HINT_ACTIONS.with_borrow_mut(|state| {
        state.context = None;
        state.bindings.clear();
    });
    DEMAND.reset();
}

fn save_system_settings(m: &Memory) -> Result<()> {
    let settings = m.ptr(m.at(SETTINGS))?;
    if settings != 0 {
        crate::vsync::SAVE_SETTINGS.call(m, [settings])?;
    }
    Ok(())
}

fn ensure_binding(
    host: HostWindowId,
    button: DisplayedObjectId,
    context: PublicationRoot,
    action: impl Fn(&Memory, panels::IdlerId) -> Result<ApplyOutcome> + 'static,
) -> Result<()> {
    HINT_ACTIONS.with_borrow_mut(|state| {
        if !state.context.is_some_and(|c| c.same_context(&context)) {
            state.context = Some(context);
            state.bindings.clear();
        }
        if state.bindings.contains_key(&(host, button)) && panels::actions::published(button).is_some() {
            return Ok(());
        }
        let registered = local_actions::register(host, button, action).ok_or("hint button binding capacity")?;
        state.bindings.insert((host, button), registered);
        Ok(())
    })
}

fn bind_minimized_buttons(w: &WidgetPass, owner: usize, minimized: usize, context: PublicationRoot) -> Result<()> {
    let host = HostWindowId::from_addr(minimized);
    if let Some(btn) = w.button(minimized, c"hint_questionmark")? {
        ensure_binding(host, DisplayedObjectId::from_addr(btn.0), context, move |m, _| {
            if manager(m)? == owner && owner != 0 {
                SELECT_HINTS.call(m, [owner])?;
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    if let Some(btn) = w.button(minimized, c"hint_maximize")? {
        ensure_binding(host, DisplayedObjectId::from_addr(btn.0), context, move |m, _| {
            if manager(m)? != owner || owner == 0 || m.u8(owner + DISABLED)? != 0 {
                return Ok(ApplyOutcome::Handled);
            }
            let entries = definitions(m, owner)?;
            let idx = m.u32(owner + CURRENT_HINT)?;
            if let Some(&entry) = entries.get(idx as usize).filter(|&&e| e != 0) {
                let pass = WidgetPass::new(m, &panels::uses_ordered_inputs);
                show(&pass, owner, entry, idx)?;
                pass.window(minimized, false)?;
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    Ok(())
}

fn bind_open_hint_buttons(w: &WidgetPass, owner: usize, entry: usize, root: usize, minimized: usize, context: PublicationRoot) -> Result<()> {
    let host = HostWindowId::from_addr(root);
    if let Some(btn) = w.button(root, c"hint_questionmark")? {
        ensure_binding(host, DisplayedObjectId::from_addr(btn.0), context, move |m, _| {
            if manager(m)? == owner && owner != 0 {
                SELECT_HINTS.call(m, [owner])?;
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    if let Some(btn) = w.button(root, c"button_close")? {
        ensure_binding(host, DisplayedObjectId::from_addr(btn.0), context, move |m, _| {
            if live_window(m, root)? {
                WidgetPass::new(m, &panels::uses_ordered_inputs).window(root, false)?;
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    if let Some(btn) = w.button(root, c"hint_minimise")? {
        ensure_binding(host, DisplayedObjectId::from_addr(btn.0), context, move |m, idler| {
            let pass = WidgetPass::new(m, &panels::uses_ordered_inputs);
            if live_window(m, root)? {
                pass.window(root, false)?;
            }
            if manager(m)? == owner && live_window(m, minimized)? && m.u8(owner + DISABLED)? == 0 {
                let minimap = m.ptr(idler.addr() + InGameIdler::MINIMAP)?;
                if minimap == 0 || m.i32(minimap + MINIMAP_BLOCKS_HINTS)? == 0 {
                    pass.window(minimized, true)?;
                }
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    if let Some(btn) = w.button(root, c"disable_hints")? {
        ensure_binding(host, DisplayedObjectId::from_addr(btn.0), context, move |m, _| {
            if manager(m)? == owner && owner != 0 {
                SET_HINTS_ENABLED.call(m, [owner, 0])?;
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    if let Some(btn) = w.button(root, c"disable_this")? {
        ensure_binding(host, DisplayedObjectId::from_addr(btn.0), context, move |m, _| {
            if manager(m)? == owner && owner != 0 {
                if live_window(m, root)? {
                    WidgetPass::new(m, &panels::uses_ordered_inputs).window(root, false)?;
                }
                m.write(entry + EXCLUDED, &[1])?;
                save_system_settings(m)?;
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    let keys_base = w.m.ptr(entry + LINKED_KEYS)?;
    let keys_end = w.m.ptr(entry + LINKED_KEYS + 8)?;
    let key_count = containers::span(keys_base, keys_end, game_string::OBJECT, 64)?;
    for (idx, button_addr) in containers::pointers(w.m, entry + LINKED_BUTTONS, 64)?.into_iter().enumerate() {
        if button_addr == 0 || idx >= key_count {
            continue;
        }
        ensure_binding(host, DisplayedObjectId::from_addr(button_addr), context, move |m, _| {
            if manager(m)? != owner || owner == 0 || m.u8(owner + DISABLED)? != 0 {
                return Ok(ApplyOutcome::Handled);
            }
            let base = m.ptr(entry + LINKED_KEYS)?;
            let end = m.ptr(entry + LINKED_KEYS + 8)?;
            if idx >= containers::span(base, end, game_string::OBJECT, 64)? {
                return Ok(ApplyOutcome::Handled);
            }
            let target = LOOKUP_HINT_KEY.call(m, [owner, base + idx * game_string::OBJECT])?;
            if target == 0 {
                return Ok(ApplyOutcome::Handled);
            }
            let entries = definitions(m, owner)?;
            let Some(next_idx) = entries.iter().position(|&candidate| candidate == target) else {
                return Ok(ApplyOutcome::Handled);
            };
            let pass = WidgetPass::new(m, &panels::uses_ordered_inputs);
            show(&pass, owner, target, next_idx as u32)?;
            for &other in entries.iter().filter(|&&e| e != 0 && e != target) {
                let other_root = m.ptr(other + ROOT)?;
                if live_window(m, other_root)? && m.u8(other_root + GuiWindow::OPEN)? != 0 {
                    pass.window(other_root, false)?;
                }
            }
            if live_window(m, minimized)? {
                pass.window(minimized, false)?;
            }
            Ok(ApplyOutcome::Rebuild)
        })?;
    }
    Ok(())
}

fn publish_tips(w: &WidgetPass, root: usize, minimized: bool, lease: &PublicationLease<'_>) -> Result<()> {
    let localized = |key: &CStr| -> Result<GameText> {
        GameText::from_vec(game_string::localized(w.m, key.as_ptr() as usize)?).map_err(|_| "hint tooltip too long".into())
    };
    let mut tips = BTreeMap::new();
    let mut add = |name: &CStr, main: &CStr, delayed: Option<&CStr>| -> Result<()> {
        if let Some(button) = w.button(root, name)? {
            let content = HoverContent::new(localized(main)?, delayed.map(localized).transpose()?.unwrap_or_default());
            tips.insert(DisplayedObjectId::from_addr(button.0), content);
        }
        Ok(())
    };
    // 0x11566e0 supplies both strings. The button adds its own shortcut.
    add(c"hint_questionmark", c"HINT_MODE_BUTTON", Some(c"HINT_MODE_BUTTON_DESC"))?;
    if minimized {
        add(c"hint_maximize", c"HINT_MAXIMIZE", None)?;
    } else {
        add(c"hint_minimise", c"HINT_MINIMIZE", None)?;
        add(c"button_close", c"HINT_CLOSE", None)?;
        add(c"disable_hints", c"HINT_TURNOFF_TIP", None)?;
        add(c"disable_this", c"HINT_DISABLETHIS_TIP", None)?;
    }
    if !tips.is_empty() {
        let host = HostWindowId::from_addr(root);
        if !tooltips::publish_host(host, lease.sequence(), tips) {
            return Err("hint tooltip capacity".into());
        }
        TIP_HOSTS.with_borrow_mut(|hosts| hosts.push(host));
    }
    Ok(())
}

fn pending(m: &Memory, owner: usize, entries: &[usize]) -> Result<Box<[u32]>> {
    let mut indices = Vec::new();
    for entry in containers::items(m, owner + PENDING, entries.len())? {
        if m.u8(entry + EXCLUDED)? == 0 {
            if let Some(index) = entries.iter().position(|&candidate| candidate == entry) {
                indices.push(index as u32);
            }
        }
    }
    Ok(indices.into_boxed_slice())
}

fn show(w: &WidgetPass, owner: usize, entry: usize, index: u32) -> Result<()> {
    let root = w.m.ptr(entry + ROOT)?;
    if !live_window(w.m, root)? {
        return Ok(());
    }
    if w.m.u32(owner + CURRENT_HINT)? != index {
        crate::drawing::audio::play_named_sound_once(w.m, b"hint")?;
    }
    w.window(root, true)?;
    let anchor = w.m.ptr(entry + ANCHOR)?;
    if anchor != 0 && w.m.u8(entry + POSITION_AT_ANCHOR)? != 0 {
        let mut xy = [0i32; 2];
        let mut size = [0i32; 2];
        w.call(anchor, ANCHOR_POSITION, &[anchor, xy.as_mut_ptr() as usize])?;
        w.call(root, GuiWindow::GET_SIZE, &[root, size.as_mut_ptr() as usize])?;
        xy[0] = xy[0].wrapping_add(size[0]);
        let packed = xy[0] as u32 as usize | ((xy[1] as u32 as usize) << 32);
        w.set(root, GuiWindow::SET_POSITION, &[root, packed])?;
    }
    w.set(root, GuiWindow::RAISE_NODE, &[root])?;
    w.m.write(owner + CURRENT_HINT, &index.to_le_bytes())
}

pub(super) fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    retire_tips();
    let owner = manager(m)?;
    if owner == 0 {
        DEMAND.remove(&());
        return Ok(());
    }
    if !lease.root().viewer.seen_as().valid() {
        m.write(owner + DISABLED, &[1])?;
        DEMAND.remove(&());
        return Ok(());
    }
    let settings = m.ptr(m.at(SETTINGS))?;
    if settings != 0 {
        let want_disabled = m.u8(settings + HINTS_ENABLED_SETTING)? == 0;
        if (m.u8(owner + DISABLED)? != 0) != want_disabled {
            SET_HINTS_ENABLED.call(m, [owner, usize::from(!want_disabled)])?;
        }
    }
    let minimized = m.ptr(owner + MINIMIZED)?;
    if !live_window(m, minimized)? {
        DEMAND.remove(&());
        return Ok(());
    }
    let current = || valid() && manager(m) == Ok(owner) && m.ptr(owner + MINIMIZED) == Ok(minimized);
    let w = WidgetPass::new(m, &current);
    project(&w, idler, owner, minimized, lease)?;
    w.check()?;
    if m.u8(minimized + GuiWindow::OPEN)? != 0 {
        bind_minimized_buttons(&w, owner, minimized, lease.root())?;
        publish_tips(&w, minimized, true, lease)?;
    }
    Ok(())
}

fn project(w: &WidgetPass, idler: usize, owner: usize, minimized: usize, lease: &PublicationLease<'_>) -> Result<()> {
    let m = w.m;
    w.check()?;
    let minimap = m.ptr(idler + InGameIdler::MINIMAP)?;
    let has_hud = minimap != 0 || m.ptr(idler + super::STRIP)? != 0;
    let entries = definitions(m, owner)?;
    let disabled = m.u8(owner + DISABLED)? != 0;
    let mut open = false;
    for &entry in entries.iter().filter(|&&e| e != 0) {
        let root = m.ptr(entry + ROOT)?;
        if root != 0 && m.u8(root + GuiWindow::OPEN)? != 0 {
            open = true;
            let anchor = m.ptr(entry + ANCHOR)?;
            if !has_hud || disabled || m.u8(entry + EXCLUDED)? != 0 || (anchor != 0 && m.u8(anchor + GuiElement::VISIBLE)? == 0) {
                w.window(root, false)?;
            } else {
                bind_open_hint_buttons(w, owner, entry, root, minimized, lease.root())?;
                publish_tips(w, root, false, lease)?;
            }
        }
    }
    if open {
        DEMAND.remove(&());
        return w.window(minimized, false);
    }
    if disabled || !has_hud {
        w.window(minimized, false)?;
    }

    // A changed list or viewer gets a fresh binding. An old publication
    // cannot open a hint dismissed or disabled since its evaluation.
    let query = Query::Hints(pending(m, owner, &entries)?);
    DEMAND.request((), lease.root(), key(query)).map_err(|e| format!("hint demand: {e:?}"))?;
    let Some(ResolvedDemand::Mechanic(snapshot)) = DEMAND.read(&(), lease) else { return Ok(()) };
    let Snapshot::Hints(selection) = snapshot.as_ref() else { return Ok(()) };
    w.check()?;
    match *selection {
        Selection::Suppressed => return w.window(minimized, false),
        Selection::Matched { index, show: can_display } => {
            let Some(&entry) = entries.get(index as usize) else { return Ok(()) };
            let display = can_display && !disabled && has_hud;
            if display {
                show(w, owner, entry, index)?;
                w.window(minimized, false)?;
                let root = m.ptr(entry + ROOT)?;
                if live_window(m, root)? && m.u8(root + GuiWindow::OPEN)? != 0 {
                    bind_open_hint_buttons(w, owner, entry, root, minimized, lease.root())?;
                    publish_tips(w, root, false, lease)?;
                }
            }
            // Remove the first match, even if either display gate failed.
            // The node is GUI-owned and may have changed during Show.
            let header = owner + PENDING;
            if let Some(node) = containers::nodes(m, header, entries.len())?.into_iter().find(|node| node.item == entry) {
                ERASE_NODE.call(m, [header, node.at])?;
            }
            DEMAND.remove(&());
            if display {
                return Ok(());
            }
        }
        Selection::Idle => {}
    }
    w.window(minimized, has_hud && !disabled && (minimap == 0 || m.i32(minimap + MINIMAP_BLOCKS_HINTS)? == 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{
        panels::{test_publication_lock, world_executor},
        publication::{Revision, SessionId, Viewer},
    };
    use eu4_harmony_core_native::{
        objects::gui::window_gui,
        points::register_checked,
        test_image::{Image, Object},
    };
    use eu4_harmony_core_world::Tag;

    #[test]
    fn open_and_minimized_hint_buttons_publish_only_their_localized_strings() {
        use crate::drawing::panels::{GuiPassGuard, BUTTON};
        const CONTROLS: &[&[u8]] = &[b"hint_questionmark", b"hint_minimise", b"button_close", b"disable_hints", b"disable_this", b"hint_maximize"];
        extern "C" fn find(_: usize, name: *const std::ffi::c_char, out: &mut usize) {
            let name = unsafe { CStr::from_ptr(name) }.to_bytes();
            *out = CONTROLS.iter().position(|&control| control == name).map_or(0, |i| i + 1);
        }
        extern "C" fn localize(out: *mut u8, key: *const std::ffi::c_char, _: usize, _: usize) {
            let value: &[u8] = match unsafe { CStr::from_ptr(key) }.to_bytes() {
                b"HINT_MODE_BUTTON" => b"\xa7Ymode\xa7!",
                b"HINT_MODE_BUTTON_DESC" => b"detail",
                b"HINT_MINIMIZE" => b"min",
                b"HINT_CLOSE" => b"close",
                b"HINT_TURNOFF_TIP" => b"off",
                b"HINT_DISABLETHIS_TIP" => b"this",
                b"HINT_MAXIMIZE" => b"max",
                _ => b"",
            };
            unsafe { game_string::set_inline(out, value) };
        }
        extern "C" fn destroy(_: usize) {}
        let _guard = test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image
            .function(BUTTON.rva(), find as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let m = image.memory();
        let root = Object::new(8).points_to(0, Object::new(0x80).u64(0x78, m.at(BUTTON) as u64));
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let lease = bus.acquire().unwrap();
        let _pass = GuiPassGuard::enter(m, None);
        let tip = |id| tooltips::lookup(DisplayedObjectId::from_addr(id));
        for minimized in [false, true] {
            publish_tips(&WidgetPass::new(m, &|| true), root.at(), minimized, &lease).unwrap();
            let mode = tip(1).unwrap();
            assert_eq!(mode.main, b"\xa7Ymode\xa7!");
            assert_eq!(mode.delayed, b"detail");
            for (id, main) in [(2, "min"), (3, "close"), (4, "off"), (5, "this"), (6, "max")] {
                assert_eq!(tip(id).map(|t| t.main), (minimized == (id == 6)).then(|| main.as_bytes().to_vec()));
            }
            retire_tips();
            assert!(tip(1).is_none());
        }
    }

    #[test]
    fn a_consumed_hint_cannot_reopen_from_a_pinned_publication() {
        extern "C" fn open(gui: usize) {
            Memory { base: 0 }.write(gui - GuiWindow::GUI + GuiWindow::OPEN, &[1]).unwrap();
        }
        extern "C" fn hide(gui: usize) {
            Memory { base: 0 }.write(gui - GuiWindow::GUI + GuiWindow::OPEN, &[0]).unwrap();
        }
        extern "C" fn raise(_: usize) {}
        extern "C" fn erase(_: usize, node: usize) {
            Memory { base: 0 }.write(node + list::REMOVED, &[1]).unwrap();
        }
        let _guard = test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(ERASE_NODE.rva(), erase as *const ());
        let m = image.memory();
        let w = WidgetPass::new(m, &|| true);
        let table = Object::new(0x100)
            .u64(window_gui::SHOW, open as *const () as u64)
            .u64(window_gui::HIDE, hide as *const () as u64)
            .u64(GuiWindow::RAISE_NODE, raise as *const () as u64);
        let window = || Object::new(0x120).u64(0, table.at() as u64).u64(GuiWindow::GUI, table.at() as u64);
        let root = window();
        let minimized = window().u8(GuiWindow::OPEN, 1);
        let entry = Object::new(LINKED_BUTTONS + 0x18).u64(ROOT, root.at() as u64);
        let ignored = Object::new(LINKED_BUTTONS + 0x18).u8(EXCLUDED, 1);
        let owner = Object::new(0x100).vector(0x30, &[entry.at() as u64, ignored.at() as u64]).list(PENDING, vec![(ignored, false), (entry, false)]);
        let minimap = Object::new(MINIMAP_BLOCKS_HINTS + 4);
        let idler = Object::new((InGameIdler::MINIMAP.max(super::super::STRIP)) + 8).u64(InGameIdler::MINIMAP, minimap.at() as u64).u64(super::super::STRIP, 1);
        let bus = world_executor();
        let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let publish = |revision, indices: Box<[u32]>, selection| {
            let demand = key(Query::Hints(indices));
            DEMAND.request((), context, demand.clone()).unwrap();
            bus.publish_initial(Revision::new(revision), |b| b.insert_demand(demand, ResolvedDemand::Mechanic(Box::new(Snapshot::Hints(selection))))).unwrap();
            bus.acquire().unwrap()
        };
        let apply = |lease: &PublicationLease<'_>| project(&w, idler.at(), owner.at(), minimized.at(), lease).unwrap();
        let lease = publish(1, Box::new([0]), Selection::Matched { index: 0, show: true });
        apply(&lease);
        assert_eq!(m.u8(root.at() + GuiWindow::OPEN), Ok(1));
        assert_eq!(m.u8(minimized.at() + GuiWindow::OPEN), Ok(0));
        root.set(GuiWindow::OPEN, &[0]);
        apply(&lease);
        assert_eq!(m.u8(root.at() + GuiWindow::OPEN), Ok(0));
        drop(lease);
        let lease = publish(2, Box::new([]), Selection::Idle);
        apply(&lease);
        assert_eq!(m.u8(minimized.at() + GuiWindow::OPEN), Ok(1));
        minimap.set(MINIMAP_BLOCKS_HINTS, &1i32.to_le_bytes());
        apply(&lease);
        assert_eq!(m.u8(minimized.at() + GuiWindow::OPEN), Ok(0));
        reset();
    }
}
