//! GUI ownership for the diplomacy, trade and subjects country pages.
mod diplomacy;
mod hooks;
mod subjects;
mod trade;
use super::{
    self as panels,
    actions::ApplyOutcome,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    page_demand::PageDemands,
    tooltips,
    widgets::{Button, WidgetPass},
    DisplayedObjectId, DomainCommand, GameText, HostWindowId, PublicationLease, PublishedReceiver, ResolvedDemand, Tag,
};
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{gui::diplomacy_page, GuiListBox, GuiManager, GuiWindow},
    points::Point,
};
use eu4_harmony_core_world::domain::foreign::{Choice, Command, Query, Snapshot, Tab, Target};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    ffi::CStr,
};

const SUBJECTS_LOCKED: usize = 0x12eb;
const QUERY: usize = 0xa78;
const CAPTION: usize = 0x290;
pub(super) fn points() -> Vec<Point> {
    let mut points = hooks::points();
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
            Self::Diplomacy => 0x1d3ac40,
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
    Relation,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct State {
    sort: Sort,
    reverse: bool,
    filter: u8,
    collapsed: BTreeSet<u32>,
    rivals: bool,
    merchant: Option<i32>,
    subject: Option<Tag>,
    colonies: bool,
    interaction: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Local {
    Sort(Sort),
    Filter(u8),
    Select(Tag),
    Tab(Tab),
    Category(u32),
    Rivals(bool),
    Merchant(Option<i32>),
    Subject(Option<Tag>),
    Colonies(bool),
    Interaction(Option<u32>),
}
impl State {
    fn for_page(page: Page) -> Self {
        Self { sort: if page == Page::Trade { Sort::Power } else { Sort::Name }, ..Self::default() }
    }

    fn change(&mut self, action: &Local) {
        match *action {
            Local::Sort(s) => {
                self.reverse = self.sort == s && !self.reverse;
                self.sort = s;
            }
            Local::Filter(f) => self.filter = f,
            Local::Category(c) => {
                if !self.collapsed.insert(c) {
                    self.collapsed.remove(&c);
                }
            }
            Local::Rivals(show) => self.rivals = show,
            Local::Merchant(node) => self.merchant = node,
            Local::Interaction(token) => self.interaction = token,
            Local::Subject(tag) => {
                self.interaction = None;
                self.subject = tag;
                self.colonies = false;
            }
            Local::Colonies(show) => {
                self.colonies = show;
                self.interaction = None;
                self.subject = None;
            }
            Local::Tab(_) | Local::Select(_) => self.rivals = false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Binding {
    Local(Local),
    Order(Command),
    Colony { tag: Tag, can_play: bool, text: eu4_harmony_core_world::domain::ConfirmPrompt },
}
struct Held {
    binding: Binding,
    _local: Option<PublishedLocalAction>,
    _order: Option<PublishedReceiver>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Row {
    Country(Tag),
    RivalPicker,
    Category(u32),
    Action(usize),
    Node(i32),
    Interaction(u32),
    Province(u32),
}
#[derive(Default)]
struct Display {
    host: HostWindowId,
    owner: usize,
    context: Option<panels::PublicationRoot>,
    viewer: Tag,
    state: State,
    lists: BTreeMap<usize, ManagedList<Row>>,
    buttons: BTreeMap<DisplayedObjectId, Held>,
}
thread_local! {
    static DISPLAYS:RefCell<BTreeMap<Page,Display>>=const{RefCell::new(BTreeMap::new())};
}
static DEMANDS: PageDemands<Page> = PageDemands::new();

pub(super) fn close_colonies(root: panels::PublicationRoot) {
    DISPLAYS.with_borrow_mut(|map| {
        if let Some(display) = map.get_mut(&Page::Subjects) {
            if display.context.is_some_and(|c| c.same_context(&root)) {
                display.state.change(&Local::Colonies(false));
                display.buttons.clear();
            }
        }
    });
    panels::scene_changed();
}
impl Display {
    fn retire(&mut self, m: &Memory) {
        self.buttons.clear();
        tooltips::retire_host(self.host);
        for (_, mut list) in std::mem::take(&mut self.lists) {
            let _ = list.retire(m);
        }
    }
}
pub(super) fn reset() {
    DEMANDS.reset();
    for (_, mut display) in DISPLAYS.take() {
        display.retire(&eu4_harmony_core_native::hooked_memory());
    }
}
pub(in crate::drawing) fn select_diplomacy_target(m: &Memory, idler: usize, tag: Tag) -> Result<()> {
    let page = m.ptr(panels::pages(m, idler)? + 4 * 8)?;
    if page == 0 {
        return Err("missing diplomacy page".into());
    }
    select(m, page, tag)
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
    if m.u64(page + diplomacy_page::TARGET)? != tag.0 {
        m.write(page + diplomacy_page::TARGET, &tag.0.to_le_bytes())?;
        let tab = if viewer == tag { Tab::Opinions } else { Tab::Actions };
        m.write(page + diplomacy_page::TAB, &(tab as i32).to_le_bytes())?;
        DISPLAYS.with_borrow_mut(|map| {
            if let Some(d) = map.get_mut(&Page::Diplomacy) {
                d.buttons.clear();
                d.state.rivals = false;
                tooltips::retire_host(d.host);
            }
        });
    }
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(())
}
fn local(m: &Memory, page: Page, host: HostWindowId, action: &Local) -> Result<ApplyOutcome> {
    let owner = DISPLAYS.with_borrow_mut(|map| {
        let d = map.get_mut(&page).filter(|d| d.host == host)?;
        // A rebuilt page may reuse a row for another recipient. Invalidate
        // its receiver before returning control to the input loop.
        d.buttons.clear();
        tooltips::retire_host(host);
        d.state.change(action);
        Some(d.owner)
    });
    let Some(owner) = owner else { return Ok(ApplyOutcome::Handled) };
    match *action {
        Local::Select(tag) => select(m, owner, tag)?,
        Local::Tab(tab) => m.write(owner + diplomacy_page::TAB, &(tab as i32).to_le_bytes())?,
        _ => {}
    }
    Ok(ApplyOutcome::Rebuild)
}
struct Paint<'a> {
    widgets: WidgetPass<'a>,
    page: Page,
    idler: usize,
    display: &'a mut Display,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
    keep: BTreeSet<DisplayedObjectId>,
}
impl Paint<'_> {
    fn disable(&self, window: usize, names: &[&CStr]) -> Result<()> {
        for name in names {
            if let Some(b) = self.widgets.button(window, name)? {
                self.widgets.enabled(b, false)?;
            }
        }
        Ok(())
    }
    // An outstanding demand can span input frames. Close native popups and
    // hide stale rows until this viewer and selection have a publication.
    fn pending(&self, root: usize) -> Result<()> {
        let hide = |name| self.widgets.window(self.widgets.subwindow(root, name)?, false);
        match self.page {
            Page::Diplomacy => {
                hide(b"select_rivals_window")?;
                self.disable(
                    root,
                    &[
                        c"show_diploactions",
                        c"show_opinions",
                        c"show_diplofeedback",
                        c"button_view_player_country",
                        c"add_rival",
                        c"manual_manage_checkbox",
                        c"friendly_checkbox",
                        c"hostile_checkbox",
                        c"threat_checkbox",
                        c"neutral_checkbox",
                        c"join_offensive_wars_checkbox",
                        c"sort_name",
                        c"sort_opinion",
                        c"sort_opinion_1",
                        c"sort_opinion_2",
                        c"sort_opinion_3",
                        c"sort_opinion_4",
                        c"sort_opinion_5",
                    ],
                )?;
                for name in [b"diploopinion_list".as_slice(), b"diploaction_list", b"diplomatic_listbox", b"provincelist"] {
                    self.list_visible(root, name, false)?;
                }
            }
            Page::Trade => {
                self.disable(root, &[c"promote_mercantilism"])?;
                hide(b"send_merchant_window")?;
                hide(b"trade_node_list_window")?;
            }
            Page::Subjects => {
                hide(b"colony_select_window")?;
                hide(b"subject_interaction_window")?;
                hide(b"selected_subject_window")?;
                self.disable(
                    root,
                    &[
                        c"sort_name_button",
                        c"sort_subjects_button",
                        c"sort_relation_button",
                        c"sort_income_button",
                        c"sort_armysize_button",
                        c"sort_tariff_button",
                        c"sort_liberty_desire_button",
                    ],
                )?;
                self.disable(self.subject_info(root)?, &[c"release_colony"])?;
                self.list_visible(root, b"subjects_listbox", false)?;
            }
        }
        Ok(())
    }
    fn list_visible(&self, root: usize, name: &[u8], visible: bool) -> Result<()> {
        let list = self.widgets.listbox(root, name)?;
        if list != 0 {
            self.widgets.visible(list + GuiListBox::ELEMENT, visible)?;
        }
        Ok(())
    }
    fn button_tips(&mut self, root: usize, tips: &[eu4_harmony_core_world::domain::foreign::ButtonTip]) -> Result<()> {
        // The definition hashes are checked in tooltip::demands. Leave both
        // halves to that lookup if the effective .gui supplies either one.
        const MAIN_HASH: usize = 0x70;
        const DELAYED_HASH: usize = 0x78;
        let m = self.widgets.m;
        for tip in tips {
            let Some(button) = self.widgets.button(root, tip.name)? else { continue };
            let def = m.ptr(button.0 + eu4_harmony_core_native::objects::GuiElement::DEFINITION)?;
            if def == 0 || (m.u64(def + MAIN_HASH)? == 0 && m.u64(def + DELAYED_HASH)? == 0) {
                self.tip(button.0, &tip.main);
            }
        }
        Ok(())
    }
    fn tip(&mut self, at: usize, t: &GameText) {
        self.tip_full(at, t, &GameText::empty());
    }
    fn tip_full(&mut self, at: usize, main: &GameText, delayed: &GameText) {
        if at != 0 && !(main.is_empty() && delayed.is_empty()) {
            self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(main.clone(), delayed.clone()));
        }
    }
    fn label(&self, window: usize, name: &CStr, value: impl AsRef<[u8]>) -> Result<usize> {
        if window != 0 {
            if let Some(field) = self.widgets.label(window, name)? {
                self.widgets.text(field, value.as_ref())?;
                return Ok(field.0);
            }
        }
        Ok(0)
    }
    fn caption(&self, b: Button, value: &GameText) -> Result<()> {
        game_string::with_string(self.widgets.m, value.as_bytes(), |s| self.widgets.set(b.0, CAPTION, &[b.0, s, 0]))
    }
    fn bind(&mut self, button: Button, binding: Binding) -> Result<()> {
        let id = DisplayedObjectId::from_addr(button.0);
        let host = self.display.host;
        let page = self.page;
        self.keep.insert(id);
        if !self.display.buttons.get(&id).is_some_and(|h| h.binding == binding) || panels::actions::published(id).is_none() {
            let mut held = Held { binding: binding.clone(), _local: None, _order: None };
            match binding {
                Binding::Local(a) => {
                    held._local = Some(local_actions::register(host, id, move |m, _| local(m, page, host, &a)).ok_or("foreign local button capacity")?)
                }
                Binding::Order(cmd) => {
                    held._order =
                        Some(PublishedReceiver::publish(host, id, Some(self.display.viewer), DomainCommand::Foreign(cmd)).ok_or("foreign command capacity")?)
                }
                Binding::Colony { tag, can_play, text } => {
                    let actor = self.display.viewer;
                    let context = self.display.context.ok_or("missing colony context")?;
                    held._local = Some(
                        local_actions::register(host, id, move |m, idler| {
                            if let Some(root) = panels::ordered_root().filter(|root| root.same_context(&context)) {
                                panels::map_prompts::colony::confirm_colony(m, idler.addr(), root, actor, tag, can_play, &text)?;
                            }
                            Ok(ApplyOutcome::Handled)
                        })
                        .ok_or("colony button capacity")?,
                    );
                }
            }
            self.display.buttons.insert(id, held);
        }
        self.widgets.enabled(button, true)
    }
    fn button(&mut self, window: usize, name: &CStr, action: Local) -> Result<()> {
        if let Some(b) = self.widgets.button(window, name)? {
            self.bind(b, Binding::Local(action))?;
        }
        Ok(())
    }
    fn order(&mut self, b: Button, c: &Choice) -> Result<()> {
        self.tip(b.0, &c.tooltip);
        if let Some(command) = &c.command {
            self.bind(b, Binding::Order(command.clone()))
        } else {
            self.widgets.enabled(b, false)
        }
    }
    fn choice(&mut self, window: usize, name: &CStr, c: &Choice) -> Result<()> {
        if let Some(b) = self.widgets.button(window, name)? {
            self.order(b, c)?;
        }
        Ok(())
    }
    fn shield(&mut self, window: usize, name: &CStr, tag: Tag, select: bool) -> Result<()> {
        if let Some(b) = self.widgets.button(window, name)? {
            self.widgets.country_shield(self.idler, b, tag, true)?;
            if select {
                self.bind(b, Binding::Local(Local::Select(tag)))?
            }
        }
        Ok(())
    }
    fn rows(&mut self, window: usize, name: &[u8], template: &[u8], keys: impl Iterator<Item = Row>) -> Result<Vec<usize>> {
        let at = self.widgets.listbox(window, name)?;
        let Some(list) = GuiListBox::from_addr(at) else { return Ok(Vec::new()) };
        let manager = GuiManager::current(self.widgets.m)?.ok_or("no GUI manager")?;
        let view = self.display.lists.entry(at).or_insert_with(|| ManagedList::new(list));
        let rows = view.update(&self.widgets, manager, template, &keys.collect::<Vec<_>>())?;
        Ok(rows.iter().map(|r| r.root.addr()).collect())
    }
}
fn key(query: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Foreign(query))
}
fn project(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, page: Page, owner: usize, root: usize) -> Result<()> {
    let viewer = lease.root().viewer.seen_as();
    let host = HostWindowId::from_addr(root);
    let mut d = DISPLAYS.with_borrow_mut(|map| map.remove(&page)).unwrap_or_default();
    if d.host != host || !d.context.is_some_and(|c| c.same_context(&lease.root())) {
        if d.host == host {
            d.retire(m)
        } else {
            tooltips::retire_host(d.host);
        }
        DEMANDS.remove(&page);
        d = Display { host, viewer, owner, state: State::for_page(page), context: Some(lease.root()), ..Default::default() };
    }
    d.owner = owner;
    let current = || valid() && m.ptr(owner + panels::ROOT) == Ok(root) && m.u8(root + GuiWindow::DEAD) == Ok(0);
    let result = (|| {
        let mut target = viewer;
        let query = match page {
            Page::Diplomacy => {
                target = Tag(m.u64(owner + diplomacy_page::TARGET)?);
                if !target.normal() || m.u64(owner + panels::scripted::DIPLOMACY_FROM_COUNTRY)? != viewer.0 {
                    target = viewer;
                    select(m, owner, viewer)?;
                }
                let tab = match m.i32(owner + diplomacy_page::TAB)? {
                    1 => Tab::Opinions,
                    2 => Tab::Feedback,
                    _ => Tab::Actions,
                };
                Query::Diplomacy { target: Target::new(target), tab, rivals: d.state.rivals }
            }
            Page::Trade => Query::Trade,
            Page::Subjects => match (d.state.subject, d.state.interaction) {
                (Some(tag), Some(interaction)) => Query::SubjectProvinces { subject: Target::new(tag), interaction },
                (selected, _) => Query::Subjects { selected: selected.map(Target::new) },
            },
        };
        DEMANDS.request(page, lease.root(), key(query.clone())).map_err(|e| format!("foreign demand: {e:?}"))?;
        let mut paint = Paint { widgets: WidgetPass::new(m, &current), page, idler, display: &mut d, tips: BTreeMap::new(), keep: BTreeSet::new() };
        match page {
            Page::Diplomacy => {
                paint.disable(root, &[c"button_createvassals"])?;
                paint.widgets.window(paint.widgets.subwindow(root, b"vassal_select_window")?, false)?;
            }
            Page::Subjects => {
                paint.disable(root, &[c"sort_bonus_button", c"sort_action_button", c"sort_tradepower_button"])?;
                paint.disable(paint.subject_info(root)?, &[c"subject_military_focus", c"toggle_overlord"])?;
                paint.widgets.window(paint.widgets.subwindow(root, b"subject_military_focus_window")?, false)?;
            }
            Page::Trade => {}
        }
        if let Some(ResolvedDemand::Foreign(data)) = DEMANDS.read(&page, lease) {
            match (&query, data.as_ref()) {
                (Query::Diplomacy { tab, .. }, Snapshot::Diplomacy(s)) if s.target == target => paint.diplomacy(root, *tab, s)?,
                (Query::Trade, Snapshot::Trade(s)) => paint.trade(root, s)?,
                (Query::Subjects { .. } | Query::SubjectProvinces { .. }, Snapshot::Subjects(s)) => paint.subjects(root, s)?,
                _ => return Err("foreign demand mismatch".into()),
            }
        } else {
            paint.pending(root)?;
        }
        paint.display.buttons.retain(|id, _| paint.keep.contains(id));
        paint.widgets.refresh_scripted_host(root, viewer, target)?;
        if !tooltips::publish_host(host, lease.sequence(), paint.tips) {
            return Err("foreign tooltip capacity".into());
        }
        paint.widgets.check()
    })();
    if current() {
        if result.is_err() {
            d.buttons.clear();
            tooltips::retire_host(host);
        }
        DISPLAYS.with_borrow_mut(|map| map.insert(page, d));
    } else {
        tooltips::retire_host(host);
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
    for page in [Page::Diplomacy, Page::Trade, Page::Subjects] {
        if !valid() {
            return Ok(());
        }
        let offset = 8 * page as usize;
        let owner = if first != 0 && bytes >= offset + 8 { m.ptr(first + offset)? } else { 0 };
        let root = if owner != 0 && m.ptr(owner)? == m.at(page.class()) { m.ptr(owner + panels::ROOT)? } else { 0 };
        let live = root != 0 && m.u8(root + GuiWindow::DEAD)? == 0;
        if live && lease.root().viewer.seen_as().normal() && panels::displayed_open(root, m.u8(root + GuiWindow::OPEN)? != 0) {
            project(m, idler, lease, valid, page, owner, root)?;
        } else if let Some(mut old) = DISPLAYS.with_borrow_mut(|map| map.remove(&page)) {
            old.buttons.clear();
            tooltips::retire_host(old.host);
            let same = live && old.host.addr() == root;
            if same && old.context.is_some_and(|c| c.same_context(&lease.root())) {
                old.state.merchant = None;
                DISPLAYS.with_borrow_mut(|map| map.insert(page, old));
            } else {
                DEMANDS.remove(&page);
                if same {
                    old.retire(m)
                }
            }
        }
    }
    Ok(())
}
pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return valid();
    }
    if let Err(error) = update(m, idler, lease, valid) {
        log!("foreign page projection: {error}");
        return false;
    }
    valid()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::{Revision, SessionId, Viewer};

    fn diplomacy(tag: Tag, tab: Tab, rivals: bool) -> Query {
        Query::Diplomacy { target: Target::new(tag), tab, rivals }
    }
    #[test]
    fn keys_separate_tabs_targets_tag_generations_and_subwindows() {
        let a = Tag(1);
        let b = Tag(1 | (1 << 48));
        let queries = [
            diplomacy(a, Tab::Actions, false),
            diplomacy(b, Tab::Actions, false),
            diplomacy(a, Tab::Opinions, false),
            diplomacy(a, Tab::Feedback, false),
            diplomacy(a, Tab::Feedback, true),
            Query::Trade,
            Query::SubjectProvinces { subject: Target::new(a), interaction: 5 },
            Query::SubjectProvinces { subject: Target::new(b), interaction: 5 },
            Query::SubjectProvinces { subject: Target::new(a), interaction: 6 },
            Query::Subjects { selected: None },
            Query::Subjects { selected: Some(Target::new(a)) },
            Query::Subjects { selected: Some(Target::new(b)) },
        ];
        let count = queries.len();
        assert_eq!(queries.map(key).into_iter().collect::<BTreeSet<_>>().len(), count);
    }
    #[test]
    fn a_pinned_snapshot_cannot_follow_a_target_change() {
        let _guard = panels::test_publication_lock();
        let bus = panels::world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let demands = PageDemands::new();
        let page = Page::Diplomacy;
        let a = key(diplomacy(Tag(2), Tab::Actions, false));
        let old = demands.request(page, root, a.clone()).unwrap();
        bus.publish_initial(Revision::new(1), |b| {
            b.insert_demand(a.clone(), ResolvedDemand::Foreign(Box::new(Snapshot::Empty)))?;
            Ok(())
        })
        .unwrap();
        let lease = bus.acquire().unwrap();
        assert!(demands.read(&page, &lease).is_some());
        assert_eq!(demands.request(page, root, a), Ok(old));
        assert_ne!(demands.request(page, root, key(diplomacy(Tag(3), Tab::Actions, false))).unwrap(), old);
        assert!(demands.read(&page, &lease).is_none());
    }
    #[test]
    fn trade_opens_with_the_largest_power_first() {
        let mut trade = State::for_page(Page::Trade);
        assert_eq!(trade.sort, Sort::Power);
        assert!(!trade.reverse);
        trade.change(&Local::Sort(Sort::Power));
        assert!(trade.reverse);
        assert_eq!(State::for_page(Page::Subjects).sort, Sort::Name);
        assert_eq!(State::for_page(Page::Diplomacy).sort, Sort::Name);
    }

    #[test]
    fn local_controls_toggle_and_close_mutually_exclusive_windows() {
        let mut s = State::default();
        s.change(&Local::Sort(Sort::Opinion));
        assert!(!s.reverse);
        s.change(&Local::Sort(Sort::Opinion));
        assert!(s.reverse);
        s.change(&Local::Filter(3));
        s.change(&Local::Category(17));
        assert!(s.collapsed.contains(&17));
        s.change(&Local::Category(17));
        assert!(s.collapsed.is_empty());
        s.change(&Local::Rivals(true));
        s.change(&Local::Select(Tag(4)));
        assert!(!s.rivals);
        assert_eq!(s.filter, 3);
        s.change(&Local::Subject(Some(Tag(3))));
        s.change(&Local::Interaction(Some(4)));
        s.change(&Local::Colonies(true));
        assert!(s.interaction.is_none());
        assert_eq!(s.subject, None);
        assert!(s.colonies);
        s.change(&Local::Subject(Some(Tag(4))));
        assert_eq!(s.subject, Some(Tag(4)));
        assert!(!s.colonies);
    }
}
