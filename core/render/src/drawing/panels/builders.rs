//! Project the open construction tool and ledger independently. Each owner
//! retains one demand. Sorting and visibility changes reuse its pinned data.
mod areas;
mod chart;
mod construction;
mod diplomacy;
mod hooks;
pub(in crate::drawing) use hooks::pick_province;
pub use hooks::show as open_builder_on_gui;
mod land;
mod ledger;
mod templates;
use super::{
    self as panels,
    actions::ApplyOutcome,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    page_demand::PageDemands,
    tooltips,
    widgets::{Button, Label, WidgetPass},
    DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot, PublishedReceiver, ResolvedDemand, Tag,
};
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{GuiListBox, GuiManager, GuiWindow, InGameIdler},
    points::Point,
};
use eu4_harmony_core_world::domain::builders::Composition;
use eu4_harmony_core_world::{
    domain::builders::{Command, Query, Row, Snapshot, Tab, Table},
    economy::GameText,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{CStr, CString},
};

const MACRO: usize = 0x1100;
const MINIMAP_ROOT: usize = 0x720;
const SAVE_DIALOG: usize = 0x1440;
const MODAL: usize = 0x1458;
const RAISE: usize = 0x60;
const TAB: usize = 0x38;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Builder,
    Ledger,
}
impl Kind {
    fn owner_offset(self) -> usize {
        match self {
            Self::Builder => MACRO,
            Self::Ledger => InGameIdler::OVERLAY,
        }
    }
    fn root(self) -> usize {
        match self {
            Self::Builder => 0x30,
            Self::Ledger => 0x38,
        }
    }
}
#[derive(Default, Clone, Copy)]
struct Sort {
    column: Option<usize>,
    descending: bool,
}
impl Sort {
    fn select(&mut self, i: usize) {
        self.descending = self.column == Some(i) && !self.descending;
        self.column = Some(i);
    }
    fn compare(self, cmp: std::cmp::Ordering) -> std::cmp::Ordering {
        if self.descending {
            cmp.reverse()
        } else {
            cmp
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
    Diplomacy(Tag),
    Estate(usize),
    Edit(Composition),
    LandTemplates(bool),
    Group(&'static [u8]),
    Close,
    Select(Query),
    Sort(usize),
    Filter(u16),
    Autonomy(usize),
    Series(usize),
    SeriesGroup(u16),
    Page(usize, usize),
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Intent {
    Local(Local),
    Cores(Tag, Box<[Command]>),
    Order(Tag, Command),
}
struct Binding {
    intent: Intent,
    order: Option<PublishedReceiver>,
    local: Option<PublishedLocalAction>,
}
struct Host {
    root: HostWindowId,
    owner: usize,
    context: PublicationRoot,
    query: Option<Query>,
    sort: Sort,
    groups: u16,
    autonomy: Option<usize>,
    group: &'static [u8],
    estate: Option<usize>,
    plans: [Composition; 2],
    chart: chart::Chart,
    highlights: BTreeMap<(Table, usize), usize>,
    shield_lists: BTreeMap<(usize, usize), panels::mechanics::overlap::Overlap>,
    land: land::Picker,
    bindings: BTreeMap<DisplayedObjectId, Binding>,
    lists: BTreeMap<usize, ManagedList<(Option<Query>, usize)>>,
    targets: BTreeMap<u32, DisplayedObjectId>,
    province_rows: BTreeMap<u32, usize>,
}
impl Host {
    fn hide(&mut self, kind: Kind) {
        self.bindings.clear();
        self.targets.clear();
        self.province_rows.clear();
        self.query = None;
        self.sort = Sort::default();
        DEMANDS.remove(&kind);
        tooltips::retire_host(self.root);
    }
    fn select(&mut self, q: Option<Query>) {
        if self.query != q {
            self.query = q;
            self.autonomy = None;
            self.chart.clear();
            self.sort = ledger::initial_sort(q);
            self.land.templates = false;
            self.targets.clear();
            self.province_rows.clear();
        }
    }
    fn bind(&mut self, kind: Kind, mut wanted: BTreeMap<DisplayedObjectId, Intent>) -> Result<()> {
        self.bindings.retain(|key, b| {
            if wanted.get(key) == Some(&b.intent) && panels::actions::published(*key).is_some() {
                wanted.remove(key);
                true
            } else {
                false
            }
        });
        for (button, intent) in wanted {
            let mut binding = Binding { intent: intent.clone(), order: None, local: None };
            match intent {
                Intent::Cores(actor, orders) => {
                    binding.local =
                        Some(local_actions::register(self.root, button, move |_, _| areas::core_all(button, actor, &orders)).ok_or("area command capacity")?);
                }
                Intent::Order(actor, cmd) => {
                    binding.order =
                        Some(PublishedReceiver::publish(self.root, button, Some(actor), DomainCommand::Builders(cmd)).ok_or("construction order capacity")?)
                }
                Intent::Local(action) => {
                    let root = self.root;
                    binding.local = Some(
                        local_actions::register(root, button, move |m, idler| apply(m, idler.addr(), kind, root, action))
                            .ok_or("construction navigation capacity")?,
                    );
                }
            }
            self.bindings.insert(button, binding);
        }
        Ok(())
    }
    fn rows(&mut self, w: &WidgetPass, list: usize, template: &[u8], keys: impl Iterator<Item = usize>) -> Result<Vec<usize>> {
        let Some(control) = GuiListBox::from_addr(list) else { return Ok(vec![]) };
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(vec![]) };
        let query = self.query.ok_or("list without active page")?;
        let page = (!ledger::reuse_slots(query, template)).then_some(query);
        let keys = keys.map(|i| (page, i)).collect::<Vec<_>>();
        let live = self.lists.entry(list).or_insert_with(|| ManagedList::new(control)).update(w, manager, template, &keys)?;
        // ManagedList retains each window until its key leaves the list.
        // A detached entry cannot be reused until its replacement is built.
        if template == b"default_listbox_entry" {
            let roots = live.iter().map(|r| r.root.addr()).collect::<std::collections::HashSet<_>>();
            self.highlights.retain(|&(_, root), _| roots.contains(&root));
            self.shield_lists.retain(|&(root, _), _| roots.contains(&root));
        }
        Ok(live.iter().map(|r| r.root.addr()).collect())
    }
}
struct LedgerButton {
    host: HostWindowId,
    button: DisplayedObjectId,
    context: PublicationRoot,
    _action: PublishedLocalAction,
}
thread_local! {
    static HOSTS: RefCell<BTreeMap<Kind, Host>> = const { RefCell::new(BTreeMap::new()) };
    static COMPANIES: RefCell<Option<PublicationRoot>> = const { RefCell::new(None) };
    static LEDGER_BUTTON: RefCell<Option<LedgerButton>> = const { RefCell::new(None) };
}
static DEMANDS: PageDemands<Kind> = PageDemands::new();
fn invalidate() {
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
}
const RESET_BUILDER: eu4_harmony_core_native::points::GameFunction<1> = eu4_harmony_core_native::points::GameFunction::at(0x11ca980);

pub fn close_builder_on_gui(m: &Memory, idler: usize, clearing: bool) -> Result<bool> {
    let owner = m.ptr(idler + MACRO)?;
    if owner == 0 {
        return Ok(false);
    }
    let root = m.ptr(owner + Kind::Builder.root())?;
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let open = w.is_sliding_open(root)?;
    if !open && !clearing {
        return Ok(false);
    }
    RESET_BUILDER.call(m, [owner])?;
    if open {
        let tools = m.ptr(owner + 8)?;
        let index = m.u32(owner + TAB)? as usize;
        if tools != 0 && index < Tab::ALL.len() {
            let tool = m.ptr(tools + index * 8)?;
            if tool != 0 {
                w.set(tool, 0x20, &[tool])?;
            }
        }
        w.slide_hide(root)?;
        invalidate();
    }
    panels::defer_native_pause_removal(HostWindowId::from_addr(owner));
    Ok(open)
}

fn hide_ledger(m: &Memory, owner: usize, root: usize) -> Result<()> {
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&Kind::Ledger) {
            host.hide(Kind::Ledger);
        }
    });
    WidgetPass::new(m, &panels::uses_ordered_inputs).window(root, false)?;
    panels::defer_native_pause_removal(HostWindowId::from_addr(owner));
    invalidate();
    Ok(())
}

