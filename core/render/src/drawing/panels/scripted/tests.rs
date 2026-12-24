use super::*;
use crate::drawing::publication::{
    world_executor, GameText, InputPayload, NamedButtonEval, NamedIconEval, NamedTextBoxEval, OrderedCommand, ResolvedDemand, Revision,
    ScriptedChildWindowEval, SessionId, ShieldAtlasSlot, SimulationCompletion, SimulationWork, SpriteFrame, Viewer,
};

const FRA: Tag = Tag(0x0100_0001_0041_5246);

fn install_world() {
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
}

fn projection(host: HostWindowId, scope: ScriptedHostScope) -> Projection {
    Projection { host, scope, lifetime: world_executor().next_binding_lifetime(), publication: with_active_lease(|lease| lease.sequence()).unwrap() }
}

fn named_button(name: &str, eval: ScriptedButtonEval) -> NamedButtonEval {
    NamedButtonEval { name: name.into(), eval }
}

fn frame(frame: i32, enabled: bool) -> ScriptedButtonEval {
    ScriptedButtonEval::Visible { enabled, appearance: ScriptedButtonAppearance::Frame(SpriteFrame::new(frame)) }
}

fn named_child(name: &str, gate: CustomWindowGate, subtree: Option<ScriptedWindowTreeEval>) -> ScriptedChildWindowEval {
    ScriptedChildWindowEval { name: name.into(), gate, subtree }
}

use eu4_harmony_core_native::{
    points::register_checked,
    test_image::{Image, Object},
};
use std::cell::RefCell;

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn push_log(entry: impl Into<String>) {
    LOG.with_borrow_mut(|log| log.push(entry.into()));
}

fn take_log() -> Vec<String> {
    LOG.with_borrow_mut(std::mem::take)
}

extern "C" fn win_find_button(win: usize, name_ptr: usize) -> usize {
    let name = unsafe { game_string::text(name_ptr as *const u8) };
    let m = Memory { base: 0 };
    match name {
        b"btn_a" => m.ptr(win + 0x10).unwrap_or(0),
        b"shield_b" => m.ptr(win + 0x18).unwrap_or(0),
        b"untouched_btn" => m.ptr(win + 0x20).unwrap_or(0),
        b"nested_btn" => m.ptr(win + 0x10).unwrap_or(0),
        b"skipped_btn" => {
            push_log("ERROR:looked_up_skipped_subtree_button");
            m.ptr(win + 0x10).unwrap_or(0)
        }
        _ => 0,
    }
}

extern "C" fn win_find_textbox(win: usize, name_ptr: usize) -> usize {
    let name = unsafe { game_string::text(name_ptr as *const u8) };
    let m = Memory { base: 0 };
    if name == b"tb_main" {
        m.ptr(win + 0x40).unwrap_or(0)
    } else {
        0
    }
}

extern "C" fn win_find_icon(win: usize, name_ptr: usize) -> usize {
    let name = unsafe { game_string::text(name_ptr as *const u8) };
    let m = Memory { base: 0 };
    if name == b"icon_main" {
        m.ptr(win + 0x48).unwrap_or(0)
    } else {
        0
    }
}

extern "C" fn win_find_subwindow(win: usize, node_ptr: usize, _recursive: usize) -> usize {
    let name = unsafe { game_string::text(node_ptr as *const u8) };
    let m = Memory { base: 0 };
    match name {
        b"sub_fail" => m.ptr(win + 0x50).unwrap_or(0),
        b"sub_missing" => m.ptr(win + 0x58).unwrap_or(0),
        b"sub_pass" => m.ptr(win + 0x60).unwrap_or(0),
        _ => 0,
    }
}

extern "C" fn win_gui_show(gui: usize) -> usize {
    let win = gui - GuiWindow::GUI;
    unsafe { *((win + GuiWindow::OPEN) as *mut u8) = 1 };
    push_log(format!("subwin_show:{win:#x}"));
    0
}

extern "C" fn win_gui_hide(gui: usize) -> usize {
    let win = gui - GuiWindow::GUI;
    unsafe { *((win + GuiWindow::OPEN) as *mut u8) = 0 };
    push_log(format!("subwin_hide:{win:#x}"));
    0
}

extern "C" fn ctrl_show(ctrl: usize) -> usize {
    push_log(format!("show:{ctrl:#x}"));
    0
}

extern "C" fn ctrl_hide(ctrl: usize) -> usize {
    push_log(format!("hide:{ctrl:#x}"));
    0
}

extern "C" fn ctrl_enable(ctrl: usize, enabled: usize) -> usize {
    push_log(format!("enable:{ctrl:#x}:{enabled}"));
    0
}

extern "C" fn ctrl_frame(ctrl: usize, frame: usize) -> usize {
    push_log(format!("frame:{ctrl:#x}:{}", frame as i32));
    0
}

extern "C" fn ctrl_script_hide(ctrl: usize) -> usize {
    push_log(format!("script_hide:{ctrl:#x}"));
    0
}

extern "C" fn ctrl_script_clear(ctrl: usize) -> usize {
    push_log(format!("script_clear:{ctrl:#x}"));
    0
}

extern "C" fn ctrl_right_click(ctrl: usize, allow: usize) -> usize {
    push_log(format!("right_click:{ctrl:#x}:{allow}"));
    0
}

extern "C" fn button_name(button: usize) -> usize {
    button + 0x38
}

extern "C" fn shield_display_index(ctrl: usize, index: usize) -> usize {
    push_log(format!("shield_display_idx:{ctrl:#x}:{}", index as i32));
    0
}

extern "C" fn shield_set_index(ctrl: usize, index: usize) -> usize {
    push_log(format!("shield_index:{ctrl:#x}:{}", index as i32));
    0
}

extern "C" fn shield_get_node(ctrl: usize) -> usize {
    Memory { base: 0 }.ptr(ctrl + 0x10).unwrap_or(0)
}

extern "C" fn shield_node_get_type(node: usize) -> usize {
    Memory { base: 0 }.ptr(node + 0x08).unwrap_or(0)
}

extern "C" fn signal_subscribe(emitter: usize, receiver: usize) -> usize {
    let button = emitter - BUTTON_SIGNAL_EMITTER;
    push_log(format!("subscribe:{button:#x}:{receiver:#x}"));
    0
}

extern "C" fn signal_unsubscribe(emitter: usize, receiver: usize) -> usize {
    let button = emitter - BUTTON_SIGNAL_EMITTER;
    push_log(format!("unsubscribe:{button:#x}:{receiver:#x}"));
    0
}

