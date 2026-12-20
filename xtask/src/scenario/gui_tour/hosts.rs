use super::super::visual;
use super::*;
use eu4_harmony_remote::{
    camera::{Camera, CameraRequest},
    input::Button,
    native_ui::{NativeUiRequest, NativeWindowState},
    script::{Scope, ScriptRequest, VariableState},
    ProvinceId,
};

pub(crate) const TOP: Click = Click { x: 1136, y: 28 };
pub(crate) const ACTION: Click = Click { x: 568, y: 236 };
pub(crate) const MISSION_ACTION: Click = Click { x: 616, y: 236 };
pub(crate) const SLIDER: Click = Click { x: 400, y: 506 };
pub(crate) const NEUTRAL: Click = Click { x: 900, y: 100 };
pub(crate) const CLICKS: &str = "qa_pub_clicks";
const ACTOR: &str = "qa_pub_actor_clicks";
const PLAYER: Scope = Scope::Country(FRANCE);
const PARIS: Scope = Scope::Province(ProvinceId(183));

pub(crate) fn settle() {
    std::thread::sleep(Duration::from_millis(SETTLE_MS));
}
pub(crate) fn click(game: &mut Game, Click { x, y }: Click) -> Played<()> {
    game.ask(&InputRequest::Click { x, y, button: None, count: None, modifiers: None, scale: None })
}
pub(crate) fn visit(game: &mut Game, point: Click) -> Played<()> {
    click(game, point)?;
    settle();
    Ok(())
}
pub(crate) fn move_to(game: &mut Game, Click { x, y }: Click) -> Played<()> {
    game.ask(&InputRequest::Move { x, y, modifiers: None, scale: None })
}
pub(crate) fn press(game: &mut Game, Click { x, y }: Click, down: bool) -> Played<()> {
    let button = Some(Button::Left);
    let request = if down { InputRequest::MouseDown { x, y, button, scale: None } } else { InputRequest::MouseUp { x, y, button, scale: None } };
    game.ask(&request)
}
pub(crate) fn key(game: &mut Game, name: &str) -> Played<()> {
    let () = game.ask(&InputRequest::Key { keys: Keys::parse(name).map_err(Stop::Failed)?, repeat: None })?;
    settle();
    Ok(())
}
/// The game's own in-game load (`0x1176020`) ends by toggling its in-game
/// menu open (`0x824810`), which is modal: the player closes it before the
/// top bar takes a click again.
pub(crate) fn close_menu_after_load(game: &mut Game) -> Played<()> {
    key(game, "escape")
}

pub(crate) fn variable(game: &mut Game, scope: Scope, name: &str) -> Played<f64> {
    let state: VariableState = game.ask_as_game(&ScriptRequest::Variable { scope, name: name.into() })?;
    Ok(state.value)
}
pub(crate) fn expect(game: &mut Game, scope: Scope, name: &str, value: f64) -> Played<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let actual = variable(game, scope, name)?;
        if actual == value {
            return Ok(());
        }
        game.check(actual < value && Instant::now() < deadline, format!("{scope:?} {name}: expected {value}, got {actual}"))?;
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn flag(game: &mut Game, name: &str, set: bool) -> Played<()> {
    let scope = Scope::Global(true);
    let request = if set { ScriptRequest::SetFlag { scope, name: name.into() } } else { ScriptRequest::ClearFlag { scope, name: name.into() } };
    let () = game.ask_as_game(&request)?;
    settle();
    Ok(())
}

fn window(game: &mut Game, host: &str, child: &str, controls: &str, open: bool, blocked: bool) -> Played<()> {
    let state: NativeWindowState =
        game.ask(&NativeUiRequest::Window { window: host.into(), subwindow: Some(child.into()), controls: Some(controls.into()) })?;
    let valid = state.found
        && state.open == open
        && (!open
            || (!state.dead
                && controls.split(',').all(|name| {
                    state.controls.iter().any(|c| {
                        c.name == name && c.visible && !c.dead && (!matches!(name, "qa_pub_action" | "qa_pub_direct_prov") || c.disabled == Some(blocked))
                    })
                })));
    game.check(valid, format!("{host}/{child} expected open={open}, blocked={blocked}: {state:?}"))
}

fn gate(game: &mut Game, open: bool, blocked: bool) -> Played<()> {
    for host in ["topbar", "countryeconomyview"] {
        window(game, host, "qa_pub_gate_window", "qa_pub_action,qa_pub_shield,qa_pub_icon,qa_pub_text", open, blocked)?;
    }
    Ok(())
}

fn frame(game: &mut Game, path: &Path, name: &str, ms: u64) -> Played<Frame> {
    std::thread::sleep(Duration::from_millis(ms));
    let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale: None })?;
    let file = path.join(format!("{name}.png"));
    fs::write(&file, shot.image.bytes).map_err(io)?;
    let f = screenshot(&file)?;
    f.assert_not_blank(game, name)?;
    Ok(f)
}