pub fn toggle_ledger_on_gui(m: &Memory, idler: usize) -> Result<bool> {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() || idler == 0 || m.ptr(idler + SAVE_DIALOG)? != 0 {
        return Ok(false);
    }
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if menu != 0 && m.u8(menu + GuiWindow::OPEN)? != 0 {
        return Ok(false);
    }
    let modal = m.ptr(idler + MODAL)?;
    if modal != 0 {
        let window = m.ptr(modal + 8)?;
        if window != 0 && m.u8(window + GuiWindow::OPEN)? != 0 {
            return Ok(false);
        }
    }
    let owner = m.ptr(idler + Kind::Ledger.owner_offset())?;
    let root = if owner == 0 { 0 } else { m.ptr(owner + Kind::Ledger.root())? };
    if root == 0 {
        return Ok(false);
    }
    if m.u8(root + GuiWindow::OPEN)? != 0 {
        hide_ledger(m, owner, root)?;
    } else {
        panels::close_conflicting_panels(m, idler)?;
        let current =
            || panels::uses_ordered_inputs() && m.ptr(idler + Kind::Ledger.owner_offset()) == Ok(owner) && m.ptr(owner + Kind::Ledger.root()) == Ok(root);
        if !current() {
            return Ok(false);
        }
        let w = WidgetPass::new(m, &current);
        w.window(root, true)?;
        w.set(root, RAISE, &[root])?;
        m.write(owner + ledger::DIRTY, &[1])?;
        invalidate();
    }
    Ok(true)
}