extern "C" fn set_textbox_text(tb: usize, str_ptr: usize, flag: usize) -> usize {
    assert_eq!(flag, 0);
    let text = String::from_utf8_lossy(unsafe { game_string::text(str_ptr as *const u8) }).into_owned();
    push_log(format!("textbox_text:{tb:#x}:{text}"));
    0
}

#[test]
fn a_scripted_receiver_is_guarded_even_before_the_first_snapshot() {
    let _publication = super::super::test_publication_lock();
    let button = DisplayedObjectId::from_addr(0x922);
    let host = HostWindowId::from_addr(0x923);
    remember_button(button, host).unwrap();
    assert!(missing_scripted_button_snapshot(button));
    scripted_control_destroyed(button);
    assert!(!missing_scripted_button_snapshot(button));
    remember_button(button, host).unwrap();
    scripted_window_destroyed(host);
    assert!(!missing_scripted_button_snapshot(button));
}

fn retry_scripted_click(m: &Memory, button: DisplayedObjectId, order: BoundAction) {
    use super::super::GuiInputs;
    let bus = world_executor();
    let binding = order.lifetime();
    let command = OrderedCommand::CustomButton(order.custom_button_command().unwrap().clone());
    let province = Object::new(8).u64(0, 1);
    for (live, slot) in [(false, Some(province.at())), (false, None), (true, None)] {
        let slots = bus.saturate_events();
        order.clone().submit_receiver_with_slot(m, button, bus.capture_press(binding), 0, slot);
        let serial = GuiInputs::pending_serial().unwrap();
        if slot.is_some() {
            province.set(0, &0usize.to_le_bytes());
        } else if !live {
            m.write(button.addr() + gui::GuiElement::VISIBLE, &[0]).unwrap();
        }
        bus.release_events(slots);
        GuiInputs::retry(m, 0);
        assert!(!GuiInputs::has_pending());
        assert_eq!(bus.metrics().pending_ordered_inputs, usize::from(live));
        m.write(button.addr() + gui::GuiElement::VISIBLE, &[1]).unwrap();
        if live {
            let dispatch = bus.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered input") };
            assert_eq!(task.inputs.len(), 1);
            assert_eq!(task.inputs[0].serial, serial);
            assert_eq!(task.inputs[0].payload, InputPayload::Command { binding, command: command.clone() });
            bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });
        }
    }
}

#[test]
fn scripted_gui_receiver_without_a_definition_uses_projected_child_scope() {
    let _publication = super::super::test_publication_lock();
    let m = Memory { base: 0 };
    let receiver = Object::new(0x300)
        .u8(gui::GuiElement::VISIBLE, 1)
        .points_to(0, Object::new(0xa8).u64(gui::GuiElement::NAME, button_name as *const () as usize as u64))
        .string(0x38, "nested_btn");
    let button = DisplayedObjectId::from_addr(receiver.at());
    let child = Object::new(0x100)
        .points_to(0, Object::new(0x78).u64(WIN_FIND_BUTTON_SLOT, win_find_button as *const () as usize as u64))
        .u64(0x10, receiver.at() as u64)
        .points_to(WINDOW_DEFINITION, Object::new(0x300).points_to(DEF_BUTTONS_DATA, Object::new(32).string(0, "nested_btn")).i32(DEF_BUTTONS_COUNT, 1));
    let root = Object::new(0x100)
        .points_to(0, Object::new(0x188).u64(WIN_FIND_SUBWINDOW_SLOT, win_find_subwindow as *const () as usize as u64))
        .u64(0x60, child.at() as u64)
        .points_to(WINDOW_DEFINITION, Object::new(0x300).points_to(DEF_SUBWINDOWS_HEAD, Object::new(0x30).string(0, "sub_pass")));
    let host = HostWindowId::from_addr(root.at());
    let owner = HostWindowId::from_addr(child.at());
    let fra = Tag(0x0100_0001_0041_5246);
    install_world();
    let _pass = GuiPassGuard::enter(&m, None);
    let p = projection(host, ScriptedHostScope::player(fra));
    let tree = ScriptedWindowTreeEval {
        children: vec![named_child(
            "sub_pass",
            CustomWindowGate::Unscripted,
            Some(ScriptedWindowTreeEval { buttons: vec![named_button("nested_btn", ScriptedButtonEval::MissingDefinition)], ..Default::default() }),
        )],
        ..Default::default()
    };
    remember_button(button, owner).unwrap();
    assert!(missing_scripted_button_snapshot(button));
    assert!(receiver_order(&m, button, None).unwrap().is_none());
    apply_scripted_window(&m, ShieldHelperId::NONE, p, &tree).unwrap();
    assert!(!missing_scripted_button_snapshot(button));
    assert!(bound_scripted_control(button).is_none());
    let order = receiver_order(&m, button, None).unwrap().unwrap();
    assert_eq!(order.custom_button_command(), Some(&p.scope.click_payload("nested_btn")));
    retry_scripted_click(&m, button, order);
    assert_eq!(scripted_control_at(&m, host, button).unwrap().unwrap().name.as_bytes(), b"nested_btn");
    assert!(scripted_control_at(&m, host, DisplayedObjectId::from_addr(0xabc)).unwrap().is_none());
    receiver.set(0x38 + game_string::SIZE, &0u64.to_le_bytes());
    assert!(receiver_order(&m, button, None).unwrap().is_none());
    receiver.set(0x38 + game_string::SIZE, &257u64.to_le_bytes());
    assert!(receiver_order(&m, button, None).unwrap().is_none());
    receiver.set(0x38 + game_string::SIZE, &8u64.to_le_bytes());
    receiver.set(0x38, b"bad\0name");
    assert!(receiver_order(&m, button, None).is_err());
    expire_bindings(host);
    assert!(missing_scripted_button_snapshot(button));
    scripted_window_destroyed(host);
    assert!(registered_window(button).is_none());
    assert!(projected_window(owner).is_none());
}

