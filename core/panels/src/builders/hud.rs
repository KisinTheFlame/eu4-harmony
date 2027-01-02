use super::*;
struct HudButtons {
    ledger_button: DisplayedObjectId,
    custom_mapmodes: [DisplayedObjectId; 10],
    tutorial: bool,
    minimap: HostReconciler<HudAction>,
    observer: HostReconciler<HudAction>,
    messages: HostReconciler<HudAction>,
}
thread_local! {
    static HUD_BUTTONS: RefCell<Option<HudButtons>> = const { RefCell::new(None) };
}
pub fn ledger_button_on_gui(m: &Memory, idler: usize) -> Result<Option<DisplayedObjectId>> {
    Ok(ledger_control(m, idler)?.map(|(_, button)| button))
}

fn ledger_control(m: &Memory, idler: usize) -> Result<Option<(HostWindowId, DisplayedObjectId)>> {
    if idler == 0 || !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return Ok(None);
    }
    let minimap = m.ptr(idler + InGameIdler::MINIMAP)?;
    let root = if minimap == 0 { 0 } else { m.ptr(minimap + MINIMAP_ROOT)? };
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 {
        return Ok(None);
    }
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let button = w.find(root, GuiWindow::FIND_BUTTON, c"ledger_button")?;
    Ok((button != 0).then(|| (HostWindowId::from_addr(root), DisplayedObjectId::from_addr(button))))
}

pub(crate) fn custom_mapmode_slot(button: DisplayedObjectId) -> Option<(usize, bool)> {
    HUD_BUTTONS.with_borrow(|hud| {
        let hud = hud.as_ref()?;
        let slot = hud.custom_mapmodes.iter().position(|&id| id == button)?;
        Some((slot, hud.tutorial))
    })
}

pub(crate) fn cycle_custom_mapmode(m: &Memory, idler: usize, slot: usize, tutorial: bool, reverse: bool) -> Result<()> {
    let panel = m.ptr(idler + InGameIdler::MINIMAP)?;
    let root = if panel == 0 { 0 } else { m.ptr(panel + MINIMAP_ROOT)? };
    let settings = m.ptr(m.at(crate::SETTINGS))?;
    if panel == 0 || root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 || settings == 0 || slot >= 10 {
        return Ok(());
    }
    let groups = m.ptr(settings + if tutorial { TUTORIAL_SHORTCUTS } else { SHORTCUTS })?;
    if groups == 0 {
        return Ok(());
    }
    let modes = eu4_harmony_core_native::objects::ValVec::<i32>::from_addr(groups + slot * 0x18).ok_or("missing map shortcut group")?.read(m, 256)?;
    if modes.is_empty() {
        CLOSE_MAPMODE_LIST.call(m, [panel])?;
        return Ok(());
    }
    let indices = m.ptr(panel + MINIMAP_SHORTCUT_INDICES)?;
    if indices == 0 {
        return Ok(());
    }
    let idx_at = indices + slot * 4;
    let raw = m.i32(idx_at)?;
    let mut idx = if raw >= 0 && (raw as usize) < modes.len() { raw as usize } else { 0 };
    if m.i32(idler + 0x2c)? == modes[idx] {
        idx = if reverse { (idx + modes.len() - 1) % modes.len() } else { (idx + 1) % modes.len() };
    }
    m.write(idx_at, &(idx as u32).to_le_bytes())?;
    let mode = modes[idx];
    eu4_harmony_core_native::objects::map_rva::REFRESH.call(m, [idler, mode as usize, 0, 0])?;
    let name = CString::new(format!("custom_mapmode_{}", slot + 1)).unwrap();
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let button = w.find(root, GuiWindow::FIND_BUTTON, &name)?;
    if button != 0 {
        UPDATE_SHORTCUT_BUTTON.call(m, [panel, mode as usize, button])?;
    }
    game_string::with_string(m, name.as_bytes(), |s| SELECT_SHORTCUT.call(m, [panel, s]))?;
    CLOSE_MAPMODE_LIST.call(m, [panel])?;
    Ok(())
}

