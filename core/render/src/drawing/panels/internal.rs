//! Project the selected page from a single pinned publication.
mod controls;
mod grid;
mod hooks;
mod rites;
use super::{
    self as panels,
    actions::ApplyOutcome,
    lists::{self, ManagedList},
    local_actions::{self, PublishedLocalAction},
    page_demand::PageDemands,
    scripted, tooltips,
    widgets::{Button, FrameTarget, WidgetPass},
    DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot, PublishedReceiver, ResolvedDemand, Tag,
};
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiListBox, GuiManager, GuiWindow},
    points::Point,
};
use eu4_harmony_core_world::domain::internal::{Choice, Command, Conversion, Entry, MissionTarget, Query, Rite, Snapshot};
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
    points
}

static DEMANDS: PageDemands = PageDemands::new();
thread_local! {
    static ACTIVE:RefCell<Option<State>>=const{RefCell::new(None)};
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Local {
    Units(usize),
    Outdated,
    Rite(Rite),
    Country(Tag),
    Policies,
    Doctrine,
    Overextension,
    Rebel(u64),
    Back,
    SortName,
    SortReligion,
    SortMission,
    Subjects,
}
#[derive(Default, Clone, Copy)]
struct Selection {
    popup: Option<Local>,
    sort: Option<Local>,
    reversed: bool,
    outdated: bool,
    subjects: bool,
    target: Option<Tag>,
}
impl Selection {
    fn apply(&mut self, change: Local) {
        match change {
            Local::Country(t) => self.target = Some(t),
            Local::Back => self.popup = None,
            Local::Outdated => self.outdated = !self.outdated,
            Local::Subjects => self.subjects = !self.subjects,
            Local::SortName | Local::SortReligion | Local::SortMission => {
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
    Post(Command),
    CoreAll(std::rc::Rc<[crate::drawing::actions::BoundAction]>),
}
struct Binding {
    action: Action,
    _command: Option<PublishedReceiver>,
    _local: Option<PublishedLocalAction>,
}
#[derive(Default)]
struct Group {
    ids: Vec<u64>,
    roots: Vec<usize>,
}
struct State {
    teaching_picker: usize,
    military_page: Option<usize>,
    memory: Memory,
    context: PublicationRoot,
    host: HostWindowId,
    selection: Selection,
    bindings: BTreeMap<DisplayedObjectId, Binding>,
    lists: BTreeMap<usize, ManagedList<u64>>,
    groups: BTreeMap<usize, Group>,
    grid: grid::Grid,
}
impl State {
    fn new(memory: Memory, context: PublicationRoot, host: HostWindowId) -> Self {
        Self {
            teaching_picker: 0,
            military_page: None,
            memory,
            context,
            host,
            selection: Default::default(),
            bindings: Default::default(),
            lists: Default::default(),
            groups: Default::default(),
            grid: Default::default(),
        }
    }
    fn forget(&mut self) {
        DEMANDS.remove(&self.host);
        tooltips::retire_host(self.host);
        self.bindings.clear();
        let m = &self.memory;
        if panels::on_gui_thread() && m.u8(self.host.addr() + GuiWindow::DEAD) == Ok(0) {
            if let Some(page) = self.military_page.take() {
                controls::close_pickers(m, page, self.host);
            }
            for list in self.lists.values_mut() {
                let _ = list.retire(m);
            }
            grid::release_picker(m, self.teaching_picker);
        }
    }
}

pub(super) fn reset() {
    if let Some(mut old) = ACTIVE.take() {
        old.forget()
    }
    DEMANDS.reset();
}

fn demand(query: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Internal(query))
}

fn selected(m: &Memory, idler: usize) -> Option<(&'static Page, usize, HostWindowId)> {
    let first = panels::pages(m, idler).ok()?;
    for page in &PAGES {
        let at = m.ptr(first + 8 * page.index).ok()?;
        if at == 0 || m.ptr(at).ok() != Some(m.at(page.class)) {
            continue;
        }
        let root = m.ptr(at + panels::ROOT).ok()?;
        if root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0) && panels::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)) {
            return Some((page, at, HostWindowId::from_addr(root)));
        }
    }
    None
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !valid() {
        return false;
    }
    let mut previous = ACTIVE.take();
    let Some((page, at, host)) = selected(m, idler) else {
        if let Some(mut old) = previous {
            old.forget()
        }
        return valid();
    };
    let Some(viewer) = lease.root().viewer.acting_country() else {
        if let Some(mut old) = previous {
            old.forget()
        }
        return valid();
    };
    if previous.as_ref().is_some_and(|s| s.host != host || !s.context.same_context(&lease.root())) {
        if let Some(mut old) = previous.take() {
            old.forget()
        }
    }
    let mut state = previous.unwrap_or_else(|| State::new(*m, lease.root(), host));
    let current =
        || valid() && m.ptr(at) == Ok(m.at(page.class)) && m.ptr(at + panels::ROOT) == Ok(host.addr()) && m.u8(host.addr() + GuiWindow::DEAD) == Ok(0);
    let mut pass = Pass { widgets: WidgetPass::new(m, &current), idler, viewer, state: &mut state, bindings: BTreeMap::new(), tips: BTreeMap::new() };
    let result = pass.project(page.index, at, lease);
    if !current() {
        state.forget();
        return false;
    }
    if let Err(error) = result {
        log_once!("drawing: country page projection failed: {error}");
        state.forget();
        return false;
    }
    ACTIVE.replace(Some(state));
    true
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
impl RowKey for Conversion {
    fn key(&self) -> u64 {
        self.row.id
    }
}
struct Pass<'a> {
    widgets: WidgetPass<'a>,
    idler: usize,
    viewer: Tag,
    state: &'a mut State,
    bindings: BTreeMap<DisplayedObjectId, Binding>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
}
impl Pass<'_> {
    fn project(&mut self, index: usize, at: usize, lease: &PublicationLease<'_>) -> Result<()> {
        let viewer = self.viewer;
        let host = self.state.host;
        let root = host.addr();
        let m = self.widgets.m;
        let query = match index {
            6 if self.state.selection.subjects => Query::ReligionWithSubjects,
            6 => Query::Religion,
            7 => {
                let from = Tag(m.u64(at + scripted::MISSIONS_FROM_COUNTRY)?);
                let prior = Tag(m.u64(at + scripted::MISSIONS_TARGET_COUNTRY)?);
                let target = self.state.selection.target.unwrap_or(if from == viewer && prior.valid() { prior } else { viewer });
                Query::Missions(MissionTarget::new(target))
            }
            8 => Query::Decisions,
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
                    target = s.target;
                    self.state.selection.target = None;
                    m.write(at + scripted::MISSIONS_FROM_COUNTRY, &viewer.0.to_le_bytes())?;
                    m.write(at + scripted::MISSIONS_TARGET_COUNTRY, &target.0.to_le_bytes())?;
                    self.missions(root, at, s)?;
                }
                (Query::Decisions, Snapshot::Decisions(s)) => self.decisions(root, s)?,
                (Query::Stability, Snapshot::Stability(s)) => self.stability(root, s)?,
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
        self.state.bindings = std::mem::take(&mut self.bindings);
        if !tooltips::publish_host(host, lease.sequence(), std::mem::take(&mut self.tips)) {
            return Err("country page tooltip capacity".into());
        }
        if self.widgets.changed.get() {
            panels::staged::bump_gui_reuse_epoch()
        }
        Ok(())
    }
    fn bind(&mut self, b: Button, action: Action) -> Result<()> {
        let id = DisplayedObjectId::from_addr(b.0);
        let host = self.state.host;
        // Rebuilding a list may destroy and reallocate a button at the same
        // address in this pass. Destruction retires its published receiver.
        if let Some(old) = self.state.bindings.remove(&id).filter(|old| old.action == action && crate::drawing::actions::published(id).is_some()) {
            self.bindings.insert(id, old);
            return Ok(());
        }
        let mut binding = Binding { action: action.clone(), _command: None, _local: None };
        match action {
            Action::Local(change) => {
                binding._local = Some(
                    local_actions::register(host, id, move |_, _| {
                        ACTIVE.with_borrow_mut(|current| {
                            if let Some(s) = current.as_mut().filter(|s| s.host == host) {
                                s.selection.apply(change)
                            }
                        });
                        Ok(ApplyOutcome::Rebuild)
                    })
                    .ok_or("local button capacity")?,
                );
            }
            Action::CoreAll(orders) => {
                // Keep the ordered row identities in the button fingerprint.
                // Each affordable province posts its own spending, as in the view.
                binding._local = Some(
                    local_actions::register(host, id, move |_, _| {
                        for order in orders.iter() {
                            order.enqueue().map_err(|error| format!("core order refused: {error:?}"))?;
                        }
                        Ok(ApplyOutcome::Rebuild)
                    })
                    .ok_or("core all button capacity")?,
                );
            }
            Action::Post(command) => {
                binding._command =
                    Some(PublishedReceiver::publish(host, id, Some(self.viewer), DomainCommand::Internal(command)).ok_or("country button capacity")?);
            }
        }
        self.bindings.insert(id, binding);
        Ok(())
    }
    fn label(&mut self, root: usize, name: &CStr, text: &GameText) -> Result<()> {
        if let Some(label) = self.widgets.label(root, name)? {
            self.widgets.text(label, text.as_bytes())?;
            self.tips.insert(DisplayedObjectId::from_addr(label.0), HoverContent::new(text.clone(), GameText::empty()));
        }
        Ok(())
    }
    fn tip(&mut self, at: usize, c: &Choice) {
        self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(c.title.clone(), c.detail.clone()));
    }
    fn command(&mut self, root: usize, name: &CStr, choice: &Choice) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            self.tip(button.0, choice);
            self.widgets.enabled(button, choice.command.is_some())?;
            if let Some(command) = &choice.command {
                self.bind(button, Action::Post(command.clone()))?
            }
        }
        Ok(())
    }
    fn local(&mut self, root: usize, name: &CStr, action: Local) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            self.widgets.enabled(button, true)?;
            self.bind(button, Action::Local(action))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_and_distinct_mission_targets_never_alias() {
        let keys = [
            Query::Empty,
            Query::Religion,
            Query::ReligionWithSubjects,
            Query::Decisions,
            Query::Military,
            Query::Stability,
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
    fn navigation_toggles_one_popup_without_changing_sort() {
        let mut state = Selection::default();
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