#[test]
fn both_walkers_reject_excess_entries_and_deep_unscripted_containers() {
    let m = Memory { base: 0 };
    let vtable = Object::new(WIN_FIND_SUBWINDOW_SLOT + 8).u64(WIN_FIND_SUBWINDOW_SLOT, win_find_subwindow as *const () as usize as u64);
    let def = Object::new(0x300).i32(DEF_BUTTONS_COUNT, 513);
    let win = Object::new(0x100).u64(0, vtable.at() as u64).u64(WINDOW_DEFINITION, def.at() as u64);
    let host = HostWindowId::from_addr(win.at());
    let mut tree = ScriptedWindowTreeEval::default();
    let p = Projection { host, scope: ScriptedHostScope::player(Tag(0)), lifetime: BindingLifetime::NONE, publication: PublicationSeq::new(0) };
    let check = |eval: &ScriptedWindowTreeEval| {
        assert!(extract_scripted_window_tree_spec(&m, host).is_err());
        assert!(apply_scripted_window(&m, ShieldHelperId::NONE, p, eval).is_err());
    };
    check(&tree);
    def.set(DEF_BUTTONS_COUNT, &0i32.to_le_bytes());
    let node = Object::new(0x30).string(0, "sub_pass");
    def.set(DEF_SUBWINDOWS_HEAD, &node.at().to_le_bytes());
    node.set(SUBWINDOW_NODE_NEXT, &node.at().to_le_bytes());
    check(&tree);
    node.set(SUBWINDOW_NODE_NEXT, &0usize.to_le_bytes());
    win.set(0x60, &win.at().to_le_bytes());
    for _ in 0..MAX_SCRIPTED_GUI_DEPTH {
        let subtree = std::mem::take(&mut tree);
        tree.children.push(named_child("sub_pass", CustomWindowGate::Unscripted, Some(subtree)));
    }
    check(&tree);
}

#[test]
fn click_custom_button_uses_from_as_target_only_when_both_target_country_and_province_are_absent() {
    let fra = Tag(0x0100_0001_0041_5246);
    let eng = Tag(0x0100_0002_0047_4e45);

    // Player scope: neither target country nor province -> target becomes `from`.
    let player_cmd = ScriptedHostScope::player(fra).click_payload("mission_preview_btn");
    assert_eq!(player_cmd.from, fra);
    assert_eq!(player_cmd.target_country, fra);
    assert_eq!(player_cmd.province, ScriptedProvince::NONE);

    // Target-country host (e.g. viewing subject ENG's missions as FRA): keeps `eng`.
    let target_cmd = ScriptedHostScope::target_country(fra, eng).click_payload("mission_preview_btn");
    assert_eq!(target_cmd.from, fra);
    assert_eq!(target_cmd.target_country, eng);
    assert_eq!(target_cmd.province, ScriptedProvince::NONE);

    // Province host (`Some(ProvinceId)`, no target country): keeps invalid `Tag(0)`, does NOT overwrite with `from`!
    let prov_cmd = ScriptedHostScope::province(fra, ScriptedProvince::some(183)).click_payload("prov_script_btn");
    assert_eq!(prov_cmd.from, fra);
    assert!(!prov_cmd.target_country.valid());
    assert_eq!(prov_cmd.province, ScriptedProvince::some(183));
}

