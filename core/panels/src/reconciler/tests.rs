use super::*;
mod rows;
use crate::{panel_bus, scripted, test_publication_lock, Viewer};
use eu4_harmony_core_native::{
    objects::{
        gui::{checkbox, classes, functions, globals},
        GuiButton, GuiElement,
    },
    points::register_checked,
    test_image::{Image, Object},
};

#[test]
fn sort_direction_is_local_and_does_not_reverse_ties() {
    let mut sort = TableSort::new(0, false);
    sort.toggle(1, |col| col == 1);
    let values = [("b", 2), ("a", 2), ("c", 1)];
    let order = |sort: TableSort<i32>| sort.sorted(&values, |_, a, b| a.1.cmp(&b.1), |a, b| a.0.cmp(b.0)).into_iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(order(sort), ["a", "b", "c"]);
    sort.toggle(1, |_| panic!());
    assert_eq!(order(sort), ["c", "a", "b"]);
    sort.toggle(0, |_| false);
    assert!(!sort.descending);
}
#[test]
fn subpanels_replace_toggle_and_close() {
    let mut menu = Subpanel::default();
    assert!(menu.is_closed());
    menu.toggle(1);
    assert!(menu.is_open(1));
    menu.toggle(2);
    assert_eq!(menu.current(), Some(2));
    menu.toggle(2);
    assert!(menu.is_closed());
    menu.toggle(3);
    menu.close();
    assert_eq!(menu.current(), None);
}

fn host(image: &Image, root: &Object) -> HostReconciler<u8> {
    let context = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    register_checked(&crate::testing::declared());
    image.u64(globals::MANAGER, 1);
    let mut host = HostReconciler::default();
    host.attach(image.memory(), HostWindowId::from_addr(root.at()), context);
    host
}
extern "C" fn find(root: usize, _: usize) -> usize {
    unsafe { *((root + 8) as *const usize) }
}
extern "C" fn button(root: usize, key: usize, out: &mut usize) {
    *out = find(root, key);
}
extern "C" fn show(at: usize) {
    unsafe {
        *((at + 8) as *mut u8) += 1;
    }
}
extern "C" fn hide(at: usize) {
    unsafe {
        *((at + 9) as *mut u8) += 1;
    }
}
extern "C" fn clear(at: usize) {
    unsafe {
        *((at + 10) as *mut u8) += 1;
    }
}
extern "C" fn enable(at: usize, value: usize) {
    unsafe {
        *((at + 11) as *mut u8) = 1 + value as u8;
    }
}
extern "C" fn frame(at: usize, value: i32) {
    unsafe {
        *((at + 12) as *mut i32) = value;
    }
}
fn controls(image: &Image) -> Object {
    let m = image.memory();
    image.function(crate::BUTTON.rva(), button as *const ());
    for class in [classes::BUTTON, classes::ICON, classes::TOGGLE] {
        for (slot, method) in [
            (GuiElement::SHOW, show as *const ()),
            (GuiElement::HIDE, hide as *const ()),
            (scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT, clear as *const ()),
            (scripted::CTRL_SCRIPT_HIDE_SLOT, hide as *const ()),
            (GuiElement::ENABLE, enable as *const ()),
            (GuiElement::FRAME, frame as *const ()),
        ] {
            image.u64(class + slot, method as u64);
        }
    }
    Object::new(0xb00).points_to(0, Object::new(0x200).u64(0x78, m.at(crate::BUTTON) as u64).u64(GuiWindow::FIND_ICON, find as *const () as u64))
}

