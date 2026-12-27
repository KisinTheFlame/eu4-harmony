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
mod rows;
#[cfg(test)]
mod tests;
use super::{
    self as panels,
    actions::ApplyOutcome,
    bindings::BindingSet,
    lists::{self, ManagedList},
    page_demand::PageDemands,
    tooltips,
    widgets::{FrameTarget, WidgetPass},
    DisplayedObjectId, DomainCommand, GameText, HostWindowId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
use crate::drawing::panels::tooltips::TipSet;
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation, SessionId, WorldIncarnation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiListBox, GuiManager, GuiWindow},
    points::Point,
};
use eu4_harmony_core_world::domain::{
    governance::{self as data, Query, Snapshot},
    ConfirmPrompt,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::CStr,
};
const REFORM: usize = 0x500;
const REFORM_ROOT: usize = 0x10;
const PICKER: usize = 0x1290;
const PICKER_ROOT: usize = 0x28;

pub(super) fn points() -> Vec<Point> {
    let mut p = hooks::points();
    p.extend(rows::points());
    p.extend(pages::points());
    p.extend(states_general::points());
    p.extend(modifier_boxes::points());
    p.extend(pie::points());
    p
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    #[default]
    Closed,
    Pool(usize),
    Modifiers,
    Reforms,
    Privileges(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Column {
    Name,
    Status,
    #[default]
    Development,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sort {
    by: Column,
    descending: bool,
}
impl Default for Sort {
    fn default() -> Self {
        Self { by: Column::Development, descending: true }
    }
}
impl Sort {
    fn sorted(self, values: &[data::CultureRow]) -> Vec<&data::CultureRow> {
        let mut rows: Vec<_> = values.iter().collect();
        rows.sort_by(|a, b| {
            let order = match self.by {
                Column::Name => a.name.as_bytes().cmp(b.name.as_bytes()),
                Column::Status => a.status.cmp(&b.status),
                Column::Development => a.whole.cmp(&b.whole),
            };
            if self.descending { order.reverse() } else { order }.then_with(|| a.name.as_bytes().cmp(b.name.as_bytes()))
        });
        rows
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
    Toggle(Menu),
    Sort(usize, Column),
}
#[derive(Clone, Copy, Default)]
struct State {
    menu: Menu,
    sort: [Sort; 4],
}
impl State {
    fn apply(&mut self, local: Local) {
        match local {
            Local::Toggle(menu) => self.menu = if self.menu == menu { Menu::Closed } else { menu },
            Local::Sort(list, by) => {
                let sort = &mut self.sort[list];
                sort.descending = if sort.by == by { !sort.descending } else { by != Column::Name };
                sort.by = by;
            }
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
#[derive(Default)]
struct Display {
    state: State,
    owner: Option<(HostWindowId, PublicationRoot)>,
    buttons: BindingSet<Intent>,
    lists: BTreeMap<usize, ManagedList<usize>>,
    children: BTreeMap<usize, Vec<usize>>,
    templates: BTreeMap<usize, Vec<GameText>>,
    reform_slots: Vec<Option<usize>>,
    external: Option<usize>,
    pie: Option<pie::Chart>,
}
impl Display {
    fn hide(&mut self, m: &Memory, live: bool) {
        self.clear_pie();
        self.buttons.clear();
        self.state.menu = Menu::Closed;
        if let Some((host, _)) = self.owner {
            tooltips::retire_host(host);
        }
        if let Some(window) = self.external.take() {
            if live && m.u8(window + GuiWindow::DEAD) == Ok(0) {
                let _ = WidgetPass::new(m, &panels::on_gui_thread).window(window, false);
            }
        }
    }
    fn retire(&mut self, m: &Memory, live: bool) {
        self.hide(m, live);
        if let Some((host, _)) = self.owner.take() {
            DEMANDS.remove(&host);
        }
        if live {
            for list in self.lists.values_mut() {
                let _ = list.retire(m);
            }
        }
    }
    fn retire_children(&mut self, m: &Memory, roots: &[usize]) {
        for root in roots {
            for address in self.children.remove(root).unwrap_or_default() {
                if let Some(mut list) = self.lists.remove(&address) {
                    let _ = list.retire(m);
                }
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GovTitleKey {
    incarnation: WorldIncarnation,
    page: usize,
    root: usize,
    gov_kind: usize,
    rank: i32,
}

static DEMANDS: PageDemands = PageDemands::new();
thread_local! {
    static DISPLAYS: RefCell<BTreeMap<usize, Display>> = const { RefCell::new(BTreeMap::new()) };
    static COURT_OPEN_ROOT: Cell<Option<(SessionId, usize)>> = const { Cell::new(None) };
    static GOV_TITLE_CACHE: Cell<Option<GovTitleKey>> = const { Cell::new(None) };
}
fn close_pool(_: &Memory, _: usize) {
    DISPLAYS.with_borrow_mut(|pages| {
        if let Some(d) = pages.get_mut(&2).filter(|d| matches!(d.state.menu, Menu::Pool(_))) {
            d.state.menu = Menu::Closed;
        }
    });
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
}
pub(super) fn reset() {
    DEMANDS.reset();
    if panels::on_gui_thread() {
        COURT_OPEN_ROOT.set(None);
        GOV_TITLE_CACHE.set(None);
        for mut display in DISPLAYS.take().into_values() {
            let m = eu4_harmony_core_native::hooked_memory();
            let live = display.owner.is_some_and(|(host, _)| m.u8(host.addr() + GuiWindow::DEAD) == Ok(0));
            display.retire(&m, live);
        }
        rows::reset();
    }
}
struct View<'a> {
    widgets: WidgetPass<'a>,
    manager: GuiManager,
    host: HostWindowId,
    session: SessionId,
    incarnation: WorldIncarnation,
    viewer: Tag,
    state: State,
    sequence: panels::PublicationSeq,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
    wanted: BTreeMap<DisplayedObjectId, Intent>,
    display: &'a mut Display,
}
impl View<'_> {
    fn label(&mut self, root: usize, name: &CStr, t: &GameText) -> Result<()> {
        if let Some(field) = self.widgets.label(root, name)? {
            self.widgets.text(field, t.as_bytes())?;
        }
        Ok(())
    }
    fn label_pair(&mut self, root: usize, name: &CStr, t: &GameText, tip: &data::Tip) -> Result<()> {
        if let Some(field) = self.widgets.label(root, name)? {
            self.widgets.text(field, t.as_bytes())?;
            self.tips.tip(field.0, tip)
        }
        Ok(())
    }
    fn icon(&mut self, root: usize, name: &CStr, frame: Option<i32>, tip: &GameText) -> Result<()> {
        self.icon_pair(root, name, frame, &tip.clone().into())
    }
    fn icon_pair(&mut self, root: usize, name: &CStr, frame: Option<i32>, tip: &data::Tip) -> Result<()> {
        if let Some(icon) = self.widgets.icon(root, name)? {
            self.widgets.visible(icon.0, frame.is_some())?;
            if let Some(frame) = frame {
                self.widgets.frame(FrameTarget::Icon(icon), frame)?;
                self.tips.tip(icon.0, tip)
            }
        }
        Ok(())
    }
    fn bind(&mut self, at: usize, intent: Intent) {
        self.wanted.insert(DisplayedObjectId::from_addr(at), intent);
    }

    fn sync(&mut self) -> Result<()> {
        let host = self.host;
        let actor = self.viewer;
        let (_, root) = self.display.owner.ok_or("missing governance viewer")?;
        self.display.buttons.sync(host, std::mem::take(&mut self.wanted), |button, intent| match intent {
            Intent::Agenda(agenda) => agenda.bind(button),
            Intent::Diplomacy(tag) => button.local(move |m, idler| {
                panels::open_diplomacy(m, idler.addr(), tag)?;
                Ok(ApplyOutcome::Rebuild)
            }),
            Intent::Local(local) => button.local(move |_, _| {
                DISPLAYS.with_borrow_mut(|pages| {
                    if let Some(d) = pages.values_mut().find(|d| d.owner.is_some_and(|(h, _)| h == host)) {
                        d.state.apply(local)
                    }
                });
                Ok(ApplyOutcome::Rebuild)
            }),
            Intent::Prompt(order, text) => {
                let hire = matches!(order, data::Command::Advisor { order: data::AdvisorOrder::Hire(_), .. });
                button.confirm(root, actor, DomainCommand::Governance(order), text, hire.then_some(close_pool))
            }
            Intent::Order(order) => button.command(actor, DomainCommand::Governance(order)),
        })
    }
    fn local(&mut self, root: usize, name: &CStr, local: Local, tip: &GameText) -> Result<()> {
        self.local_pair(root, name, local, &tip.clone().into())
    }
    fn local_pair(&mut self, root: usize, name: &CStr, local: Local, tip: &data::Tip) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            self.bind(button.0, Intent::Local(local));
            self.widgets.enabled(button, true)?;
            self.tips.tip(button.0, tip)
        }
        Ok(())
    }
    fn button(&mut self, root: usize, name: &CStr, action: Option<&data::Action>) -> Result<()> {
        self.project_button(root, name, action, false)
    }
    fn clipped_button(&mut self, root: usize, name: &CStr, action: Option<&data::Action>) -> Result<()> {
        self.project_button(root, name, action, true)
    }
    fn project_button(&mut self, root: usize, name: &CStr, action: Option<&data::Action>, clipped: bool) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            if !clipped || action.is_none() {
                self.widgets.visible(button.0, action.is_some())?;
            }
            if let Some(action) = action {
                self.bind_button(button, action)?;
            }
        }
        Ok(())
    }
    fn bind_button(&mut self, button: panels::widgets::Button, action: &data::Action) -> Result<()> {
        let intent = match &action.confirm {
            Some(text) => Intent::Prompt(action.command.clone(), text.clone()),
            None => Intent::Order(action.command.clone()),
        };
        self.bind(button.0, intent);
        self.tips.pair(button.0, &action.tooltip, &action.delayed);
        self.widgets.enabled(button, action.enabled)
    }
    fn nested(&mut self, root: usize, name: &[u8], template: &[u8], keys: &[usize]) -> Result<Vec<usize>> {
        let at = self.widgets.listbox(root, name)?;
        if at != 0 {
            let lists = self.display.children.entry(root).or_default();
            if !lists.contains(&at) {
                lists.push(at);
            }
        }
        self.list(root, name, template, keys)
    }
    fn external(&mut self, window: usize, open: bool) -> Result<()> {
        self.widgets.window(window, open)?;
        if open && window != 0 {
            self.widgets.set(window, GuiWindow::RAISE_NODE, &[window])?;
        }
        self.display.external = (open && window != 0).then_some(window);
        Ok(())
    }
    fn list(&mut self, root: usize, name: &[u8], template: &[u8], keys: &[usize]) -> Result<Vec<usize>> {
        let at = self.widgets.listbox(root, name)?;
        let Some(list) = GuiListBox::from_addr(at) else { return Ok(Vec::new()) };
        let rows = self.display.lists.entry(at).or_insert_with(|| ManagedList::new(list));
        Ok(rows.update(&self.widgets, self.manager, template, keys)?.iter().map(|row| row.root.addr()).collect())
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

pub(in crate::drawing) fn reforms_open(m: &Memory, idler: usize) -> bool {
    let Some(selection) = lookup(m, idler, 3).filter(|&s| selected(m, idler) == Some(s)) else { return false };
    DISPLAYS.with_borrow(|pages| pages.get(&3).is_some_and(|d| d.owner.is_some_and(|(h, _)| h.addr() == selection.root) && d.state.menu == Menu::Reforms))
}

pub(in crate::drawing) fn open_reforms(m: &Memory, idler: usize) -> Result<()> {
    let Some(selection) = lookup(m, idler, 3) else {
        return Ok(());
    };
    let context = panels::ordered_root().ok_or("missing reform viewer")?;
    let host = HostWindowId::from_addr(selection.root);
    let mut display = DISPLAYS.with_borrow_mut(|pages| pages.remove(&3)).unwrap_or_default();
    if let Some((old, root)) = display.owner {
        if old != host || !root.same_context(&context) {
            display.retire(m, old == host);
            display = Display::default();
        }
    }
    display.owner = Some((host, context));
    display.state.menu = Menu::Reforms;
    DISPLAYS.with_borrow_mut(|pages| pages.insert(3, display));
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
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
    display.owner = Some((host, context));
    DEMANDS.request(host, context, key(q)).map_err(|_| "governance demand refused")?;
    display.clear_pie();
    let Some(ResolvedDemand::Governance(snapshot)) = DEMANDS.read(&host, lease) else {
        display.buttons.clear();
        tooltips::retire_host(host);
        return Ok(());
    };
    let live = || valid() && self::selected(m, idler) == Some(selection);
    let mut view = View {
        widgets: WidgetPass::new(m, &live),
        host,
        session: context.session,
        incarnation: context.incarnation,
        viewer,
        manager: GuiManager::current(m)?.ok_or("missing GUI manager")?,
        tips: BTreeMap::new(),
        wanted: BTreeMap::new(),
        state: display.state,
        sequence: lease.sequence(),
        display,
    };
    match snapshot.as_ref() {
        Snapshot::Court(values) => view.court(root, values)?,
        Snapshot::Government(values) => view.government(idler, page, root, values)?,
        Snapshot::Estates(values) => view.estates(idler, page, root, values)?,
        Snapshot::Empty => return Err("missing page data".into()),
    }
    view.widgets.refresh_scripted_host(root, viewer, viewer)?;
    if let Some(window) = view.display.external {
        if m.u8(window + GuiWindow::DEAD)? == 0 && m.u8(window + GuiWindow::OPEN)? != 0 {
            view.widgets.refresh_scripted_host(window, viewer, viewer)?;
        }
    }
    view.sync()?;
    if !tooltips::publish_host(host, lease.sequence(), view.tips) {
        return Err("governance tooltip capacity exceeded".into());
    }
    Ok(())
}
pub(super) fn ready_to_reveal(root: usize, lease: &PublicationLease<'_>) -> bool {
    DEMANDS.ready_to_reveal(&HostWindowId::from_addr(root), lease)
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !valid() || !panels::uses_ordered_inputs() {
        return valid();
    }
    let active = selected(m, idler);
    if active.filter(|s| s.query == Query::Court).is_none() {
        COURT_OPEN_ROOT.set(None);
    }
    let mut success = true;
    for index in [2, 3, 13] {
        if !valid() {
            return false;
        }
        let current = lookup(m, idler, index);
        let mut previous = DISPLAYS.with_borrow_mut(|pages| pages.remove(&index));
        if let Some(d) = previous.as_mut() {
            if let Some((host, context)) = d.owner {
                let live = current.is_some_and(|s| s.root == host.addr());
                if !live || !context.same_context(&lease.root()) {
                    d.retire(m, live);
                    previous = None;
                }
            }
        }
        let mut display = if let Some((selection, viewer)) = current.filter(|s| Some(*s) == active).zip(lease.root().viewer.acting_country()) {
            let mut d = previous.unwrap_or_default();
            if let Err(error) = project(m, idler, lease, valid, &mut d, selection, viewer) {
                if valid() && !lease.is_revoked() {
                    panels::projection::log_domain_failure("governance", Some(lease.root()), error);
                }
                d.clear_pie();
                d.buttons.clear();
                tooltips::retire_host(HostWindowId::from_addr(selection.root));
                success = false;
            }
            d
        } else if let Some(mut d) = previous {
            d.hide(m, true);
            d
        } else {
            continue;
        };
        if !valid() {
            display.retire(m, false);
            return false;
        }
        DISPLAYS.with_borrow_mut(|pages| pages.insert(index, display));
    }
    success && valid()
}
