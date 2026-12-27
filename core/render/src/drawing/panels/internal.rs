//! Project the selected page from a single pinned publication.
mod ancestors;
mod controls;
mod rebels;
mod shinto;
pub(super) use controls::move_label;
mod grid;
mod hooks;
mod rites;
use super::{
    self as panels,
    actions::ApplyOutcome,
    bindings::BindingSet,
    lists::{self, ManagedList},
    page_demand::PageDemands,
    scripted, tooltips,
    widgets::{Button, FrameTarget, WidgetPass},
    DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
use crate::drawing::panels::tooltips::TipSet;
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiButton, GuiListBox, GuiManager, GuiWindow},
    points::Point,
};
use eu4_harmony_core_world::domain::internal::{Choice, Command, Conversion, Entry, MissionSignature, MissionTarget, Query, Rite, Snapshot, Tip};
use eu4_harmony_core_world::domain::{ConfirmPrompt, ProvinceId};
use eu4_harmony_core_world::economy::GameText;
use std::{cell::RefCell, collections::BTreeMap, ffi::CStr};

struct Page {
    index: usize,
    class: usize,
}
const PAGES: [Page; 5] = [
    Page { index: 6, class: 0x1d4c870 },
    Page { index: 7, class: 0x1d49688 },
    Page { index: 8, class: 0x1d49f08 },
    Page { index: 10, class: 0x1d454d0 },
    Page { index: 11, class: classes::DOMESTIC_VIEW },
];

pub(super) fn points() -> Vec<Point> {
    let mut points = hooks::points();
    points.extend(grid::points());
    points.extend(controls::points());
    points.extend(rebels::points());
    points.extend(rites::jewish_points());
    points.push(rites::conversion_position());
    points.push(Point::method(classes::ICON, GuiButton::SET_LEFT_CLICK, 0x1593850, "Enable clicks on religion and decision icons"));
    points.push(rites::definition_lookup());
    points.push(rites::slot_signal());
    points
}

static DEMANDS: PageDemands = PageDemands::new();
thread_local! {
    static VISITED:RefCell<BTreeMap<usize, State>>=const{RefCell::new(BTreeMap::new())};
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Local {
    Units(usize),
    Outdated,
    Rite(Rite),
    JewishAspect(usize),
    SortCores(controls::CoreColumn),
    Country(Tag),
    Policies,
    Doctrine,
    Overextension,
    Rebel(u64),
    Back,
    SortName,
    SortReligion,
    SortTime,
    SortUnity,
    SortMission,
    SortLeader(usize),
    Subjects,
    SubjectRevolts,
}
#[derive(Clone, Copy)]
struct Selection {
    core_sort: controls::CoreSort,
    popup: Option<Local>,
    sort: Option<Local>,
    leader_sort: usize,
    reversed: bool,
    outdated: bool,
    subjects: bool,
    subject_revolts: bool,
    target: Option<Tag>,
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            popup: None,
            core_sort: Default::default(),
            sort: Some(Local::SortTime),
            leader_sort: 0,
            reversed: false,
            outdated: false,
            subjects: false,
            subject_revolts: true,
            target: None,
        }
    }
}
impl Selection {
    fn apply(&mut self, change: Local) {
        match change {
            Local::SortCores(column) => self.core_sort.select(column),
            Local::Country(t) => self.target = Some(t),
            Local::Back => self.popup = None,
            Local::Outdated => self.outdated = !self.outdated,
            Local::Subjects => self.subjects = !self.subjects,
            Local::SubjectRevolts => self.subject_revolts = !self.subject_revolts,
            Local::SortLeader(skill) => self.leader_sort = skill,
            Local::SortName | Local::SortReligion | Local::SortTime | Local::SortUnity | Local::SortMission => {
                self.reversed = self.sort == Some(change) && !self.reversed;
                self.sort = Some(change);
            }
            _ => self.popup = if self.popup == Some(change) { None } else { Some(change) },
        }
    }
}

#[derive(PartialEq, Eq, Clone)]
enum Action {
    Local(Local),
    Papacy,
    Center(ProvinceId),
    LeaderLocation(Option<ProvinceId>),
    HolySite(ProvinceId),
    Cycle(std::rc::Rc<[ProvinceId]>),
    PickAncestor(Box<Choice>),
    Recruit(panels::map_prompts::leader::Request),
    Confirm(Command, ConfirmPrompt),
    ResolveRebel(rebels::Resolve),
    Diplomacy(Tag),
    Post(Command),
    Aspect(Box<eu4_harmony_core_world::domain::internal::aspects::Confirmation>),
    CoreAll(std::rc::Rc<[Command]>),
}
fn submit_cores(root: PublicationRoot, actor: Tag, orders: &[Command]) -> Result<()> {
    use crate::drawing::publication::{world_executor, InputPayload, OrderedCommand, OrderedInput, MAX_ORDERED_INPUTS};
    if orders.is_empty() || orders.len() > MAX_ORDERED_INPUTS || panels::GuiInputs::has_pending() {
        return Err("core batch refused".into());
    }
    let bus = world_executor();
    let binding = bus.next_binding_lifetime();
    let inputs = orders
        .iter()
        .cloned()
        .map(|order| {
            let command = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Internal(order) };
            OrderedInput::new(panels::next_input_serial(), root.session, root.incarnation, root.viewer_serial, InputPayload::Command { command, binding })
        })
        .collect();
    bus.submit_batch(inputs).map(drop).map_err(|error| format!("core batch refused: {error:?}"))
}

