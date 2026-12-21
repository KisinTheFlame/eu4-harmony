//! Exercise the installed entry stubs against a synthetic button. No world
//! or country manager is mapped in this image.
use super::*;
use eu4_harmony_core_native::{
    points::{Action as Hook, GameFunction, Place},
    speed_up,
};
use eu4_harmony_core_render::drawing::SPEED_UP;

pub(super) const FRA: Tag = Tag(0x0100_0001_0041_5246);
pub(super) const ENG: Tag = Tag(0x0100_0002_0047_4e45);
pub(super) const HAB: Tag = Tag(0x0100_0003_0042_4148);
const REFRESH: &str = "update scripted window controls";
const POST: &str = "post custom button click with host scopes";
const WAR_TAXES: &str = "toggle war taxes";

fn entry<const N: usize>(what: &str) -> GameFunction<N> {
    let point = (SPEED_UP.points)().into_iter().find(|p| p.what == what).unwrap();
    let Place::Rva(rva) = point.place else { panic!("missing RVA for {what}") };
    GameFunction::at(rva)
}

extern "C" fn find_button(host: usize, _name: usize) -> usize {
    eu4_harmony_core_native::hooked_memory().ptr(host + 0x10).unwrap()
}

extern "C" fn name(button: usize) -> usize {
    button + 0x38
}

extern "C" fn noop(_button: usize, _value: usize) {}

extern "C" fn native_signal(button: usize, event: usize, host: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    // The open-country listener runs first. On release the host also
    // loses its projection. On double click it stays live for reentry.
    m.write(host + scripted::DIPLOMACY_TARGET_COUNTRY, &HAB.0.to_le_bytes()).unwrap();
    m.write(host + scripted::COLONISATION_PROVINCE_PTR, &[0; 8]).unwrap();
    if m.u32(event + MouseInput::KIND).unwrap() == 4 {
        entry(REFRESH).call(&m, [host, FRA.0 as usize, HAB.0 as usize, usize::MAX]).unwrap();
    }
    entry("colonisation scripted click").call(&m, [host, button]).unwrap();
    entry(POST).call(&m, [button, FRA.0 as usize, HAB.0 as usize, usize::MAX]).unwrap();
}

pub(super) fn hooked_image() -> Image {
    let bus = world_executor();
    bus.install_world(true, panels::SessionId::new(1).unwrap(), panels::Viewer::Player(FRA)).unwrap();
    bus.publish_initial(panels::Revision::new(1), |_| Ok(())).unwrap();
    let image = image();
    eu4_harmony_core_native::set_memory(*image.memory());
    for point in points().into_iter().chain((SPEED_UP.points)()) {
        if let (Place::Rva(rva), Hook::Replace { with, original }) = (point.place, point.action) {
            if rva == BUTTON_INPUT {
                original.store(native_signal as *const () as usize, std::sync::atomic::Ordering::Release);
            }
            if rva == BUTTON_INPUT || point.what.ends_with(" scripted click") || matches!(point.what, REFRESH | POST | WAR_TAXES) {
                image.function(rva, with as *const ());
            }
        }
    }
    for slot in [
        scripted::CTRL_SHOW_SLOT,
        scripted::CTRL_ENABLE_SLOT,
        scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT,
        scripted::SHIELD_SET_INDEX_SLOT,
        scripted::CTRL_SET_FRAME_SLOT,
    ] {
        image.u64(classes::BUTTON + slot, noop as *const () as usize as u64);
    }
    image.u64(classes::BUTTON + GuiElement::NAME, name as *const () as usize as u64);
    image
}

pub(super) fn window(button: &Object, key: &str) -> Object {
    use eu4_harmony_core_native::objects::gui::GuiWindow;

    Object::new(0x580)
        .points_to(0, Object::new(0x78).u64(scripted::WIN_FIND_BUTTON_SLOT, find_button as *const () as usize as u64))
        .u64(0x10, button.at() as u64)
        .points_to(GuiWindow::GUI, Object::new(0xb0).u64(GuiElement::NAME, name as *const () as usize as u64))
        .string(GuiWindow::GUI + 0x38, "countryview")
        .points_to(
            scripted::WINDOW_DEFINITION,
            Object::new(0x300).points_to(scripted::DEF_BUTTONS_DATA, Object::new(32).string(0, key)).i32(scripted::DEF_BUTTONS_COUNT, 1),
        )
}

pub(super) fn project(m: &Memory, host: &Object, scope: ScriptedHostScope, key: &str, eval: ScriptedButtonEval) {
    let bus = world_executor();
    let refresh = || entry(REFRESH).call(m, [host.at(), scope.from.0 as usize, scope.target_country.0 as usize, usize::MAX]).unwrap();
    refresh();
    assert_eq!(bus.metrics().tracked_demands, 1);
    let task = bus.receive_simulation().unwrap();
    let panels::SimulationWork::PureDemand(mut demand) = task.work else { panic!("expected a scripted window demand") };
    let query = &demand.queries[0];
    let tree = panels::ScriptedWindowTreeEval { buttons: vec![panels::NamedButtonEval { name: key.into(), eval }], ..Default::default() };
    demand.build.builder().insert_demand(query.key.clone(), query.intent, query.binding, panels::ResolvedDemand::CustomGuiWindow(tree)).unwrap();
    bus.complete_simulation(task.token, panels::SimulationCompletion { build: Some(demand.build), ..Default::default() });
    refresh();
}

