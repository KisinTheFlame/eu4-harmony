//! GUI ownership for the diplomacy, trade and subjects country pages.
pub(super) mod diplomacy;
mod hooks;
#[cfg(test)]
mod tests;
mod view;
use view::{available, shield};
mod subjects;
pub(super) mod trade;
use super::{
    self as panels, actions::ApplyOutcome, local_actions, page_demand::PageDemands, reconciler::*, widgets::WidgetPass, DisplayedObjectId, DomainCommand,
    GameText, HostWindowId, IdlerId, PublicationLease, ResolvedDemand, Tag,
};
use crate::publication::{DemandKey, DemandScope, PureOperation};
use crate::reconciler::Visibility::{Element, RowScripted, Scripted};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::foreign::{Choice, Command, Query, Snapshot, Tab, Target};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{gui::diplomacy_page, GuiWindow},
    points::Point,
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    ffi::CStr,
};

const SUBJECTS_LOCKED: usize = 0x12eb;
const QUERY: usize = 0xa78;
const SUBJECT_VIEWER: usize = 0xc0;
const SELECTED_SUBJECT: usize = 0xc8;
pub(crate) const CAPTION: usize = 0x290;
pub(super) fn points() -> Vec<Point> {
    let mut points = hooks::points();
    points.extend(diplomacy::header::points());
    points.extend(diplomacy::actions::points());
    points.extend(diplomacy::points());
    points.extend(subjects::company_points());
    points.push(trade::focus_point());
    points.push(Point::keep(0x101db5f, "4c 8b 81 68 01 00 00", "Trade row icon left clicks").uses(&[trade::LEFT_CLICKS]));
    points
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Page {
    Diplomacy = 4,
    Trade = 5,
    Subjects = 12,
}
impl Page {
    const fn class(self) -> usize {
        match self {
            Self::Diplomacy => diplomacy_page::CLASS,
            Self::Trade => 0x1d50918,
            Self::Subjects => 0x1d440b8,
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    #[default]
    Name,
    Opinion,
    Income,
    Power,
    Total,
    Value,
    Merchant,
    Home,
    Available,
    Collect,
    Tariff,
    Kind,
    Liberty,
    Army,
    Navy,
    Rival,
    Relation,
    Bonus,
    TradePower,
    Action,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Rivals,
    Vassals,
    Focus,
    Colonies,
    Subject(Tag),
}

struct State {
    sort: TableSort<Sort>,
    filter: u8,
    expanded: BTreeSet<u32>,
    menu: Subpanel<Menu>,
    replace_rival: Option<Tag>,
    rival_sort: TableSort<Sort>,
    merchant: Subpanel<i32>,
    subjects_page: bool,
    overlord_mode: bool,
    interaction: Option<u32>,
}
impl Default for State {
    fn default() -> Self {
        Self::for_page(Page::Diplomacy)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Local {
    Sort(Sort),
    Filter(u8),
    Select(Tag),
    Tab(Tab),
    Category(u32),
    Rivals(bool),
    ReplaceRival(Tag, Option<eu4_harmony_core_domain::ConfirmPrompt>),
    RivalSort(Sort),
    Vassals(bool),
    Merchant(Option<i32>),
    TradeNode(Option<eu4_harmony_core_domain::foreign::TradeDestination>),
    Diplomacy(Tag),
    Subject(Option<Tag>),
    Colonies(bool),
    ToggleOverlord,
    AllFocus(bool),
    Interaction(Option<u32>),
}
impl State {
    fn for_page(page: Page) -> Self {
        Self {
            subjects_page: page == Page::Subjects,
            sort: TableSort::new(if page == Page::Trade { Sort::Power } else { Sort::Name }, page == Page::Subjects),
            rival_sort: TableSort::new(Sort::Name, false),
            filter: 0,
            expanded: BTreeSet::new(),
            menu: Subpanel::Closed,
            replace_rival: None,
            merchant: Subpanel::Closed,
            overlord_mode: false,
            interaction: None,
        }
    }
    fn subject(&self) -> Option<Tag> {
        match self.menu.current() {
            Some(Menu::Subject(tag)) => Some(tag),
            _ => None,
        }
    }
    fn change(&mut self, action: &Local) {
        match *action {
            Local::Sort(s) => {
                let keep = self.subjects_page && self.sort.descending;
                self.sort.toggle(s, |_| keep);
            }
            Local::Filter(f) => self.filter = f,
            Local::Category(c) => {
                if !self.expanded.insert(c) {
                    self.expanded.remove(&c);
                }
            }
            Local::Rivals(show) => {
                self.replace_rival = None;
                if show {
                    self.menu = Subpanel::Open(Menu::Rivals);
                } else if self.menu.is_open(Menu::Rivals) {
                    self.menu.close();
                }
            }
            Local::ReplaceRival(tag, _) => {
                self.change(&Local::Rivals(true));
                self.replace_rival = Some(tag);
            }
            Local::Vassals(show) => {
                if show {
                    self.replace_rival = None;
                    self.menu = Subpanel::Open(Menu::Vassals);
                } else if self.menu.is_open(Menu::Vassals) {
                    self.menu.close();
                }
            }
            Local::RivalSort(sort) => self.rival_sort.toggle(sort, |_| false),
            Local::Merchant(node) => self.merchant = node.map_or(Subpanel::Closed, Subpanel::Open),
            Local::TradeNode(_) | Local::Diplomacy(_) => {}
            Local::Interaction(token) => self.interaction = token,
            Local::ToggleOverlord => {
                self.overlord_mode = !self.overlord_mode;
                self.change(&Local::Subject(None));
            }
            Local::AllFocus(open) => {
                if open {
                    self.interaction = None;
                    self.menu = Subpanel::Open(Menu::Focus);
                } else if self.menu.is_open(Menu::Focus) {
                    self.menu.close();
                }
            }
            Local::Subject(tag) => {
                self.interaction = None;
                self.menu = tag.map_or(Subpanel::Closed, |t| Subpanel::Open(Menu::Subject(t)));
            }
            Local::Colonies(show) => {
                self.interaction = None;
                self.menu = if show { Subpanel::Open(Menu::Colonies) } else { Subpanel::Closed };
            }
            Local::Tab(_) | Local::Select(_) => {
                self.replace_rival = None;
                self.menu.close();
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Binding {
    Center(panels::ProvinceId),
    CenterOpt(Option<panels::ProvinceId>),
    Local(Local),
    Customize(Tag),
    Order(Command),
    Confirm(Command, eu4_harmony_core_domain::ConfirmPrompt),
    SubmitAndClose(Box<[Command]>, Local),
    Province(crate::publication::ProvinceId),
    Outgoing(eu4_harmony_core_domain::foreign::Outgoing),
    Rival(Command, eu4_harmony_core_domain::ConfirmPrompt),
    Colony { colony: bool, tag: Tag, can_play: bool, text: eu4_harmony_core_domain::ConfirmPrompt },
}
#[derive(Default)]
struct Metrics {
    incomes: [i32; 2],
    efficiencies: [i32; 2],
}

#[derive(Default)]
struct Display {
    owner: usize,
    has_projected: bool,
    canvas: HostReconciler<Binding>,
    state: State,
    metrics: Metrics,
}
thread_local! {
    static DISPLAYS:RefCell<BTreeMap<Page,Display>>=const{RefCell::new(BTreeMap::new())};
    static SEEDED_DIPLOMACY_HEADER: Cell<Option<(usize, Tag)>> = const { Cell::new(None) };
}
static DEMANDS: PageDemands<Page> = PageDemands::new();

pub(super) fn take_seeded_diplomacy_header(owner: usize, viewer: Tag) -> bool {
    if SEEDED_DIPLOMACY_HEADER.get() == Some((owner, viewer)) {
        SEEDED_DIPLOMACY_HEADER.set(None);
        true
    } else {
        false
    }
}

#[cfg(feature = "dev")]
pub(super) fn has_checkbox(id: DisplayedObjectId, root: panels::PublicationRoot) -> bool {
    DISPLAYS.with_borrow(|map| map.values().any(|d| d.canvas.owner().is_some_and(|(_, c)| c.same_context(&root)) && d.canvas.intent(id).is_some()))
}

fn close_rivals(_: &Memory, _: usize) {
    if let Some(root) = panels::ordered_root() {
        close_child(root, Page::Diplomacy, Local::Rivals(false));
    }
}
pub(super) fn close_vassals(root: panels::PublicationRoot) {
    close_child(root, Page::Diplomacy, Local::Vassals(false));
}
pub(super) fn close_colonies(root: panels::PublicationRoot) {
    close_child(root, Page::Subjects, Local::Colonies(false));
}
fn close_child(root: panels::PublicationRoot, page: Page, action: Local) {
    DISPLAYS.with_borrow_mut(|map| {
        if let Some(display) = map.get_mut(&page) {
            if display.canvas.owner().is_some_and(|(_, c)| c.same_context(&root)) {
                display.state.change(&action);
                display.canvas.clear_bindings();
            }
        }
    });
    panels::scene_changed();
}
impl Display {
    fn attach(&mut self, m: &Memory, page: Page, host: HostWindowId, root: panels::PublicationRoot) {
        let prior = self.canvas.owner();
        let same_incarnation = prior.is_some_and(|(old, old_root)| old == host && old_root.incarnation == root.incarnation);
        if self.canvas.attach(m, host, root).is_some() || prior.is_none() {
            DEMANDS.remove(&page);
            if !same_incarnation {
                self.has_projected = false;
            }
            if prior.is_none_or(|(old, _)| old != host) {
                self.metrics = Metrics::default();
            }
            self.state = State::for_page(page);
        }
    }
}
pub(super) fn reset() {
    DEMANDS.reset();
    SEEDED_DIPLOMACY_HEADER.set(None);
    for (_, mut display) in DISPLAYS.take() {
        display.canvas.retire(&eu4_harmony_core_native::hooked_memory(), true);
    }
}
pub fn select_diplomacy_target(m: &Memory, idler: usize, tag: Tag) -> Result<()> {
    let page = m.ptr(panels::pages(m, idler)? + 4 * 8)?;
    if page == 0 {
        return Err("missing diplomacy page".into());
    }
    select(m, page, tag)?;
    if let Some(root) = panels::ordered_root() {
        let _ = ensure_demand(m, idler, 4, root);
    }
    Ok(())
}

fn target_tab(current: i32, own: bool) -> i32 {
    match (current, own) {
        (0, true) => 1,
        (1, false) => 0,
        _ => current,
    }
}
fn select(m: &Memory, page: usize, tag: Tag) -> Result<()> {
    if !tag.normal() {
        return Ok(());
    }
    let Some(root) = panels::ordered_root() else { return Ok(()) };
    let viewer = root.viewer.seen_as();
    if !viewer.normal() {
        return Ok(());
    }
    m.write(page + panels::scripted::DIPLOMACY_FROM_COUNTRY, &viewer.0.to_le_bytes())?;
    let current = m.i32(page + diplomacy_page::TAB)?;
    let next = target_tab(current, viewer == tag);
    if current != next {
        m.write(page + diplomacy_page::TAB, &next.to_le_bytes())?;
    }
    let prior = Tag(m.u64(page + diplomacy_page::TARGET)?);
    if prior != tag {
        // Opening a foreign country via 0x821420 first runs 0xf002c0 -> 0xefd450
        // against the page's stored target before 0xf01870 selects `tag`. When
        // that stored target is the current viewer, 0xefd450 writes the viewer's
        // relations limit and diplomatic reputation before hiding both controls.
        if prior == viewer {
            SEEDED_DIPLOMACY_HEADER.set(Some((page, viewer)));
        }
        m.write(page + diplomacy_page::TARGET, &tag.0.to_le_bytes())?;
        DISPLAYS.with_borrow_mut(|map| {
            if let Some(d) = map.get_mut(&Page::Diplomacy) {
                d.canvas.clear_bindings();
                d.state.change(&Local::Select(tag));
            }
        });
    }
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}
fn local(m: &Memory, page: Page, host: HostWindowId, action: &Local) -> Result<ApplyOutcome> {
    let owner = DISPLAYS.with_borrow_mut(|map| {
        let d = map.get_mut(&page).filter(|d| d.canvas.owner().is_some_and(|(h, _)| h == host))?;
        // A rebuilt page may reuse a row for another recipient. Invalidate
        // its receiver before returning control to the input loop.
        d.canvas.clear_bindings();
        d.state.change(action);
        Some(d.owner)
    });
    let Some(owner) = owner else { return Ok(ApplyOutcome::Handled) };
    match *action {
        Local::Select(tag) => select(m, owner, tag)?,
        Local::Filter(0) => diplomacy::clear_search(m, host.addr())?,
        Local::Tab(tab) => m.write(owner + diplomacy_page::TAB, &(tab as i32).to_le_bytes())?,
        _ => {}
    }
    Ok(ApplyOutcome::Rebuild)
}
type View<'a, 'm> = Scope<'a, 'm, Binding>;

fn register(
    page: Page,
    host: HostWindowId,
    context: panels::PublicationRoot,
    button: panels::bindings::Button,
    binding: Binding,
) -> Result<panels::bindings::Registration> {
    let actor = context.viewer.seen_as();
    match binding {
        Binding::Local(Local::TradeNode(destination)) => button.local(move |m, idler| {
            if let Some(destination) = destination {
                trade::navigate(m, idler.addr(), destination, false)?;
                Ok(ApplyOutcome::Rebuild)
            } else {
                Ok(ApplyOutcome::Handled)
            }
        }),
        Binding::Local(Local::Diplomacy(tag)) => button.local(move |m, idler| {
            panels::open_diplomacy(m, idler.addr(), tag)?;
            Ok(ApplyOutcome::Rebuild)
        }),
        Binding::Local(a) => button.local(move |m, _| local(m, page, host, &a)),
        Binding::Customize(tag) => button.local(move |_, _| {
            if panels::ordered_root().is_some_and(|root| root.same_context(&context)) {
                panels::dialogs::customize::open(tag, false)?;
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Binding::Order(cmd) => button.command(actor, DomainCommand::Foreign(cmd)),
        Binding::Confirm(cmd, text) => button.confirm(context, actor, DomainCommand::Foreign(cmd), text, None),
        Binding::SubmitAndClose(commands, close) => button.local(move |m, _| {
            if !commands.is_empty() {
                let orders = commands.iter().cloned().map(|cmd| panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Foreign(cmd) });
                panels::map_prompts::submit(context, orders).map_err(|e| format!("subject order refused: {e:?}"))?;
            }
            local(m, page, host, &close)
        }),
        Binding::Center(province) => button.local(move |m, idler| {
            crate::host().center(m, idler.addr(), province)?;
            panels::scene_changed();
            Ok(ApplyOutcome::Handled)
        }),
        Binding::CenterOpt(province) => button.local(move |m, idler| {
            if let Some(province) = province {
                crate::host().center(m, idler.addr(), province)?;
                panels::scene_changed();
            }
            Ok(ApplyOutcome::Handled)
        }),
        Binding::Province(province) => button.local(move |m, idler| {
            crate::host().center(m, idler.addr(), province)?;
            local_actions::invoke(local_actions::LocalAction::Province(province), m, idler)
        }),
        Binding::Outgoing(action) => button.local(move |m, idler| panels::dialogs::outgoing::open(m, idler, context, &action)),
        Binding::Rival(command, text) => button.confirm(context, actor, DomainCommand::Foreign(command), text, Some(close_rivals)),
        Binding::Colony { colony, tag, can_play, text } => button.local(move |m, idler| {
            if let Some(root) = panels::ordered_root().filter(|root| root.same_context(&context)) {
                let confirm = if colony { panels::map_prompts::colony::confirm_colony } else { panels::map_prompts::colony::confirm_vassal };
                confirm(m, idler.addr(), root, actor, tag, can_play, &text)?;
            }
            Ok(ApplyOutcome::Handled)
        }),
    }
}
fn key(query: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Foreign(query))
}
fn page_from_index(index: usize) -> Option<Page> {
    match index {
        4 => Some(Page::Diplomacy),
        5 => Some(Page::Trade),
        12 => Some(Page::Subjects),
        _ => None,
    }
}

fn live_page(m: &Memory, idler: usize, page: Page) -> Result<Option<(usize, usize)>> {
    let first = m.ptr(idler + panels::FIRST)?;
    let bytes = m.ptr(idler + panels::END)?.saturating_sub(first);
    let offset = 8 * page as usize;
    let owner = if first != 0 && bytes >= offset + 8 { m.ptr(first + offset)? } else { 0 };
    let root = if owner != 0 && m.ptr(owner)? == m.at(page.class()) { m.ptr(owner + panels::ROOT)? } else { 0 };
    Ok((root != 0 && m.u8(root + GuiWindow::DEAD)? == 0).then_some((owner, root)))
}

fn resolve_query(m: &Memory, page: Page, owner: usize, viewer: Tag, state: &mut State) -> Result<(Tag, Query)> {
    let mut target = viewer;
    let query = match page {
        Page::Diplomacy => {
            target = Tag(m.u64(owner + diplomacy_page::TARGET)?);
            if !target.normal() || m.u64(owner + panels::scripted::DIPLOMACY_FROM_COUNTRY)? != viewer.0 {
                target = viewer;
                state.change(&Local::Select(viewer));
                select(m, owner, viewer)?;
            }
            let mut raw_tab = m.i32(owner + diplomacy_page::TAB)?;
            if target == viewer && raw_tab == 0 {
                raw_tab = 1;
                m.write(owner + diplomacy_page::TAB, &raw_tab.to_le_bytes())?;
            }
            let tab = match raw_tab {
                1 => Tab::Opinions,
                2 => Tab::Feedback,
                _ => Tab::Actions,
            };
            Query::Diplomacy {
                target: Target::new(target),
                tab,
                rivals: state.menu.is_open(Menu::Rivals).then(|| Target::new(state.replace_rival.unwrap_or(Tag::NONE))),
            }
        }
        Page::Trade => Query::Trade,
        Page::Subjects => {
            target = Tag::NONE;
            match (state.subject(), state.interaction) {
                (Some(tag), Some(interaction)) => Query::SubjectOptions { subject: Target::new(tag), interaction },
                (selected, _) => Query::Subjects { selected: selected.map(Target::new) },
            }
        }
    };
    Ok((target, query))
}

fn project(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, page: Page, owner: usize, root: usize) -> Result<()> {
    let viewer = lease.root().viewer.seen_as();
    let host = HostWindowId::from_addr(root);
    let mut d = DISPLAYS.with_borrow_mut(|map| map.remove(&page)).unwrap_or_default();
    d.attach(m, page, host, lease.root());
    d.owner = owner;
    let current = || valid() && m.ptr(owner + panels::ROOT) == Ok(root) && m.u8(root + GuiWindow::DEAD) == Ok(0);
    let result = (|| {
        let (target, query) = resolve_query(m, page, owner, viewer, &mut d.state)?;
        DEMANDS.request(page, lease.root(), key(query.clone())).map_err(|e| format!("foreign demand: {e:?}"))?;
        let w = WidgetPass::new(m, &current);
        if page == Page::Subjects {
            m.write(owner + SUBJECT_VIEWER, &viewer.0.to_le_bytes())?;
        }
        let resolved = DEMANDS.read(&page, lease).filter(|ans| match (&query, ans) {
            (Query::Diplomacy { .. }, ResolvedDemand::Foreign(s)) => matches!(s.as_ref(), Snapshot::Diplomacy(snap) if snap.target == target),
            (Query::Trade, ResolvedDemand::Foreign(s)) => matches!(s.as_ref(), Snapshot::Trade(_)),
            (Query::Subjects { .. } | Query::SubjectOptions { .. }, ResolvedDemand::Foreign(s)) => matches!(s.as_ref(), Snapshot::Subjects(_)),
            _ => false,
        });
        if let Some(ResolvedDemand::Foreign(data)) = resolved {
            let mut view = d.canvas.begin_pass(&w, IdlerId::from_addr(idler))?;
            match (&query, data.as_ref()) {
                (Query::Diplomacy { tab, .. }, Snapshot::Diplomacy(s)) => view.diplomacy(owner, *tab, s, &mut d.state)?,
                (Query::Trade, Snapshot::Trade(s)) => view.trade(s, &d.state)?,
                (Query::Subjects { .. } | Query::SubjectOptions { .. }, Snapshot::Subjects(s)) => {
                    view.subjects(s, &mut d.state, &mut d.metrics, lease.root())?
                }
                _ => return Err("foreign demand mismatch".into()),
            }
            if page == Page::Subjects {
                m.write(owner + SELECTED_SUBJECT, &d.state.subject().unwrap_or(Tag::NONE).0.to_le_bytes())?;
            }
            d.canvas.commit_target(&w, viewer, target, Some(lease.sequence()), |button, binding| register(page, host, lease.root(), button, binding))?;
            d.has_projected = true;
        } else {
            panels::note_world_dirty(lease.root().revision.next());
            if d.has_projected {
                // Keep the currently rendered projection visible in place while
                // the new country or sub-tab demand is in flight, retiring only
                // clickable bindings and closing dismissed popups.
                d.canvas.clear_bindings();
                view::sync_closed_popups(&w, root, page, &d.state)?;
                if page == Page::Subjects {
                    m.write(owner + SELECTED_SUBJECT, &d.state.subject().unwrap_or(Tag::NONE).0.to_le_bytes())?;
                }
            } else {
                let mut view = d.canvas.begin_pass(&w, IdlerId::from_addr(idler))?;
                view.pending(page)?;
                if page == Page::Subjects {
                    m.write(owner + SELECTED_SUBJECT, &d.state.subject().unwrap_or(Tag::NONE).0.to_le_bytes())?;
                }
                d.canvas.commit_target(&w, viewer, target, Some(lease.sequence()), |button, binding| register(page, host, lease.root(), button, binding))?;
            }
        }
        w.check()
    })();
    if result.is_err() || !current() {
        d.canvas.discard();
    }
    if m.ptr(owner + panels::ROOT) == Ok(root) && m.u8(root + GuiWindow::DEAD) == Ok(0) {
        DISPLAYS.with_borrow_mut(|map| map.insert(page, d));
    } else {
        DEMANDS.remove(&page);
    }
    result
}
fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let widgets = WidgetPass::new(m, valid);
    if let Some(status) = lease.player().country_tabs {
        let common = m.ptr(idler + panels::COMMON)?;
        if common != 0 {
            let strip = panels::tabs(m, common)?;
            let strip = if strip == 0 { common } else { strip };
            let subjects = status.subjects && m.u8(idler + SUBJECTS_LOCKED)? == 0;
            for (name, enable) in [(c"tab_subjects", subjects), (c"tab_estates", status.estates)] {
                if let Some(b) = widgets.button(strip, name)? {
                    widgets.enabled(b, enable)?;
                }
            }
        }
    }
    let first = m.ptr(idler + panels::FIRST)?;
    let bytes = m.ptr(idler + panels::END)?.saturating_sub(first);
    let pending_target = panels::pending_country_page(idler);
    let mut first_error = None;
    for page in [Page::Diplomacy, Page::Trade, Page::Subjects] {
        if !valid() {
            return Ok(());
        }
        let index = page as usize;
        let offset = 8 * index;
        let owner = if first != 0 && bytes >= offset + 8 { m.ptr(first + offset)? } else { 0 };
        let root = if owner != 0 && m.ptr(owner)? == m.at(page.class()) { m.ptr(owner + panels::ROOT)? } else { 0 };
        let live = root != 0 && m.u8(root + GuiWindow::DEAD)? == 0;
        let viewer = lease.root().viewer.seen_as();
        if live && page == Page::Diplomacy && viewer.normal() && !Tag(m.u64(owner + diplomacy_page::TARGET)?).normal() {
            // 0xef8bb0 runs during 0x81af10 before the first world publication
            // installs an ordered root, leaving +0x138 at "---". Seed the
            // session's opening viewer once so 0x821420 sees the same initial
            // target that native construction stored.
            m.write(owner + diplomacy_page::TARGET, &viewer.0.to_le_bytes())?;
        }
        if live && viewer.normal() && panels::displayed_open(root, m.u8(root + GuiWindow::OPEN)? != 0) {
            if pending_target.is_some_and(|target| target != index) {
                freeze_bindings(index);
                continue;
            }
            if let Err(error) = project(m, idler, lease, valid, page, owner, root) {
                if !valid() || lease.is_revoked() {
                    return Err(error);
                }
                first_error.get_or_insert(error);
            }
        } else if pending_target == Some(index) {
            continue;
        } else if let Some(mut old) = DISPLAYS.with_borrow_mut(|map| map.remove(&page)) {
            if live && old.canvas.owner().is_some_and(|(h, _)| h.addr() == root) {
                old.attach(m, page, HostWindowId::from_addr(root), lease.root());
                old.canvas.hide(m, true);
                old.state.merchant.close();
                DISPLAYS.with_borrow_mut(|map| map.insert(page, old));
            } else {
                old.canvas.retire(m, false);
                DEMANDS.remove(&page);
            }
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    Ok(())
}

pub(super) fn ensure_demand(m: &Memory, idler: usize, index: usize, context: panels::PublicationRoot) -> Result<bool> {
    let Some(page) = page_from_index(index) else { return Ok(false) };
    let Some((owner, root)) = live_page(m, idler, page)? else { return Ok(false) };
    let viewer = context.viewer.seen_as();
    if !viewer.normal() {
        return Ok(false);
    }
    if page == Page::Diplomacy && !Tag(m.u64(owner + diplomacy_page::TARGET)?).normal() {
        m.write(owner + diplomacy_page::TARGET, &viewer.0.to_le_bytes())?;
    }
    let host = HostWindowId::from_addr(root);
    let mut d = DISPLAYS.with_borrow_mut(|map| map.remove(&page)).unwrap_or_default();
    d.attach(m, page, host, context);
    d.owner = owner;
    let res = resolve_query(m, page, owner, viewer, &mut d.state);
    DISPLAYS.with_borrow_mut(|map| map.insert(page, d));
    let (_, query) = res?;
    DEMANDS.request(page, context, key(query)).map_err(|e| format!("foreign demand: {e:?}"))?;
    let awaiting = panels::with_active_lease(|l| DEMANDS.awaiting_publication(&page, l))
        .or_else(|| crate::host().acquire().filter(|l| !l.is_revoked()).map(|l| DEMANDS.awaiting_publication(&page, l.as_ref())))
        .unwrap_or(true);
    if awaiting {
        panels::note_world_dirty(context.revision.next());
    }
    Ok(true)
}

pub(super) fn ready_to_reveal(m: &Memory, idler: usize, index: usize, lease: &PublicationLease<'_>) -> bool {
    let Some(page) = page_from_index(index) else { return false };
    let Ok(Some((owner, _))) = live_page(m, idler, page) else { return true };
    if !DEMANDS.ready_to_reveal(&page, lease) {
        return false;
    }
    let Some(ResolvedDemand::Foreign(data)) = DEMANDS.read(&page, lease) else { return false };
    match (page, data.as_ref()) {
        (Page::Diplomacy, Snapshot::Diplomacy(s)) => {
            let viewer = lease.root().viewer.seen_as();
            let raw = Tag(m.u64(owner + diplomacy_page::TARGET).unwrap_or(0));
            let expected = if raw.normal() && m.u64(owner + panels::scripted::DIPLOMACY_FROM_COUNTRY).ok() == Some(viewer.0) { raw } else { viewer };
            s.target == expected
        }
        (Page::Trade, Snapshot::Trade(_)) => true,
        (Page::Subjects, Snapshot::Subjects(_)) => true,
        _ => false,
    }
}

pub(super) fn freeze_bindings(index: usize) {
    let Some(page) = page_from_index(index) else { return };
    DISPLAYS.with_borrow_mut(|map| {
        if let Some(d) = map.get_mut(&page) {
            d.canvas.clear_bindings();
        }
    });
}

pub(super) fn retire_demands() {
    DEMANDS.reset();
}

pub(super) fn has_pending_transition(lease: &PublicationLease<'_>) -> bool {
    DISPLAYS.with_borrow(|map| {
        map.iter().any(|(page, d)| {
            d.canvas.owner().is_some_and(|(host, ctx)| {
                ctx.same_context(&lease.root()) && panels::displayed_open(host.addr(), false) && DEMANDS.awaiting_publication(page, lease)
            })
        })
    })
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return valid();
    }
    if let Err(error) = update(m, idler, lease, valid) {
        if valid() && !lease.is_revoked() {
            panels::projection::log_domain_failure("foreign", Some(lease.root()), error);
        }
        return false;
    }
    valid()
}