pub(super) const HOVER: Region = region("action tooltip", 550, 253, 950, 440);
pub(super) const HOVER_MAIN: Region = region("action main tooltip", 616, 290, 862, 352);
pub(super) const HOVER_DELAYED: Region = region("action delayed tooltip", 616, 290, 945, 432);
pub(super) const SHORTCUT: Region = region("shortcut tooltip", 600, 293, 800, 365);
pub(super) const BUTTON: Region = region("action frame", 552, 220, 584, 252);

fn player_hosts(game: &mut Game, path: &Path) -> Played<()> {
    gate(game, true, false)?;
    // Native delayed-tooltip expansion (0x14154b0, 0x1415c4b) truncates the
    // hit timestamp to whole seconds, so a hover starting near a whole-second
    // boundary expands early; retry once from NEUTRAL right after that tick.
    let (mut base, mut initial, mut expanded, mut delta) = (None, 0.0, 0.0, 0.0);
    for attempt in 0..3 {
        move_to(game, NEUTRAL)?;
        let clean = frame(game, path, "frame_one", if attempt == 0 { 350 } else { 140 })?;
        move_to(game, ACTION)?;
        let main = frame(game, path, "hover_main", 180)?;
        let delayed = frame(game, path, "hover_delayed", 1050)?;
        initial = HOVER.difference(&clean, &main);
        expanded = HOVER.difference(&clean, &delayed);
        delta = HOVER.difference(&main, &delayed);
        base = Some(clean);
        if initial > 0.025 && expanded > initial + 0.01 && delta > 0.01 {
            break;
        }
        if !(initial > 0.025 && delta <= 0.01) {
            break;
        }
    }
    let base = base.expect("at least one hover capture");
    game.check(initial > 0.025 && expanded > initial + 0.01 && delta > 0.01, format!("expected main then delayed tooltip, differences {initial}, {expanded}"))?;
    click(game, ACTION)?;
    expect(game, PLAYER, CLICKS, 1.)?;
    expect(game, PLAYER, ACTOR, 1.)?;
    move_to(game, NEUTRAL)?;
    let after = frame(game, path, "frame_two", 350)?;
    game.check(BUTTON.difference(&base, &after) > 0.025, "action sprite did not change frame")?;
    for set in [true, false] {
        flag(game, "qa_pub_action_blocked", set)?;
        gate(game, true, set)?;
        if set {
            key(game, "alt+q")?;
            expect(game, PLAYER, CLICKS, 1.)?;
            expect(game, PLAYER, ACTOR, 1.)?;
        }
    }
    for set in [true, false] {
        flag(game, "qa_pub_gate_closed", set)?;
        gate(game, !set, false)?;
    }
    Ok(())
}

fn missions(game: &mut Game, mode: Mode, path: &Path) -> Played<(u32, u32)> {
    visit(game, MISSIONS_TAB)?;
    move_to(game, NEUTRAL)?;
    let base = frame(game, path, "shortcut_base", 350)?;
    let size = (base.width, base.height);
    move_to(game, Click { x: 616, y: 276 })?;
    let hovered = frame(game, path, "shortcut", 350)?;
    game.check(SHORTCUT.difference(&base, &hovered) > 0.025, "missing Shift+K tooltip")?;
    key(game, "shift+k")?;
    expect(game, PLAYER, "qa_pub_empty_clicks", 1.)?;
    flag(game, "qa_pub_gate_closed", true)?;
    window(game, "countrymissionsview", "qa_pub_gate_window", "qa_pub_action,qa_pub_empty_tt", false, false)?;
    key(game, "shift+k")?;
    expect(game, PLAYER, "qa_pub_empty_clicks", 1.)?;
    flag(game, "qa_pub_gate_closed", false)?;
    window(game, "countrymissionsview", "qa_pub_gate_window", "qa_pub_action,qa_pub_empty_tt", true, false)?;
    // 0xfc2a80 repositions countrymissionsview_country_list below the normal,
    // large (>= 900), or huge (>= 1080) missions background.
    let subject_shield_y = if size.1 >= 1080 {
        1012
    } else if size.1 >= 900 {
        832
    } else {
        677
    };
    visit(game, Click { x: 83, y: subject_shield_y })?;
    click(game, MISSION_ACTION)?;
    expect(game, PLAYER, ACTOR, 2.)?;
    let mut subjects = vec![];
    for tag in [*b"AMG", *b"AUV", *b"BOU", *b"FOI", *b"ORL"] {
        let scope = Scope::Country(CountryTag(tag));
        let count = variable(game, scope, CLICKS)?;
        if count != 0. {
            subjects.push(scope);
            expect(game, scope, CLICKS, 1.)?;
        }
    }
    let [subject] = subjects.as_slice() else { return Err(Stop::Failed(format!("expected one French subject, got {subjects:?}"))) };
    expect(game, PLAYER, CLICKS, 1.)?;
    if matches!(mode, Mode::Simulation) {
        // Wait past the double-click window after line 185's click so 0x1754f30
        // and 0x156aa80 deliver a held press (kind 3) rather than kind 5.
        std::thread::sleep(Duration::from_millis(550));
        press(game, MISSION_ACTION, true)?;
        // Reopen by keyboard so no second left click releases the original press.
        key(game, "escape")?;
        key(game, "f1")?;
        key(game, "8")?;
        window(game, "countrymissionsview", "qa_pub_gate_window", "qa_pub_action", true, false)?;
        press(game, MISSION_ACTION, false)?;
        settle();
        expect(game, PLAYER, CLICKS, 1.)?;
        expect(game, *subject, CLICKS, 1.)?;
        expect(game, PLAYER, ACTOR, 2.)?;
    }
    visit(game, CLOSE)?;
    Ok(size)
}