#[test]
fn traversal_leaves_missing_definitions_untouched_orders_show_before_enable_and_skips_failed_or_missing_subtrees() {
    let _publication = super::super::test_publication_lock();
    register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    image.function(TEXT_SET.rva(), set_textbox_text as *const ());
    let m = image.memory();
    let _ = take_log();

    use gui::classes::{BUTTON, ICON, TEXT_BOX};
    for class in [BUTTON, ICON, TEXT_BOX] {
        image.u64(class + CTRL_SHOW_SLOT, ctrl_show as *const () as u64).u64(class + CTRL_HIDE_SLOT, ctrl_hide as *const () as u64);
    }
    for class in [BUTTON, ICON] {
        image
            .u64(class + CTRL_ENABLE_SLOT, ctrl_enable as *const () as u64)
            .u64(class + CTRL_SET_FRAME_SLOT, ctrl_frame as *const () as u64)
            .u64(class + CTRL_SCRIPT_HIDE_SLOT, ctrl_script_hide as *const () as u64)
            .u64(class + CTRL_SCRIPT_CLEAR_HIDE_SLOT, ctrl_script_clear as *const () as u64);
    }
    image
        .u64(BUTTON + CTRL_ALLOW_RIGHT_CLICK_SLOT, ctrl_right_click as *const () as u64)
        .u64(BUTTON + SHIELD_SET_INDEX_SLOT, shield_set_index as *const () as u64);
    let win_vtable = Object::new(0x190)
        .u64(WIN_FIND_BUTTON_SLOT, win_find_button as *const () as usize as u64)
        .u64(WIN_FIND_TEXTBOX_SLOT, win_find_textbox as *const () as usize as u64)
        .u64(WIN_FIND_ICON_SLOT, win_find_icon as *const () as usize as u64)
        .u64(WIN_FIND_SUBWINDOW_SLOT, win_find_subwindow as *const () as usize as u64);
    let win_gui_vtable =
        Object::new(0xa0).u64(CTRL_SHOW_SLOT, win_gui_show as *const () as usize as u64).u64(CTRL_HIDE_SLOT, win_gui_hide as *const () as usize as u64);

    let btn_a = Object::new(0x300).u64(0, m.at(BUTTON) as u64);
    let untouched_btn = Object::new(0x300).u64(0, m.at(BUTTON) as u64).u8(0x100, 0x5a);
    let tb_main = Object::new(0x200).u64(0, m.at(TEXT_BOX) as u64).u8(TEXTBOX_SCRIPT_HIDDEN, 1);
    let icon_main = Object::new(0x200).u64(0, m.at(ICON) as u64);
    let nested_btn = Object::new(0x300).u64(0, m.at(BUTTON) as u64);

    let root_btns = Object::new(2 * game_string::OBJECT).string(0, "btn_a").string(game_string::OBJECT, "untouched_btn");
    let root_tbs = Object::new(game_string::OBJECT).string(0, "tb_main");
    let root_icons = Object::new(game_string::OBJECT).string(0, "icon_main");

    let node_pass = Object::new(0x30).string(0, "sub_pass").u64(SUBWINDOW_NODE_NEXT, 0);
    let node_missing = Object::new(0x30).string(0, "sub_missing").u64(SUBWINDOW_NODE_NEXT, node_pass.at() as u64);
    let node_fail = Object::new(0x30).string(0, "sub_fail").u64(SUBWINDOW_NODE_NEXT, node_missing.at() as u64);

    let skipped_btns = Object::new(game_string::OBJECT).string(0, "skipped_btn");
    let fail_def = Object::new(0x300).u8(DEF_IS_CUSTOM_WINDOW, 1).u64(DEF_BUTTONS_DATA, skipped_btns.at() as u64).i32(DEF_BUTTONS_COUNT, 1);
    let missing_def = Object::new(0x300).u8(DEF_IS_CUSTOM_WINDOW, 1).u64(DEF_BUTTONS_DATA, skipped_btns.at() as u64).i32(DEF_BUTTONS_COUNT, 1);
    let nested_btns = Object::new(game_string::OBJECT).string(0, "nested_btn");
    let pass_def = Object::new(0x300).u8(DEF_IS_CUSTOM_WINDOW, 1).u64(DEF_BUTTONS_DATA, nested_btns.at() as u64).i32(DEF_BUTTONS_COUNT, 1);

    let sub_fail = Object::new(0x100)
        .u64(0, win_vtable.at() as u64)
        .u64(GuiWindow::GUI, win_gui_vtable.at() as u64)
        .u64(WINDOW_DEFINITION, fail_def.at() as u64)
        .u8(GuiWindow::OPEN, 1);
    let sub_missing = Object::new(0x100)
        .u64(0, win_vtable.at() as u64)
        .u64(GuiWindow::GUI, win_gui_vtable.at() as u64)
        .u64(WINDOW_DEFINITION, missing_def.at() as u64)
        .u8(GuiWindow::OPEN, 1);
    let sub_pass = Object::new(0x100)
        .u64(0, win_vtable.at() as u64)
        .u64(0x10, nested_btn.at() as u64)
        .u64(GuiWindow::GUI, win_gui_vtable.at() as u64)
        .u64(WINDOW_DEFINITION, pass_def.at() as u64)
        .u8(GuiWindow::OPEN, 0);

    let root_def = Object::new(0x300)
        .u64(DEF_BUTTONS_DATA, root_btns.at() as u64)
        .i32(DEF_BUTTONS_COUNT, 2)
        .u64(DEF_TEXTBOXES_DATA, root_tbs.at() as u64)
        .i32(DEF_TEXTBOXES_COUNT, 1)
        .u64(DEF_ICONS_DATA, root_icons.at() as u64)
        .i32(DEF_ICONS_COUNT, 1)
        .u64(DEF_SUBWINDOWS_HEAD, node_fail.at() as u64);

    let root_win = Object::new(0x100)
        .u64(0, win_vtable.at() as u64)
        .u64(0x10, btn_a.at() as u64)
        .u64(0x20, untouched_btn.at() as u64)
        .u64(0x40, tb_main.at() as u64)
        .u64(0x48, icon_main.at() as u64)
        .u64(0x50, sub_fail.at() as u64)
        .u64(0x58, sub_missing.at() as u64)
        .u64(0x60, sub_pass.at() as u64)
        .u64(WINDOW_DEFINITION, root_def.at() as u64);

    let fra = Tag(0x0100_0001_0041_5246);
    install_world();
    let _pass = GuiPassGuard::enter(m, None);
    let host_id = HostWindowId::from_addr(root_win.at());
    let p = projection(host_id, ScriptedHostScope::player(fra));
    let mut tree = ScriptedWindowTreeEval {
        buttons: vec![named_button("btn_a", frame(-2, false)), named_button("untouched_btn", ScriptedButtonEval::MissingDefinition)],
        text_boxes: vec![NamedTextBoxEval { name: "tb_main".into(), eval: ScriptedTextBoxEval::Visible { text: GameText::from_bytes(b"Hello EU4").unwrap() } }],
        icons: vec![NamedIconEval { name: "icon_main".into(), eval: ScriptedIconEval::Visible { frame: SpriteFrame::new(3) } }],
        children: vec![
            named_child("sub_fail", CustomWindowGate::HiddenByPotential, None),
            named_child("sub_missing", CustomWindowGate::MissingDefinition, None),
            named_child(
                "sub_pass",
                CustomWindowGate::Passing,
                Some(ScriptedWindowTreeEval { buttons: vec![named_button("nested_btn", ScriptedButtonEval::Hidden)], ..Default::default() }),
            ),
        ],
    };
    assert!(apply_scripted_window(m, ShieldHelperId::NONE, p, &tree).unwrap());

    // Untouched button was completely untouched!
    assert_eq!(m.u8(untouched_btn.at() + 0x100).unwrap(), 0x5a);
    // `sub_missing` had no definition: its `GuiWindow::OPEN` byte stayed `1` and its subtree was skipped!
    assert_eq!(m.u8(sub_missing.at() + GuiWindow::OPEN).unwrap(), 1);
    assert_eq!(m.u8(tb_main.at() + TEXTBOX_SCRIPT_HIDDEN).unwrap(), 0);

    let log = take_log();
    assert_eq!(
        log,
        vec![
            // `btn_a`: clear_hide -> show BEFORE enable -> signed frame!
            format!("script_clear:{:#x}", btn_a.at()),
            format!("show:{:#x}", btn_a.at()),
            format!("enable:{:#x}:0", btn_a.at()),
            format!("frame:{:#x}:-2", btn_a.at()),
            // `tb_main`
            format!("show:{:#x}", tb_main.at()),
            format!("textbox_text:{:#x}:Hello EU4", tb_main.at()),
            // `icon_main`
            format!("script_clear:{:#x}", icon_main.at()),
            format!("show:{:#x}", icon_main.at()),
            format!("frame:{:#x}:3", icon_main.at()),
            // `sub_fail` hidden and subtree skipped; `sub_missing` untouched and subtree skipped; `sub_pass` shown and recursed!
            format!("subwin_hide:{:#x}", sub_fail.at()),
            format!("subwin_show:{:#x}", sub_pass.at()),
            format!("script_hide:{:#x}", nested_btn.at()),
        ]
    );

    // Disabled `btn_a` (`trigger: false`) still records its hover intent metadata!
    let bound_a = bound_scripted_control(DisplayedObjectId::from_addr(btn_a.at())).expect("disabled button must retain hover binding");
    assert!(bound_a.visible);
    assert!(!bound_a.eligible);
    assert_eq!(bound_a.scope, p.scope);
    assert!(bound_a.click.is_none());

    // A different publication carrying identical visuals permits frame reuse.
    let next = Projection { publication: p.publication.next(), ..p };
    assert!(!apply_scripted_window(m, ShieldHelperId::NONE, next, &tree).unwrap());
    tree.icons[0].eval = ScriptedIconEval::Visible { frame: SpriteFrame::new(4) };
    assert!(apply_scripted_window(m, ShieldHelperId::NONE, next, &tree).unwrap());

    // The same name in a sibling container has an independent gate and frame.
    fail_def.set(DEF_IS_CUSTOM_WINDOW, &[0]);
    fail_def.set(DEF_BUTTONS_DATA, &nested_btns.at().to_le_bytes());
    sub_fail.set(0x10, &untouched_btn.at().to_le_bytes());
    tree.children[0] = named_child(
        "sub_fail",
        CustomWindowGate::Unscripted,
        Some(ScriptedWindowTreeEval { buttons: vec![named_button("nested_btn", frame(5, true))], ..Default::default() }),
    );
    apply_scripted_window(m, ShieldHelperId::NONE, p, &tree).unwrap();
    let sibling = DisplayedObjectId::from_addr(untouched_btn.at());
    assert!(bound_scripted_control(sibling).unwrap().eligible);
    assert!(!bound_scripted_control(DisplayedObjectId::from_addr(nested_btn.at())).unwrap().visible);
    assert!(take_log().contains(&format!("frame:{:#x}:5", sibling.addr())));
    let nested = DisplayedObjectId::from_addr(nested_btn.at());
    let child = HostWindowId::from_addr(sub_pass.at());
    remember_button(nested, child).unwrap();
    assert!(missing_scripted_button_snapshot(nested));
    scripted_window_destroyed(child);
    assert!(registered_window(nested).is_none());
    assert!(bound_scripted_control(nested).is_none());
    assert!(bound_scripted_control(sibling).unwrap().eligible);
    expire_bindings(host_id);
    assert!(bound_scripted_control(sibling).unwrap().click.is_none());
    scripted_window_destroyed(host_id);
    assert!(bound_scripted_control(DisplayedObjectId::from_addr(btn_a.at())).is_none());
}

