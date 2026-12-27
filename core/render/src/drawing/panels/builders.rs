//! Project the open construction tool and ledger independently. Each owner
//! retains one demand. Sorting and visibility changes reuse its pinned data.
mod areas;
mod buildings;
mod chart;
mod construction;
mod diplomacy;
pub(super) use diplomacy::{right_press, RightPress};
mod flagship;
pub(super) use flagship::open as open_flagship;
mod hooks;
pub(in crate::drawing) use construction::{exploit_manpower, exploit_sailors, exploit_tax};
pub(super) use hooks::pick_flagship;
pub(in crate::drawing) use hooks::pick_province;
pub use hooks::show as open_builder_on_gui;
mod land;
mod ledger;
mod templates;
use super::{
    self as panels,
    actions::ApplyOutcome,
    bindings::BindingSet,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    page_demand::PageDemands,
    tooltips,
    widgets::{Button, Label, WidgetPass},
    DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
use crate::drawing::{
    minimap::{SELECT_SHORTCUT, SHORTCUTS, TUTORIAL_SHORTCUTS},
    publication::{DemandKey, DemandScope, HoverContent, PureOperation},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions::TOGGLE_MENU, GuiListBox, GuiManager, GuiWindow, InGameIdler},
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
const MINIMAP_SHORTCUT_INDICES: usize = 0x760;
const HUD_ROOT: usize = 0x1178;
pub(in crate::drawing) const OBSERVER_SELECT_COUNTRY: usize = 0x5ba8;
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
    Center(panels::ProvinceId),
    Diplomacy(Tag),
    Estate(usize),
    Edit(Composition),
    LandTemplates(bool),
    ImproveRelations,
    HeaderGroup(&'static [u8]),
    Group(&'static [u8]),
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
    Diplomat(Tag, Box<[Command]>),
    Order(Tag, Command),
    Prompt(Tag, Command, Box<eu4_harmony_core_world::domain::ConfirmPrompt>),
}
fn submit_orders(button: DisplayedObjectId, actor: Tag, orders: &[Command]) -> Result<ApplyOutcome> {
    use crate::drawing::publication::{InputPayload, OrderedCommand, OrderedInput};
    let Some(root) = panels::ordered_root().filter(|r| r.viewer.acting_country() == Some(actor)) else { return Ok(ApplyOutcome::Handled) };
    let Some(binding) = panels::actions::published(button).map(|b| b.lifetime()) else { return Ok(ApplyOutcome::Handled) };
    let Some(stamp) = panels::world_executor().capture_press(binding) else { return Ok(ApplyOutcome::Handled) };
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
pub(super) fn find_list(w: &WidgetPass, window: usize, name: &[u8]) -> Result<usize> {
    let smooth = panels::lists::smooth(w, window, name)?;
    if smooth != 0 {
        return Ok(smooth);
    }
    w.listbox(window, name)
}

pub(super) fn set_list_visible(w: &WidgetPass, list: usize, show: bool) -> Result<()> {
    if list == 0 {
        return Ok(());
    }
    if w.m.ptr(list)? == w.m.at(eu4_harmony_core_native::objects::gui::classes::SMOOTH_LIST_BOX) {
        panels::lists::smooth_visible(w, list, show)
    } else {
        w.visible(list + GuiListBox::ELEMENT, show)
    }
}

fn template_hash(template: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    template.hash(&mut hasher);
    hasher.finish()
}

struct Host {
    root: HostWindowId,
    owner: usize,
    context: PublicationRoot,
    query: Option<Query>,
    sort: Sort,
    groups: u16,
    diplomacy_actions: bool,
    group: &'static [u8],
    culture_title: GameText,
    estate: Option<usize>,
    plans: [Composition; 2],
    chart: chart::Chart,
    highlights: BTreeMap<(Table, usize), usize>,
    shield_lists: BTreeMap<(usize, usize), panels::mechanics::overlap::Overlap>,
    diplomat_lists: BTreeMap<usize, panels::mechanics::overlap::Overlap>,
    land: land::Picker,
    navy: flagship::NavyPicker,
    buildings: buildings::Picker,
    smooth_lists: BTreeMap<usize, panels::lists::ManagedSmoothList<(Query, u64, usize)>>,
    bindings: BindingSet<Intent>,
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
        self.diplomacy_actions = false;
        self.group = b"";
        self.sort = Sort::default();
        DEMANDS.remove(&kind);
        tooltips::retire_host(self.root);
    }
    fn select(&mut self, q: Option<Query>) {
        if self.query != q {
            let prev_tab = self.query.and_then(construction::tab);
            let next_tab = q.and_then(construction::tab);
            if prev_tab != next_tab {
                self.diplomacy_actions = false;
                self.group = b"";
            }
            if matches!(q, Some(Query::Diplomacy(_))) {
                self.diplomacy_actions = true;
            }
            self.query = q;
            self.chart.clear();
            self.sort = construction::initial_sort(q);
            self.land.templates = false;
            self.targets.clear();
            self.province_rows.clear();
        }
    }
    pub(super) fn retire_list(&mut self, m: &Memory, list: usize) -> Result<()> {
        if list == 0 {
            return Ok(());
        }
        if let Some(smooth) = self.smooth_lists.remove(&list) {
            smooth.retire(m)?;
        }
        if let Some(control) = self.lists.get_mut(&list) {
            control.retire(m)?;
        }
        Ok(())
    }
    fn bind(&mut self, kind: Kind, wanted: BTreeMap<DisplayedObjectId, Intent>) -> Result<()> {
        let root = self.root;
        let context = self.context;
        self.bindings.sync(root, wanted, |button, intent| match intent {
            Intent::Batch(actor, orders) | Intent::Diplomat(actor, orders) => {
                let id = button.id;
                button.local(move |_, _| submit_orders(id, actor, &orders))
            }
            Intent::Order(actor, cmd) => button.command(actor, DomainCommand::Builders(cmd)),
            Intent::Prompt(actor, cmd, prompt) => button.confirm(context, actor, DomainCommand::Builders(cmd), *prompt, None),
            Intent::Local(action) => button.local(move |m, idler| apply(m, idler.addr(), kind, root, action)),
        })
    }
    fn rows(&mut self, w: &WidgetPass, list: usize, template: &[u8], keys: impl Iterator<Item = usize>) -> Result<Vec<usize>> {
        if list != 0 && w.m.ptr(list)? == w.m.at(eu4_harmony_core_native::objects::gui::classes::SMOOTH_LIST_BOX) {
            let query = self.query.ok_or("list without active page")?;
            if construction::tab(query) == Some(Tab::Buildings) {
                if let Some(smooth) = self.smooth_lists.remove(&list) {
                    smooth.retire(w.m)?;
                }
                return self.buildings.rows(w, list, template, query, keys);
            }
            let tag = template_hash(template);
            let keys = keys.map(|k| (query, tag, k)).collect::<Vec<_>>();
            let rows = self.smooth_lists.entry(list).or_insert_with(|| panels::lists::ManagedSmoothList::new(list)).update(w, template, &keys)?;
            return Ok(rows.to_vec());
        }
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
struct HudButtons {
    minimap_host: HostWindowId,
    hud_host: HostWindowId,
    message_host: HostWindowId,
    ledger_button: DisplayedObjectId,
    custom_mapmodes: [DisplayedObjectId; 10],
    tutorial: bool,
    context: PublicationRoot,
    _actions: Vec<PublishedLocalAction>,
}
thread_local! {
    static HOSTS: RefCell<BTreeMap<Kind, Host>> = const { RefCell::new(BTreeMap::new()) };
    static COMPANIES: RefCell<Option<PublicationRoot>> = const { RefCell::new(None) };
    static HUD_BUTTONS: RefCell<Option<HudButtons>> = const { RefCell::new(None) };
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
    HOSTS.with_borrow(|hosts| hosts.values().any(|h| h.context.same_context(&root) && h.bindings.intent(id).is_some()))
}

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

pub(super) fn custom_mapmode_slot(button: DisplayedObjectId) -> Option<(usize, bool)> {
    HUD_BUTTONS.with_borrow(|hud| {
        let hud = hud.as_ref()?;
        let slot = hud.custom_mapmodes.iter().position(|&id| id == button)?;
        Some((slot, hud.tutorial))
    })
}

pub(super) fn cycle_custom_mapmode(m: &Memory, idler: usize, slot: usize, tutorial: bool, reverse: bool) -> Result<()> {
    let panel = m.ptr(idler + InGameIdler::MINIMAP)?;
    let root = if panel == 0 { 0 } else { m.ptr(panel + MINIMAP_ROOT)? };
    let settings = m.ptr(m.at(crate::drawing::SETTINGS))?;
    if panel == 0 || root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 || settings == 0 || slot >= 10 {
        return Ok(());
    }
    let groups = m.ptr(settings + if tutorial { TUTORIAL_SHORTCUTS } else { SHORTCUTS })?;
    if groups == 0 {
        return Ok(());
    }
    let modes = eu4_harmony_core_native::objects::ValVec::<i32>::from_addr(groups + slot * 0x18).ok_or("missing map shortcut group")?.read(m, 256)?;
    if modes.is_empty() {
        CLOSE_MAPMODE_LIST.call(m, [panel])?;
        return Ok(());
    }
    let indices = m.ptr(panel + MINIMAP_SHORTCUT_INDICES)?;
    if indices == 0 {
        return Ok(());
    }
    let idx_at = indices + slot * 4;
    let raw = m.i32(idx_at)?;
    let mut idx = if raw >= 0 && (raw as usize) < modes.len() { raw as usize } else { 0 };
    if m.i32(idler + 0x2c)? == modes[idx] {
        idx = if reverse { (idx + modes.len() - 1) % modes.len() } else { (idx + 1) % modes.len() };
    }
    m.write(idx_at, &(idx as u32).to_le_bytes())?;
    let mode = modes[idx];
    eu4_harmony_core_native::objects::map_rva::REFRESH.call(m, [idler, mode as usize, 0, 0])?;
    let name = CString::new(format!("custom_mapmode_{}", slot + 1)).unwrap();
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let button = w.find(root, GuiWindow::FIND_BUTTON, &name)?;
    if button != 0 {
        UPDATE_SHORTCUT_BUTTON.call(m, [panel, mode as usize, button])?;
    }
    game_string::with_string(m, name.as_bytes(), |s| SELECT_SHORTCUT.call(m, [panel, s]))?;
    CLOSE_MAPMODE_LIST.call(m, [panel])?;
    Ok(())
}

fn toggle_message_country_filter(m: &Memory, idler: usize) -> Result<()> {
    let menu = m.ptr(idler + InGameIdler::MENU)?;
    if menu != 0 && m.u8(menu + GuiWindow::OPEN)? != 0 {
        return Ok(());
    }
    let filter = m.ptr(idler + COUNTRY_FILTER)?;
    if filter == 0 {
        return Ok(());
    }
    let win = m.ptr(filter + 8)?;
    if win == 0 || m.u8(win + GuiWindow::DEAD)? != 0 {
        return Ok(());
    }
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    if m.u8(win + GuiWindow::OPEN)? != 0 {
        let log = m.ptr(idler + MESSAGE_LOG)?;
        if log != 0 {
            REBUILD_MESSAGE_LOG.call(m, [log])?;
        }
        w.window(win, false)?;
    } else {
        w.window(win, true)?;
        w.set(win, RAISE, &[win])?;
    }
    invalidate();
    Ok(())
}

fn message_window_root(m: &Memory, idler: usize) -> Result<usize> {
    let hud = m.ptr(idler + HUD_ROOT)?;
    if hud == 0 || m.u8(hud + GuiWindow::DEAD)? != 0 {
        return Ok(0);
    }
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let container = w.subwindow(hud, b"message_window_container")?;
    if container == 0 {
        return Ok(0);
    }
    let win = w.subwindow(container, b"message_window")?;
    Ok(if win != 0 && m.u8(win + GuiWindow::DEAD)? == 0 { win } else { 0 })
}

fn bind_hud_buttons(m: &Memory, idler: usize, lease: &PublicationLease<'_>) -> Result<()> {
    bind_hud(m, idler, lease.root(), lease.alerts.as_ref().is_some_and(|a| a.tutorial))
}

#[cfg(test)]
fn bind_ledger(m: &Memory, idler: usize, context: PublicationRoot) -> Result<()> {
    bind_hud(m, idler, context, false)
}

fn clear_hud_buttons() {
    if let Some(old) = HUD_BUTTONS.take() {
        tooltips::retire_host(old.message_host);
    }
}

fn bind_hud(m: &Memory, idler: usize, context: PublicationRoot, tutorial: bool) -> Result<()> {
    let Some((minimap_host, ledger_button)) = ledger_control(m, idler)? else {
        clear_hud_buttons();
        return Ok(());
    };
    let hud_raw = m.ptr(idler + HUD_ROOT)?;
    let hud_root = if hud_raw != 0 && m.u8(hud_raw + GuiWindow::DEAD)? == 0 { hud_raw } else { 0 };
    let hud_host = HostWindowId::from_addr(hud_root);
    let msg_root = message_window_root(m, idler)?;
    let message_host = HostWindowId::from_addr(msg_root);
    if HUD_BUTTONS.with_borrow(|old| {
        old.as_ref().is_some_and(|b| {
            b.minimap_host == minimap_host
                && b.hud_host == hud_host
                && b.message_host == message_host
                && b.ledger_button == ledger_button
                && b.tutorial == tutorial
                && b.context.same_context(&context)
        })
    }) && panels::actions::published(ledger_button).is_some()
    {
        return Ok(());
    }
    clear_hud_buttons();
    let w = WidgetPass::new(m, &panels::uses_ordered_inputs);
    let root = minimap_host.addr();
    let mut actions = Vec::with_capacity(18);
    type HudButtonHandler = Box<dyn Fn(&Memory, panels::IdlerId) -> Result<ApplyOutcome>>;
    let mut add = |host: HostWindowId, btn: usize, f: HudButtonHandler| -> Result<()> {
        if btn != 0 {
            let id = DisplayedObjectId::from_addr(btn);
            let act = local_actions::register(host, id, f).ok_or("HUD button capacity")?;
            actions.push(act);
        }
        Ok(())
    };
    add(
        minimap_host,
        ledger_button.addr(),
        Box::new(|m, idler| {
            toggle_ledger_on_gui(m, idler.addr())?;
            Ok(ApplyOutcome::Rebuild)
        }),
    )?;
    add(
        minimap_host,
        w.find(root, GuiWindow::FIND_BUTTON, c"menu_button")?,
        Box::new(|m, idler| {
            TOGGLE_MENU.call(m, [idler.addr()])?;
            Ok(ApplyOutcome::Rebuild)
        }),
    )?;
    add(
        minimap_host,
        w.find(root, GuiWindow::FIND_BUTTON, c"button_goto")?,
        Box::new(|m, idler| {
            let goto = m.ptr(idler.addr() + GOTO_BOX)?;
            if goto != 0 {
                SHOW_GOTO.call(m, [goto])?;
                invalidate();
            }
            Ok(ApplyOutcome::Rebuild)
        }),
    )?;
    add(
        minimap_host,
        w.find(root, GuiWindow::FIND_BUTTON, c"history_button")?,
        Box::new(|m, idler| {
            panels::mechanics::toggle(m, idler.addr(), eu4_harmony_core_world::domain::mechanics::Window::CountryHistory)?;
            Ok(ApplyOutcome::Rebuild)
        }),
    )?;
    add(
        minimap_host,
        w.find(root, GuiWindow::FIND_BUTTON, c"menubar_modifiers_button")?,
        Box::new(|m, idler| {
            panels::mechanics::toggle(m, idler.addr(), eu4_harmony_core_world::domain::mechanics::Window::TriggeredModifiers)?;
            Ok(ApplyOutcome::Rebuild)
        }),
    )?;
    let mut custom_mapmodes = [DisplayedObjectId::NONE; 10];
    for (slot, item) in custom_mapmodes.iter_mut().enumerate() {
        let name = CString::new(format!("custom_mapmode_{}", slot + 1)).unwrap();
        let btn = w.find(root, GuiWindow::FIND_BUTTON, &name)?;
        if btn != 0 {
            *item = DisplayedObjectId::from_addr(btn);
            add(
                minimap_host,
                btn,
                Box::new(move |m, idler| {
                    cycle_custom_mapmode(m, idler.addr(), slot, tutorial, false)?;
                    Ok(ApplyOutcome::Rebuild)
                }),
            )?;
        }
    }
    if hud_root != 0 {
        let select_btn = w.find(hud_root, GuiWindow::FIND_BUTTON, c"observer_select_country")?;
        add(
            hud_host,
            select_btn,
            Box::new(|m, idler| {
                m.write(idler.addr() + OBSERVER_SELECT_COUNTRY, &[1])?;
                Ok(ApplyOutcome::Handled)
            }),
        )?;
        let unselect_btn = w.find(hud_root, GuiWindow::FIND_BUTTON, c"observer_unselect")?;
        add(
            hud_host,
            unselect_btn,
            Box::new(|m, idler| {
                m.write(idler.addr() + OBSERVER_SELECT_COUNTRY, &[0])?;
                panels::close_country_pages(m, idler.addr())?;
                if let Some(root) = panels::ordered_root() {
                    panels::submit_input(root, crate::drawing::publication::InputPayload::ClearCountryInView)?;
                }
                Ok(ApplyOutcome::Rebuild)
            }),
        )?;
    }
    if msg_root != 0 {
        let msg_btn = w.find(msg_root, GuiWindow::FIND_BUTTON, c"menubar_msg_settings")?;
        add(
            message_host,
            msg_btn,
            Box::new(|m, idler| {
                toggle_message_country_filter(m, idler.addr())?;
                Ok(ApplyOutcome::Rebuild)
            }),
        )?;
        if m.base != 0 && m.u8(m.at(game_string::LOCALIZE_AT)).unwrap_or(0) != 0 {
            let mut msg_tips = BTreeMap::new();
            for (name, key) in
                [(c"msg_icons_filter_me", c"FILTER_ME"), (c"msg_icons_filter_interesting", c"FILTER_INTERESTING"), (c"msg_icons_filter_other", c"FILTER_OTHER")]
            {
                if let Some(control) = w.button_or_checkbox(msg_root, name)? {
                    let localized = game_string::localized(m, key.as_ptr() as usize)?;
                    if let Ok(main) = GameText::from_vec(localized) {
                        msg_tips.insert(DisplayedObjectId::from_addr(control.0), HoverContent::new(main, GameText::empty()));
                    }
                }
            }
            if !tooltips::publish_window_host(message_host, context, msg_tips) {
                return Err("message filter tooltip capacity".into());
            }
        }
    }
    HUD_BUTTONS.set(Some(HudButtons { minimap_host, hud_host, message_host, ledger_button, custom_mapmodes, tutorial, context, _actions: actions }));
    Ok(())
}

pub(in crate::drawing) fn close_all_on_gui(m: &Memory, idler: usize) -> Result<()> {
    flagship::close(m, idler)?;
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
        crate::drawing::meshes::picking::center(m, idler, province)?;
        return Ok(ApplyOutcome::Handled);
    }
    if let Local::Diplomacy(target) = action {
        diplomacy::open(m, idler, target)?;
    }
    let changed = HOSTS.with_borrow_mut(|hosts| -> Result<bool> {
        let Some(host) = hosts.get_mut(&kind).filter(|h| h.root == root && h.owner == owner) else { return Ok(false) };
        match action {
            Local::Center(_) => return Ok(false),
            Local::Diplomacy(_) | Local::Close => host.hide(kind),
            Local::Building(q, at) => {
                buildings::select(&WidgetPass::new(m, &panels::uses_ordered_inputs), host, at)?;
                host.select(Some(q));
            }
            Local::Select(q) => {
                if let Some(tab) = construction::tab(q) {
                    m.write(owner + TAB, &(tab as u32).to_le_bytes())?
                }
                if q == Query::Tab(Tab::Diplomacy) {
                    host.diplomacy_actions = false;
                    host.group = b"";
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
            Local::Page(from, to) => ledger::navigate(m, host, from, to)?,
            Local::Bookmark(index) => ledger::toggle_bookmark(m, host, index)?,
            Local::SeriesGroup(mask) => host.chart.group(mask),
            Local::Series(i) => host.chart.toggle(i),
            Local::Sort(i) => host.sort.select(i),
            Local::ImproveRelations => {
                host.diplomacy_actions = false;
                host.group = b"";
                host.select(Some(Query::Tab(Tab::Diplomacy)));
            }
            Local::HeaderGroup(group) => {
                host.diplomacy_actions = true;
                host.group = group;
                host.select(Some(Query::Tab(Tab::Diplomacy)));
            }
            Local::Group(group) => {
                host.diplomacy_actions = true;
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
        let Some(button) = self.w.checkbox(root, name, checked)? else { return Ok(None) };
        self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(action));
        Ok(Some(button))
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
        Point::keep(SHOW_GOTO, "40 53 48 83 ec 20 48 8b d9 48 8b 49 30 48 8b 01", "Open the goto search window"),
        Point::keep(UPDATE_SHORTCUT_BUTTON, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 41", "Refresh a minimap shortcut button"),
        Point::keep(CLOSE_MAPMODE_LIST, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60 48", "Close the mapmode shortcut list"),
        Point::keep(REBUILD_MESSAGE_LOG, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Rebuild the message log after country filter closes"),
        Point::keep(RESET_BUILDER,"40 53 48 83 ec 30 c6 41 70 00 48 8b d9 48 c7 81 88 00 00 00 00 00 00 00","clear macrobuilder tool").uses(&[0x70,0x88]),
        Point::keep(0x816faf,"48 8b 47 08 8b 4f 38 48 8b 0c c8 48 8b 01 ff 50 20 48 8b 4f 20 83 79 2c 30 75 0e 8b 51 30 45 33 c9 45 33 c0 e8 18 b0 00 00 48 8b 4f 30 b2 01 48 8b 01 ff 90 90 02 00 00","close active builder tool").uses(&[8,0x38,0x20,0x290,0x2c,0x30]),
    ]);
    p.extend(areas::points());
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
        match self.tab {
            Tab::Autonomy => row.autonomy > 0 || row.unrest > 0,
            Tab::Development | Tab::Exploit => true,
            _ => !row.territory || construction::territories(self.tab, self.groups),
        }
    }
}

pub(in crate::drawing) fn temporary_map_mode(m: &Memory, idler: usize, base: u32) -> Result<Option<Option<u32>>> {
    let owner = m.ptr(idler + MACRO)?;
    if owner == 0 {
        return Ok(None);
    }
    let root = m.ptr(owner + Kind::Builder.root())?;
    if !WidgetPass::new(m, &|| true).is_sliding_open(root)? {
        return Ok(None);
    }
    let hosted = panels::uses_ordered_inputs()
        .then(|| {
            HOSTS.with_borrow(|hosts| {
                let host = hosts.get(&Kind::Builder)?;
                (host.owner == owner && host.root.addr() == root).then_some(host.query?)
            })
        })
        .flatten();
    if let Some(current) = hosted {
        let active = construction::query(m.u32(owner + TAB)?, Some(current)).unwrap_or(current);
        let mode = match active {
            Query::Tab(Tab::States) | Query::Estates => Some(0x23),
            Query::Edicts | Query::PickEdict(_) => Some(0x24),
            Query::Investments | Query::Invest(_) => Some(0x48),
            Query::Companies | Query::Hire(_) => Some(0x49),
            Query::Tab(Tab::Diplomacy) => Some(1),
            Query::Diplomacy(_) => (base != 0x3b).then_some(0x30),
            _ => (base != 0x3b).then_some(0x30),
        };
        return Ok(Some(mode));
    }
    let index = m.u32(owner + TAB)? as usize;
    let Some(&tab) = Tab::ALL.get(index) else { return Ok(Some(None)) };
    if tab == Tab::States {
        return Ok(Some(Some(0x23)));
    }
    let tools = m.ptr(owner + 8)?;
    if tools == 0 {
        return Ok(Some(None));
    }
    let tool = m.ptr(tools + index * 8)?;
    if tool == 0 {
        return Ok(Some(None));
    }
    if tab == Tab::Diplomacy {
        let dialog = m.ptr(tool + 0x138)?;
        if dialog == 0 || m.u8(dialog + GuiWindow::OPEN)? == 0 || m.i32(tool + 0x150)? == 0x165 {
            return Ok(Some(Some(1)));
        }
    } else if m.i32(tool + 0xd8)? == 1 {
        return Ok(Some(Some(0x49)));
    }
    Ok(Some((base != 0x3b).then_some(0x30)))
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
            Some(ResolvedDemand::Builders(data)) => data.rows().unwrap_or_default(),
            _ => &[],
        };
        Some(MapRows { root: host.root, actor: lease.root().viewer.seen_as(), query, tab, groups: host.groups, rows })
    });
    Ok(MapBuilder::Open(page))
}

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, hosts: &mut BTreeMap<Kind, Host>) -> Result<()> {
    bind_hud_buttons(m, idler, lease)?;
    let companies = COMPANIES.take().is_some_and(|root| root.same_context(&lease.root()));
    let mut first_error = flagship::update(m, idler, lease, valid).err();
    for kind in [Kind::Builder, Kind::Ledger] {
        if !valid() {
            break;
        }
        let owner = m.ptr(idler + kind.owner_offset())?;
        let root = if owner == 0 { 0 } else { m.ptr(owner + kind.root())? };
        if hosts.get(&kind).is_some_and(|h| h.owner != owner || h.root.addr() != root || !h.context.same_context(&lease.root())) {
            let mut old = hosts.remove(&kind).unwrap();
            old.hide(kind);
            if old.owner == owner && old.root.addr() == root && m.u8(root + GuiWindow::DEAD)? == 0 {
                let _ = old.land.retire(m);
                let _ = old.navy.retire(m);
                let _ = old.buildings.retire(m);
                for (_, list) in std::mem::take(&mut old.smooth_lists) {
                    let _ = list.retire(m);
                }
                for list in old.lists.values_mut() {
                    let _ = list.retire(m);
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
        let host = hosts.entry(kind).or_insert_with(|| Host {
            root: HostWindowId::from_addr(root),
            owner,
            context: lease.root(),
            query: None,
            sort: Sort::default(),
            groups: 0,
            diplomacy_actions: false,
            group: b"",
            culture_title: GameText::empty(),
            estate: None,
            plans: [Composition::new(false), Composition::new(true)],
            chart: chart::Chart::default(),
            highlights: BTreeMap::new(),
            shield_lists: BTreeMap::new(),
            diplomat_lists: BTreeMap::new(),
            land: land::Picker::default(),
            navy: flagship::NavyPicker::default(),
            buildings: buildings::Picker::default(),
            smooth_lists: BTreeMap::new(),
            bindings: BindingSet::default(),
            lists: BTreeMap::new(),
            targets: BTreeMap::new(),
            province_rows: BTreeMap::new(),
        });
        let step = (|| -> Result<()> {
            let w = WidgetPass::new(m, &live);
            w.check()?;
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
            Ok(())
        })();
        if let Err(error) = step {
            host.hide(kind);
            if !valid() || lease.is_revoked() {
                return Err(error);
            }
            first_error.get_or_insert(error);
        }
    }
    if let Some(error) = first_error {
        return Err(error);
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
    if !valid() {
        for (kind, host) in &mut hosts {
            host.hide(*kind)
        }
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
