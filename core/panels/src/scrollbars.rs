//! Native `CScrollbar::Show` and `CExtendedScrollbar::Show` carry no script-
//! or framework-hidden gate byte, so recursive `CWindow::Show` walks (such as
//! `CSmoothListbox` wheel scrolling refreshing proxy rows) unconditionally
//! reveal scrollbars that a panel projection hid. Track scrollbars explicitly
//! hidden through [`WidgetPass::visible`] and suppress passive native `Show`
//! calls until a pass reveals them or native teardown destroys them.

use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiElement},
    points::Point,
    replace_hook,
};
use std::{collections::BTreeSet, sync::Mutex};

const SCROLLBAR_SHOW_RVA: usize = 0x1555980;
const SCROLLBAR_DTOR_RVA: usize = 0x1553f10;
const EXTENDED_SCROLLBAR_SHOW_RVA: usize = 0x163eb40;
const EXTENDED_SCROLLBAR_DTOR_RVA: usize = 0x163e8e0;
const MAX_HIDDEN_SCROLLBARS: usize = 4096;

static HIDDEN: Mutex<BTreeSet<usize>> = Mutex::new(BTreeSet::new());

pub(crate) fn is_scrollbar(m: &Memory, object: usize) -> Result<bool> {
    if object == 0 {
        return Ok(false);
    }
    let vt = m.ptr(object)?;
    Ok(vt == m.at(classes::SCROLLBAR) || vt == m.at(classes::EXTENDED_SCROLLBAR))
}

pub(crate) fn is_hidden(object: usize) -> bool {
    object != 0 && HIDDEN.lock().unwrap().contains(&object)
}

/// Updates the managed hidden gate for `object`, returning `true` when `hidden`
/// transitions from `false` to `true`.
pub(crate) fn set_hidden(object: usize, hidden: bool) -> bool {
    if object == 0 {
        return false;
    }
    let mut set = HIDDEN.lock().unwrap();
    if hidden {
        if set.contains(&object) {
            return false;
        }
        if set.len() >= MAX_HIDDEN_SCROLLBARS {
            if let Some(&oldest) = set.iter().next() {
                set.remove(&oldest);
            }
        }
        set.insert(object)
    } else {
        set.remove(&object)
    }
}

pub(crate) fn on_destroy(object: usize) {
    if object != 0 {
        HIDDEN.lock().unwrap().remove(&object);
    }
}

pub(crate) fn reset() {
    HIDDEN.lock().unwrap().clear();
}

#[inline]
pub(crate) fn should_suppress_show(object: usize) -> bool {
    crate::uses_ordered_inputs() && crate::on_gui_thread() && is_hidden(object)
}

replace_hook! {
    SCROLLBAR_SHOW(ctx) => {
        if should_suppress_show(ctx.rcx) {
            return Replace::Return;
        }
        Replace::Original
    }
}

replace_hook! {
    EXTENDED_SCROLLBAR_SHOW(ctx) => {
        if should_suppress_show(ctx.rcx) {
            return Replace::Return;
        }
        Replace::Original
    }
}

replace_hook! {
    SCROLLBAR_DESTROY(ctx) => {
        on_destroy(ctx.rcx);
        Replace::Original
    }
}

