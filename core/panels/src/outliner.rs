//! GUI-only list ownership. Native buckets own their entries and detach the
//! list before deleting them. Projected entries belong to the list itself.
#[cfg(any(test, feature = "testing"))]
pub mod fixture;
mod hooks;
mod input;
mod order;
mod recall;
mod rows;
#[cfg(test)]
mod tests;

pub use input::{bound, owns_button, press, tooltips};
pub(super) use input::{capture, release_held};

use super::lists::{self, DETACH, ENTRY_INTERFACE, HIDE_ENTRY, SCROLLBAR, SLIDER, VALUE};
use super::{gui_idler_addr, on_gui_thread, uses_ordered_inputs, widgets::WidgetPass, with_interface_session};
use crate::publication::{panel_bus, BindingLifetime, GameText, OrderedCommand, OutlinerRowKey, PressStamp, Publication, PublicationRoot};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::functions, list, GuiListBox, GuiWindow},
    points::{GameFunction, Point},
};

use eu4_harmony_core_domain::outliner::{Open, OutlinerCategory, Row, CATEGORIES};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
};

const MAX_HEIGHT: usize = 8;
const FOOTER: usize = 0x4a8;
const LIST: usize = 0x4b0;
const ENTRY_SIZE: usize = 0x28;
const LIST_POSITION: usize = 0x98;
const REFRESH_FOOTER: usize = 0x108;
const CONTENT_SIZE: GameFunction<2> = GameFunction::at(0x10c0320);
const RESIZE: GameFunction<2> = GameFunction::at(0x6ed370);
const MOVE_FOOTER: GameFunction<2> = GameFunction::at(0x1585d10);
pub(super) const OUTLINER: usize = 0x1418;
const MANAGER: usize = 0x58;

const RIGHT_CLICK: usize = eu4_harmony_core_native::objects::gui::GuiButton::RIGHT_CLICK;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Identity {
    Header(OutlinerCategory),
    Item(OutlinerRowKey),
}

struct Entry {
    native: usize,
    root: usize,
    identity: Identity,
    position: usize,
    button: usize,

    lifetime: BindingLifetime,
    text: Option<GameText>,
    value: Option<GameText>,
    unit_initialized: bool,
    frame: Option<u8>,
    action: Option<Open>,
}
#[derive(Default)]
struct Display {
    root: Option<PublicationRoot>,
    list: usize,
    entries: Vec<Entry>,
}

#[derive(Clone, Copy)]
pub(super) struct Held {
    stamp: PressStamp,
    button: usize,
    right: bool,
    key: OutlinerRowKey,
}

thread_local! {
    static RELINK_PENDING: Cell<bool> = const { Cell::new(false) };
    static DISPLAY: RefCell<Display> = RefCell::new(Display::default());
    static HELD: Cell<Option<Held>> = const { Cell::new(None) };
}
// The repair observer can detach the view during world teardown.
static OWNED: AtomicUsize = AtomicUsize::new(0);

fn ordered() -> bool {
    on_gui_thread() && uses_ordered_inputs()
}

pub(super) fn reset() {
    order::reset();
    clear_display();
}

fn clear_display() {
    // EMPTY still needs OWNED to retire the list's native rows.
    DISPLAY.take();
    RELINK_PENDING.set(false);
    HELD.take();
}

fn retire(m: &Memory, list: usize) -> Result<bool> {
    if list == 0 || OWNED.compare_exchange(list, 0, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Ok(false);
    }
    clear_display();
    functions::LIST_CLEAR.call(m, [list])?;
    Ok(true)
}

struct Desired<'a> {
    identity: Identity,
    position: usize,
    title: &'a GameText,
    row: Option<&'a Row>,
}
pub fn prepare(m: &Memory, idler: usize, p: &Publication) -> Result<()> {
    let owner = m.ptr(idler + OUTLINER)?;
    if owner != 0 {
        project(m, owner, p)?;
    }
    Ok(())
}

fn project(m: &Memory, owner: usize, p: &Publication) -> Result<()> {
    let idler = gui_idler_addr();
    if idler == 0 || m.ptr(idler + OUTLINER)? != owner || m.u8(m.ptr(owner)? + GuiWindow::OPEN)? == 0 {
        return Ok(());
    }
    let list = m.ptr(owner + LIST)?;
    let manager = m.ptr(idler + MANAGER)?;
    if list == 0
        || manager == 0
        || m.vslot(list, GuiListBox::ADD)? != m.at(functions::LIST_ADD)
        || m.vslot(list, GuiListBox::CLEAR)? != m.at(functions::LIST_CLEAR)
        || m.vslot(list, 0x48)? != m.at(DETACH)
    {
        return Ok(());
    }
    order::project(m, owner, list, manager, p)
}

pub(super) fn points() -> Vec<Point> {
    hooks::points()
}
