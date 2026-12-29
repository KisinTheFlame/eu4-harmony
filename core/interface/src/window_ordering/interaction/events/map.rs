//! Map edges left over after the GUI. Native input and display-only
//! passes share one gesture, including a release in a later pass.
mod menu;
use super::*;
use eu4_harmony_core_native::{
    game_string,
    hooks::Call,
    objects::{gui::window_gui, Camera},
};
use eu4_harmony_core_render::{
    drawing::{
        interaction::{self, MapModifiers},
        panels::{self, InputPayload, OrderedInput, PauseInput, PublicationRoot},
    },
    input::GameCursor,
};
const BUILDER: usize = 0x1100;
const X: usize = 0x20;
const Y: usize = 0x24;

pub(super) fn points() -> Vec<Point> {
    let mut points = menu::points();
    points.extend([
        Point::observe(0x816ad0,"40 53 56 41 56 48 83 ec 40 4c 8d b1 08 12 00 00","route unconsumed native map events",1,Some(native_pass),None),
        Point::keep(0x155fd11,"40 84 ed 74 06 83 c9 01 89 4f 08","control sets shortcut modifier bit zero"),
        Point::keep(0x116dee3,"8b 47 14 83 f8 03 75 23 83 7f 18 01 0f 85 de f9 ff ff 48 8d 57 20 48 8b ce e8 2f 23 00 00","map left press").uses(&[MouseInput::KIND,MouseInput::BUTTON,X]),
        Point::keep(0x116df0e,"83 f8 04 0f 85 f0 05 00 00","map release"),
        Point::keep(0x116e368,"83 7f 18 02 0f 85 5a f5 ff ff","right button release"),
        Point::keep(0x116e384,"66 0f 6e 47 20 0f 5b c0 f3 0f 11 45 90 66 0f 6e 4f 24","map event coordinates").uses(&[X,Y]),
        Point::keep(0x14ea236,"48 8b 8e 40 01 00 00 48 85 c9 74 20 80 b9 c5 00 00 00 00 74 17 66 83 7f 54 00 0f 85 56 01 00 00 48 8b 01 4d 8b c4 48 8b d7 ff 50 48","priority keyboard dispatch"),
        Point::keep(0x14ea35a,"48 8b 0b 48 8b 01 4d 8b c4 48 8b d7 ff 50 48","reverse scene keyboard dispatch"),
        Point::keep(0x816f86,"48 8b be 00 11 00 00 48 8b 47 30 80 b8 f5 00 00 00 00","open macrobuilder").uses(&[BUILDER,0x30,GuiWindow::OPEN]),
        Point::keep(0x824898,"48 8b 9f 78 16 00 00 48 85 db 74 3c 48 8b 4b 38 80 b9 f5 00 00 00 00 74 2f 48 8b 43 28 48 8b b0 18 04 00 00 48 83 c1 30 48 8b 01 ff 90 90 00 00 00 48 85 f6 74 12 48 89 5c 24 50 48 8d 54 24 50 48 8b ce e8 b0 57 98 ff","ledger close and hold").uses(&[InGameIdler::OVERLAY,0x38,GuiWindow::GUI,window_gui::HIDE]),
        Point::keep(0x824944,"48 8b 8f f0 12 00 00 48 83 c1 30 48 8b 01 ff 90 88 00 00 00 48 8b 8f f0 12 00 00 48 8b 01 ff 50 60 48 8b 8f f0 12 00 00 48 8b 01 ff 90 88 01 00 00","show and raise game menu").uses(&[InGameIdler::MENU,window_gui::SHOW,0x60,0x188]),
        Point::keep(0x824ac5,"48 8b 87 00 12 00 00 c6 80 58 07 00 00 01","menu locks camera").uses(&[InGameIdler::CAMERA,Camera::LOCKED]),
        Point::keep(0x824975,"48 8b 8f f0 12 00 00 48 8b 01 4c 8b 88 c0 01 00 00","find menu_panel after hiding the subpanels").uses(&[InGameIdler::MENU, GuiWindow::FIND_WINDOW]),
        Point::keep(0x824a15,"48 8d 4b 30 48 8b 01 ff 90 88 00 00 00","show the main menu buttons").uses(&[GuiWindow::GUI,window_gui::SHOW]),
        Point::keep(0x828846,"49 8b 86 a8 12 00 00 80 78 40 00","province selection mode").uses(&[0x12a8,0x40]),
        Point::keep(0x147547b,"48 8b 89 b0 02 00 00 48 85 c9 0f 84 1e 01 00 00 48 8b 41 28 80 b8 f5 00 00 00 00 0f 84 0d 01 00 00 83 79 08 05 0f 84 03 01 00 00 41 83 f9 26 0f 85 f9 00 00 00","naval region mission picker").uses(&[0x2b0,0x28,GuiWindow::OPEN,8,0x26]),
        Point::keep(0x14755a9,"48 8b 87 28 02 00 00 48 85 c0 0f 84 93 00 00 00 48 8b 48 08 48 85 c9 0f 84 86 00 00 00 80 b9 f5 00 00 00 00","first unit area picker").uses(&[0x228,8,GuiWindow::OPEN]),
        Point::keep(0x147564c,"48 8b 87 30 02 00 00 48 85 c0 74 64 48 8b 48 08 48 85 c9 74 5b 80 b9 f5 00 00 00 00","second unit area picker").uses(&[0x230,8,GuiWindow::OPEN]),
        Point::keep(0x824b1d,"48 8b 81 00 13 00 00 48 8b 50 30","First menu subpanel").uses(&[0x1300,0x30]),
        Point::keep(0x824b35,"48 8b 81 f8 12 00 00 48 8b 50 30","Second menu subpanel").uses(&[0x12f8,0x30]),
        Point::keep(0x824bd2,"48 8b 8e 08 14 00 00","Menu controller").uses(&[0x1408]),
        Point::keep(0x824be1,"ff 50 28","Query menu controller").uses(&[0x28]),
        Point::keep(0x824cc1,"ff 50 20","Dismiss menu controller").uses(&[0x20]),
        Point::keep(0x824be8,"48 8b 86 50 14 00 00","Additional menu controller").uses(&[0x1450]),
        Point::keep(0x824bf4,"48 8b 48 28","Additional menu window").uses(&[0x28]),
        Point::keep(0x810570,"48 89 5c 24 10 55 56 57 48 83 ec 50","game menu pause"),
        Point::keep(0x82493a,"b2 01 48 8b cf e8 2c bc fe ff","pause on opening the game menu"),
    ]);
    points
}

