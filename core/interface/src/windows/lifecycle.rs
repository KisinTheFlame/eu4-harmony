//! The native lifetime of extension windows, pop-ups and their list rows.
//!
//! The same reconciliation runs against the game and a recording native
//! adapter in tests. A created root is owned before any further fallible
//! operation, subscriptions are retired before their objects die, and an
//! applied generation or list is committed only after it succeeds.
use super::gui;
use super::{self as live, Bound, Built, ElementOps, Key, Live, Shield, Tag, WantPopup, WantWindow, Wants};
use crate::{
    bound_element::{BoundElement, Hears, LiveElements, Look, Shown},
    native_gui,
    window_ordering::{self, Identity, Owned},
    ShieldResolution,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_heap,
    layout::NativeObject,
    memory::Memory,
    objects::{gui::functions, GuiListBox, GuiListEntry, GuiManager, GuiTextBox, GuiWindow},
};
use eu4_harmony_lua::{
    layout::{self, Kind, Placed},
    Property,
};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// State changes observed during native reconciliation that belong to
/// [`super::super::Windows`] and are applied after [`live::LIVE`] is dropped.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Events {
    pub dragged: Vec<(usize, String, (i32, i32))>,
    pub lost_popups: Vec<u32>,
}

/// Whether native Kill was entered matters more than whether it returned:
/// an entered call may mark the root dead before it faults. No pointer from
/// an attempted Kill may be read or retried by the framework afterwards.
pub(super) enum Kill {
    NotCalled(String),
    Attempted(Result<()>),
}

/// Native operations behind the lifetime protocol; neither the extension
/// state nor a caller decides when these operations happen.
pub(super) trait Native: ElementOps {
    type Reconciliation;
    fn begin_ordering(&mut self, wanted: &BTreeSet<Identity>) -> Self::Reconciliation;
    fn bind_ordering(&mut self, seen: &[Owned]) -> Result<()>;
    fn flush_ordering(&mut self) -> Result<()>;
    fn available(&mut self) -> Result<bool>;
    fn screen(&mut self) -> Result<(i32, i32)>;
    fn read(&mut self, path: &str, text: String) -> Result<()>;
    fn create(&mut self, name: &str) -> Result<GuiWindow>;
    fn close_panels(&mut self) -> Result<()>;
    fn position(&mut self, root: GuiWindow, at: (i32, i32)) -> Result<()>;
    fn placed(&mut self, root: GuiWindow) -> Result<(i32, i32)>;
    fn find(&mut self, root: GuiWindow, kind: Option<&Kind>, name: &str) -> Result<usize>;
    fn keep_still(&mut self, root: GuiWindow) -> Result<()>;
    fn show(&mut self, root: GuiWindow, shown: bool) -> Result<()>;
    fn kill(&mut self, root: GuiWindow) -> Kill;
    fn clear_rows(&mut self, list: GuiListBox) -> Result<()>;
    fn row(&mut self, list: GuiListBox, name: &str) -> Result<GuiWindow>;
    fn popup_text(&mut self, root: GuiWindow, text: &str) -> Result<()>;
    fn resolve_shield(&mut self, named: Option<&str>) -> Result<ShieldResolution>;
    fn country(&mut self, object: usize, tag: Tag) -> Result<()>;
}

struct Game<'a> {
    m: &'a Memory,
    manager: Option<GuiManager>,
}

impl ElementOps for Game<'_> {
    fn listener(&mut self, object: usize, look: Look) -> Result<BoundElement> {
        LiveElements(self.m, Hears::Windows).listener(object, look)
    }
    fn subscribed(&mut self, element: &BoundElement) -> bool {
        LiveElements(self.m, Hears::Windows).subscribed(element)
    }
    fn link(&mut self, element: &mut BoundElement) -> Result<()> {
        LiveElements(self.m, Hears::Windows).link(element)
    }
    fn unlink(&mut self, element: &mut BoundElement) -> Result<()> {
        LiveElements(self.m, Hears::Windows).unlink(element)
    }
    fn apply(&mut self, element: &mut BoundElement, shown: &Shown) -> Result<()> {
        LiveElements(self.m, Hears::Windows).apply(element, shown)
    }
}