#[test]
fn short_button_subclass_only_receives_original_index() {
    register_checked(&crate::drawing::tests::declared());
    let m = Memory { base: 0 };
    let vtable = Object::new(0x2c8).u64(gui::GuiButton::SET_COUNTRY, 1).u64(SHIELD_SET_INDEX_SLOT, shield_set_index as *const () as usize as u64);
    // Eight canary bytes immediately beyond the 0x298-byte object.
    let button = Object::new(0x298 + 8).u64(0, vtable.at() as u64).u64(0x298, u64::MAX);
    let visual = ShieldVisual::standard_atlas(Tag(0x0100_fffe_0000_0000), ShieldAtlasSlot(900));
    let _ = take_log();
    apply_pure_shield_visual(&m, button.at(), &visual).unwrap();
    assert_eq!(m.u64(button.at() + 0x298).unwrap(), u64::MAX);
    assert_eq!(m.i32(button.at() + SHIELD_BUTTON_DISPLAY_TAG_INDEX).unwrap(), 0);
    assert_eq!(take_log(), [format!("shield_index:{:#x}:-2", button.at())]);
}

#[test]
fn missing_catalog_and_failed_pattern_resolution_preserve_the_standard_atlas() {
    extern "C" fn fail(_catalog: usize, _id: u32, block: *mut u8) -> usize {
        push_log("failed");
        unsafe { block.write_bytes(0x77, 32) };
        0x100
    }
    register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    let m = image.memory();
    image.function(RESOLVE_FLAG_PATTERN_TEXTURE.rva(), fail as *const ());
    let _ = take_log();
    let mut expected = [0; 32];
    expected[16..24].fill(0xff);
    for catalog in [0, 123] {
        image.u64(FLAG_PATTERN_CATALOG, catalog);
        assert_eq!(pattern_block(m, ShieldPatternTextureId(345)).unwrap(), expected);
        assert_eq!(take_log().len(), usize::from(catalog != 0));
    }
}

#[test]
fn negative_shield_index_uses_resolved_slot_and_warms_pattern_even_without_nodes() {
    extern "C" fn resolve_pattern(catalog: usize, id: u32, block: *mut u8) -> usize {
        push_log(format!("resolve:{catalog}:{id}"));
        unsafe { block.write_bytes(77, 32) };
        1
    }
    register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    let m = image.memory();
    image.u64(FLAG_PATTERN_CATALOG, 0);
    let node = Object::new(0x320)
        .points_to(0, Object::new(0x280).u64(SHIELD_NODE_TYPE_SLOT, shield_node_get_type as *const () as usize as u64))
        .points_to(8, Object::new(0x10).u32(SHIELD_TYPE_KIND_OFFSET, MASKED_SHIELD_KIND))
        .u64(SHIELD_NODE_CLEAR_QWORD, u64::MAX);
    let button = Object::new(0x2a0)
        .points_to(
            0,
            Object::new(0x2c8)
                .u64(gui::GuiButton::SET_COUNTRY, m.at(gui::functions::SET_COUNTRY) as u64)
                .u64(0x130, shield_display_index as *const () as usize as u64)
                .u64(SHIELD_SET_INDEX_SLOT, shield_set_index as *const () as usize as u64)
                .u64(BUTTON_SHIELD_NODE_SLOT, shield_get_node as *const () as usize as u64),
        )
        .u64(SHIELD_BUTTON_MAIN_NODE, node.at() as u64)
        .u64(0x10, node.at() as u64);
    let tag = Tag(0x0100_fffd_0000_0000);
    assert!(ShieldVisual::from_nonnegative_tag(tag).is_none());
    let visual = ShieldVisual {
        mode: ShieldVisualMode::CustomPattern {
            colors: [ShieldFlagColor { kind: 8, ..Default::default() }; 3],
            emblem: 12,
            texture_id: ShieldPatternTextureId(345),
        },
        ..ShieldVisual::standard_atlas(tag, ShieldAtlasSlot(1300))
    };
    let _ = take_log();
    apply_pure_shield_visual(m, button.at(), &visual).unwrap();
    assert_eq!(m.i32(button.at() + SHIELD_BUTTON_DISPLAY_TAG_INDEX).unwrap(), -3);
    assert_eq!(m.i32(node.at() + SHIELD_NODE_TAG_INDEX).unwrap(), -3);
    assert_eq!(m.u64(node.at() + SHIELD_NODE_CLEAR_QWORD).unwrap(), 0);
    assert_eq!(m.i32(node.at() + SHIELD_NODE_ATLAS_SLOT).unwrap(), 1300);
    assert_eq!(m.i32(node.at() + SHIELD_EMBLEM_INDEX).unwrap(), 12);
    assert_eq!(m.u32(node.at() + SHIELD_COLOR_2).unwrap(), 8);
    assert_eq!(m.bytes(node.at() + SHIELD_PREPARED_TEXTURE, 32).unwrap(), standard_atlas_block());
    assert_eq!(take_log(), [format!("shield_index:{:#x}:-3", button.at())]);
    image.u64(FLAG_PATTERN_CATALOG, 123).function(RESOLVE_FLAG_PATTERN_TEXTURE.rva(), resolve_pattern as *const ());
    button.set(SHIELD_BUTTON_MAIN_NODE, &[0; 8]);
    apply_pure_shield_visual(m, button.at(), &visual).unwrap();
    assert_eq!(m.bytes(node.at() + SHIELD_PREPARED_TEXTURE, 32).unwrap(), [77; 32]);
    button.set(0x10, &[0; 8]);
    apply_pure_shield_visual(m, button.at(), &visual).unwrap();
    assert_eq!(take_log().iter().filter(|s| *s == "resolve:123:345").count(), 2);
}

