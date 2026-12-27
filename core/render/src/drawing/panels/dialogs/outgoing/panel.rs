//! Diplomacy owns one modal at a time. The generic dialog owns its window
//! and dismissal. The action lives here by value, outside the C++ object.
use super::*;
use crate::drawing::gui_queue;
use eu4_harmony_core_native::{game_string, objects::gui::diplomacy_page};
use eu4_harmony_core_world::{domain::foreign::Outgoing, Tag};
use std::cell::{Cell, RefCell};

#[derive(Clone)]
struct Modal {
    root: PublicationRoot,
    dialog: GuiDialog,
    window: GuiWindow,
    action: Option<Action>,
}
thread_local! {
    static MODAL: RefCell<Option<Modal>> = const { RefCell::new(None) };
}

pub(super) fn reset() {
    declare::reset();
    MODAL.replace(None);
}

pub(super) fn retain(m: &Memory, dialogs: &[GuiDialog], root: PublicationRoot) -> Result<()> {
    let Some(modal) = MODAL.with_borrow(Clone::clone) else { return Ok(()) };
    if !dialogs.contains(&modal.dialog) || modal.dialog.done(m)? || modal.dialog.window(m)? != Some(modal.window) || modal.window.dead(m)? {
        reset();
    } else if !root.same_context(&modal.root) {
        modal.dialog.set_done(m, true)?;
        reset();
    }
    Ok(())
}

pub(super) fn identity(m: &Memory, dialog: GuiDialog) -> Result<Option<Option<Action>>> {
    let Some(modal) = MODAL.with_borrow(Clone::clone).filter(|modal| modal.dialog == dialog) else { return Ok(None) };
    Ok((dialog.window(m)? == Some(modal.window)).then_some(modal.action))
}

pub(in crate::drawing) fn modal_open(m: &Memory, idler: usize) -> Result<bool> {
    let Some(idler) = InGameIdler::from_addr(idler) else { return Ok(false) };
    let dialogs = super::super::open_popup_dialogs(m, idler)?;
    let Some(root) = panels::ordered_root() else { return Ok(false) };
    retain(m, &dialogs, root)?;
    if MODAL.with_borrow(Clone::clone).is_some() {
        return Ok(true);
    }
    for dialog in dialogs {
        if is_managed_dialog(m, dialog) && !dialog.done(m)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(in crate::drawing) fn open(m: &Memory, idler: panels::IdlerId, root: PublicationRoot, outgoing: &Outgoing) -> Result<ApplyOutcome> {
    let current = || panels::ordered_root().is_some_and(|now| now.same_context(&root));
    let idler = idler.addr();
    if !active() || idler == 0 || idler != panels::gui_idler_addr() || !current() || modal_open(m, idler)? {
        return Ok(ApplyOutcome::Handled);
    }
    let (sender, target, template, action) = match outgoing {
        Outgoing::Peace { sender, target } => (*sender, *target, b"".as_slice(), None),
        Outgoing::Declare { sender, target, .. } => (*sender, *target, b"DeclareWarDialog".as_slice(), None),
        Outgoing::Confirm { action, template } => (action.sender(), Tag(action.to), *template, Some(action.clone())),
    };
    let owner = m.ptr(panels::pages(m, idler)? + 4 * 8)?;
    if owner == 0 || root.viewer.acting_country() != Some(sender) || sender == target || m.u64(owner + diplomacy_page::TARGET)? != target.0 {
        return Ok(ApplyOutcome::Handled);
    }
    if matches!(outgoing, Outgoing::Peace { .. }) {
        if super::super::peace::open(m, idler, target)? {
            panels::scene_changed();
            return Ok(ApplyOutcome::Rebuild);
        }
        return Ok(ApplyOutcome::Handled);
    }
    let page = m.ptr(owner + panels::ROOT)?;
    if page == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    let position = m.u64(page + GuiWindow::POSITION)? as usize;
    let pass = WidgetPass::new(m, &current);
    let opened = Cell::new(None);
    game_string::with_string(m, template, |name| {
        let empty = [0usize; 8];
        gui_queue::construct(
            m,
            idler,
            panels::map_prompts::SIZE,
            |at| gui_queue::MAKE.call(m, [at, idler, name, empty.as_ptr() as usize, empty.as_ptr() as usize]),
            |at| {
                let dialog = GuiDialog::from_addr(at).ok_or("missing diplomacy confirmation")?;
                let window = dialog.window(m)?.ok_or("missing diplomacy confirmation window")?;
                let w = window.addr();
                panels::map_prompts::passive_background(&pass, w)?;
                pass.set(w, GuiWindow::SET_POSITION, &[w, position])?;
                // Only a verdict for this exact action can activate confirmation.
                if let Some(button) = pass.button(w, c"AgreeButton")? {
                    pass.enabled(button, false)?;
                    let confirm = game_string::localized(m, c"CONFIRM".as_ptr() as usize)?;
                    game_string::with_string(m, &confirm, |s| pass.set(button.0, panels::foreign::CAPTION, &[button.0, s, 0]))?;
                }
                for (key, tag) in [(c"LeftShield", sender), (c"RightShield", target)] {
                    if let Some(button) = pass.button_or_shield(w, key)? {
                        pass.country_shield(idler, button, tag, true)?;
                    }
                }
                if let Outgoing::Declare { title, .. } = outgoing {
                    if let Some(label) = pass.label(w, c"Title")? {
                        pass.text(label, title.as_bytes())?;
                    }
                    if let Some(label) = pass.label(w, c"chance_string")? {
                        pass.text(label, b"")?;
                        pass.visible(label.0, false)?;
                    }
                    for key in [c"chance_string_bg", c"diplo_chance_reasons", c"diplo_chance_threshold", c"diplo_chance_frame"] {
                        if let Some(icon) = pass.icon(w, key)? {
                            pass.scripted(icon.0, false)?;
                        }
                    }
                }
                opened.set(Some(Modal { root, dialog, window, action: action.clone() }));
                pass.check()
            },
        )
    })?;
    let modal = opened.take().ok_or("missing outgoing dialog")?;
    MODAL.replace(Some(modal.clone()));
    if action.is_none() {
        declare::start(modal.dialog, modal.window, root, sender, target);
    }
    pass.set(modal.window.addr(), GuiWindow::RAISE_NODE, &[modal.window.addr()])?;
    panels::scene_changed();
    Ok(ApplyOutcome::Rebuild)
}