impl Native for Game<'_> {
    type Reconciliation = window_ordering::Reconciliation;
    fn begin_ordering(&mut self, wanted: &BTreeSet<Identity>) -> Self::Reconciliation {
        window_ordering::begin_owned(wanted)
    }
    fn bind_ordering(&mut self, seen: &[Owned]) -> Result<()> {
        window_ordering::bind_owned(self.m, seen)
    }
    fn flush_ordering(&mut self) -> Result<()> {
        window_ordering::flush(self.m)
    }
    fn available(&mut self) -> Result<bool> {
        self.manager = GuiManager::current(self.m)?;
        Ok(self.manager.is_some())
    }
    fn screen(&mut self) -> Result<(i32, i32)> {
        live::screen(self.m, self.manager.ok_or("missing GUI manager")?)
    }
    fn read(&mut self, path: &str, text: String) -> Result<()> {
        live::read_definitions(self.m, self.manager.ok_or("missing GUI manager")?, path, text)
    }
    fn create(&mut self, name: &str) -> Result<GuiWindow> {
        live::create(self.m, self.manager.ok_or("missing GUI manager")?, name)
    }
    fn close_panels(&mut self) -> Result<()> {
        let idler = live::idler(self.m)?.addr();
        let _opening = Opening::new();
        if live::panels::uses_ordered_inputs() {
            return live::panels::close_conflicting_panels(self.m, idler);
        }
        live::CLOSE_VIEWS.call(self.m, [idler]).and_then(|_| live::CLOSE_PANELS.call(self.m, [idler])).map(|_| ())
    }
    fn position(&mut self, root: GuiWindow, at: (i32, i32)) -> Result<()> {
        live::set_position(self.m, root, at)
    }
    fn placed(&mut self, root: GuiWindow) -> Result<(i32, i32)> {
        let [x, y] = root.position().read_array(self.m)?;
        Ok((x, y))
    }
    fn find(&mut self, root: GuiWindow, kind: Option<&Kind>, name: &str) -> Result<usize> {
        live::find(self.m, root, kind, name)
    }
    fn keep_still(&mut self, root: GuiWindow) -> Result<()> {
        native_gui::keep_still(self.m, root, gui::BACKGROUND)
    }
    fn show(&mut self, root: GuiWindow, shown: bool) -> Result<()> {
        native_gui::show_window(self.m, root, shown)
    }
    fn kill(&mut self, root: GuiWindow) -> Kill {
        let checked = root.vslot(self.m, GuiWindow::KILL).and_then(|kill| {
            if kill == self.m.at(native_gui::WINDOW_KILL) {
                Ok(kill)
            } else {
                Err("a window's kill method changed".into())
            }
        });
        match checked {
            Err(e) => Kill::NotCalled(e),
            Ok(kill) => {
                // LIVE is held here, so the observer's try_lock may skip us.
                // Retire before entering Kill, including calls that fault.
                window_ordering::retire(root);
                Kill::Attempted(self.m.call(kill, &[root.addr()]).map(|_| ()))
            }
        }
    }
    fn clear_rows(&mut self, list: GuiListBox) -> Result<()> {
        for (slot, function) in [(GuiListBox::CLEAR, functions::LIST_CLEAR.rva()), (GuiListBox::ADD, functions::LIST_ADD.rva())] {
            if list.vslot(self.m, slot)? != self.m.at(function) {
                return Err("a list box's method is not the one the framework knows".into());
            }
        }
        functions::LIST_CLEAR.call(self.m, [list.addr()]).map(|_| ())
    }
    fn row(&mut self, list: GuiListBox, name: &str) -> Result<GuiWindow> {
        let manager = self.manager.ok_or("missing GUI manager")?;
        let Some(entry) = GuiListEntry::from_addr(game_heap::new(self.m, GuiListEntry::SIZE)?) else {
            return Err("the game allocated no list entry".into());
        };
        native_gui::with_string(self.m, name.as_bytes(), |t| functions::LIST_ENTRY.call(self.m, [entry.addr(), manager.addr(), t]))?;
        let Some(root) = entry.window(self.m)? else {
            game_heap::delete(self.m, entry.addr(), GuiListEntry::SIZE)?;
            return Err(format!("the game built no row {name}"));
        };
        // The list owns the entry from here, including when later binding
        // fails. Reconciliation then retires its listeners and clears it.
        functions::LIST_ADD.call(self.m, [list.addr(), entry.addr(), 1])?;
        Ok(root)
    }
    fn popup_text(&mut self, root: GuiWindow, text: &str) -> Result<()> {
        let text_box = live::find(self.m, root, Some(&Kind::Text { text: None, font: layout::Font::Body, align: layout::Align::Start }), gui::TEXT)?;
        let text_box = GuiTextBox::from_addr(text_box).ok_or("null popup text box")?;
        native_gui::write_text(self.m, text_box, &eu4_harmony_core_native::game_text::from_str(text))
    }
    fn resolve_shield(&mut self, named: Option<&str>) -> Result<ShieldResolution> {
        crate::resolve_shield_country(self.m, named)
    }
    fn country(&mut self, object: usize, tag: Tag) -> Result<()> {
        native_gui::set_resolved_country(self.m, object, tag)
    }
}

