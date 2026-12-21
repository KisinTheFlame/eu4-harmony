//! GUI-only list ownership. Native buckets own their entries and detach the
//! list before deleting them. Projected entries belong to the list itself.
use super::{find_button_direct, gui_idler_addr, next_input_serial, on_gui_thread, uses_ordered_inputs, with_interface_session};
use crate::{
    drawing::{
        alerts,
        publication::{
            world_executor, AlertAction, BindingLifetime, GameText, InputPayload, OrderedCommand, OrderedInput, OutlinerRowKey, PressStamp, Publication,
            PublicationRoot,
        },
        TooltipContent,
    },
    input::GuiPos,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_heap, game_string, hooked_memory,
    memory::Memory,
    mid_hook,
    objects::{campaign::globals::WORLD, gui::functions, GuiListBox, GuiListEntry, GuiWindow},
    points::{GameFunction, Point},
    replace_hook,
};

use eu4_harmony_core_world::domain::outliner::{Open, OutlinerCategory, Row, CATEGORIES};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::CStr,
    sync::atomic::{AtomicUsize, Ordering},
};

const LIST: usize = 0x4b0;
const DETACH: GameFunction<1> = GameFunction::at(0x1532310);
pub(super) const OUTLINER: usize = 0x1418;
const MANAGER: usize = 0x58;

const RIGHT_CLICK: usize = eu4_harmony_core_native::objects::gui::GuiButton::RIGHT_CLICK;
const SCROLLBAR: usize = 0x1e8;
const SLIDER: usize = 0xc8;
const VALUE: usize = 0x424;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Identity {
    Header(OutlinerCategory),
    Item(OutlinerRowKey),
}

struct Entry {
    native: usize,
    fresh: bool,
    identity: Identity,
    position: usize,
    button: usize,
    label: usize,
    info: usize,
    lifetime: BindingLifetime,
    text: GameText,
    value: GameText,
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
    static DISPLAY: RefCell<Display> = RefCell::new(Display::default());
    static HELD: Cell<Option<Held>> = const { Cell::new(None) };
}
// The repair observer can detach the view during world teardown.
static OWNED: AtomicUsize = AtomicUsize::new(0);

fn ordered() -> bool {
    on_gui_thread() && uses_ordered_inputs()
}

pub(super) fn reset() {
    // EMPTY still needs OWNED to retire the list's native rows.
    DISPLAY.take();
    HELD.take();
}

fn retire(m: &Memory, list: usize) -> Result<bool> {
    if list == 0 || OWNED.compare_exchange(list, 0, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Ok(false);
    }
    reset();
    functions::LIST_CLEAR.call(m, [list])?;
    Ok(true)
}