fn opened(m: &Memory, window: usize) -> Result<bool> {
    Ok(window != 0 && m.u8(window + GuiWindow::OPEN)? != 0)
}
fn child(m: &Memory, object: usize, offset: usize) -> Result<usize> {
    if object == 0 {
        Ok(0)
    } else {
        m.ptr(object + offset)
    }
}
fn hide(m: &Memory, window: usize) -> Result<()> {
    let gui = window + GuiWindow::GUI;
    m.call(m.vslot(gui, window_gui::HIDE)?, &[gui])?;
    Ok(())
}
pub(super) fn escape(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    let cleared = interaction::clear_map(m, idler, root)?;
    let closed = panels::close_map_panels(m, idler)?;
    if cleared {
        panels::close_builder_on_gui(m, idler, true)?;
        return Ok(());
    }
    if closed || panels::close_builder_on_gui(m, idler, false)? || panels::close_province_panels(m, idler)? || panels::close_country_pages(m, idler)? {
        return Ok(());
    }
    let ledger = m.ptr(idler + InGameIdler::OVERLAY)?;
    let panel = child(m, ledger, 0x38)?;
    if opened(m, panel)? {
        hide(m, panel)?;
        panels::defer_native_pause_removal(panels::HostWindowId::from_addr(ledger));
        return Ok(());
    }
    if matches!(root.viewer, panels::Viewer::Observe { country_in_view: Some(_), .. }) {
        return panels::submit_input(root, InputPayload::ClearCountryInView);
    }
    toggle_menu(m, idler, root)
}