replace_hook! {
    EXTENDED_SCROLLBAR_DESTROY(ctx) => {
        on_destroy(ctx.rcx);
        Replace::Original
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        // `classes::SCROLLBAR + GuiElement::SHOW` is already checked in `native::objects::gui`.
        Point::method(classes::EXTENDED_SCROLLBAR, GuiElement::SHOW, EXTENDED_SCROLLBAR_SHOW_RVA, "extended scrollbar Show virtual slot"),
        Point::replace_hook(
            SCROLLBAR_SHOW_RVA,
            "40 53 48 83 ec 20 c6 81 c5 00 00 00 01",
            "suppress passive CWindow::Show on framework-hidden scrollbars",
            &SCROLLBAR_SHOW,
        ),
        Point::replace_hook(
            EXTENDED_SCROLLBAR_SHOW_RVA,
            "40 53 48 83 ec 20 48 8b d9 48 8b 89 10 05 00 00",
            "suppress passive CWindow::Show on framework-hidden extended scrollbars",
            &EXTENDED_SCROLLBAR_SHOW,
        ),
        Point::replace_hook(
            SCROLLBAR_DTOR_RVA,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 20",
            "clear hidden scrollbar gate on scrollbar destruction",
            &SCROLLBAR_DESTROY,
        ),
        Point::replace_hook(
            EXTENDED_SCROLLBAR_DTOR_RVA,
            "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b d9",
            "clear hidden scrollbar gate on extended scrollbar destruction",
            &EXTENDED_SCROLLBAR_DESTROY,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        publication::{panel_bus, Revision, SessionId, Viewer},
        scene::{show_open_page_elements, VISIT},
        widgets::WidgetPass,
        GuiPassGuard, Tag,
    };
    use eu4_harmony_core_native::{
        objects::GuiWindow,
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn hidden_scrollbars_resist_passive_window_show_and_page_walks_until_shown_or_destroyed() {
        extern "C" fn show_scrollbar(bar: usize) {
            if should_suppress_show(bar) {
                return;
            }
            Memory { base: 0 }.write(bar + GuiElement::VISIBLE, &[1]).unwrap();
        }
        extern "C" fn hide_scrollbar(bar: usize) {
            Memory { base: 0 }.write(bar + GuiElement::VISIBLE, &[0]).unwrap();
        }
        extern "C" fn show_button(btn: usize) {
            Memory { base: 0 }.write(btn + GuiElement::VISIBLE, &[1]).unwrap();
        }
        extern "C" fn visit_elements(root: usize, visitor: usize) {
            let m = Memory { base: 0 };
            let record_fn = m.ptr(m.ptr(visitor).unwrap()).unwrap();
            let record: extern "C" fn(usize, usize) = unsafe { std::mem::transmute(record_fn) };
            for slot in [16, 24, 32] {
                let elem = m.ptr(root + slot).unwrap();
                if elem != 0 {
                    record(visitor, elem);
                }
            }
        }

        let _lock = crate::test_publication_lock();
        reset();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .function(VISIT.rva(), visit_elements as *const ())
            .u64(classes::SCROLLBAR + GuiElement::SHOW, show_scrollbar as *const () as u64)
            .u64(classes::SCROLLBAR + GuiElement::HIDE, hide_scrollbar as *const () as u64)
            .u64(classes::EXTENDED_SCROLLBAR + GuiElement::SHOW, show_scrollbar as *const () as u64)
            .u64(classes::EXTENDED_SCROLLBAR + GuiElement::HIDE, hide_scrollbar as *const () as u64)
            .u64(classes::BUTTON + GuiElement::SHOW, show_button as *const () as u64);

        let _ = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let _ = panel_bus().publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let _gui = GuiPassGuard::enter(m, None);
        let pass = WidgetPass::new(m, &|| true);

        let bar = Object::new(0x200).u64(0, m.at(classes::SCROLLBAR) as u64).u8(GuiElement::VISIBLE, 1);
        let ext_bar = Object::new(0x200).u64(0, m.at(classes::EXTENDED_SCROLLBAR) as u64).u8(GuiElement::VISIBLE, 0);
        let button = Object::new(0x200).u64(0, m.at(classes::BUTTON) as u64).u8(GuiElement::VISIBLE, 0);
        let page = Object::new(0xa80)
            .u64(0, m.at(classes::WINDOW) as u64)
            .u8(GuiWindow::OPEN, 1)
            .u64(16, bar.at() as u64)
            .u64(24, ext_bar.at() as u64)
            .u64(32, button.at() as u64);

        // Hide both scrollbars (even when ext_bar already had `+0xc5 == 0`).
        pass.visible(bar.at(), false).unwrap();
        pass.visible(ext_bar.at(), false).unwrap();
        assert!(is_hidden(bar.at()));
        assert!(is_hidden(ext_bar.at()));
        assert_eq!(m.u8(bar.at() + GuiElement::VISIBLE), Ok(0));
        assert_eq!(m.u8(ext_bar.at() + GuiElement::VISIBLE), Ok(0));

        // Simulate `CSmoothListbox` wheel scroll invoking `CWindow::Show` -> `CScrollbar::Show`.
        show_scrollbar(bar.at());
        show_scrollbar(ext_bar.at());
        assert_eq!(m.u8(bar.at() + GuiElement::VISIBLE), Ok(0));
        assert_eq!(m.u8(ext_bar.at() + GuiElement::VISIBLE), Ok(0));

        // Simulate initial country-page reveal (`show_open_page_elements`).
        show_open_page_elements(&pass, page.at()).unwrap();
        assert_eq!(m.u8(button.at() + GuiElement::VISIBLE), Ok(1));
        assert_eq!(m.u8(bar.at() + GuiElement::VISIBLE), Ok(0));
        assert_eq!(m.u8(ext_bar.at() + GuiElement::VISIBLE), Ok(0));

        // Explicit `WidgetPass::visible(_, true)` clears the gate and shows the scrollbar.
        pass.visible(bar.at(), true).unwrap();
        assert!(!is_hidden(bar.at()));
        assert_eq!(m.u8(bar.at() + GuiElement::VISIBLE), Ok(1));

        // Native destruction and world reset clear remaining hidden gates so recycled addresses start clean.
        on_destroy(ext_bar.at());
        assert!(!is_hidden(ext_bar.at()));
        show_scrollbar(ext_bar.at());
        assert_eq!(m.u8(ext_bar.at() + GuiElement::VISIBLE), Ok(1));

        pass.visible(bar.at(), false).unwrap();
        assert!(is_hidden(bar.at()));
        reset();
        assert!(!is_hidden(bar.at()));
    }
}