#[test]
fn slide_opens_once_and_waits_for_the_visible_byte_before_publishing() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let control = Object::new(0x400).u64(0, m.at(classes::BUTTON) as u64);
    root.set(8, &control.at().to_ne_bytes());
    let id = DisplayedObjectId::from_addr(control.at());
    let tip = GameText::from_bytes("slide").unwrap();
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let draw = |host: &mut HostReconciler<u8>, shown| {
        let mut s = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        s.button(ButtonNode::local(c"slide", 7u8, &tip).show(Visibility::SlideDeferred(shown))).unwrap();
    };
    draw(&mut host, true);
    assert_eq!(m.u8(control.at() + 8), Ok(1));
    assert_eq!(m.u8(control.at() + 11), Ok(2));
    assert!(host.targets.wanted.is_empty() && host.targets.tips.is_empty());
    control.set(GuiElement::VISIBLE, &[1]);
    draw(&mut host, true);
    assert_eq!(m.u8(control.at() + 8), Ok(1));
    assert_eq!(m.u8(control.at() + 10), Ok(2));
    assert_eq!(host.targets.wanted[&id], 7);
    assert_eq!(host.targets.tips[&id].main, tip);
    let (owner, mut context) = host.owner().unwrap();
    context.viewer = Viewer::Player(Tag(2));
    host.attach(m, owner, context);
    draw(&mut host, true);
    assert_eq!(m.u8(control.at() + 8), Ok(1));
    draw(&mut host, false);
    assert_eq!(m.u8(control.at() + 9), Ok(1));
    assert!(host.targets.wanted.is_empty());
    host.hide(m, true);
    draw(&mut host, true);
    assert_eq!(m.u8(control.at() + 8), Ok(2));
    context.session = context.session.next();
    host.attach(m, owner, context);
    draw(&mut host, true);
    assert_eq!(m.u8(control.at() + 8), Ok(3));
}

#[test]
fn hidden_frames_and_enablement_are_independent_of_viewport_clipping() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let b = Object::new(0x400).u64(0, m.at(classes::BUTTON) as u64);
    root.set(8, &b.at().to_ne_bytes());
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    use HiddenEnablement::*;
    use Visibility::*;
    for (visibility, policy, expected) in [(Element(false), Preserve, 0), (Scripted(false), ForceDisabled, 1), (RowScripted(false), Sync(true), 2)] {
        let mut s = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        s.button(ButtonNode::new(c"btn", Click::Inactive, TipSpec::Empty).show(visibility).hidden(policy).frame(4)).unwrap();
        assert_eq!(m.u8(b.at() + 11), Ok(expected));
        assert_eq!(m.i32(b.at() + 12), Ok(4));
        assert!(host.targets.wanted.is_empty());
    }
    for (visibility, open, shows) in [(Keep, 0, 0), (RowScripted(true), 0, 0), (RowScripted(true), 1, 1), (Scripted(true), 0, 2), (Element(true), 0, 3)] {
        root.set(GuiWindow::OPEN, &[open]);
        let mut s = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        s.button(ButtonNode::new(c"btn", Click::Decorative { enabled: false }, TipSpec::Empty).show(visibility)).unwrap();
        assert_eq!(m.u8(b.at() + 8), Ok(shows));
        assert_eq!(m.u8(b.at() + 11), Ok(1));
        assert!(host.targets.wanted.is_empty());
    }
    assert_eq!(m.i32(b.at() + GuiButton::FRAME), Ok(0));
}

#[test]
fn checkbox_icon_and_label_apply_visuals_and_keep_delayed_text() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let toggle = Object::new(0x400).u64(0, m.at(classes::TOGGLE) as u64);
    let icon = Object::new(0x400).u64(0, m.at(classes::ICON) as u64);
    let label = Object::new(0x400).u64(0, m.at(classes::TEXT_BOX) as u64);
    root.set(GuiWindow::TOGGLE_INDEX, &m.at(classes::WINDOW_TRIE).to_ne_bytes());
    root.set(GuiWindow::TOGGLE_INDEX + 8, &toggle.at().to_ne_bytes());
    image
        .function(functions::TRIE_FIND.rva(), find as *const ())
        .function(functions::FIND_TEXT.rva(), find as *const ())
        .function(functions::TEXT_SET.rva(), show as *const ())
        .u64(classes::ICON + GuiElement::DISABLE_INPUT, hide as *const () as u64);
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let mut s = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    let tip = GameText::from_bytes("tip").unwrap();
    s.checkbox(CheckboxNode::new(c"toggle", true, Click::Action { enabled: true, intent: 9 }, (&GameText::empty(), &tip))).unwrap();
    assert_eq!(m.i32(toggle.at() + checkbox::FRAME), Ok(1));
    assert_eq!(m.i32(toggle.at() + 12), Ok(2));
    root.set(8, &icon.at().to_ne_bytes());
    let mut image_node = IconNode::new(c"bar", HoverContent::new(tip.clone(), tip.clone())).progress(Some(55));
    image_node.input = Some(false);
    s.image(image_node).unwrap();
    assert_eq!(m.i32(icon.at() + 12), Ok(55));
    assert_eq!(m.u8(icon.at() + 9), Ok(1));
    root.set(8, &label.at().to_ne_bytes());
    let details = eu4_harmony_core_domain::Tip::from(tip.clone());
    let mut node = LabelNode::new(c"title", Some(b"text"), &details);
    node.row = true;
    s.field(node).unwrap();
    assert_eq!(m.u8(label.at() + 8), Ok(1));
    assert_eq!(host.targets.wanted[&DisplayedObjectId::from_addr(toggle.at())], 9);
    assert_eq!(host.targets.tips.len(), 3);
    assert_eq!(host.targets.tips[&DisplayedObjectId::from_addr(toggle.at())].delayed, tip);
}