#[test]
fn custom_shield_projects_pure_visuals_onto_masked_node_and_preserves_receiver_order() {
    let _publication = super::super::test_publication_lock();
    let m = Memory { base: 0 };
    let _ = take_log();

    register_checked(&crate::drawing::tests::declared());
    let shield_type = Object::new(0x20).u32(SHIELD_TYPE_KIND_OFFSET, MASKED_SHIELD_KIND);
    let node_vtable = Object::new(0x290).u64(SHIELD_NODE_TYPE_SLOT, shield_node_get_type as *const () as usize as u64);
    let shield_node = Object::new(0x330).u64(0, node_vtable.at() as u64).u64(0x08, shield_type.at() as u64);

    let ctrl_vtable = Object::new(0x310)
        .u64(CTRL_ENABLE_SLOT, ctrl_enable as *const () as usize as u64)
        .u64(CTRL_SHOW_SLOT, ctrl_show as *const () as usize as u64)
        .u64(gui::GuiButton::SET_COUNTRY, m.at(gui::functions::SET_COUNTRY) as u64)
        .u64(gui::GuiElement::NAME, button_name as *const () as usize as u64)
        .u64(0x130, shield_display_index as *const () as usize as u64)
        .u64(CTRL_ALLOW_RIGHT_CLICK_SLOT, ctrl_right_click as *const () as usize as u64)
        .u64(SHIELD_SET_INDEX_SLOT, shield_set_index as *const () as usize as u64)
        .u64(BUTTON_SHIELD_NODE_SLOT, shield_get_node as *const () as usize as u64)
        .u64(CTRL_SCRIPT_CLEAR_HIDE_SLOT, ctrl_script_clear as *const () as usize as u64);
    let emitter_vtable = Object::new(0x20)
        .u64(SIGNAL_SUBSCRIBE_SLOT, signal_subscribe as *const () as usize as u64)
        .u64(SIGNAL_UNSUBSCRIBE_SLOT, signal_unsubscribe as *const () as usize as u64);
    let win_vtable = Object::new(0x190).u64(WIN_FIND_BUTTON_SLOT, win_find_button as *const () as usize as u64);

    let helper = ShieldHelperId::from_addr(0x70_0000);
    let open_recv = helper.addr() + SHIELD_OPEN_COUNTRY_RECEIVER;
    let right_recv = helper.addr() + SHIELD_RIGHT_CLICK_RECEIVER;
    let old_script_recv = 0x80_0138usize;
    let new_script_recv = 0x90_0999usize;

    let node3 = Object::new(0x20).u64(SIGNAL_NODE_RECEIVER, right_recv as u64).u64(SIGNAL_NODE_NEXT, 0);
    let node2 = Object::new(0x20).u64(SIGNAL_NODE_RECEIVER, old_script_recv as u64).u64(SIGNAL_NODE_NEXT, node3.at() as u64);
    let node1 = Object::new(0x20).u64(SIGNAL_NODE_RECEIVER, open_recv as u64).u64(SIGNAL_NODE_NEXT, node2.at() as u64);

    let shield = Object::new(0x300)
        .u8(gui::GuiElement::VISIBLE, 1)
        .u64(0, ctrl_vtable.at() as u64)
        .string(0x38, "shield_b")
        .u64(SHIELD_BUTTON_MAIN_NODE, shield_node.at() as u64)
        .u64(0x10, shield_node.at() as u64)
        .u64(BUTTON_SIGNAL_EMITTER, emitter_vtable.at() as u64)
        .u64(BUTTON_SIGNAL_HEAD, node1.at() as u64);
    let shield_id = DisplayedObjectId::from_addr(shield.at());

    assert!(replace_shield_script_receiver(&m, shield_id, old_script_recv, new_script_recv).unwrap());
    assert_eq!(m.ptr(node1.at() + SIGNAL_NODE_RECEIVER).unwrap(), open_recv);
    assert_eq!(m.ptr(node2.at() + SIGNAL_NODE_RECEIVER).unwrap(), new_script_recv);
    assert_eq!(m.ptr(node3.at() + SIGNAL_NODE_RECEIVER).unwrap(), right_recv);

    let btns = Object::new(game_string::OBJECT).string(0, "shield_b");
    let def = Object::new(0x300).u64(DEF_BUTTONS_DATA, btns.at() as u64).i32(DEF_BUTTONS_COUNT, 1);
    let win = Object::new(0x100).u64(0, win_vtable.at() as u64).u64(0x18, shield.at() as u64).u64(WINDOW_DEFINITION, def.at() as u64);
    let win_id = HostWindowId::from_addr(win.at());

    // Colonial nation `C00` (index 0x55 = 85) displaying parent `SPA` (index 0x2a = 42) with colonial fourth tint!
    let c00 = Tag(0x0101_0055_0030_3043);
    let colonial_tint = ShieldFlagColor { kind: 7, rgba: [0x3f00_0000, 0x3e80_0000, 0x3e00_0000, 0x3f80_0000], white: 0 };
    let visual = ShieldVisual {
        displayed_tag_index: 42,
        displayed_atlas_slot: ShieldAtlasSlot(42),
        colonial_tint: Some(colonial_tint),
        ..ShieldVisual::from_nonnegative_tag(c00).unwrap()
    };

    install_world();
    let _pass = GuiPassGuard::enter(&m, None);
    let p = projection(win_id, ScriptedHostScope::player(c00));
    let tree = |open_country| ScriptedWindowTreeEval {
        buttons: vec![named_button(
            "shield_b",
            ScriptedButtonEval::Visible { enabled: true, appearance: ScriptedButtonAppearance::Shield { visual, open_country } },
        )],
        ..Default::default()
    };
    apply_scripted_window(&m, helper, p, &tree(true)).unwrap();

    // Saved tag at `button + 0x298` is `c00`, masked shield node received colonial tint + 0.5 blend + `-1` emblem & `-1` cell_x!
    assert_eq!(m.u64(shield.at() + BUTTON_SAVED_SHIELD_TAG).unwrap(), c00.0);
    assert_eq!(m.u32(shield_node.at() + SHIELD_COLOR_3).unwrap(), 7);
    assert_eq!(m.u32(shield_node.at() + SHIELD_COLONIAL_BLEND).unwrap(), 0.5_f32.to_bits());
    assert_eq!(m.i32(shield_node.at() + SHIELD_EMBLEM_INDEX).unwrap(), -1);
    assert_eq!(m.i32(shield_node.at() + SHIELD_PREPARED_TEXTURE + 16).unwrap(), -1);

    let first_log = take_log();
    assert!(!first_log.iter().any(|e| e.starts_with("shield_display_idx:")));
    assert_eq!(m.i32(shield.at() + SHIELD_BUTTON_DISPLAY_TAG_INDEX).unwrap(), 42);
    assert_eq!(m.i32(shield_node.at() + SHIELD_NODE_ATLAS_SLOT).unwrap(), 42);
    let action = super::super::resolve(0, shield.at()).unwrap();
    assert!(!action.local());
    let credential = action.credential(&m, shield_id).unwrap();
    assert!(action.apply(&m, 0, credential.press_stamp).is_err());
    assert!(action.still_bound(&m, shield.at(), &credential).unwrap());
    let order = receiver_order(&m, shield_id, None).unwrap().unwrap();
    assert_eq!(order.custom_button_command(), bound_scripted_control(shield_id).unwrap().click.as_ref());
    retry_scripted_click(&m, shield_id, order);
    shield.set(0x38, b"shield_c");
    assert!(receiver_order(&m, shield_id, None).unwrap().is_none());
    shield.set(0x38, b"shield_b");
    assert!(first_log.contains(&format!("shield_index:{:#x}:85", shield.at())));
    assert!(!first_log.iter().any(|e| e.starts_with("subscribe:") || e.starts_with("unsubscribe:")));

    // Flip `open_country` to `false`: unsubscribes only `open_recv`.
    apply_scripted_window(&m, helper, p, &tree(false)).unwrap();
    assert!(super::super::resolve(0, shield.at()).unwrap().local());
    assert!(!action.still_bound(&m, shield.at(), &credential).unwrap());
    let second_log = take_log();
    assert!(second_log.contains(&format!("unsubscribe:{:#x}:{open_recv:#x}", shield.at())));
    assert!(!second_log.iter().any(|e| e.contains(&format!("{right_recv:#x}"))));

    scripted_control_destroyed(shield_id);
    scripted_window_destroyed(win_id);
    assert!(bound_scripted_control(shield_id).is_none());
}