pub(super) fn assert_one_click(scope: ScriptedHostScope, key: &str) {
    let bus = world_executor();
    assert_eq!(bus.metrics().pending_ordered_inputs, 1);
    let task = bus.receive_simulation().unwrap();
    let panels::SimulationWork::OrderedInputs(batch) = task.work else { panic!("expected an ordered input") };
    let item = &batch.inputs[0];
    let report = panels::OrderedInputReport::CommandPosted { ticket: item.ticket, postponements: 0, settled: Some(panels::TicketOutcome::Executed) };
    bus.complete_simulation(task.token, panels::SimulationCompletion { input_reports: vec![report], ..Default::default() });
    let panels::InputPayload::Command { binding, command } = &item.payload else { panic!("expected a command") };
    assert!(!binding.is_none());
    assert_eq!(*command, panels::OrderedCommand::CustomButton(scope.click_payload(key)));
}

pub(super) fn in_child() -> bool {
    // Hook memory is a process-wide OnceLock. Keep the synthetic image
    // and original trampoline out of unrelated tests.
    const CHILD: &str = "EU4_HARMONY_SCRIPTED_HOOK_TEST";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"), "{output:?}");
        return false;
    }
    true
}

#[test]
fn scripted_hooks_preserve_an_admitted_shield_click_and_handle_player_hosts_without_world_reads() {
    if !in_child() {
        return;
    }
    let _lock = panels::test_publication_lock();
    let image = hooked_image();
    let m = image.memory();
    let manager = Object::new(0x250);
    let button = control(m, &manager).string(0x38, "shield").u8(GuiButton::DOUBLE_CLICK, 1);
    let host = window(&button, "shield");
    let id = HostWindowId::from_addr(host.at());
    let scope = ScriptedHostScope::target_country(FRA, ENG);
    let eval = ScriptedButtonEval::Visible {
        enabled: true,
        appearance: ScriptedButtonAppearance::Shield { visual: panels::ShieldVisual::from_nonnegative_tag(ENG).unwrap(), open_country: true },
    };
    for kind in [4, MouseInput::DOUBLE] {
        host.set(scripted::DIPLOMACY_TARGET_COUNTRY, &ENG.0.to_le_bytes());
        host.set(scripted::COLONISATION_PROVINCE_PTR, &1usize.to_le_bytes());
        project(m, &host, scope, "shield", eval);
        let _pass = GuiPassGuard::enter(m, None);
        let press = Press::resolve(m, 0, button.at()).unwrap();
        assert!(!press.action.local());
        let down = Object::new(0x80).u32(MouseInput::KIND, MouseInput::PRESSED).u32(MouseInput::BUTTON, 1);
        assert!(native_allowed(m, button.at(), down.at()).unwrap());
        native_end(m, down.at()).unwrap();
        assert!(super::super::super::events::native_press(button.at(), false).is_some());
        let event = Object::new(0x80).u32(MouseInput::KIND, kind).u32(MouseInput::BUTTON, 1);
        GameFunction::at(BUTTON_INPUT).call(m, [button.at(), event.at(), host.at()]).unwrap();
        native_end(m, event.at()).unwrap();
        assert_eq!(m.u64(host.at() + scripted::DIPLOMACY_TARGET_COUNTRY).unwrap(), HAB.0);
        assert_eq!(m.ptr(host.at() + scripted::COLONISATION_PROVINCE_PTR).unwrap(), 0);
        assert_eq!(scripted::missing_scripted_button_snapshot(DisplayedObjectId::from_addr(button.at())), kind == 4);
        assert_one_click(scope, "shield");
        scripted_window_destroyed(id);
    }

    let scope = ScriptedHostScope::player(FRA);
    project(m, &host, scope, "shield", eval);
    let _pass = GuiPassGuard::enter(m, None);
    for what in ["colonisation scripted click", "siege scripted click"] {
        entry(what).call(m, [host.at(), button.at()]).unwrap();
        assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
    }
    // Check only pointer presence. Neither sentinel can be dereferenced.
    host.set(scripted::COLONISATION_PROVINCE_PTR, &1usize.to_le_bytes());
    host.set(scripted::SIEGE_PROVINCE_PTR, &1usize.to_le_bytes());
    let hosts = (SPEED_UP.points)().into_iter().filter(|p| p.what.ends_with(" scripted click")).collect::<Vec<_>>();
    assert_eq!(hosts.len(), 10);
    for host_click in &hosts {
        let before = panels::scripted_window_replacements();
        entry(host_click.what).call(m, [host.at(), button.at()]).unwrap();
        assert_eq!(panels::scripted_window_replacements(), before + 1);
        assert_one_click(scope, "shield");
    }
    entry(POST).call(m, [button.at(), HAB.0 as usize, ENG.0 as usize, 123]).unwrap();
    assert_one_click(scope, "shield");

    // Developer builds can leave drawing to the game. Verify all eleven
    // entry stubs tail-jump to their original functions without counting.
    speed_up::init(&[&[&SPEED_UP]], &["all".into()], &[]).unwrap();
    if speed_up::game_path(&SPEED_UP) {
        extern "C" fn original_host(_host: usize, button: usize) -> usize {
            button
        }
        extern "C" fn original_post(button: usize, _from: usize, _target: usize, _province: usize) -> usize {
            button
        }
        let before = panels::scripted_window_replacements();
        for point in hosts.into_iter().chain((SPEED_UP.points)().into_iter().filter(|p| p.what == POST)) {
            let Hook::Replace { original, .. } = point.action else { panic!("missing replacement for {}", point.what) };
            let result = if point.what == POST {
                original.store(original_post as *const () as usize, std::sync::atomic::Ordering::Release);
                entry(POST).call(m, [button.at(), 0, 0, 0])
            } else {
                original.store(original_host as *const () as usize, std::sync::atomic::Ordering::Release);
                entry(point.what).call(m, [host.at(), button.at()])
            };
            assert_eq!(result.unwrap(), button.at());
        }
        assert_eq!(panels::scripted_window_replacements(), before);
        assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
    }
    scripted_window_destroyed(id);
}