pub fn ledger_button_on_gui(m: &Memory, idler: usize) -> Result<Option<DisplayedObjectId>> {
    Ok(ledger_control(m, idler)?.map(|(_, button)| button))
}

fn ledger_control(m: &Memory, idler: usize) -> Result<Option<(HostWindowId, DisplayedObjectId)>> {
    if idler == 0 || !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return Ok(None);
    }
    let minimap = m.ptr(idler + InGameIdler::MINIMAP)?;
    let root = if minimap == 0 { 0 } else { m.ptr(minimap + MINIMAP_ROOT)? };
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 {
        return Ok(None);
    }
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let button = w.find(root, GuiWindow::FIND_BUTTON, c"ledger_button")?;
    Ok((button != 0).then(|| (HostWindowId::from_addr(root), DisplayedObjectId::from_addr(button))))
}

fn bind_ledger(m: &Memory, idler: usize, context: PublicationRoot) -> Result<()> {
    let Some((host, button)) = ledger_control(m, idler)? else {
        LEDGER_BUTTON.take();
        return Ok(());
    };
    if LEDGER_BUTTON.with_borrow(|old| old.as_ref().is_some_and(|b| b.host == host && b.button == button && b.context.same_context(&context)))
        && panels::actions::published(button).is_some()
    {
        return Ok(());
    }
    LEDGER_BUTTON.take();
    let action = local_actions::register(host, button, |m, idler| {
        toggle_ledger_on_gui(m, idler.addr())?;
        Ok(ApplyOutcome::Rebuild)
    })
    .ok_or("ledger button capacity")?;
    LEDGER_BUTTON.set(Some(LedgerButton { host, button, context, _action: action }));
    Ok(())
}

pub(in crate::drawing) fn close_all_on_gui(m: &Memory, idler: usize) -> Result<()> {
    close_builder_on_gui(m, idler, false)?;
    let ledger = m.ptr(idler + Kind::Ledger.owner_offset())?;
    if ledger != 0 {
        let root = m.ptr(ledger + Kind::Ledger.root())?;
        if root != 0 && m.u8(root + GuiWindow::OPEN)? != 0 {
            hide_ledger(m, ledger, root)?;
        }
    }
    Ok(())
}

pub(super) fn open_companies(m: &Memory, idler: usize, context: PublicationRoot) -> Result<()> {
    open_tab_on_gui(m, idler, Tab::Land as u32)?;
    COMPANIES.replace(Some(context));
    Ok(())
}
pub(in crate::drawing) fn open_tab_on_gui(m: &Memory, idler: usize, tab: u32) -> Result<()> {
    panels::close_conflicting_panels(m, idler)?;
    open_builder_on_gui(m, m.ptr(idler + MACRO)?, tab)
}