#[test]
fn cached_labels_survive_viewer_switches_and_hiding_until_source_value_or_incarnation_changes() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image).points_to(0, Object::new(0x200).u64(GuiWindow::FIND_TEXT, find as *const () as u64));
    let label = Object::new(0x400).u64(0, m.at(classes::TEXT_BOX) as u64);
    root.set(8, &label.at().to_ne_bytes());
    image.function(functions::TEXT_SET.rva(), show as *const ());
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let draw = |host: &mut HostReconciler<u8>, page, gov_kind, rank| {
        let mut s = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        s.text_source(page, gov_kind);
        s.field(LabelNode::new(c"government_name", Some(b"Kingdom"), TipSpec::Empty).cached(rank)).unwrap();
    };
    draw(&mut host, 10, 1, 2);
    assert_eq!(m.u8(label.at() + 8), Ok(1));
    host.hide(m, true);
    let (owner, mut context) = host.owner().unwrap();
    context.session = context.session.next();
    context.viewer = Viewer::Player(Tag(2));
    context.viewer_serial = context.viewer_serial.next();
    host.attach(m, owner, context);
    host.hide(m, true);
    draw(&mut host, 10, 1, 2);
    assert_eq!(m.u8(label.at() + 8), Ok(1));
    draw(&mut host, 10, 1, 3);
    assert_eq!(m.u8(label.at() + 8), Ok(2));
    draw(&mut host, 10, 2, 3);
    assert_eq!(m.u8(label.at() + 8), Ok(3));
    context.incarnation = context.incarnation.next();
    host.attach(m, owner, context);
    draw(&mut host, 10, 2, 3);
    assert_eq!(m.u8(label.at() + 8), Ok(4));
}

use super::containers::centered;
use eu4_harmony_core_domain::input::GuiPos;
#[test]
fn centering_uses_the_named_anchor_even_when_the_list_starts_to_scroll() {
    let anchor = GuiPos::new(32, 230);
    assert_eq!(centered(anchor, 122, 50).xy(), [32, 266]);
    assert_eq!(centered(anchor, 122, 51).xy(), [32, 266]);
    assert_eq!(centered(anchor, 122, 150), anchor);
}

