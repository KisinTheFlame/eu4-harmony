//! Project the open construction tool and ledger independently. Each owner
//! retains one demand. Sorting and visibility changes reuse its pinned data.
mod areas;
mod buildings;
mod chart;
mod construction;
mod diplomacy;
mod flagship;
mod hooks;
mod hud;
mod land;
mod ledger;
mod map;
mod navy;
mod templates;

use super::{
    self as panels,
    actions::ApplyOutcome,
    page_demand::PageDemands,
    reconciler::*,
    tooltips,
    widgets::{Button, Label, WidgetPass},
    DisplayedObjectId, DomainCommand, HostWindowId, IdlerId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
#[cfg(test)]
use crate::host::PanelBus as _;
use crate::{
    layout::{SELECT_SHORTCUT, SHORTCUTS, TUTORIAL_SHORTCUTS},
    publication::{DemandKey, DemandScope, HoverContent, PureOperation},
};
pub use construction::{exploit_manpower, exploit_sailors, exploit_tax};
pub(super) use diplomacy::{right_press, RightPress};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::builders::Composition;
use eu4_harmony_core_domain::{
    builders::{Command, DiplomacyGroup, Query, Row, Snapshot, Tab, Table},
    economy::GameText,
    foreign::Outgoing,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions::TOGGLE_MENU, GuiListBox, GuiManager, GuiWindow, InGameIdler},
    points::Point,
};
pub(super) use flagship::open as open_flagship;
pub(super) use hooks::pick_flagship;
pub use hooks::pick_province;
pub use hooks::show as open_builder_on_gui;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::{CStr, CString},
};

const MACRO: usize = 0x1100;
pub const MINIMAP_ROOT: usize = 0x720;
const MINIMAP_SHORTCUT_INDICES: usize = 0x760;
pub const HUD_ROOT: usize = 0x1178;
pub const OBSERVER_SELECT_COUNTRY: usize = 0x5ba8;
const MESSAGE_LOG: usize = 0x12d0;
const COUNTRY_FILTER: usize = 0x458;
const GOTO_BOX: usize = 0x1428;
const SAVE_DIALOG: usize = 0x1440;
const MODAL: usize = 0x1458;
const RAISE: usize = 0x60;
const TAB: usize = 0x38;

const SHOW_GOTO: eu4_harmony_core_native::points::GameFunction<1> = eu4_harmony_core_native::points::GameFunction::at(0x1143840);
const UPDATE_SHORTCUT_BUTTON: eu4_harmony_core_native::points::GameFunction<3> = eu4_harmony_core_native::points::GameFunction::at(0x1249c40);
pub(super) const CLOSE_MAPMODE_LIST: eu4_harmony_core_native::points::GameFunction<1> = eu4_harmony_core_native::points::GameFunction::at(0x124aed0);
const REBUILD_MESSAGE_LOG: eu4_harmony_core_native::points::GameFunction<1> = eu4_harmony_core_native::points::GameFunction::at(0x1241cf0);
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

#[cfg(test)]
use hud::bind_ledger;
pub use hud::ledger_button_on_gui;
use hud::{bind_hud_buttons, clear_hud_buttons};
pub(super) use hud::{custom_mapmode_slot, cycle_custom_mapmode};
use Visibility::{Element, RowScripted, Scripted};
type Pass<'a, 'm> = Scope<'a, 'm, Intent>;
type Sort = TableSort<Option<usize>>;
impl Default for Sort {
    fn default() -> Self {
        Self::new(None, false)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
    Center(panels::ProvinceId),
    Flag { target: Tag, capital: Option<panels::ProvinceId> },
    Estate(usize),
    Edit(Composition),
    LandTemplates(bool),
    ImproveRelations,
    HeaderGroup(DiplomacyGroup),
    Close,
    Select(Query),
    Building(Query, usize),
    Sort(usize),
    Filter(u16),
    Series(usize),
    SeriesGroup(u16),
    Page(usize, usize),
    Bookmark(usize),
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Intent {
    Local(Local),
    Batch(Tag, Box<[Command]>),
    PromptBatch(Tag, Box<[Command]>, Box<eu4_harmony_core_domain::ConfirmPrompt>),
    Diplomat(Tag, Box<[Command]>),
    Order(Tag, Command),
    Prompt(Tag, Command, Box<eu4_harmony_core_domain::ConfirmPrompt>),
    Outgoing(Tag, Box<Outgoing>),
}

fn close_builder_edict_picker(_: &Memory, _: usize) {
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(display) = hosts.get_mut(&Kind::Builder) {
            if matches!(display.host.query, Some(Query::PickEdict(_))) {
                display.host.select(Some(Query::Edicts));
            }
        }
    });
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
}
fn submit_orders(button: DisplayedObjectId, actor: Tag, orders: &[Command]) -> Result<ApplyOutcome> {
    use crate::publication::{InputPayload, OrderedCommand, OrderedInput};
    let Some(root) = panels::ordered_root().filter(|r| r.viewer.acting_country() == Some(actor)) else { return Ok(ApplyOutcome::Handled) };
    let Some(binding) = panels::actions::published(button).map(|b| b.lifetime()) else { return Ok(ApplyOutcome::Handled) };
    let Some(stamp) = panels::panel_bus().capture_press(binding) else { return Ok(ApplyOutcome::Handled) };
    let inputs = orders
        .iter()
        .map(|cmd| {
            let command = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Builders(cmd.clone()) };
            OrderedInput::new(panels::next_input_serial(), stamp.session, stamp.incarnation, stamp.viewer_serial, InputPayload::Command { binding, command })
                .with_press(stamp)
        })
        .collect();
    panels::GuiInputs::batch(root, inputs).map_err(|e| format!("builder orders {e:?}"))?;
    Ok(ApplyOutcome::Rebuild)
}

