//! Preflight the complete native list layout before changing the scrollbar.
//! Even a row that stays off screen gets Hide, and Hide notifies listeners.
//! Only the presentation owner may walk this graph.
mod caption;

use super::native;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{
        gui::{classes, globals},
        list, GuiElement, GuiListBox, GuiTextBox, GuiWindow, TextTexture,
    },
    points::Point,
};

use eu4_harmony_core_render::drawing::resources::sprite::{self, Operation};

use classes::LIST_BOX as LIST_CLASS;
use eu4_harmony_core_native::objects::gui::GuiListEntry;
const ROWS: usize = eu4_harmony_core_native::objects::gui::GuiListBox::ROWS;
const ROW_WINDOW: usize = eu4_harmony_core_native::objects::gui::GuiListEntry::ENTRY_WINDOW;
const ROW_INDEX: usize = 0xf8;
const INDEX_CLASS: usize = GuiListBox::INDEX_CLASS;
const ORDINARY_ROW: usize = 0x1d4a140;
const ROW_METHODS: [(usize, usize); 6] =
    [(0x10, GuiListEntry::PLACE), (0x28, 0x152e120), (0x50, 0x10cbd90), (0x60, 0x152e1a0), (0x90, 0x955a0), (0x88, 0x152e090)];
const HIDE_LISTENERS: usize = 8;
const ENABLED: usize = 0x8d;
const SHOW_SOUND: usize = 0xa18;
const HIDE_SOUND: usize = 0xa20;
const NOTIFY_SHOWN: usize = 0xa8;
const ON_SHOW: usize = 0x10b4b70;
use super::super::SHOW_CONTEXT;
const TRACK_SHOW: usize = 0x230;
pub(super) const BUTTON_ATTACHMENT: usize = super::super::pointer::POPUP;

// The window operation visitor also covers subwindows and seven associative
// groups. Those can include other lists or controls with their own handlers.
const GROUPS: [usize; 7] = [GuiWindow::SCROLLBAR_NAMES, 0x970, 0x9a0, 0x9d0, 0x9e8, 0xa00, GuiWindow::TOGGLE_NAMES];
const VECTORS: [usize; 8] = [0x5b8, 0x618, 0x708, 0x738, 0x648, 0x678, 0x6a8, 0x768];

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x15310bf, "48 8d 05 52 f2 85 00 48 89 87 f8 00 00 00", "list row index").uses(&[INDEX_CLASS, ROW_INDEX]),
        Point::method(ORDINARY_ROW, 0, 0xfd2f98, "Delete a standard list entry through its row interface"),
        Point::method(LIST_CLASS, GuiListBox::ENTRIES, 0x1530610, "list entries via row index"),
        Point::method(INDEX_CLASS, GuiListBox::ENTRIES, 0x9a920, "list row index entries"),
        Point::method(LIST_CLASS, 0x110, 0x1532680, "recompute list capacity"),
        Point::method(LIST_CLASS, 0x108, 0x15323a0, "size list to its rows"),
        Point::keep(0x1543fb5, "4c 89 61 08", "row window listeners").uses(&[HIDE_LISTENERS]),
        Point::keep(0x1547dbf, "80 bb 8d 00 00 00 00", "show enables a disabled subtree").uses(&[ENABLED]),
        Point::keep(0x1547b7a, "48 8b 97 18 0a 00 00", "stop window show sound").uses(&[SHOW_SOUND]),
        Point::keep(0x1547ba9, "48 8b 97 20 0a 00 00", "window hide sound").uses(&[HIDE_SOUND]),
        Point::keep(0x1547dac, "ff 90 a8 00 00 00", "manager show notification").uses(&[NOTIFY_SHOWN]),
        Point::keep(ON_SHOW, "48 83 ec 28 48 8b 05 0d b5 28 01", "manager show context").uses(&[SHOW_CONTEXT]),
        Point::keep(0x10b4b9f, "80 b8 30 02 00 00 00", "manager tracking window shows").uses(&[TRACK_SHOW]),
        Point::keep(0x154e50c, "48 8b 99 18 0a 00 00", "visit window group").uses(&[GROUPS[0]]),
        Point::keep(0x154e61b, "48 8b 9d 70 09 00 00", "visit window group").uses(&[GROUPS[1]]),
        Point::keep(0x154e692, "48 8b 9d a0 09 00 00", "visit window group").uses(&[GROUPS[2]]),
        Point::keep(0x154e6cb, "48 8b 9d d0 09 00 00", "visit window group").uses(&[GROUPS[3]]),
        Point::keep(0x154e714, "48 8b 9d e8 09 00 00", "visit window group").uses(&[GROUPS[4]]),
        Point::keep(0x154e74b, "48 8b 9d 00 0a 00 00", "visit window group").uses(&[GROUPS[5]]),
        Point::keep(0x154e8db, "48 8b 9d b8 09 00 00", "visit window group").uses(&[GROUPS[6]]),
        Point::keep(0x154e55b, "48 8b 85 c0 05 00 00 45 33 f6 48 2b 85 b8 05 00 00", "visit window vector").uses(&[VECTORS[0]]),
        Point::keep(0x154e59b, "48 8b 85 20 06 00 00 48 2b 85 18 06 00 00", "visit window vector").uses(&[VECTORS[1]]),
        Point::keep(0x154e5db, "48 8b 85 10 07 00 00 48 2b 85 08 07 00 00", "visit window vector").uses(&[VECTORS[2]]),
        Point::keep(0x154e794, "48 8b 85 40 07 00 00 48 2b 85 38 07 00 00", "visit window vector").uses(&[VECTORS[3]]),
        Point::keep(0x154e7db, "48 8b 85 50 06 00 00 48 2b 85 48 06 00 00", "visit window vector").uses(&[VECTORS[4]]),
        Point::keep(0x154e81b, "48 8b 85 80 06 00 00 48 2b 85 78 06 00 00", "visit window vector").uses(&[VECTORS[5]]),
        Point::keep(0x154e85b, "48 8b 85 b0 06 00 00 48 2b 85 a8 06 00 00", "visit window vector").uses(&[VECTORS[6]]),
        Point::keep(0x154e89b, "48 8b 85 70 07 00 00 48 2b 85 68 07 00 00", "visit window vector").uses(&[VECTORS[7]]),
    ];
    points.extend(caption::points());
    for (slot, method) in ROW_METHODS {
        points.push(Point::method(ORDINARY_ROW, slot, method, "ordinary list row operation"));
    }
    points
}