fn toggle_message_country_filter(m: &Memory, idler: usize) -> Result<()> {
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if menu != 0 && m.u8(menu + GuiWindow::OPEN)? != 0 {
        return Ok(());
    }
    let filter = m.ptr(idler + COUNTRY_FILTER)?;
    if filter == 0 {
        return Ok(());
    }
    let win = m.ptr(filter + 8)?;
    if win == 0 || m.u8(win + GuiWindow::DEAD)? != 0 {
        return Ok(());
    }
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    if m.u8(win + GuiWindow::OPEN)? != 0 {
        let log = m.ptr(idler + MESSAGE_LOG)?;
        if log != 0 {
            REBUILD_MESSAGE_LOG.call(m, [log])?;
        }
        w.window(win, false)?;
    } else {
        w.window(win, true)?;
        w.set(win, RAISE, &[win])?;
    }
    invalidate();
    Ok(())
}

fn message_window_root(m: &Memory, idler: usize) -> Result<usize> {
    let hud = m.ptr(idler + HUD_ROOT)?;
    if hud == 0 || m.u8(hud + GuiWindow::DEAD)? != 0 {
        return Ok(0);
    }
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let container = w.subwindow(hud, b"message_window_container")?;
    if container == 0 {
        return Ok(0);
    }
    let win = w.subwindow(container, b"message_window")?;
    Ok(if win != 0 && m.u8(win + GuiWindow::DEAD)? == 0 { win } else { 0 })
}

pub(super) fn bind_hud_buttons(m: &Memory, idler: usize, lease: &PublicationLease<'_>) -> Result<()> {
    bind_hud(m, idler, lease.root(), lease.alerts.as_ref().is_some_and(|a| a.tutorial))
}

#[cfg(test)]
pub(super) fn bind_ledger(m: &Memory, idler: usize, context: PublicationRoot) -> Result<()> {
    bind_hud(m, idler, context, false)
}

pub(super) fn clear_hud_buttons() {
    if let Some(mut old) = HUD_BUTTONS.take() {
        old.messages.discard();
    }
}