fn province_host(game: &mut Game, host: &str, y: u32) -> Played<()> {
    window(game, "provinceview", host, "qa_pub_direct_prov", true, false)?;
    // Native window inspection walks one subwindow only. Check both
    // grandchildren at their own positions by hiding just the gate.
    move_to(game, NEUTRAL)?;
    settle();
    let visible = visual::capture(game, None)?;
    flag(game, "qa_pub_gate_closed", true)?;
    let hidden = visual::capture(game, None)?;
    flag(game, "qa_pub_gate_closed", false)?;
    for x in [892, 928] {
        game.check(
            region("nested control", x, y - 16, x + 32, y + 16).difference(&visible, &hidden) > 0.05,
            format!("{host} missing nested control at {x}, {y}"),
        )?;
    }
    Ok(())
}

pub(super) fn verify_custom_gui_hosts(game: &mut Game, mode: Mode, path: &Path) -> Played<()> {
    player_hosts(game, path)?;
    let (width, height) = missions(game, mode, path)?;
    let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(183)), x: None, y: None, glide: Some(false) })?;
    let _: Camera = game.ask(&CameraRequest::Zoom { height: 220 })?;
    settle();
    visit(game, Click { x: width / 2, y: height / 2 })?;
    // provinceview is anchored LOWER_LEFT at show_position (-8, -593), and
    // 0x1344680 opens buildings_window across x = 480..877 via 0x134dd40.
    let action = Click { x: 908, y: height - 457 };
    province_host(game, "province_window", height - 457)?;
    click(game, action)?;
    expect(game, PARIS, CLICKS, 1.)?;
    expect(game, PLAYER, ACTOR, 3.)?;
    flag(game, "qa_pub_action_blocked", true)?;
    window(game, "provinceview", "province_window", "qa_pub_direct_prov", true, true)?;
    key(game, "alt+d")?;
    expect(game, PARIS, "qa_pub_prov_direct", 0.)?;
    expect(game, PLAYER, ACTOR, 3.)?;
    flag(game, "qa_pub_action_blocked", false)?;
    window(game, "provinceview", "province_window", "qa_pub_direct_prov", true, false)?;
    key(game, "alt+d")?;
    expect(game, PARIS, "qa_pub_prov_direct", 1.)?;
    expect(game, PLAYER, ACTOR, 4.)?;
    key(game, "s")?;
    province_host(game, "state_window", height - 589)?;
    click(game, Click { x: 908, y: height - 629 })?;
    expect(game, PARIS, "qa_pub_prov_direct", 2.)?;
    expect(game, PLAYER, ACTOR, 5.)?;
    key(game, "s")?;
    window(game, "provinceview", "province_window", "qa_pub_direct_prov", true, false)?;
    if matches!(mode, Mode::Simulation) {
        // Keep the button down while state_province_entry switches the province
        // in place by keyboard (0x1344090 sorts Ile-de-France rows alphabetically
        // so 0x14ea150 hits the last row, Valois 182, and 0x133c700 closes
        // state_window back to province_window).
        let valois = Scope::Province(ProvinceId(182));
        std::thread::sleep(Duration::from_millis(550));
        press(game, action, true)?;
        key(game, "s")?;
        window(game, "provinceview", "state_window", "qa_pub_direct_prov", true, false)?;
        key(game, "alt+n")?;
        window(game, "provinceview", "province_window", "qa_pub_direct_prov", true, false)?;
        settle();
        press(game, action, false)?;
        settle();
        expect(game, PARIS, CLICKS, 1.)?;
        expect(game, valois, CLICKS, 0.)?;
        expect(game, PLAYER, ACTOR, 5.)?;
        click(game, action)?;
        expect(game, valois, CLICKS, 1.)?;
        expect(game, PLAYER, ACTOR, 6.)?;
        expect(game, PARIS, CLICKS, 1.)?;
    }
    Ok(())
}