#[test]
fn extract_tree_spec_captures_live_controls_and_custom_window_hierarchy_plus_diplomacy_and_missions_scopes() {
    let m = Memory { base: 0 };
    let fra = Tag(0x0100_0001_0041_5246);
    let eng = Tag(0x0100_0002_0047_4e45);

    let missions_page = Object::new(0x200).u64(MISSIONS_TARGET_COUNTRY, eng.0).u64(MISSIONS_FROM_COUNTRY, fra.0);
    assert_eq!(extract_missions_host_scope(&m, HostWindowId::from_addr(missions_page.at())).unwrap(), ScriptedHostScope::target_country(fra, eng));

    let diplo_page = Object::new(0x200).u64(DIPLOMACY_TARGET_COUNTRY, eng.0).u64(DIPLOMACY_FROM_COUNTRY, fra.0);
    assert_eq!(extract_diplomacy_host_scope(&m, HostWindowId::from_addr(diplo_page.at())).unwrap(), ScriptedHostScope::target_country(fra, eng));

    let win_vtable = Object::new(0x190)
        .u64(WIN_FIND_BUTTON_SLOT, win_find_button as *const () as usize as u64)
        .u64(WIN_FIND_TEXTBOX_SLOT, win_find_textbox as *const () as usize as u64)
        .u64(WIN_FIND_ICON_SLOT, win_find_icon as *const () as usize as u64)
        .u64(WIN_FIND_SUBWINDOW_SLOT, win_find_subwindow as *const () as usize as u64);

    let dummy_ctrl = Object::new(0x40);
    let child_btns = Object::new(game_string::OBJECT).string(0, "nested_btn");
    let child_def = Object::new(0x300).u8(DEF_IS_CUSTOM_WINDOW, 1).u64(DEF_BUTTONS_DATA, child_btns.at() as u64).i32(DEF_BUTTONS_COUNT, 1);
    let child_win = Object::new(0x100).u64(0, win_vtable.at() as u64).u64(0x10, dummy_ctrl.at() as u64).u64(WINDOW_DEFINITION, child_def.at() as u64);

    let sub_node = Object::new(0x30).string(0, "sub_pass").u64(SUBWINDOW_NODE_NEXT, 0);
    let root_btns = Object::new(2 * game_string::OBJECT).string(0, "btn_a").string(game_string::OBJECT, "ghost_btn");
    let root_tbs = Object::new(game_string::OBJECT).string(0, "tb_main");
    let root_icons = Object::new(game_string::OBJECT).string(0, "icon_main");
    let root_def = Object::new(0x300)
        .u64(DEF_BUTTONS_DATA, root_btns.at() as u64)
        .i32(DEF_BUTTONS_COUNT, 2)
        .u64(DEF_TEXTBOXES_DATA, root_tbs.at() as u64)
        .i32(DEF_TEXTBOXES_COUNT, 1)
        .u64(DEF_ICONS_DATA, root_icons.at() as u64)
        .i32(DEF_ICONS_COUNT, 1)
        .u64(DEF_SUBWINDOWS_HEAD, sub_node.at() as u64);
    let root_win = Object::new(0x100)
        .u64(0, win_vtable.at() as u64)
        .u64(0x10, dummy_ctrl.at() as u64)
        .u64(0x40, dummy_ctrl.at() as u64)
        .u64(0x48, dummy_ctrl.at() as u64)
        .u64(0x60, child_win.at() as u64)
        .u64(WINDOW_DEFINITION, root_def.at() as u64);

    let spec = extract_scripted_window_tree_spec(&m, HostWindowId::from_addr(root_win.at())).unwrap().expect("spec must exist");
    assert_eq!(spec.validate_bounds().unwrap(), 5);
    assert_eq!(spec.buttons, vec![ScriptedControlName::from("btn_a")]);
    assert_eq!(spec.text_boxes, vec![ScriptedControlName::from("tb_main")]);
    assert_eq!(spec.icons, vec![ScriptedControlName::from("icon_main")]);
    assert_eq!(spec.children.len(), 1);
    assert_eq!(spec.children[0].name, ScriptedControlName::from("sub_pass"));
    assert!(spec.children[0].is_scripted);
    assert_eq!(spec.children[0].subtree.buttons, vec![ScriptedControlName::from("nested_btn")]);
}