#[derive(Default)]
struct Group {
    ids: Vec<u64>,
    roots: Vec<usize>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct DisplayedMissions {
    target: Tag,
    signature: MissionSignature,
}

impl DisplayedMissions {
    fn replaced_by(self, next: Self) -> bool {
        self.target == next.target && self.signature != next.signature
    }
}

struct State {
    visible: bool,
    hid_country_tabs: bool,
    bottom_open: bool,
    teaching_picker: usize,
    ancestor_picker: usize,
    missions_page: Option<usize>,
    missions: Option<DisplayedMissions>,
    decisions: Option<eu4_harmony_core_world::domain::internal::decisions::Binding>,
    military_page: Option<usize>,
    memory: Memory,
    context: PublicationRoot,
    host: HostWindowId,
    selection: Selection,
    bindings: BindingSet<Action>,
    lists: BTreeMap<usize, ManagedList<u64>>,
    policy_rows: BTreeMap<usize, ManagedList<u64>>,
    faith_rows: BTreeMap<usize, rites::ConversionRow>,
    missionary_hits: BTreeMap<DisplayedObjectId, DisplayedObjectId>,
    church_template: Option<rites::Template>,
    groups: BTreeMap<usize, Group>,
    grid: grid::Grid,
}
impl State {
    fn new(memory: Memory, context: PublicationRoot, host: HostWindowId) -> Self {
        Self {
            visible: false,
            hid_country_tabs: false,
            bottom_open: true,
            teaching_picker: 0,
            ancestor_picker: 0,
            missions_page: None,
            missions: None,
            decisions: None,
            military_page: None,
            memory,
            context,
            host,
            selection: Default::default(),
            bindings: Default::default(),
            lists: Default::default(),
            policy_rows: Default::default(),
            faith_rows: Default::default(),
            missionary_hits: Default::default(),
            church_template: None,
            groups: Default::default(),
            grid: Default::default(),
        }
    }
    fn country_tabs(&mut self, widgets: &WidgetPass, idler: usize, hide: bool) -> Result<()> {
        if self.hid_country_tabs == hide || idler == 0 {
            return Ok(());
        }
        let common = widgets.m.ptr(idler + panels::COMMON)?;
        if common != 0 {
            let tabs = panels::tabs(widgets.m, common)?;
            if tabs != 0 && widgets.m.u8(tabs + GuiWindow::DEAD)? == 0 {
                widgets.window(tabs, !hide)?;
                self.hid_country_tabs = hide;
            }
        }
        Ok(())
    }
    fn hide(&mut self, live: bool) {
        if self.hid_country_tabs && live && panels::on_gui_thread() {
            let memory = self.memory;
            let _ = self.country_tabs(&WidgetPass::new(&memory, &panels::on_gui_thread), panels::gui_idler_addr(), false);
        }
        if !self.visible {
            return;
        }
        self.visible = false;
        self.missionary_hits.clear();
        if self.decisions.take().is_some() {
            DEMANDS.remove(&self.host);
        }
        self.selection.popup = None;
        if self.missions_page.is_some() {
            self.selection.target = None;
            self.missions = None;
        }
        tooltips::retire_host(self.host);
        self.bindings.clear();
        let m = &self.memory;
        if live && panels::on_gui_thread() {
            if let Some(page) = self.missions_page.take() {
                reset_missions_target(m, page, self.host, self.context.viewer.acting_country());
            }
            if let Some(page) = self.military_page.take() {
                controls::close_pickers(m, page, self.host);
            }
            for picker in [self.teaching_picker, self.ancestor_picker] {
                if picker != 0 {
                    let _ = WidgetPass::new(m, &panels::on_gui_thread).window(picker, false);
                }
            }
        }
    }
    fn forget(&mut self, live: bool) {
        DEMANDS.remove(&self.host);
        self.hide(live);
        let m = &self.memory;
        if live && panels::on_gui_thread() {
            for row in self.faith_rows.values_mut() {
                let _ = row.modifiers.retire(m);
            }
            for list in self.policy_rows.values_mut().chain(self.lists.values_mut()) {
                let _ = list.retire(m);
            }
            grid::release_picker(m, self.teaching_picker);
            grid::release_picker(m, self.ancestor_picker);
        }
    }
}

pub(super) fn reset() {
    for mut old in VISITED.take().into_values() {
        old.forget(old.memory.u8(old.host.addr() + GuiWindow::DEAD) == Ok(0))
    }
    DEMANDS.reset();
}

fn reset_missions_target(m: &Memory, page: usize, host: HostWindowId, viewer: Option<Tag>) {
    if page == 0 || m.ptr(page) != Ok(m.at(PAGES[1].class)) {
        return;
    }
    let tag = viewer.unwrap_or(Tag(0));
    let _ = m.write(page + scripted::MISSIONS_FROM_COUNTRY, &tag.0.to_le_bytes());
    let _ = m.write(page + scripted::MISSIONS_TARGET_COUNTRY, &tag.0.to_le_bytes());
    let root = host.addr();
    if root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0) && tag.valid() {
        if panels::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)) {
            let _ = WidgetPass::new(m, &panels::on_gui_thread).refresh_scripted_host(root, tag, tag);
        } else {
            scripted::prepare_host_scope(m, host, crate::drawing::publication::ScriptedHostScope::target_country(tag, tag));
        }
    }
}

