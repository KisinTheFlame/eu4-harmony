//! The OS main thread handles local input
//! without a normal world lease. The native queue stays in place.
pub use super::actions::{Action, ApplyOutcome, BoundAction, Refusal, Status, Ticket};
use super::meshes::picking;
pub use super::minimap::camera::{minimap_pressed, press_minimap, MINIMAP_INPUT};
use super::{staged, GUI_HOVERED, GUI_MANAGER, HOOKS};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Camera, InGameIdler};

/// A long simulation turn can retain thousands of native motion nodes.
/// Validate and inspect the same extent for GUI, wheel and keyboard input.
pub const MAX_EVENTS: usize = 65_536;

pub const TRACE_BUTTONS: bool = cfg!(feature = "dev");

pub use eu4_harmony_core_panels::input_lifetime;

/// 0x831137 and 0x109e75f. Only an active desktop camera will take
/// wheel events and then zero their delta under a blocking hover.
pub fn camera_accepts_input(m: &Memory, idler: usize) -> Result<bool> {
    let camera = m.ptr(idler + InGameIdler::CAMERA)?;
    Ok(desktop_camera(m, idler)? && camera != 0 && m.u8(camera + Camera::LOCKED)? == 0)
}

pub(super) fn desktop_camera(m: &Memory, idler: usize) -> Result<bool> {
    let selection = m.ptr(idler + InGameIdler::SELECTION)?;
    let other = m.ptr(idler + super::IDLER_HOLDS_CAMERA_2)?;
    Ok((selection == 0 || m.u8(selection + InGameIdler::SELECTION_ACTIVE)? == 0)
        && (other == 0 || m.u8(other + 0xc8)? == 0)
        && m.u8(m.at(super::OTHER_CAMERA))? == 0
        && m.u8(m.ptr(m.at(super::APP))? + super::APP_FOCUS)? != 0)
}

/// The ordinary manager clears +0x130 before qualifying this frame's
/// hits. A display turn does not run its hover callbacks. Only lend the
/// camera the freshly checked owner for the duration of its wheel read.
pub(super) fn with_wheel_hover<R>(m: &Memory, idler: usize, update: impl FnOnce() -> R) -> Result<R> {
    let sequence = staged::current_sequence(idler).ok_or("camera frame no longer active")?;
    let owner = (HOOKS.get().ok_or("missing GUI hooks")?.hit_list_top_owner)(m)?.unwrap_or(0);
    with_hover(m, owner, update, || staged::resource_frame_current(sequence))
}

fn with_hover<R>(m: &Memory, owner: usize, update: impl FnOnce() -> R, valid: impl FnOnce() -> bool) -> Result<R> {
    let manager = m.ptr(m.at(GUI_MANAGER))?;
    let saved = m.ptr(manager + GUI_HOVERED)?;
    if saved == owner {
        return Ok(update());
    }
    m.write(manager + GUI_HOVERED, &owner.to_le_bytes())?;
    let result = update();
    if valid() && m.ptr(m.at(GUI_MANAGER))? == manager && m.ptr(manager + GUI_HOVERED)? == owner {
        m.write(manager + GUI_HOVERED, &saved.to_le_bytes())?;
    }
    Ok(result)
}

/// The part of the queue the interface did not consume.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Remaining {
    #[default]
    Empty,
    /// Only motion remains. The GUI can still track a captured drag.
    Motion,
    /// Keep the existing camera checks, including GUI wheel interception.
    Camera,
    /// Preserve the whole suffix for the next native input pass.
    World,
}

/// A checked drag owns the delta even when it reached a limit.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Drag {
    #[default]
    None,
    Clamped,
    Window,
    Scrollbar,
}

impl Drag {
    pub fn moved(self) -> bool {
        matches!(self, Self::Window | Self::Scrollbar)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// A checked button press, release or shortcut, including a held press.
    pub button: bool,
    /// Wheel events removed, including ones accepted at a list's end.
    pub wheel: u32,
    /// At least one accepted wheel event moved the list or text.
    pub scrolled: bool,
    pub drag: Drag,
    /// The native dispatcher already established this exact hover and
    /// the current publication served its content. Independent of redraw.
    pub hover_served: bool,
    pub pointer: bool,
    pub caret: bool,
    /// New visible content, including delayed text.
    pub tooltip: bool,
    /// Retire any pending tooltip change before the next presentation.
    pub tooltip_hidden: bool,
    /// Position or opacity changed without selecting a new tooltip.
    pub tooltip_motion: bool,
    pub remaining: Remaining,
}

impl Progress {
    pub fn changed(self) -> bool {
        self.button || self.wheel != 0 || self.drag.moved() || self.pointer || self.caret || self.tooltip || self.tooltip_hidden || self.tooltip_motion
    }

