//! Projection of the selected country page. Native handlers can run
//! while the vector is being constructed, so only the outer pass projects.
mod court;
mod hooks;
mod land;
mod modifier_boxes;
mod pages;
mod pie;
mod revolution;
mod states_general;
pub(super) use pie::pick_slice;
mod privileges;
#[cfg(test)]
mod tests;
use super::{
    self as panels, actions::ApplyOutcome, page_demand::PageDemands, reconciler::*, tooltips, widgets::WidgetPass, DisplayedObjectId, DomainCommand, GameText,
    HostWindowId, IdlerId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
use crate::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::{
    governance::{self as data, Query, Snapshot},
    ConfirmPrompt,
};
use eu4_harmony_core_native::{memory::Memory, objects::GuiWindow, points::Point};
use std::{cell::RefCell, collections::BTreeMap, ffi::CStr};
const REFORM: usize = 0x500;
const REFORM_ROOT: usize = 0x10;
const PICKER: usize = 0x1290;
const PICKER_ROOT: usize = 0x28;

pub(super) fn points() -> Vec<Point> {
    let mut p = hooks::points();
    p.extend(land::points());
    p.extend(privileges::points());
    p.extend(pages::points());
    p.extend(modifier_boxes::points());
    p.extend(pie::points());
    p
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Pool(usize),
    Modifiers,
    Reforms,
    Privileges(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Name,
    Status,
    Development,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
    Close,
    Toggle(Menu),
    Sort(usize, Column),
}
#[derive(Clone, Copy)]
struct State {
    menu: Subpanel<Menu>,
    sort: [TableSort<Column>; 4],
}
impl Default for State {
    fn default() -> Self {
        Self { menu: Subpanel::Closed, sort: [TableSort::new(Column::Development, true); 4] }
    }
}
impl State {
    fn apply(&mut self, local: Local) {
        match local {
            Local::Close => self.menu.close(),
            Local::Toggle(menu) => self.menu.toggle(menu),
            Local::Sort(list, by) => self.sort[list].toggle(by, |col| col != Column::Name),
        }
    }
}
#[derive(PartialEq, Eq, Clone)]
enum Intent {
    Agenda(land::Agenda),
    Diplomacy(Tag),
    Local(Local),
    Order(data::Command),
    Prompt(data::Command, ConfirmPrompt),
}

impl From<Local> for Intent {
    fn from(value: Local) -> Self {
        Self::Local(value)
    }
}
impl PanelAction<Intent> for data::Action {
    fn click(&self) -> Click<Intent> {
        let intent = match &self.confirm {
            Some(text) => Intent::Prompt(self.command.clone(), text.clone()),
            None => Intent::Order(self.command.clone()),
        };
        Click::Action { enabled: self.enabled, intent }
    }
    fn tip(&self) -> TipSpec<'_> {
        (&self.tooltip, &self.delayed).into()
    }
}
type View<'a, 'm> = Scope<'a, 'm, Intent>;
#[derive(Default)]
struct Display {
    state: State,
    visible: bool,
    canvas: HostReconciler<Intent>,
    interaction_bases: BTreeMap<(DisplayedObjectId, Vec<u8>), i32>,
    scrollbars: privileges::PrivilegeScrollbars,
    pie: Option<pie::Chart>,
}
impl Display {
    fn attach(&mut self, m: &Memory, host: HostWindowId, context: PublicationRoot) {
        let same_incarnation = self.canvas.owner().is_some_and(|(old, root)| old == host && root.incarnation == context.incarnation);
        if let Some(old) = self.canvas.attach(m, host, context) {
            if !same_incarnation {
                self.interaction_bases.clear();
                self.scrollbars.retire(m, false);
            }
            self.clear_pie();
            DEMANDS.remove(&old);
            self.visible = false;
            self.state = State::default();
        }
    }
    fn hide(&mut self, m: &Memory, live: bool) {
        self.clear_pie();
        if self.visible {
            self.visible = false;
            self.state.menu.close();
            self.canvas.hide(m, live);
        }
    }
    fn retire(&mut self, m: &Memory, live: bool) {
        self.interaction_bases.clear();
        self.scrollbars.retire(m, live);
        self.clear_pie();
        self.visible = false;
        if let Some((host, _)) = self.canvas.owner() {
            DEMANDS.remove(&host);
        }
        self.canvas.retire(m, live);
    }
}

static DEMANDS: PageDemands = PageDemands::new();
thread_local! {
    static DISPLAYS: RefCell<BTreeMap<usize, Display>> = const { RefCell::new(BTreeMap::new()) };
}
fn close_pool(_: &Memory, _: usize) {
    DISPLAYS.with_borrow_mut(|pages| {
        if let Some(d) = pages.get_mut(&2).filter(|d| matches!(d.state.menu.current(), Some(Menu::Pool(_)))) {
            d.state.menu.close();
        }
    });
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
}
fn close_privileges(_: &Memory, _: usize) {
    DISPLAYS.with_borrow_mut(|pages| {
        if let Some(d) = pages.get_mut(&13).filter(|d| matches!(d.state.menu.current(), Some(Menu::Privileges(_)))) {
            d.state.menu.close();
        }
    });
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
}
pub(super) fn reset() {
    DEMANDS.reset();
    let live_memory = eu4_harmony_core_native::memory().copied();
    for mut display in DISPLAYS.take().into_values() {
        if let Some(m) = live_memory.filter(|_| panels::on_gui_thread()) {
            let live = display.canvas.owner().is_some_and(|(host, _)| m.u8(host.addr() + GuiWindow::DEAD) == Ok(0));
            display.retire(&m, live);
        } else {
            display.retire(&Memory { base: 0 }, false);
        }
    }
}
fn query(index: usize) -> Option<Query> {
    match index {
        2 => Some(Query::Court),
        3 => Some(Query::Government),
        13 => Some(Query::Estates),
        _ => None,
    }
}
fn key(q: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Governance(q))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Selection {
    query: Query,
    page: usize,
    root: usize,
}
fn class(query: Query) -> usize {
    match query {
        Query::Court => hooks::COURT,
        Query::Government => eu4_harmony_core_native::objects::gui::classes::GOVERNMENT_VIEW,
        Query::Estates => hooks::ESTATES,
        Query::Empty => unreachable!(),
    }
}
fn lookup(m: &Memory, idler: usize, index: usize) -> Option<Selection> {
    let first = panels::pages(m, idler).ok()?;
    let query = query(index)?;
    let page = m.ptr(first + 8 * index).ok()?;
    if page == 0 || m.ptr(page).ok() != Some(m.at(class(query))) {
        return None;
    }
    let root = m.ptr(page + panels::ROOT).ok()?;
    if root == 0 || m.u8(root + GuiWindow::DEAD) != Ok(0) {
        return None;
    }
    Some(Selection { query, page, root })
}

pub fn reforms_open(m: &Memory, idler: usize) -> bool {
    let Some(selection) = lookup(m, idler, 3).filter(|&s| selected(m, idler) == Some(s)) else { return false };
    DISPLAYS.with_borrow(|pages| {
        pages.get(&3).is_some_and(|d| d.canvas.owner().is_some_and(|(h, _)| h.addr() == selection.root) && d.state.menu.is_open(Menu::Reforms))
    })
}

pub fn open_reforms(m: &Memory, idler: usize) -> Result<()> {
    let Some(selection) = lookup(m, idler, 3) else {
        return Ok(());
    };
    let context = panels::ordered_root().ok_or("missing reform viewer")?;
    let host = HostWindowId::from_addr(selection.root);
    let mut display = DISPLAYS.with_borrow_mut(|pages| pages.remove(&3)).unwrap_or_default();
    display.attach(m, host, context);
    display.state.menu = Subpanel::Open(Menu::Reforms);
    DISPLAYS.with_borrow_mut(|pages| pages.insert(3, display));
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}

fn selected(m: &Memory, idler: usize) -> Option<Selection> {
    [2, 3, 13].into_iter().filter_map(|index| lookup(m, idler, index)).find(|s| panels::displayed_open(s.root, m.u8(s.root + GuiWindow::OPEN) == Ok(1)))
}

fn project(
    m: &Memory,
    idler: usize,
    lease: &PublicationLease<'_>,
    valid: &dyn Fn() -> bool,
    display: &mut Display,
    selection: Selection,
    viewer: Tag,
) -> Result<()> {
    let Selection { query: q, page, root } = selection;
    let context = lease.root();
    let host = HostWindowId::from_addr(root);
    display.attach(m, host, context);
    display.visible = true;
    DEMANDS.request(host, context, key(q)).map_err(|_| "governance demand refused")?;
    display.clear_pie();
    let Some(ResolvedDemand::Governance(snapshot)) = DEMANDS.read(&host, lease) else {
        display.canvas.discard();
        return Ok(());
    };
    let live = || valid() && self::selected(m, idler) == Some(selection);
    let w = WidgetPass::new(m, &live);
    let mut view = display.canvas.begin_pass(&w, IdlerId::from_addr(idler))?;
    let state = display.state;
    match snapshot.as_ref() {
        Snapshot::Court(c) => view.court(c, state.menu)?,
        Snapshot::Government(c) => view.government(page, c, state, &mut display.interaction_bases)?,
        Snapshot::Estates(c) => {
            display.pie = pie::project(&w, page, c, lease.sequence())?;
            view.estates(idler, page, c, state.menu, &mut display.scrollbars)?;
        }
        Snapshot::Empty => return Err("missing page data".into()),
    }
    display.canvas.commit_pass(&w, viewer, Some(lease.sequence()), |button, intent| match intent {
        Intent::Agenda(agenda) => agenda.bind(button),
        Intent::Diplomacy(tag) => button.local(move |m, idler| {
            panels::open_diplomacy(m, idler.addr(), tag)?;
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::Local(local) => button.local(move |_, _| {
            DISPLAYS.with_borrow_mut(|pages| {
                if let Some(d) = pages.values_mut().find(|d| d.canvas.owner().is_some_and(|(h, _)| h == host)) {
                    d.state.apply(local)
                }
            });
            Ok(ApplyOutcome::Rebuild)
        }),
        Intent::Prompt(order, text) => {
            let after = if matches!(order, data::Command::Advisor { order: data::AdvisorOrder::Hire(_), .. }) {
                Some(close_pool as fn(&Memory, usize))
            } else if q == Query::Estates {
                Some(close_privileges as fn(&Memory, usize))
            } else {
                None
            };
            button.confirm(context, viewer, DomainCommand::Governance(order), text, after)
        }
        Intent::Order(order) => button.command(viewer, DomainCommand::Governance(order)),
    })
}
pub(super) fn ensure_demand(m: &Memory, idler: usize, index: usize, context: PublicationRoot) -> Result<bool> {
    let Some(selection) = lookup(m, idler, index) else { return Ok(false) };
    let host = HostWindowId::from_addr(selection.root);
    DEMANDS.request(host, context, key(selection.query)).map_err(|_| "governance demand refused")?;
    let awaiting = panels::with_active_lease(|l| DEMANDS.awaiting_publication(&host, l))
        .or_else(|| crate::host().acquire().filter(|l| !l.is_revoked()).map(|l| DEMANDS.awaiting_publication(&host, l.as_ref())))
        .unwrap_or(true);
    if awaiting {
        panels::note_world_dirty(context.revision.next());
    }
    Ok(true)
}

pub(super) fn ready_to_reveal(m: &Memory, idler: usize, index: usize, lease: &PublicationLease<'_>) -> bool {
    let Some(selection) = lookup(m, idler, index) else { return true };
    DEMANDS.ready_to_reveal(&HostWindowId::from_addr(selection.root), lease)
}

pub(super) fn freeze_bindings(index: usize) {
    DISPLAYS.with_borrow_mut(|pages| {
        if let Some(display) = pages.get_mut(&index) {
            display.canvas.clear_bindings();
        }
    });
}

pub(super) fn retire_demands() {
    DEMANDS.reset();
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !valid() || !panels::uses_ordered_inputs() {
        return valid();
    }
    let active = selected(m, idler);
    let pending_target = panels::pending_country_page(idler);
    let mut success = true;
    for index in [2, 3, 13] {
        if !valid() {
            return false;
        }
        let current = lookup(m, idler, index);
        if current.filter(|s| Some(*s) == active).is_some() && pending_target.is_some_and(|target| target != index) {
            freeze_bindings(index);
            continue;
        }
        if current.filter(|s| Some(*s) == active).is_none() && pending_target == Some(index) {
            continue;
        }
        let previous = DISPLAYS.with_borrow_mut(|pages| pages.remove(&index));
        let mut display = if let Some((selection, viewer)) = current.filter(|s| Some(*s) == active).zip(lease.root().viewer.acting_country()) {
            let mut d = previous.unwrap_or_default();
            if let Err(error) = project(m, idler, lease, valid, &mut d, selection, viewer) {
                if valid() && !lease.is_revoked() {
                    panels::projection::log_domain_failure("governance", Some(lease.root()), error);
                }
                d.clear_pie();
                d.canvas.discard();
                success = false;
            }
            d
        } else if let Some(mut d) = previous {
            if let Some((host, context)) = d.canvas.owner() {
                let live = current.is_some_and(|s| s.root == host.addr());
                if !live {
                    d.retire(m, false);
                    continue;
                }
                if !context.same_context(&lease.root()) {
                    d.attach(m, host, lease.root());
                }
            }
            d.hide(m, true);
            d
        } else {
            continue;
        };
        if !valid() {
            display.clear_pie();
            display.canvas.discard();
            DISPLAYS.with_borrow_mut(|pages| pages.insert(index, display));
            return false;
        }
        DISPLAYS.with_borrow_mut(|pages| pages.insert(index, display));
    }
    success && valid()
}
