//! GUI ownership ends at the publication boundary. Retain only window handles,
//! displayed identities, registered actions and local choices between passes.
mod native;
mod project;
mod reorg;
use super::{
    self as panels, actions::ApplyOutcome, bindings::BindingSet, lists::ManagedList, page_demand::PageDemands, scripted, tooltips, widgets::WidgetPass,
    DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
use crate::drawing::interaction::{self, UnitSelection};
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::{log_once, Result};
use eu4_harmony_core_native::{memory::Memory, objects::GuiWindow, points::Point};
use eu4_harmony_core_world::{
    domain::{
        units::{Action, Card, Choice, Command, Commander, Mission, Query, Snapshot, Subunit, ViewBinding},
        ConfirmPrompt, MapUnitId, MapUnitKind, ProvinceId,
    },
    economy::GameText,
};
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
#[derive(Default)]
struct Selection {
    settings: bool,
    mission: Option<Mission>,
    node_order: project::NodeOrder,
    areas: Vec<i32>,
    cards: Vec<MapUnitId>,
    sort: Option<Skill>,
    ascending: bool,
    reorganizing: bool,
    reorg_order: [reorg::Order; 2],
    attaching: bool,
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
            self.reorg_order[side as usize].select(column);
            return;
        }
        if let Local::SortNodes(column) = *action {
            if self.mission.is_some_and(Mission::selects_node) {
                self.node_order.select(column);
            }
            return;
        }
        self.settings = matches!(action, Local::Settings) && !self.settings;
        self.conforming = match action {
            Local::Conform(id) if self.conforming != Some(*id) => Some(*id),
            _ => None,
        };
        self.attaching = matches!(*action,Local::Attachment(id) if self.cards==[id]) && !self.attaching;
        if !matches!(action, Local::Area(_)) {
            self.areas.clear();
            self.mission = None;
            self.node_order = project::NodeOrder::default();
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
                } else if self.areas.len() < eu4_harmony_core_world::domain::units::MAX_SELECTED {
                    self.areas.push(area);
                }
            }
            Local::Sort(key) => {
                self.ascending = self.sort == Some(key) && !self.ascending;
                self.sort = Some(key);
            }
            Local::Reorganize if self.cards.len() == 2 => self.reorganizing = !self.reorganizing,
            Local::Clear => *self = Self::default(),
            _ => {}
        }
    }
    fn sorted<'a>(&self, leaders: &'a [Commander]) -> Vec<&'a Commander> {
        let mut rows: Vec<_> = leaders.iter().collect();
        let Some(skill) = self.sort else { return rows };
        rows.sort_by(|a, b| {
            let order = match skill {
                Skill::Fire => b.fire.cmp(&a.fire),
                Skill::Shock => b.shock.cmp(&a.shock),
                Skill::Maneuver => b.maneuver.cmp(&a.maneuver),
                Skill::Siege => b.siege.cmp(&a.siege),
            };
            if self.ascending {
                order.reverse()
            } else {
                order
            }
        });
        rows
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
    bindings: BindingSet<Intent>,
    lists: BTreeMap<usize, ManagedList<u64>>,
}
pub(super) fn owns_drag(id: DisplayedObjectId) -> bool {
    let root = STATE.with(|cell| cell.try_borrow().ok()?.hosts.iter().find_map(|(&root, host)| (host.drag == Some(id)).then_some(root)));
    let (Some(window), Some(m)) = (root.and_then(GuiWindow::from_addr), eu4_harmony_core_native::memory()) else { return false };
    matches!(eu4_harmony_core_native::objects::gui::drag::window_receiver(m, window), Ok(Some(bg)) if bg.addr() == id.addr())
}
impl Host {
    fn retire_lists(&mut self, m: &Memory) -> Result<()> {
        for list in self.lists.values_mut() {
            list.retire(m)?;
        }
        Ok(())
    }