pub(super) fn leave_missions(m: &Memory, idler: usize) {
    if !panels::on_gui_thread() {
        return;
    }
    VISITED.with_borrow_mut(|pages| {
        if let Some(state) = pages.get_mut(&7) {
            state.selection.target = None;
            state.missions = None;
            state.bindings.clear();
        }
    });
    let first = panels::pages(m, idler).unwrap_or(0);
    let page = if first == 0 { 0 } else { m.ptr(first + 8 * 7).unwrap_or(0) };
    if page == 0 || m.ptr(page) != Ok(m.at(PAGES[1].class)) {
        return;
    }
    let root = m.ptr(page + panels::ROOT).unwrap_or(0);
    let viewer = panels::ordered_root()
        .and_then(|r| r.viewer.acting_country())
        .or_else(|| m.u64(page + scripted::MISSIONS_FROM_COUNTRY).ok().map(Tag).filter(|t| t.valid()));
    reset_missions_target(m, page, HostWindowId::from_addr(root), viewer);
}

pub(super) fn reset_missions_page(page: usize) {
    if !panels::on_gui_thread() || page == 0 {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    if m.ptr(page) != Ok(m.at(PAGES[1].class)) {
        return;
    }
    VISITED.with_borrow_mut(|pages| {
        if let Some(state) = pages.get_mut(&7) {
            state.selection.target = None;
            state.missions = None;
            state.bindings.clear();
        }
    });
    let root = m.ptr(page + panels::ROOT).unwrap_or(0);
    let viewer = panels::ordered_root()
        .and_then(|r| r.viewer.acting_country())
        .or_else(|| m.u64(page + scripted::MISSIONS_FROM_COUNTRY).ok().map(Tag).filter(|t| t.valid()));
    reset_missions_target(&m, page, HostWindowId::from_addr(root), viewer);
    panels::pass::invalidate_projection();
}

pub(in crate::drawing) fn open_naval_doctrine(m: &Memory, idler: usize) -> Result<()> {
    open_popup(m, idler, 11, Local::Doctrine)
}

pub(in crate::drawing) fn open_overextension(m: &Memory, idler: usize) -> Result<()> {
    open_popup(m, idler, 10, Local::Overextension)
}

fn open_popup(m: &Memory, idler: usize, index: usize, popup: Local) -> Result<()> {
    let page = m.ptr(panels::pages(m, idler)? + 8 * index)?;
    if page == 0 {
        return Ok(());
    }
    let host = HostWindowId::from_addr(m.ptr(page + panels::ROOT)?);
    let context = panels::ordered_root().ok_or("missing country viewer")?;
    let mut state = VISITED.with_borrow_mut(|pages| pages.remove(&index)).unwrap_or_else(|| State::new(*m, context, host));
    if state.host != host {
        state.forget(false);
        state = State::new(*m, context, host);
    } else if !state.context.same_context(&context) {
        DEMANDS.remove(&state.host);
        state.hide(true);
        state.context = context;
        state.selection = Selection::default();
        state.bindings.clear();
        tooltips::retire_host(state.host);
    }
    state.selection.popup = Some(popup);
    VISITED.with_borrow_mut(|pages| pages.insert(index, state));
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(())
}

fn demand(query: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Internal(query))
}

/// A row has no separate button in the shipped template. Resolve all its
/// passive hit surfaces to one binding, leaving the send button independent.
pub(super) fn missionary_hit(owner: DisplayedObjectId) -> Option<DisplayedObjectId> {
    VISITED.with_borrow(|pages| {
        let state = pages.get(&6).filter(|s| s.visible)?;
        let row = *state.missionary_hits.get(&owner)?;
        matches!(state.bindings.intent(row), Some(Action::Center(_))).then_some(row)
    })
}

