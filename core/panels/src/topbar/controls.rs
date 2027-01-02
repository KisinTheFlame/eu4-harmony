//! Top bar controls are bound once per window. Their native enablement and
//! the script pass are independent of button registration.
use super::*;
use crate::{actions::ApplyOutcome, bindings, reconciler::Scope, DisplayedObjectId};
use eu4_harmony_core_domain::mechanics::Window;
use eu4_harmony_core_native::game_string::with_string;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Intent {
    Ages,
    GreatPowers,
    Builder,
    Reforms,
    Envoy,
}

pub(super) fn bind(view: &mut Scope<Intent>) -> Result<()> {
    use Intent::*;
    let buttons = [
        (c"current_age_button", Ages),
        (c"age_icon", Ages),
        (c"great_power_button", GreatPowers),
        (c"open_build_interface_button", Builder),
        (c"government_reforms_button", Reforms),
    ];
    for (name, intent) in buttons.into_iter().chain(ENVOYS.map(|(icon, _)| (icon, Envoy))) {
        // The top bar's +0x68 lookup returns the pointer directly. If names
        // alias one sender the first lookup wins, even for an envoy alias.
        let at = view.widgets().find(view.window().addr(), GuiWindow::FIND_BUTTON, name)?;
        if at != 0 {
            view.fallback_binding(DisplayedObjectId::from_addr(at), intent);
        }
    }
    Ok(())
}

pub(super) fn register(button: bindings::Button, intent: Intent, top: HostWindowId) -> Result<bindings::Registration> {
    let sender = button.id;
    button.local(move |m, idler| {
        let idler = idler.addr();
        match intent {
            Intent::Ages => crate::mechanics::open_ages_on_gui(m, idler)?,
            Intent::GreatPowers => crate::mechanics::toggle(m, idler, Window::GreatPowers)?,
            Intent::Builder => {
                if !crate::close_builder_on_gui(m, idler, false)? {
                    crate::builders::reopen_on_gui(m, idler)?;
                }
            }
            Intent::Reforms => {
                if crate::governance::reforms_open(m, idler) {
                    crate::close_country_pages(m, idler)?;
                } else if let Some(page) = crate::CountryPageIndex::try_from_usize(3) {
                    crate::close_conflicting_panels(m, idler)?;
                    crate::open_country_page(m, idler, page)?;
                    crate::governance::open_reforms(m, idler)?;
                }
            }
            Intent::Envoy => {
                camera::cycle(m, idler, top.addr(), sender.addr())?;
                return Ok(ApplyOutcome::Handled);
            }
        }
        Ok(ApplyOutcome::Rebuild)
    })
}

pub(crate) fn government_reforms(w: &WidgetPass, idler: usize, status: eu4_harmony_core_domain::mechanics::ReformStatus) -> Result<()> {
    let top = w.m.ptr(idler + TOP)?;
    if top == 0 {
        return Ok(());
    }
    let root = w.m.ptr(top + TOP_WINDOW)?;
    if root == 0 {
        return Ok(());
    }
    if let Some(b) = w.button(root, c"government_reforms_button")? {
        if (w.m.i32(b.0 + GuiButton::STATE)? == GuiButton::STATE_DISABLED) == status.enabled {
            let sprite: &[u8] = if status.enabled { b"GFX_government_reforms_button" } else { b"GFX_government_reforms_button_disabled" };
            with_string(w.m, sprite, |s| w.set(b.0, SPRITE, &[b.0, s]))?;
            w.enabled(b, status.enabled)?;
        }
    }
    if let Some(progress) = status.progress {
        if let Some(icon) = w.icon(root, c"government_reforms_progress")? {
            w.frame(FrameTarget::Icon(icon), progress)?;
        }
    }
    Ok(())
}

pub(super) fn shield(w: &WidgetPass, main: usize, idler: usize, tag: Tag) -> Result<bool> {
    let shield = w.find(main, GuiWindow::FIND_BUTTON, c"player_shield")?;
    if shield == 0 {
        return Ok(false);
    }
    let applied = w.country_shield(idler, Button(shield), tag, true)?;
    if applied {
        w.set(shield, GuiElement::INDEX, &[shield, 0])?;
    }
    Ok(applied)
}
