//! Mechanic windows read a single pinned publication. The GUI owns all
//! handles, list entries, and registrations. Closing a page retires its
//! demand even if the game keeps the same window for the next open.
mod grid;
mod hints;
pub use hints::SELECT_HINTS;
mod hooks;
pub(super) mod overlap;
mod project;
use super::{
    self as panels, actions::ApplyOutcome, bindings::BindingSet, lists::ManagedList, page_demand::PageDemands, tooltips, widgets::WidgetPass,
    DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot, ResolvedDemand, Tag,
};
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiWindow, InGameIdler},
    points::Point,
};
use eu4_harmony_core_world::{
    domain::mechanics::{Action, Choice, Command, Group, Page, Query, Row, Slot, Snapshot, StripKind, Window},
    economy::GameText,
};
use std::{cell::RefCell, collections::BTreeMap};
pub(super) fn points() -> Vec<Point> {
    let mut all = hooks::points();
    all.extend(hints::points());
    all.extend(project::celestial::points());
    all.extend(project::chronicle::points());
    all.extend(project::papal::points());
    all.extend(project::parliament::points());
    all.extend(project::religion::points());
    all.extend(grid::points());
    all.push(
        Point::keep(AGES, "48 89 5c 24 10 57 48 83 ec 20 48 8b f9 48 8b 99 48 06 00 00", "Open the ages popup from the top bar").uses(&[panels::topbar::IDLER]),
    );

    all
}