/// Native closing notifications during our own opening are ignored even
/// when an operation fails or unwinds through the framework's guard.
struct Opening(bool);
impl Opening {
    fn new() -> Self {
        Self(live::OPENING.swap(true, std::sync::atomic::Ordering::Relaxed))
    }
}
impl Drop for Opening {
    fn drop(&mut self) {
        live::OPENING.store(self.0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub(super) fn frame(m: &Memory, live: &mut Live, wants: &Wants) -> (Events, Result<()>) {
    reconcile(&mut Game { m, manager: None }, live, wants)
}

/// Fast path when no window declarations, properties, or pop-ups changed
/// since the last clean reconciliation: tracks player drags on open moveable
/// windows and flushes any pending native window-ordering updates.
pub(super) fn steady_frame(m: &Memory, live: &mut Live) -> (Events, Result<()>) {
    reconcile_steady(&mut Game { m, manager: None }, live)
}

pub(super) fn reconcile_steady(native: &mut impl Native, live: &mut Live) -> (Events, Result<()>) {
    let mut events = Events::default();
    let available = native.available();
    let drag_result: Result<()> = match available {
        Ok(true) => (|| {
            for built in &mut live.built {
                if let Key::Window(extension, name) = &built.key {
                    if built.moveable {
                        let now = native.placed(built.root)?;
                        if now != built.placed {
                            built.placed = now;
                            events.dragged.push((*extension, name.clone(), now));
                        }
                    }
                }
            }
            Ok(())
        })(),
        Ok(false) => {
            live.applied = None;
            Ok(())
        }
        Err(e) => {
            live.applied = None;
            Err(e)
        }
    };
    let flushed = native.flush_ordering();
    let errors: Vec<String> = [drag_result, flushed].into_iter().filter_map(Result::err).collect();
    if errors.is_empty() {
        (events, Ok(()))
    } else {
        live.applied = None;
        (events, Err(errors.join("; ")))
    }
}

pub(super) fn reconcile(native: &mut impl Native, live: &mut Live, wants: &Wants) -> (Events, Result<()>) {
    let mut events = Events::default();
    let mut appearances: BTreeMap<Identity, u64> = wants
        .windows
        .iter()
        .filter(|want| want.wanted.open)
        .map(|want| (Identity::Window(want.extension, want.layout.name.clone()), want.wanted.appearance))
        .collect();
    for WantPopup { number, .. } in &wants.popups {
        let Some(&appearance) = wants.appearances.get(number) else {
            live.applied = None;
            return (events, Err(format!("pop-up {number} has no appearance order")));
        };
        appearances.insert(Identity::Popup(*number), appearance);
    }
    let guard = native.begin_ordering(&appearances.keys().cloned().collect());
    let reconciled = reconcile_windows(native, live, wants, &mut events);
    // Reconciliation can fail after retaining a successfully shown root. Bind
    // those survivors even on that exit; closing roots must never be rebound.
    let seen: Vec<Owned> = live
        .built
        .iter()
        .filter_map(|built| {
            let identity = match &built.key {
                Key::Window(extension, name) => Identity::Window(*extension, name.clone()),
                Key::Popup(number) => Identity::Popup(*number),
            };
            appearances.get(&identity).map(|&appearance| Owned { identity, root: built.root, appearance })
        })
        .collect();
    let bound = native.bind_ordering(&seen);
    drop(guard);
    let flushed = native.flush_ordering();
    let (available, result) = match reconciled {
        Ok(available) => (available, Ok(())),
        Err(e) => (false, Err(e)),
    };
    let errors: Vec<String> = [result, bound, flushed].into_iter().filter_map(Result::err).collect();
    if errors.is_empty() {
        // The steady path does not apply properties or bind shields.
        let pending = live.built.iter().any(|built| built.has_pending_shields() || built.elements.iter().any(|b| b.element.has_deferred_country()));
        if available && live.read == Some(wants.generation) && live.closing.is_empty() && events.lost_popups.is_empty() && !pending {
            live.applied = Some(wants.applied());
        } else {
            live.applied = None;
        }
        (events, Ok(()))
    } else {
        live.applied = None;
        (events, Err(errors.join("; ")))
    }
}

fn reconcile_windows(native: &mut impl Native, live: &mut Live, wants: &Wants, events: &mut Events) -> Result<bool> {
    if !native.available()? {
        return Ok(false);
    }
    if live.world_origin.is_some_and(|origin| !origin.is_current()) {
        native_world_reset(native, live)?;
    } else {
        retry_closing(native, live)?;
    }
    live.world_origin = Some(live::PopupOrigin::capture());
    if live.read != Some(wants.generation) {
        remove(native, live, |b| matches!(b.key, Key::Window(..)))?;
        if !wants.definitions.is_empty() {
            native.read(live::WINDOWS_FILE, gui::file(&wants.definitions))?;
        }
        live.read = Some(wants.generation);
        live.failed.clear();
    }
    let open_popups: HashSet<u32> = wants.popups.iter().map(|p| p.number).collect();
    live.popup_shields.retain(|n, _| open_popups.contains(n));
    remove(native, live, |b| match &b.key {
        Key::Popup(n) => !open_popups.contains(n),
        Key::Window(e, w) => !wants.windows.iter().any(|ww| ww.extension == *e && &ww.layout.name == w && ww.wanted.open),
    })?;
    let screen = native.screen()?;
    let mut errors = Vec::new();
    for want in &wants.windows {
        let key = Key::Window(want.extension, want.layout.name.clone());
        if want.wanted.open && !live.built.iter().any(|b| b.key == key) && !live.failed.contains(&want.type_name) {
            match build_window(native, live, key.clone(), want, screen) {
                Ok(built) => live.built.push(built),
                Err(e) => {
                    live.failed.insert(want.type_name.clone());
                    live.report(format!("{} not built: {e}", want.layout.name));
                }
            }
        }
        let Some(at) = live.built.iter().position(|b| b.key == key) else { continue };
        let mut built = live.built.remove(at);
        let result: Result<()> = (|| {
            apply_window(native, live, &mut built, want)?;
            if built.moveable {
                let now = native.placed(built.root)?;
                if now != built.placed {
                    built.placed = now;
                    events.dragged.push((want.extension, want.layout.name.clone(), now));
                }
            }
            Ok(())
        })();
        // An error never loses the root or the partially applied bindings.
        live.built.push(built);
        if let Err(e) = result {
            errors.push(e);
        }
    }
    for want in &wants.popups {
        let WantPopup { number, popup, .. } = want;
        if let Some(at) = live.built.iter().position(|b| b.key == Key::Popup(*number)) {
            if live.built[at].has_pending_shields() || !want.origin.is_current() {
                let mut built = live.built.remove(at);
                bind_shields(native, live, &mut built, want);
                live.built.insert(at, built);
            }
            continue;
        }
        let name = format!("eu4h_popup_{number}");
        if !live.popups_read.contains(number) {
            if let Err(e) = native.read(live::POPUPS_FILE, gui::file(&[gui::popup(&name, popup)])) {
                errors.push(e);
                continue;
            }
            live.popups_read.insert(*number);
        }
        let shown = live.built.iter().filter(|b| matches!(b.key, Key::Popup(_))).count() as i32 % 8;
        match build_popup(native, live, want, &name, screen, shown) {
            Ok(built) => live.built.push(built),
            Err(e) => {
                live.report(format!("pop-up {number} not built: {e}"));
                events.lost_popups.push(*number);
            }
        }
    }
    if errors.is_empty() {
        Ok(true)
    } else {
        Err(errors.join("; "))
    }
}

fn unbind(native: &mut impl Native, elements: &mut Vec<Bound>) -> Result<()> {
    let mut result = Ok(());
    for mut bound in elements.drain(..) {
        result = result.and(native.unlink(&mut bound.element));
    }
    result
}

fn tear_down(native: &mut impl Native, live: &mut Live, built: &mut Built) -> Result<()> {
    if let Err(e) = unbind(native, &mut built.elements) {
        live.report(format!("window subscriptions at teardown: {e}"));
    }
    // Hiding is best effort: a failed hide must not prevent Kill. Retired
    // callbacks remain alive even when native unsubscription failed.
    if let Err(e) = native.show(built.root, false) {
        live.report(format!("window hide at teardown: {e}"));
    }
    match native.kill(built.root) {
        Kill::NotCalled(e) => Err(e),
        Kill::Attempted(result) => {
            if let Err(e) = result {
                live.report(format!("window Kill faulted; native ownership is uncertain and the root will not be retried: {e}"));
            }
            // Even a failed native call may have marked it dead. The game's
            // sweep may free it before the next safe frame, so relinquish
            // the pointer rather than trying to prove it readable again.
            Ok(())
        }
    }
}

fn remove(native: &mut impl Native, live: &mut Live, gone: impl Fn(&Built) -> bool) -> Result<()> {
    let (old, kept) = std::mem::take(&mut live.built).into_iter().partition(gone);
    live.built = kept;
    live.closing.extend(old);
    retry_closing(native, live)
}

fn retry_closing(native: &mut impl Native, live: &mut Live) -> Result<()> {
    let mut result = Ok(());
    for mut built in std::mem::take(&mut live.closing) {
        if let Err(e) = tear_down(native, live, &mut built) {
            live.closing.push(built);
            result = result.and(Err(e));
        }
    }
    result
}

fn bind_one(native: &mut impl Native, built: &mut Built, name: String, object: usize, look: Look, listens: bool, row: Option<(String, u32)>) -> Result<()> {
    let element = if listens { native.listener(object, look)? } else { BoundElement::new(object, look) };
    let tooltip_object = match (look, GuiListBox::from_addr(object)) {
        (Look::List, Some(list)) => list.element_addr(),
        _ => object,
    };
    built.elements.push(Bound { name, tooltip_object, element, row });
    // Link may fail after native code has retained the callback: ownership
    // is already in Built, so rollback will always retire it.
    if listens {
        native.link(&mut built.elements.last_mut().expect("just inserted").element)?;
    }
    Ok(())
}

fn bind(native: &mut impl Native, built: &mut Built, root: GuiWindow, widgets: &[Placed], row: Option<(String, u32)>) -> Result<()> {
    for (index, placed) in widgets.iter().enumerate() {
        let name = gui::element(placed, index);
        let object = native.find(root, Some(&placed.kind), &name)?;
        bind_one(
            native,
            built,
            placed.name.clone().unwrap_or(name),
            object,
            live::look(&placed.kind),
            matches!(placed.kind, Kind::Button { .. }),
            row.clone(),
        )?;
    }
    Ok(())
}

fn failed_build(native: &mut impl Native, live: &mut Live, mut built: Built, error: String) -> String {
    if let Err(e) = tear_down(native, live, &mut built) {
        live.report(format!("failed window cleanup: {e}"));
        live.closing.push(built);
    }
    error
}

fn build_window(native: &mut impl Native, live: &mut Live, key: Key, want: &WantWindow, screen: (i32, i32)) -> Result<Built> {
    let layout = &want.layout;
    let root = native.create(&want.type_name)?;
    let at = want.wanted.dragged.unwrap_or_else(|| live::place(layout, screen));
    let mut built = Built {
        key,
        root,
        placed: at,
        moveable: layout.moveable,
        popup_origin: None,
        shields: [Shield::Empty; 2],
        elements: Vec::new(),
        rows: BTreeMap::new(),
    };
    let result = (|| {
        if layout.panel {
            native.close_panels()?;
        }
        native.position(root, at)?;
        if layout.close {
            let close = native.find(root, None, gui::CLOSE)?;
            bind_one(native, &mut built, gui::CLOSE.into(), close, Look::Plain, true, None)?;
        }
        if !layout.moveable {
            native.keep_still(root)?;
        }
        bind(native, &mut built, root, &layout.widgets, None)?;
        native.show(root, true)
    })();
    match result {
        Ok(()) => Ok(built),
        Err(e) => Err(failed_build(native, live, built, e)),
    }
}

fn apply_window(native: &mut impl Native, live: &mut Live, built: &mut Built, want: &WantWindow) -> Result<()> {
    let close_offset = usize::from(want.layout.close);
    for (index, placed) in want.layout.widgets.iter().enumerate() {
        let fallback;
        let name = match placed.name.as_deref() {
            Some(name) => name,
            None => {
                fallback = gui::element(placed, index);
                &fallback
            }
        };
        let expected = index + close_offset;
        let at = match built.elements.get(expected) {
            Some(b) if b.name == name && b.row.is_none() => expected,
            _ => match built.elements.iter().position(|b| b.name == name && b.row.is_none()) {
                Some(pos) => pos,
                None => continue,
            },
        };
        if let Kind::List { row, .. } = &placed.kind {
            let empty: &[Vec<(String, Property)>] = &[];
            let rows = want.wanted.rows.get(name).map(Vec::as_slice).unwrap_or(empty);
            if built.rows.get(name).map(Vec::as_slice) != Some(rows) {
                fill_rows(native, live, built, name, want, rows)?;
            } else {
                // Retry flags in place. Each cached row has one binding per
                // game widget, in layout order, including unnamed flags.
                let bound = built.elements.iter_mut().filter_map(|b| {
                    let (list, number) = b.row.as_ref()?;
                    (list == name).then_some((&mut b.element, *number))
                });
                for ((element, number), placed) in bound.zip(row.widgets.iter().cycle()) {
                    if element.has_deferred_country() {
                        native.apply(element, &row_cell(want, placed, &rows[number as usize - 1]))?;
                    }
                }
            }
        }
        let mut wanted = eu4_harmony_lua::windows::placed_defaults(placed, &*want.words);
        if let Some(set) = want.wanted.set.get(name) {
            wanted.extend(set.iter().map(|(key, value)| (*key, value.clone())));
        }
        native.apply(&mut built.elements[at].element, &Shown::of(&wanted))?;
    }
    Ok(())
}

fn row_cell(want: &WantWindow, placed: &Placed, cells: &[(String, Property)]) -> Shown {
    let mut wanted = eu4_harmony_lua::windows::placed_defaults(placed, &*want.words);
    for (_, property) in cells.iter().filter(|(name, _)| Some(name) == placed.name.as_ref()) {
        wanted.insert(property.name(), property.clone());
    }
    Shown::of(&wanted)
}

fn fill_rows(native: &mut impl Native, live: &mut Live, built: &mut Built, list: &str, want: &WantWindow, rows: &[Vec<(String, Property)>]) -> Result<()> {
    let Some(Placed { kind: Kind::List { row, .. }, .. }) = want.layout.widget(list) else { return Ok(()) };
    let Some(list_index) = built.elements.iter().position(|b| b.name == list && b.row.is_none()) else { return Ok(()) };
    let list_box = GuiListBox::from_addr(built.elements[list_index].element.object).ok_or("null list box")?;
    // Invalidate the cache before any partial replacement. Retrying the
    // earlier rows must rebuild them after a failed update, too.
    built.rows.remove(list);
    let (mut old, kept) = std::mem::take(&mut built.elements).into_iter().partition(|b: &Bound| b.row.as_ref().is_some_and(|(l, _)| l == list));
    built.elements = kept;
    unbind(native, &mut old)?;
    native.clear_rows(list_box)?;
    let row_type = gui::row_type(&want.type_name, list);
    let result = (|| {
        for (n, cells) in rows.iter().enumerate() {
            let row_window = native.row(list_box, &row_type)?;
            let first = built.elements.len();
            bind(native, built, row_window, &row.widgets, Some((list.to_string(), n as u32 + 1)))?;
            for (i, placed) in row.widgets.iter().enumerate() {
                native.apply(&mut built.elements[first + i].element, &row_cell(want, placed, cells))?;
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        let (mut partial, kept) = std::mem::take(&mut built.elements).into_iter().partition(|b: &Bound| b.row.as_ref().is_some_and(|(l, _)| l == list));
        built.elements = kept;
        if let Err(e) = unbind(native, &mut partial) {
            live.report(format!("failed list subscriptions: {e}"));
        }
        if let Err(e) = native.clear_rows(list_box) {
            live.report(format!("failed list cleanup: {e}"));
        }
        return Err(error);
    }
    built.rows.insert(list.to_string(), rows.to_vec());
    Ok(())
}

fn bind_shields(native: &mut impl Native, live: &mut Live, built: &mut Built, want: &WantPopup) {
    let number = want.number;
    for (side, element) in gui::SHIELDS.into_iter().enumerate() {
        if !want.origin.is_current() {
            built.shields.fill(Shield::Empty);
            break;
        }
        if built.shields[side] != Shield::Pending {
            continue;
        }
        let named = want.popup.shields[side].as_deref();
        let first = built.elements.len();
        // A new native button needs the original displayed tag, even if
        // the default country in view has changed since the first binding.
        let resolution = match live.popup_shields.get(&number).map(|shields| shields[side]) {
            Some(Shield::Displayed(tag)) => Ok(ShieldResolution::Resolved(tag)),
            Some(Shield::Empty) => Ok(ShieldResolution::NoActor),
            Some(Shield::Pending) | None => native.resolve_shield(named),
        };
        let result = resolution.and_then(|resolution| {
            if let ShieldResolution::Resolved(tag) = resolution {
                let shield = native.find(built.root, None, element)?;
                native.country(shield, tag)?;
                bind_one(native, built, element.into(), shield, Look::Plain, true, None)?;
            }
            Ok(resolution)
        });
        built.shields[side] = match result {
            Ok(ShieldResolution::Deferred) => Shield::Pending,
            Ok(ShieldResolution::NoActor) => Shield::Empty,
            Ok(ShieldResolution::Resolved(tag)) => Shield::Displayed(tag),
            Err(error) => {
                // A failed link may have left the game holding the callback.
                // Retire only this side and never retry a native failure.
                if let Err(e) = unbind(native, &mut built.elements.split_off(first)) {
                    live.report(format!("failed pop-up shield subscription cleanup: {e}"));
                }
                live.report(format!("pop-up {number}'s shield {}: {error}", named.unwrap_or("player")));
                Shield::Empty
            }
        };
    }
    live.popup_shields.insert(number, built.shields);
}

fn build_popup(native: &mut impl Native, live: &mut Live, want: &WantPopup, name: &str, (sw, sh): (i32, i32), shown: i32) -> Result<Built> {
    let popup = &want.popup;
    let root = native.create(name)?;
    let at = ((sw - gui::POPUP_WIDTH) / 2 + live::CASCADE * shown, (sh - gui::popup_height(popup)) / 2 + live::CASCADE * shown);
    let mut built = Built {
        key: Key::Popup(want.number),
        root,
        placed: at,
        moveable: true,
        popup_origin: Some(want.origin),
        shields: [Shield::Pending; 2],
        elements: Vec::new(),
        rows: BTreeMap::new(),
    };
    let result = (|| {
        native.position(root, at)?;
        native.popup_text(root, &popup.text)?;
        bind_shields(native, live, &mut built, want);
        for (name, _) in gui::shown(popup) {
            let object = native.find(root, None, &name)?;
            bind_one(native, &mut built, name, object, Look::Plain, true, None)?;
        }
        native.show(root, true)
    })();
    match result {
        Ok(()) => Ok(built),
        Err(e) => Err(failed_build(native, live, built, e)),
    }
}

pub(super) fn killed(m: &Memory, live: &mut Live, root: GuiWindow) -> Result<()> {
    native_killed(&mut Game { m, manager: None }, live, root)
}
pub(super) fn native_killed(native: &mut impl Native, live: &mut Live, root: GuiWindow) -> Result<()> {
    let mut result = Ok(());
    for closing in [false, true] {
        let built = if closing { &mut live.closing } else { &mut live.built };
        if let Some(at) = built.iter().position(|b| b.root == root) {
            let mut built = built.remove(at);
            live.applied = None;
            result = result.and(unbind(native, &mut built.elements));
        }
    }
    result
}

pub(super) fn world_reset(m: &Memory, live: &mut Live) -> Result<()> {
    native_world_reset(&mut Game { m, manager: None }, live)
}

fn native_world_reset(native: &mut impl Native, live: &mut Live) -> Result<()> {
    // Native buttons retain unchecked indices into the old country table.
    let result = remove(native, live, |_| true);
    live.popup_shields.clear();
    live.applied = None;
    live.world_origin = None;
    result
}

pub(super) fn session_ended(m: &Memory, live: &mut Live) -> Result<()> {
    end_session(&mut Game { m, manager: None }, live)
}
pub(super) fn end_session(native: &mut impl Native, live: &mut Live) -> Result<()> {
    let result = native_world_reset(native, live);
    // A new session may use the same names and pop-up numbers. Old native
    // definitions and failed builds must not stand in for the new ones.
    live.read = None;
    live.popups_read.clear();
    live.failed.clear();
    live.reported.clear();
    result
}

#[cfg(test)]
#[path = "lifecycle_tests.rs"]
mod tests;