fn toggle_menu(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if menu == 0 {
        return Ok(());
    }
    if opened(m, menu)? {
        close_menu(m, idler, menu)?;
        return Ok(());
    }
    let bus = panels::world_executor();
    if !bus.pause_snapshot().is_paused() {
        let pause = OrderedInput::new(
            panels::next_input_serial(),
            root.session,
            root.incarnation,
            root.viewer_serial,
            InputPayload::Pause(PauseInput::SetPlayerPaused(true)),
        );
        let retry = pause.clone();
        match panels::GuiInputs::submit(
            root,
            pause.serial,
            || bus.submit(pause),
            move |m, live, _| {
                if live == 0 {
                    return Err(panels::SubmitRefusal::Full);
                }
                if live != idler || m.ptr(live + InGameIdler::MENU) != Ok(menu) || opened(m, menu) != Ok(false) {
                    return Err(panels::SubmitRefusal::Expired);
                }
                panels::world_executor().submit(retry.clone())?;
                if let Err(error) = show_menu(m, live, menu) {
                    eu4_harmony_core_base::log_once!("ui: menu display failed: {error}");
                }
                Ok(())
            },
        ) {
            Ok(panels::Admission::Deferred) => return Ok(()),
            Err(reason) => return Err(format!("menu pause refused: {reason:?}")),
            Ok(panels::Admission::Accepted(_)) => {}
        }
    }
    show_menu(m, idler, menu)
}

fn close_menu(m: &Memory, idler: usize, menu: usize) -> Result<()> {
    let first = child(m, m.ptr(idler + 0x1300)?, 0x30)?;
    let second = child(m, m.ptr(idler + 0x12f8)?, 0x30)?;
    let controller = m.ptr(idler + 0x1408)?;
    let extra = child(m, m.ptr(idler + 0x1450)?, 0x28)?;
    // FIND_WINDOW borrows its string for the duration of this lookup.
    let settings = c"menu_message_settings";
    let len = settings.to_bytes().len();
    let name = [settings.as_ptr() as usize, 0, len, len];
    let subpanel = opened(m, first)?
        || opened(m, second)?
        || opened(m, m.call(m.vslot(menu, GuiWindow::FIND_WINDOW)?, &[menu, name.as_ptr() as usize, 1])?)?
        || (controller != 0 && m.call(m.vslot(controller, 0x28)?, &[controller])? as u8 != 0)
        || opened(m, extra)?;
    if subpanel {
        for window in [second, first] {
            if opened(m, window)? {
                hide(m, window)?;
            }
        }
    }
    hide(m, menu)?;
    if controller != 0 {
        m.call(m.vslot(controller, 0x20)?, &[controller])?;
    }
    if opened(m, extra)? {
        hide(m, extra)?;
    }
    if subpanel {
        return show_menu(m, idler, menu);
    }
    let camera = m.ptr(idler + InGameIdler::CAMERA)?;
    if camera != 0 {
        m.write(camera + Camera::LOCKED, &[0])?;
    }
    Ok(())
}

fn show_menu(m: &Memory, idler: usize, menu: usize) -> Result<()> {
    let gui = menu + GuiWindow::GUI;
    m.call(m.vslot(gui, window_gui::SHOW)?, &[gui])?;
    for slot in [0x60, 0x188] {
        m.call(m.vslot(menu, slot)?, &[menu])?;
    }
    // 0x188 hides every subpanel. The lookup takes an inline std::string.
    let mut name = game_string::empty();
    // SAFETY: the empty string has room for the ten-byte name and terminator.
    unsafe { game_string::set_inline(name.as_mut_ptr().cast(), b"menu_panel") };
    let panel = m.call(m.vslot(menu, GuiWindow::FIND_WINDOW)?, &[menu, name.as_ptr() as usize, 1])?;
    if panel != 0 {
        let gui = panel + GuiWindow::GUI;
        m.call(m.vslot(gui, window_gui::SHOW)?, &[gui])?;
    }
    let camera = m.ptr(idler + InGameIdler::CAMERA)?;
    if camera != 0 {
        m.write(camera + Camera::LOCKED, &[1])?;
    }
    Ok(())
}