impl From<Local> for Intent {
    fn from(action: Local) -> Self {
        Self::Local(action)
    }
}
fn click<I>(intent: Option<I>) -> Click<I> {
    match intent {
        Some(intent) => Click::Action { enabled: true, intent },
        None => Click::Decorative { enabled: false },
    }
}

impl Pass<'_, '_> {
    fn text(&mut self, name: &CStr, value: impl AsRef<[u8]>) -> Result<()> {
        self.field(LabelNode::new(name, Some(value.as_ref()), TipSpec::Empty).row()).map(drop)
    }
    fn panel(&mut self, name: &[u8], show: bool) -> Result<Option<GuiWindow>> {
        let window = self.widgets().subwindow(self.window().addr(), name)?;
        self.widgets().window(window, show)?;
        Ok(GuiWindow::from_addr(window))
    }
    fn page_rows(
        &mut self,
        name: &[u8],
        query: Option<Query>,
        template: &[u8],
        keys: impl IntoIterator<Item = usize>,
        render: impl FnMut(&mut Pass, usize) -> Result<()>,
    ) -> Result<()> {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        let query = query.ok_or("list without active page")?;
        let slot = if ledger::reuse_slots(query, template) { 0 } else { BuildHasherDefault::<DefaultHasher>::default().hash_one(query) };
        self.rows(ListSpec::auto(name), keys.into_iter().map(|k| RowSpec::new(k, template).slot(slot)), render)
    }
}
struct Display {
    canvas: HostReconciler<Intent>,
    host: Host,
}
impl Display {
    fn discard(&mut self) {
        self.canvas.discard();
        self.host.targets.clear();
        self.host.province_rows.clear();
        self.host.content_layout = None;
    }
    fn hide(&mut self, kind: Kind) {
        self.discard();
        let host = &mut self.host;
        host.query = None;
        host.sort = Sort::default();
        DEMANDS.remove(&kind);
    }
}
struct Host {
    root: HostWindowId,
    owner: usize,
    context: PublicationRoot,
    query: Option<Query>,
    sort: Sort,
    groups: u16,
    culture_title: GameText,
    estate: Subpanel<usize>,
    plans: [Composition; 2],
    chart: chart::Chart,
    highlights: BTreeMap<(Table, usize), usize>,

