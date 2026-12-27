use super::*;
use eu4_harmony_core_native::{objects::GuiWindow, test_image::Object};

const FRA: Tag = Tag(0x0100_0001_0041_5246);

fn install() {
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
}

fn text(main: &str, delayed: &str) -> HoverRouteOutcome {
    HoverRouteOutcome::Resolved(HoverContent::with_flags(
        GameText::from_bytes(main).unwrap(),
        GameText::from_bytes(delayed).unwrap(),
        HoverFlags::from_raw([0, 1, 1, 0]),
    ))
}

fn aggregate() -> Object {
    Object::new(published::POSITION + 8).string(0, "old").string(game_string::OBJECT, "stale")
}

extern "C" fn name(gui: usize) -> usize {
    gui + 8
}
extern "C" fn find_button(window: usize, _: usize) -> usize {
    Memory { base: 0 }.ptr(window + 0x10).unwrap()
}
extern "C" fn noop(_: usize) -> usize {
    0
}
extern "C" fn set(_: usize, _: usize) -> usize {
    0
}

fn host(button: &Object, host_name: &str) -> Object {
    let def =
        Object::new(0x300).points_to(scripted::DEF_BUTTONS_DATA, Object::new(game_string::OBJECT).string(0, "preview")).i32(scripted::DEF_BUTTONS_COUNT, 1);
    Object::new(0x110)
        .points_to(0, Object::new(0x80).u64(scripted::WIN_FIND_BUTTON_SLOT, find_button as *const () as u64))
        .u64(0x10, button.at() as u64)
        .points_to(GuiWindow::GUI, Object::new(0xb0).u64(GuiElement::NAME, name as *const () as u64))
        .string(GuiWindow::GUI + 8, host_name)
        .u8(GuiWindow::OPEN, 1)
        .points_to(scripted::WINDOW_DEFINITION, def)
}

fn disabled_button() -> Object {
    preview_button(true)
}

fn preview_button(disabled: bool) -> Object {
    let vtable = Object::new(0x310)
        .u64(scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT, noop as *const () as u64)
        .u64(scripted::CTRL_SHOW_SLOT, noop as *const () as u64)
        .u64(scripted::CTRL_ENABLE_SLOT, set as *const () as u64)
        .u64(scripted::CTRL_SET_FRAME_SLOT, set as *const () as u64)
        .u64(GuiElement::NAME, name as *const () as u64);
    Object::new(0x2a0).points_to(0, vtable).string(8, "preview").u8(GuiElement::VISIBLE, 1).u8(0x289, u8::from(disabled))
}

fn project(build: &mut CheckedOutBuild, demands: Vec<DemandKey>) {
    project_button(build, demands, false)
}

fn project_button(build: &mut CheckedOutBuild, demands: Vec<DemandKey>, enabled: bool) {
    for query in demands {
        let eval = ScriptedWindowTreeEval {
            buttons: vec![NamedButtonEval {
                name: ScriptedControlName::try_from_str("preview").unwrap(),
                eval: ScriptedButtonEval::Visible { enabled, appearance: ScriptedButtonAppearance::Frame(SpriteFrame::new(1)) },
            }],
            ..Default::default()
        };
        build.builder().insert_demand(query, ResolvedDemand::CustomGuiWindow(eval)).unwrap();
    }
}

fn answer(outcome: HoverRouteOutcome) -> OrderedHoverInput {
    let bus = world_executor();
    assert_eq!(bus.metrics().pending_ordered_inputs, 1);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!("expected an ordered hover") };
    let item = task.inputs.pop().unwrap();
    let InputPayload::HoverScript(hover) = item.payload else { panic!("expected a hover") };
    project(task.build.as_mut().unwrap(), task.demands);
    let report = OrderedInputReport::HoverEvaluated { ticket: item.ticket, target: hover.target, intent: hover.intent, binding: hover.binding, outcome };
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: vec![report], ..Default::default() });
    hover
}

