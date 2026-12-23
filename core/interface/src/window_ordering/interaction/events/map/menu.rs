//! Session controls read the viewer pinned for this GUI pass.
use super::*;
use eu4_harmony_core_native::{
    mid_hook,
    objects::campaign::functions::{EXIT_SAVE, QUEUE_POPUP, TOGGLE_MENU},
    points::GameFunction,
    replace_hook,
};
use eu4_harmony_core_render::drawing;

const POPULATE_AI_PREFERENCES: GameFunction<2> = GameFunction::at(0x12d9330);
const CONSTRUCT_CONFIRMATION: GameFunction<3> = GameFunction::at(0x817260);
const SET_FIRST_SHIELD: GameFunction<5> = GameFunction::at(0x10a21e0);
const SET_SECOND_SHIELD: GameFunction<5> = GameFunction::at(0x10a24d0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(TOGGLE_MENU.rva(), "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec", "toggle in-game menu", &MENU),
        Point::replace_hook(0x824e50, "40 53 48 83 ec 20 48 8b d9 e8 52 b9 c4 ff", "select save window or ironman save", &SAVE),
        Point::replace_hook(0x825160, "48 89 5c 24 08 57 48 83 ec 20 48 8b 99 50", "show AI preferences", &PREFERENCES),
        Point::replace_hook(0x12d8e40, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec", "confirm AI preferences", &ACCEPT),
        Point::replace_hook(0x827290, "48 89 5c 24 18 57 48 83 ec 50 48 8b d9 33", "ask before quitting", &QUIT),
        Point::replace_hook(0x827400, "48 89 5c 24 18 57 48 83 ec 50 48 8b d9 33", "ask before resigning", &RESIGN),
        Point::replace_hook(0x831730, "40 53 48 83 ec 20 48 8b d9 e8 62 f1 fe ff", "clear country in view", &CLEAR),
        Point::keep(0x8251d9, "48 8b 92 58 24 00 00 e8 4b 41 ab 00", "country AI preferences"),
        Point::keep(0x825204, "0f b6 88 f5 00 00 00 88 4b 48", "AI preferences window visibility"),
        Point::keep(POPULATE_AI_PREFERENCES, "48 89 5c 24 10 57 48 83 ec 40 48 8b f9 4c", "populate AI preferences"),
        Point::keep(0x8272a3, "40 38 b9 80 16 00 00", "confirmation gate"),
        Point::keep(0x8272c4, "b9 d8 01 00 00", "confirmation size"),
        Point::keep(0x12d8e5f, "b9 b0 00 00 00", "AI preferences command size"),
        Point::keep(CONSTRUCT_CONFIRMATION, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24", "construct menu confirmation"),
        Point::keep(SET_FIRST_SHIELD, "48 89 5c 24 18 48 89 54 24 10 55 57", "first confirmation shield"),
        Point::keep(SET_SECOND_SHIELD, "48 89 5c 24 18 48 89 54 24 10 55 57", "second confirmation shield"),
        Point::mid_hook(0x10a2355, "48 8b 88 00 1e 00 00", "idler for first shield", &FIRST),
        Point::mid_hook(0x10a2655, "48 8b 88 00 1e 00 00", "idler for second shield", &SECOND),
    ]
}

macro_rules! receiver {
    ($name:ident, $run:expr) => {
        replace_hook! {
            $name(ctx) => {
                if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
                    return Replace::Original;
                }
                let m = eu4_harmony_core_native::hooked_memory();
                let _pass = panels::GuiPassGuard::enter(&m, None);
                if let Some(root) = panels::ordered_root() {
                    if let Err(error) = ($run)(&m, ctx.rcx, root) {
                        eu4_harmony_core_base::log_once!("ui: menu input failed: {error}");
                    }
                    panels::scene_changed();
                }
                Replace::Return
            }
        }
    };
}
receiver!(MENU, toggle);
receiver!(SAVE, save);
receiver!(PREFERENCES, preferences);
receiver!(ACCEPT, accept);
receiver!(QUIT, |m, idler, root| confirm(m, idler, root, b"QUIT"));
receiver!(RESIGN, |m, idler, root| confirm(m, idler, root, b"RESIGN"));
receiver!(CLEAR, clear);

fn clear(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    panels::close_country_pages(m, idler)?;
    panels::submit_input(root, InputPayload::ClearCountryInView)
}

fn toggle(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    panels::close_map_panels(m, idler)?;
    panels::close_builder_on_gui(m, idler, false)?;
    panels::close_province_panels(m, idler)?;
    panels::close_country_pages(m, idler)?;
    let ledger = m.ptr(idler + InGameIdler::OVERLAY)?;
    let window = child(m, ledger, 0x38)?;
    if opened(m, window)? {
        hide(m, window)?;
        panels::defer_native_pause_removal(panels::HostWindowId::from_addr(ledger));
    }
    toggle_menu(m, idler, root)
}