pub(super) fn visual(m: &Memory, node: usize) -> Result<bool> {
    let class = m.ptr(node)?;
    if class == m.at(TextTexture::CLASS) {
        return Ok(caption::check(m, node)?.ready());
    }
    if class == m.at(classes::TEXT_RENDERER) {
        return Ok(true);
    }
    Ok(sprite::check(m, node, Operation::RowVisibility)?.ready())
}

fn child(m: &Memory, owner: usize) -> Result<bool> {
    if owner == 0 || m.u8(owner + GuiElement::DEAD)? != 0 {
        return Ok(false);
    }
    let class = m.ptr(owner)?;
    if class == m.at(classes::BUTTON) {
        let extra = m.ptr(owner + native::BUTTON_EXTRA)?;
        return Ok(m.ptr(owner + BUTTON_ATTACHMENT)? == 0 && visual(m, m.ptr(owner + native::BUTTON_NODE)?)? && (extra == 0 || visual(m, extra)?));
    }
    if class == m.at(classes::TEXT_BOX) {
        return Ok(m.ptr(owner + GuiTextBox::SCROLLBAR)? == 0 && m.ptr(m.ptr(owner + GuiTextBox::RENDERER)?)? == m.at(classes::TEXT_RENDERER));
    }
    if class == m.at(native::GAME_ICON_CLASS) || class == m.at(native::BASE_ICON_CLASS) {
        return visual(m, m.ptr(owner + native::ATTACHED_NODE)?);
    }
    Ok(false)
}

