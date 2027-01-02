//! Project the selected page from a single pinned publication.
mod ancestors;
mod decisions;
mod grid;
mod hooks;
mod military;
mod missions;
mod rebels;
mod religion;
mod rites;
mod shinto;
mod stability;
#[cfg(test)]
mod tests;
mod view;

use super::{
    self as panels,
    actions::ApplyOutcome,
    page_demand::PageDemands,
    reconciler::*,
    scripted,
    widgets::{Button, WidgetPass},
    DisplayedObjectId, DomainCommand, HostWindowId, IdlerId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
#[cfg(test)]
use crate::host::PanelBus as _;
use crate::publication::{DemandKey, DemandScope, PureOperation};
use crate::reconciler::Visibility::{Element, RowScripted, Scripted};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::economy::GameText;
use eu4_harmony_core_domain::internal::{Choice, Command, Conversion, Entry, MissionSignature, MissionTarget, Query, Rite, Snapshot, Tip};
use eu4_harmony_core_domain::{ConfirmPrompt, ProvinceId};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiButton, GuiListBox, GuiManager, GuiWindow},
    points::Point,
};
pub(super) use military::move_label;
use missions::reset_missions_target;
pub(super) use missions::{leave_missions, reset_missions_page};
use std::{cell::RefCell, collections::BTreeMap, ffi::CStr};
use view::{choice, choice_closing, click};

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
    points.extend(view::points());
    points.extend(grid::points());
    points.extend(missions::points());
    points.extend(decisions::points());
    points.extend(military::points());
    points.extend(religion::points());
    points.extend(stability::points());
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
enum MissionaryColumn {
    Name,
    Religion,
    Time,
    Unity,
    Mission,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Local {
    Units(usize),
    Outdated,
    Rite(Rite),
    JewishAspect(usize),
    SortCores(stability::CoreColumn),
    Country(Tag),
    Policies,
    Doctrine,
    Overextension,
    Rebel(u64),
    Back,
    SortMissionaries(MissionaryColumn),
    SortLeader(usize),
    Subjects,
    SubjectRevolts,
}
#[derive(Clone, Copy)]
struct Selection {
    core_sort: TableSort<stability::CoreColumn>,
    core_ties: stability::CoreTies,
    popup: Subpanel<Local>,
    missionary_sort: TableSort<MissionaryColumn>,
    leader_sort: TableSort<usize>,
    outdated: bool,
    subjects: bool,
    subject_revolts: bool,
    target: Option<Tag>,
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            popup: Subpanel::Closed,
            core_sort: TableSort::new(stability::CoreColumn::Province, false),
            core_ties: Default::default(),
            missionary_sort: TableSort::new(MissionaryColumn::Time, false),
            leader_sort: TableSort::new(0, true),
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
            Local::SortCores(column) => self.core_ties.select(&mut self.core_sort, column),
            Local::Country(t) => self.target = Some(t),
            Local::Back => self.popup.close(),
            Local::Outdated => self.outdated = !self.outdated,
            Local::Subjects => self.subjects = !self.subjects,
            Local::SubjectRevolts => self.subject_revolts = !self.subject_revolts,
            Local::SortLeader(skill) => self.leader_sort = TableSort::new(skill, true),
            Local::SortMissionaries(column) => self.missionary_sort.toggle(column, |_| false),
            _ => self.popup.toggle(change),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AfterConfirm {
    ClosePopup,
}

#[derive(PartialEq, Eq, Clone)]
enum Action {
    Local(Local),
    Papacy,
    Center(ProvinceId),
    LeaderLocation(Option<ProvinceId>),
    HolySite(ProvinceId),
    Highlight(std::rc::Rc<[ProvinceId]>),
    PickAncestor(Box<Choice>),
    PickTeaching(Command, ConfirmPrompt),
    Recruit(panels::map_prompts::leader::Request),
    Confirm(Command, ConfirmPrompt, Option<AfterConfirm>),
    ResolveRebel(rebels::Resolve),
    Diplomacy(Tag),
    Post(Command),
    Aspect(Box<eu4_harmony_core_domain::internal::aspects::Confirmation>),
    CoreAll(std::rc::Rc<[Command]>),
}

fn close_popup(_: &Memory, _: usize) {
    VISITED.with_borrow_mut(|pages| {
        for state in pages.values_mut() {
            if state.visible && state.selection.popup.current().is_some() {
                state.selection.apply(Local::Back);
                state.canvas.clear_bindings();
                panels::pass::invalidate_projection();
                crate::host().bump_gui_reuse_epoch();
            }
        }
    });
}
fn submit_cores(root: PublicationRoot, actor: Tag, orders: &[Command]) -> Result<()> {
    use crate::publication::{panel_bus, InputPayload, OrderedCommand, OrderedInput, MAX_ORDERED_INPUTS};
    if orders.is_empty() || orders.len() > MAX_ORDERED_INPUTS || panels::GuiInputs::has_pending() {
        return Err("core batch refused".into());
    }
    let bus = panel_bus();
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

struct Faith {
    bottom_open: bool,
    teaching_picker: usize,
    ancestor_picker: usize,
    church_template: Option<rites::Template>,
}

struct State {
    canvas: HostReconciler<Action>,
    visible: bool,
    hid_country_tabs: bool,
    faith: Faith,
    missions_page: Option<usize>,
    missions: Option<DisplayedMissions>,
    decisions: Option<eu4_harmony_core_domain::internal::decisions::Binding>,
    military_page: Option<usize>,
    memory: Memory,
    context: PublicationRoot,
    host: HostWindowId,
    selection: Selection,
    grid: missions::Grid,
}
impl State {
    fn new(memory: Memory, context: PublicationRoot, host: HostWindowId) -> Self {
        let mut canvas = HostReconciler::default();
        canvas.attach(&memory, host, context);
        Self {
            visible: false,
            hid_country_tabs: false,
            faith: Faith { bottom_open: true, teaching_picker: 0, ancestor_picker: 0, church_template: None },
            missions_page: None,
            missions: None,
            decisions: None,
            military_page: None,
            memory,
            context,
            host,
            selection: Default::default(),
            canvas,
            grid: Default::default(),
        }
    }
    fn switch_viewer(&mut self, context: PublicationRoot) {
        if !self.context.same_context(&context) {
            DEMANDS.remove(&self.host);
            self.hide(true);
            self.canvas.attach(&self.memory, self.host, context);
            self.context = context;
            self.selection = Selection::default();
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
        if self.decisions.take().is_some() {
            if panels::any_country_page_open() {
                let _ = DEMANDS.request(self.host, self.context, demand(Query::Decisions));
            } else {
                DEMANDS.remove(&self.host);
            }
        }
        self.selection.popup.close();
        if self.missions_page.is_some() {
            self.selection.target = None;
            self.missions = None;
            if panels::any_country_page_open() {
                if let Some(viewer) = self.context.viewer.acting_country() {
                    let _ = DEMANDS.request(self.host, self.context, demand(Query::Missions(MissionTarget::new(viewer))));
                }
            }
        }
        self.canvas.hide(&self.memory, live && panels::on_gui_thread());
        let m = &self.memory;
        if live && panels::on_gui_thread() {
            if let Some(page) = self.missions_page.take() {
                reset_missions_target(m, page, self.host, self.context.viewer.acting_country());
            }
            if let Some(page) = self.military_page.take() {
                military::close_pickers(m, page, self.host);
            }
            for picker in [self.faith.teaching_picker, self.faith.ancestor_picker] {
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
        let live = live && panels::on_gui_thread();
        self.canvas.retire(m, live);
        if live {
            grid::release_picker(m, self.faith.teaching_picker);
            grid::release_picker(m, self.faith.ancestor_picker);
        }
    }
}
pub(super) fn reset() {
    for mut old in VISITED.take().into_values() {
        old.forget(old.memory.u8(old.host.addr() + GuiWindow::DEAD) == Ok(0))
    }
    DEMANDS.reset();
}

pub fn open_naval_doctrine(m: &Memory, idler: usize) -> Result<()> {
    open_popup(m, idler, 11, Local::Doctrine)
}

pub fn open_overextension(m: &Memory, idler: usize) -> Result<()> {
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
    } else {
        state.switch_viewer(context);
    }
    state.selection.popup = Subpanel::Open(popup);
    VISITED.with_borrow_mut(|pages| pages.insert(index, state));
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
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
        let row = state.canvas.row_hit(owner)?;
        matches!(state.canvas.intent(row), Some(Action::Center(_))).then_some(row)
    })
}

fn live_page(m: &Memory, idler: usize, index: usize) -> Option<(usize, usize)> {
    let page = PAGES.iter().find(|p| p.index == index)?;
    let first = panels::pages(m, idler).ok()?;
    let at = m.ptr(first + 8 * page.index).ok()?;
    if at == 0 || m.ptr(at).ok() != Some(m.at(page.class)) {
        return None;
    }
    let root = m.ptr(at + panels::ROOT).ok()?;
    (root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0)).then_some((at, root))
}

pub(super) fn ensure_demand(m: &Memory, idler: usize, index: usize, context: PublicationRoot) -> Result<bool> {
    let Some((at, root)) = live_page(m, idler, index) else { return Ok(false) };
    let Some(viewer) = context.viewer.acting_country() else { return Ok(false) };
    let host = HostWindowId::from_addr(root);
    let query = VISITED.with_borrow(|pages| {
        let existing = pages.get(&index).filter(|s| s.host == host && s.context.same_context(&context));
        match index {
            6 if existing.is_some_and(|s| s.selection.subjects) => Ok::<_, String>(Query::ReligionWithSubjects),
            6 => Ok(Query::Religion),
            7 => {
                let from = Tag(m.u64(at + scripted::MISSIONS_FROM_COUNTRY)?);
                let prior = Tag(m.u64(at + scripted::MISSIONS_TARGET_COUNTRY)?);
                let target = existing.and_then(|s| s.selection.target).unwrap_or(if from == viewer && prior.valid() { prior } else { viewer });
                Ok(Query::Missions(MissionTarget::new(target)))
            }
            8 => Ok(existing.and_then(|s| s.decisions).map_or(Query::Decisions, Query::BoundDecisions)),
            10 if existing.is_some_and(|s| s.selection.subject_revolts) => Ok(Query::StabilityWithSubjects),
            10 => Ok(Query::Stability),
            11 => Ok(Query::Military),
            _ => unreachable!(),
        }
    })?;
    DEMANDS.request(host, context, demand(query)).map_err(|e| format!("page demand failed: {e:?}"))?;
    let awaiting = panels::with_active_lease(|l| DEMANDS.awaiting_publication(&host, l))
        .or_else(|| crate::host().acquire().filter(|l| !l.is_revoked()).map(|l| DEMANDS.awaiting_publication(&host, l.as_ref())))
        .unwrap_or(true);
    if awaiting {
        panels::note_world_dirty(context.revision.next());
    }
    Ok(true)
}

pub(super) fn ready_to_reveal(m: &Memory, idler: usize, index: usize, lease: &PublicationLease<'_>) -> bool {
    let Some((_, root)) = live_page(m, idler, index) else { return true };
    DEMANDS.ready_to_reveal(&HostWindowId::from_addr(root), lease)
}

pub(super) fn freeze_bindings(index: usize) {
    VISITED.with_borrow_mut(|pages| {
        if let Some(state) = pages.get_mut(&index) {
            state.canvas.clear_bindings();
        }
    });
}

pub(super) fn retire_demands() {
    DEMANDS.reset();
    VISITED.with_borrow_mut(|pages| {
        for state in pages.values_mut() {
            state.decisions = None;
        }
    });
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return valid();
    }
    let first = panels::pages(m, idler).unwrap_or(0);
    let pending_target = panels::pending_country_page(idler);
    let mut success = true;
    for page in &PAGES {
        if !valid() {
            return false;
        }
        let at = if first == 0 { 0 } else { m.ptr(first + 8 * page.index).unwrap_or(0) };
        let root = if at != 0 && m.ptr(at) == Ok(m.at(page.class)) { m.ptr(at + panels::ROOT).unwrap_or(0) } else { 0 };
        let live = root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0);
        let is_open = live && panels::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1));
        if is_open && pending_target.is_some_and(|target| target != page.index) {
            freeze_bindings(page.index);
            continue;
        }
        if !is_open && pending_target == Some(page.index) {
            continue;
        }
        let mut previous = VISITED.with_borrow_mut(|pages| pages.remove(&page.index));
        if let Some(old) = previous.as_mut() {
            if live && old.host.addr() == root {
                old.switch_viewer(lease.root());
            } else {
                old.forget(false);
                previous = None;
            }
        }
        let viewer = lease.root().viewer.acting_country().filter(|_| live && panels::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)));
        let host = HostWindowId::from_addr(root);
        let mut state = if let Some(viewer) = viewer {
            let mut state = previous.unwrap_or_else(|| State::new(*m, lease.root(), host));
            state.visible = true;
            let current = || valid() && m.ptr(at) == Ok(m.at(page.class)) && m.ptr(at + panels::ROOT) == Ok(root) && m.u8(root + GuiWindow::DEAD) == Ok(0);
            let w = WidgetPass::new(m, &current);
            let result = state.project(&w, IdlerId::from_addr(idler), viewer, page.index, at, lease);
            if !current() {
                // Cancellation does not destroy the host. Keep its native rows
                // reachable for the next pass or an orderly retirement.
                state.canvas.discard();
                VISITED.with_borrow_mut(|pages| pages.insert(page.index, state));
                return false;
            }
            if let Err(error) = result {
                if valid() && !lease.is_revoked() {
                    panels::projection::log_domain_failure("internal", Some(lease.root()), error);
                }
                state.hide(true);
                success = false;
            }
            state
        } else if let Some(mut state) = previous {
            state.hide(true);
            state
        } else {
            continue;
        };
        let canceled = !valid();
        if canceled {
            state.canvas.discard();
        }
        VISITED.with_borrow_mut(|pages| pages.insert(page.index, state));
        if canceled {
            return false;
        }
    }
    success && valid()
}