    templates: bool,
    buildings: buildings::Picker,
    content_layout: Option<construction::ContentLayout>,
    targets: BTreeMap<u32, DisplayedObjectId>,
    province_rows: BTreeMap<u32, usize>,
}
impl Host {
    fn new(root: HostWindowId, owner: usize, context: PublicationRoot) -> Self {
        Self {
            root,
            owner,
            context,
            query: None,
            sort: Sort::default(),
            groups: 0,
            culture_title: GameText::empty(),
            estate: Subpanel::Closed,
            plans: [Composition::new(false), Composition::new(true)],
            chart: chart::Chart::default(),

            highlights: BTreeMap::new(),
            templates: false,
            buildings: Default::default(),
            content_layout: None,
            targets: BTreeMap::new(),
            province_rows: BTreeMap::new(),
        }
    }
    fn select(&mut self, q: Option<Query>) {
        if self.query != q {
            self.query = q;
            self.chart.clear();
            self.sort = construction::initial_sort(q);
            self.templates = matches!(q, Some(Query::Train(Composition { fleet: false, .. })));
            self.targets.clear();
            self.province_rows.clear();
        }
    }
}
thread_local! {
    static HOSTS: RefCell<BTreeMap<Kind, Display>> = const { RefCell::new(BTreeMap::new()) };
    static COMPANIES: RefCell<Option<PublicationRoot>> = const { RefCell::new(None) };

}
static DEMANDS: PageDemands<Kind> = PageDemands::new();
#[cfg(feature = "dev")]
pub(super) fn inspection_roots(m: &Memory, idler: usize) -> Result<Vec<HostWindowId>> {
    let mut roots = Vec::new();
    let minimap = m.ptr(idler + InGameIdler::MINIMAP)?;
    if minimap != 0 {
        roots.push(HostWindowId::from_addr(m.ptr(minimap + MINIMAP_ROOT)?));
    }
    let hud = m.ptr(idler + HUD_ROOT)?;
    if hud != 0 && m.u8(hud + GuiWindow::DEAD)? == 0 {
        roots.push(HostWindowId::from_addr(hud));
        let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
        let container = w.subwindow(hud, b"message_window_container")?;
        if container != 0 {
            for name in [b"message_window".as_slice(), b"toggle_message_interface_window"] {
                let child = w.subwindow(container, name)?;
                if child != 0 {
                    roots.push(HostWindowId::from_addr(child));
                }
            }
        }
    }
    for kind in [Kind::Builder, Kind::Ledger] {
        let owner = m.ptr(idler + kind.owner_offset())?;
        if owner != 0 {
            roots.push(HostWindowId::from_addr(m.ptr(owner + kind.root())?));
        }
    }
    roots.extend(flagship::live(m, idler)?);
    Ok(roots)
}

#[cfg(feature = "dev")]
pub(super) fn has_checkbox(id: DisplayedObjectId, root: PublicationRoot) -> bool {
    HOSTS.with_borrow(|hosts| hosts.values().any(|d| d.host.context.same_context(&root) && d.canvas.intent(id).is_some()))
}