fn row_window(m: &Memory, root: usize) -> Result<bool> {
    let gui = root + GuiWindow::GUI;
    if root == 0
        || m.ptr(root)? != m.at(classes::WINDOW)
        || m.ptr(gui)? != m.at(classes::WINDOW_GUI)
        || m.u8(root + GuiWindow::DEAD)? != 0
        || m.u8(gui + ENABLED)? == 0
        || m.ptr(root + HIDE_LISTENERS)? != 0
        || m.ptr(root + GuiWindow::BACKGROUND)? != 0
        || m.ptr(gui + SHOW_SOUND)? != 0
        || m.ptr(gui + HIDE_SOUND)? != 0
        || m.ptr(native::window_node(m, GuiWindow::from_addr(root).ok_or("null window")?)?)? != m.at(classes::CONTAINER)
    {
        return Ok(false);
    }
    if m.ptr(root + GuiWindow::SUBWINDOWS)? != m.ptr(root + GuiWindow::SUBWINDOWS_END)? {
        return Ok(false);
    }
    for group in GROUPS {
        if m.ptr(root + group)? != 0 {
            return Ok(false);
        }
    }
    for vector in VECTORS {
        let begin = m.ptr(root + vector)?;
        let count = containers::span(begin, m.ptr(root + vector + 8)?, 8, containers::MOST)?;
        for index in 0..count {
            if !child(m, m.ptr(begin + index * 8)?)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) fn safe(m: &Memory, root: usize) -> Result<bool> {
    if m.ptr(root)? != m.at(LIST_CLASS) || m.ptr(root + ROW_INDEX)? != m.at(INDEX_CLASS) {
        return Ok(false);
    }
    let manager = m.ptr(m.at(globals::MANAGER))?;
    let context = m.ptr(m.at(SHOW_CONTEXT))?;
    if manager == 0 || m.vslot(manager, NOTIFY_SHOWN)? != m.at(ON_SHOW) || context == 0 || m.u8(context + TRACK_SHOW)? != 0 {
        return Ok(false);
    }
    let rows = root + ROWS;
    let count = containers::bounded(m.i32(rows + list::COUNT)?, containers::MOST)?;
    if count == 0 || m.u8(rows + list::CHANGING)? != 0 {
        return Ok(false);
    }
    // Row subclasses share the window adapters. Verify those six slots once
    // per run of identical vtables without retaining a pointer across events.
    let mut checked = 0;
    let mut node = m.ptr(rows + list::HEAD)?;
    for _ in 0..count {
        if node == 0 || m.u8(node + list::REMOVED)? != 0 {
            return Ok(false);
        }
        let row = m.ptr(node + list::ITEM)?;
        let class = m.ptr(row)?;
        if class == 0 {
            return Ok(false);
        }
        if class != checked {
            for (slot, method) in ROW_METHODS {
                if m.ptr(class + slot)? != m.at(method) {
                    return Ok(false);
                }
            }
            checked = class;
        }
        if !row_window(m, m.ptr(row + ROW_WINDOW)?)? {
            return Ok(false);
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(node == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::GuiTextRenderer,
        test_image::{Image, Object},
    };

    fn row(m: &Memory, methods: usize) -> Object {
        let window =
            Object::new(0xa80).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64).u8(GuiWindow::GUI + ENABLED, 1);
        let node = Object::new(0x180).u64(0, m.at(classes::CONTAINER) as u64).u64(GuiTextRenderer::OWNER, (window.at() + GuiWindow::GUI) as u64);
        Object::new(0x18).u64(0, methods as u64).points_to(ROW_WINDOW, window.points_to(0xa30, node))
    }

    struct Fixture {
        _manager: Object,
        context: Object,
        methods: Object,
        list: Object,
        window: usize,
    }

    fn list_fixture(image: &Image) -> Fixture {
        let m = image.memory();
        let manager = Object::new(8).points_to(0, Object::new(NOTIFY_SHOWN + 8).u64(NOTIFY_SHOWN, m.at(ON_SHOW) as u64));
        let context = Object::new(TRACK_SHOW + 1);
        image.u64(globals::MANAGER, manager.at() as u64).u64(SHOW_CONTEXT, context.at() as u64);
        let methods = Object::new(0x98);
        for (slot, method) in ROW_METHODS {
            methods.set(slot, &m.at(method).to_le_bytes());
        }
        let last = row(m, methods.at());
        let window = m.ptr(last.at() + ROW_WINDOW).unwrap();
        let list = Object::new(0x2c0)
            .u64(0, m.at(LIST_CLASS) as u64)
            .u64(ROW_INDEX, m.at(INDEX_CLASS) as u64)
            .list(ROWS, vec![(row(m, methods.at()), false), (last, false)]);
        Fixture { _manager: manager, context, methods, list, window }
    }

    #[test]
    fn a_captured_thumb_must_still_belong_to_its_visible_list() {
        use crate::window_ordering::interaction::scroll::{self, tests::scrollbar};

        let image = Image::new();
        let m = image.memory();
        let fixture = list_fixture(&image);
        let list = &fixture.list;
        let callback = Object::new(0x50)
            .u64(0, m.at(scroll::DELEGATE) as u64)
            .u64(scroll::RECEIVER, list.at() as u64)
            .u64(scroll::CHANGED, m.at(scroll::LIST_CHANGED) as u64);
        let bar = scrollbar(m, callback);
        let thumb = m.ptr(bar.at() + scroll::THUMB).unwrap();
        let delegate = bar.at() + scroll::THUMB_DELEGATE;
        let owner = GuiListBox::ELEMENT;
        list.set(owner, &m.at(GuiListBox::ELEMENT_CLASS).to_le_bytes());
        list.set(owner + GuiElement::VISIBLE, &[1]);
        let allowed = || scroll::list_thumb(m, bar.at(), delegate, thumb).unwrap();
        assert!(!allowed());
        list.set(owner + scroll::LIST_BAR, &bar.at().to_le_bytes());
        assert!(allowed());
        assert!(!scroll::list_thumb(m, bar.at(), delegate + 8, thumb).unwrap());
        assert!(!scroll::list_thumb(m, bar.at(), delegate, thumb + 8).unwrap());
        for field in [scroll::HORIZONTAL, scroll::SCREEN_RELATIVE] {
            bar.set(field, &[1]);
            assert!(!allowed());
            bar.set(field, &[0]);
        }
        list.set(owner + GuiElement::DEAD, &[1]);
        assert!(!allowed());
        list.set(owner + GuiElement::DEAD, &[0]);
        m.write(fixture.window + HIDE_LISTENERS, &1usize.to_le_bytes()).unwrap();
        assert!(!allowed());
    }

    #[test]
    fn preflight_covers_hidden_rows_and_all_layout_adapters() {
        let image = Image::new();
        let m = image.memory();
        let Fixture { _manager, context, methods, list, window } = list_fixture(&image);
        assert!(safe(m, list.at()).unwrap());
        for (slot, method) in ROW_METHODS {
            methods.set(slot, &0usize.to_le_bytes());
            assert!(!safe(m, list.at()).unwrap());
            methods.set(slot, &m.at(method).to_le_bytes());
        }
        for field in [HIDE_LISTENERS, GuiWindow::BACKGROUND, GuiWindow::GUI + HIDE_SOUND, GuiWindow::SUBWINDOWS].into_iter().chain(GROUPS) {
            m.write(window + field, &1usize.to_le_bytes()).unwrap();
            assert!(!safe(m, list.at()).unwrap());
            m.write(window + field, &0usize.to_le_bytes()).unwrap();
        }
        context.set(TRACK_SHOW, &[1]);
        assert!(!safe(m, list.at()).unwrap());
    }

    #[test]
    fn buttons_and_labels_cannot_dispatch_nested_controls() {
        let m = Memory { base: 0x140000000 };
        let shield =
            Object::new(0x1c0).u64(0, m.at(classes::SHIELD_NODE) as u64).points_to(0x1b8, Object::new(0x290).u64(0, m.at(classes::SHIELD_TYPE) as u64));
        let button = Object::new(native::BUTTON_NODE + 8).u64(0, m.at(classes::BUTTON) as u64).points_to(native::BUTTON_NODE, shield);
        let text = Object::new(GuiTextBox::SCROLLBAR + 8)
            .u64(0, m.at(classes::TEXT_BOX) as u64)
            .points_to(GuiTextBox::RENDERER, Object::new(8).u64(0, m.at(classes::TEXT_RENDERER) as u64));
        for (control, field) in [(button, BUTTON_ATTACHMENT), (text, GuiTextBox::SCROLLBAR)] {
            assert!(child(&m, control.at()).unwrap());
            control.set(field, &1usize.to_le_bytes());
            assert!(!child(&m, control.at()).unwrap());
        }
    }
}