fn bind_hud(m: &Memory, idler: usize, context: PublicationRoot, tutorial: bool) -> Result<()> {
    let Some((minimap_host, ledger_button)) = ledger_control(m, idler)? else {
        clear_hud_buttons();
        return Ok(());
    };
    let hud_raw = m.ptr(idler + HUD_ROOT)?;
    let hud_root = if hud_raw != 0 && m.u8(hud_raw + GuiWindow::DEAD)? == 0 { hud_raw } else { 0 };
    let hud_host = HostWindowId::from_addr(hud_root);
    let msg_root = message_window_root(m, idler)?;
    let message_host = HostWindowId::from_addr(msg_root);
    if HUD_BUTTONS.with_borrow(|old| {
        old.as_ref().is_some_and(|b| {
            let matches = |canvas: &HostReconciler<HudAction>, host: HostWindowId| match canvas.owner() {
                Some((old, root)) => old == host && root.same_context(&context),
                None => host.is_null(),
            };
            matches(&b.minimap, minimap_host)
                && matches(&b.observer, hud_host)
                && matches(&b.messages, message_host)
                && b.ledger_button == ledger_button
                && b.tutorial == tutorial
        })
    }) && panels::actions::published(ledger_button).is_some()
    {
        return Ok(());
    }
    clear_hud_buttons();
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let idler = IdlerId::from_addr(idler);
    let mut minimap = HostReconciler::default();
    minimap.attach(m, minimap_host, context);
    let mut pass = minimap.begin_pass(&w, idler)?;
    let node = ButtonNode::new(c"ledger_button", Click::Bound(HudAction::Ledger), TipSpec::Empty);
    pass.button_at(Button(ledger_button.addr()), node, |_, _| Ok(()))?;
    for (name, action) in [
        (c"menu_button", HudAction::Menu),
        (c"button_goto", HudAction::GoTo),
        (c"history_button", HudAction::History),
        (c"menubar_modifiers_button", HudAction::Modifiers),
    ] {
        pass.hud_button(name, action)?;
    }
    let mut custom_mapmodes = [DisplayedObjectId::NONE; 10];
    for (slot, item) in custom_mapmodes.iter_mut().enumerate() {
        let name = CString::new(format!("custom_mapmode_{}", slot + 1)).unwrap();
        *item = pass.hud_button(&name, HudAction::MapMode { slot, tutorial })?;
    }
    minimap.commit_bindings(register)?;

    let mut observer = HostReconciler::default();
    if hud_root != 0 {
        observer.attach(m, hud_host, context);
        let mut pass = observer.begin_pass(&w, idler)?;
        pass.hud_button(c"observer_select_country", HudAction::Select)?;
        pass.hud_button(c"observer_unselect", HudAction::Unselect)?;
        observer.commit_bindings(register)?;
    }
    let mut messages = HostReconciler::default();
    if msg_root != 0 {
        messages.attach(m, message_host, context);
        let mut pass = messages.begin_pass(&w, idler)?;
        pass.hud_button(c"menubar_msg_settings", HudAction::Filter)?;
        if m.base != 0 && m.u8(m.at(game_string::LOCALIZE_AT)).unwrap_or(0) != 0 {
            for (name, key) in
                [(c"msg_icons_filter_me", c"FILTER_ME"), (c"msg_icons_filter_interesting", c"FILTER_INTERESTING"), (c"msg_icons_filter_other", c"FILTER_OTHER")]
            {
                if let Some(control) = w.button_or_checkbox(msg_root, name)? {
                    let localized = game_string::localized(m, key.as_ptr() as usize)?;
                    if let Ok(main) = GameText::from_vec(localized) {
                        pass.button_at(control, ButtonNode::new(name, Click::Inactive, &main), |_, _| Ok(()))?;
                    }
                }
            }
        }
        messages.commit_controls(None, register)?;
    }
    HUD_BUTTONS.set(Some(HudButtons { ledger_button, custom_mapmodes, tutorial, minimap, observer, messages }));
    Ok(())
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum HudAction {
    Ledger,
    Menu,
    GoTo,
    History,
    Modifiers,
    MapMode { slot: usize, tutorial: bool },
    Select,
    Unselect,
    Filter,
}

impl Scope<'_, '_, HudAction> {
    fn hud_button(&mut self, name: &CStr, action: HudAction) -> Result<DisplayedObjectId> {
        let at = self.widgets().find(self.window().addr(), GuiWindow::FIND_BUTTON, name)?;
        if at == 0 {
            return Ok(DisplayedObjectId::NONE);
        }
        self.button_at(Button(at), ButtonNode::new(name, Click::Bound(action), TipSpec::Empty), |_, _| Ok(()))?;
        Ok(DisplayedObjectId::from_addr(at))
    }
}

fn register(button: panels::bindings::Button, action: HudAction) -> Result<panels::bindings::Registration> {
    use eu4_harmony_core_domain::mechanics::Window;
    button.local(move |m, idler| {
        let idler = idler.addr();
        match action {
            HudAction::Ledger => {
                toggle_ledger_on_gui(m, idler)?;
            }
            HudAction::Menu => {
                TOGGLE_MENU.call(m, [idler])?;
            }
            HudAction::GoTo => {
                let goto = m.ptr(idler + GOTO_BOX)?;
                if goto != 0 {
                    SHOW_GOTO.call(m, [goto])?;
                    invalidate();
                }
            }
            HudAction::History => panels::mechanics::toggle(m, idler, Window::CountryHistory)?,
            HudAction::Modifiers => panels::mechanics::toggle(m, idler, Window::TriggeredModifiers)?,
            HudAction::MapMode { slot, tutorial } => cycle_custom_mapmode(m, idler, slot, tutorial, false)?,
            HudAction::Select => {
                m.write(idler + OBSERVER_SELECT_COUNTRY, &[1])?;
                return Ok(ApplyOutcome::Handled);
            }
            HudAction::Unselect => {
                m.write(idler + OBSERVER_SELECT_COUNTRY, &[0])?;
                panels::close_country_pages(m, idler)?;
                if let Some(root) = panels::ordered_root() {
                    panels::submit_input(root, crate::publication::InputPayload::ClearCountryInView)?;
                }
            }
            HudAction::Filter => toggle_message_country_filter(m, idler)?,
        }
        Ok(ApplyOutcome::Rebuild)
    })
}
