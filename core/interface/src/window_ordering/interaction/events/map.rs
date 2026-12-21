//! Map edges left over after the GUI. Native input and display-only
//! passes share one gesture, including a release in a later pass.
use super::*;
use eu4_harmony_core_native::{
    game_string,
    hooks::Call,
    objects::{gui::window_gui, Camera},
    points::GameFunction,
};
use eu4_harmony_core_render::{
    drawing::{
        interaction::{self, MapModifiers},
        panels::{self, InputPayload, OrderedInput, PauseInput, PublicationRoot},
    },
    input::GameCursor,
};
use std::cell::RefCell;

use crate::window_ordering::KEYS;
const CLOSE_MENU: GameFunction<1> = GameFunction::at(0x824b00);
const RELEASE: GameFunction<2> = GameFunction::at(0x1aa090);
const RESET_BUILDER: GameFunction<1> = GameFunction::at(0x11ca980);
const BUILDER: usize = 0x1100;
const PROVINCE: usize = 0x1220;
const TRADE: usize = 0x1228;
const SIEGE: usize = 0x11b8;
const COUNTRY: usize = 0x16f0;
const HOLDS: usize = 0x418;
const FADE: usize = 0x5c31f0;
const X: usize = 0x20;
const Y: usize = 0x24;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0x816ad0,"40 53 56 41 56 48 83 ec 40 4c 8d b1 08 12 00 00","route unconsumed native map events",1,Some(native_pass),None),
        Point::keep(0x155fd11,"40 84 ed 74 06 83 c9 01 89 4f 08","control sets shortcut modifier bit zero"),
        Point::keep(0x116dee3,"8b 47 14 83 f8 03 75 23 83 7f 18 01 0f 85 de f9 ff ff 48 8d 57 20 48 8b ce e8 2f 23 00 00","map left press").uses(&[MouseInput::KIND,MouseInput::BUTTON,X]),
        Point::keep(0x116df0e,"83 f8 04 0f 85 f0 05 00 00","map release"),
        Point::keep(0x116e368,"83 7f 18 02 0f 85 5a f5 ff ff","right button release"),
        Point::keep(0x116e384,"66 0f 6e 47 20 0f 5b c0 f3 0f 11 45 90 66 0f 6e 4f 24","map event coordinates").uses(&[X,Y]),
        Point::keep(0x14ea236,"48 8b 8e 40 01 00 00 48 85 c9 74 20 80 b9 c5 00 00 00 00 74 17 66 83 7f 54 00 0f 85 56 01 00 00 48 8b 01 4d 8b c4 48 8b d7 ff 50 48","priority keyboard dispatch"),
        Point::keep(0x14ea35a,"48 8b 0b 48 8b 01 4d 8b c4 48 8b d7 ff 50 48","reverse scene keyboard dispatch"),
        Point::keep(0x816f86,"48 8b be 00 11 00 00 48 8b 47 30 80 b8 f5 00 00 00 00","open macrobuilder").uses(&[BUILDER,0x30,GuiWindow::OPEN]),
        Point::keep(RESET_BUILDER,"40 53 48 83 ec 30 c6 41 70 00 48 8b d9 48 c7 81 88 00 00 00 00 00","clear macrobuilder tool"),
        Point::keep(0x816faf,"48 8b 47 08 8b 4f 38 48 8b 0c c8 48 8b 01 ff 50 20 48 8b 4f 20 83 79 2c 30 75 0e 8b 51 30 45 33 c9 45 33 c0 e8 18 b0 00 00 48 8b 4f 30 b2 01 48 8b 01 ff 90 90 02 00 00","close active builder tool").uses(&[8,0x38,0x20,0x290,0x2c,0x30]),
        Point::keep(0x816fe7,"48 8b 4f 20 48 8d 54 24 60 48 89 7c 24 60 48 8b 89 18 04 00 00 e8 8f 30 99 ff","macrobuilder pause owner").uses(&[HOLDS]),
        Point::keep(RELEASE,"40 53 48 83 ec 20 4c 8b 09 48 8b d9 4c 8b 41 08","remove native pause owner"),
        Point::keep(0x8180a5,"48 8b 8f 28 12 00 00 48 85 c9 74 17 48 8b 81 a0 00 00 00 80 b8 f5 00 00 00 00 74 07 33 d2 e8 f8 55 bb 00","trade window root").uses(&[TRADE,0xa0]),
        Point::keep(0x13cd6d7,"48 8b 88 10 14 00 00 48 8b 01 48 8b 91 34 05 00 00 ff 50 30 80 bb 0e 05 00 00 00 75 1b 40 84 ff 75 16 48 8b 8b a0 00 00 00 48 83 c1 30 48 8b 01 ff 90 90 00 00 00 eb 12 48 8b 8b a0 00 00 00 b2 01 48 8b 01 ff 90 90 02 00 00","reset trade overlay and close trade panel").uses(&[0x1410,0x534,0x50e]),
        Point::keep(0x818159,"48 8b 01 ff 90 f0 02 00 00 84 c0 75 59 33 ff 83 7b 30 02 74 1c f3 0f 10 0d 8e 94 5a 01 48 8b 4b 28 e8 71 b0 da ff 48 89 7b 28 c7 43 30 02 00 00 00","stop siege sound unless the window retains the siege").uses(&[0x2f0,0x30,0x28]),
        Point::keep(FADE,"48 8b 05 59 8d e6 01 4c 8b c1 48 8b 90 48 03 00 00","fade an application sound handle"),
        Point::keep(0x82ae70,"40 53 48 83 ec 20 48 8b d9 48 8b 89 f0 16 00 00 48 83 c1 30 48 8b 01 ff 90 90 00 00 00 48 8b 83 f0 16 00 00 48 8d 54 24 30 48 8b 8b 18 04 00 00 48 89 44 24 30 e8 e6 f1 97 ff","country window holds the pause"),
        Point::keep(0x82aeaa,"48 8b 8b e8 10 00 00 48 85 c9 74 16 48 81 c1 40 01 00 00 48 89 5c 24 30 48 8d 54 24 30 e8 c4 f1 97 ff","country window also holds the idler").uses(&[0x10e8,0x140]),
        Point::keep(0x81813b,"48 8b 9f b8 11 00 00 48 85 db 74 78 48 8b 4b 38 48 85 c9 74 6f 80 b9 f5 00 00 00 00 74 66","siege panel root").uses(&[SIEGE,0x38]),
        Point::keep(0x81818a,"48 8b 4b 38 48 8b 01 48 8b 91 34 05 00 00 ff 50 30 48 8b 4b 38 48 83 c1 30 48 8b 01 ff 90 08 01 00 00 48 8b 4b 38 b2 01 48 8b 01 ff 90 98 02 00 00 48 89 7b 40","clear siege target").uses(&[0x298,0x40,0x108,0x534]),
        Point::keep(0x824822,"48 8b 99 20 12 00 00 48 8b 4b 10 48 85 c9 74 14 48 8b 01 ff 50 40 84 c0 74 0a 48 8b 4b 10 48 8b 01 ff 50 28","province window query and close").uses(&[PROVINCE,0x10,0x40,0x28]),
        Point::keep(0x824869,"48 8b 87 f0 16 00 00 80 b8 f5 00 00 00 00 74 1f 8b 8f 08 11 00 00 48 8b 87 10 11 00 00 48 8b 0c c8 48 8b 01 ff 50 28 48 8b cf e8 d8 65 00 00","country page close").uses(&[COUNTRY,0x1108,0x1110]),
        Point::keep(0x824898,"48 8b 9f 78 16 00 00 48 85 db 74 3c 48 8b 4b 38 80 b9 f5 00 00 00 00 74 2f 48 8b 43 28 48 8b b0 18 04 00 00 48 83 c1 30 48 8b 01 ff 90 90 00 00 00 48 85 f6 74 12 48 89 5c 24 50 48 8d 54 24 50 48 8b ce e8 b0 57 98 ff","ledger close and hold").uses(&[InGameIdler::OVERLAY,HOLDS,GuiWindow::GUI,window_gui::HIDE]),
        Point::keep(0x824944,"48 8b 8f f0 12 00 00 48 83 c1 30 48 8b 01 ff 90 88 00 00 00 48 8b 8f f0 12 00 00 48 8b 01 ff 50 60 48 8b 8f f0 12 00 00 48 8b 01 ff 90 88 01 00 00","show and raise game menu").uses(&[InGameIdler::MENU,window_gui::SHOW,0x60,0x188]),
        Point::keep(0x824ac5,"48 8b 87 00 12 00 00 c6 80 58 07 00 00 01","menu locks camera").uses(&[InGameIdler::CAMERA,Camera::LOCKED]),
        Point::keep(0x824975,"48 8b 8f f0 12 00 00 48 8b 01 4c 8b 88 c0 01 00 00","find menu_panel after hiding the subpanels").uses(&[InGameIdler::MENU, GuiWindow::FIND_WINDOW]),
        Point::keep(0x824a15,"48 8d 4b 30 48 8b 01 ff 90 88 00 00 00","show the main menu buttons").uses(&[GuiWindow::GUI,window_gui::SHOW]),
        Point::keep(0x828846,"49 8b 86 a8 12 00 00 80 78 40 00","province selection mode").uses(&[0x12a8,0x40]),
        Point::keep(0x8317b9,"48 8b 87 a0 5b 00 00 48 89 5c 24 38 48 8b 58 28 48 85 db 74 4b 48 8b 8b c8 01 00 00 48 85 c9 74 3f 8b 81 88 02 00 00 ff c8 83 f8 02 77 32","fleet trade mission picker").uses(&[0x5ba0,0x28,0x1c8,0x288]),
        Point::keep(0x147547b,"48 8b 89 b0 02 00 00 48 85 c9 0f 84 1e 01 00 00 48 8b 41 28 80 b8 f5 00 00 00 00 0f 84 0d 01 00 00 83 79 08 05 0f 84 03 01 00 00 41 83 f9 26 0f 85 f9 00 00 00","naval region mission picker").uses(&[0x2b0,0x28,GuiWindow::OPEN,8,0x26]),
        Point::keep(0x14755a9,"48 8b 87 28 02 00 00 48 85 c0 0f 84 93 00 00 00 48 8b 48 08 48 85 c9 0f 84 86 00 00 00 80 b9 f5 00 00 00 00","first unit area picker").uses(&[0x228,8,GuiWindow::OPEN]),
        Point::keep(0x147564c,"48 8b 87 30 02 00 00 48 85 c0 74 64 48 8b 48 08 48 85 c9 74 5b 80 b9 f5 00 00 00 00","second unit area picker").uses(&[0x230,8,GuiWindow::OPEN]),
        Point::keep(CLOSE_MENU,"48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57 48 83 ec 40","close game menu"),
        Point::keep(0x810570,"48 89 5c 24 10 55 56 57 48 83 ec 50","game menu pause"),
        Point::keep(0x82493a,"b2 01 48 8b cf e8 2c bc fe ff","pause on opening the game menu"),
    ]
}