    fn bind(&mut self, root: HostWindowId, context: PublicationRoot, desired: BTreeMap<DisplayedObjectId, Intent>) -> Result<()> {
        self.bindings.sync(root, desired, |button, intent| match intent {
            Intent::Recruit(actor, request) => button.local(move |m, idler| {
                if !native::ordered() || Windows::get(m, idler.addr())?.leaders != root.addr() {
                    return Ok(ApplyOutcome::Handled);
                }
                panels::map_prompts::leader::open(idler, context, actor, request)
            }),
            Intent::TransferKind(actor, command) => button.local(move |m, idler| {
                reorg::submit(m, idler.addr(), root, context, actor, command.transfer_order(false))?;
                Ok(ApplyOutcome::Handled)
            }),
            Intent::PickFleet(actor, fleet, mode, stop) => button.local(move |m, idler| {
                if native::ordered()
                    && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                    && Windows::get(m, idler.addr())?.single == root.addr()
                    && STATE.with_borrow(|s| s.selection.cards == [fleet] && s.selection.mission == Some(Mission::Fleet))
                {
                    if let Some(command) = &stop {
                        let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(command.clone()) };
                        panels::map_prompts::submit(context, [order]).map_err(|e| format!("fleet cancellation refused: {e:?}"))?;
                    }
                    STATE.with_borrow_mut(|s| s.selection.apply(&Local::Menu(Some(mode))));
                }
                Ok(ApplyOutcome::Rebuild)
            }),
            Intent::SendFleet(actor, cmd) => button.local(move |m, idler| {
                if native::ordered()
                    && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                    && Windows::get(m, idler.addr())?.single == root.addr()
                    && STATE.with_borrow(|s| cmd.matches_fleet_picker(&s.selection.cards, s.selection.mission))
                {
                    let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone()) };
                    panels::map_prompts::submit(context, [order]).map_err(|e| format!("naval mission refused: {e:?}"))?;
                    STATE.with_borrow_mut(|s| s.selection.apply(&Local::Menu(None)));
                }
                Ok(ApplyOutcome::Rebuild)
            }),
            Intent::Template(actor, cmd) => button.local(move |m, idler| {
                if native::ordered()
                    && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                    && Windows::get(m, idler.addr())?.bar == root.addr()
                {
                    let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone()) };
                    panels::map_prompts::submit(context, [order]).map_err(|e| format!("unit template refused: {e:?}"))?;
                    STATE.with_borrow_mut(|s| s.selection.apply(&Local::Menu(None)));
                }
                Ok(ApplyOutcome::Rebuild)
            }),
            Intent::Create(actor, id, cmd) => button.local(move |m, idler| {
                if native::ordered()
                    && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                    && Windows::get(m, idler.addr())?.single == root.addr()
                {
                    let created = std::sync::Arc::new(std::sync::OnceLock::new());
                    let order =
                        panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone().with_new_unit(created.clone())) };
                    panels::map_prompts::submit(context, [order]).map_err(|e| format!("new unit refused: {e:?}"))?;
                    STATE.with_borrow_mut(|s| s.new_unit = Some(NewUnit { source: id, created }));
                }
                Ok(ApplyOutcome::Rebuild)
            }),
            Intent::Assign(actor, cmd) => button.local(move |m, idler| {
                if native::ordered()
                    && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                    && Windows::get(m, idler.addr())?.leaders == root.addr()
                {
                    let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(cmd.clone()) };
                    panels::map_prompts::submit(context, [order]).map_err(|e| format!("leader assignment refused: {e:?}"))?;
                    close_leaders_on_gui(m, idler.addr());
                }
                Ok(ApplyOutcome::Rebuild)
            }),
            Intent::Order(actor, cmd) => button.command(actor, DomainCommand::Units(cmd)),
            Intent::Prompt(actor, cmd, prompt) => button.local(move |m, idler| {
                if native::ordered()
                    && panels::ordered_root().is_some_and(|live| live.same_context(&context))
                    && Windows::get(m, idler.addr())?.roots().any(|r| r == root.addr())
                {
                    panels::map_prompts::confirm_domain(
                        m,
                        idler.addr(),
                        context,
                        actor,
                        DomainCommand::Units(cmd.clone()),
                        (*prompt).clone(),
                        (Windows::get(m, idler.addr())?.leaders == root.addr()).then_some(close_leaders_on_gui),
                    )?;
                }
                Ok(ApplyOutcome::Handled)
            }),
            Intent::Local(action) => button.local(move |m, idler| {
                if !native::ordered() {
                    return Ok(ApplyOutcome::Handled);
                }
                let windows = Windows::get(m, idler.addr())?;
                if !windows.roots().any(|r| r == root.addr()) {
                    return Ok(ApplyOutcome::Handled);
                }
                if let Local::Diplomacy(tag) = action {
                    panels::open_diplomacy(m, idler.addr(), tag)?;
                    return Ok(ApplyOutcome::Rebuild);
                }
                if let Local::NodeCenter(id) = action {
                    crate::drawing::meshes::picking::center(m, idler.addr(), id)?;
                    return Ok(ApplyOutcome::Rebuild);
                }
                if action == Local::Ignore {
                    return Ok(ApplyOutcome::Handled);
                }
                if let Local::Cargo(id, armies) = &action {
                    if interaction::replace_map_units(*id, armies) {
                        close_leaders_on_gui(m, idler.addr());
                    }
                    return Ok(ApplyOutcome::Rebuild);
                }
                if let Local::Cycle(id, next) = action {
                    if let Some(target) = next {
                        interaction::cycle_units(m, idler.addr(), id, target)?;
                    }
                    return Ok(ApplyOutcome::Rebuild);
                }
                if action == Local::GotoSiege {
                    m.write(idler.addr() + panels::provinces::SHOW_SIEGE, &[1])?;
                    STATE.with_borrow_mut(|s| s.views = native::SelectionViews::default());
                }
                let change = action.selection_change();
                if change.is_some_and(|change| !interaction::edit_map_units(change)) {
                    return Ok(ApplyOutcome::Rebuild);
                }
                if action == Local::Reorganize {
                    Windows::show_reorg(m, idler.addr(), windows.reorg == 0)?;
                } else if (change.is_some() || action == Local::Clear) && windows.reorg != 0 {
                    Windows::show_reorg(m, idler.addr(), false)?;
                }
                if matches!(action, Local::OpenLeaders(_)) {
                    Windows::show_leaders(m, idler.addr())?;
                } else if action == Local::CloseLeaders || (windows.leaders != 0 && matches!(action, Local::Units(_) | Local::Clear)) {
                    close_leaders_on_gui(m, idler.addr());
                }
                if action == Local::Clear {
                    if let Some(context) = panels::ordered_root() {
                        interaction::clear_map(m, idler.addr(), context)?;
                    }
                }
                STATE.with_borrow_mut(|s| s.selection.apply(&action));
                Ok(ApplyOutcome::Rebuild)
            }),
        })
    }
}