#[test]
fn publish_and_revoke_receivers_and_hover_together_then_close_popups() {
    use crate::{actions, GuiPassGuard, Revision};
    use eu4_harmony_core_native::objects::gui::window_gui;
    extern "C" fn refresh(_: usize, _: usize, _: usize, _: usize) {}
    extern "C" fn close(gui: usize) {
        unsafe {
            *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0;
        }
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let button = Object::new(0x400).u64(0, m.at(classes::BUTTON) as u64);
    root.set(8, &button.at().to_ne_bytes());
    let hit = DisplayedObjectId::from_addr(button.at());
    let window = Object::new(0x400)
        .u8(GuiWindow::OPEN, 1)
        .points_to(0, Object::new(0x100).u64(GuiWindow::RAISE_NODE, show as *const () as u64))
        .points_to(GuiWindow::GUI, Object::new(0x100).u64(window_gui::HIDE, close as *const () as u64));
    let mut host = host(&image, &root);
    image.function(scripted::UPDATE_SCRIPTED_WINDOW.rva(), refresh as *const ());
    panel_bus().publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let _pass = GuiPassGuard::enter(m, None);
    let w = WidgetPass::new(m, &|| true);
    let tip = GameText::from_bytes("answer").unwrap();
    let draw = |host: &mut HostReconciler<u8>, intent: u8| {
        let mut scope = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        scope.local(c"command", intent, &tip).unwrap();
        scope.external_popup(GuiWindow::from_addr(window.at()), true).unwrap();
    };
    let bind = |b: bindings::Button, _| b.local(|_, _| Ok(actions::ApplyOutcome::Handled));
    draw(&mut host, 1);
    assert!(actions::published(hit).is_none() && tooltips::lookup(hit).is_none());
    host.commit_pass(&w, Tag(1), crate::pass::display_sequence(), bind).unwrap();
    let lifetime = actions::published(hit).unwrap().lifetime();
    assert_eq!(tooltips::lookup(hit).unwrap().main, tip.as_bytes());
    draw(&mut host, 1);
    host.commit_pass(&w, Tag(1), None, bind).unwrap();
    assert_eq!(actions::published(hit).unwrap().lifetime(), lifetime);
    assert!(tooltips::lookup(hit).is_some());
    draw(&mut host, 2);
    assert!(host.commit_pass(&w, Tag(1), None, |_, _| Err("refused".into())).is_err());
    assert!(actions::published(hit).is_none() && tooltips::lookup(hit).is_none());
    assert_eq!(m.u8(window.at() + 8), Ok(1));
    draw(&mut host, 3);
    let large = HoverContent::new(tip.clone(), GameText::empty());
    host.targets.tips.extend((1..=16_385).map(|i| (DisplayedObjectId::from_addr(i), large.clone())));
    assert!(host.commit_pass(&w, Tag(1), None, bind).is_err());
    assert!(actions::published(hit).is_none() && tooltips::lookup(hit).is_none());
    host.hide(m, true);
    assert_eq!(m.u8(window.at() + GuiWindow::OPEN), Ok(0));
    window.set(GuiWindow::OPEN, &[1]);
    draw(&mut host, 1);
    assert_eq!(m.u8(window.at() + 8), Ok(2));
    host.retire(m, true);
    assert_eq!(m.u8(window.at() + GuiWindow::OPEN), Ok(0));
    assert!(host.owner().is_none());
}

#[test]
fn popups_and_raised_subwindows_raise_only_on_open_transitions() {
    use eu4_harmony_core_native::objects::gui::window_gui;
    extern "C" fn open_gui(gui: usize) {
        unsafe {
            *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 1;
        }
    }
    extern "C" fn close_gui(gui: usize) {
        unsafe {
            *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0;
        }
    }
    extern "C" fn find_subwindow(root: usize, _: usize) -> usize {
        unsafe { *((root + 16) as *const usize) }
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let gui_vt = Object::new(0x100).u64(window_gui::SHOW, open_gui as *const () as u64).u64(window_gui::HIDE, close_gui as *const () as u64);
    let win_vt = Object::new(0x200).u64(GuiWindow::RAISE_NODE, show as *const () as u64).u64(GuiWindow::FIND_WINDOW, find_subwindow as *const () as u64);
    root.set(0, &win_vt.at().to_ne_bytes());
    let popup = Object::new(0x400).u64(0, win_vt.at() as u64).u64(GuiWindow::GUI, gui_vt.at() as u64);
    let drawer = Object::new(0x400).u64(0, win_vt.at() as u64).u64(GuiWindow::GUI, gui_vt.at() as u64);
    root.set(16, &drawer.at().to_ne_bytes());
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let pass = |host: &mut HostReconciler<u8>, open: bool| {
        let mut scope = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        assert_eq!(scope.external_popup(GuiWindow::from_addr(popup.at()), open).unwrap().is_some(), open);
        assert_eq!(scope.raised_subwindow(b"institutions_window", open).unwrap().is_some(), open);
    };

    // Initial closed -> open raises each window once.
    pass(&mut host, true);
    assert_eq!(m.u8(popup.at() + 8), Ok(1));
    assert_eq!(m.u8(drawer.at() + 8), Ok(1));

    // Steady-state open -> open reprojections never re-raise over confirmation dialogs.
    pass(&mut host, true);
    pass(&mut host, true);
    assert_eq!(m.u8(popup.at() + 8), Ok(1));
    assert_eq!(m.u8(drawer.at() + 8), Ok(1));

    // Closing and re-opening raises once on the new open transition.
    pass(&mut host, false);
    assert_eq!(m.u8(popup.at() + GuiWindow::OPEN), Ok(0));
    assert_eq!(m.u8(drawer.at() + GuiWindow::OPEN), Ok(0));
    pass(&mut host, true);
    assert_eq!(m.u8(popup.at() + 8), Ok(2));
    assert_eq!(m.u8(drawer.at() + 8), Ok(2));

    // If a tracked window is closed natively (e.g. Escape) before the next pass re-opens it, raise once again.
    popup.set(GuiWindow::OPEN, &[0]);
    pass(&mut host, true);
    assert_eq!(m.u8(popup.at() + 8), Ok(3));
    assert_eq!(m.u8(drawer.at() + 8), Ok(2));
}

#[test]
fn clickable_icons_keep_the_tip_and_retire_the_previous_target() {
    use crate::widgets::IconClicks;
    use eu4_harmony_core_native::objects::GuiSignal;
    extern "system" fn clicked(_: usize, _: usize) {}
    extern "C" fn subscribe(signal: usize, _: usize) {
        unsafe {
            *((signal - GuiButton::SIGNAL + 20) as *mut u8) += 1;
        }
    }
    extern "C" fn allow(icon: usize, enabled: usize) {
        unsafe {
            *((icon + 16) as *mut u8) = enabled as u8;
        }
    }
    static CLICKS: IconClicks = IconClicks::new(clicked);
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let icon = Object::new(0x400).u64(0, m.at(classes::ICON) as u64).u64(GuiButton::SIGNAL, m.at(classes::ICON_SIGNAL) as u64);
    root.set(8, &icon.at().to_ne_bytes());
    image
        .u64(classes::ICON_SIGNAL + GuiSignal::SUBSCRIBE, subscribe as *const () as u64)
        .u64(classes::ICON + GuiButton::SET_LEFT_CLICK, allow as *const () as u64);
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let id = DisplayedObjectId::from_addr(icon.at());
    let tip = GameText::from_bytes(b"details").unwrap();
    for (role, intent, subscribed, enablement) in
        [(IconRole::Link, Some(4), 1, 0), (IconRole::Link, None, 1, 0), (IconRole::Button, None, 2, 1), (IconRole::Button, Some(6), 3, 2)]
    {
        let mut view = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        view.clickable_icon(IconNode::new(c"icon", &tip).frame(Some(7)), &CLICKS, intent, role, |_, icon| {
            assert_eq!(m.i32(icon.0 + 12), Ok(7));
            Ok(())
        })
        .unwrap();
        assert_eq!(host.targets.wanted.get(&id).copied(), intent);
        assert_eq!(host.targets.tips[&id].main, tip);
        assert_eq!(m.u8(icon.at() + 16), Ok(u8::from(intent.is_some())));
        assert_eq!(m.u8(icon.at() + 20), Ok(subscribed));
        assert_eq!(m.u8(icon.at() + 11), Ok(enablement));
    }
}

#[test]
fn a_covered_receiver_keeps_its_intent_without_forcing_enablement() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let b = Object::new(0x400).u64(0, m.at(classes::BUTTON) as u64);
    root.set(8, &b.at().to_ne_bytes());
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let mut view = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    let mut node = ButtonNode::new(c"button", Click::Bound(8), TipSpec::Empty).show(Visibility::Scripted(false));
    node.keep_receiver = true;
    view.button(node).unwrap();
    assert_eq!(m.u8(b.at() + 9), Ok(1));
    assert_eq!(m.u8(b.at() + 11), Ok(0));
    assert_eq!(host.targets.wanted[&DisplayedObjectId::from_addr(b.at())], 8);
}

#[test]
fn caption_replacement_passes_the_existing_button_font() {
    extern "C" fn font(_: usize) -> usize {
        73
    }
    extern "C" fn caption(at: usize, text: *const u8, font: usize) {
        // The short test string is stored inline.
        unsafe {
            *((at + 16) as *mut usize) = font;
            *((at + 24) as *mut u8) = *text;
        }
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let button = Object::new(0x400).u64(0, m.at(classes::BUTTON) as u64);
    root.set(8, &button.at().to_ne_bytes());
    image.u64(classes::BUTTON + 0x298, font as *const () as u64).u64(classes::BUTTON + 0x290, caption as *const () as u64);
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let text = GameText::from_bytes(b"Unit").unwrap();
    let mut view = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    view.button(ButtonNode::local(c"unit", 1u8, TipSpec::Empty).caption(&text)).unwrap();
    assert_eq!(m.u64(button.at() + 16), Ok(73));
    assert_eq!(m.u8(button.at() + 24), Ok(b'U'));
}

#[test]
fn stacked_controls_publish_only_visible_live_tips() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = controls(&image);
    let mut host = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let controls = [(1, 0), (0, 0), (1, 1)].map(|(visible, dead)| Object::new(0x200).u8(GuiElement::VISIBLE, visible).u8(GuiElement::DEAD, dead));
    let ids = controls.each_ref().map(|c| DisplayedObjectId::from_addr(c.at()));
    let mut scope = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    for id in ids {
        scope.element_tip(id, &GameText::from_bytes("drawer").unwrap());
    }
    host.retain_visible_tips(m);
    assert_eq!(host.pending_tips().len(), 1);
    assert!(host.pending_tip(ids[0]).is_some());
}

#[test]
fn treaty_selection_writes_the_model_and_only_the_requested_frame() {
    extern "C" fn paint(at: usize, value: i32) {
        show(at);
        frame(at, value);
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let root = Object::new(0xb00).points_to(0, Object::new(GuiWindow::FIND_CHECKBOX + 8).u64(GuiWindow::FIND_CHECKBOX, find as *const () as u64));
    let toggle = Object::new(0x400).u64(0, m.at(classes::TOGGLE) as u64);
    root.set(8, &toggle.at().to_ne_bytes());
    image.u64(classes::TOGGLE + GuiElement::FRAME, paint as *const () as u64);
    let mut canvas = host(&image, &root);
    let w = WidgetPass::new(m, &|| true);
    let mut view = canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    for (i, (selected, sprite)) in [(true, 5), (true, 1), (false, 2)].into_iter().enumerate() {
        let mut button = ButtonNode::new(c"select", Click::Bound(1), TipSpec::Empty).frame(sprite);
        button.lookup = Lookup::Checkbox(selected);
        assert!(view.checkbox(CheckboxNode(button)).unwrap());
        assert_eq!(m.u8(toggle.at() + 8), Ok(i as u8 + 1));
        assert_eq!(m.i32(toggle.at() + checkbox::FRAME), Ok(i32::from(selected)));
        assert_eq!(m.i32(toggle.at() + 12), Ok(sprite));
    }
}

#[test]
fn editing_a_dialog_keeps_cancel_and_retires_the_previous_agreement() {
    use crate::actions::{published, ApplyOutcome};
    let _guard = test_publication_lock();
    let image = Image::new();
    let root = controls(&image);
    let mut canvas = host(&image, &root);
    let w = WidgetPass::new(image.memory(), &|| true);
    let send = DisplayedObjectId::from_addr(1);
    let cancel = DisplayedObjectId::from_addr(2);
    let mut view = canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    view.fallback_binding(send, 1);
    view.fallback_binding(cancel, 2);
    let blank = GameText::from_bytes(" \r\n").unwrap();
    let delayed = GameText::from_bytes("  refused\t").unwrap();
    view.element_tip(send, (&blank, &delayed));
    view.element_tip(cancel, &blank);
    canvas.trim_tips();
    assert_eq!(canvas.pending_tip(send).unwrap().delayed.as_bytes(), b"refused");
    assert!(canvas.pending_tip(cancel).is_none());
    canvas.commit_bindings(|b, _| b.local(|_, _| Ok(ApplyOutcome::Handled))).unwrap();
    let lifetime = published(cancel).unwrap().lifetime();
    assert!(canvas.has_intent(&1));
    canvas.retain_bindings(|intent| *intent == 2);
    assert!(!canvas.has_intent(&1));
    assert!(published(send).is_none());
    assert_eq!(published(cancel).unwrap().lifetime(), lifetime);
}