type View<'a, 'm> = Scope<'a, 'm, Action>;
impl State {
    fn project(&mut self, w: &WidgetPass, idler: IdlerId, viewer: Tag, index: usize, at: usize, lease: &PublicationLease<'_>) -> Result<()> {
        let host = self.host;
        let m = w.m;
        let query = match index {
            6 if self.selection.subjects => Query::ReligionWithSubjects,
            6 => Query::Religion,
            7 => {
                self.missions_page = Some(at);
                let from = Tag(m.u64(at + scripted::MISSIONS_FROM_COUNTRY)?);
                let prior = Tag(m.u64(at + scripted::MISSIONS_TARGET_COUNTRY)?);
                let target = self.selection.target.unwrap_or(if from == viewer && prior.valid() { prior } else { viewer });
                Query::Missions(MissionTarget::new(target))
            }
            8 => self.decisions.map_or(Query::Decisions, Query::BoundDecisions),
            10 if self.selection.subject_revolts => Query::StabilityWithSubjects,
            10 => Query::Stability,
            11 => Query::Military,
            _ => return Ok(()),
        };
        DEMANDS.request(host, lease.root(), demand(query)).map_err(|e| format!("page demand failed: {e:?}"))?;
        let mut target = viewer;
        if let Some(ResolvedDemand::Internal(snapshot)) = DEMANDS.read(&host, lease) {
            match (query, snapshot.as_ref()) {
                (Query::Religion | Query::ReligionWithSubjects, Snapshot::Religion(s)) => {
                    self.canvas.begin_pass(w, idler)?.religion(s, &mut self.selection, &mut self.faith)?
                }
                (Query::Missions(_), Snapshot::Missions(s)) => {
                    let next = DisplayedMissions { target: s.target, signature: s.signature };
                    let replaced = self.missions.is_some_and(|old| old.replaced_by(next));
                    if replaced || self.missions.is_some_and(|old| old.target != s.target) {
                        self.canvas.discard();
                    }
                    target = if replaced { viewer } else { s.target };
                    self.selection.target = None;
                    m.write(at + scripted::MISSIONS_FROM_COUNTRY, &viewer.0.to_le_bytes())?;
                    m.write(at + scripted::MISSIONS_TARGET_COUNTRY, &target.0.to_le_bytes())?;
                    if target == s.target {
                        self.canvas.begin_pass(w, idler)?.missions(at, s, &mut self.grid)?;
                        self.missions = Some(next);
                    } else {
                        self.missions = None;
                        self.grid.clear(w, at)?;
                        self.canvas.discard();
                        DEMANDS
                            .request(host, lease.root(), demand(Query::Missions(MissionTarget::new(viewer))))
                            .map_err(|e| format!("viewer mission demand failed: {e:?}"))?;
                    }
                }
                (Query::Decisions | Query::BoundDecisions(_), Snapshot::Decisions(s)) => {
                    if self.decisions != Some(s.binding) {
                        self.canvas.clear_bindings();
                        self.decisions = Some(s.binding);
                        DEMANDS
                            .request(host, lease.root(), demand(Query::BoundDecisions(s.binding)))
                            .map_err(|e| format!("decision row demand failed: {e:?}"))?;
                    }

                    let open = self.selection.popup.is_open(Local::Policies);
                    self.country_tabs(w, idler.addr(), open)?;
                    self.canvas.begin_pass(w, idler)?.decisions(s, open)?;
                }
                (Query::Stability | Query::StabilityWithSubjects, Snapshot::Stability(s)) => {
                    self.canvas.begin_pass(w, idler)?.stability(at, s, &mut self.selection, viewer)?
                }
                (Query::Military, Snapshot::Military(s)) => {
                    self.military_page = Some(at);
                    self.canvas.begin_pass(w, idler)?.military(at, s, self.selection)?;
                }
                _ => return Err("unexpected country page result".into()),
            }
        } else {
            self.canvas.discard();
            if index == 7 {
                // Keep the displayed target while its replacement is pending.
                // A removed subject is rejected by the next simulation result.
                let prior = Tag(m.u64(at + scripted::MISSIONS_TARGET_COUNTRY)?);
                if m.u64(at + scripted::MISSIONS_FROM_COUNTRY)? == viewer.0 && prior.valid() {
                    target = prior
                }
                m.write(at + scripted::MISSIONS_FROM_COUNTRY, &viewer.0.to_le_bytes())?;
                m.write(at + scripted::MISSIONS_TARGET_COUNTRY, &target.0.to_le_bytes())?;
            }
        }
        let root = self.context;
        let actor = viewer;
        self.canvas.commit_target(w, viewer, target, Some(lease.sequence()), move |button, action| match action {
            Action::Papacy => button.local(|m, idler| {
                panels::mechanics::toggle(m, idler.addr(), eu4_harmony_core_domain::mechanics::Window::Papacy)?;
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::Center(id) => button.local(move |m, idler| {
                crate::host().center(m, idler.addr(), id)?;
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::LeaderLocation(id) => button.local(move |m, idler| {
                if let Some(id) = id {
                    panels::close_country_pages(m, idler.addr())?;
                    crate::host().center(m, idler.addr(), id)?;
                    return Ok(ApplyOutcome::Rebuild);
                }
                Ok(ApplyOutcome::Handled)
            }),
            Action::HolySite(id) => button.local(move |m, idler| {
                panels::close_country_pages(m, idler.addr())?;
                crate::host().center(m, idler.addr(), id)?;
                panels::with_active_lease(|lease| panels::provinces::select_province_on_gui(m, idler.addr(), lease.publication(), id))
                    .ok_or("missing province publication")??;
                Ok(ApplyOutcome::Rebuild)
            }),
            Action::Highlight(targets) => FocusTargets::bind(button, targets),
            Action::ResolveRebel(resolve) => resolve.register(button, root, actor),
            Action::Recruit(request) => button.local(move |_, idler| panels::map_prompts::leader::open(idler, root, actor, request)),
            Action::Confirm(command, prompt, after) => {
                let close = after.map(|AfterConfirm::ClosePopup| close_popup as fn(&Memory, usize));
                button.confirm(root, actor, DomainCommand::Internal(command), prompt, close)
            }
            Action::PickTeaching(command, prompt) => {
                let command = DomainCommand::Internal(command);
                button.local(move |m, idler| {
                    panels::map_prompts::confirm_domain(m, idler.addr(), root, actor, command.clone(), prompt.clone(), None)?;
                    let picker = VISITED.with_borrow_mut(|pages| {
                        let state = pages.get_mut(&6).filter(|s| s.host == host && s.context.same_context(&root))?;
                        state.selection.apply(Local::Back);
                        state.canvas.clear_bindings();
                        Some(state.faith.teaching_picker)
                    });
                    if let Some(window) = picker.filter(|w| *w != 0) {
                        WidgetPass::new(m, &panels::on_gui_thread).window(window, false)?;
                    }
                    Ok(ApplyOutcome::Rebuild)
                })
            }
            Action::PickAncestor(pick) => {
                let Choice { title, detail: body, command, .. } = *pick;
                let command = DomainCommand::Internal(command.ok_or("missing ancestor command")?);
                let prompt = ConfirmPrompt::country_message(title, body);
                button.local(move |m, idler| {
                    panels::map_prompts::confirm_domain(m, idler.addr(), root, actor, command.clone(), prompt.clone(), None)?;
                    let picker = VISITED.with_borrow_mut(|pages| {
                        let state = pages.get_mut(&6).filter(|s| s.host == host && s.context.same_context(&root))?;
                        state.selection.apply(Local::Back);
                        state.canvas.clear_bindings();
                        Some(state.faith.ancestor_picker)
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
        })?;
        if w.changed.get() {
            crate::host().bump_gui_reuse_epoch()
        }
        Ok(())
    }
}
pub(super) struct FocusTargets;

impl FocusTargets {
    pub(super) fn bind(button: panels::bindings::Button, targets: std::rc::Rc<[ProvinceId]>) -> Result<panels::bindings::Registration> {
        button.local(move |m, idler| {
            if Self::apply(&targets, |ids| crate::host().highlight_provinces(m, idler.addr(), ids))? {
                Ok(ApplyOutcome::Rebuild)
            } else {
                Ok(ApplyOutcome::Handled)
            }
        })
    }

    fn apply(targets: &[ProvinceId], highlight: impl FnOnce(&[ProvinceId]) -> Result<()>) -> Result<bool> {
        if targets.is_empty() {
            return Ok(false);
        }
        highlight(targets)?;
        Ok(true)
    }
}