// Both mouse buttons share a registration. Rebinding to a different
// source, destination or group of members expires the right press too.
pub(super) enum RightPress {
    Diplomacy(panels::PressStamp),
    Transfer { stamp: panels::PressStamp, root: HostWindowId, actor: Tag },
}
pub(super) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    STATE.with_borrow(|state| {
        state.hosts.iter().find_map(|(&root, host)| {
            let stamp = || panels::world_executor().capture_press(panels::actions::published(button)?.lifetime());
            match host.bindings.intent(button)? {
                Intent::Local(Local::Diplomacy(_)) => Some(RightPress::Diplomacy(stamp()?)),
                Intent::TransferKind(actor, _) => Some(RightPress::Transfer { stamp: stamp()?, root: HostWindowId::from_addr(root), actor: *actor }),
                _ => None,
            }
        })
    })
}
impl RightPress {
    pub(super) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(current) = panels::actions::published(button) else { return Ok(()) };
        match self {
            Self::Diplomacy(stamp) => {
                panels::Action::from(current).apply(m, idler, Some(stamp))?;
            }
            Self::Transfer { stamp, root, actor } => {
                if !panels::world_executor().validate_press(stamp, current.lifetime()) {
                    return Ok(());
                }
                let Some(context) = panels::ordered_root() else { return Ok(()) };
                let order = STATE.with_borrow(|state| {
                    let Intent::TransferKind(_, command) = state.hosts.get(&root.addr())?.bindings.intent(button)? else { return None };
                    command.transfer_order(true)
                });
                reorg::submit(m, idler, root, context, actor, order)?;
            }
        }
        Ok(())
    }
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
            host.retire_lists(m)?;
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
    if let Some(hooks) = crate::drawing::HOOKS.get() {
        (hooks.set_selected_army_id)(id);
    }
}