// The selection walk offers both edges to native tools before normal
// selection. Never split a tool gesture across two input implementations.
fn native_picker(m: &Memory, idler: usize) -> Result<bool> {
    if panels::uses_ordered_inputs() {
        return Ok(false);
    }
    if opened(m, child(m, m.ptr(idler + BUILDER)?, 0x30)?)? {
        return Ok(true);
    }
    let provinces = m.ptr(idler + 0x12a8)?;
    if provinces != 0 && m.u8(provinces + 0x40)? != 0 {
        return Ok(true);
    }
    let units = m.ptr(idler + 0x5ba0)?;
    if units == 0 {
        return Ok(false);
    }
    for offset in [0x228, 0x230] {
        if opened(m, child(m, m.ptr(units + offset)?, 8)?)? {
            return Ok(true);
        }
    }
    let fleet = child(m, m.ptr(units + 0x28)?, 0x1c8)?;
    if fleet == 0 {
        return Ok(false);
    }
    if matches!(m.u32(fleet + 0x288)?, 1..=3) {
        return Ok(true);
    }
    let region = m.ptr(fleet + 0x2b0)?;
    Ok(region != 0 && opened(m, m.ptr(region + 0x28)?)? && m.u32(region + 8)? != 5 && eu4_harmony_core_render::drawing::displayed_map_mode(m, idler)? == 0x26)
}

pub(super) fn edge(m: &Memory, idler: usize, node: usize, scene: Option<&Scene>) -> Result<bool> {
    let kind = m.u32(node + MouseInput::KIND)?;
    let button = m.u32(node + MouseInput::BUTTON)?;
    if !matches!(kind, 3..=5) || !matches!(button, 1 | 2) || minimap_pressed(idler) || buttons::held() || drag::captured() {
        return Ok(false);
    }
    let press = kind != 4;
    let captured = interaction::map_held(button);
    if let Some(scene) = scene {
        if press || !captured {
            if !scene.allows_wheel(m)? || !buttons::available(m, scene.manager)? {
                return Ok(false);
            }
            native::move_cursor(m, scene.scene, scene.gui_cursor)?;
            let Some(owners) = pointer::candidates(m, scene)? else { return Ok(false) };
            if buttons::panel_edge(m, idler, &owners, press, button == 2)? {
                if button == 1 {
                    interaction::cancel_map_marquee(m, idler)?;
                }
                if !press {
                    scene.rebuild(m)?;
                }
                return Ok(true);
            }
            if owners.iter().any(|c| c.hit && c.takes_pointer) {
                return Ok(false);
            }
        }
    }
    if button == 1 && native_picker(m, idler)? {
        interaction::cancel_map_marquee(m, idler)?;
        return Ok(false);
    }
    let modifiers = crate::native_gui::modifiers();
    let mods = MapModifiers { shift: modifiers & crate::native_gui::MODIFIER_SHIFT != 0, ctrl: modifiers & crate::native_gui::MODIFIER_CTRL != 0 };
    let pos = GameCursor::from_raw([m.i32(node + X)?, m.i32(node + Y)?]);
    interaction::map_mouse(m, idler, pos, button, press, mods)
}