replace_hook! {
    EMPTY(ctx) => {
        if retire(&hooked_memory(), ctx.rcx).unwrap_or(false) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

replace_hook! {
    REFRESH(ctx) => {
        let m = hooked_memory();
        if !ordered() {
            if let Ok(list) = m.ptr(ctx.rcx + LIST) {
                let _ = retire(&m, list);
            }
            return Replace::Original;
        }
        let owner = ctx.rcx;
        with_interface_session(
            |p| {
                if let Err(e) = project(&m, owner, p) {
                    log_once!("drawing: outliner projection failed: {e}");
                }
            },
            || (),
        );
        Replace::Return
    }
}
replace_hook! {
    RELINK(ctx) => {
        if ordered() {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

mid_hook! {
    REMOVE_MP(ctx) -> Native = 0x1290476, Remove = 0x129047f => {
        if ordered() {
            return Exit::Remove;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    OMIT_MP(ctx) -> Native = 0x12904fe, Skip = 0x12905b8 => {
        if ordered() {
            return Exit::Skip;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    CHECKBOX(ctx) -> Native = 0x128be3f, Local = 0x128be46 => {
        let idler = gui_idler_addr();
        if ordered() && idler != 0 {
            ctx.rdx = idler;
            return Exit::Local;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    HEADER(ctx) -> Native = 0x12ad96a, Local = 0x12ad971 => {
        let idler = gui_idler_addr();
        if ordered() && idler != 0 {
            ctx.rdx = idler;
            return Exit::Local;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}

fn set_text(m: &Memory, object: usize, value: &GameText) -> Result<()> {
    if object == 0 {
        return Ok(());
    }
    game_string::with_output(m, |string| {
        game_string::append_checked(m, string, value.as_bytes())?;
        functions::TEXT_SET.call(m, [object, string, 0])?;
        Ok(())
    })
}
fn field(m: &Memory, root: usize, name: &CStr) -> Result<usize> {
    functions::FIND_TEXT.call(m, [root, name.as_ptr() as usize])
}

fn create(m: &Memory, list: usize, manager: usize, identity: Identity) -> Result<Entry> {
    let header = matches!(identity, Identity::Header(_));
    let template: &[u8] = if header { b"outliner_header_entry" } else { b"outliner_standard_entry" };
    let entry = game_string::with_output(m, |name| -> Result<usize> {
        game_string::append_checked(m, name, template)?;
        let entry = game_heap::new(m, GuiListEntry::SIZE)?;
        if entry == 0 {
            return Err("cannot allocate outliner entry".into());
        }
        functions::LIST_ENTRY.call(m, [entry, manager, name])?;
        Ok(entry)
    })?;
    let root = m.ptr(entry + GuiListEntry::WINDOW)?;
    if root == 0 {
        game_heap::delete(m, entry, GuiListEntry::SIZE)?;
        return Err("missing outliner row template".into());
    }
    functions::LIST_ADD.call(m, [list, entry, 0])?;
    let button = if header { 0 } else { find_button_direct(m, root, c"outliner_standard")? };
    let label = field(m, root, c"entry_text")?;
    let info = if header { 0 } else { field(m, root, c"info_text")? };
    Ok(Entry {
        native: entry,
        fresh: true,
        position: 0,
        identity,
        button,
        label,
        info,
        text: GameText::empty(),
        value: GameText::empty(),
        lifetime: world_executor().next_binding_lifetime(),
        action: None,
    })
}

struct Desired<'a> {
    identity: Identity,
    position: usize,
    title: &'a GameText,
    row: Option<&'a Row>,
}
impl Entry {
    fn update(&mut self, m: &Memory, want: &Desired<'_>) -> Result<()> {
        let created = std::mem::take(&mut self.fresh);
        self.position = want.position;
        let action = want.row.map(|r| r.left);
        if self.identity != want.identity || self.action != action {
            self.lifetime = world_executor().next_binding_lifetime();
            self.action = action;
            self.identity = want.identity;
        }
        if created || self.text != *want.title {
            set_text(m, self.label, want.title)?;
            self.text = want.title.clone();
        }
        if let Some(row) = want.row {
            if created || self.value != row.info {
                set_text(m, self.info, &row.info)?;
                self.value = row.info.clone();
            }
            if self.button != 0 {
                let enabled = u8::from(row.right.is_some());
                if m.u8(self.button + RIGHT_CLICK)? != enabled {
                    m.write(self.button + RIGHT_CLICK, &[enabled])?;
                }
            }
        }
        Ok(())
    }
}

pub(in crate::drawing) fn prepare(m: &Memory, idler: usize, p: &Publication) -> Result<()> {
    let owner = m.ptr(idler + OUTLINER)?;
    if owner != 0 {
        project(m, owner, p)?;
    }
    Ok(())
}

pub(in crate::drawing) fn bound(binding: BindingLifetime) -> bool {
    DISPLAY.with_borrow(|d| d.list == OWNED.load(Ordering::Acquire) && d.entries.iter().any(|e| e.lifetime == binding))
}

// While detached, the list owns no entries. Re-add by identity and run
// the deleting destructor on the same secondary interface as 0x152df00
// for every row that disappeared, even if creating a later row fails.
struct Detached<'a> {
    m: &'a Memory,
    rows: HashMap<Identity, Entry>,
}
impl Drop for Detached<'_> {
    fn drop(&mut self) {
        for row in self.rows.values() {
            let interface = row.native + 0x38;
            if let Ok(destroy) = self.m.vslot(interface, 0) {
                let _ = self.m.call(destroy, &[interface, 1]);
            }
        }
    }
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
    let mut wanted = Vec::new();
    if let Some(out) = p.outliner.as_deref() {
        // Use the live configuration order, including changes between publications.
        let mut visited = 0u32;
        for i in 0..0x1a {
            let at = owner + i * 0x28;
            if m.u8(at + 0x38)? == 0 {
                continue;
            }
            let id = m.u8(at + 0x18)?;
            let Some(&category) = CATEGORIES.iter().find(|&&c| c as u8 == id) else {
                continue;
            };
            let bit = 1u32 << id;
            if visited & bit != 0 {
                continue;
            }
            visited |= bit;
            let bucket = out.get(category);
            if bucket.rows.is_empty() {
                continue;
            }
            wanted.push(Desired { position: 0, identity: Identity::Header(category), title: &bucket.title, row: None });
            for (position, row) in bucket.rows.iter().enumerate() {
                wanted.push(Desired { position, identity: Identity::Item(row.key), title: &row.label, row: Some(row) });
            }
        }
    }
    let mut display = DISPLAY.take();
    let same = list == display.list && OWNED.load(Ordering::Acquire) == list && display.root.is_some_and(|root| root.same_context(&p.root()));
    let rebuild = !same
        || display.entries.len() != wanted.len()
        || display.entries.iter().zip(&wanted).any(|(entry, w)| matches!(entry.identity, Identity::Header(_)) != matches!(w.identity, Identity::Header(_)));
    if rebuild {
        let scroll = m.ptr(list + SCROLLBAR)?;
        let position = if scroll != 0 { Some(f32::from_bits(m.u32(scroll + SLIDER + VALUE)?)) } else { None };
        let mut detached = Detached { m, rows: HashMap::new() };
        if same {
            // Our detach must bypass EMPTY's normal teardown behavior.
            OWNED.store(0, Ordering::Release);
            let result = DETACH.call(m, [list]);
            OWNED.store(list, Ordering::Release);
            result?;
            HELD.take();
            detached.rows = display.entries.drain(..).map(|row| (row.identity, row)).collect();
        } else if !retire(m, list)? {
            DETACH.call(m, [list])?;
        }
        OWNED.store(list, Ordering::Release);
        display = Display { list, root: Some(p.root()), entries: Vec::with_capacity(wanted.len()) };
        for want in &wanted {
            if let Some(old) = detached.rows.get(&want.identity) {
                functions::LIST_ADD.call(m, [list, old.native, 0])?;
                display.entries.push(detached.rows.remove(&want.identity).unwrap());
            } else {
                display.entries.push(create(m, list, manager, want.identity)?);
            }
        }
        m.call(m.vslot(list, GuiListBox::LAYOUT)?, &[list])?;
        if let Some(value) = position {
            // Layout computes a new range. Restore only the value, allowing
            // the native setter to clamp it and reposition the thumb.
            let slider = scroll + SLIDER;
            // SAFETY: CScrollbar's value interface takes the requested value
            // in XMM1 and the notification flag in R9B. Layout follows here.
            unsafe {
                let set: unsafe extern "C" fn(usize, f32, usize, u8) = std::mem::transmute(m.vslot(slider, 0x38)?);
                set(slider, value, 0, 0);
            }
            m.call(m.vslot(list, GuiListBox::LAYOUT)?, &[list])?;
        }
    }
    for (entry, want) in display.entries.iter_mut().zip(wanted) {
        entry.update(m, &want)?;
    }
    DISPLAY.set(display);
    Ok(())
}

pub(in crate::drawing) fn press(button: usize, right: bool) {
    HELD.set(capture(button, right));
}

pub(super) fn capture(button: usize, right: bool) -> Option<Held> {
    DISPLAY.with_borrow(|d| {
        if button == 0 || d.list != OWNED.load(Ordering::Acquire) {
            return None;
        }
        let entry = d.entries.iter().find(|e| e.button == button)?;
        let Identity::Item(key) = entry.identity else {
            return None;
        };
        let stamp = world_executor().capture_press(entry.lifetime)?;
        Some(Held { button, right, key, stamp })
    })
}

fn live<'a>(p: &'a Publication, d: &Display, e: &Entry) -> Option<&'a Row> {
    if d.list != OWNED.load(Ordering::Acquire) || !d.root?.same_context(&p.root()) {
        return None;
    }
    let Identity::Item(key) = e.identity else {
        return None;
    };
    let bucket = p.outliner.as_ref()?.get(key.category);
    bucket.rows.get(e.position).filter(|row| row.key == key && Some(row.left) == e.action)
}

fn release(m: &Memory, button: usize, right: bool) {
    if !ordered() {
        return;
    }
    if let Some(held) = HELD.take() {
        release_held(m, button, right, held);
    }
}

pub(super) fn release_held(m: &Memory, button: usize, right: bool, held: Held) {
    if held.button != button || held.right != right {
        return;
    }
    with_interface_session(
        |p| {
            let Some((row, binding)) = DISPLAY.with_borrow(|d| {
                let entry = d.entries.iter().find(|e| e.button == button)?;
                if entry.identity != Identity::Item(held.key) || !world_executor().validate_press(held.stamp, entry.lifetime) {
                    return None;
                }
                Some((live(p, d, entry)?, entry.lifetime))
            }) else {
                return;
            };
            let Some(actor) = p.player().actor_country else {
                return;
            };
            if right {
                let Some(order) = row.right else {
                    return;
                };
                let root = p.root();
                let command = OrderedCommand::Outliner { actor, key: row.key, order };
                let payload = InputPayload::Command { binding, command };
                if let Err(e) = world_executor().submit(OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, payload)) {
                    log_once!("drawing: outliner command skipped: {e:?}");
                }
                return;
            }
            let idler = gui_idler_addr();
            let action = match row.left {
                Open::Province(id) => AlertAction::SelectProvince(id),
                Open::Unit(id) => AlertAction::CycleUnits(Box::new([id])),
                Open::Diplomacy(tag) => AlertAction::Diplomacy(tag),
                Open::Page(page) => AlertAction::CountryPage(page),
                Open::Enable(slot) => {
                    if let Err(e) = alerts::enable(m, idler, slot) {
                        log_once!("drawing: cannot restore alert: {e}");
                    }
                    return;
                }
            };
            alerts::dispatch(m, idler, held.stamp, action);
        },
        || (),
    );
}

replace_hook! {
    LEFT(ctx) => {
        if HELD.get().is_some() {
            let m = hooked_memory();
            if let Ok(button) = m.ptr(ctx.rdx) {
                release(&m, button, false);
            }
        }
        Replace::Original
    }
}
replace_hook! {
    RIGHT(ctx) => {
        if HELD.get().is_some() {
            release(&hooked_memory(), ctx.rdx, true);
        }
        Replace::Original
    }
}

pub(in crate::drawing) fn tooltips(p: &Publication, mut add: impl FnMut(usize, TooltipContent)) {
    DISPLAY.with_borrow(|d| {
        for entry in &d.entries {
            if entry.button == 0 {
                continue;
            }
            if let Some(row) = live(p, d, entry) {
                add(entry.button, TooltipContent { main: row.tooltip.as_bytes().to_vec(), delayed: Vec::new(), flags: [0; 4], position: GuiPos::new(0, 0) });
            }
        }
    });
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x152df2c, "48 8b 01 ba 01 00 00 00 ff 10", "Destroy the detached list entry"),
        Point::keep(0x1290bab, "48 8b 43 38 48 8d 4b 38 48 8d 54 24 58 ff 50 28", "List entry interface").uses(&[0x38]),
        Point::method(eu4_harmony_core_native::objects::gui::classes::LIST_BOX, 0x48, DETACH.rva(), "Detach outliner entries without destroying them"),
        Point::replace_hook(0x128cd30, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Project the published outliner", &REFRESH),
        Point::replace_hook(0x1290aa0, "48 89 5c 24 20 55 56 57 41 56 41 57 48 83 ec 20", "Keep native buckets out of the projected list", &RELINK),
        Point::replace_hook(0x1532310, "48 89 74 24 10 57 48 83 ec 20 48 8b f9 33 f6", "Release owned entries before the native list detaches", &EMPTY),
        Point::mid_hook(0x129046f, "48 8b 05 02 fa 0a 01", "Omit existing multiplayer configuration rows", &REMOVE_MP),
        Point::keep(0x1290476, "83 b8 60 0a 00 00 01", "Native multiplayer configuration test"),
        Point::keep(0x129047f, "48 8b 06 48 8b ce", "Remove the multiplayer entry"),
        Point::mid_hook(0x12904f7, "48 8b 05 7a f9 0a 01", "Skip the multiplayer category in single player", &OMIT_MP),
        Point::keep(0x12904fe, "83 b8 60 0a 00 00 01", "Native multiplayer category test"),
        Point::keep(0x12905b8, "ff c3 83 fb 1a", "Advance the configuration iterator"),
        Point::mid_hook(0x128be38, "48 8b 05 39 40 0b 01", "Use the GUI manager to create a checkbox", &CHECKBOX),
        Point::keep(0x128be3f, "48 8b 90 00 1e 00 00", "Native checkbox owner"),
        Point::keep(0x128be46, "4c 8d 45 17", "Checkbox template"),
        Point::mid_hook(0x12ad963, "48 8b 05 0e 25 09 01", "Use the GUI manager to create a header", &HEADER),
        Point::keep(0x12ad96a, "48 8b 90 00 1e 00 00", "Native header owner"),
        Point::keep(0x12ad971, "4c 8d 44 24 20", "Header template"),
        Point::keep(0x12ad976, "48 8b 52 58", "Outliner GUI manager").uses(&[MANAGER]),
        Point::replace_hook(0x1593260, "48 89 5c 24 08 57 48 83 ec 60 48 8b da 48 8b f9 48 8b 49 20", "Dispatch a projected row click", &LEFT),
        Point::replace_hook(0x15935b0, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 48 8b fa", "Dispatch a projected row right click", &RIGHT),
        Point::keep(0x1592db3, "80 bf 61 01 00 00 00", "Button accepts right clicks").uses(&[RIGHT_CLICK]),
        Point::keep(0x1592eac, "e8 ff 06 00 00", "Dispatch the released right button"),
        Point::keep(0x1593e1c, "e8 3f f4 ff ff", "Dispatch the released left button"),
        Point::keep(0x814af0, "e8 3b 82 a7 00", "Regular outliner refresh"),
        Point::keep(0x1290a4e, "e9 dd c2 ff ff", "Outliner refresh on open"),
        Point::keep(0x1298b80, "48 89 54 24 10 55 57 41 56 41 57 48 83 ec 28", "Append a native category and header"),
        Point::keep(0x1298fc0, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20", "Native bucket sort"),
        Point::keep(
            0x1437940,
            "40 53 48 83 ec 20 48 8b 99 48 06 00 00 80 bb d7 11 00 00 00 0f 94 c1 88 8b d7 11 00 00 48 8b 05 84 44 ff 00 88 88 88 02 00 00",
            "Local outliner toggle and settings",
        )
        .uses(&[0x11d7, 0x288]),
        Point::keep(0x1437976, "48 8b 83 18 14 00 00", "GUI outliner").uses(&[OUTLINER]),
        Point::keep(0x128cd8c, "44 38 a0 f5 00 00 00", "Outliner visibility").uses(&[GuiWindow::OPEN]),
        Point::keep(0x128cd7f, "48 8b 89 b0 04 00 00", "Outliner list").uses(&[LIST]),
        Point::keep(0x1290af4, "48 8d 0c 80 48 8d 1c cd 00 00 00 00", "Outliner category stride"),
        Point::keep(0x1290b00, "44 38 7c 33 38", "Category enabled").uses(&[0x38]),
        Point::keep(0x1290b0b, "0f b6 44 33 18", "Category identity").uses(&[0x18]),
        Point::keep(0x1290c04, "41 83 fe 1a", "Number of categories").uses(&[0x1a]),
        Point::keep(0x1290543, "48 8b 80 00 02 00 00", "Local outliner checkboxes").uses(&[0x200]),
        Point::keep(0x1290550, "38 18 74 0c 48 8b 48 10 48 8b c1", "Find a configured category"),
        Point::keep(0x1290577, "41 b1 01", "Enabled category checkbox"),
        Point::keep(0x153185c, "48 8b 89 e8 01 00 00", "Scrollbar of a list").uses(&[SCROLLBAR]),
        Point::keep(0x15318ae, "48 81 c1 c8 00 00 00 48 8b 01 ff 50 30", "Scrollbar range interface").uses(&[SLIDER]),
        Point::keep(0x15554a0, "f3 0f 10 81 24 04 00 00 c3", "Read scrollbar value").uses(&[VALUE]),
        Point::keep(
            0x15554ba,
            "f3 0f 5c 89 24 04 00 00 48 8d 99 38 ff ff ff 48 8b f9 45 0f b6 c1 48 8b cb e8 b8 00 00 00",
            "Set scrollbar value with optional notification",
        )
        .uses(&[VALUE]),
        Point::keep(0x152df00, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 09", "Delete entries owned by the list"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::domain::{outliner::Target, ProvinceId};

    #[test]
    fn reusing_a_button_for_another_province_invalidates_the_press() {
        use crate::drawing::panels::{self, DisplayedObjectId, PanelPress};
        use eu4_harmony_core_native::objects::campaign::Tag;
        let _guard = panels::test_publication_lock();
        let bus = world_executor();
        let root = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap().root();
        let m = Memory { base: 0 };
        let make = |id| {
            let province = ProvinceId::new(id).unwrap();
            Row {
                key: OutlinerRowKey { category: OutlinerCategory::Provinces, target: Target::Province(province) },
                label: GameText::empty(),
                info: GameText::empty(),
                tooltip: GameText::empty(),
                progress: None,
                frame: 1,
                left: Open::Province(province),
                right: None,
            }
        };
        let first = make(1);
        let next = make(183);
        let mut entry = Entry {
            native: 0,
            fresh: false,
            identity: Identity::Item(first.key),
            position: 0,
            button: 0,
            label: 0,
            info: 0,
            lifetime: world_executor().next_binding_lifetime(),
            text: GameText::empty(),
            value: GameText::empty(),
            action: Some(first.left),
        };
        let held = entry.lifetime;
        let button = DisplayedObjectId::from_addr(1);
        entry.button = button.addr();
        let list = 1;
        OWNED.store(list, Ordering::Release);
        DISPLAY.set(Display { list, root: Some(root), entries: vec![entry] });
        let local = PanelPress::capture(button, false).unwrap();
        assert!(local.matches(button, false));
        assert!(!local.matches(button, true));
        assert!(HELD.get().is_none());
        let mut entry = DISPLAY.take().entries.pop().unwrap();
        entry.button = 0;
        for row in [&first, &next] {
            let want = Desired { position: 0, identity: Identity::Item(row.key), title: &row.label, row: Some(row) };
            entry.update(&m, &want).unwrap();
            assert_eq!(entry.lifetime == held, row.key == first.key);
        }
        let super::super::PanelTarget::Row(press) = local.target else { panic!() };
        assert!(!bus.validate_press(press.stamp, entry.lifetime));
        OWNED.store(0, Ordering::Release);
        reset();
    }
}