fn apply(m: &Memory, idler: usize, kind: Kind, root: HostWindowId, action: Local) -> Result<ApplyOutcome> {
    if !panels::uses_ordered_inputs() || idler == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    let owner = m.ptr(idler + kind.owner_offset())?;
    if owner == 0 || m.ptr(owner + kind.root())? != root.addr() {
        return Ok(ApplyOutcome::Handled);
    }
    if let Local::Diplomacy(target) = action {
        diplomacy::open(m, idler, target)?;
    }
    let changed = HOSTS.with_borrow_mut(|hosts| -> Result<bool> {
        let Some(host) = hosts.get_mut(&kind).filter(|h| h.root == root && h.owner == owner) else { return Ok(false) };
        match action {
            Local::Diplomacy(_) | Local::Close => host.hide(kind),
            Local::Select(q) => {
                if let Some(tab) = construction::tab(q) {
                    m.write(owner + TAB, &(tab as u32).to_le_bytes())?
                }
                host.select(Some(q));
            }
            Local::Estate(id) => host.estate = (host.estate != Some(id)).then_some(id),
            Local::LandTemplates(show) => {
                host.select(Some(Query::Tab(Tab::Land)));
                m.write(owner + TAB, &(Tab::Land as u32).to_le_bytes())?;
                host.land.templates = show;
            }
            Local::Edit(plan) => host.plans[usize::from(plan.fleet)] = plan,
            Local::Filter(bit) => host.groups ^= bit,
            Local::Autonomy(column) => host.autonomy = (host.autonomy != Some(column)).then_some(column),
            Local::Page(from, to) => ledger::navigate(m, host, from, to)?,
            Local::SeriesGroup(mask) => host.chart.group(mask),
            Local::Series(i) => host.chart.toggle(i),
            Local::Sort(i) => host.sort.select(i),
            Local::Group(group) => {
                host.group = if host.group == group { b"" } else { group };
                host.select(Some(Query::Tab(Tab::Diplomacy)));
            }
        }
        Ok(true)
    })?;
    if changed {
        if matches!(action, Local::Close | Local::Diplomacy(_)) {
            let pass = WidgetPass::new(m, &panels::uses_ordered_inputs);
            match kind {
                Kind::Builder => {
                    close_builder_on_gui(m, idler, false)?;
                }
                Kind::Ledger => {
                    pass.window(root.addr(), false)?;
                    panels::defer_native_pause_removal(HostWindowId::from_addr(owner));
                }
            }
        }
        invalidate();
    }
    Ok(ApplyOutcome::Rebuild)
}
struct Pass<'a> {
    w: &'a WidgetPass<'a>,
    actor: Tag,
    wanted: BTreeMap<DisplayedObjectId, Intent>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
}
impl Pass<'_> {
    fn local(&mut self, root: usize, name: &CStr, action: Local) -> Result<Option<Button>> {
        if root == 0 {
            return Ok(None);
        }
        let b = self.w.button(root, name)?;
        if let Some(button) = b {
            self.w.enabled(button, true)?;
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(action));
        }
        Ok(b)
    }
    fn checkbox(&mut self, root: usize, checked: bool, name: &[u8], action: Local) -> Result<Option<Button>> {
        use eu4_harmony_core_native::objects::gui::checkbox;
        let at = game_string::with_string(self.w.m, name, |key| self.w.call(root, GuiWindow::FIND_CHECKBOX, &[root, key]))?;
        if at == 0 {
            return Ok(None);
        }
        self.w.m.write(at + checkbox::FRAME, &u32::from(checked).to_le_bytes())?;
        self.w.frame(panels::widgets::FrameTarget::Button(Button(at)), 1 + i32::from(checked))?;
        self.wanted.insert(DisplayedObjectId::from_addr(at), Intent::Local(action));
        Ok(Some(Button(at)))
    }
    fn label(&self, root: usize, name: &CStr, bytes: impl AsRef<[u8]>) -> Result<()> {
        if let Some(l) = self.w.row_label(root, name)? {
            self.w.text(l, bytes.as_ref())?
        }
        Ok(())
    }
    fn child(&self, root: usize, name: &[u8], show: bool) -> Result<usize> {
        let child = self.w.subwindow(root, name)?;
        if child != 0 {
            self.w.window(child, show)?
        }
        Ok(child)
    }
}
pub(super) fn points() -> Vec<Point> {
    let mut p = hooks::points();
    p.extend([
        Point::keep(0x828ab6, "48 83 b9 40 14 00 00 00", "Block ledger while save dialog is active").uses(&[SAVE_DIALOG]),
        Point::keep(0x828b2b, "48 8b 83 58 14 00 00 48 8b 48 08", "Block ledger while modal overlay is open").uses(&[MODAL, 8]),
        Point::keep(0x828ba8, "ff 50 60", "Raise the ledger window").uses(&[RAISE]),
        Point::keep(0x124973a, "48 8b 8e 20 07 00 00", "Minimap panel root window for ledger button").uses(&[MINIMAP_ROOT]),
        Point::keep(RESET_BUILDER,"40 53 48 83 ec 30 c6 41 70 00 48 8b d9 48 c7 81 88 00 00 00 00 00 00 00","clear macrobuilder tool").uses(&[0x70,0x88]),
        Point::keep(0x816faf,"48 8b 47 08 8b 4f 38 48 8b 0c c8 48 8b 01 ff 50 20 48 8b 4f 20 83 79 2c 30 75 0e 8b 51 30 45 33 c9 45 33 c0 e8 18 b0 00 00 48 8b 4f 30 b2 01 48 8b 01 ff 90 90 02 00 00","close active builder tool").uses(&[8,0x38,0x20,0x290,0x2c,0x30]),
    ]);
    p.extend(areas::points());
    p.extend(diplomacy::points());
    p.extend(ledger::points());
    p.extend(chart::points());
    p
}
pub(super) fn reset() {
    COMPANIES.take();
    LEDGER_BUTTON.take();
    hooks::reset();
    for (kind, mut host) in HOSTS.take() {
        host.hide(kind)
    }
    DEMANDS.reset()
}
pub(in crate::drawing) struct MapRows<'a> {
    pub root: HostWindowId,
    pub actor: Tag,
    pub query: Query,
    pub tab: Tab,
    pub groups: u16,
    pub rows: &'a [Row],
}
impl MapRows<'_> {
    pub fn includes(&self, row: &Row) -> bool {
        !row.territory || construction::territories(self.tab, self.groups)
    }
}

