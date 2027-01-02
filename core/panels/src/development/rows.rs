//! Resolve row templates from the active layout.
use super::{game_string, Point, Result, WidgetPass};
use eu4_harmony_core_native::objects::GuiManager;

const TEMPLATES: usize = 0xc8;
const FIND_TEMPLATE: usize = 8;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1014c23usize, "48 81 c1 c8 00 00 00 48 8b 01 48 8d 55 07 ff 50 08", "Find a category row template").uses(&[TEMPLATES, FIND_TEMPLATE]),
        Point::keep(0x1015d06usize, "48 8b 08 48 8b b9 a8 00 00 00", "Set institution progress").uses(&[eu4_harmony_core_native::objects::GuiElement::FRAME]),
    ]
}

pub(super) fn available(w: &WidgetPass, name: &[u8]) -> Result<bool> {
    Ok(template(w, name)? != 0)
}

pub(crate) fn template(w: &WidgetPass, name: &[u8]) -> Result<usize> {
    let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?.addr();
    let templates = manager + TEMPLATES;
    game_string::with_string(w.m, name, |key| w.call(templates, FIND_TEMPLATE, &[templates, key]))
}
