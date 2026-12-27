//! Read-only inspection on the GUI thread. Static controllers remain roots
//! when an entire projection is missing. Registrations may also own detached
//! pickers and rows. Only the caller dereferences verified GUI windows.
use super::*;
use eu4_harmony_core_native::objects::gui::classes::CALLBACK_DIALOG;
use std::collections::BTreeSet;

// ConfirmCreateClientState, CustomizeColony, ConfirmAndNameLeaderDialog and
// SubjectInteractionDialog use the same dialog constructor. The popup queue
// holds the controller, even before the dialog has any button registrations.
fn dialog_roots(m: &Memory, idler: InGameIdler) -> Result<BTreeSet<HostWindowId>> {
    use eu4_harmony_core_native::objects::GuiDialog;
    let mut roots = BTreeSet::new();
    let mut dialogs = idler.open_dialogs().read(m, 4096)?;
    for popup in idler.popups().read(m, 4096)? {
        let vt = m.ptr(popup.addr())?;
        if popup.is_class(m, CALLBACK_DIALOG)? || vt == m.at(crate::drawing::gui_queue::TABLE) || vt == m.at(crate::drawing::gui_queue::NOTICE_TABLE) {
            if let Some(dialog) = GuiDialog::from_addr(popup.addr()) {
                dialogs.push(dialog);
            }
        } else if vt == m.at(dialogs::STARTUP_POPUP_VTABLE) && m.u8(popup.addr() + dialogs::STARTUP_CLOSED)? == 0 {
            let window = m.ptr(popup.addr() + 0x10)?;
            if window != 0 {
                roots.insert(HostWindowId::from_addr(window));
            }
        }
    }
    for dialog in dialogs {
        if let Some(window) = dialog.window(m)? {
            roots.insert(HostWindowId::from_addr(window.addr()));
        }
    }
    Ok(roots)
}

pub fn inspection_roots(m: &Memory, idler: InGameIdler) -> Result<BTreeSet<HostWindowId>> {
    let mut roots = dialog_roots(m, idler)?;
    let idler = idler.addr();
    let mut push = |addr| {
        roots.insert(HostWindowId::from_addr(addr));
    };
    push(m.ptr(idler + COMMON)?);
    if m.ptr(idler + FIRST)? != 0 {
        let first = pages(m, idler)?;
        for i in 0..TABS.len() {
            let page = m.ptr(first + 8 * i)?;
            if page != 0 {
                push(m.ptr(page + ROOT)?);
            }
        }
    }
    for (slot, offset) in [
        (TOP, TOP_WINDOW),
        (outliner::OUTLINER, 0),
        (dialogs::peace::VIEW, dialogs::peace::ROOT),
        (dialogs::war::WAR_VIEW, dialogs::war::WINDOW),
        (dialogs::war::WAR_VIEW, dialogs::war::HISTORY_WINDOW),
    ] {
        let owner = m.ptr(idler + slot)?;
        if owner != 0 {
            push(m.ptr(owner + offset)?);
        }
    }
    roots.extend(crate::drawing::alerts::inspection_roots(m, idler)?.into_iter().map(HostWindowId::from_addr));
    // The unit controller owns reorg_window and retains naval_explore_window
    // in its picker map. The tree walk visits history_window under provinceview.
    // Builders and mechanics include the detached CFlagshipDesigner and hre_vote_box.
    roots.extend(units::inspection_roots(m, idler)?.map(HostWindowId::from_addr));
    roots.extend(provinces::inspection_roots(m, idler)?);
    roots.extend(builders::inspection_roots(m, idler)?);
    roots.extend(mechanics::inspection_roots(m, idler)?.into_iter().map(HostWindowId::from_addr));
    roots.extend(actions::receiver_hosts());
    roots.extend(scripted::control_hosts());
    roots.extend(tooltips::host_windows());
    roots.remove(&HostWindowId::NONE);
    Ok(roots)
}