pub(super) fn reset(known_idler: usize) {
    let mut state = STATE.take();
    if crate::drawing::on_main() {
        if let Some(m) = eu4_harmony_core_native::memory() {
            native::teardown(m, known_idler, &mut state);
        }
    }
    state.clear();
}
fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, state: &mut State) -> Result<()> {
    native::close_combat(m, idler, lease.root())?;
    let p = lease.publication();
    let mut gui_selected = interaction::gui_selected_units(p);
    if let Some(pending) = &state.new_unit {
        if gui_selected != [pending.source] || state.context.is_none_or(|c| !c.same_context(&lease.root())) {
            state.new_unit = None;
        } else if let Some(&created) = pending.created.get() {
            if p.map_units().iter().any(|u| u.id == created && Some(u.owner) == p.player().actor_country)
                && interaction::replace_map_units(pending.source, &[pending.source, created])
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
    let retired = |root| closing || changed || !windows.roots().any(|w| w == root);
    if state.hosts.keys().copied().any(retired) {
        let existing = Windows::with_picker(m, idler, state.leaders_window, false)?;
        for (&root, host) in &mut state.hosts {
            if retired(root) && existing.roots().any(|w| w == root) {
                host.retire_lists(m)?;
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
        state.clear();
        if !changed {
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
    let displayed = |w: Windows| army.filter(|_| w.single != 0 && w.combat == 0 && !host_state.siege_open);
    set_selected_army_id(displayed(windows).filter(|_| state.selection.cards == gui_selected));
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
    let Some(ResolvedDemand::Units(page)) = DEMAND.read(&(), lease) else {
        if windows.reorg != 0 {
            state.pending_reorg = state.selection.cards.as_slice().try_into().ok();
            rename::retire(m, |t| matches!(t, Target::Reorganize(_)))?;
            state.retire_host(m, windows.reorg)?;
            visibility.window(windows.reorg, false)?;
        }
        // Detached pickers must not outlive the registrations for their rows.
        project::picker(&visibility, &mut state.pickers, None)?;
        for (&root, host) in &mut state.hosts {
            host.bindings.clear();
            tooltips::retire_host(HostWindowId::from_addr(root))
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
        project::picker(&visibility, &mut state.pickers, None)?;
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
    let popup = project::picker(&pass, &mut state.pickers, state.selection.mission)?;
    for root in windows.roots() {
        pass.check()?;
        let host = state.hosts.entry(root).or_default();
        let id = HostWindowId::from_addr(root);
        let actor = lease.root().viewer.seen_as();
        let mut paint = project::Paint::new(&pass, idler, actor, &state.selection);
        paint.draw(root, windows, host, page)?;
        if root == picker_parent && popup != 0 {
            paint.menu(popup, &mut state.pickers, host, page)?;
            pass.refresh_scripted_host(popup, actor, actor)?;
        }
        pass.check()?;
        host.bind(id, lease.root(), paint.wanted)?;
        if !tooltips::publish_host(id, lease.sequence(), paint.tips) {
            return Err("unit help capacity".into());
        }
        pass.refresh_scripted_host(root, actor, actor)?;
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
    if result.is_err() || !valid() {
        if valid() && !lease.is_revoked() {
            let _ = state.hide_picker(m, &WidgetPass::new(m, valid), state.leaders_window);
            for &popup in state.pickers.values() {
                let _ = WidgetPass::new(m, valid).window(popup, false);
            }
        }
        state.clear()
    } else {
        STATE.set(state)
    }
    if let Err(e) = result {
        if valid() && !lease.is_revoked() {
            panels::projection::log_domain_failure("units", Some(lease.root()), e);
        }
        return false;
    }
    valid()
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
        let bus = panels::world_executor();
        let context = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(actor)).unwrap().root();
        let root = HostWindowId::from_addr(1);
        let id = DisplayedObjectId::from_addr(2);
        let bind = |action| {
            STATE.with_borrow_mut(|state| {
                state.hosts.entry(root.addr()).or_default().bind(root, context, BTreeMap::from([(id, Intent::Local(action))])).unwrap();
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
        assert!(!selection.attaching);
        selection.apply(&Local::Attachment(army(11)));
        assert!(selection.attaching);
        selection.apply(&Local::OpenLeaders(army(11)));
        assert!(!selection.attaching);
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