pub(in crate::drawing) enum MapBuilder<'a> {
    Closed,
    Open(Option<MapRows<'a>>),
}
pub(in crate::drawing) fn map_rows<'a>(m: &Memory, idler: usize, lease: Option<&'a PublicationLease<'_>>) -> Result<MapBuilder<'a>> {
    let owner = m.ptr(idler + MACRO)?;
    if owner == 0 {
        return Ok(MapBuilder::Closed);
    }
    let root = m.ptr(owner + Kind::Builder.root())?;
    if !WidgetPass::new(m, &|| lease.is_none_or(|l| !l.is_revoked())).is_sliding_open(root)? {
        return Ok(MapBuilder::Closed);
    }
    let page = HOSTS.with_borrow(|hosts| {
        let lease = lease?;
        let host = hosts.get(&Kind::Builder)?;
        if host.owner != owner || host.root.addr() != root || !host.context.same_context(&lease.root()) {
            return None;
        }
        let query = construction::demand(host.query?, host.groups);
        let tab = construction::tab(query)?;
        let rows = match DEMANDS.read(&Kind::Builder, lease) {
            Some(ResolvedDemand::Builders(data)) => match data.as_ref() {
                Snapshot::Provinces(rows) => rows.as_ref(),
                _ => &[],
            },
            _ => &[],
        };
        Some(MapRows { root: host.root, actor: lease.root().viewer.seen_as(), query, tab, groups: host.groups, rows })
    });
    Ok(MapBuilder::Open(page))
}

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, hosts: &mut BTreeMap<Kind, Host>) -> Result<()> {
    bind_ledger(m, idler, lease.root())?;
    let companies = COMPANIES.take().is_some_and(|root| root.same_context(&lease.root()));
    for kind in [Kind::Builder, Kind::Ledger] {
        let owner = m.ptr(idler + kind.owner_offset())?;
        let root = if owner == 0 { 0 } else { m.ptr(owner + kind.root())? };
        if hosts.get(&kind).is_some_and(|h| h.owner != owner || h.root.addr() != root || !h.context.same_context(&lease.root())) {
            let mut old = hosts.remove(&kind).unwrap();
            old.hide(kind);
            if old.owner == owner && old.root.addr() == root && m.u8(root + GuiWindow::DEAD)? == 0 {
                old.land.retire(m)?;
                for list in old.lists.values_mut() {
                    list.retire(m)?
                }
            }
        }
        let native_open =
            root != 0 && m.u8(root + GuiWindow::OPEN)? != 0 && (kind != Kind::Builder || m.i32(root + GuiWindow::SLIDE_STATE)? != GuiWindow::SLIDE_CLOSING);
        if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 || !panels::displayed_open(root, native_open) {
            if let Some(old) = hosts.get_mut(&kind) {
                old.hide(kind)
            }
            continue;
        }
        let live =
            || valid() && m.ptr(idler + kind.owner_offset()) == Ok(owner) && m.ptr(owner + kind.root()) == Ok(root) && m.u8(root + GuiWindow::DEAD) == Ok(0);
        let w = WidgetPass::new(m, &live);
        w.check()?;
        let host = hosts.entry(kind).or_insert_with(|| Host {
            root: HostWindowId::from_addr(root),
            owner,
            context: lease.root(),
            query: None,
            sort: Sort::default(),
            groups: 0,
            autonomy: None,
            group: b"",
            estate: None,
            plans: [Composition::new(false), Composition::new(true)],
            chart: chart::Chart::default(),
            highlights: BTreeMap::new(),
            shield_lists: BTreeMap::new(),
            land: land::Picker::default(),
            bindings: BTreeMap::new(),
            lists: BTreeMap::new(),
            targets: BTreeMap::new(),
            province_rows: BTreeMap::new(),
        });
        let mut pass = Pass { w: &w, actor: lease.root().viewer.seen_as(), wanted: BTreeMap::new(), tips: BTreeMap::new() };
        let q = match kind {
            Kind::Builder => construction::query(m.u32(owner + TAB)?, if companies { Some(Query::Companies) } else { host.query }),
            Kind::Ledger => ledger::query(&mut pass, host)?,
        };
        host.select(q);
        let snapshot = if let Some(q) = q {
            let q = construction::demand(q, host.groups);
            DEMANDS
                .request(kind, lease.root(), DemandKey::new(DemandScope::Viewer, PureOperation::Builders(q)))
                .map_err(|e| format!("builder demand {e:?}"))?;
            match DEMANDS.read(&kind, lease) {
                Some(ResolvedDemand::Builders(data)) => Some(data.as_ref()),
                _ => None,
            }
        } else {
            DEMANDS.remove(&kind);
            None
        };
        match kind {
            Kind::Builder => construction::project(&mut pass, idler, host, snapshot)?,
            Kind::Ledger => ledger::project(&mut pass, idler, host, snapshot)?,
        }
        w.refresh_scripted_host(root, pass.actor, pass.actor)?;
        w.check()?;
        host.bind(kind, pass.wanted)?;
        if !tooltips::publish_host(host.root, lease.sequence(), pass.tips) {
            return Err("builder tooltip capacity".into());
        }
    }
    Ok(())
}
pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() || idler == 0 || !valid() {
        return valid();
    }
    if m.ptr(idler) != Ok(m.at(eu4_harmony_core_native::objects::campaign::classes::MAP_MANAGER)) {
        reset();
        return valid();
    }
    let mut hosts = HOSTS.take();
    let result = update(m, idler, lease, valid, &mut hosts);
    if result.is_err() || !valid() {
        for (kind, host) in &mut hosts {
            host.hide(*kind)
        }
    }
    if !valid() {
        return false;
    }
    HOSTS.set(hosts);
    result.is_ok()
}
#[cfg(test)]
mod tests;