#[test]
fn only_confirmed_hits_submit_the_first_state_scope_and_native_keeps_its_shortcut_step() {
    let _lock = panels::test_publication_lock();
    install();
    let m = &Memory { base: 0 };
    let bus = world_executor();
    let button = disabled_button();
    let window = host(&button, "state_window");
    let host = HostWindowId::from_addr(window.at());
    let hit = DisplayedObjectId::from_addr(button.at());
    let scope = ScriptedHostScope::province(FRA, ScriptedProvince::some(183));
    let out = aggregate();
    let before = scripted::scripted_window_replacements();
    assert!(!window_hover(m, host, out.at(), DisplayedObjectId::from_addr(123), scope, false).unwrap());
    assert_eq!(scripted::scripted_window_replacements(), before);
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    for _ in 0..2 {
        begin_pass(hit);
        assert!(!window_hover(m, host, out.at(), hit, scope, true).unwrap());
        assert!(!window_hover(m, host, out.at(), hit, ScriptedHostScope::player(FRA), true).unwrap());
        assert!(!player_hover(m, out.at(), hit).unwrap());
    }
    assert_eq!(scripted::scripted_window_replacements(), before + 6);
    let hover = answer(text("Province", "Effect"));
    assert_eq!(hover.route, HoverRoute::StateWindow);
    assert_eq!(hover.scope, DemandScope::HostWindow { host_window: ContentKey::new("state_window").unwrap(), scope });
    assert!(bus.metrics().pickup_pinned);
    begin_pass(hit);
    assert!(window_hover(m, host, out.at(), hit, scope, true).unwrap());
    assert!(!bus.metrics().pickup_pinned);
    assert_eq!(game_string::read(m, out.at()).unwrap(), b"Province");
    assert_eq!(game_string::read(m, out.at() + game_string::OBJECT).unwrap(), b"Effect");
    assert_eq!(m.bytes(out.at() + published::FLAGS, 4).unwrap(), [0, 1, 1, 0]);
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);

    begin_pass(hit);
    assert!(!player_hover(m, out.at(), hit).unwrap());
    let fallback = answer(text("Player", ""));
    assert_eq!(fallback.route, HoverRoute::PlayerFallbackOnly);
    assert!(fallback.target.get() > hover.target.get());
    begin_pass(hit);
    assert!(player_hover(m, out.at(), hit).unwrap());
    assert_eq!(game_string::read(m, out.at()).unwrap(), b"Player");
    assert!(game_string::read(m, out.at() + game_string::OBJECT).unwrap().is_empty());
}

#[test]
fn a_scripted_province_button_keeps_its_binding_from_demand_to_dispatch() {
    let _lock = panels::test_publication_lock();
    install();
    let bus = world_executor();
    let m = &Memory { base: 0 };
    let button = preview_button(false);
    let window = host(&button, "mod_host");
    let host = HostWindowId::from_addr(window.at());
    let hit = DisplayedObjectId::from_addr(button.at());
    let scope = ScriptedHostScope::province(FRA, ScriptedProvince::from_raw(0));
    scripted::remember_button(hit, host).unwrap();
    {
        let _pass = GuiPassGuard::enter(m, None);
        scripted::refresh(m, host, scope);
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected a window demand") };
        assert_eq!(task.queries.len(), 1);
        assert!(matches!(task.queries[0].scope, DemandScope::HostWindow { scope: s, .. } if s == scope));
        project_button(&mut task.build, task.queries, true);
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        assert!(scripted::missing_scripted_button_snapshot(hit));
    }
    let _pass = GuiPassGuard::enter(m, None);
    let bound = scripted::bound_scripted_control(hit).unwrap();
    let payload = scope.click_payload("preview");
    assert_eq!(bound.click.as_ref(), Some(&payload));
    bound.bound_action.unwrap().enqueue_with_press(bus.capture_press(bound.lifetime)).unwrap();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected an ordered click") };
    assert_eq!(task.inputs.len(), 1);
    assert_eq!(task.inputs[0].payload, InputPayload::Command { binding: bound.lifetime, command: OrderedCommand::CustomButton(payload) });
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });
    scripted::scripted_control_destroyed(hit);
    scripted::scripted_window_destroyed(host);
}

#[test]
fn disabled_topbar_button_uses_one_ticket_across_gui_and_native_and_releases_on_destruction() {
    let _lock = panels::test_publication_lock();
    install();
    let bus = world_executor();
    let m = &Memory { base: 0 };
    let button = disabled_button();
    let window = host(&button, "topbar");
    let host = HostWindowId::from_addr(window.at());
    let hit = DisplayedObjectId::from_addr(button.at());
    let out = aggregate();
    {
        let _pass = GuiPassGuard::enter(m, None);
        scripted::refresh(m, host, ScriptedHostScope::player(FRA));
    }
    assert_eq!(bus.metrics().tracked_demands, 1);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected window projection") };
    project(&mut task.build, task.queries);
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    {
        let _pass = GuiPassGuard::enter(m, None);
        let bound = scripted::bound_scripted_control(hit).unwrap();
        assert!(bound.visible && !bound.eligible);
        assert_eq!(snapshot_hover(m, hit).unwrap(), SnapshotHover::Pending);
        begin_pass(hit);
        assert!(!player_hover(m, out.at(), hit).unwrap());
    }
    let first = answer(text("Disabled", "Reason"));
    assert_eq!(first.route, HoverRoute::PlayerFallbackOnly);
    assert!(!first.binding.is_none());
    {
        let _pass = GuiPassGuard::enter(m, None);
        let SnapshotHover::Ready(content) = snapshot_hover(m, hit).unwrap() else { panic!("expected a completed answer") };
        assert_eq!(content.main, b"Disabled");
        assert_eq!(content.delayed, b"Reason");
        begin_pass(hit);
        assert!(player_hover(m, out.at(), hit).unwrap());
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        begin_pass(DisplayedObjectId::NONE);
        assert_eq!(snapshot_hover(m, hit).unwrap(), SnapshotHover::Pending);
    }
    let second = answer(HoverRouteOutcome::Unhandled);
    assert!(second.target.get() > first.target.get());
    assert!(bus.metrics().pickup_pinned);
    scripted::scripted_control_destroyed(hit);
    assert!(!bus.metrics().pickup_pinned);
    scripted::scripted_window_destroyed(host);
}