// The pause vector is shared with simulation. Retire its native entries
// at the next existing owner boundary, without requesting a lease.
thread_local! {
    static RELEASES: RefCell<Vec<(PublicationRoot, usize)>> = const { RefCell::new(Vec::new()) };
}
fn release(root: PublicationRoot, owner: usize) {
    RELEASES.with_borrow_mut(|queue| {
        queue.retain(|(old, _)| old.same_context(&root));
        if queue.len() < 16 && !queue.iter().any(|&(_, addr)| addr == owner) {
            queue.push((root, owner));
        }
    });
}
fn flush(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    if !panels::world_executor().main_owns() {
        return Ok(());
    }
    for (old, owner) in RELEASES.take() {
        if old.same_context(&root) {
            // A subsequent open owns a fresh hold even when the address is reused.
            let window = if owner == m.ptr(idler + BUILDER)? {
                child(m, owner, 0x30)?
            } else if owner == m.ptr(idler + TRADE)? {
                child(m, owner, 0xa0)?
            } else if owner == m.ptr(idler + InGameIdler::OVERLAY)? {
                child(m, owner, 0x38)?
            } else if owner == m.ptr(idler + COUNTRY)? {
                owner
            } else {
                continue;
            };
            if opened(m, window)? {
                continue;
            }
            if owner == m.ptr(idler + BUILDER)? && m.u32(idler + 0x2c)? == 0x30 {
                eu4_harmony_core_native::objects::map_rva::REFRESH.call(m, [idler, m.u32(idler + 0x30)? as usize, 0, 0])?;
            }
            if owner == m.ptr(idler + COUNTRY)? {
                let other = m.ptr(idler + 0x10e8)?;
                if other != 0 {
                    RELEASE.call(m, [other + 0x140, std::ptr::from_ref(&idler) as usize])?;
                }
            }
            let holds = m.ptr(idler + HOLDS)?;
            if holds != 0 {
                RELEASE.call(m, [holds, std::ptr::from_ref(&owner) as usize])?;
            }
        }
    }
    Ok(())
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
fn builder(m: &Memory, idler: usize, root: PublicationRoot, clearing: bool) -> Result<bool> {
    let manager = m.ptr(idler + BUILDER)?;
    let window = child(m, manager, 0x30)?;
    let open = opened(m, window)?;
    if manager == 0 || !(open || clearing) {
        return Ok(false);
    }
    RESET_BUILDER.call(m, [manager])?;
    if !open {
        release(root, manager);
        return Ok(false);
    }
    let tool = m.ptr(m.ptr(manager + 8)? + 8 * m.u32(manager + 0x38)? as usize)?;
    if tool != 0 {
        m.call(m.vslot(tool, 0x20)?, &[tool])?;
    }
    m.call(m.vslot(window, 0x290)?, &[window, 1])?;
    release(root, manager);
    Ok(true)
}

fn reset_overlay(m: &Memory, panel: usize) -> Result<()> {
    m.call(m.vslot(panel, 0x30)?, &[panel, m.ptr(panel + 0x534)?])?;
    Ok(())
}

fn escape(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    if interaction::clear_map(m, idler, root)? {
        let trade = m.ptr(idler + TRADE)?;
        let panel = child(m, trade, 0xa0)?;
        if opened(m, panel)? {
            let overlay = m.ptr(idler + 0x1410)?;
            if overlay != 0 {
                reset_overlay(m, overlay)?;
            }
            if m.u8(trade + 0x50e)? == 0 {
                hide(m, panel)?;
            } else {
                m.call(m.vslot(panel, 0x290)?, &[panel, 1])?;
            }
            release(root, trade);
        }
        builder(m, idler, root, true)?;
        let siege = m.ptr(idler + SIEGE)?;
        let panel = child(m, siege, 0x38)?;
        if opened(m, panel)? && m.call(m.vslot(panel, 0x2f0)?, &[panel])? as u8 == 0 {
            if m.u32(siege + 0x30)? != 2 {
                let sound = m.u64(siege + 0x28)?;
                // SAFETY: 0x81816e passes the application sound handle in RCX
                // and the fade duration in XMM1. The integer bridge cannot pass it.
                unsafe {
                    let fade: unsafe extern "C" fn(u64, f32) = std::mem::transmute(m.at(FADE));
                    fade(sound, 1.0);
                }
                m.write(siege + 0x28, &0u64.to_le_bytes())?;
                m.write(siege + 0x30, &2u32.to_le_bytes())?;
            }
            reset_overlay(m, panel)?;
            let gui = panel + GuiWindow::GUI;
            m.call(m.vslot(gui, 0x108)?, &[gui])?;
            m.call(m.vslot(panel, 0x298)?, &[panel, 1])?;
            m.write(siege + 0x40, &0usize.to_le_bytes())?;
        }
        return Ok(());
    }
    if builder(m, idler, root, false)? {
        return Ok(());
    }
    let province = child(m, m.ptr(idler + PROVINCE)?, 0x10)?;
    if province != 0 && m.call(m.vslot(province, 0x40)?, &[province])? as u8 != 0 {
        m.call(m.vslot(province, 0x28)?, &[province])?;
        return Ok(());
    }
    let country = m.ptr(idler + COUNTRY)?;
    if opened(m, country)? {
        let pages = m.ptr(idler + 0x1110)?;
        let index = m.u32(idler + 0x1108)? as usize;
        if pages != 0 && pages + index * 8 < m.ptr(idler + 0x1118)? {
            let page = m.ptr(pages + index * 8)?;
            if page != 0 {
                m.call(m.vslot(page, 0x28)?, &[page])?;
            }
        }
        hide(m, country)?;
        release(root, country);
        return Ok(());
    }
    let ledger = m.ptr(idler + InGameIdler::OVERLAY)?;
    let panel = child(m, ledger, 0x38)?;
    if opened(m, panel)? {
        hide(m, panel)?;
        release(root, ledger);
        return Ok(());
    }
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if menu == 0 {
        return Ok(());
    }
    if opened(m, menu)? {
        if panels::world_executor().main_owns() {
            CLOSE_MENU.call(m, [idler])?;
        }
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
    Ok(region != 0 && opened(m, m.ptr(region + 0x28)?)? && m.u32(region + 8)? != 5 && m.u32(idler + InGameIdler::MODE)? == 0x26)
}

fn edge(m: &Memory, idler: usize, node: usize, scene: Option<&Scene>) -> Result<bool> {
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
        interaction::cancel_map_press();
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
        let owns = panels::world_executor().main_owns();
        if matches!(root.viewer, panels::Viewer::Observe { country_in_view: Some(_), .. }) {
            return Ok(false);
        }
        if !owns && opened(m, m.ptr(idler + InGameIdler::MENU)?)? {
            return Ok(false);
        }
        if let Some(scene) = scene {
            if owns {
                let alive = interaction::input_lifetime();
                KEYS.call(m, [scene.manager, node])?;
                alive()?;
                if m.u16(node + HANDLED)? != 0 {
                    return Ok(true);
                }
            } else if buttons::native_escape(m, scene, node)? || m.ptr(idler + InGameIdler::POPUPS + list::HEAD)? != 0 {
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
    if !panels::uses_ordered_inputs() || !panels::world_executor().main_owns() {
        return;
    }
    let m = call.memory();
    let idler = call.arg(0);
    let _pass = panels::GuiPassGuard::enter(&m, Some(idler));
    let Some(root) = panels::with_active_lease(|l| l.root()) else { return };
    let run = || -> Result<()> {
        interaction::map_motion(&m, idler)?;
        interaction::reconcile_native(&m, idler);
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
        flush(&m, idler, root)?;
        interaction::reconcile_native(&m, idler);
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
        extern "C" fn close(idler: usize) -> usize {
            let menu = unsafe { *((idler + InGameIdler::MENU) as *const usize) };
            hide(menu + GuiWindow::GUI)
        }

        let _guard = panels::test_publication_lock();
        let image = Image::new();
        image.function(CLOSE_MENU.rva(), close as *const ());
        let m = image.memory();
        let bus = panels::world_executor();
        let context = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        let gui = Object::new(0x100).u64(window_gui::SHOW, show as *const () as u64).u64(window_gui::HIDE, hide as *const () as u64);
        let buttons = Object::new(0x100).u64(GuiWindow::GUI, gui.at() as u64);
        let class =
            Object::new(0x200).u64(GuiWindow::FIND_WINDOW, find as *const () as u64).u64(0x60, raise as *const () as u64).u64(0x188, raise as *const () as u64);
        let menu = Object::new(0x100).u64(8, buttons.at() as u64).u64(0, class.at() as u64).u64(GuiWindow::GUI, gui.at() as u64);
        let panel = Object::new(0x100).u64(GuiWindow::GUI, gui.at() as u64).u8(GuiWindow::OPEN, 1);
        let ledger = Object::new(0x40).u64(0x38, panel.at() as u64);
        let idler = Object::new(0x2000)
            .points_to(InGameIdler::SELECTION, Object::new(0x180).i32(0x38, 1))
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
        let mut observing = context.root();
        observing.viewer = panels::Viewer::Observe { session_sender: Tag(0), country_in_view: Some(Tag(1)) };
        assert!(!route(m, idler.at(), key.at(), Some(&scene), observing).unwrap());
        assert!(local());
        assert!(opened(m, panel.at()).unwrap());
        assert!(press());
        assert!(!opened(m, panel.at()).unwrap());
        assert!(!opened(m, menu.at()).unwrap());
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        menu.set(GuiWindow::OPEN, &[1]);
        assert!(!press());
        assert!(opened(m, menu.at()).unwrap());
        menu.set(GuiWindow::OPEN, &[0]);
        let _normal = bus.test_native_frame();
        assert!(bus.main_owns());
        assert!(press());
        assert!(opened(m, menu.at()).unwrap());
        assert!(opened(m, buttons.at()).unwrap());

        assert_eq!(bus.metrics().pending_ordered_inputs, 1);
        assert!(press());
        assert!(!opened(m, menu.at()).unwrap());
        assert_eq!(bus.metrics().pending_ordered_inputs, 1);
        RELEASES.take();
    }
}
