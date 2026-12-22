//! Projection of the selected country page. Native callbacks can run
//! while the vector is being constructed, so only the outer pass projects.
mod hooks;
mod pages;
mod rows;
#[cfg(test)]
mod tests;
use super::{
    self as panels,
    actions::ApplyOutcome,
    lists::{self, ManagedList},
    local_actions::{self, PublishedLocalAction},
    page_demand::PageDemands,
    tooltips,
    widgets::{FrameTarget, WidgetPass},
    DisplayedObjectId, DomainCommand, GameText, HostWindowId, PublicationLease, PublicationRoot, PublishedReceiver, ResolvedDemand, Tag,
};
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiListBox, GuiManager, GuiWindow},
    points::Point,
};
use eu4_harmony_core_world::domain::governance::{self as data, Query, Snapshot};
use std::{cell::RefCell, collections::BTreeMap, ffi::CStr};
const REFORM: usize = 0x500;
const REFORM_ROOT: usize = 0x10;
const PICKER: usize = 0x1290;
const PICKER_ROOT: usize = 0x28;

pub(super) fn points() -> Vec<Point> {
    let mut p = hooks::points();
    p.extend(rows::points());
    p.extend(pages::points());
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
    Agenda,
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
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        rows
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
    Toggle(Menu),
    Confirm(data::Succession),
    Sort(usize, Column),
}
#[derive(Clone, Copy, Default)]
struct State {
    menu: Menu,
    pending: Option<data::Succession>,
    sort: [Sort; 4],
}
impl State {
    fn apply(&mut self, local: Local) {
        self.pending = None;
        match local {
            Local::Confirm(action) => self.pending = Some(action),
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
    Local(Local),
    Order(data::Command),
}
struct Binding {
    intent: Intent,
    _local: Option<PublishedLocalAction>,
    _order: Option<PublishedReceiver>,
}
#[derive(Default)]
struct Display {
    owner: Option<(HostWindowId, PublicationRoot)>,
    buttons: BTreeMap<DisplayedObjectId, Binding>,
    lists: BTreeMap<usize, ManagedList<usize>>,
    children: BTreeMap<usize, usize>,
    templates: BTreeMap<usize, Vec<GameText>>,
    external: Option<usize>,
}
impl Display {
    fn retire(&mut self, m: &Memory) {
        if let Some((host, _)) = self.owner.take() {
            DEMANDS.remove(&host);
            tooltips::retire_host(host);
        }
        self.buttons.clear();
        self.templates.clear();
        self.children.clear();
        if let Some(window) = self.external.take() {
            let _ = WidgetPass::new(m, &|| true).window(window, false);
        }
        for (_, mut list) in std::mem::take(&mut self.lists) {
            let _ = list.retire(m);
        }
    }
    fn retire_children(&mut self, m: &Memory, roots: &[usize]) {
        for root in roots {
            if let Some(address) = self.children.remove(root) {
                if let Some(mut list) = self.lists.remove(&address) {
                    let _ = list.retire(m);
                }
            }
        }
    }
}
static DEMANDS: PageDemands = PageDemands::new();
thread_local! {
    static DISPLAY: RefCell<Display> = RefCell::new(Display::default());
    static STATE: RefCell<State> = RefCell::new(State::default());
}
pub(super) fn reset() {
    DEMANDS.reset();
    if panels::on_gui_thread() {
        let mut display = DISPLAY.take();
        if display.owner.is_some() {
            display.retire(&eu4_harmony_core_native::hooked_memory());
        }
        STATE.take();
        rows::reset();
    }
}
struct View<'a> {
    widgets: WidgetPass<'a>,
    manager: GuiManager,
    host: HostWindowId,
    viewer: Tag,
    state: State,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
    old: BTreeMap<DisplayedObjectId, Binding>,
    display: &'a mut Display,
}
impl View<'_> {
    fn tip(&mut self, at: usize, t: &GameText) {
        self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(t.clone(), GameText::empty()));
    }
    fn label(&mut self, root: usize, name: &CStr, t: &GameText) -> Result<()> {
        if let Some(field) = self.widgets.label(root, name)? {
            self.widgets.text(field, t.as_bytes())?;
            self.tip(field.0, t)
        }
        Ok(())
    }
    fn icon(&mut self, root: usize, name: &CStr, frame: Option<i32>, tip: &GameText) -> Result<()> {
        if let Some(icon) = self.widgets.icon(root, name)? {
            self.widgets.visible(icon.0, frame.is_some())?;
            if let Some(frame) = frame {
                self.widgets.frame(FrameTarget::Icon(icon), frame)?;
                self.tip(icon.0, tip)
            }
        }
        Ok(())
    }
    fn bind(&mut self, at: usize, intent: Intent) -> Result<()> {
        let key = DisplayedObjectId::from_addr(at);
        let binding = if let Some(existing) = self.old.remove(&key).filter(|b| b.intent == intent) {
            existing
        } else {
            let mut b = Binding { intent: intent.clone(), _local: None, _order: None };
            match intent {
                Intent::Local(local) => {
                    b._local = Some(
                        local_actions::register(self.host, key, move |_, _| {
                            STATE.with_borrow_mut(|s| s.apply(local));
                            Ok(ApplyOutcome::Rebuild)
                        })
                        .ok_or("cannot register governance control")?,
                    )
                }
                Intent::Order(order) => {
                    b._order = Some(
                        PublishedReceiver::publish(self.host, key, Some(self.viewer), DomainCommand::Governance(order))
                            .ok_or("cannot publish governance order")?,
                    )
                }
            }
            b
        };
        self.display.buttons.insert(key, binding);
        Ok(())
    }
    fn local(&mut self, root: usize, name: &CStr, local: Local, tip: &GameText) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            self.bind(button.0, Intent::Local(local))?;
            self.widgets.enabled(button, true)?;
            self.tip(button.0, tip)
        }
        Ok(())
    }
    fn button(&mut self, root: usize, name: &CStr, action: Option<&data::Action>) -> Result<()> {
        if let Some(button) = self.widgets.button(root, name)? {
            self.widgets.visible(button.0, action.is_some())?;
            if let Some(action) = action {
                self.bind(button.0, Intent::Order(action.command.clone()))?;
                self.tip(button.0, &action.tooltip);
                self.widgets.enabled(button, action.enabled)?;
            }
        }
        Ok(())
    }
    fn nested(&mut self, root: usize, name: &[u8], template: &[u8], keys: &[usize]) -> Result<Vec<usize>> {
        let at = self.widgets.listbox(root, name)?;
        if at != 0 {
            self.display.children.insert(root, at);
        }
        self.list(root, name, template, keys)
    }
    fn external(&mut self, window: usize, open: bool) -> Result<()> {
        self.widgets.window(window, open)?;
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
fn selected(m: &Memory, idler: usize) -> Option<Selection> {
    let first = panels::pages(m, idler).ok()?;
    let index = m.u32(idler + panels::CURRENT).ok()? as usize;
    let query = query(index)?;
    let page = m.ptr(first + 8 * index).ok()?;
    if page == 0 {
        return None;
    }
    let root = m.ptr(page + panels::ROOT).ok()?;
    if root == 0 || m.u8(root + GuiWindow::DEAD) != Ok(0) || !panels::visible(root + GuiWindow::GUI).unwrap_or_else(|| m.u8(root + GuiWindow::OPEN) == Ok(1)) {
        return None;
    }
    Some(Selection { query, page, root })
}

fn project(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, display: &mut Display) -> Result<()> {
    let selected = selected(m, idler);
    let context = lease.root();
    let active = selected.zip(context.viewer.acting_country());
    if let Some((host, old)) = display.owner {
        if !active.is_some_and(|(selection, _)| host.addr() == selection.root && old.same_context(&context)) {
            display.retire(m);
            STATE.take();
        }
    }
    let Some((Selection { query: q, page, root }, viewer)) = active else {
        return Ok(());
    };
    let host = HostWindowId::from_addr(root);
    display.owner = Some((host, context));
    DEMANDS.request(host, context, key(q)).map_err(|_| "governance demand refused")?;
    let Some(ResolvedDemand::Governance(snapshot)) = DEMANDS.read(&host, lease) else {
        return Ok(());
    };
    let live = || valid() && self::selected(m, idler) == selected;
    let mut view = View {
        widgets: WidgetPass::new(m, &live),
        host,
        viewer,
        manager: GuiManager::current(m)?.ok_or("missing GUI manager")?,
        tips: BTreeMap::new(),
        old: std::mem::take(&mut display.buttons),
        display,
        state: STATE.with_borrow(|s| *s),
    };
    match snapshot.as_ref() {
        Snapshot::Court(values) => view.court(root, values)?,
        Snapshot::Government(values) => view.government(page, root, values)?,
        Snapshot::Estates(values) => view.estates(idler, page, root, values)?,
        Snapshot::Empty => return Err("missing page data".into()),
    }
    view.widgets.refresh_scripted_host(root, viewer, viewer)?;
    if !tooltips::publish_host(host, lease.sequence(), view.tips) {
        return Err("governance tooltip capacity exceeded".into());
    }
    Ok(())
}
pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !valid() || !panels::uses_ordered_inputs() {
        return valid();
    }
    // Keep row ownership even if a setter interrupts the pass. Invalidate
    // partial input bindings before another signal can reach the page.
    let mut display = DISPLAY.take();
    let success = project(m, idler, lease, valid, &mut display).is_ok() && valid();
    if !success {
        display.buttons.clear();
        if let Some((host, _)) = display.owner {
            tooltips::retire_host(host);
        }
    }
    DISPLAY.set(display);
    success
}