#[test]
fn unhandled_script_keeps_one_definition_demand_across_display_turns() {
    use eu4_harmony_core_world::domain::dialogs;
    let _lock = panels::test_publication_lock();
    install();
    let bus = world_executor();
    let m = &Memory { base: 0 };
    let button = disabled_button();
    let window = host(&button, "topbar");
    let host = HostWindowId::from_addr(window.at());
    let hit = DisplayedObjectId::from_addr(button.at());
    {
        let _pass = GuiPassGuard::enter(m, None);
        scripted::refresh(m, host, ScriptedHostScope::player(FRA));
    }
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected window projection") };
    project(&mut task.build, task.queries);
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    let hover = || {
        let _pass = GuiPassGuard::enter(m, None);
        snapshot_hover(m, hit).unwrap()
    };
    assert_eq!(hover(), SnapshotHover::Pending);
    answer(HoverRouteOutcome::Unhandled);
    assert_eq!(hover(), SnapshotHover::Pending);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected a definition demand") };
    let main = GameText::from_bytes("main").unwrap();
    let delayed = GameText::from_bytes("later").unwrap();
    for query in task.queries {
        if matches!(query.operation, PureOperation::Dialogs(_)) {
            let tip = dialogs::Snapshot::Hover { main: main.clone(), delayed: delayed.clone() };
            task.build.builder().insert_demand(query, ResolvedDemand::Dialogs(Box::new(tip))).unwrap();
        } else {
            project(&mut task.build, vec![query]);
        }
    }
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    for _ in 0..2 {
        assert_eq!(hover(), SnapshotHover::Ready(HoverContent::new(main.clone(), delayed.clone()).into()));
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    }
    scripted::scripted_control_destroyed(hit);
    scripted::scripted_window_destroyed(host);
    super::super::demands::clear();
}

#[test]
fn empty_answers_clear_both_native_strings_but_only_a_shortcut_keeps_them_visible() {
    let _lock = panels::test_publication_lock();
    let m = &Memory { base: 0 };
    let out = aggregate();
    assert!(!write_answer(m, out.at(), Some(HoverRouteOutcome::Unhandled), true).unwrap());
    assert!(!write_answer(m, out.at(), Some(HoverRouteOutcome::TerminatedClaimedEmpty), false).unwrap());
    assert_eq!(game_string::read(m, out.at()).unwrap(), b"old");
    assert!(write_answer(m, out.at(), Some(HoverRouteOutcome::TerminatedClaimedEmpty), true).unwrap());
    assert!(game_string::read(m, out.at()).unwrap().is_empty());
    assert!(game_string::read(m, out.at() + game_string::OBJECT).unwrap().is_empty());
    assert_eq!(m.bytes(out.at() + published::FLAGS, 4).unwrap(), HoverFlags::DEFAULT.to_raw());
    for shortcut in ["", "G"] {
        let button = Object::new(0x2a0)
            .u64(0, classes::BUTTON as u64)
            .points_to(GuiButton::DEFINITION, Object::new(GuiButton::SHORTCUT + 32).string(GuiButton::SHORTCUT, shortcut));
        let hit = DisplayedObjectId::from_addr(button.at());
        let result = settled(m, hit, Some(HoverRouteOutcome::TerminatedClaimedEmpty)).unwrap();
        if shortcut.is_empty() {
            assert_eq!(result, SnapshotHover::Dismiss);
        } else {
            assert_eq!(result, SnapshotHover::Ready(HoverContent::empty().into()));
        }
    }
    assert_eq!(format_shortcut_template(b"Shortcut: $KEY|Y$", b"F1"), b"Shortcut: \xa7YF1\xa7!");
}