pub(super) fn ready_to_reveal(root: usize, lease: &PublicationLease<'_>) -> bool {
    DEMANDS.ready_to_reveal(&HostWindowId::from_addr(root), lease)
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return valid();
    }
    let first = panels::pages(m, idler).unwrap_or(0);
    let mut success = true;
    for page in &PAGES {
        if !valid() {
            return false;
        }
        let at = if first == 0 { 0 } else { m.ptr(first + 8 * page.index).unwrap_or(0) };
        let root = if at != 0 && m.ptr(at) == Ok(m.at(page.class)) { m.ptr(at + panels::ROOT).unwrap_or(0) } else { 0 };
        let live = root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0);
        let mut previous = VISITED.with_borrow_mut(|pages| pages.remove(&page.index));
        if let Some(old) = previous.as_mut() {
            let same = live && old.host.addr() == root;
            if same {
                if !old.context.same_context(&lease.root()) {
                    DEMANDS.remove(&old.host);
                    old.hide(true);
                    old.context = lease.root();
                    old.selection = Selection::default();
                    old.bindings.clear();
                    tooltips::retire_host(old.host);
                }
            } else {
                old.forget(false);
                previous = None;
            }
        }
        let viewer = lease.root().viewer.acting_country().filter(|_| live && panels::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)));
        let Some(viewer) = viewer else {
            if let Some(mut state) = previous {
                state.hide(true);
                if !valid() {
                    return false;
                }
                VISITED.with_borrow_mut(|pages| pages.insert(page.index, state));
            }
            continue;
        };
        let host = HostWindowId::from_addr(root);
        let mut state = previous.unwrap_or_else(|| State::new(*m, lease.root(), host));
        state.visible = true;
        let current =
            || valid() && m.ptr(at) == Ok(m.at(page.class)) && m.ptr(at + panels::ROOT) == Ok(host.addr()) && m.u8(host.addr() + GuiWindow::DEAD) == Ok(0);
        let mut pass = Pass { widgets: WidgetPass::new(m, &current), idler, viewer, state: &mut state, bindings: BTreeMap::new(), tips: BTreeMap::new() };
        let result = pass.project(page.index, at, lease);
        if !current() {
            state.forget(false);
            return false;
        }
        if let Err(error) = result {
            if valid() && !lease.is_revoked() {
                panels::projection::log_domain_failure("internal", Some(lease.root()), error);
            }
            state.hide(true);
            success = false;
        }
        if !valid() {
            return false;
        }
        VISITED.with_borrow_mut(|pages| pages.insert(page.index, state));
    }
    success && valid()
}

trait RowKey {
    fn key(&self) -> u64;
}
impl RowKey for Entry {
    fn key(&self) -> u64 {
        self.id
    }
}
impl RowKey for eu4_harmony_core_world::domain::internal::Faction {
    fn key(&self) -> u64 {
        self.id
    }
}
impl RowKey for &Conversion {
    fn key(&self) -> u64 {
        self.id
    }
}
struct Pass<'a> {
    widgets: WidgetPass<'a>,
    idler: usize,
    viewer: Tag,
    state: &'a mut State,
    bindings: BTreeMap<DisplayedObjectId, Action>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
}
impl tooltips::HoverSource for Choice {
    fn hover(&self) -> HoverContent {
        (&self.title, &self.detail).hover()
    }
}