#[test]
fn demand_rebinds_across_scope_and_context_and_only_a_matching_lease_projects() {
    let _lock = super::super::test_publication_lock();
    let m = Memory { base: 0 };
    install_world();
    let bus = world_executor();
    let button = Object::new(0x300).string(0x38, "btn_a").points_to(
        0,
        Object::new(0x310)
            .u64(gui::GuiElement::NAME, button_name as *const () as usize as u64)
            .u64(CTRL_SCRIPT_CLEAR_HIDE_SLOT, ctrl_script_clear as *const () as usize as u64)
            .u64(CTRL_SHOW_SLOT, ctrl_show as *const () as usize as u64)
            .u64(CTRL_ENABLE_SLOT, ctrl_enable as *const () as usize as u64)
            .u64(CTRL_SET_FRAME_SLOT, ctrl_frame as *const () as usize as u64),
    );
    let element = DisplayedObjectId::from_addr(button.at());
    let def = Object::new(0x300).points_to(DEF_BUTTONS_DATA, Object::new(32).string(0, "btn_a")).i32(DEF_BUTTONS_COUNT, 1);
    let window = Object::new(0x100)
        .points_to(0, Object::new(0x78).u64(WIN_FIND_BUTTON_SLOT, win_find_button as *const () as usize as u64))
        .u64(0x10, button.at() as u64)
        .points_to(GuiWindow::GUI, Object::new(0xa8).u64(gui::GuiElement::NAME, button_name as *const () as usize as u64))
        .string(GuiWindow::GUI + 0x38, "mod_host")
        .u64(WINDOW_DEFINITION, def.at() as u64)
        .u8(GuiWindow::OPEN, 1);
    let host = HostWindowId::from_addr(window.at());
    let scope = ScriptedHostScope::province(FRA, ScriptedProvince::from_raw(0));
    remember_button(element, host).unwrap();
    let before = scripted_window_replacements();
    let _ = take_log();
    let pass = GuiPassGuard::enter(&m, None);
    refresh(&m, host, scope);
    demand::refresh(&m, host, scope);
    assert_eq!(bus.metrics().tracked_demands, 1);
    assert!(missing_scripted_button_snapshot(element));
    assert_eq!(host_name(host).unwrap().as_bytes(), b"mod_host");
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected a pure demand") };
    assert_eq!(task.queries.len(), 1);
    let query = task.queries.remove(0);
    assert!(matches!(query.scope, crate::drawing::publication::DemandScope::HostWindow { scope: s, .. } if s == scope));
    let tree = ScriptedWindowTreeEval { buttons: vec![named_button("btn_a", frame(-7, true))], ..Default::default() };
    task.build.builder().insert_demand(query, ResolvedDemand::CustomGuiWindow(tree)).unwrap();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    demand::refresh(&m, host, scope);
    assert!(take_log().is_empty());
    assert_eq!(scripted_window_replacements(), before);
    drop(pass);
    window.set(GuiWindow::OPEN, &[0]);
    let pass = GuiPassGuard::enter(&m, None);
    assert!(take_log().is_empty());
    assert_eq!(scripted_window_replacements(), before);
    window.set(GuiWindow::OPEN, &[1]);
    with_active_lease(|lease| reproject_host(&m, host, lease)).unwrap();
    assert!(take_log().contains(&format!("frame:{:#x}:-7", button.at())));
    assert_eq!(scripted_window_replacements(), before + 1);
    let bound = bound_scripted_control(element).unwrap();
    assert!(!bound.lifetime.is_none());
    let payload = scope.click_payload("btn_a");
    assert_eq!(payload.province.id(), Some(0));
    assert!(!payload.target_country.valid());
    assert_eq!(bound.click, Some(payload.clone()));
    let order = receiver_order(&m, element, None).unwrap().unwrap();
    let stamp = bus.capture_press(bound.lifetime);
    order.enqueue_with_press(stamp).unwrap();
    assert_eq!(scripted_window_replacements(), before + 2);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered input") };
    assert_eq!(task.inputs.len(), 1);
    assert_eq!(task.inputs[0].payload, InputPayload::Command { binding: bound.lifetime, command: OrderedCommand::CustomButton(payload) });
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });

    scripted_control_destroyed(element);
    assert_eq!(bus.metrics().tracked_demands, 0);
    assert!(host_name(host).is_none());
    assert!(bound_scripted_control(element).is_none());
    remember_button(element, host).unwrap();
    demand::refresh(&m, host, scope);
    assert_eq!(bus.metrics().tracked_demands, 1);
    assert!(missing_scripted_button_snapshot(element));
    assert!(receiver_order(&m, element, None).unwrap().is_none());

    demand::refresh(&m, host, ScriptedHostScope::player(FRA));
    assert!(missing_scripted_button_snapshot(element));
    assert_eq!(bus.metrics().tracked_demands, 1);
    demand::refresh(&m, host, scope);
    assert!(missing_scripted_button_snapshot(element));
    assert_eq!(bus.metrics().tracked_demands, 1);
    assert_eq!(scripted_window_replacements(), before + 2);
    drop(pass);
    let eng = Tag(0x0100_0002_0047_4e45);
    bus.switch_viewer(true, Viewer::Player(eng)).unwrap();
    assert!(host_name(host).is_none());
    assert_eq!(bus.metrics().tracked_demands, 0);
    demand::refresh(&m, host, scope);
    assert_eq!(bus.metrics().tracked_demands, 1);
    def.set(DEF_BUTTONS_COUNT, &0i32.to_le_bytes());
    demand::refresh(&m, host, scope);
    assert_eq!(bus.metrics().tracked_demands, 0);
    assert!(host_name(host).is_none());
    def.set(DEF_BUTTONS_COUNT, &1i32.to_le_bytes());
    demand::refresh(&m, host, scope);
    bus.publish_initial(Revision::new(4), |_| Ok(())).unwrap();
    window.set(GuiWindow::DEAD, &[1]);
    drop(GuiPassGuard::enter(&m, None));
    assert_eq!(bus.metrics().tracked_demands, 0);
    assert_eq!(scripted_window_replacements(), before + 2);
    window.set(GuiWindow::DEAD, &[0]);
    demand::refresh(&m, host, scope);
    assert_eq!(bus.metrics().tracked_demands, 1);
    scripted_window_destroyed(host);
    assert_eq!(bus.metrics().tracked_demands, 0);
    assert!(registered_window(element).is_none());
}