fn invalidate() {
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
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

pub fn close_other_builders_on_gui(m: &Memory, idler: usize) -> Result<()> {
    flagship::close(m, idler)?;
    let ledger = m.ptr(idler + Kind::Ledger.owner_offset())?;
    if ledger != 0 {
        let root = m.ptr(ledger + Kind::Ledger.root())?;
        if WidgetPass::new(m, &|| true).window_needs_hide(root)? {
            hide_ledger(m, ledger, root)?;
        }
    }
    Ok(())
}

pub fn close_all_on_gui(m: &Memory, idler: usize) -> Result<()> {
    close_builder_on_gui(m, idler, false)?;
    close_other_builders_on_gui(m, idler)
}

pub(super) fn open_companies(m: &Memory, idler: usize, context: PublicationRoot) -> Result<()> {
    open_tab_on_gui(m, idler, Tab::Land as u32)?;
    COMPANIES.replace(Some(context));
    Ok(())
}
pub fn open_tab_on_gui(m: &Memory, idler: usize, tab: u32) -> Result<()> {
    panels::close_conflicting_panels_keeping(m, idler, Some(panels::KeptMapPanel::MacroBuilder))?;
    open_builder_on_gui(m, m.ptr(idler + MACRO)?, tab)
}
pub(super) fn reopen_on_gui(m: &Memory, idler: usize) -> Result<()> {
    let owner = m.ptr(idler + MACRO)?;
    let raw = if owner == 0 { 0 } else { m.u32(owner + TAB)? };
    let tab = if (raw as usize) < Tab::ALL.len() { raw } else { 0 };
    open_tab_on_gui(m, idler, tab)
}

fn apply(m: &Memory, idler: usize, kind: Kind, root: HostWindowId, action: Local) -> Result<ApplyOutcome> {
    if !panels::uses_ordered_inputs() || idler == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    let owner = m.ptr(idler + kind.owner_offset())?;
    if owner == 0 || m.ptr(owner + kind.root())? != root.addr() {
        return Ok(ApplyOutcome::Handled);
    }
    if let Local::Center(province) = action {
        crate::host().center(m, idler, province)?;
        return Ok(ApplyOutcome::Handled);
    }
    if let Local::Flag { capital, .. } = action {
        if let Some(province) = capital {
            crate::host().center(m, idler, province)?;
        }
        return Ok(ApplyOutcome::Handled);
    }
    let changed = HOSTS.with_borrow_mut(|hosts| -> Result<bool> {
        let Some(display) = hosts.get_mut(&kind).filter(|d| d.host.root == root && d.host.owner == owner) else { return Ok(false) };
        let host = &mut display.host;
        match action {
            Local::Center(_) | Local::Flag { .. } => return Ok(false),
            Local::Close => display.hide(kind),
            Local::Building(q, at) => {
                buildings::select(&WidgetPass::new(m, &panels::uses_ordered_inputs), host, at)?;
                host.select(Some(q));
            }
            Local::Select(q) => {
                if let Some(tab) = construction::tab(q) {
                    m.write(owner + TAB, &(tab as u32).to_le_bytes())?
                }
                host.select(Some(q));
            }
            Local::Estate(id) => host.estate.toggle(id),
            Local::LandTemplates(show) => {
                host.select(Some(Query::Tab(Tab::Land)));
                m.write(owner + TAB, &(Tab::Land as u32).to_le_bytes())?;
                host.templates = show;
            }
            Local::Edit(plan) => host.plans[usize::from(plan.fleet)] = plan,
            Local::Filter(bit) => host.groups ^= bit,
            Local::Page(from, to) => ledger::navigate(m, host, from, to)?,
            Local::Bookmark(index) => ledger::toggle_bookmark(m, host, index)?,
            Local::SeriesGroup(mask) => host.chart.group(mask),
            Local::Series(i) => host.chart.toggle(i),
            Local::Sort(i) => host.sort.toggle(Some(i), |_| false),
            Local::ImproveRelations => {
                host.select(Some(Query::Tab(Tab::Diplomacy)));
            }
            Local::HeaderGroup(group) => {
                host.select(Some(Query::DiplomacyGroup(group)));
            }
        }
        Ok(true)
    })?;
    if changed {
        if matches!(action, Local::Close) {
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

pub(super) fn points() -> Vec<Point> {
    let mut p = hooks::points();
    p.extend([
        Point::keep(0x828ab6, "48 83 b9 40 14 00 00 00", "Block ledger while save dialog is active").uses(&[SAVE_DIALOG]),
        Point::keep(0x828b2b, "48 8b 83 58 14 00 00 48 8b 48 08", "Block ledger while modal overlay is open").uses(&[MODAL, 8]),
        Point::keep(0x828ba8, "ff 50 60", "Raise the ledger window").uses(&[RAISE]),
        Point::keep(0x124973a, "48 8b 8e 20 07 00 00", "Minimap panel root window for ledger button").uses(&[MINIMAP_ROOT]),
        Point::keep(SHOW_GOTO, "40 53 48 83 ec 20 48 8b d9 48 8b 49 30 48 8b 01", "Open the goto search window"),
        Point::keep(UPDATE_SHORTCUT_BUTTON, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 41", "Refresh a minimap shortcut button"),
        Point::keep(CLOSE_MAPMODE_LIST, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60 48", "Close the mapmode shortcut list"),
        Point::keep(REBUILD_MESSAGE_LOG, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Rebuild the message log after country filter closes"),
        Point::keep(RESET_BUILDER,"40 53 48 83 ec 30 c6 41 70 00 48 8b d9 48 c7 81 88 00 00 00 00 00 00 00","clear macrobuilder tool").uses(&[0x70,0x88]),
        Point::keep(0x816faf,"48 8b 47 08 8b 4f 38 48 8b 0c c8 48 8b 01 ff 50 20 48 8b 4f 20 83 79 2c 30 75 0e 8b 51 30 45 33 c9 45 33 c0 e8 18 b0 00 00 48 8b 4f 30 b2 01 48 8b 01 ff 90 90 02 00 00","close active builder tool").uses(&[8,0x38,0x20,0x290,0x2c,0x30]),
    ]);
    p.extend(areas::points());
    p.extend(construction::points());
    p.extend(buildings::points());
    p.extend(flagship::points());
    p.extend(diplomacy::points());
    p.extend(ledger::points());
    p.extend(chart::points());
    p
}
pub(super) fn reset() {
    flagship::reset();
    COMPANIES.take();
    clear_hud_buttons();
    hooks::reset();
    for (kind, mut host) in HOSTS.take() {
        host.hide(kind)
    }
    DEMANDS.reset()
}

pub use map::{map_rows, temporary_map_mode, MapBuilder, MapRows};

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, hosts: &mut BTreeMap<Kind, Display>) -> Result<()> {
    bind_hud_buttons(m, idler, lease)?;
    let companies = COMPANIES.take().is_some_and(|root| root.same_context(&lease.root()));
    let mut first_error = flagship::update(m, idler, lease, valid).err();
    for kind in [Kind::Builder, Kind::Ledger] {
        if !valid() {
            break;
        }
        let owner = m.ptr(idler + kind.owner_offset())?;
        let root = if owner == 0 { 0 } else { m.ptr(owner + kind.root())? };

        let live_host = root != 0 && m.u8(root + GuiWindow::DEAD)? == 0;
        if let Some(d) = hosts.get_mut(&kind) {
            if !live_host || d.host.owner != owner || d.host.root.addr() != root {
                d.hide(kind);
                d.canvas.retire(m, false);
                hosts.remove(&kind);
            } else if !d.host.context.same_context(&lease.root()) {
                d.hide(kind);
                d.canvas.attach(m, d.host.root, lease.root());
                let mut host = Host::new(d.host.root, owner, lease.root());
                if d.host.context.incarnation == host.context.incarnation {
                    host.highlights = std::mem::take(&mut d.host.highlights);
                }
                d.host = host;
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

        let id = HostWindowId::from_addr(root);
        let display = hosts.entry(kind).or_insert_with(|| Display { canvas: Default::default(), host: Host::new(id, owner, lease.root()) });
        let Display { canvas, host } = display;
        canvas.attach(m, id, lease.root());
        let step = (|| -> Result<()> {
            let w = WidgetPass::new(m, &live);
            w.check()?;

            let actor = lease.root().viewer.seen_as();
            let mut pass = canvas.begin_pass(&w, IdlerId::from_addr(idler))?;
            let q = match kind {
                Kind::Builder => construction::query(m.u32(owner + TAB)?, if companies { Some(Query::Companies) } else { host.query }),
                Kind::Ledger => ledger::query(&mut pass, host)?,
            };
            host.select(q);
            let snapshot = if let Some(q) = q {
                let q = construction::demand(q, host.groups, &host.plans);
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
                Kind::Builder => construction::project(&mut pass, host, snapshot)?,
                Kind::Ledger => ledger::project(&mut pass, host, snapshot)?,
            }

            let root = host.root;
            let context = host.context;
            canvas.commit_pass(&w, actor, Some(lease.sequence()), |button, intent| match intent {
                Intent::Batch(actor, orders) | Intent::Diplomat(actor, orders) => {
                    let id = button.id;
                    button.local(move |_, _| submit_orders(id, actor, &orders))
                }
                Intent::PromptBatch(actor, orders, prompt) => {
                    let commands: Box<[_]> = orders.iter().cloned().map(DomainCommand::Builders).collect();
                    button.confirm_batch(context, actor, commands, *prompt, None)
                }
                Intent::Order(actor, cmd) => button.command(actor, DomainCommand::Builders(cmd)),
                Intent::Prompt(actor, cmd, prompt) => {
                    let close =
                        matches!(cmd.action, eu4_harmony_core_domain::builders::Action::Area(eu4_harmony_core_domain::builders::areas::Change::Edict(_)))
                            .then_some(close_builder_edict_picker as fn(&Memory, usize));
                    button.confirm(context, actor, DomainCommand::Builders(cmd), *prompt, close)
                }
                Intent::Outgoing(target, outgoing) => button.local(move |m, idler| diplomacy::open_outgoing(m, idler, context, target, &outgoing)),
                Intent::Local(action) => button.local(move |m, idler| apply(m, idler.addr(), kind, root, action)),
            })
        })();
        if let Err(error) = step {
            if !valid() || lease.is_revoked() {
                display.discard();
                return Err(error);
            }
            display.hide(kind);
            first_error.get_or_insert(error);
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    Ok(())
}
pub fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() || idler == 0 || !valid() {
        return valid();
    }
    if m.ptr(idler) != Ok(m.at(eu4_harmony_core_native::objects::campaign::classes::MAP_MANAGER)) {
        reset();
        return valid();
    }
    let mut hosts = HOSTS.take();
    let result = update(m, idler, lease, valid, &mut hosts);
    if !valid() || lease.is_revoked() {
        for display in hosts.values_mut() {
            display.discard();
        }
        flagship::discard();
        clear_hud_buttons();
        HOSTS.set(hosts);
        return false;
    }
    HOSTS.set(hosts);
    if let Err(error) = result {
        if !lease.is_revoked() {
            panels::projection::log_domain_failure("builders", Some(lease.root()), error);
        }
        return false;
    }
    true
}
#[cfg(test)]
mod tests;