impl Pass<'_> {
    fn project(&mut self, index: usize, at: usize, lease: &PublicationLease<'_>) -> Result<()> {
        self.state.missionary_hits.clear();
        let viewer = self.viewer;
        let host = self.state.host;
        let root = host.addr();
        let m = self.widgets.m;
        let query = match index {
            6 if self.state.selection.subjects => Query::ReligionWithSubjects,
            6 => Query::Religion,
            7 => {
                self.state.missions_page = Some(at);
                let from = Tag(m.u64(at + scripted::MISSIONS_FROM_COUNTRY)?);
                let prior = Tag(m.u64(at + scripted::MISSIONS_TARGET_COUNTRY)?);
                let target = self.state.selection.target.unwrap_or(if from == viewer && prior.valid() { prior } else { viewer });
                Query::Missions(MissionTarget::new(target))
            }
            8 => self.state.decisions.map_or(Query::Decisions, Query::BoundDecisions),
            10 if self.state.selection.subject_revolts => Query::StabilityWithSubjects,
            10 => Query::Stability,
            11 => Query::Military,
            _ => return Ok(()),
        };
        DEMANDS.request(host, lease.root(), demand(query)).map_err(|e| format!("page demand failed: {e:?}"))?;
        let mut target = viewer;
        if let Some(ResolvedDemand::Internal(snapshot)) = DEMANDS.read(&host, lease) {
            match (query, snapshot.as_ref()) {
                (Query::Religion | Query::ReligionWithSubjects, Snapshot::Religion(s)) => self.religion(root, s)?,
                (Query::Missions(_), Snapshot::Missions(s)) => {
                    let next = DisplayedMissions { target: s.target, signature: s.signature };
                    let replaced = self.state.missions.is_some_and(|old| old.replaced_by(next));
                    if replaced || self.state.missions.is_some_and(|old| old.target != s.target) {
                        self.state.bindings.clear();
                        tooltips::retire_host(host);
                    }
                    target = if replaced { viewer } else { s.target };
                    self.state.selection.target = None;
                    m.write(at + scripted::MISSIONS_FROM_COUNTRY, &viewer.0.to_le_bytes())?;
                    m.write(at + scripted::MISSIONS_TARGET_COUNTRY, &target.0.to_le_bytes())?;
                    if target == s.target {
                        self.missions(root, at, s)?;
                        self.state.missions = Some(next);
                    } else {
                        self.state.missions = None;
                        self.clear_missions(at)?;
                        DEMANDS
                            .request(host, lease.root(), demand(Query::Missions(MissionTarget::new(viewer))))
                            .map_err(|e| format!("viewer mission demand failed: {e:?}"))?;
                    }
                }
                (Query::Decisions | Query::BoundDecisions(_), Snapshot::Decisions(s)) => {
                    if self.state.decisions != Some(s.binding) {
                        self.state.bindings.clear();
                        self.state.decisions = Some(s.binding);
                        DEMANDS
                            .request(host, lease.root(), demand(Query::BoundDecisions(s.binding)))
                            .map_err(|e| format!("decision row demand failed: {e:?}"))?;
                    }
                    self.decisions(root, s)?;
                }
                (Query::Stability | Query::StabilityWithSubjects, Snapshot::Stability(s)) => self.stability(root, at, s)?,
                (Query::Military, Snapshot::Military(s)) => self.military(root, at, s)?,
                _ => return Err("unexpected country page result".into()),
            }
        } else if index == 7 {
            // Keep the displayed target while its replacement is pending.
            // A removed subject is rejected by the next simulation result.
            let prior = Tag(m.u64(at + scripted::MISSIONS_TARGET_COUNTRY)?);
            if m.u64(at + scripted::MISSIONS_FROM_COUNTRY)? == viewer.0 && prior.valid() {
                target = prior
            }
            m.write(at + scripted::MISSIONS_FROM_COUNTRY, &viewer.0.to_le_bytes())?;
            m.write(at + scripted::MISSIONS_TARGET_COUNTRY, &target.0.to_le_bytes())?;
        }
        self.widgets.refresh_scripted_host(root, viewer, target)?;
        self.sync()?;
        if !tooltips::publish_host(host, lease.sequence(), std::mem::take(&mut self.tips)) {
            return Err("country page tooltip capacity".into());
        }
        if self.widgets.changed.get() {
            panels::staged::bump_gui_reuse_epoch()
        }
        Ok(())
    }
    fn bind(&mut self, b: Button, action: Action) {
        self.bindings.insert(DisplayedObjectId::from_addr(b.0), action);
    }
    fn missionary_destination(&mut self, row: usize, province: ProvinceId) -> Result<()> {
        let owner = DisplayedObjectId::from_addr(row + GuiWindow::GUI);
        self.bindings.insert(owner, Action::Center(province));
        let hits = &mut self.state.missionary_hits;
        hits.insert(owner, owner);
        for name in [c"name", c"religion", c"unity", c"time"] {
            if let Some(label) = self.widgets.label(row, name)? {
                hits.insert(DisplayedObjectId::from_addr(label.0), owner);
            }
        }
        for name in [c"province_religion", c"missionary_progress", c"missionary_progress_frame"] {
            if let Some(icon) = self.widgets.icon(row, name)? {
                hits.insert(DisplayedObjectId::from_addr(icon.0), owner);
            }
        }
        Ok(())
    }
    fn sync(&mut self) -> Result<()> {
        let host = self.state.host;
        let root = self.state.context;
        let actor = self.viewer;
        self.state.bindings.sync(host, std::mem::take(&mut self.bindings), |button, action| match action {
            Action::Papacy => button.local(|m, idler| {
                panels::mechanics::toggle(m, idler.addr(), eu4_harmony_core_world::domain::mechanics::Window::Papacy)?;
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::Center(id) => button.local(move |m, idler| {
                crate::drawing::meshes::picking::center(m, idler.addr(), id)?;
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::LeaderLocation(id) => button.local(move |m, idler| {
                if let Some(id) = id {
                    panels::close_country_pages(m, idler.addr())?;
                    crate::drawing::meshes::picking::center(m, idler.addr(), id)?;
                    return Ok(ApplyOutcome::Rebuild);
                }
                Ok(ApplyOutcome::Handled)
            }),
            Action::HolySite(id) => button.local(move |m, idler| {
                panels::close_country_pages(m, idler.addr())?;
                crate::drawing::meshes::picking::center(m, idler.addr(), id)?;
                panels::with_active_lease(|lease| panels::provinces::select_province_on_gui(m, idler.addr(), lease.publication(), id))
                    .ok_or("missing province publication")??;
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::Cycle(targets) => ProvinceCycle::bind(button, targets),
            Action::ResolveRebel(resolve) => resolve.register(button, root, actor),
            Action::Recruit(request) => button.local(move |_, idler| panels::map_prompts::leader::open(idler, root, actor, request)),
            Action::Confirm(command, prompt) => button.confirm(root, actor, DomainCommand::Internal(command), prompt, None),
            Action::PickAncestor(pick) => {
                let Choice { title, detail: body, command } = *pick;
                let command = DomainCommand::Internal(command.ok_or("missing ancestor command")?);
                let prompt = ConfirmPrompt { title, body };
                button.local(move |m, idler| {
                    panels::map_prompts::confirm_domain(m, idler.addr(), root, actor, command.clone(), prompt.clone(), None)?;
                    let picker = VISITED.with_borrow_mut(|pages| {
                        let state = pages.get_mut(&6).filter(|s| s.host == host && s.context.same_context(&root))?;
                        state.selection.apply(Local::Back);
                        state.bindings.clear();
                        Some(state.ancestor_picker)
                    });
                    if let Some(window) = picker.filter(|w| *w != 0) {
                        WidgetPass::new(m, &panels::on_gui_thread).window(window, false)?;
                    }
                    Ok(ApplyOutcome::Rebuild)
                })
            }
            Action::Local(change) => button.local(move |_, _| {
                VISITED.with_borrow_mut(|current| {
                    if let Some(s) = current.values_mut().find(|s| s.visible && s.host == host) {
                        s.selection.apply(change)
                    }
                });
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::Diplomacy(tag) => button.local(move |m, _| {
                let idler = panels::gui_idler_addr();
                if idler != 0
                    && tag.normal()
                    && panels::with_interface_session(|p| p.countries().find_by_tag(tag).is_some_and(|c| !p.player().has_player || c.known_to_viewer), || false)
                        == Some(true)
                {
                    panels::open_diplomacy(m, idler, tag)?;
                }
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::Aspect(confirmation) => {
                let close = if confirmation.change.remove() { None } else { Some(rites::close_picker as fn(&Memory, usize)) };
                let command = Command::Aspect(Box::new(confirmation.change));
                button.confirm(root, actor, DomainCommand::Internal(command), confirmation.prompt, close)
            }
            Action::CoreAll(orders) => button.local(move |_, _| {
                submit_cores(root, actor, &orders)?;
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::Post(command) => button.command(actor, DomainCommand::Internal(command)),
        })
    }
    fn label(&mut self, root: usize, name: &CStr, text: &GameText) -> Result<()> {
        if let Some(label) = self.widgets.label(root, name)? {
            self.widgets.text(label, text.as_bytes())?;
        }
        Ok(())
    }
    fn icon_tip(&mut self, root: usize, name: &CStr, tip: &Tip) -> Result<()> {
        if let Some(icon) = self.widgets.icon(root, name)? {
            self.tips.tip(icon.0, tip);
        }
        Ok(())
    }
    fn label_tip(&mut self, root: usize, name: &CStr, tip: &Tip) -> Result<()> {
        if let Some(label) = self.widgets.label(root, name)? {
            self.tips.tip(label.0, tip);
        }
        Ok(())
    }
    fn command(&mut self, root: usize, name: &CStr, choice: &Choice) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            self.tips.tip(button.0, choice);
            self.widgets.enabled(button, choice.command.is_some())?;
            if let Some(command) = &choice.command {
                self.bind(button, Action::Post(command.clone()));
            }
        }
        Ok(())
    }
    fn local(&mut self, root: usize, name: &CStr, action: Local) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            self.widgets.enabled(button, true)?;
            self.bind(button, Action::Local(action));
        }
        Ok(())
    }
    fn window(&mut self, root: usize, name: &[u8], show: bool) -> Result<usize> {
        let window = self.widgets.subwindow(root, name)?;
        self.widgets.window(window, show)?;
        Ok(if show { window } else { 0 })
    }
    fn list<T: RowKey>(
        &mut self,
        window: usize,
        name: &[u8],
        template: &[u8],
        rows: &[T],
        mut draw: impl FnMut(&mut Self, usize, &T) -> Result<()>,
    ) -> Result<()> {
        if window == 0 {
            return Ok(());
        }
        let addr = self.widgets.listbox(window, name)?;
        let Some(list) = GuiListBox::from_addr(addr) else { return Ok(()) };
        let manager = GuiManager::current(self.widgets.m)?.ok_or("missing GUI manager")?;
        let view = self.state.lists.entry(addr).or_insert_with(|| ManagedList::new(list));
        let keys: Vec<_> = rows.iter().map(RowKey::key).collect();
        let roots: Vec<_> = view.update(&self.widgets, manager, template, &keys)?.iter().map(|row| row.root.addr()).collect();
        for (root, row) in roots.into_iter().zip(rows) {
            draw(self, root, row)?
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct ProvinceCycle(std::cell::Cell<usize>);

impl ProvinceCycle {
    // The binding survives an equal projection. A different target
    // list replaces it, retiring both the old press and its cursor.
    pub(super) fn bind(button: panels::bindings::Button, targets: std::rc::Rc<[ProvinceId]>) -> Result<panels::bindings::Registration> {
        let cycle = Self::default();
        button.local(move |m, idler| {
            if cycle.advance(&targets, |id| crate::drawing::meshes::picking::center(m, idler.addr(), id))? {
                Ok(ApplyOutcome::Rebuild)
            } else {
                Ok(ApplyOutcome::Handled)
            }
        })
    }

    fn advance(&self, targets: &[ProvinceId], center: impl FnOnce(ProvinceId) -> Result<()>) -> Result<bool> {
        if let Some(&id) = targets.get(self.0.get()) {
            center(id)?;
            self.0.set((self.0.get() + 1) % targets.len());
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_binding_cycles_its_own_targets_and_retries_failed_focus() {
        let ids = [12, 34].map(|v| ProvinceId::new(v).unwrap());
        let cycle = ProvinceCycle::default();
        assert!(!cycle.advance(&[], |_| unreachable!()).unwrap());
        assert!(cycle.advance(&ids, |_| Err("no camera".into())).is_err());
        let mut focused = Vec::new();
        for _ in 0..3 {
            assert!(cycle
                .advance(&ids, |id| {
                    focused.push(id.get());
                    Ok(())
                })
                .unwrap());
        }
        assert!(ProvinceCycle::default()
            .advance(&ids, |id| {
                focused.push(id.get());
                Ok(())
            })
            .unwrap());
        assert_eq!(focused, [12, 34, 12, 12]);
    }

    #[test]
    fn a_held_missionary_row_cannot_follow_a_reordered_list() {
        use panels::{test_publication_lock, world_executor, PanelPress, PanelTarget, SessionId, Viewer};
        let _guard = test_publication_lock();
        let bus = world_executor();
        let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let host = HostWindowId::from_addr(1);
        let row = DisplayedObjectId::from_addr(2);
        let name = DisplayedObjectId::from_addr(3);
        let send = DisplayedObjectId::from_addr(4);
        let mut state = State::new(Memory { base: 0 }, context, host);
        state.visible = true;
        state.missionary_hits = BTreeMap::from([(name, row), (row, row)]);
        let bind = |state: &mut State, id| {
            let wanted = BTreeMap::from([(row, Action::Center(ProvinceId::new(id).unwrap()))]);
            state.bindings.sync(host, wanted, |button, _| button.local(|_, _| Ok(ApplyOutcome::Handled))).unwrap();
        };
        bind(&mut state, 1);
        VISITED.with_borrow_mut(|pages| pages.insert(6, state));
        assert_eq!(missionary_hit(send), None);
        let held = PanelPress::capture(missionary_hit(name).unwrap(), false).unwrap();
        let PanelTarget::Missionary(stamp) = held.target else { panic!() };
        for province in [1, 183] {
            VISITED.with_borrow_mut(|pages| bind(pages.get_mut(&6).unwrap(), province));
            assert_eq!(bus.validate_press(stamp, panels::actions::published(row).unwrap().lifetime()), province == 1);
        }
        VISITED.with_borrow_mut(|pages| pages.remove(&6));
        assert_eq!(missionary_hit(name), None);
    }
    #[test]
    fn core_all_refuses_the_whole_batch_with_one_slot_left() {
        use crate::drawing::publication::*;
        let _guard = panels::test_publication_lock();
        let actor = Tag(0x0100_0001_0041_5246);
        let bus = world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        let slots = bus.saturate_events();
        bus.release_events(1);
        let orders = [b"1", b"2"].map(|key| Command::Written(GameText::from_bytes(key).unwrap()));
        assert!(submit_cores(root, actor, &orders).is_err());
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        bus.release_events(slots - 1);
        submit_cores(root, actor, &orders).unwrap();
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered inputs") };
        assert_eq!(task.inputs.len(), orders.len());
        for (input, order) in task.inputs.iter().zip(orders) {
            assert!(
                matches!(&input.payload, InputPayload::Command { command: OrderedCommand::Domain {actor: Some(tag),command: DomainCommand::Internal(actual)}, .. } if *tag == actor && actual == &order)
            );
        }
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });
    }

    #[test]
    fn empty_pairs_leave_definition_tooltips_reachable_and_delayed_text_survives() {
        use crate::drawing::publication::{world_executor, SessionId, Viewer};
        use eu4_harmony_core_native::test_image::Image;
        let image = Image::new();
        let m = image.memory();
        let _guard = panels::test_publication_lock();
        let viewer = Tag(0x0100_0001_0041_5246);
        let bus = world_executor();
        let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(viewer)).unwrap().root();
        let mut state = State::new(*m, context, HostWindowId::from_addr(1));
        let mut pass = Pass { widgets: WidgetPass::new(m, &|| true), idler: 0, viewer, state: &mut state, bindings: BTreeMap::new(), tips: BTreeMap::new() };
        pass.tips.tip(1, &Choice::default());
        pass.tips.tip(2, &Tip::default());
        assert!(pass.tips.is_empty());
        let delayed = GameText::from_bytes(b"\xa7G1\xa7!").unwrap();
        pass.tips.tip(2, &Tip::new(GameText::empty(), delayed.clone()));
        pass.tips.tip(2, &Tip::default());
        assert_eq!(pass.tips[&DisplayedObjectId::from_addr(2)].delayed, delayed);
    }

    #[test]
    fn reopening_missions_reads_the_same_publication_until_the_host_dies() {
        mission_projection(false);
    }

    #[test]
    fn replacing_subject_missions_resets_the_target_before_scripted_controls() {
        mission_projection(true);
    }

    fn mission_projection(replace: bool) {
        use crate::drawing::publication::{world_executor, Revision, SessionId, Viewer};
        use eu4_harmony_core_native::test_image::{Image, Object};
        use eu4_harmony_core_world::domain::internal::Tree;
        const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
        extern "C" fn refresh(host: usize, viewer: usize, target: usize, _: usize) -> usize {
            unsafe {
                *((host + 8) as *mut usize) = viewer;
                *((host + 16) as *mut usize) = target;
            }
            0
        }
        extern "C" fn empty(_: usize, _: usize) -> usize {
            0
        }
        let image = Image::new();
        let m = image.memory();
        let _guard = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        image.function(scripted::UPDATE_SCRIPTED_WINDOW.rva(), refresh as *const ());
        let root = Object::new(0x400)
            .points_to(
                0,
                Object::new(0x200)
                    .u64(GuiWindow::FIND_TEXT, empty as *const () as usize as u64)
                    .u64(GuiWindow::FIND_OVERLAPPING_BOX, empty as *const () as usize as u64),
            )
            .u8(GuiWindow::OPEN, 1);
        let page = Object::new(0x300).u64(0, m.at(PAGES[1].class) as u64).u64(panels::ROOT, root.at() as u64);
        let mut slots = [0; 14];
        slots[7] = page.at() as u64;
        let idler = Object::new(0x1300).vector(panels::FIRST, &slots);
        let bus = world_executor();
        let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
        let host = HostWindowId::from_addr(root.at());
        let query = demand(Query::Missions(MissionTarget::new(ACTOR)));
        let binding = DEMANDS.request(host, context, query.clone()).unwrap();
        bus.publish_initial(Revision::new(1), |b| {
            b.insert_demand(
                query.clone(),
                ResolvedDemand::Internal(Box::new(Snapshot::Missions(Tree {
                    title: GameText::empty(),
                    signature: Default::default(),
                    target: ACTOR,
                    countries: Box::default(),
                    nodes: Box::default(),
                    empty_cells: Box::default(),
                }))),
            )
        })
        .unwrap();
        let lease = bus.acquire().unwrap();
        for open in [true, false, true] {
            root.set(GuiWindow::OPEN, &[open as u8]);
            root.set(8, &[0; 16]);
            assert!(reproject(m, idler.at(), &lease, &|| true));
            assert_eq!(DEMANDS.request(host, context, query.clone()), Ok(binding));
            assert!(DEMANDS.read(&host, &lease).is_some());
            assert_eq!(VISITED.with_borrow(|pages| pages[&7].visible), open);
            for offset in [8, 16] {
                assert_eq!(m.u64(root.at() + offset).unwrap(), if open { ACTOR.0 } else { 0 });
            }
        }
        if replace {
            drop(lease);
            let subject = Tag(0x0100_0002_0047_4e45);
            let selected = demand(Query::Missions(MissionTarget::new(subject)));
            VISITED.with_borrow_mut(|pages| pages.get_mut(&7).unwrap().selection.apply(Local::Country(subject)));
            DEMANDS.request(host, context, selected.clone()).unwrap();
            for (revision, signature, expected) in [(2, 7, subject), (3, 7, subject), (4, 8, ACTOR)] {
                bus.publish_initial(Revision::new(revision), |b| {
                    b.insert_demand(
                        selected.clone(),
                        ResolvedDemand::Internal(Box::new(Snapshot::Missions(Tree {
                            title: GameText::empty(),
                            target: subject,
                            signature: MissionSignature(signature),
                            countries: Box::default(),
                            nodes: Box::default(),
                            empty_cells: Box::default(),
                        }))),
                    )
                })
                .unwrap();
                let current = bus.acquire().unwrap();
                assert!(reproject(m, idler.at(), &current, &|| true));
                assert_eq!(m.u64(page.at() + scripted::MISSIONS_TARGET_COUNTRY).unwrap(), expected.0);
                assert_eq!(m.u64(root.at() + 16).unwrap(), expected.0);
            }
            reset();
            return;
        }
        root.set(GuiWindow::DEAD, &[1]);
        assert!(reproject(m, idler.at(), &lease, &|| true));
        assert!(DEMANDS.read(&host, &lease).is_none());
        assert!(VISITED.with_borrow(BTreeMap::is_empty));
    }
    #[test]
    fn pages_and_distinct_mission_targets_never_alias() {
        let keys = [
            Query::Empty,
            Query::Religion,
            Query::ReligionWithSubjects,
            Query::Decisions,
            Query::Military,
            Query::Stability,
            Query::StabilityWithSubjects,
            Query::Missions(MissionTarget::new(Tag(1))),
            Query::Missions(MissionTarget::new(Tag(2))),
        ];
        assert_eq!(keys.into_iter().map(demand).collect::<std::collections::BTreeSet<_>>().len(), keys.len());
    }
    #[test]
    fn filters_do_not_change_the_selected_country_or_close_the_picker() {
        let mut state = Selection::default();
        state.apply(Local::Country(Tag(4)));
        state.apply(Local::Units(2));
        state.apply(Local::Outdated);
        state.apply(Local::Subjects);
        assert!(state.subjects && state.outdated);
        assert_eq!(state.popup, Some(Local::Units(2)));
        state.apply(Local::Subjects);
        state.apply(Local::Outdated);
        assert!(!state.subjects && !state.outdated);
        assert_eq!(state.target, Some(Tag(4)));
    }
    #[test]
    fn leader_sort_always_starts_with_fire_and_repeats_without_reversing() {
        let mut state = Selection::default();
        assert_eq!(state.leader_sort, 0);
        state.apply(Local::Units(1));
        state.apply(Local::SortLeader(3));
        state.apply(Local::SortLeader(3));
        assert_eq!(state.leader_sort, 3);
        assert_eq!(state.popup, Some(Local::Units(1)));
        assert!(!state.reversed);
    }

    #[test]
    fn navigation_toggles_one_popup_without_changing_sort() {
        let mut state = Selection::default();
        assert_eq!(state.sort, Some(Local::SortTime));
        assert!(state.subject_revolts);
        state.apply(Local::SortName);
        assert!(!state.reversed);
        state.apply(Local::SortName);
        assert!(state.reversed);
        state.apply(Local::Rite(Rite::Convert));
        state.apply(Local::Rite(Rite::Secondary));
        assert_eq!(state.popup, Some(Local::Rite(Rite::Secondary)));
        state.apply(Local::Back);
        assert_eq!(state.popup, None);
        assert!(state.reversed);
        state.apply(Local::SortReligion);
        assert!(!state.reversed);
        state.apply(Local::Rebel(12));
        state.apply(Local::Rebel(13));
        assert_eq!(state.popup, Some(Local::Rebel(13)));
        state.apply(Local::Rebel(13));
        assert_eq!(state.popup, None);
        state.apply(Local::Country(Tag(7)));
        assert_eq!(state.target, Some(Tag(7)));
    }
}