pub fn has_primary_binding(m: &Memory, idler: InGameIdler, id: DisplayedObjectId, toggle: bool) -> Result<bool> {
    let Some(root) = ordered_root() else { return Ok(false) };
    if !toggle && owns_passthrough_button(id) {
        return Ok(true);
    }
    let receiver = actions::live_receiver(id, root);
    if toggle {
        // Specialized choices pass through the panel handler. The generic
        // signal must still resolve to the published action for this object.
        return Ok(receiver
            && (building_choice(id)
                || builders::has_checkbox(id, root)
                || foreign::has_checkbox(id, root)
                || Action::resolve(idler.addr(), id.addr()).is_some_and(|action| action.receiver_order().is_some())));
    }
    if mechanics::right_only(id) {
        return Ok(false);
    }
    if let Some(action) = Action::resolve(idler.addr(), id.addr()) {
        if action.receiver_order().is_some() {
            return Ok(receiver || scripted::displayed_binding(id, root));
        }
        return Ok(pass::projected_root().is_some_and(|r| r.same_context(&root)));
    }
    // Remote inspection also runs between passes, when ACTIVE and the lease
    // are absent. Resolve navigation against the last displayed projection.
    if scripted::displayed_binding(id, root) {
        return Ok(true);
    }
    let Some(p) = ACTIVE.with_borrow(|a| a.0.clone()).or_else(previous).filter(|p| p.scene.current()) else { return Ok(false) };
    let nav = &p.navigation;
    if nav.controls.roots.idler != idler.addr()
        || nav.generation != actions::generation()
        || player() != Some(nav.player)
        || !pass::projected_root().is_some_and(|r| r.same_context(&root))
    {
        return Ok(false);
    }
    Ok(nav.resolve(p.scene.selection(selection(m, idler.addr())?), id.addr()).is_some())
}

pub fn has_right_click_binding(id: DisplayedObjectId) -> bool {
    let Some(root) = ordered_root() else { return false };
    owns_passthrough_button(id)
        || (actions::live_receiver(id, root)
            && (dialogs::peace::right_press(id, true).is_some()
                || dialogs::war::strip::right_press(id, true).is_some()
                || provinces::right_press(id, true).is_some()
                || units::right_press(id, true).is_some()
                || mechanics::right_press(id, true).is_some()
                || foreign::trade::right_press(id, true).is_some()
                || builders::right_press(id, true).is_some()
                || foreign::diplomacy::rivals::right_press(id, true).is_some()))
}

#[test]
fn queued_dialog_roots_do_not_depend_on_button_bindings() {
    use eu4_harmony_core_native::{objects::GuiDialog, test_image::Object};
    let m = Memory { base: 0 };
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let queued = Object::new(32).u64(0, CALLBACK_DIALOG as u64).u64(GuiDialog::WINDOW, 23);
    let unrelated = Object::new(32).u64(GuiDialog::WINDOW, 45);
    let open = Object::new(32).u64(GuiDialog::WINDOW, 67);
    let owner = Object::new(0x400).list(InGameIdler::POPUPS, vec![(queued, false), (unrelated, false)]).list(InGameIdler::OPEN_DIALOGS, vec![(open, false)]);
    let roots = dialog_roots(&m, InGameIdler::from_addr(owner.at()).unwrap()).unwrap();
    assert_eq!(roots, BTreeSet::from([HostWindowId::from_addr(23), HostWindowId::from_addr(67)]));
}

#[test]
fn live_buttons_and_toggles_require_the_current_viewer_and_a_registered_receiver() {
    use crate::drawing::publication::{SessionId, Viewer};
    let _guard = test_publication_lock();
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    let m = Memory { base: 0 };
    let idler = InGameIdler::from_addr(1).unwrap();
    let host = HostWindowId::from_addr(2);
    let id = DisplayedObjectId::from_addr(3);
    let receiver = actions::test_decision_binding(host, id);
    for toggle in [false, true] {
        assert!(has_primary_binding(&m, idler, id, toggle).unwrap());
    }
    assert!(actions::receiver_hosts().contains(&host));
    assert!(!has_right_click_binding(id));
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0002_0047_4e45))).unwrap();
    for toggle in [false, true] {
        assert!(!has_primary_binding(&m, idler, id, toggle).unwrap());
    }
    drop(receiver);
    assert!(!actions::receiver_hosts().contains(&host));
}