fn key(m: &Memory, idler: usize, node: usize, scene: Option<&Scene>, root: PublicationRoot) -> Result<bool> {
    let key = m.u32(node)?;
    let modifier = m.i32(node + buttons::MODIFIER)?;
    if key == 0x1b && modifier == 0 {
        // Native input has already walked the keyboard owners. On a
        // display pass inspect only GUI state and leave the node intact
        // whenever a receiver can take precedence over selection.
        if let Some(scene) = scene {
            if buttons::native_escape(m, scene, node)? || m.ptr(idler + InGameIdler::POPUPS + list::HEAD)? != 0 {
                return Ok(false);
            }
        }
        if panels::world_executor().active_context().is_some_and(|c| c.root().same_context(&root)) {
            escape(m, idler, root)?;
        }
        return Ok(true);
    }
    if !(0x30..=0x39).contains(&key) || !matches!(modifier, 0 | 1) {
        return Ok(false);
    }
    if let Some(scene) = scene {
        if !scene.allows_wheel(m)? || !buttons::available(m, scene.manager)? || !buttons::shortcut_targets(m, scene, node)?.is_empty() {
            return Ok(false);
        }
    }
    interaction::map_group(m, idler, (key - 0x30) as usize, modifier == 1)
}

fn route(m: &Memory, idler: usize, node: usize, scene: Option<&Scene>, root: PublicationRoot) -> Result<bool> {
    if m.u16(node + HANDLED)? != 0 || m.u8(node + CAPTURE)? != 0 {
        return Ok(false);
    }
    match m.u32(node + MouseInput::DEVICE)? {
        MouseInput::MOUSE => edge(m, idler, node, scene),
        1 => key(m, idler, node, scene, root),
        _ => Ok(false),
    }
}

pub(super) fn local(m: &Memory, idler: usize, scene: &Scene, turn: &Navigation, progress: &mut Progress) -> Result<()> {
    if !panels::uses_ordered_inputs() || turn.wheel || turn.camera || !scene.allows_input(m)? || m.u8(m.at(globals::OTHER_CAMERA))? != 0 {
        return Ok(());
    }
    let Some(root) = panels::with_active_lease(|lease| lease.root()) else { return Ok(()) };
    if turn.release {
        let popup = m.ptr(m.at(POPUP))?;
        if opened(m, m.ptr(idler + DISMISS_ON_RELEASE)?)? || popup != 0 && m.u8(popup + POPUP_ACTIVE)? != 0 || m.ptr(m.at(CAPTURED))? != 0 {
            return Ok(());
        }
    }
    let queue = idler + InGameIdler::EVENTS;
    let mut node = m.ptr(queue + list::HEAD)?;
    let mut typed = None;
    while node != 0 {
        let next = m.ptr(node + EVENT_NEXT)?;
        let device = m.u32(node + MouseInput::DEVICE)?;
        if device == MouseInput::MOUSE && m.u32(node + MouseInput::KIND)? == 1 {
            node = next;
            continue;
        }
        let escape = device == 1 && m.u32(node)? == 0x1b && m.u32(node + buttons::MODIFIER)? == 0;
        if !escape && m.ptr(scene.manager + GuiManager::FOCUSED_LISTENER)? != 0 {
            break;
        }
        let alive = interaction::input_lifetime();
        let paired = device == 2 && typed == Some(m.u8(node + CHARACTER)?);
        if !paired && !route(m, idler, node, Some(scene), root)? {
            break;
        }
        alive()?;
        typed = if device == 1 { Some(m.u32(node)? as u8) } else { None };
        remove(m, queue, node)?;
        progress.button = true;
        if typed == Some(0x1b) {
            scene.rebuild(m)?;
            break;
        }
        node = next;
    }
    Ok(())
}

