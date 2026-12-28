//! GUI ownership ends at the publication boundary. Retain only window handles,
//! displayed identities, registered actions and local choices between passes.
mod actions;
pub(super) use actions::{right_press, RightPress};
mod native;
mod project;
mod reorg;
use super::{
    self as panels, actions::ApplyOutcome, page_demand::PageDemands, reconciler::*, scripted, tooltips, widgets::WidgetPass, DisplayedObjectId, DomainCommand,
    HostWindowId, IdlerId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
#[cfg(test)]
use crate::host::PanelBus as _;
use crate::publication::{DemandKey, DemandScope, PureOperation};
use crate::UnitSelection;
use eu4_harmony_core_base::{log_once, Result};
use eu4_harmony_core_domain::{
    economy::GameText,
    {
        units::{Action, Card, Choice, Command, Commander, Mission, Query, Snapshot, Subunit, ViewBinding},
        ConfirmPrompt, MapUnitId, MapUnitKind, ProvinceId,
    },
};
use eu4_harmony_core_native::{memory::Memory, objects::GuiWindow, points::Point};
use native::Windows;
use std::{cell::RefCell, collections::BTreeMap};

#[cfg(feature = "dev")]
pub(super) fn inspection_roots(m: &Memory, idler: usize) -> Result<impl Iterator<Item = usize>> {
    let roots = Windows::with_picker(m, idler, STATE.with_borrow(|s| s.leaders_window), false)?.roots();
    let pickers = STATE.with_borrow(|s| {
        s.pickers.values().copied().filter(|&popup| m.u8(popup + GuiWindow::DEAD) == Ok(0) && m.u8(popup + GuiWindow::OPEN) == Ok(1)).collect::<Vec<_>>()
    });
    Ok(roots.chain(pickers))
}

pub(super) fn points() -> Vec<Point> {
    let mut p = native::points();
    p.extend(project::points());
    p
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skill {
    Fire,
    Shock,
    Maneuver,
    Siege,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Local {
    GotoSiege,
    Diplomacy(Tag),
    NodeCenter(ProvinceId),
    SortNodes(project::NodeColumn),
    Cycle(MapUnitId, Option<MapUnitId>),
    Settings,
    Ignore,
    Cargo(MapUnitId, Box<[MapUnitId]>),
    Conform(MapUnitId),
    Menu(Option<Mission>),
    Area(i32),
    Units(UnitSelection),
    Sort(Skill),
    OpenLeaders(MapUnitId),
    Attachment(MapUnitId),
    CloseLeaders,
    Reorganize,
    SortReorg(reorg::Side, reorg::Column),
    Clear,
}
impl Local {
    fn selection_change(&self) -> Option<UnitSelection> {
        match *self {
            Local::Units(change) => Some(change),
            Local::OpenLeaders(id) => Some(UnitSelection::Select(id)),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Settings,
    Attachment,
}
#[derive(Default)]
struct Selection {
    panel: Subpanel<Panel>,
    mission: Option<Mission>,
    node_order: TableSort<project::NodeColumn>,
    areas: Vec<i32>,
    cards: Vec<MapUnitId>,
    sort: Option<TableSort<Skill>>,
    reorganizing: bool,
    reorg_order: [TableSort<reorg::Column>; 2],

    conforming: Option<MapUnitId>,
}
impl Selection {
    fn single_panel(&self, windows: Windows) -> bool {
        windows.bar != 0 && self.cards.len() == 1 && windows.reorg == 0
    }
    fn naval_missions_open(&self) -> bool {
        self.mission.is_some_and(|m| !matches!(m, Mission::Templates(_) | Mission::Suppress | Mission::Siege | Mission::Retreat))
    }
    fn apply(&mut self, action: &Local) {
        if let Local::SortReorg(side, column) = *action {
            let sort = &mut self.reorg_order[side as usize];
            let direction = sort.descending;
            sort.toggle(column, |_| direction);
            return;
        }
        if let Local::SortNodes(column) = *action {
            if self.mission.is_some_and(Mission::selects_node) {
                self.node_order.toggle(column, |_| true);
            }
            return;
        }
        match *action {
            Local::Settings => self.panel.toggle(Panel::Settings),
            Local::Attachment(id) if self.cards == [id] => self.panel.toggle(Panel::Attachment),
            _ => self.panel.close(),
        }
        self.conforming = match action {
            Local::Conform(id) if self.conforming != Some(*id) => Some(*id),
            _ => None,
        };

        if !matches!(action, Local::Area(_)) {
            self.areas.clear();
            self.mission = None;
            self.node_order = TableSort::default();
        }
        if let Some(change) = action.selection_change() {
            if change.apply(&mut self.cards) {
                self.reorganizing = false;
            }
            return;
        }
        match *action {
            Local::Conform(_) => self.mission = self.conforming.map(Mission::Templates),
            Local::Menu(menu) if self.cards.len() == 1 || menu == Some(Mission::Retreat) => self.mission = menu,
            Local::Area(area) if matches!(self.mission, Some(Mission::Suppress | Mission::Siege)) => {
                if let Some(pos) = self.areas.iter().position(|i| *i == area) {
                    self.areas.remove(pos);
                } else if self.areas.len() < eu4_harmony_core_domain::units::MAX_SELECTED {
                    self.areas.push(area);
                }
            }
            Local::Sort(key) => match &mut self.sort {
                Some(sort) => sort.toggle(key, |_| true),
                None => self.sort = Some(TableSort::new(key, true)),
            },
            Local::Reorganize if self.cards.len() == 2 => self.reorganizing = !self.reorganizing,
            Local::Clear => *self = Self::default(),
            _ => {}
        }
    }
    fn sorted<'a>(&self, leaders: &'a [Commander]) -> Vec<&'a Commander> {
        let Some(sort) = self.sort else { return leaders.iter().collect() };
        sort.sorted(
            leaders,
            |skill, a, b| match skill {
                Skill::Fire => a.fire.cmp(&b.fire),
                Skill::Shock => a.shock.cmp(&b.shock),
                Skill::Maneuver => a.maneuver.cmp(&b.maneuver),
                Skill::Siege => a.siege.cmp(&b.siege),
            },
            |_, _| std::cmp::Ordering::Equal,
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Intent {
    Local(Local),
    Recruit(Tag, panels::map_prompts::leader::Request),
    TransferKind(Tag, Command),
    PickFleet(Tag, MapUnitId, Mission, Option<Command>),
    SendFleet(Tag, Command),
    Template(Tag, Command),
    Create(Tag, MapUnitId, Command),
    Assign(Tag, Command),
    Order(Tag, Command),
    Prompt(Tag, Command, Box<ConfirmPrompt>),
}
#[derive(Default)]
struct Host {
    drag: Option<DisplayedObjectId>,
    canvas: HostReconciler<Intent>,
}
pub(super) fn owns_drag(id: DisplayedObjectId) -> bool {
    let root = STATE.with(|cell| cell.try_borrow().ok()?.hosts.iter().find_map(|(&root, host)| (host.drag == Some(id)).then_some(root)));
    let (Some(window), Some(m)) = (root.and_then(GuiWindow::from_addr), eu4_harmony_core_native::memory()) else { return false };
    matches!(eu4_harmony_core_native::objects::gui::drag::window_receiver(m, window), Ok(Some(bg)) if bg.addr() == id.addr())
}
struct NewUnit {
    source: MapUnitId,
    created: std::sync::Arc<std::sync::OnceLock<MapUnitId>>,
}
#[derive(Default)]
struct State {
    new_unit: Option<NewUnit>,
    pending_reorg: Option<[MapUnitId; 2]>,
    context: Option<PublicationRoot>,
    views: native::SelectionViews,
    hosts: BTreeMap<usize, Host>,
    selection: Selection,
    basis: Box<[MapUnitId]>,
    leaders_window: usize,
    pickers: BTreeMap<Mission, usize>,
}
fn retire(root: usize) {
    let host = HostWindowId::from_addr(root);
    tooltips::retire_host(host);
    scripted::scripted_window_destroyed(host);
}
fn close_leaders_on_gui(m: &Memory, idler: usize) {
    if let Ok(w) = Windows::get(m, idler) {
        let pass = WidgetPass::new(m, &native::ordered);
        if let Err(e) = STATE.with_borrow_mut(|s| s.hide_picker(m, &pass, w.leaders)) {
            log_once!("drawing: could not close leader window: {e}");
        }
    }
}
impl State {
    fn hide_picker(&mut self, m: &Memory, pass: &WidgetPass, root: usize) -> Result<()> {
        if root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 {
            pass.window(root, false)?;
            self.retire_host(m, root)?;
        }
        self.selection.sort = None;
        Ok(())
    }
    fn retire_host(&mut self, m: &Memory, root: usize) -> Result<()> {
        if let Some(mut host) = self.hosts.remove(&root) {
            retire(root);
            host.canvas.retire(m, true);
        }
        Ok(())
    }

    fn clear(&mut self) {
        set_selected_army_id(None);
        for &popup in self.pickers.values() {
            retire(popup);
        }
        for &root in self.hosts.keys() {
            retire(root)
        }
        *self = Self::default();
        DEMAND.reset();
    }
}
thread_local! {static STATE:RefCell<State>=RefCell::new(State::default());}
static DEMAND: PageDemands<()> = PageDemands::new();
fn set_selected_army_id(id: Option<u64>) {
    crate::host().set_selected_army_id(id);
}

pub(super) fn reset(known_idler: usize) {
    let mut state = STATE.take();
    if crate::host().on_main() {
        if let Some(m) = eu4_harmony_core_native::memory() {
            native::teardown(m, known_idler, &mut state);
        }
    }
    state.clear();
}
fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, state: &mut State) -> Result<()> {
    native::close_combat(m, idler, lease.root())?;
    let p = lease.publication();
    let mut gui_selected = crate::host().gui_selected_units(p);
    if let Some(pending) = &state.new_unit {
        if gui_selected != [pending.source] || state.context.is_none_or(|c| !c.same_context(&lease.root())) {
            state.new_unit = None;
        } else if let Some(&created) = pending.created.get() {
            if p.map_units().iter().any(|u| u.id == created && Some(u.owner) == p.player().actor_country)
                && crate::host().replace_map_units(pending.source, &[pending.source, created])
            {
                gui_selected.push(created);
                state.pending_reorg = Some([pending.source, created]);
                state.new_unit = None;
            }
        } else if std::sync::Arc::strong_count(&pending.created) == 1 {
            state.new_unit = None;
        }
    }
    let hosts = Windows::host_state(m, idler)?;
    native::clear_army_pointer(m, hosts.army_panel)?;
    let has_wanted_units = !hosts.macrobuilder_open && !gui_selected.is_empty();
    let views = if has_wanted_units { native::SelectionViews::for_selection(&gui_selected, p.map_units()) } else { native::SelectionViews::default() }.sync(
        m,
        idler,
        state.views,
    )?;
    if state.leaders_window != 0 && m.u8(state.leaders_window + GuiWindow::DEAD)? != 0 {
        state.leaders_window = 0;
    }
    let mut windows = Windows::with_picker(m, idler, state.leaders_window, true)?;
    let host_state = Windows::host_state(m, idler)?;
    let closing = !has_wanted_units && windows.combat == 0;
    let changed = state.context.is_some_and(|c| !c.same_context(&lease.root()));
    let live = || valid() && !lease.is_revoked();
    let visibility = WidgetPass::new(m, &live);
    if closing || changed || !has_wanted_units || state.selection.cards != gui_selected {
        state.hide_picker(m, &visibility, windows.leaders)?;
        windows.leaders = 0;
    }
    use panels::dialogs::rename::{self, Target};
    rename::retire(m, |t| match t {
        Target::Unit(_) => closing || changed || windows.bar == 0,
        Target::Subunit(..) => closing || changed || windows.single == 0,
        Target::Reorganize(_) => closing || changed || windows.reorg == 0,
        Target::Place(..) => false,
    })?;
    let retain_hosts = changed && !closing && state.context.is_some_and(|c| c.incarnation == lease.root().incarnation);
    let retired = |root| closing || (changed && !retain_hosts) || !windows.roots().any(|w| w == root);
    if state.hosts.keys().copied().any(retired) {
        let existing = Windows::with_picker(m, idler, state.leaders_window, false)?;
        for (&root, host) in &mut state.hosts {
            if retired(root) && existing.roots().any(|w| w == root) {
                host.canvas.retire(m, true);
            }
        }
    }
    let picker_parent = if matches!(state.selection.mission, Some(Mission::Templates(_))) {
        windows.bar
    } else if state.selection.mission == Some(Mission::Retreat) {
        windows.combat
    } else {
        windows.single
    };
    if picker_parent == 0 || changed || closing {
        for &popup in state.pickers.values() {
            if m.u8(popup + GuiWindow::DEAD)? == 0 {
                visibility.window(popup, false)?;
            }
            retire(popup);
        }
        state.selection.mission = None;
        state.selection.areas.clear();
    }
    if closing && windows != Windows::default() {
        visibility.window(windows.reorg, false)?;
        visibility.window(windows.leaders, false)?;
        native::hide_single(&visibility, windows.single)?;
        visibility.slide_hide(windows.bar)?;
        visibility.window(windows.bar, false)?;
    }
    if closing || changed {
        let leaders_window = state.leaders_window;
        let pickers = std::mem::take(&mut state.pickers);
        let retained = if retain_hosts { std::mem::take(&mut state.hosts) } else { BTreeMap::new() };
        state.clear();
        state.hosts = retained;
        for (&root, host) in &mut state.hosts {
            host.canvas.attach(m, HostWindowId::from_addr(root), lease.root());
        }
        if !changed || retain_hosts {
            state.leaders_window = leaders_window;
            state.pickers = pickers;
            state.context = Some(lease.root());
        }
    }
    if closing {
        return Ok(());
    }
    state.views = views;
    let army = match gui_selected.as_slice() {
        [id] if id.kind == MapUnitKind::Army && p.map_units().iter().any(|unit| unit.id == *id && Some(unit.owner) == p.player().actor_country) => Some(id.id),
        _ => None,
    };
    let single_eligible = host_state.interface_shown
        && !host_state.macrobuilder_open
        && host_state.single_allowed
        && host_state.bar_root != 0
        && host_state.single_root != 0
        && windows.reorg == 0
        && state.pending_reorg.is_none()
        && windows.combat == 0
        && !host_state.siege_open;
    let target_army = army.filter(|_| single_eligible);
    let displayed = |w: Windows| army.filter(|_| w.single != 0 && w.combat == 0 && !host_state.siege_open);
    set_selected_army_id(target_army);
    state.context = Some(lease.root());
    state.hosts.retain(|&root, _| {
        let live = windows.roots().any(|r| r == root);
        if !live {
            retire(root)
        }
        live
    });
    let mut query = Query {
        mission: state.selection.mission,
        areas: state.selection.areas.clone().into_boxed_slice(),
        selected: gui_selected.into_boxed_slice(),
        combat: views.battle,
        leaders: windows.leaders != 0,
        cards: Box::default(),
        basis: Box::default(),
    };
    if state.selection.cards.as_slice() != &*state.basis {
        query.cards = state.selection.cards.as_slice().into();
        query.basis = state.basis.clone();
    }
    DEMAND.request((), lease.root(), DemandKey::new(DemandScope::Viewer, PureOperation::Units(query))).map_err(|e| format!("unit demand: {e:?}"))?;
    let extensions_ready = crate::host().army_panel_extensions_ready(target_army, lease.root().viewer.is_observing());
    let Some(ResolvedDemand::Units(page)) = DEMAND.read(&(), lease).filter(|_| extensions_ready) else {
        if windows.reorg != 0 {
            state.pending_reorg = state.selection.cards.as_slice().try_into().ok();
            rename::retire(m, |t| matches!(t, Target::Reorganize(_)))?;
            state.retire_host(m, windows.reorg)?;
            visibility.window(windows.reorg, false)?;
        }
        // Detached pickers must not outlive the registrations for their rows.
        project::picker(&visibility, &mut state.pickers, None, 0)?;
        for host in state.hosts.values_mut() {
            host.canvas.discard();
        }
        return Ok(());
    };
    let ids: Vec<_> = page.cards.iter().map(|c| c.id).collect();
    let can_reorganize = page.actions.iter().any(|choice| matches!(choice.action, Action::TransferKind { .. }));
    if windows.reorg != 0 && !can_reorganize {
        rename::retire(m, |t| matches!(t, Target::Reorganize(_)))?;
        state.retire_host(m, windows.reorg)?;
        visibility.window(windows.reorg, false)?;
        state.selection.reorganizing = false;
    }
    if state.selection.cards != ids || state.basis != page.selection {
        state.selection = Selection { cards: ids, ..Default::default() };
        state.basis = page.selection.clone();
    }
    let show_bar = host_state.interface_shown && !host_state.macrobuilder_open && !page.cards.is_empty();
    if state.pending_reorg.take().is_some_and(|pair| state.selection.cards == pair) && show_bar && can_reorganize {
        Windows::show_reorg(m, idler, true)?;
        state.selection.reorganizing = true;
    }
    if host_state.bar_root != 0 && show_bar != (windows.bar != 0) {
        if !show_bar {
            rename::retire(m, |t| matches!(t, Target::Unit(_) | Target::Reorganize(_)))?;
            for root in [windows.reorg, windows.leaders, windows.bar] {
                state.retire_host(m, root)?;
                if root == windows.bar {
                    visibility.slide_hide(root)?;
                }
                visibility.window(root, false)?;
            }
        } else {
            visibility.slide_show(host_state.bar_root)?;
        }
    }
    let windows = Windows::with_picker(m, idler, state.leaders_window, true)?;
    let show_single = show_bar && host_state.single_allowed && state.selection.single_panel(windows) && windows.combat == 0 && !host_state.siege_open;
    if host_state.single_root != 0 && show_single != (windows.single != 0) {
        if show_single {
            visibility.slide_show(host_state.single_root)?;
            visibility.window(visibility.subwindow(host_state.single_root, b"mission_settings_win")?, false)?;
            visibility.window(visibility.subwindow(host_state.single_root, b"attach_unit_window")?, false)?;
            visibility.set(host_state.single_root, GuiWindow::RAISE_NODE, &[host_state.single_root])?;
        } else {
            rename::retire(m, |t| matches!(t, Target::Subunit(..)))?;
            state.retire_host(m, windows.single)?;
            native::hide_single(&visibility, windows.single)?;
        }
    } else if show_single && changed && host_state.single_root != 0 {
        visibility.set(host_state.single_root, GuiWindow::RAISE_NODE, &[host_state.single_root])?;
    }
    let windows = Windows::with_picker(m, idler, state.leaders_window, true)?;
    set_selected_army_id(displayed(windows).filter(|_| show_single));
    let picker_parent = if matches!(state.selection.mission, Some(Mission::Templates(_))) {
        windows.bar
    } else if state.selection.mission == Some(Mission::Retreat) {
        windows.combat
    } else {
        windows.single
    };
    if picker_parent == 0 && state.selection.mission.take().is_some() {
        state.selection.areas.clear();
        project::picker(&visibility, &mut state.pickers, None, 0)?;
    }
    if windows == Windows::default() {
        return Ok(());
    }
    rename::prepare_units(m, |target| match target {
        Target::Unit(id) => windows.bar != 0 && page.cards.iter().any(|card| card.id == id),
        Target::Subunit(unit, id) => windows.single != 0 && matches!(&*page.cards,[card] if card.id==unit && card.rows.iter().any(|row|row.id==id)),
        Target::Reorganize(id) => windows.reorg != 0 && page.cards.len() == 2 && page.cards.iter().any(|card| card.id == id),
        Target::Place(..) => true,
    })?;
    let picker = state.leaders_window;
    let current = || valid() && !lease.is_revoked() && Windows::with_picker(m, idler, picker, true).ok() == Some(windows);
    let pass = WidgetPass::new(m, &current);
    if state.selection.mission == Some(Mission::Retreat) && !page.battle.as_ref().is_some_and(|b| b.may_retreat) {
        state.selection.mission = None;
    }
    if state.selection.mission.is_some_and(Mission::selects_region) && page.mission_dialog.is_none() {
        state.selection.mission = None;
    }
    let popup = project::picker(&pass, &mut state.pickers, state.selection.mission, windows.single)?;
    for root in windows.roots() {
        pass.check()?;
        let host = state.hosts.entry(root).or_default();
        let id = HostWindowId::from_addr(root);
        let actor = lease.root().viewer.seen_as();
        host.canvas.attach(m, id, lease.root());
        let mut view = host.canvas.begin_pass(&pass, IdlerId::from_addr(idler))?;
        view.draw(windows, &state.selection, &mut host.drag, page)?;
        if root == picker_parent {
            if let Some(popup) = GuiWindow::from_addr(popup) {
                view.at_window(popup).menu(&state.selection, &mut state.pickers, page)?;
                pass.refresh_scripted_host(popup.addr(), actor, actor)?;
            }
        }
        pass.check()?;
        host.canvas.commit_pass(&pass, actor, Some(lease.sequence()), actions::register(id, lease.root()))?;
    }
    if windows.single != 0 && host_state.army_panel != 0 {
        pass.check()?;
        panels::refresh_army_panel(m, host_state.army_panel);
    }
    pass.check()
}
pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !native::ordered() || !panels::on_gui_thread() || idler == 0 || !valid() {
        return valid();
    }
    let mut state = STATE.take();
    let result = update(m, idler, lease, valid, &mut state);
    if result.is_err() || !valid() || lease.is_revoked() {
        if valid() && !lease.is_revoked() {
            let _ = state.hide_picker(m, &WidgetPass::new(m, valid), state.leaders_window);
            for &popup in state.pickers.values() {
                let _ = WidgetPass::new(m, valid).window(popup, false);
            }
        }
        for host in state.hosts.values_mut() {
            host.canvas.discard();
            host.drag = None;
        }
        set_selected_army_id(None);
    }
    STATE.set(state);
    if let Err(e) = result {
        if valid() && !lease.is_revoked() {
            panels::projection::log_domain_failure("units", Some(lease.root()), e);
        }
        return false;
    }
    valid() && !lease.is_revoked()
}

#[cfg(test)]
fn army(id: u64) -> MapUnitId {
    MapUnitId { kind: MapUnitKind::Army, id }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_held_shield_cannot_open_a_replacement_country() {
        let _guard = panels::test_publication_lock();
        let actor = Tag(0x0100_0001_0041_5246);
        let other = Tag(0x0100_0002_0047_4e45);
        let bus = panels::panel_bus();
        let context = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(actor)).unwrap().root();
        let root = HostWindowId::from_addr(1);
        let id = DisplayedObjectId::from_addr(2);
        let image = eu4_harmony_core_native::test_image::Image::new();
        image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1);
        let w = WidgetPass::new(image.memory(), &|| true);
        let bind = |action| {
            STATE.with_borrow_mut(|state| {
                let canvas = &mut state.hosts.entry(root.addr()).or_default().canvas;
                canvas.attach(w.m, root, context);
                let mut pass = canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
                let node = ButtonNode::new(c"shield", Click::Bound(Intent::Local(action)), TipSpec::Empty);
                pass.button_at(panels::widgets::Button(id.addr()), node, |_, _| Ok(())).unwrap();
                canvas.commit_bindings(actions::register(root, context)).unwrap();
            })
        };
        bind(Local::Diplomacy(actor));
        assert!(right_press(id, false).is_none());
        let RightPress::Diplomacy(stamp) = right_press(id, true).unwrap() else { panic!("wrong right-click action") };
        let current = || panels::actions::published(id).unwrap().lifetime();
        bind(Local::Diplomacy(actor));
        assert!(bus.validate_press(stamp, current()));
        bind(Local::Diplomacy(other));
        assert!(!bus.validate_press(stamp, current()));
        bind(Local::Ignore);
        assert!(right_press(id, true).is_none());
        STATE.with_borrow_mut(|state| state.hosts.clear());
    }
    #[test]
    fn stack_and_leader_view_control_the_single_panel() {
        let mut windows = Windows { bar: 1, ..Default::default() };
        let mut selection = Selection { cards: vec![army(10), army(11)], ..Default::default() };
        assert!(!selection.single_panel(windows));
        selection.apply(&Local::Units(UnitSelection::Remove(army(10))));
        assert!(selection.single_panel(windows));
        selection.apply(&Local::Attachment(army(10)));
        assert!(!selection.panel.is_open(Panel::Attachment));
        selection.apply(&Local::Attachment(army(11)));
        assert!(selection.panel.is_open(Panel::Attachment));
        selection.apply(&Local::OpenLeaders(army(11)));
        assert!(!selection.panel.is_open(Panel::Attachment));
        windows.leaders = 2;
        assert!(selection.single_panel(windows));
        selection.apply(&Local::Clear);
        windows.leaders = 0;
        assert!(!selection.single_panel(windows));
    }
    #[test]
    fn selecting_one_card_closes_reorganization() {
        let mut local = Selection { cards: vec![army(11), army(12), army(13)], ..Default::default() };
        local.apply(&Local::Units(UnitSelection::Remove(army(12))));
        local.apply(&Local::Reorganize);
        assert!(local.reorganizing);
        local.apply(&Local::Units(UnitSelection::Select(army(13))));
        assert_eq!(local.cards, [army(13)]);
        assert!(!local.reorganizing);
        local.apply(&Local::Units(UnitSelection::Select(army(12))));
        assert_eq!(local.cards, [army(13)]);
    }
    #[test]
    fn sorting_keeps_leader_identity_and_does_not_mutate_the_page() {
        let mut selection = Selection::default();
        let leaders = [Commander { id: 1, fire: 2, ..Default::default() }, Commander { id: 2, fire: 5, ..Default::default() }];
        let reversed = [leaders[1].clone(), leaders[0].clone()];
        assert_eq!(selection.sorted(&reversed), [&leaders[1], &leaders[0]]);
        selection.apply(&Local::Sort(Skill::Fire));
        assert_eq!(selection.sorted(&leaders)[0].id, 2);
        selection.apply(&Local::Sort(Skill::Fire));
        assert_eq!(selection.sorted(&leaders)[0].id, 1);
        assert_eq!(leaders[0].id, 1);
    }

    #[test]
    fn single_army_panel_waits_for_extensions_in_player_mode_and_never_blocks_observe_mode() {
        use crate::host::MapInteraction as _;
        use crate::publication::{PublishedMapUnit, PublishedMapUnits, PublishedPlayerState, Revision, SessionId, Viewer};
        use crate::testing::TEST_HOST;
        use eu4_harmony_core_domain::Tip;
        use eu4_harmony_core_native::{
            objects::{campaign::classes, ArmyPanel, UnitView},
            test_image::{Image, Object},
        };
        use std::cell::{Cell, RefCell};

        thread_local! {
            static SHOWN: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
            static STOP_AFTER_RAISE: Cell<bool> = const { Cell::new(false) };
        }
        extern "C" fn slide_show(window: usize) -> usize {
            SHOWN.with(|v| v.borrow_mut().push(window));
            let _ = (Memory { base: 0 }).write(window + GuiWindow::OPEN, &[1]);
            0
        }
        extern "C" fn find_none(_: usize, _: usize, _: usize) -> usize {
            0
        }
        extern "C" fn raise_node(_: usize) -> usize {
            STOP_AFTER_RAISE.set(true);
            0
        }

        let _guard = panels::test_publication_lock();
        DEMAND.reset();
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let actor = Tag(0x0100_0001_0041_5246);
        let unit = PublishedMapUnit {
            id: army(42),
            owner: actor,
            province: ProvinceId::new(1).unwrap(),
            next_path_province: None,
            in_combat: false,
            displayable_battle: None,
            displayable_siege: None,
            stack_slot: 1,
            world_pos: [0; 3],
            sort_key: panels::UnitSortKey { regiment_count: 1, strength_milli: 1000 },
            selectable: true,
            embarked: false,
            retreating: false,
            locked: false,
            transport_capacity: 0,
            aboard: Box::default(),
            aboard_complete: true,
        };
        let query = Query {
            mission: None,
            areas: Box::default(),
            selected: Box::new([army(42)]),
            combat: None,
            leaders: false,
            cards: Box::default(),
            basis: Box::default(),
        };
        let card = Card {
            display: Default::default(),
            id: army(42),
            next: None,
            previous: None,
            name: GameText::default(),
            company: false,
            yellow_morale: false,
            leader_tip: Tip::default(),
            locked: false,
            exiled: false,
            morale: 0,
            drill: None,
            leader: None,
            rows: Box::default(),
            choices: Box::default(),
        };
        let snapshot = Snapshot { selection: Box::new([army(42)]), cards: Box::new([card]), ..Default::default() };

        let image = Image::new();
        let m = image.memory();
        let win_vt = Object::new(GuiWindow::SLIDE_SHOW.max(GuiWindow::FIND_WINDOW).max(GuiWindow::RAISE_NODE) + 8)
            .u64(GuiWindow::SLIDE_SHOW, slide_show as *const () as usize as u64)
            .u64(GuiWindow::FIND_WINDOW, find_none as *const () as usize as u64)
            .u64(GuiWindow::RAISE_NODE, raise_node as *const () as usize as u64);
        let bar = Object::new(GuiWindow::SLIDE_STATE + 16).u64(0, win_vt.at() as u64);
        let single = Object::new(GuiWindow::SLIDE_STATE + 16).u64(0, win_vt.at() as u64);
        let army_panel = Object::new(0x50).u64(ArmyPanel::WINDOW, single.at() as u64);
        let view = Object::new(UnitView::SELECTION_BAR + 0x40)
            .u64(0, m.at(classes::UNIT_VIEW) as u64)
            .u64(0x18, army_panel.at() as u64)
            .u64(UnitView::SELECTION_BAR, bar.at() as u64)
            .u8(0x48, 1)
            .u8(0x4a, 1);
        let idler = Object::new(0x5bb0).points_to(0x5ba0, view);

        // 1. Player mode: initial pass registers the `Units` demand and publishes
        // `selected_army_id = Some(42)` up front; even after the `Units` demand
        // resolves, `single_unitpanel` stays closed while extensions are not ready.
        let root = TEST_HOST.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        TEST_HOST.select_map_unit(root, army(42));
        TEST_HOST.set_army_extensions_ready(Some(false));
        let publish_units = |sender: Tag| {
            TEST_HOST
                .publish_initial(Revision::new(1), |b| {
                    b.set_player(PublishedPlayerState {
                        actor_country: Some(actor),
                        session_sender: sender,
                        map_units: PublishedMapUnits { entries: Box::new([unit.clone()]), complete: true },
                        ..Default::default()
                    })?;
                    b.insert_demand(DemandKey::new(DemandScope::Viewer, PureOperation::Units(query.clone())), ResolvedDemand::Units(Box::new(snapshot.clone())))
                })
                .unwrap();
        };
        publish_units(actor);

        SHOWN.with(|v| v.borrow_mut().clear());
        STOP_AFTER_RAISE.set(false);
        let mut state = State { views: native::SelectionViews::for_selection(&[army(42)], std::slice::from_ref(&unit)), ..Default::default() };
        {
            let lease = TEST_HOST.acquire().unwrap();
            let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
            update(m, idler.at(), &lease, &|| !STOP_AFTER_RAISE.get(), &mut state).unwrap();
        }
        assert_eq!(TEST_HOST.selected_army_id(), Some(42));
        publish_units(actor);
        {
            let lease = TEST_HOST.acquire().unwrap();
            let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
            update(m, idler.at(), &lease, &|| !STOP_AFTER_RAISE.get(), &mut state).unwrap();
        }
        assert_eq!(TEST_HOST.selected_army_id(), Some(42));
        assert!(SHOWN.with(|v| v.borrow().is_empty()), "single_unitpanel must not open before army extensions are ready");
        assert_eq!(m.u8(single.at() + GuiWindow::OPEN), Ok(0));

        // Once the same-turn sim safe point finishes evaluating army 42's extensions,
        // both the selection bar and `single_unitpanel` open on the same pass.
        TEST_HOST.set_army_extensions_ready(Some(true));
        {
            let lease = TEST_HOST.acquire().unwrap();
            let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
            let _ = update(m, idler.at(), &lease, &|| !STOP_AFTER_RAISE.get(), &mut state);
        }
        assert_eq!(SHOWN.with(|v| v.borrow().clone()), vec![bar.at(), single.at()]);
        assert_eq!(m.u8(single.at() + GuiWindow::OPEN), Ok(1));

        // 2. Observer mode: never blocks `single_unitpanel` on hosted army extensions.
        DEMAND.reset();
        let _ = m.write(bar.at() + GuiWindow::OPEN, &[0]);
        let _ = m.write(single.at() + GuiWindow::OPEN, &[0]);
        SHOWN.with(|v| v.borrow_mut().clear());
        STOP_AFTER_RAISE.set(false);
        let obs_root =
            TEST_HOST.install_world(true, SessionId::FIRST, Viewer::Observe { session_sender: Tag(0), country_in_view: Some(actor) }).unwrap().root();
        TEST_HOST.select_map_unit(obs_root, army(42));
        TEST_HOST.set_army_extensions_ready(Some(false));
        publish_units(Tag(0));
        let mut obs_state = State { views: native::SelectionViews::for_selection(&[army(42)], std::slice::from_ref(&unit)), ..Default::default() };
        {
            let lease = TEST_HOST.acquire().unwrap();
            let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
            update(m, idler.at(), &lease, &|| !STOP_AFTER_RAISE.get(), &mut obs_state).unwrap();
        }
        publish_units(Tag(0));
        {
            let lease = TEST_HOST.acquire().unwrap();
            let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
            let _ = update(m, idler.at(), &lease, &|| !STOP_AFTER_RAISE.get(), &mut obs_state);
        }
        assert_eq!(SHOWN.with(|v| v.borrow().clone()), vec![bar.at(), single.at()]);
        DEMAND.reset();
        TEST_HOST.reset_world(true);
    }
}

#[test]
fn area_choices_belong_to_one_unit_and_mission() {
    let mut s = Selection { cards: vec![army(42)], ..Default::default() };
    s.apply(&Local::Menu(Some(Mission::Suppress)));
    for i in [5, 6, 5] {
        s.apply(&Local::Area(i));
    }
    assert_eq!(s.areas, [6]);
    s.apply(&Local::Menu(Some(Mission::Siege)));
    assert!(s.areas.is_empty());
    s.apply(&Local::Area(8));
    s.apply(&Local::Units(UnitSelection::Remove(army(42))));
    assert!(s.areas.is_empty() && s.mission.is_none());
}

#[test]
fn naval_mission_menu_stays_open_across_fleet_target_pickers() {
    let mut s = Selection { cards: vec![MapUnitId { kind: MapUnitKind::Navy, id: 1 }], ..Default::default() };
    assert!(!s.naval_missions_open());
    for closed in [Mission::Templates(army(1)), Mission::Suppress, Mission::Siege, Mission::Retreat] {
        s.mission = Some(closed);
        assert!(!s.naval_missions_open());
    }
    for open in [
        Mission::Fleet,
        Mission::Trade,
        Mission::Privateer,
        Mission::Pirates,
        Mission::Hunt,
        Mission::Blockade,
        Mission::Intercept,
        Mission::Explore,
        Mission::Coast,
        Mission::Circumnavigate,
    ] {
        s.mission = Some(open);
        assert!(s.naval_missions_open());
    }
}