#[test]
fn war_taxes_listener_checks_the_display_and_only_admits_the_bound_transition_once() {
    use eu4_harmony_core_native::objects::gui::GuiWindow;

    if !in_child() {
        return;
    }
    extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: *mut usize) {
        assert_eq!(unsafe { std::ffi::CStr::from_ptr(name) }, c"raise_wartaxes");
        unsafe { *out = eu4_harmony_core_native::hooked_memory().ptr(root + 0x10).unwrap() };
    }
    let _lock = panels::test_publication_lock();
    let image = hooked_image();
    let m = image.memory();
    let bus = world_executor();
    let find_rva = entry::<3>("look up a button without a placeholder").rva();
    image.function(find_rva, find as *const ()).u64(eu4_harmony_core_native::objects::application::globals::APP, 0);
    let manager = Object::new(0x250);
    let button = control(m, &manager).i32(GuiButton::FRAME, 2);
    let root = Object::new(0x100).points_to(0, Object::new(0x80).u64(0x78, m.at(find_rva) as u64)).u64(0x10, button.at() as u64).u8(GuiWindow::OPEN, 1);
    let page = Object::new(0x100).u64(0xa0, root.at() as u64);
    let click = || entry(WAR_TAXES).call(m, [page.at()]).unwrap();
    let before = panels::war_taxes_projection_replacements();
    click();
    let snapshot = panels::WarTaxesSnapshot {
        actor: FRA,
        raised: false,
        frame: SpriteFrame::new(1),
        eligible: true,
        main_tooltip: Default::default(),
        delayed_tooltip: Default::default(),
    };
    bus.publish_initial(panels::Revision::new(2), |b| {
        b.set_player(panels::PublishedPlayerState { session_sender: FRA, actor_country: Some(FRA), war_taxes: Some(snapshot), ..Default::default() }).unwrap();
        Ok(())
    })
    .unwrap();
    click();
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    assert_eq!(panels::war_taxes_projection_replacements(), before);
    button.set(GuiButton::FRAME, &1i32.to_le_bytes());
    click();
    click();
    assert_eq!(panels::war_taxes_projection_replacements(), before + 1);
    assert_eq!(bus.metrics().pending_ordered_inputs, 1);
    let task = bus.receive_simulation().unwrap();
    let panels::SimulationWork::OrderedInputs(batch) = task.work else { panic!("expected war taxes") };
    let item = &batch.inputs[0];
    let report = panels::OrderedInputReport::CommandPosted { ticket: item.ticket, postponements: 0, settled: Some(panels::TicketOutcome::Executed) };
    bus.complete_simulation(task.token, panels::SimulationCompletion { input_reports: vec![report], ..Default::default() });
    assert!(matches!(item.payload, panels::InputPayload::Command {
        command: panels::OrderedCommand::WarTaxes {actor, expected_raised:false, target_raised:true}, binding
    } if actor==FRA && !binding.is_none()));
    speed_up::init(&[&[&SPEED_UP]], &["all".into()], &[]).unwrap();
    if speed_up::game_path(&SPEED_UP) {
        extern "C" fn original(page: usize) -> usize {
            page
        }
        let point = (SPEED_UP.points)().into_iter().find(|p| p.what == WAR_TAXES).unwrap();
        let Hook::Replace { original: slot, .. } = point.action else { panic!("missing war taxes replacement") };
        slot.store(original as *const () as usize, std::sync::atomic::Ordering::Release);
        assert_eq!(click(), page.at());
        assert_eq!(panels::war_taxes_projection_replacements(), before + 1);
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    }
}