fn native_pass(call: &mut Call) {
    if !panels::uses_ordered_inputs() || !panels::in_exclusive_normal_pass() {
        return;
    }
    let m = call.memory();
    let idler = call.arg(0);
    let _pass = panels::GuiPassGuard::enter(&m, Some(idler));
    let Some(root) = panels::with_active_lease(|l| l.root()) else { return };
    let run = || -> Result<()> {
        interaction::map_motion(&m, idler)?;
        let queue = idler + InGameIdler::EVENTS;
        if m.u8(m.at(globals::OTHER_CAMERA))? == 0 {
            let manager = m.ptr(m.at(globals::MANAGER))?;
            let focused = manager != 0 && m.ptr(manager + GuiManager::FOCUSED_LISTENER)? != 0;
            for event in handoff::input_events(&m, queue)? {
                if !panels::with_active_lease(|lease| lease.root().same_context(&root)).unwrap_or(false) {
                    break;
                }
                if focused && event.kind == 0 {
                    continue;
                }
                let alive = interaction::input_lifetime();
                if route(&m, idler, event.node, None, root)? {
                    alive()?;
                    remove(&m, queue, event.node)?;
                }
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        eu4_harmony_core_base::log_once!("map input: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_tools_keep_map_input_until_the_picker_closes() {
        use eu4_harmony_core_native::test_image::Object;
        let m = &Memory { base: 0 };
        let window = Object::new(0x100);
        let region = Object::new(0x30).u64(0x28, window.at() as u64);
        let fleet = Object::new(0x2b8).u64(0x2b0, region.at() as u64);
        let units = Object::new(0x238).points_to(0x28, Object::new(0x1d0).u64(0x1c8, fleet.at() as u64));
        let builder = Object::new(0x100);
        let idler = Object::new(0x5ba8).u64(0x5ba0, units.at() as u64).points_to(BUILDER, Object::new(0x38).u64(0x30, builder.at() as u64));
        let active = || native_picker(m, idler.at()).unwrap();
        assert!(!active());
        builder.set(GuiWindow::OPEN, &[1]);
        assert!(active());
        builder.set(GuiWindow::OPEN, &[0]);
        for mode in 1u32..=4 {
            fleet.set(0x288, &mode.to_le_bytes());
            assert_eq!(active(), mode != 4);
        }
        window.set(GuiWindow::OPEN, &[1]);
        assert!(!active());
        idler.set(InGameIdler::MODE, &0x26u32.to_le_bytes());
        assert!(active());
        region.set(8, &5u32.to_le_bytes());
        assert!(!active());
    }

    #[test]
    fn map_escape_releases_selection_before_ledger_then_opens_and_closes_menu() {
        use eu4_harmony_core_native::{
            objects::campaign::Tag,
            test_image::{Image, Object},
        };
        extern "C" fn show(gui: usize) -> usize {
            unsafe {
                *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 1;
            }
            0
        }
        extern "C" fn hide(gui: usize) -> usize {
            unsafe {
                *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0;
            }
            0
        }
        extern "C" fn raise(_: usize) -> usize {
            0
        }
        extern "C" fn find(menu: usize, name: usize, required: usize) -> usize {
            if required == 1 && unsafe { std::slice::from_raw_parts(name as *const u8, 11) } == b"menu_panel\0" {
                unsafe { *((menu + 8) as *const usize) }
            } else {
                0
            }
        }
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let bus = panels::world_executor();
        let context = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        interaction::select_map_province(context.root(), panels::ProvinceId::new(183).unwrap());
        let gui = Object::new(0x100).u64(window_gui::SHOW, show as *const () as u64).u64(window_gui::HIDE, hide as *const () as u64);
        let buttons = Object::new(0x100).u64(GuiWindow::GUI, gui.at() as u64);
        let class =
            Object::new(0x200).u64(GuiWindow::FIND_WINDOW, find as *const () as u64).u64(0x60, raise as *const () as u64).u64(0x188, raise as *const () as u64);
        let menu = Object::new(0x100).u64(8, buttons.at() as u64).u64(0, class.at() as u64).u64(GuiWindow::GUI, gui.at() as u64);
        let panel = Object::new(0x100).u64(GuiWindow::GUI, gui.at() as u64).u8(GuiWindow::OPEN, 1);
        let ledger = Object::new(0x40).u64(0x38, panel.at() as u64);
        let camera = Object::new(Camera::LOCKED + 1);
        let submenu = Object::new(0x100).u64(GuiWindow::GUI, gui.at() as u64);
        let idler = Object::new(0x2000)
            .u64(InGameIdler::CAMERA, camera.at() as u64)
            .points_to(0x1300, Object::new(0x38).u64(0x30, submenu.at() as u64))
            .points_to(InGameIdler::SELECTION, Object::new(0x180))
            .u64(InGameIdler::OVERLAY, ledger.at() as u64)
            .u64(InGameIdler::MENU, menu.at() as u64);
        let key = Object::new(NODE_SIZE).u32(MouseInput::DEVICE, 1).u32(0, 0x1b);
        let press = || route(m, idler.at(), key.at(), None, context.root()).unwrap();
        key.set(buttons::MODIFIER, &1u32.to_le_bytes());
        assert!(!press());
        key.set(buttons::MODIFIER, &0u32.to_le_bytes());
        let manager = Object::new(0x250);
        let layout = Object::new(0x90);
        let scene = Scene { manager: manager.at(), scene: layout.at(), gui_cursor: eu4_harmony_core_render::input::GuiPos::new(0, 0) };
        let local = || route(m, idler.at(), key.at(), Some(&scene), context.root()).unwrap();
        manager.set(0x230, &[1]);
        manager.set(0x248, &panel.at().to_le_bytes());
        assert!(!local());
        manager.set(0x230, &[0]);
        manager.set(0x140, &panel.at().to_le_bytes());
        panel.set(0xc5, &[1]);
        assert!(!local());
        manager.set(0x140, &0usize.to_le_bytes());
        idler.set(InGameIdler::POPUPS, &panel.at().to_le_bytes());
        assert!(!local());
        idler.set(InGameIdler::POPUPS, &0usize.to_le_bytes());
        assert!(local());
        assert!(opened(m, panel.at()).unwrap());
        assert!(press());
        assert!(!opened(m, panel.at()).unwrap());
        assert!(!opened(m, menu.at()).unwrap());
        // Selecting the province and clearing it precede the menu pause.
        assert_eq!(bus.metrics().pending_ordered_inputs, 2);
        menu.set(GuiWindow::OPEN, &[1]);
        assert!(local());
        assert!(!opened(m, menu.at()).unwrap());
        assert!(press());
        assert!(opened(m, menu.at()).unwrap());
        assert!(opened(m, buttons.at()).unwrap());
        assert_eq!(m.u8(camera.at() + Camera::LOCKED), Ok(1));
        submenu.set(GuiWindow::OPEN, &[1]);
        assert!(local());
        assert!(!opened(m, submenu.at()).unwrap());
        assert!(opened(m, menu.at()).unwrap());
        assert_eq!(m.u8(camera.at() + Camera::LOCKED), Ok(1));

        assert_eq!(bus.metrics().pending_ordered_inputs, 3);
        assert!(press());
        assert!(!opened(m, menu.at()).unwrap());
        assert_eq!(m.u8(camera.at() + Camera::LOCKED), Ok(0));
        assert_eq!(bus.metrics().pending_ordered_inputs, 3);
    }

    #[test]
    fn escape_leaves_the_observed_country_without_opening_the_menu() {
        use eu4_harmony_core_native::{
            objects::campaign::Tag,
            test_image::{Image, Object},
        };
        let _guard = panels::test_publication_lock();
        let bus = panels::world_executor();
        let viewer = panels::Viewer::Observe { session_sender: Tag(0), country_in_view: Some(Tag(0x0100_0001_0041_5246)) };
        let context = bus.install_world(true, panels::SessionId::FIRST, viewer).unwrap();
        let image = Image::new();
        image.u64(eu4_harmony_core_render::drawing::CONSOLE_WINDOW, 0);
        let m = image.memory();
        let menu = Object::new(0x100);
        let idler = Object::new(0x2000).u64(InGameIdler::MENU, menu.at() as u64);
        let key = Object::new(NODE_SIZE).u32(MouseInput::DEVICE, 1).u32(0, 0x1b);
        assert!(super::super::ordered::key(m, idler.at(), key.at(), 1, false, context.root()).unwrap());
        assert!(!opened(m, menu.at()).unwrap());
        assert_eq!(bus.metrics().pending_ordered_inputs, 1);
    }
}