fn invoke(m: &Memory, at: usize, slot: usize) -> Result<()> {
    m.call(m.vslot(at, slot)?, &[at]).map(drop)
}

fn save(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    let ironman = panels::with_active_lease(|l| l.publication().player().ironman).ok_or("missing save settings")?;
    // Ironman reads the filename before WRITE_SAVE. The save browser also
    // populates its own initial selection synchronously.
    struct Save;
    impl Drop for Save {
        fn drop(&mut self) {
            drawing::end_manual_save();
        }
    }
    drawing::begin_manual_save();
    let _save = Save;
    if panels::ordered_root().is_none_or(|r| !r.same_context(&root)) {
        return Ok(());
    }
    if ironman {
        EXIT_SAVE.call(m, [])?;
        return toggle_menu(m, idler, root);
    }
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    invoke(m, menu + GuiWindow::GUI, window_gui::SHOW)?;
    invoke(m, menu, 0x188)?;
    invoke(m, m.ptr(idler + 0x1300)?, 0x18)
}

fn preferences(m: &Memory, idler: usize, _: PublicationRoot) -> Result<()> {
    let view = m.ptr(idler + 0x1450)?;
    let window = child(m, view, 0x28)?;
    if window == 0 {
        return Ok(());
    }
    if !opened(m, window)? {
        let Some(bytes) = panels::with_active_lease(|l| l.publication().player().ai_preferences).flatten() else { return Ok(()) };
        let mut settings = [0u8; 0x54];
        settings[0x10..].copy_from_slice(&bytes);
        POPULATE_AI_PREFERENCES.call(m, [view, settings.as_ptr() as usize])?;
        invoke(m, window + GuiWindow::GUI, window_gui::SHOW)?;
    }
    invoke(m, window, 0x60)?;
    m.write(view + 0x48, &[u8::from(opened(m, window)?)])?;
    invoke(m, m.ptr(idler + InGameIdler::MENU)?, 0x188)
}

fn accept(m: &Memory, view: usize, root: PublicationRoot) -> Result<()> {
    let Some(actor) = root.viewer.acting_country() else { return Ok(()) };
    // The command copies the settings identifier at +8 as well as the editable fields.
    let mut preferences = Box::new([0u8; 0x54]);
    preferences[8..].copy_from_slice(&m.bytes(m.ptr(view + 0x40)? + 8, 0x4c)?);
    let binding = panels::world_executor().next_binding_lifetime();
    let command = panels::OrderedCommand::AiPreferences { actor, preferences };
    panels::submit_input(root, InputPayload::Command { binding, command })?;
    let window = m.ptr(view + 0x28)?;
    if opened(m, window)? {
        hide(m, window)?;
    }
    m.write(view + 0x48, &[0])
}

// Both shield setters fetch the idler through the world before entering
// the snapshot-aware shield renderer. Substitute only this popup's owner.
thread_local! { static OWNER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
fn shield_owner(world: usize) -> usize {
    let owner = OWNER.get();
    if owner != 0 {
        owner
    } else {
        // SAFETY: reproduce the displaced load for other native callers.
        unsafe { *((world + 0x1e00) as *const usize) }
    }
}
mid_hook! { FIRST(ctx) -> Next = 0x10a235c => { ctx.rcx = shield_owner(ctx.rax); Exit::Next } }
mid_hook! { SECOND(ctx) -> Next = 0x10a265c => { ctx.rcx = shield_owner(ctx.rax); Exit::Next } }

fn confirm(m: &Memory, idler: usize, root: PublicationRoot, key: &[u8]) -> Result<()> {
    if m.u8(idler + 0x1680)? != 0 {
        return Ok(());
    }
    let tag = root.viewer.seen_as().0 as usize;
    panels::with_shield_flags(m, idler, || {
        struct Reset(usize);
        impl Drop for Reset {
            fn drop(&mut self) {
                OWNER.set(self.0);
            }
        }
        let _reset = Reset(OWNER.replace(idler));
        let popup = game_string::with_string(m, key, |name| {
            let raw = game_heap::new(m, 0x1d8)?;
            if raw == 0 {
                return Err("missing confirmation storage".into());
            }
            CONSTRUCT_CONFIRMATION.call(m, [raw, idler, name])
        })?;
        for setter in [SET_FIRST_SHIELD, SET_SECOND_SHIELD] {
            let window = m.ptr(popup + 8)?;
            if window != 0 {
                setter.call(m, [window, tag, 0, 0, 0])?;
            }
        }
        hide(m, m.ptr(idler + InGameIdler::MENU)?)?;
        QUEUE_POPUP.call(m, [idler, popup]).map(drop)
    })
    .ok_or("missing confirmation flags")?
}