    #[cfg(feature = "dev")]
    pub(super) fn sample(self) -> eu4_harmony_core_native::probes::Interaction {
        eu4_harmony_core_native::probes::Interaction {
            wheel: self.wheel,
            scrolled: self.scrolled || self.drag == Drag::Scrollbar,
            dragged: self.drag == Drag::Window,
            pointer: self.pointer,
            caret: self.caret,
            tooltip: self.tooltip,
            tooltip_hidden: self.tooltip_hidden,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn camera_uses_this_wheel_hit_without_restoring_a_retired_hover() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let manager = Object::new(GUI_HOVERED + 8).u64(GUI_HOVERED, 17);
        image.u64(GUI_MANAGER, manager.at() as u64);
        let read = || m.ptr(manager.at() + GUI_HOVERED).unwrap();
        assert_eq!(with_hover(m, 0, read, || true).unwrap(), 0);
        assert_eq!(read(), 17);
        with_hover(m, 0, || manager.set(GUI_HOVERED, &3usize.to_le_bytes()), || true).unwrap();
        assert_eq!(read(), 3);
        with_hover(m, 0, || {}, || false).unwrap();
        assert_eq!(read(), 0);
    }

    #[cfg(feature = "dev")]
    #[test]
    fn dragging_a_thumb_reports_scroll_without_a_wheel_or_window_move() {
        let turn = Progress { drag: Drag::Scrollbar, ..Default::default() };
        assert!(turn.changed());
        let changes = turn.sample();
        assert_eq!(changes.wheel, 0);
        assert!(changes.scrolled);
        assert!(!changes.dragged);
    }

    #[cfg(feature = "dev")]
    #[test]
    fn moving_or_fading_a_tooltip_refreshes_geometry_without_counting_a_content_change() {
        let turn = Progress { tooltip_motion: true, ..Default::default() };
        assert!(turn.changed());
        assert!(!turn.sample().tooltip);
        let turn = Progress { tooltip: true, ..Default::default() };
        assert!(turn.changed());
        assert!(turn.sample().tooltip);
        let turn = Progress { tooltip_hidden: true, ..Default::default() };
        assert!(turn.changed());
        assert!(turn.sample().tooltip_hidden);
        assert!(!turn.sample().tooltip);
    }
}

// The GUI owns the selection. Native objects never outlive a simulation read.
use super::panels::{self, MapUnitId, MapUnitKind, OrderedCommand, ProvinceId, Publication, PublicationRoot, PublishedMapUnit, UnitMove};
use super::publication::SelectionTarget;
use crate::input::GameCursor;
use eu4_harmony_core_native::{
    hooked_memory,
    mid_hook::Replace,
    objects::{campaign::classes, Application, Province, Unit},
    points::Point,
    replace_hook,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

#[derive(Clone, Default, PartialEq, Eq)]
struct Selection {
    units: Vec<MapUnitId>,
    province: Option<ProvinceId>,
}
struct RightPress {
    origin: GameCursor,
    units: Vec<MapUnitId>,
}
#[derive(Default)]
struct MapInput {
    root: Option<PublicationRoot>,
    selected: Selection,
    synced: Selection,
    groups: [Vec<MapUnitId>; 10],
    last_group: Option<usize>,
    left: Option<GameCursor>,
    right: Option<RightPress>,
}
thread_local! {
    static MAP_INPUT: RefCell<MapInput> = RefCell::default();
    static CHANGING_SELECTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub(super) fn reset_map() {
    MAP_INPUT.take();
}

#[derive(Clone, Copy, Default)]
pub struct MapModifiers {
    pub shift: bool,
    pub ctrl: bool,
}
fn owned(p: &Publication, u: &PublishedMapUnit) -> bool {
    Some(u.owner) == p.player().actor_country && u.selectable && (!u.embarked || u.next_path_province.is_some())
}
// Closing conflicting panels may clear the map before the new panel
// restores its province. Send only the final choice of the outer operation.
fn change_selection<T>(change: impl FnOnce() -> T) -> T {
    struct Finish;
    impl Drop for Finish {
        fn drop(&mut self) {
            CHANGING_SELECTION.set(false);
            MAP_INPUT.with_borrow_mut(MapInput::sync);
        }
    }
    let _finish = (!CHANGING_SELECTION.replace(true)).then(|| Finish);
    change()
}

impl MapInput {
    fn sync(&mut self) {
        let Some(root) = self.root else { return };
        if self.selected == self.synced || CHANGING_SELECTION.get() || !panels::on_gui_thread() || !panels::uses_ordered_inputs() {
            return;
        }
        let input = panels::InputPayload::SyncMapSelection { units: self.selected.units.clone().into_boxed_slice(), province: self.selected.province };
        if panels::submit_input(root, input).is_ok() {
            self.synced.clone_from(&self.selected);
        }
    }

    fn selection_changed(&mut self) {
        self.last_group = None;
        self.left = None;
        self.right = None;
        panels::scene_changed();
    }

    fn context(&mut self, root: PublicationRoot) {
        if self.root.is_some_and(|old| !old.same_context(&root)) {
            *self = Self::default();
        }
        self.root = Some(root);
    }
    fn reconcile(&mut self, p: &Publication) {
        if self.root == Some(p.root()) {
            return;
        }
        self.context(p.root());
        if self.selected.units.is_empty() {
            return;
        }
        let retained = |u: &PublishedMapUnit| owned(p, u) || ((u.embarked || u.sort_key.regiment_count == 0) && Some(u.owner) == p.player().actor_country);
        let before = self.selected.units.len();
        if p.map_units_complete() {
            let live: HashSet<_> = p.map_units().iter().filter(|u| retained(u)).map(|u| u.id).collect();
            self.selected.units.retain(|id| live.contains(id));
        } else {
            // An omitted unit may still be selectable. Only remove known losses.
            let lost: HashSet<_> = p.map_units().iter().filter(|u| !retained(u)).map(|u| u.id).collect();
            self.selected.units.retain(|id| !lost.contains(id));
        }
        if before != self.selected.units.len() {
            self.selection_changed();
            self.sync();
        }
    }
    fn group(&mut self, units: &[&PublishedMapUnit], index: usize, bind: bool) -> Option<ProvinceId> {
        if bind {
            self.groups[index].clone_from(&self.selected.units);
            self.last_group = None;
            return None;
        }
        let live: HashMap<_, _> = units.iter().map(|u| (u.id, u.province)).collect();
        self.groups[index].retain(|id| live.contains_key(id));
        self.selected.units.clone_from(&self.groups[index]);
        self.selected.province = None;
        panels::scene_changed();
        let repeat = self.last_group.replace(index) == Some(index);
        if repeat {
            self.selected.units.first().and_then(|id| live.get(id).copied())
        } else {
            None
        }
    }
    fn select(&mut self, units: &[&PublishedMapUnit], hits: &HashSet<MapUnitId>, province: Option<ProvinceId>, drag: bool, mods: MapModifiers) {
        self.selection_changed();
        let selected = &mut self.selected;
        let current = selected.units.first().copied();
        let kind = if mods.ctrl {
            Some(MapUnitKind::Navy)
        } else if mods.shift {
            current.map(|u| u.kind)
        } else {
            None
        };
        if mods.ctrl && current.is_some_and(|u| u.kind != MapUnitKind::Navy) {
            selected.units.clear();
        }
        let mut found: Vec<_> = units.iter().filter(|u| hits.contains(&u.id) && kind.is_none_or(|k| k == u.id.kind)).collect();
        if drag {
            let kind = kind.unwrap_or_else(|| if found.iter().any(|u| u.id.kind == MapUnitKind::Army) { MapUnitKind::Army } else { MapUnitKind::Navy });
            found.retain(|u| u.id.kind == kind);
            if mods.shift {
                let existing: HashSet<_> = selected.units.iter().copied().collect();
                found.retain(|u| !existing.contains(&u.id));
                found.extend(units.iter().filter(|u| existing.contains(&u.id) && u.id.kind == kind));
            }
            found.sort_by_key(|u| std::cmp::Reverse(u.sort_key));
            selected.units = found.iter().map(|u| u.id).collect();
            selected.province = None;
            return;
        }
        let mut hit = found.first().map(|u| u.id);
        if !mods.shift && found.len() > 1 {
            if let Some(i) = found.iter().position(|u| Some(u.id) == current) {
                hit = Some(found[(i + 1) % found.len()].id);
            }
        }
        if mods.ctrl && hit.is_none() {
            hit = units.iter().find(|u| Some(u.province) == province && u.id.kind == MapUnitKind::Navy && !selected.units.contains(&u.id)).map(|u| u.id);
        }
        if !mods.shift {
            selected.units.clear();
        }
        if let Some(id) = hit {
            selected.province = None;
            if let Some(i) = selected.units.iter().position(|&u| u == id) {
                selected.units.remove(i);
            } else {
                selected.units.push(id);
            }
        } else if selected.units.is_empty() {
            selected.province = province;
        }
    }
}

fn marquee_end(m: &Memory, selection: usize, pos: GameCursor) -> Result<()> {
    let [x, y] = pos.xy();
    m.write(selection + 0x1c, &x.to_le_bytes())?;
    m.write(selection + 0x20, &y.to_le_bytes())
}

/// Keep the native marquee in display coordinates without retaining a
/// pointer to its controller or an event across display turns.
pub fn map_motion(m: &Memory, idler: usize) -> Result<()> {
    if !panels::uses_ordered_inputs() {
        return Ok(());
    }
    let Some(root) = panels::with_active_lease(|lease| lease.root()) else { return Ok(()) };
    let (cancel, held) = MAP_INPUT.with_borrow_mut(|s| {
        let active = s.left.is_some();
        if s.root.is_some_and(|old| !old.same_context(&root)) {
            s.context(root);
        }
        (active && s.left.is_none(), s.left.is_some())
    });
    if cancel || held {
        let selection = m.ptr(idler + InGameIdler::SELECTION)?;
        if selection != 0 {
            if cancel {
                m.write(selection + InGameIdler::SELECTION_ACTIVE, &[0])?;
            } else if let Some(cursor) = crate::input::game_cursor(m) {
                marquee_end(m, selection, cursor)?;
            }
        }
    }
    Ok(())
}

pub fn hover_province(m: &Memory, idler: usize, pos: Option<GameCursor>) -> Result<()> {
    let app = m.ptr(idler + InGameIdler::APPLICATION)?;
    if app == 0 {
        return Ok(());
    }
    let map = m.ptr(app + 0x360)?;
    if map == 0 {
        return Ok(());
    }
    let id = pos.map(|p| picking::province(m, idler, p)).transpose()?.flatten().map_or(-1, |id| id.get() as i32);
    m.write(map + 0x2c, &id.to_le_bytes())
}

pub fn center_capital(m: &Memory, idler: usize) -> Result<()> {
    if let Some(id) = panels::with_active_lease(|l| {
        let p = l.publication();
        p.countries().find_by_tag(p.player().actor_country?)?.capital
    })
    .flatten()
    {
        picking::home(m, idler, id)?;
    }
    Ok(())
}

pub fn wheel_blocked(m: &Memory) -> bool {
    super::gui_blocks_wheel(m) || super::gui_blocks_wheel_at_live_cursor(m)
}

pub fn map_held(button: u32) -> bool {
    panels::with_active_lease(|lease| {
        MAP_INPUT.with_borrow(|state| {
            state.root.is_some_and(|root| root.same_context(&lease.root()))
                && match button {
                    1 => state.left.is_some(),
                    2 => state.right.is_some(),
                    _ => false,
                }
        })
    })
    .unwrap_or(false)
}

pub fn map_group(m: &Memory, idler: usize, index: usize, bind: bool) -> Result<bool> {
    if index >= 10 || !panels::uses_ordered_inputs() {
        return Ok(false);
    }
    panels::with_active_lease(|lease| {
        let p = lease.publication();
        let live: Vec<_> = p.map_units().iter().filter(|u| owned(p, u)).collect();
        let center = MAP_INPUT.with_borrow_mut(|state| {
            state.reconcile(p);
            let center = state.group(&live, index, bind);
            state.sync();
            center
        });
        if let Some(id) = center {
            picking::center(m, idler, id)?;
        }
        Ok(true)
    })
    .unwrap_or(Ok(false))
}

fn movement(
    units: &[PublishedMapUnit],
    ids: &[MapUnitId],
    actor: eu4_harmony_core_world::Tag,
    destination: ProvinceId,
    mods: MapModifiers,
    mut landing: impl FnMut(ProvinceId, ProvinceId) -> Result<bool>,
) -> Result<Vec<OrderedCommand>> {
    let Some(first) = ids.first() else { return Ok(vec![]) };
    let live: HashMap<_, _> = units.iter().map(|u| (u.id, u)).collect();
    let mut commands = Vec::new();
    for id in ids {
        let Some(unit) = live.get(id).filter(|u| u.owner == actor && u.id.kind == first.kind) else { return Ok(vec![]) };
        if unit.sort_key.regiment_count == 0 {
            continue;
        }
        // The simulation tries docking first. Only a refused fleet move
        // lets the following cargo orders land the armies.
        commands.push(OrderedCommand::MoveUnits { actor, destination, order: UnitMove::Direct { unit: *id, shift: mods.shift, force_transport: mods.ctrl } });
        if id.kind == MapUnitKind::Navy && (!unit.aboard_complete || !unit.aboard.is_empty()) && landing(unit.province, destination)? {
            if !unit.aboard_complete {
                return Ok(vec![]);
            }
            commands.extend(unit.unload_orders(destination, mods.shift));
        }
    }
    Ok(commands)
}

fn drag_distance(a: GameCursor, b: GameCursor) -> bool {
    let [x, y] = a.xy();
    let [u, v] = b.xy();
    x.abs_diff(u).saturating_add(y.abs_diff(v)) >= 30
}

pub fn cancel_map_press() {
    MAP_INPUT.with_borrow_mut(|s| s.left = None);
}

pub fn cancel_map_marquee(m: &Memory, idler: usize) -> Result<()> {
    cancel_map_press();
    if idler != 0 {
        let selection = m.ptr(idler + InGameIdler::SELECTION)?;
        if selection != 0 {
            m.write(selection + InGameIdler::SELECTION_ACTIVE, &[0])?;
        }
    }
    Ok(())
}

fn right_click_actor(p: &Publication) -> Option<eu4_harmony_core_world::Tag> {
    p.player().actor_country.filter(|&tag| p.root().viewer.is_observing() || tag == p.player().session_sender)
}

fn observer_country_pick(p: &Publication, picked: Option<ProvinceId>) -> Option<panels::InputPayload> {
    let province = picked.and_then(|id| p.provinces().get(id))?;
    match province.owner {
        Some(country) => Some(panels::InputPayload::SetCountryInView { country }),
        None if p.root().viewer.acting_country().is_some() => Some(panels::InputPayload::ClearCountryInView),
        None => None,
    }
}

#[derive(Clone, Copy)]
struct MapMouseInput {
    pos: GameCursor,
    button: u32,
    press: bool,
    mods: MapModifiers,
}

pub fn map_mouse(m: &Memory, idler: usize, pos: GameCursor, button: u32, press: bool, mods: MapModifiers) -> Result<bool> {
    map_mouse_with(m, idler, MapMouseInput { pos, button, press, mods }, staged::picking_models, picking::province)
}

fn map_mouse_with(
    m: &Memory,
    idler: usize,
    input: MapMouseInput,
    press_models: impl FnOnce(usize, PublicationRoot) -> Option<std::sync::Arc<picking::Models>>,
    pick_province: impl Fn(&Memory, usize, GameCursor) -> Result<Option<ProvinceId>>,
) -> Result<bool> {
    let MapMouseInput { pos, button, press, mods } = input;
    if !panels::uses_ordered_inputs() || !matches!(button, 1 | 2) {
        return Ok(false);
    }
    panels::with_active_lease(|lease| {
        let p = lease.publication();
        let selection = m.ptr(idler + InGameIdler::SELECTION)?;
        if selection == 0 {
            return Ok(false);
        }
        MAP_INPUT.with_borrow_mut(|state| state.reconcile(p));
        if button == 2 {
            let (ids, pressed) = MAP_INPUT.with_borrow_mut(|s| {
                s.last_group = None;
                (s.selected.units.clone(), s.right.take())
            });
            let actor = right_click_actor(p);
            if press {
                if !ids.is_empty() && actor.is_none() {
                    return Ok(false);
                }
                MAP_INPUT.with_borrow_mut(|s| s.right = Some(RightPress { origin: pos, units: ids }));
                return Ok(true);
            }
            let Some(pressed) = pressed.filter(|held| held.units == ids) else { return Ok(true) };
            if ids.is_empty() {
                if !drag_distance(pressed.origin, pos) {
                    let province = pick_province(m, idler, pos)?.and_then(|id| p.provinces().get(id));
                    if let Some(owner) = province
                        .filter(|v| v.visibility != super::publication::ProvinceVisibility::TerraIncognita)
                        .and_then(|v| v.owner)
                        .filter(|tag| tag.normal())
                    {
                        panels::open_diplomacy(m, idler, owner)?;
                    }
                }
                return Ok(true);
            }
            let Some(actor) = actor else { return Ok(false) };
            if let Some(destination) = pick_province(m, idler, pos)? {
                let commands = movement(p.map_units(), &ids, actor, destination, mods, |a, b| picking::landing(m, a, b))?;
                if !commands.is_empty() {
                    if let Err(reason) = panels::map_prompts::submit(p.root(), commands) {
                        eu4_harmony_core_base::log_once!("drawing: movement batch refused: {reason:?}");
                    }
                }
            }
            return Ok(true);
        }
        // Paused frames can have no staged scene. Leave both edges and
        // the native marquee untouched when native picking owns the press.
        if press {
            if press_models(idler, p.root()).is_none() {
                return Ok(false);
            }
            marquee_end(m, selection, pos)?;
            let [x, y] = pos.xy();
            m.write(selection + 0x10, &(x as f32).to_le_bytes())?;
            m.write(selection + 0x14, &(y as f32).to_le_bytes())?;
            m.write(selection + InGameIdler::SELECTION_ACTIVE, &[1])?;
            MAP_INPUT.with_borrow_mut(|s| s.left = Some(pos));
            return Ok(true);
        }
        let Some(start) = MAP_INPUT.with_borrow(|s| s.left) else { return Ok(false) };
        marquee_end(m, selection, pos)?;
        let drag = drag_distance(start, pos);
        let hits = picking::hits(m, idler, start, pos, drag, p)?;
        m.write(selection + InGameIdler::SELECTION_ACTIVE, &[0])?;
        cancel_map_press();
        let armed_observer_pick =
            p.root().viewer.is_observing() && m.ptr(idler) == Ok(m.at(classes::MAP_MANAGER)) && m.u8(idler + panels::builders::OBSERVER_SELECT_COUNTRY)? != 0;
        if (mods.ctrl || armed_observer_pick) && p.root().viewer.is_observing() && !drag {
            if armed_observer_pick {
                m.write(idler + panels::builders::OBSERVER_SELECT_COUNTRY, &[0])?;
            }
            if let Some(payload) = observer_country_pick(p, pick_province(m, idler, pos)?) {
                panels::submit_input(p.root(), payload)?;
            }
            panels::close_map_panels(m, idler)?;
            return Ok(true);
        }
        // A newer publication can invalidate the models mid-gesture. Terrain
        // can still resolve a click, but cannot disprove a unit selection.
        let hits = match hits {
            Some(hits) => hits,
            None if !drag && MAP_INPUT.with_borrow(|s| s.selected.units.is_empty()) => HashSet::new(),
            None => return Ok(true),
        };
        let province = if drag { None } else { picking::province(m, idler, pos)? };
        if let Some(id) = province.filter(|_| hits.is_empty()) {
            if panels::pick_province(m, idler, lease, id)? {
                return Ok(true);
            }
        }
        change_selection(|| finish_left_release(m, idler, p, &hits, province, drag, mods))?;
        Ok(true)
    })
    .unwrap_or(Ok(false))
}

fn finish_left_release(
    m: &Memory,
    idler: usize,
    p: &Publication,
    hits: &HashSet<MapUnitId>,
    province: Option<ProvinceId>,
    drag: bool,
    mods: MapModifiers,
) -> Result<()> {
    let live: Vec<_> = p.map_units().iter().filter(|u| owned(p, u)).collect();
    let (empty, province, added) = MAP_INPUT.with_borrow_mut(|s| {
        let before: HashSet<_> = s.selected.units.iter().copied().collect();
        s.select(&live, hits, province, drag, mods);
        let added = s.selected.units.iter().find(|id| !before.contains(id)).map(|id| id.kind);
        (s.selected.units.is_empty(), s.selected.province, added)
    });
    if let Some(kind) = added {
        let name = match kind {
            MapUnitKind::Army => b"army_click",
            MapUnitKind::Navy => b"navy_click",
        };
        let _ = panels::play_named_sound_once(m, name);
    }
    if !empty {
        return Ok(());
    }
    let Some(id) = province else {
        panels::close_province_panels(m, idler)?;
        panels::close_map_panels(m, idler)?;
        return Ok(());
    };
    let Some(summary) = p.provinces().get(id).filter(|p| p.visibility != super::publication::ProvinceVisibility::TerraIncognita) else {
        MAP_INPUT.with_borrow_mut(|s| s.selected.province = None);
        return panels::close_conflicting_panels(m, idler);
    };
    use panels::provinces::{SHOW_SIEGE, SIEGE_VIEW};
    if let Some(siege) = summary.displayable_siege {
        if m.u8(idler + SHOW_SIEGE)? != 0 {
            panels::close_conflicting_panels_keeping(m, idler, Some(panels::KeptMapPanel::Siege))?;
            select_map_province(p.root(), id);
            let view = m.ptr(idler + SIEGE_VIEW)?;
            if view != 0 {
                crate::drawing::publication::open_siege(m, view, siege)?;
            }
            return Ok(());
        }
    }
    if summary.state_flags.contains(super::publication::ProvinceStateFlags::NON_SELECTABLE) {
        MAP_INPUT.with_borrow_mut(|s| s.selected.province = None);
        return panels::close_conflicting_panels(m, idler);
    }
    if super::displayed_map_mode(m, idler)? != 0x25 {
        panels::provinces::select_province_on_gui(m, idler, p, id)?;
    }
    Ok(())
}

pub fn clear_map(m: &Memory, idler: usize, root: PublicationRoot) -> Result<bool> {
    let selection = m.ptr(idler + InGameIdler::SELECTION)?;
    let active = MAP_INPUT.with_borrow_mut(|s| {
        s.context(root);
        let active = s.left.take().is_some() || !s.selected.units.is_empty() || s.selected.province.is_some();
        if active {
            s.selected = Selection::default();
            s.selection_changed();
        }
        s.sync();
        active
    });
    if active && selection != 0 {
        m.write(selection + InGameIdler::SELECTION_ACTIVE, &[0])?;
    }
    Ok(active)
}

pub(in crate::drawing) use eu4_harmony_core_panels::UnitSelection;

pub(super) fn cycle_units(m: &Memory, idler: usize, source: MapUnitId, target: MapUnitId) -> Result<()> {
    let province =
        panels::with_active_lease(|lease| lease.publication().map_units().iter().find(|u| u.id == target && u.sort_key.regiment_count > 0).map(|u| u.province))
            .flatten();
    if let Some(province) = province {
        if replace_map_units(source, &[target]) {
            picking::center(m, idler, province)?;
        }
    }
    Ok(())
}

/// Check every new member against the same publication before changing selection.
pub(super) fn replace_map_units(source: MapUnitId, ids: &[MapUnitId]) -> bool {
    panels::with_active_lease(|lease| {
        MAP_INPUT.with_borrow_mut(|state| {
            let p = lease.publication();
            state.reconcile(p);
            if !state.selected.units.contains(&source)
                || ids.is_empty()
                || ids.iter().any(|id| !p.map_units().iter().any(|u| u.id == *id && Some(u.owner) == p.player().actor_country))
            {
                return false;
            }
            state.selected.units = ids.to_vec();
            state.selection_changed();
            state.sync();
            true
        })
    })
    .unwrap_or(false)
}

/// A card can narrow the current selection, never restore an old one.
pub(super) fn edit_map_units(change: UnitSelection) -> bool {
    panels::with_active_lease(|lease| {
        MAP_INPUT.with_borrow_mut(|state| {
            state.reconcile(lease.publication());
            if !change.apply(&mut state.selected.units) {
                return false;
            }
            state.selection_changed();
            state.sync();
            true
        })
    })
    .unwrap_or(false)
}

pub(super) fn gui_selected_units(p: &Publication) -> Vec<MapUnitId> {
    MAP_INPUT.with_borrow_mut(|state| {
        state.reconcile(p);
        state.selected.units.clone()
    })
}

#[cfg(test)]
pub(super) fn selected_units() -> Vec<MapUnitId> {
    let Some(root) = panels::ordered_root() else { return Vec::new() };
    MAP_INPUT.with_borrow(|state| if state.root.is_some_and(|old| old.same_context(&root)) { state.selected.units.clone() } else { Vec::new() })
}

pub(super) fn selected_province() -> Option<ProvinceId> {
    let root = panels::ordered_root()?;
    MAP_INPUT.with_borrow(|state| state.selected.province.filter(|_| state.root.is_some_and(|old| old.same_context(&root))))
}

pub(super) fn select_map_unit(root: PublicationRoot, unit: MapUnitId) {
    select_map_units(root, &[unit]);
}

pub(super) fn select_map_units(root: PublicationRoot, units: &[MapUnitId]) {
    MAP_INPUT.with_borrow_mut(|state| {
        state.context(root);
        state.selected = Selection { province: None, units: units.to_vec() };
        state.selection_changed();
        state.sync();
    });
}

/// Replace the GUI selection with a province from the current pass.
pub fn select_map_province(root: PublicationRoot, province: ProvinceId) {
    MAP_INPUT.with_borrow_mut(|state| {
        state.context(root);
        state.selected = Selection { province: Some(province), units: Vec::new() };
        state.selection_changed();
        state.sync();
    });
}

pub(super) use eu4_harmony_core_panels::layout::PROVINCE_SELECTABLE;

pub(super) const SELECTION_LIST: usize = 0x28;
pub(super) const SELECTION_COUNT: usize = 0x38;

fn map_controller(m: &Memory, list: usize) -> Option<InGameIdler> {
    let app = Application::current(m).ok()??;
    let idler = InGameIdler::from_addr(app.current_idler(m).ok()?)?;
    if m.ptr(idler.addr()).ok()? != m.at(classes::MAP_MANAGER) {
        return None;
    }
    let controller = idler.selection(m).ok()?;
    (controller != 0 && list == controller + SELECTION_LIST).then_some(idler)
}

pub(super) fn selection_target(m: &Memory, item: usize) -> Option<SelectionTarget> {
    let selectable = Unit::from_addr(item)?;
    if m.ptr(item).ok()? == m.at(classes::PROVINCE_SELECTABLE) {
        let province = Province::from_addr(item.checked_sub(PROVINCE_SELECTABLE)?)?;
        if m.ptr(province.addr()).ok()? != m.at(classes::PROVINCE) {
            return None;
        }
        return ProvinceId::new(u32::try_from(province.id(m).ok()?).ok()?).map(SelectionTarget::Province);
    }
    eu4_harmony_core_world::commands::movement::identity(m, selectable).ok()?.map(SelectionTarget::Unit)
}

pub(super) fn apply_selection(m: &Memory, idler: usize, p: &Publication, target: SelectionTarget) -> Result<()> {
    change_selection(|| {
        match target {
            SelectionTarget::Cleared => {
                clear_map(m, idler, p.root())?;
            }
            SelectionTarget::Province(id) => {
                select_map_province(p.root(), id);
                panels::provinces::select_province_on_gui(m, idler, p, id)?;
            }
            SelectionTarget::Unit(id) => {
                if p.map_units().iter().any(|u| u.id == id && owned(p, u)) {
                    MAP_INPUT.with_borrow_mut(|state| {
                        state.reconcile(p);
                        if !state.selected.units.contains(&id) {
                            state.selected.province = None;
                            state.selected.units.push(id);
                            state.selection_changed();
                        }
                    });
                }
            }
            SelectionTarget::Country(_) => return Ok(()),
        }
        // The simulation already applied this writeback. Echoing intermediate
        // selections would replay a clear and every addition in the next batch.
        MAP_INPUT.with_borrow_mut(|state| {
            if state.root.is_some_and(|root| root.same_context(&p.root())) {
                state.synced.clone_from(&state.selected);
            }
        });
        Ok(())
    })
}

replace_hook! {
    ADD(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        let m = hooked_memory();
        if map_controller(&m, ctx.rcx).is_none() {
            return Replace::Original;
        }
        if super::on_sim() || super::on_sim_work() {
            if let Some(target) = selection_target(&m, ctx.rdx) {
                super::sim_loop::queue_selection(target);
            }
        } else if !panels::on_gui_thread() {
            return Replace::Original;
        }
        Replace::Return
    }
}

fn clear_selection(m: &Memory, list: usize) -> Replace {
    if !panels::uses_ordered_inputs() {
        return Replace::Original;
    }
    let Some(idler) = map_controller(m, list) else { return Replace::Original };
    if super::on_sim() || super::on_sim_work() {
        super::sim_loop::queue_selection(SelectionTarget::Cleared);
        return Replace::Return;
    }
    if panels::on_gui_thread() {
        if let Some(root) = panels::ordered_root() {
            let _ = clear_map(m, idler.addr(), root);
        }
        return Replace::Return;
    }
    Replace::Original
}

replace_hook! {
    CLEAR(ctx) => { clear_selection(&hooked_memory(), ctx.rcx) }
}

pub(super) fn map_points() -> Vec<Point> {
    vec![
        Point::keep(0xad093f, "c6 42 08 01", "selectable enters the selection").uses(&[Unit::SELECTED]),
        Point::keep(0xad0b80, "c6 47 08 00", "selectable leaves the selection").uses(&[Unit::SELECTED]),
        Point::keep(0x83061f,"80 7b 18 00 75 32 48 8b 05 4c f8 b0 01 48 8b 88 00 1e 00 00 48 8b 01 ff 90 58 02 00 00 48 8b 05 35 f8 b0 01 48 8d 53 10 48 8b 88 00 1e 00 00 48 8b 01 ff 90 30 02 00 00","province selectable subobject").uses(&[eu4_harmony_core_native::objects::Province::SELECTED, PROVINCE_SELECTABLE]),
        Point::replace_hook(0xad0af0, "40 53 48 83 ec 20 8b 41 10 48 8b d9 85 c0 7e 06", "clear map selection", &CLEAR).uses(&[SELECTION_COUNT - SELECTION_LIST]),
        Point::replace_hook(0xad0930, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "publish selection changes", &ADD),
        Point::keep(0x116cbe0, "48 89 5c 24 08 57 48 83 ec 20 4c 8b 81 58 01 00 00", "refresh selection windows"),
        Point::keep(0x81808a, "48 8b 99 80 1b 00 00 48 8b f9 48 8d 4b 28 e8 53 8a 2b 00 48 8b cb e8 3b 4b 95 00", "selection list and refresh")
            .uses(&[InGameIdler::SELECTION, SELECTION_LIST]),
        Point::keep(0x816f68, "48 8b 86 80 1b 00 00 83 78 38 00 7e 11 48 8b ce e8 03 11 00 00", "escape checks native selection count").uses(&[SELECTION_COUNT]),
        Point::keep(0x1170245, "c6 41 18 01", "drag active").uses(&[InGameIdler::SELECTION_ACTIVE]),
        Point::keep(0x117026c, "48 89 41 10", "floating point drag origin").uses(&[0x10]),
        Point::keep(0x117028a, "48 89 43 1c", "integer drag endpoint").uses(&[0x1c]),
        Point::keep(0x116d7b9, "8d 41 d0 3c 09 0f 87 e2 05 00 00 44 0f be f1 41 83 ee 30", "ten digit groups"),
        Point::keep(0x80fe39, "8b 50 7c", "camera target on province geometry").uses(&[0x7c]),
        Point::keep(0x116d6c0, "4c 89 4c 24 20 4c 89 44 24 18", "selection event walk"),
        Point::keep(0x1170230, "48 89 5c 24 18 57 48 83 ec 20", "begin drag"),
        Point::keep(0x1170370, "48 89 5c 24 10 48 89 74 24 18", "finish drag"),
        Point::keep(0x11706c0, "48 89 5c 24 08 48 89 6c 24 10", "select a single object"),
        Point::keep(0x116f950, "48 8b c4 48 89 58 08 44 88 48 20", "select a rectangle"),
        Point::keep(0x10a46c0, "48 8b c4 44 88 48 20 4c 89 40 18", "cycle through selectables"),
        Point::keep(0x10a4e20, "48 8b c4 48 89 58 08 48 89 70 18", "intersect unit bounds"),
        Point::keep(0x10ae6b0, "48 8b c4 48 89 58 10 48 89 78 18", "test a unit model"),
        Point::keep(0x10a3dd0, "40 53 48 83 ec 30 48 8b 05 9b c0 29 01", "map click to province"),
        Point::keep(0x10a3e50, "40 55 41 54 41 55 41 56 41 57", "terrain intersection"),
        Point::keep(0x1170b00, "48 89 5c 24 08 57 48 83 ec 20 83 79 38 00", "selection action gate"),
        Point::keep(0xa17980, "48 8b 81 68 04 00 00 48 c1 e8 38", "fleet in clicked province"),
    ]
}

#[cfg(test)]
mod map_tests {
    use super::*;
    use crate::drawing::publication::{PublicationBuilder, PublishedMapUnits, ViewerSerial};
    use eu4_harmony_core_world::Tag;
    const OWNER: Tag = Tag(0x0100_0001_0041_5246);
    fn unit(kind: MapUnitKind, id: u64, count: u32, strength: i32) -> PublishedMapUnit {
        PublishedMapUnit {
            id: MapUnitId { kind, id },
            owner: OWNER,
            province: ProvinceId::new(7).unwrap(),
            next_path_province: None,
            in_combat: false,
            displayable_battle: None,
            displayable_siege: None,
            stack_slot: 0,
            world_pos: [0; 3],
            sort_key: panels::UnitSortKey { regiment_count: count, strength_milli: strength },
            selectable: true,
            embarked: false,
            retreating: false,
            locked: false,
            transport_capacity: 0,
            aboard: Box::default(),
            aboard_complete: true,
        }
    }
    #[test]
    fn simulation_identifies_units_and_provinces_without_changing_selection_bytes() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let image = Image::new();
        let m = image.memory();
        let object = Object::new(0x50).u64(0, m.at(classes::ARMY) as u64).u64(Unit::ID, 33).u8(Unit::SELECTED, 1);
        assert_eq!(selection_target(m, object.at()), Some(SelectionTarget::Unit(MapUnitId { kind: MapUnitKind::Army, id: 33 })));
        assert_eq!(m.u8(object.at() + Unit::SELECTED), Ok(1));
        let province =
            Object::new(0x28).u64(0, m.at(classes::PROVINCE) as u64).u64(PROVINCE_SELECTABLE, m.at(classes::PROVINCE_SELECTABLE) as u64).i32(Province::ID, 7);
        assert_eq!(selection_target(m, province.at() + PROVINCE_SELECTABLE), ProvinceId::new(7).map(SelectionTarget::Province));
        province.set(0, &0usize.to_le_bytes());
        assert_eq!(selection_target(m, province.at() + PROVINCE_SELECTABLE), None);
    }

    fn press_with_models(m: &Memory, idler: usize) -> bool {
        map_mouse_with(
            m,
            idler,
            MapMouseInput { pos: GameCursor::from_raw([4, 6]), button: 1, press: true, mods: MapModifiers::default() },
            |_, _| Some(Default::default()),
            |_, _, _| Ok(None),
        )
        .unwrap()
    }

    #[test]
    fn map_press_survives_a_pass_but_not_escape_or_a_viewer_change() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        use panels::{GuiPassGuard, Revision, SessionId, Viewer};
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let selection = Object::new(0x180);
        let idler = Object::new(0x2000).u64(InGameIdler::SELECTION, selection.at() as u64);
        let bus = panels::world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(OWNER)).unwrap();
        let root = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let press = || press_with_models(m, idler.at());
        {
            let _pass = GuiPassGuard::enter(m, None);
            assert!(press());
        }
        {
            let _pass = GuiPassGuard::enter(m, None);
            assert!(map_held(1));
            assert_eq!(m.i32(selection.at() + 0x20).unwrap(), 6);
            assert!(clear_map(m, idler.at(), root).unwrap());
            assert!(!map_held(1));
            assert!(!clear_map(m, idler.at(), root).unwrap());
            assert!(press());
        }
        bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0047_4e45))).unwrap();
        bus.publish_initial(Revision::new(2), |_| Ok(())).unwrap();
        let _pass = GuiPassGuard::enter(m, None);
        map_motion(m, idler.at()).unwrap();
        assert!(!map_held(1));
        assert_eq!(m.u8(selection.at() + InGameIdler::SELECTION_ACTIVE).unwrap(), 0);
    }

    fn with_selected_army(test: impl FnOnce(&Memory, usize, MapUnitId)) {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let idler = Object::new(0x2000).points_to(InGameIdler::SELECTION, Object::new(0x180));
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(OWNER)).unwrap();
        let army = unit(MapUnitKind::Army, 1, 10, 500);
        let id = army.id;
        let root = bus
            .publish_initial(panels::Revision::new(1), |p| {
                p.set_player(panels::PublishedPlayerState {
                    session_sender: OWNER,
                    actor_country: Some(OWNER),
                    map_units: PublishedMapUnits { entries: Box::new([army, unit(MapUnitKind::Army, 2, 5, 100)]), complete: true },
                    ..Default::default()
                })
                .unwrap();
                Ok(())
            })
            .unwrap();
        let _pass = panels::GuiPassGuard::enter(m, None);
        MAP_INPUT.with_borrow_mut(|s| {
            s.context(root);
            s.selected.units = vec![id];
        });
        test(m, idler.at(), id);
        MAP_INPUT.take();
    }

    #[test]
    fn reorganization_retains_an_empty_army_without_picking_or_moving_it() {
        use eu4_harmony_core_native::test_image::Image;
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(OWNER)).unwrap();
        let army = unit(MapUnitKind::Army, 1, 2, 500);
        let created = PublishedMapUnit { selectable: false, ..unit(MapUnitKind::Army, 2, 0, 0) };
        let (source, empty) = (army.id, created.id);
        let publish = |revision| {
            bus.publish_initial(panels::Revision::new(revision), |builder| {
                builder
                    .set_player(panels::PublishedPlayerState {
                        session_sender: OWNER,
                        actor_country: Some(OWNER),
                        map_units: PublishedMapUnits { entries: Box::new([army.clone(), created.clone()]), complete: true },
                        ..Default::default()
                    })
                    .unwrap();
                Ok(())
            })
            .unwrap()
        };
        let root = publish(1);
        {
            let _pass = panels::GuiPassGuard::enter(m, None);
            select_map_unit(root, source);
            cycle_units(m, 0, source, empty).unwrap();
            assert_eq!(selected_units(), [source]);
            assert!(replace_map_units(source, &[source, empty]));
        }
        let next = publish(2);
        let _pass = panels::GuiPassGuard::enter(m, None);
        panels::with_active_lease(|lease| {
            let p = lease.publication();
            assert_eq!(p.root(), next);
            let selected = gui_selected_units(p);
            assert_eq!(selected, [source, empty]);
            let destination = ProvinceId::new(9).unwrap();
            let moves = movement(p.map_units(), &selected, OWNER, destination, MapModifiers::default(), |_, _| Ok(false)).unwrap();
            assert_eq!(
                moves,
                [OrderedCommand::MoveUnits { actor: OWNER, destination, order: UnitMove::Direct { unit: source, shift: false, force_transport: false } }]
            );
            // A second hit in the same stack would cycle from the source to the empty army.
            finish_left_release(m, 0, p, &HashSet::from([source, empty]), None, false, MapModifiers::default()).unwrap();
            assert_eq!(selected_units(), [source]);
        })
        .unwrap();
        reset_map();
    }

    #[test]
    fn siege_selection_replaces_the_province_in_the_displayed_attackers_order() {
        with_selected_army(|_, _, first| {
            let second = MapUnitId { kind: MapUnitKind::Army, id: 2 };
            let root = panels::ordered_root().unwrap();
            select_map_province(root, ProvinceId::new(183).unwrap());
            select_map_units(root, &[second, first]);
            assert_eq!(selected_province(), None);
            assert_eq!(selected_units(), [second, first]);
            select_map_units(root, &[first]);
            assert_eq!(selected_units(), [first]);
        });
    }

    #[test]
    fn selection_writebacks_append_once_and_replace_either_kind() {
        with_selected_army(|m, idler, id| {
            panels::with_active_lease(|lease| {
                let p = lease.publication();
                let add = |target| apply_selection(m, idler, p, target).unwrap();
                let other = MapUnitId { kind: MapUnitKind::Army, id: 2 };
                add(SelectionTarget::Unit(other));
                add(SelectionTarget::Unit(other));
                assert_eq!(selected_units(), [id, other]);
                let province = ProvinceId::new(183).unwrap();
                add(SelectionTarget::Province(province));
                assert_eq!(selected_province(), Some(province));
                assert!(gui_selected_units(p).is_empty());
                add(SelectionTarget::Unit(id));
                assert_eq!(selected_province(), None);
                assert_eq!(gui_selected_units(p), [id]);
                add(SelectionTarget::Cleared);
                assert_eq!(panels::world_executor().metrics().pending_ordered_inputs, 0);
                assert!(selected_units().is_empty());
                assert_eq!(selected_province(), None);
            })
            .unwrap();
        });
    }

    #[test]
    fn the_gui_applies_queued_selection_in_order_when_the_idler_arrives() {
        use crate::drawing::publication::{
            InputPayload, OrderedInput, OrderedInputReport, PauseInput, Revision, SessionId, SimulationCompletion, SimulationWork, SimulationWriteback,
            TicketOutcome, Viewer, WritebackKind,
        };
        use eu4_harmony_core_native::test_image::{Image, Object};
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let selection = Object::new(0x180);
        let idler = Object::new(0x8000).u64(0, m.at(classes::MAP_MANAGER) as u64).u64(InGameIdler::SELECTION, selection.at() as u64);
        let app = Object::new(Application::CURRENT_IDLER + 8).u64(Application::CURRENT_IDLER, idler.at() as u64);
        image.u64(crate::drawing::APP, app.at() as u64);
        let bus = panels::world_executor();
        let ctx = bus.install_world(true, SessionId::FIRST, Viewer::Player(OWNER)).unwrap();
        let root = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
        let ticket = bus.submit(OrderedInput::new(bus.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(mut batch) = dispatch.work else { panic!() };
        let army = unit(MapUnitKind::Army, 7, 10, 500);
        let id = army.id;
        crate::drawing::sim_loop::populate_build(batch.build.as_mut().unwrap(), |p| {
            p.set_player(panels::PublishedPlayerState {
                session_sender: OWNER,
                actor_country: Some(OWNER),
                map_units: PublishedMapUnits { entries: Box::new([army]), complete: true },
                ..Default::default()
            })?;
            Ok(())
        })
        .unwrap();
        let province = ProvinceId::new(183).unwrap();
        let writebacks = [SelectionTarget::Province(province), SelectionTarget::Cleared, SelectionTarget::Unit(id)]
            .map(|target| SimulationWriteback { root: Some(root), kind: WritebackKind::SelectionChanged { target } });
        bus.complete_simulation(
            dispatch.token,
            SimulationCompletion {
                build: batch.build,
                writebacks: writebacks.into(),
                input_reports: vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }],
                ..Default::default()
            },
        );
        drop(panels::GuiPassGuard::enter(m, None));
        assert!(selected_units().is_empty());
        let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
        assert_eq!(selected_units(), [id]);
        assert_eq!(selected_province(), None);
        let list = selection.at() + SELECTION_LIST;
        assert_eq!(clear_selection(m, list + 8), Replace::Original);
        assert_eq!(selected_units(), [id]);
        assert_eq!(clear_selection(m, list), Replace::Return);
        assert!(selected_units().is_empty());
        select_map_province(root, province);
        selection.set(SELECTION_COUNT, &1i32.to_le_bytes());
        assert_eq!(clear_selection(m, list), Replace::Return);
        assert_eq!(m.i32(selection.at() + SELECTION_COUNT), Ok(1));
        assert_eq!(selected_province(), None);
    }

    #[test]
    fn an_empty_right_drag_never_picks_a_diplomacy_target() {
        with_selected_army(|m, idler, _| {
            let click = |pos, press| map_mouse(m, idler, GameCursor::from_raw(pos), 2, press, MapModifiers::default()).unwrap();
            MAP_INPUT.with_borrow_mut(|s| s.selected.units.clear());
            assert!(click([4, 6], true));
            assert!(map_held(2));
            assert!(click([34, 6], false));
            assert!(!map_held(2));
            assert!(click([4, 6], false));
        });
    }

    #[test]
    fn unit_card_changes_replace_the_next_move_and_cancel_the_previous_press() {
        with_selected_army(|m, idler, a| {
            let b = MapUnitId { kind: MapUnitKind::Army, id: 2 };
            let press = || map_mouse(m, idler, GameCursor::from_raw([4, 6]), 2, true, MapModifiers::default()).unwrap();
            for (change, retained) in [(UnitSelection::Remove(b), a), (UnitSelection::Select(b), b)] {
                MAP_INPUT.with_borrow_mut(|s| {
                    s.selected.units = vec![a, b];
                });
                assert!(press());
                assert!(!edit_map_units(UnitSelection::Remove(MapUnitId { kind: MapUnitKind::Navy, id: b.id })));
                assert!(map_held(2));
                assert!(edit_map_units(change));
                assert!(!map_held(2));
                assert!(map_mouse(m, idler, GameCursor::from_raw([4, 6]), 2, false, MapModifiers::default()).unwrap());
                assert!(press());
                MAP_INPUT.with_borrow(|s| {
                    assert_eq!(s.right.as_ref().unwrap().units, [retained]);
                });
            }
            let province = ProvinceId::new(9).unwrap();
            select_map_province(panels::ordered_root().unwrap(), province);
            MAP_INPUT.with_borrow(|s| {
                assert!(s.right.is_none() && s.selected.units.is_empty());
                assert_eq!(s.selected.province, Some(province));
            });
        });
    }

    #[test]
    fn missing_models_leave_both_edges_and_the_marquee_to_native_picking() {
        with_selected_army(|m, idler, id| {
            let bus = panels::world_executor();
            let selection = m.ptr(idler + InGameIdler::SELECTION).unwrap();
            let mouse = |press| map_mouse(m, idler, GameCursor::from_raw([4, 6]), 1, press, MapModifiers::default()).unwrap();
            assert!(!bus.main_owns());
            assert!(!mouse(true));
            assert!(!map_held(1));
            let _access = bus.acquire_normal();
            assert!(!mouse(true));
            assert!(!map_held(1));
            assert_eq!(m.u64(selection + 0x10), Ok(0));
            assert_eq!(m.u8(selection + InGameIdler::SELECTION_ACTIVE), Ok(0));
            assert_eq!(m.i32(selection + 0x1c), Ok(0));
            m.write(selection + InGameIdler::SELECTION_ACTIVE, &[1]).unwrap();
            assert!(!mouse(false));
            assert_eq!(m.u8(selection + InGameIdler::SELECTION_ACTIVE), Ok(1));
            assert_eq!(m.i32(selection + 0x20), Ok(0));
            MAP_INPUT.with_borrow(|s| assert_eq!(s.selected.units, [id]));
        });
    }

    #[test]
    fn missing_picking_models_end_the_gesture_and_preserve_the_selected_army() {
        with_selected_army(|m, idler, id| {
            let bus = panels::world_executor();
            let active = m.ptr(idler + InGameIdler::SELECTION).unwrap() + InGameIdler::SELECTION_ACTIVE;
            let release = || map_mouse(m, idler, GameCursor::from_raw([4, 6]), 1, false, MapModifiers::default()).unwrap();
            assert!(press_with_models(m, idler));
            assert!(!bus.main_owns());
            assert!(release());
            assert!(!map_held(1));
            assert_eq!(m.u8(active), Ok(0));
            MAP_INPUT.with_borrow(|s| assert_eq!(s.selected.units, [id]));
        });
    }

    #[test]
    fn captured_click_without_models_can_still_select_a_province() {
        use crate::drawing::publication::{ContentKey, ProvinceStateFlags, ProvinceSummary, ProvinceVisibility};
        use eu4_harmony_core_native::objects::GuiWindow;
        use panels::provinces::{OPEN_SIEGE, SHOW_SIEGE, SIEGE_VIEW};
        extern "C" fn open(view: usize, target: usize) -> usize {
            let _ = (Memory { base: 0 }).write(view + 0x40, &target.to_ne_bytes());
            0
        }
        extern "C" fn hide(window: usize, _: usize) -> usize {
            let _ = (Memory { base: 0 }).write(window + GuiWindow::OPEN, &[0]);
            0
        }
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        use eu4_harmony_core_native::{
            objects::{camera::functions::VIEW_RAY, campaign::globals::MAP, gui::globals::SCALE, Map},
            test_image::{Image, Object},
        };
        extern "C" fn ray(_: usize, _: usize, dir: *mut [f32; 3], eye: *mut [f32; 3]) {
            unsafe {
                dir.write([0., -1., 0.]);
                eye.write([0., 20., 0.]);
            }
        }
        extern "C" fn line(_: usize, _: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
            0
        }
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let window = Object::new(0x800).points_to(0, Object::new(0x400).u64(GuiWindow::SLIDE_HIDE_ROOT, hide as *const () as u64));
        let colony = Object::new(0x570);
        let province = Object::new(0x960).u64(0xa0, window.at() as u64).u64(0x2f0, colony.at() as u64);
        let siege = Object::new(0x50);
        let idler = Object::new(0x8000)
            .points_to(InGameIdler::SELECTION, Object::new(0x180))
            .points_to(InGameIdler::CAMERA, Object::new(0x800))
            .points_to(0x1220, Object::new(0x20).u64(0x10, province.at() as u64))
            .u64(SIEGE_VIEW, siege.at() as u64);
        image.function(OPEN_SIEGE.rva(), open as *const ());
        let graphics = Object::new(0x490).u64(0x488, 100 | (100 << 32));
        let map = Object::new(0x200).i32(Map::GRID_WIDTH, 1).i32(Map::GRID_HEIGHT, 1).points_to(Map::GRID_IDS, Object::new(4).i32(0, 183));
        image.u64(SCALE, graphics.at() as u64).u64(MAP, map.at() as u64).function(VIEW_RAY.rva(), ray as *const ()).function(0x1570230, line as *const ());
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(OWNER)).unwrap();
        bus.publish_initial(panels::Revision::new(1), |_| Ok(())).unwrap();
        {
            let _pass = panels::GuiPassGuard::enter(m, None);
            assert!(press_with_models(m, idler.at()));
        }
        let publish = |revision, visibility, flags| {
            bus.publish_initial(panels::Revision::new(revision), |builder| {
                builder.fill_provinces([ProvinceSummary {
                    id: ProvinceId::new(183).unwrap(),
                    owner: None,
                    controller: None,
                    base_tax_milli: 0,
                    base_production_milli: 0,
                    base_manpower_milli: 0,
                    culture: ContentKey::default(),
                    state_flags: ProvinceStateFlags::from_bits(flags),
                    visibility,
                    displayable_siege: crate::drawing::publication::SiegeIdentity::from_native(77),
                }])?;
                builder.bind_provinces(0x10000, 184);
                Ok(())
            })
            .unwrap();
        };
        publish(2, ProvinceVisibility::Visible, 0);
        let pass = panels::GuiPassGuard::enter(m, None);
        let release = |x| map_mouse(m, idler.at(), GameCursor::from_raw([x, 6]), 1, false, MapModifiers::default()).unwrap();
        assert!(!bus.main_owns());
        assert!(release(4));
        assert!(!map_held(1));
        MAP_INPUT.with_borrow(|s| assert_eq!(s.selected.province, ProvinceId::new(183)));
        assert!(press_with_models(m, idler.at()));
        assert!(release(60));
        MAP_INPUT.with_borrow(|s| assert_eq!(s.selected.province, ProvinceId::new(183)));
        let reference = 0x10000 + 183 * Province::SIZE;
        assert_eq!(m.ptr(province.at() + 0x958), Ok(reference));
        assert_eq!(m.ptr(colony.at() + 0x560), Ok(reference));
        assert_eq!(m.ptr(siege.at() + 0x40), Ok(0));
        idler.set(SHOW_SIEGE, &[1]);
        assert!(press_with_models(m, idler.at()));
        assert!(release(4));
        assert_eq!(m.ptr(siege.at() + 0x40), Ok(77));
        assert_eq!(selected_province(), ProvinceId::new(183));
        assert_eq!(bus.metrics().pending_ordered_inputs, 1);
        drop(pass);
        publish(3, ProvinceVisibility::TerraIncognita, 0);
        let pass = panels::GuiPassGuard::enter(m, None);
        window.set(GuiWindow::OPEN, &[1]);
        assert!(press_with_models(m, idler.at()));
        assert!(release(4));
        assert_eq!(selected_province(), None);
        assert_eq!(m.u8(window.at() + GuiWindow::OPEN), Ok(0));
        assert_eq!(bus.metrics().pending_ordered_inputs, 2);
        drop(pass);
        idler.set(SHOW_SIEGE, &[0]);
        publish(4, ProvinceVisibility::Visible, ProvinceStateFlags::NON_SELECTABLE);
        let _pass = panels::GuiPassGuard::enter(m, None);
        window.set(GuiWindow::OPEN, &[1]);
        assert!(press_with_models(m, idler.at()));
        assert!(release(4));
        assert_eq!(selected_province(), None);
        assert_eq!(m.u8(window.at() + GuiWindow::OPEN), Ok(0));
        MAP_INPUT.take();
    }

    #[test]
    fn left_release_plays_one_sound_only_for_a_new_army_or_fleet() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        thread_local! {
            static PLAYED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
            static VANILLA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        extern "C" fn lookup(_: usize, name: usize, _: usize) -> usize {
            match unsafe { std::ffi::CStr::from_ptr(name as *const std::ffi::c_char) }.to_bytes() {
                b"army_click" => 1,
                b"navy_click" if !VANILLA.get() => 2,
                b"boat_click" => 3,
                _ => 0,
            }
        }
        extern "C" fn inactive(_: usize) -> usize {
            0
        }
        extern "C" fn play(_: usize, sound: usize, _: usize, _: f32, _: f32) {
            PLAYED.with_borrow_mut(|v| v.push(sound));
        }
        let _lock = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let app = Object::new(0x360).points_to(0x348, Object::new(8).u64(0, 1));
        image
            .u64(crate::drawing::APP, app.at() as u64)
            .function(crate::drawing::audio::LOOK_UP_SOUND.rva(), lookup as *const ())
            .function(crate::drawing::audio::ACTIVE_VOICE.rva(), inactive as *const ())
            .function(crate::drawing::audio::PLAY_SOUND, play as *const ());
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(OWNER)).unwrap();
        let units = [unit(MapUnitKind::Army, 1, 1, 50), unit(MapUnitKind::Navy, 2, 1, 50)];
        let [army, fleet] = units.each_ref().map(|u| u.id);
        bus.publish_initial(panels::Revision::new(1), |builder| {
            builder
                .set_player(panels::PublishedPlayerState {
                    session_sender: OWNER,
                    actor_country: Some(OWNER),
                    map_units: PublishedMapUnits { entries: Box::new(units), complete: true },
                    ..Default::default()
                })
                .unwrap();
            Ok(())
        })
        .unwrap();
        let _pass = panels::GuiPassGuard::enter(image.memory(), None);
        panels::with_active_lease(|lease| {
            let p = lease.publication();
            MAP_INPUT.with_borrow_mut(|s| s.reconcile(p));
            for id in [army, army, fleet, fleet] {
                change_selection(|| finish_left_release(image.memory(), 0, p, &HashSet::from([id]), None, false, MapModifiers::default())).unwrap();
            }
        })
        .unwrap();
        assert_eq!(PLAYED.take(), [1, 2]);
        VANILLA.set(true);
        assert!(panels::play_named_sound_once(image.memory(), b"navy_click").unwrap());
        assert_eq!(PLAYED.take(), [3]);
        assert_eq!(bus.metrics().pending_ordered_inputs, 2);
        reset_map();
    }

    #[test]
    fn orphan_right_release_is_consumed_without_a_move() {
        with_selected_army(|m, idler, id| {
            let bus = panels::world_executor();
            let root = panels::with_active_lease(|lease| lease.root()).unwrap();
            assert!(map_mouse(m, idler, GameCursor::from_raw([4, 6]), 2, true, MapModifiers::default()).unwrap());
            assert!(map_held(2));
            assert!(clear_map(m, idler, root).unwrap());
            MAP_INPUT.with_borrow_mut(|s| s.selected.units.push(id));
            assert!(map_mouse(m, idler, GameCursor::from_raw([4, 6]), 2, false, MapModifiers::default()).unwrap());
            assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        });
    }

    #[test]
    fn map_threshold_cycle_and_fleet_fallback() {
        use MapUnitKind::*;
        let cursor = GameCursor::from_raw;
        assert!(!drag_distance(cursor([25, 5]), cursor([1, 0])));
        assert!(drag_distance(cursor([25, 5]), cursor([0, 0])));
        let units = [unit(Army, 1, 1, 50), unit(Army, 2, 1, 70), unit(Navy, 3, 2, 50)];
        let [a, b, f] = units.each_ref().map(|u| u.id);
        let units = units.each_ref();
        let hits = HashSet::from([a, b]);
        let province = Some(units[0].province);
        let mut state = MapInput::default();
        for id in [a, b, a] {
            state.select(&units, &hits, province, false, MapModifiers::default());
            assert_eq!(state.selected.units, [id]);
            assert_eq!(state.selected.province, None);
        }
        state.select(&units, &hits, province, false, MapModifiers { ctrl: true, shift: true });
        assert_eq!(state.selected.units, [f]);
        state.select(&units, &HashSet::from([f]), province, false, MapModifiers { ctrl: false, shift: true });
        assert!(state.selected.units.is_empty());
        state.select(&units, &HashSet::new(), province, false, MapModifiers::default());
        assert_eq!(state.selected.province, province);
    }

    #[test]
    fn map_drag_priority_and_group_recall_follow_live_identities() {
        use MapUnitKind::*;
        let units = [unit(Navy, 1, 5, 500), unit(Army, 2, 1, 100), unit(Army, 3, 1, 300), unit(Army, 4, 2, 80)];
        let [f, a, b, c] = units.each_ref().map(|u| u.id);
        let units = units.each_ref();
        let hits = HashSet::from([f, a, b, c]);
        let mut state = MapInput::default();
        state.select(&units, &hits, None, true, MapModifiers::default());
        assert_eq!(state.selected.units, [c, b, a]);
        for group in 0..10 {
            assert_eq!(state.group(&units, group, true), None);
        }
        state.select(&units, &hits, None, true, MapModifiers { ctrl: true, shift: false });
        assert_eq!(state.selected.units, [f]);
        state.select(&units, &hits, None, true, MapModifiers { ctrl: false, shift: true });
        assert_eq!(state.selected.units, [f]);
        for group in 0..10 {
            assert_eq!(state.group(&units[..3], group, false), None);
            assert_eq!(state.selected.units, [b, a]);
            assert_eq!(state.group(&units, group, false), Some(units[2].province));
        }
        state.select(&units, &HashSet::from([f]), None, true, MapModifiers::default());
        assert_eq!(state.selected.units, [f]);
    }

    #[test]
    fn a_truncated_list_preserves_missing_units_only_in_the_same_context() {
        let mut root = PublicationRoot {
            session: panels::SessionId::FIRST,
            incarnation: panels::WorldIncarnation::new(1),
            viewer: panels::Viewer::Player(OWNER),
            viewer_serial: ViewerSerial::new(1),
            revision: panels::Revision::new(1),
        };
        let mut state = MapInput::default();
        state.context(root);
        let omitted = unit(MapUnitKind::Army, 1, 1, 100).id;
        let mut invalid = unit(MapUnitKind::Army, 2, 1, 100);
        invalid.selectable = false;
        state.selected.units = vec![omitted, invalid.id];
        root.revision = root.revision.next();
        let mut p = super::super::publication::Publication::new_placeholder(root, panels::PublicationSeq::new(2));
        PublicationBuilder::wrap(&mut p)
            .set_player(panels::PublishedPlayerState {
                actor_country: Some(OWNER),
                map_units: PublishedMapUnits { entries: Box::new([invalid]), complete: false },
                ..Default::default()
            })
            .unwrap();
        state.reconcile(&p);
        assert_eq!(state.selected.units, [omitted]);
        root.revision = root.revision.next();
        state.reconcile(&super::super::publication::Publication::new_placeholder(root, panels::PublicationSeq::new(3)));
        assert!(state.selected.units.is_empty());
        state.context(PublicationRoot { session: root.session.next(), ..root });
        state.selected.units.push(omitted);
        state.reconcile(&p);
        assert!(state.selected.units.is_empty());
    }

    #[test]
    fn incomplete_cargo_refuses_the_entire_landing_but_allows_a_sea_move() {
        let first = unit(MapUnitKind::Navy, 1, 5, 500);
        let mut fleet = unit(MapUnitKind::Navy, 2, 5, 500);
        fleet.aboard_complete = false;
        let army = unit(MapUnitKind::Army, 3, 1, 100).id;
        let ids = [first.id, fleet.id];
        for cargo in [vec![], vec![army]] {
            fleet.aboard = cargo.into_boxed_slice();
            let units = [first.clone(), fleet.clone()];
            let build = |land| movement(&units, &ids, OWNER, ProvinceId::new(9).unwrap(), MapModifiers::default(), |_, _| Ok(land)).unwrap();
            assert!(build(true).is_empty());
            assert_eq!(build(false).len(), 2);
        }
    }

    #[test]
    fn map_movement_preserves_cargo_and_rejects_mixed_or_missing_units() {
        use MapUnitKind::*;
        let mut units = [unit(Navy, 1, 5, 500), unit(Army, 2, 1, 100), unit(Army, 3, 1, 300), unit(Navy, 4, 2, 80)];
        let [fleet, a, b, other] = units.each_ref().map(|u| u.id);
        units[0].aboard = Box::new([b, a]);
        let destination = ProvinceId::new(9).unwrap();
        let mods = MapModifiers { shift: true, ctrl: true };
        let build = |ids: &[MapUnitId]| movement(&units, ids, OWNER, destination, mods, |_, _| Ok(true)).unwrap();
        let mut orders =
            vec![OrderedCommand::MoveUnits { actor: OWNER, destination, order: UnitMove::Direct { unit: fleet, shift: true, force_transport: true } }];
        orders.extend(units[0].unload_orders(destination, true));
        orders.push(OrderedCommand::MoveUnits { actor: OWNER, destination, order: UnitMove::Direct { unit: other, shift: true, force_transport: true } });
        assert_eq!(build(&[fleet, other]), orders);
        assert!(build(&[fleet, a]).is_empty());
        assert!(build(&[fleet, MapUnitId { kind: Navy, id: 12 }]).is_empty());
    }

    #[test]
    fn observe_mode_allows_right_click_unit_movement_only_for_country_in_view() {
        use crate::drawing::world::SimulationWork;
        use eu4_harmony_core_native::test_image::{Image, Object};
        use panels::{GuiPassGuard, Revision, SessionId, Viewer};

        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let idler = Object::new(0x2000).points_to(InGameIdler::SELECTION, Object::new(0x180));
        let bus = panels::world_executor();
        let observe_sender = Tag(0);
        let in_view = Viewer::Observe { session_sender: observe_sender, country_in_view: Some(OWNER) };
        bus.install_world(true, SessionId::FIRST, in_view).unwrap();
        let army = unit(MapUnitKind::Army, 1, 10, 500);
        let army_id = army.id;
        let root = bus
            .publish_initial(Revision::new(1), |p| {
                p.set_player(panels::PublishedPlayerState {
                    session_sender: observe_sender,
                    actor_country: Some(OWNER),
                    map_units: PublishedMapUnits { entries: Box::new([army.clone()]), complete: true },
                    ..Default::default()
                })
                .unwrap();
                Ok(())
            })
            .unwrap();
        let pos = GameCursor::from_raw([12, 18]);
        let dest = ProvinceId::new(9).unwrap();
        {
            let _pass = GuiPassGuard::enter(m, None);
            MAP_INPUT.with_borrow_mut(|s| {
                s.context(root);
                s.selected.units = vec![army_id];
            });
            assert!(map_mouse_with(
                m,
                idler.at(),
                MapMouseInput { pos, button: 2, press: true, mods: MapModifiers::default() },
                |_, _| None,
                |_, _, _| Ok(Some(dest)),
            )
            .unwrap());
            assert!(map_mouse_with(
                m,
                idler.at(),
                MapMouseInput { pos, button: 2, press: false, mods: MapModifiers::default() },
                |_, _| None,
                |_, _, _| Ok(Some(dest)),
            )
            .unwrap());
        }
        let dispatch = bus.receive_simulation().expect("observer move order submitted");
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!("expected ordered inputs") };
        assert_eq!(batch.inputs.len(), 1);
        assert!(matches!(
            batch.inputs[0].payload,
            panels::InputPayload::Command {
                command: OrderedCommand::MoveUnits {
                    actor,
                    destination,
                    order: UnitMove::Direct { unit, shift: false, force_transport: false },
                },
                ..
            } if actor == OWNER && destination == dest && unit == army_id
        ));
        bus.complete_simulation(dispatch.token, Default::default());

        // With no country in view, right-click press with selected units is refused.
        let no_country = Viewer::Observe { session_sender: observe_sender, country_in_view: None };
        bus.switch_viewer(true, no_country).unwrap();
        let root2 = bus
            .publish_initial(Revision::new(2), |p| {
                p.set_player(panels::PublishedPlayerState {
                    session_sender: observe_sender,
                    actor_country: None,
                    map_units: PublishedMapUnits { entries: Box::new([army]), complete: true },
                    ..Default::default()
                })
                .unwrap();
                Ok(())
            })
            .unwrap();
        {
            let _pass = GuiPassGuard::enter(m, None);
            MAP_INPUT.with_borrow_mut(|s| {
                s.context(root2);
                s.selected.units = vec![army_id];
            });
            assert!(!map_mouse_with(
                m,
                idler.at(),
                MapMouseInput { pos, button: 2, press: true, mods: MapModifiers::default() },
                |_, _| None,
                |_, _, _| Ok(Some(dest)),
            )
            .unwrap());
        }
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        reset_map();
    }

    #[test]
    fn observer_country_pick_switches_on_owned_provinces_and_clears_on_unowned_or_sea() {
        use crate::drawing::publication::{ProvinceSummary, ProvinceVisibility};
        use panels::{Revision, SessionId, Viewer};

        let other = Tag(0x0100_0002_0047_4e45);
        let summary = |id: u32, owner: Option<Tag>, visibility: ProvinceVisibility| ProvinceSummary {
            id: ProvinceId::new(id).unwrap(),
            owner,
            controller: owner,
            visibility,
            base_tax_milli: 0,
            base_production_milli: 0,
            base_manpower_milli: 0,
            culture: Default::default(),
            state_flags: Default::default(),
            displayable_siege: None,
        };
        let build_pub = |viewer: Viewer| {
            let root = PublicationRoot {
                session: SessionId::FIRST,
                incarnation: panels::WorldIncarnation::new(1),
                viewer,
                viewer_serial: ViewerSerial::new(1),
                revision: Revision::new(1),
            };
            let mut p = super::super::publication::Publication::new_placeholder(root, panels::PublicationSeq::new(1));
            PublicationBuilder::wrap(&mut p)
                .fill_provinces([summary(1, Some(other), ProvinceVisibility::TerraIncognita), summary(2, None, ProvinceVisibility::Visible)])
                .unwrap();
            p
        };

        let watching = build_pub(Viewer::Observe { session_sender: Tag(0), country_in_view: Some(OWNER) });
        assert_eq!(observer_country_pick(&watching, ProvinceId::new(1)), Some(panels::InputPayload::SetCountryInView { country: other }));
        assert_eq!(observer_country_pick(&watching, ProvinceId::new(2)), Some(panels::InputPayload::ClearCountryInView));
        assert_eq!(observer_country_pick(&watching, None), None);

        let free_observer = build_pub(Viewer::Observe { session_sender: Tag(0), country_in_view: None });
        assert_eq!(observer_country_pick(&free_observer, ProvinceId::new(1)), Some(panels::InputPayload::SetCountryInView { country: other }));
        assert_eq!(observer_country_pick(&free_observer, ProvinceId::new(2)), None);
    }
}