const STRIP: usize = 0x1198;
const KIND: usize = 0x10;
pub(super) const AGE_CLASS: usize = 0x1d24e30;
const AGE_ROOT: usize = 0x30;
const AGE_POINTER: usize = 0x48;
pub(super) const DISMISS: usize = 0x38;
const HRE_VOTE_BOX: usize = 0x498;
const HRE_VOTE_BOX_ROOT: usize = 0x178;
fn vote_box(m: &Memory, owner: usize) -> Result<usize> {
    let controller = if owner == 0 { 0 } else { m.ptr(owner + HRE_VOTE_BOX)? };
    if controller == 0 {
        Ok(0)
    } else {
        m.ptr(controller + HRE_VOTE_BOX_ROOT)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct View {
    slot: usize,
    root: usize,
    flag: Option<usize>,
    window: Window,
}
const HRE: View = View { slot: 0x1280, root: 0x28, flag: Some(0x30), window: Window::Empire };
const NATIVES: View = View { slot: 0x1270, root: 0xa0, flag: Some(0xc0), window: Window::Natives };
const CHINA: View = View { slot: 0x12c8, root: 0x3c0, flag: Some(0x440), window: Window::Celestial };
const PAPACY: View = View { slot: 0x1298, root: 0, flag: Some(8), window: Window::Papacy };
const PARLIAMENT: View = View { slot: 0x12c0, root: 0x30, flag: Some(0x38), window: Window::Parliament };
const FACTIONS: View = View { slot: 0x12b0, root: 0xa0, flag: None, window: Window::Factions };
const POWERS: View = View { slot: 0x12a0, root: 0x80, flag: Some(0), window: Window::GreatPowers };
// These two neighbors occupy strip slots too. Neither is the ages popup.
const RELIGION: View = View { slot: 0x1278, root: 0x190, flag: Some(0x1a0), window: Window::ReligiousReforms };
const BLESSINGS: View = View { slot: 0x1288, root: 0x28, flag: Some(0x30), window: Window::Blessings };
const TRIGGERED_MODIFIERS: View = View { slot: 0x10c0, root: 0x28, flag: None, window: Window::TriggeredModifiers };
const COUNTRY_HISTORY: View = View { slot: 0x12b8, root: 0x0, flag: Some(0x8), window: Window::CountryHistory };
const VIEWS: [View; 11] = [HRE, NATIVES, CHINA, PAPACY, PARLIAMENT, FACTIONS, POWERS, RELIGION, BLESSINGS, TRIGGERED_MODIFIERS, COUNTRY_HISTORY];
fn view(kind: StripKind) -> Option<View> {
    match kind {
        StripKind::Panel(w) => VIEWS.into_iter().find(|v| v.window == w),
        StripKind::Factions(_) => Some(FACTIONS),
        StripKind::Blessings => Some(BLESSINGS),
        StripKind::ReligiousReforms => Some(RELIGION),
        StripKind::Revolution { .. } => None,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Toggle,
    Show,
    Hide,
}
impl Mode {
    fn next(self, open: bool) -> bool {
        match self {
            Self::Toggle => !open,
            Self::Show => true,
            Self::Hide => false,
        }
    }
}
fn invalidate() {
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
}
fn set_view(m: &Memory, owner: usize, v: View, show: bool) -> Result<()> {
    if owner == 0 {
        return Ok(());
    }
    let root = m.ptr(owner + v.root)?;
    if root == 0 {
        return Ok(());
    }
    let valid = || (if show { panels::uses_ordered_inputs() } else { panels::ordered_mode() }) && m.ptr(owner + v.root) == Ok(root);
    let pass = WidgetPass::new(m, &valid);
    if !show {
        let q = Query::Window(v.window);
        HOSTS.with_borrow_mut(|hosts| {
            if let Some(host) = hosts.get_mut(&q) {
                host.hide()
            }
        });
    }
    if !show && v == CHINA {
        project::celestial::clear_shields(&pass, owner)?;
    }
    pass.window(root, show)?;
    if show && (v == BLESSINGS || v == PARLIAMENT || v == PAPACY) {
        let name: &[u8] = if v == BLESSINGS {
            b"blessing_selection"
        } else if v == PAPACY {
            b"golden_bulls_window"
        } else {
            b"select_new_issue_window"
        };
        pass.window(pass.subwindow(root, name)?, false)?;
    }
    if !show && v == HRE {
        pass.window(vote_box(m, owner)?, false)?;
    }
    pass.check()?;
    if let Some(offset) = v.flag {
        m.write(owner + offset, &[u8::from(show)])?
    }
    invalidate();
    Ok(())
}
fn close_others(m: &Memory, idler: usize, except: Option<View>) -> Result<()> {
    if idler == 0 {
        return Ok(());
    }
    for v in VIEWS {
        if Some(v) == except {
            continue;
        }
        let owner = m.ptr(idler + v.slot)?;
        if owner != 0 {
            let root = m.ptr(owner + v.root)?;
            if root != 0 && m.u8(root + GuiWindow::OPEN)? != 0 {
                set_view(m, owner, v, false)?
            }
        }
    }
    Ok(())
}
const AGES: eu4_harmony_core_native::points::GameFunction<1> = eu4_harmony_core_native::points::GameFunction::at(0x1437e20);

fn dismiss_ages(m: &Memory, idler: usize) -> Result<()> {
    if let Some(owner) = popup(m, idler)? {
        m.write(owner + DISMISS, &[1])?;
        invalidate();
    }
    Ok(())
}

pub(in crate::drawing) fn close_all_on_gui(m: &Memory, idler: usize) -> Result<()> {
    close_others(m, idler, None)?;
    dismiss_ages(m, idler)
}

pub(in crate::drawing) fn show_religious_reforms(m: &Memory, idler: usize) -> Result<()> {
    change(m, idler, RELIGION, Mode::Show)
}

pub(in crate::drawing) fn show_blessings(m: &Memory, idler: usize) -> Result<()> {
    change(m, idler, BLESSINGS, Mode::Show)
}

fn ages_enabled() -> bool {
    panels::with_active_lease(|lease| lease.publication().player().topbar.as_ref().is_some_and(|bar| bar.ages_enabled)) == Some(true)
}

pub(in crate::drawing) fn open_ages_on_gui(m: &Memory, idler: usize) -> Result<()> {
    if idler == 0 || !panels::on_gui_thread() || !panels::uses_ordered_inputs() {
        return Ok(());
    }
    let top = m.ptr(idler + panels::TOP)?;
    if top == 0 {
        return Ok(());
    }
    if popup(m, idler)?.is_some() {
        AGES.call(m, [top])?;
    } else if ages_enabled() {
        panels::close_conflicting_panels(m, idler)?;
        if panels::uses_ordered_inputs() && m.ptr(idler + panels::TOP)? == top {
            AGES.call(m, [top])?;
        }
    }
    Ok(())
}

pub(in crate::drawing) fn toggle(m: &Memory, idler: usize, window: Window) -> Result<()> {
    if let Some(v) = view(StripKind::Panel(window)) {
        change(m, idler, v, Mode::Toggle)?;
    }
    Ok(())
}
pub(in crate::drawing) fn show(m: &Memory, idler: usize, window: Window) -> Result<()> {
    if let Some(v) = view(StripKind::Panel(window)) {
        change(m, idler, v, Mode::Show)?;
    }
    Ok(())
}

fn change(m: &Memory, idler: usize, v: View, mode: Mode) -> Result<()> {
    if idler == 0 {
        return Ok(());
    }
    let owner = m.ptr(idler + v.slot)?;
    if owner == 0 {
        return Ok(());
    }
    let mut root = m.ptr(owner + v.root)?;
    let show = mode.next(root != 0 && m.u8(root + GuiWindow::OPEN)? != 0);
    if v == PAPACY && show {
        let valid = || panels::uses_ordered_inputs() && m.ptr(idler + v.slot) == Ok(owner);
        project::papal::ensure_root(&WidgetPass::new(m, &valid), owner)?;
        if !valid() {
            return Ok(());
        }
        root = m.ptr(owner + v.root)?;
    }
    if v == FACTIONS && show && (root == 0 || m.u8(root + GuiWindow::OPEN)? == 0) {
        hooks::BUILD_FACTIONS.call(m, [owner])?;
        if m.ptr(idler + v.slot)? != owner {
            return Ok(());
        }
        root = m.ptr(owner + v.root)?;
    }
    if root == 0 {
        return Ok(());
    }
    if show {
        panels::close_country_pages(m, idler)?;
        panels::clear_map_views(m, idler)?;
        dismiss_ages(m, idler)?;
        close_others(m, idler, Some(v))?
    }
    if m.ptr(idler + v.slot)? == owner && m.ptr(owner + v.root)? == root {
        set_view(m, owner, v, show)?
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Local {
    VoteBox { root: usize, show: bool },
    SortVotes(project::imperial::Sort),
    SortCardinals(project::papal::Sort),
    Center(eu4_harmony_core_world::domain::ProvinceId),
    Revolution { target: Tag, center: Option<eu4_harmony_core_world::domain::ProvinceId> },
    Toggle(View),
    Close(View),
    Dismiss(usize),
    Child { parent: usize, name: &'static [u8], show: bool },
    Diplomacy(Tag),
    Noop,
}
impl Local {
    fn apply(&self, m: &Memory, idler: usize) -> Result<ApplyOutcome> {
        if !panels::uses_ordered_inputs() || idler == 0 {
            return Ok(ApplyOutcome::Handled);
        }
        match *self {
            Self::VoteBox { root, show } => {
                let owner = m.ptr(idler + HRE.slot)?;
                let parent = if owner == 0 { 0 } else { m.ptr(owner + HRE.root)? };
                if live_window(m, parent)? && m.u8(parent + GuiWindow::OPEN)? != 0 && vote_box(m, owner)? == root && live_window(m, root)? {
                    let pass = WidgetPass::new(m, &panels::uses_ordered_inputs);
                    if show {
                        pass.set(root, GuiWindow::RAISE_NODE, &[root])?;
                    }
                    pass.window(root, show)?;
                }
            }
            Self::SortVotes(sort) => HOSTS.with_borrow_mut(|hosts| {
                if let Some(host) = hosts.get_mut(&Query::Window(Window::Empire)) {
                    host.vote_sort = sort;
                }
            }),
            Self::SortCardinals(sort) => HOSTS.with_borrow_mut(|hosts| {
                if let Some(host) = hosts.get_mut(&Query::Window(Window::Papacy)) {
                    host.cardinal_sort = sort;
                }
            }),
            Self::Center(id) => crate::drawing::meshes::picking::center(m, idler, id)?,
            Self::Revolution { target, center } => {
                panels::open_diplomacy(m, idler, target)?;
                if let Some(id) = center {
                    crate::drawing::meshes::picking::center(m, idler, id)?;
                    eu4_harmony_core_native::objects::map_rva::REFRESH.call(m, [idler, 0x45, 0, 0])?;
                }
            }
            Self::Toggle(v) => change(m, idler, v, Mode::Toggle)?,
            Self::Close(v) => change(m, idler, v, Mode::Hide)?,
            Self::Dismiss(owner) => {
                if popup(m, idler)? == Some(owner) {
                    m.write(owner + DISMISS, &[1])?
                }
            }
            Self::Child { parent, name, show } => {
                let pass = WidgetPass::new(m, &panels::uses_ordered_inputs);
                let window = pass.subwindow(parent, name)?;
                pass.window(window, show)?;
            }
            Self::Diplomacy(tag) => {
                if tag.normal() {
                    panels::open_diplomacy(m, idler, tag)?;
                }
            }
            Self::Noop => return Ok(ApplyOutcome::Handled),
        }
        Ok(ApplyOutcome::Rebuild)
    }
}
fn popup(m: &Memory, idler: usize) -> Result<Option<usize>> {
    let Some(idler) = InGameIdler::from_addr(idler) else { return Ok(None) };
    for dialog in idler.popups().read(m, 4096)? {
        if m.ptr(dialog.addr())? == m.at(AGE_CLASS) && m.u8(dialog.addr() + DISMISS)? == 0 {
            return Ok(Some(dialog.addr()));
        }
    }
    Ok(None)
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Intent {
    // Keep a registration for press identity even when left-click is disabled.
    RightOnly(EmpireClick),
    Local(Local),
    Select { child: usize, actor: Tag, command: Command, prompt: Option<eu4_harmony_core_world::domain::ConfirmPrompt> },
    Prompt(Tag, Command, eu4_harmony_core_world::domain::ConfirmPrompt),
    Order(Tag, Command),
}
struct Host {
    vote_sort: project::imperial::Sort,
    electoral_shields: BTreeMap<DisplayedObjectId, Tag>,
    textures: BTreeMap<DisplayedObjectId, GameText>,
    cardinal_sort: project::papal::Sort,
    council_lists: BTreeMap<usize, panels::lists::ManagedSmoothList<u64>>,
    root: HostWindowId,
    context: PublicationRoot,
    bindings: BindingSet<Intent>,
    overlaps: BTreeMap<usize, overlap::Overlap>,
    grids: BTreeMap<usize, grid::Grid>,
    lists: BTreeMap<usize, ManagedList<u64>>,
}
impl Host {
    fn new(root: HostWindowId, context: PublicationRoot) -> Self {
        Self {
            root,
            context,
            vote_sort: Default::default(),
            electoral_shields: BTreeMap::new(),
            textures: BTreeMap::new(),
            cardinal_sort: Default::default(),
            council_lists: BTreeMap::new(),
            bindings: BindingSet::default(),
            lists: BTreeMap::new(),
            grids: BTreeMap::new(),
            overlaps: BTreeMap::new(),
        }
    }
    fn bind(&mut self, desired: BTreeMap<DisplayedObjectId, Intent>) -> Result<()> {
        self.bindings.sync(self.root, desired, |button, intent| match intent {
            Intent::RightOnly(_) => button.local(|_, _| Ok(ApplyOutcome::Handled)),
            Intent::Select { child, actor, command, prompt } => {
                let context = self.context;
                button.local(move |m, idler| {
                    let valid = || panels::ordered_root().is_some_and(|root| root.same_context(&context));
                    if !valid() || !live_window(m, child)? || m.u8(child + GuiWindow::OPEN)? == 0 {
                        return Ok(ApplyOutcome::Handled);
                    }
                    let command = DomainCommand::Mechanic(command.clone());
                    let pass = WidgetPass::new(m, &valid);
                    pass.window(child, false)?;
                    if let Some(text) = prompt.clone() {
                        panels::map_prompts::confirm_domain(m, idler.addr(), context, actor, command, text, None)?;
                    } else {
                        let order = panels::OrderedCommand::Domain { actor: Some(actor), command };
                        panels::map_prompts::submit(context, [order]).map_err(|e| format!("mechanic selection refused: {e:?}"))?;
                    }
                    Ok(ApplyOutcome::Rebuild)
                })
            }
            Intent::Prompt(actor, command, text) => button.confirm(self.context, actor, DomainCommand::Mechanic(command), text, None),
            Intent::Local(action) => button.local(move |m, idler| action.apply(m, idler.addr())),
            Intent::Order(actor, command) => button.command(actor, DomainCommand::Mechanic(command)),
        })
    }
    fn hide(&mut self) {
        self.electoral_shields.clear();
        self.textures.clear();
        self.vote_sort = Default::default();
        self.bindings.clear();
        tooltips::retire_host(self.root);
    }
    fn retire(self) {
        tooltips::retire_host(self.root);
        // Attached rows are destroyed by the list's owner. Dropping these
        // handles must never dereference a replaced native window.
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum EmpireClick {
    Diplomacy { country: Tag, picker: usize },
    Revoke { actor: Tag, command: Command, prompt: eu4_harmony_core_world::domain::ConfirmPrompt },
}
pub(super) struct RightPress {
    root: HostWindowId,
    context: PublicationRoot,
    target: EmpireClick,
    lifetime: panels::BindingLifetime,
}
pub(super) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    HOSTS.with_borrow(|hosts| {
        let host = hosts.get(&Query::Window(Window::Empire))?;
        let target = match host.bindings.intent(button)? {
            Intent::RightOnly(click) => click.clone(),
            Intent::Select { child, .. } => EmpireClick::Diplomacy { country: *host.electoral_shields.get(&button)?, picker: *child },
            _ => return None,
        };
        let lifetime = panels::actions::published(button)?.lifetime();
        Some(RightPress { root: host.root, context: host.context, target, lifetime })
    })
}
impl RightPress {
    fn matches(&self, now: &Self) -> bool {
        self.root == now.root && self.target == now.target && self.lifetime == now.lifetime && self.context.same_context(&now.context)
    }

    pub(super) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(now) = right_press(button, true) else { return Ok(()) };
        let Some(context) = panels::ordered_root().filter(|root| root.same_context(&self.context)) else { return Ok(()) };
        if idler == 0 || !self.matches(&now) {
            return Ok(());
        }
        let owner = m.ptr(idler + HRE.slot)?;
        if owner == 0 || m.ptr(owner + HRE.root)? != self.root.addr() || !live_window(m, self.root.addr())? || m.u8(self.root.addr() + GuiWindow::OPEN)? == 0 {
            return Ok(());
        }
        match self.target {
            EmpireClick::Diplomacy { country, picker } => {
                if picker == vote_box(m, owner)? && live_window(m, picker)? && m.u8(picker + GuiWindow::OPEN)? != 0 {
                    panels::open_diplomacy(m, idler, country)?;
                }
            }
            EmpireClick::Revoke { actor, command, prompt } => {
                panels::map_prompts::confirm_domain(m, idler, context, actor, DomainCommand::Mechanic(command), prompt, None)?;
            }
        }
        Ok(())
    }
}
type Hosts = BTreeMap<Query, Host>;
thread_local! {
    static HOSTS: RefCell<Hosts> = const { RefCell::new(BTreeMap::new()) };
}
static DEMANDS: PageDemands<Query> = PageDemands::new();

fn key(q: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Mechanic(q))
}
fn retire(hosts: Hosts) {
    for (query, host) in hosts {
        DEMANDS.remove(&query);
        host.retire();
    }
}
pub(super) fn reset() {
    hints::reset();
    retire(HOSTS.take());
    DEMANDS.reset()
}

struct LivePage {
    open: bool,
    query: Query,
    owner: usize,
    root: usize,
}
fn live_window(m: &Memory, root: usize) -> Result<bool> {
    let Some(dead_at) = root.checked_add(GuiWindow::DEAD) else { return Ok(false) };
    Ok(root != 0 && m.u8(dead_at)? == 0)
}

#[cfg(feature = "dev")]
pub(super) fn inspection_roots(m: &Memory, idler: usize) -> Result<Vec<usize>> {
    let mut result = vec![vote_box(m, m.ptr(idler + HRE.slot)?)?];
    result.extend(roots(m, idler)?.into_iter().map(|page| page.root));
    result.extend(hints::inspection_roots(m)?);
    Ok(result)
}

#[cfg(feature = "dev")]
pub(super) fn right_only(id: DisplayedObjectId) -> bool {
    HOSTS.with_borrow(|hosts| hosts.values().any(|h| matches!(h.bindings.intent(id), Some(Intent::RightOnly(_)))))
}

fn roots(m: &Memory, idler: usize) -> Result<Vec<LivePage>> {
    let mut roots = vec![];
    let strip = m.ptr(idler + STRIP)?;
    if live_window(m, strip)? {
        roots.push(LivePage { open: true, query: Query::Strip, owner: idler, root: strip })
    }
    for v in VIEWS {
        let window = v.window;
        let owner = m.ptr(idler + v.slot)?;
        if owner == 0 {
            continue;
        }
        let Some(root_slot) = owner.checked_add(v.root) else { continue };
        let root = m.ptr(root_slot)?;
        if live_window(m, root)? {
            let Some(open_at) = root.checked_add(GuiWindow::OPEN) else { continue };
            roots.push(LivePage { open: panels::displayed_open(root, m.u8(open_at)? != 0), query: Query::Window(window), owner, root })
        }
    }
    if let Some(owner) = popup(m, idler)? {
        if let Some(root_slot) = owner.checked_add(AGE_ROOT) {
            let root = m.ptr(root_slot)?;
            if live_window(m, root)? {
                roots.push(LivePage { open: true, query: Query::Window(Window::Ages), owner, root })
            }
        }
    }
    Ok(roots)
}

pub(in crate::drawing) fn open_country_page(m: &Memory, idler: usize, index: usize) -> Result<Option<usize>> {
    let Ok(first) = panels::pages(m, idler) else { return Ok(None) };
    if index >= panels::TABS.len() {
        return Ok(None);
    }
    let page = m.ptr(first + 8 * index)?;
    if page == 0 {
        return Ok(None);
    }
    let root = m.ptr(page + panels::ROOT)?;
    Ok((live_window(m, root)? && panels::displayed_open(root, m.u8(root + GuiWindow::OPEN)? != 0)).then_some(page))
}

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    crate::drawing::minimap::project_shortcuts(m, idler, lease, valid)?;
    hints::update(m, idler, lease, valid)?;
    let live = roots(m, idler)?;
    let mut old = HOSTS.take();
    let mut active = Hosts::new();
    let mut first_error = None;
    for LivePage { query, owner, root, open } in live {
        if !valid() {
            break;
        }
        let id = HostWindowId::from_addr(root);
        if let Some(mut host) = old.remove(&query) {
            if id == host.root && host.context.same_context(&lease.root()) {
                active.insert(query.clone(), host);
            } else {
                if id == host.root {
                    for list in host.lists.values_mut() {
                        let _ = list.retire(m);
                    }
                }
                DEMANDS.remove(&query);
                host.retire()
            }
        }
        if !open {
            if let Some(host) = active.get_mut(&query) {
                host.hide()
            }
            continue;
        }
        let host = active.entry(query.clone()).or_insert_with(|| Host::new(id, lease.root()));
        let still_live = || {
            valid()
                && m.u8(root + GuiWindow::DEAD) == Ok(0)
                && match query {
                    Query::Strip => m.ptr(idler + STRIP) == Ok(root),
                    Query::Window(Window::Ages) => m.ptr(owner + AGE_ROOT) == Ok(root),
                    Query::Window(w) => view(StripKind::Panel(w)).is_some_and(|v| m.ptr(idler + v.slot) == Ok(owner) && m.ptr(owner + v.root) == Ok(root)),
                    Query::Empty | Query::Hints(_) => false,
                }
        };
        let step = (|| -> Result<()> {
            let pass = WidgetPass::new(m, &still_live);
            pass.check()?;
            DEMANDS.request(query.clone(), lease.root(), key(query.clone())).map_err(|e| format!("mechanic demand: {e:?}"))?;
            let snapshot = match DEMANDS.read(&query, lease) {
                Some(ResolvedDemand::Mechanic(data)) => Some(data.as_ref()),
                _ => None,
            };
            project::run(&pass, idler, owner, host, lease, &query, snapshot)?;
            pass.check()
        })();
        if let Err(error) = step {
            host.electoral_shields.clear();
            host.bindings.clear();
            tooltips::retire_host(host.root);
            if !valid() || lease.is_revoked() {
                first_error = Some(error);
                break;
            }
            first_error.get_or_insert(error);
        }
    }
    retire(old);
    if valid() {
        HOSTS.set(active)
    } else {
        retire(active)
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
    if let Err(e) = update(m, idler, lease, valid) {
        if valid() && !lease.is_revoked() {
            panels::projection::log_domain_failure("mechanics", Some(lease.root()), e);
        }
        return false;
    }
    valid()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{
        panels::{test_publication_lock, world_executor},
        publication::{Revision, SessionId, Viewer},
    };
    use std::collections::{BTreeSet, HashSet};
    #[test]
    fn window_routes_and_transitions_are_local() {
        for open in [false, true] {
            assert_ne!(Mode::Toggle.next(open), open);
            assert!(Mode::Show.next(open));
            assert!(!Mode::Hide.next(open));
        }
        assert_eq!(view(StripKind::Panel(Window::Ages)), None);
        assert_eq!(view(StripKind::Panel(Window::GreatPowers)), Some(POWERS));
        assert_eq!(view(StripKind::Blessings), Some(BLESSINGS));
        assert_eq!(view(StripKind::ReligiousReforms), Some(RELIGION));
        assert_eq!(view(StripKind::Revolution { target: Tag(1), center: None }), None);
        let mut slots = BTreeSet::new();
        for v in VIEWS {
            assert!(slots.insert(v.slot));
            assert_eq!(view(StripKind::Panel(v.window)), Some(v));
        }
    }
    #[test]
    fn closing_a_mechanic_retires_only_its_demand() {
        let _guard = test_publication_lock();
        let bus = world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let demands = PageDemands::new();
        let mut queries = vec![Query::Empty, Query::Strip, Query::Window(Window::Ages), Query::Hints(Box::default())];
        queries.extend(VIEWS.iter().map(|v| Query::Window(v.window)));
        let keys: Vec<_> = queries.iter().cloned().map(key).collect();
        assert_eq!(keys.len(), 15);
        assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), 15);
        assert_eq!(keys.iter().collect::<HashSet<_>>().len(), 15);
        for q in &queries {
            demands.request(q.clone(), root, key(q.clone())).unwrap();
        }
        bus.publish_initial(Revision::new(1), |b| {
            for k in keys {
                b.insert_demand(k, ResolvedDemand::Mechanic(Box::new(Snapshot::Empty)))?
            }
            Ok(())
        })
        .unwrap();
        let lease = bus.acquire().unwrap();
        let ages = Query::Window(Window::Ages);
        assert!(demands.read(&ages, &lease).is_some());
        demands.remove(&ages);
        assert!(demands.read(&ages, &lease).is_none());
        assert!(demands.read(&Query::Strip, &lease).is_some());
        demands.reset();
        assert!(demands.read(&Query::Strip, &lease).is_none());
        drop(lease);
    }

    extern "C" fn record_hide(gui: usize) -> usize {
        unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0 };
        0
    }

    #[test]
    fn ages_dismissal_precedes_the_published_dlc_check() {
        use eu4_harmony_core_native::{
            points::register_checked,
            test_image::{Image, Object},
        };
        extern "C" fn toggle(top: usize) {
            unsafe { *(top as *mut u8) += 1 }
        }
        let _lock = test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let bus = world_executor();
        let tag = Tag(1);
        bus.install_world(true, SessionId::FIRST, Viewer::Player(tag)).unwrap();
        let image = Image::new();
        image.function(AGES.rva(), toggle as *const ());
        let m = image.memory();
        let top = Object::new(8);
        let idler = Object::new(0x6000).u64(panels::TOP, top.at() as u64);
        let popup = Object::new(0x60).u64(0, m.at(AGE_CLASS) as u64);
        let open = Object::new(0x6000).u64(panels::TOP, top.at() as u64).list(InGameIdler::POPUPS, vec![(popup, false)]);
        for (revision, enabled) in [(1, false), (2, true)] {
            bus.publish_initial(Revision::new(revision), |b| {
                let bar = eu4_harmony_core_world::domain::PublishedTopbar { ages_enabled: enabled, ..Default::default() };
                b.set_player(panels::PublishedPlayerState { session_sender: tag, actor_country: Some(tag), topbar: Some(bar), ..Default::default() })?;
                Ok(())
            })
            .unwrap();
            let _pass = panels::GuiPassGuard::enter(m, None);
            open_ages_on_gui(m, idler.at()).unwrap();
            assert_eq!(m.u8(top.at()), Ok(u8::from(enabled)));
            open_ages_on_gui(m, open.at()).unwrap();
            assert_eq!(m.u8(top.at()), Ok(1 + u8::from(enabled)));
            top.set(0, &[0]);
        }
    }

    #[test]
    fn empire_right_only_press_expires_after_rebinding_or_reopening() {
        let _guard = test_publication_lock();
        let context = world_executor().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let button = DisplayedObjectId::from_addr(27);
        let query = Query::Window(Window::Empire);
        let bind = |country| {
            HOSTS.with_borrow_mut(|hosts| {
                let host = hosts.entry(query.clone()).or_insert_with(|| Host::new(HostWindowId::from_addr(26), context));
                let target = EmpireClick::Diplomacy { country, picker: 28 };
                host.bind(BTreeMap::from([(button, Intent::RightOnly(target))])).unwrap();
            });
            right_press(button, true).unwrap()
        };
        let held = bind(Tag(1));
        assert!(right_press(button, false).is_none());
        assert!(held.matches(&bind(Tag(1))));
        assert!(!held.matches(&bind(Tag(2))));
        let rebound = bind(Tag(1));
        assert!(!held.matches(&rebound));
        HOSTS.with_borrow_mut(|hosts| hosts.get_mut(&query).unwrap().hide());
        assert!(right_press(button, true).is_none());
        assert!(!rebound.matches(&bind(Tag(1))));
        HOSTS.with_borrow_mut(|hosts| hosts.remove(&query).unwrap().retire());
    }

    #[test]
    fn closing_empire_view_also_hides_its_vote_box() {
        use eu4_harmony_core_native::{objects::gui::window_gui, test_image::Object};
        let _guard = test_publication_lock();
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let m = Memory { base: 0 };
        let vtable = Object::new(window_gui::HIDE + 8).u64(window_gui::HIDE, record_hide as *const () as usize as u64);
        let root = Object::new(0x120).u64(GuiWindow::GUI, vtable.at() as u64).u8(GuiWindow::OPEN, 1);
        let picker = Object::new(0x120).u64(GuiWindow::GUI, vtable.at() as u64).u8(GuiWindow::OPEN, 1);
        let controller = Object::new(HRE_VOTE_BOX_ROOT + 8).u64(HRE_VOTE_BOX_ROOT, picker.at() as u64);
        let owner = Object::new(HRE_VOTE_BOX + 8).u64(HRE.root, root.at() as u64).u64(HRE_VOTE_BOX, controller.at() as u64).u8(0x30, 1);
        set_view(&m, owner.at(), HRE, false).unwrap();
        assert_eq!(m.u8(root.at() + GuiWindow::OPEN).unwrap(), 0);
        assert_eq!(m.u8(picker.at() + GuiWindow::OPEN).unwrap(), 0);
        assert_eq!(m.u8(owner.at() + 0x30).unwrap(), 0);
    }
}
