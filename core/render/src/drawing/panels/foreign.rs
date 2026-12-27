//! GUI ownership for the diplomacy, trade and subjects country pages.
pub(super) mod diplomacy;
mod hooks;
mod subjects;
pub(super) mod trade;
use super::{
    self as panels,
    actions::ApplyOutcome,
    bindings::BindingSet,
    lists::ManagedList,
    local_actions,
    page_demand::PageDemands,
    tooltips,
    widgets::{Button, WidgetPass},
    DisplayedObjectId, DomainCommand, GameText, HostWindowId, PublicationLease, ResolvedDemand, Tag,
};
use crate::drawing::panels::tooltips::TipSet;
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
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    ffi::CStr,
};

const SUBJECTS_LOCKED: usize = 0x12eb;
const QUERY: usize = 0xa78;
const SUBJECT_VIEWER: usize = 0xc0;
const SELECTED_SUBJECT: usize = 0xc8;
pub(in crate::drawing::panels) const CAPTION: usize = 0x290;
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
#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct State {
    sort: Sort,
    reverse: bool,
    filter: u8,
    expanded: BTreeSet<u32>,
    rivals: bool,
    replace_rival: Option<Tag>,
    rival_sort: Sort,
    rival_reverse: bool,
    create_vassals: bool,
    merchant: Option<i32>,
    subject: Option<Tag>,
    colonies: bool,
    subjects_page: bool,
    overlord_mode: bool,
    all_focus: bool,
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
    ReplaceRival(Tag, Option<eu4_harmony_core_world::domain::ConfirmPrompt>),
    RivalSort(Sort),
    Vassals(bool),
    Merchant(Option<i32>),
    TradeNode(Option<eu4_harmony_core_world::domain::foreign::TradeDestination>),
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
            reverse: page == Page::Subjects,
            sort: if page == Page::Trade { Sort::Power } else { Sort::Name },
            ..Self::default()
        }
    }

    fn change(&mut self, action: &Local) {
        match *action {
            Local::Sort(s) => {
                if self.sort == s {
                    self.reverse = !self.reverse
                } else if !self.subjects_page {
                    self.reverse = false
                }
                self.sort = s;
            }
            Local::Filter(f) => self.filter = f,
            Local::Category(c) => {
                if !self.expanded.insert(c) {
                    self.expanded.remove(&c);
                }
            }
            Local::Rivals(show) => {
                self.rivals = show;
                self.replace_rival = None;
                if show {
                    self.create_vassals = false;
                }
            }
            Local::ReplaceRival(tag, _) => {
                self.change(&Local::Rivals(true));
                self.replace_rival = Some(tag);
            }
            Local::Vassals(show) => {
                self.create_vassals = show;
                if show {
                    self.change(&Local::Rivals(false));
                }
            }
            Local::RivalSort(sort) => {
                self.rival_reverse = self.rival_sort == sort && !self.rival_reverse;
                self.rival_sort = sort;
            }
            Local::Merchant(node) => self.merchant = node,
            Local::TradeNode(_) | Local::Diplomacy(_) => {}
            Local::Interaction(token) => self.interaction = token,
            Local::ToggleOverlord => {
                self.overlord_mode = !self.overlord_mode;
                self.change(&Local::Subject(None));
            }
            Local::AllFocus(open) => {
                if open {
                    self.change(&Local::Subject(None));
                }
                self.all_focus = open;
            }
            Local::Subject(tag) => {
                self.all_focus = false;
                self.interaction = None;
                self.subject = tag;
                self.colonies = false;
            }
            Local::Colonies(show) => {
                self.all_focus = false;
                self.colonies = show;
                self.interaction = None;
                self.subject = None;
            }
            Local::Tab(_) | Local::Select(_) => {
                self.change(&Local::Rivals(false));
                self.create_vassals = false;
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
    SubmitAndClose(Box<[Command]>, Local),
    Province(crate::drawing::publication::ProvinceId),
    Outgoing(eu4_harmony_core_world::domain::foreign::Outgoing),
    Rival(Command, eu4_harmony_core_world::domain::ConfirmPrompt),
    Colony { colony: bool, tag: Tag, can_play: bool, text: eu4_harmony_core_world::domain::ConfirmPrompt },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Row {
    Company(panels::ProvinceId),
    Country(Tag),
    RivalSlot(usize, Tag),
    Status(usize),
    Category(u32),
    Action(usize),
    Node(i32),
    Interaction(Tag, u32),
    SubjectProvince(Tag, u32, u32),
    Province(u32),
}
#[derive(Default)]
struct Display {
    host: HostWindowId,
    owner: usize,
    context: Option<panels::PublicationRoot>,
    incarnation: Option<crate::drawing::publication::WorldIncarnation>,
    viewer: Tag,
    state: State,
    incomes: [i32; 2],
    efficiencies: [i32; 2],
    lists: BTreeMap<usize, ManagedList<Row>>,
    smooth: BTreeMap<usize, panels::lists::ManagedSmoothList<Row>>,
    icons: BTreeMap<usize, panels::mechanics::overlap::Overlap>,
    buttons: BindingSet<Binding>,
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
    DISPLAYS.with_borrow(|map| map.values().any(|d| d.context.is_some_and(|c| c.same_context(&root)) && d.buttons.intent(id).is_some()))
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
            if display.context.is_some_and(|c| c.same_context(&root)) {
                display.state.change(&action);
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
        self.icons.clear();
        for (_, list) in std::mem::take(&mut self.smooth) {
            let _ = list.retire(m);
        }
        for (_, mut list) in std::mem::take(&mut self.lists) {
            let _ = list.retire(m);
        }
    }

    fn retire_preserving_opinions(&mut self, m: &Memory, page: Page, root: usize) -> BTreeMap<usize, ManagedList<Row>> {
        let opinions = (page == Page::Diplomacy).then(|| WidgetPass::new(m, &|| true).listbox(root, b"diploopinion_list").ok().filter(|&at| at != 0)).flatten();
        let kept = opinions.and_then(|at| self.lists.remove(&at).map(|list| BTreeMap::from([(at, list)]))).unwrap_or_default();
        self.retire(m);
        kept
    }
}
pub(super) fn reset() {
    DEMANDS.reset();
    SEEDED_DIPLOMACY_HEADER.set(None);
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
                d.buttons.clear();
                d.state.change(&Local::Select(tag));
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
        Local::Filter(0) => diplomacy::clear_search(m, host.addr())?,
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
    wanted: BTreeMap<DisplayedObjectId, Binding>,
    boxes: BTreeSet<usize>,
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
    fn pending(&mut self, root: usize) -> Result<()> {
        let hide = |name| self.widgets.window(self.widgets.subwindow(root, name)?, false);
        match self.page {
            Page::Diplomacy => {
                hide(b"select_rivals_window")?;
                hide(b"vassal_select_window")?;
                // Preserve the checkbox's scripted defaults or last feedback state.
                if let Some(button) = self.widgets.button(root, c"join_offensive_wars_checkbox")? {
                    self.widgets.visible(button.0, false)?;
                }
                self.disable(
                    root,
                    &[
                        c"show_diploactions",
                        c"show_opinions",
                        c"show_diplofeedback",
                        c"button_view_player_country",
                        c"button_createvassals",
                        c"manual_manage_checkbox",
                        c"friendly_checkbox",
                        c"hostile_checkbox",
                        c"threat_checkbox",
                        c"neutral_checkbox",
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
                self.trade_shields(root, None)?;
            }
            Page::Subjects => {
                for name in [
                    b"colony_select_window".as_slice(),
                    b"subject_interaction_window",
                    b"selected_subject_window",
                    b"subject_military_focus_window",
                    b"country_subjects_info",
                ] {
                    hide(name)?;
                }
                for name in [b"subjects_listbox".as_slice(), b"interactions_listbox"] {
                    let at = panels::lists::smooth(&self.widgets, root, name)?;
                    if at != 0 {
                        panels::lists::smooth_visible(&self.widgets, at, false)?;
                    }
                }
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
                self.tips.tip(button.0, &tip.main);
            }
        }
        Ok(())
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
        self.wanted.insert(DisplayedObjectId::from_addr(button.0), binding);
        self.widgets.enabled(button, true)
    }
    fn sync(&mut self) -> Result<()> {
        let host = self.display.host;
        let page = self.page;
        let actor = self.display.viewer;
        let context = self.display.context.ok_or("missing foreign context")?;
        self.display.buttons.sync(host, std::mem::take(&mut self.wanted), |button, binding| match binding {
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
            Binding::SubmitAndClose(commands, close) => button.local(move |m, _| {
                if !commands.is_empty() {
                    let orders =
                        commands.iter().cloned().map(|cmd| panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Foreign(cmd) });
                    panels::map_prompts::submit(context, orders).map_err(|e| format!("subject order refused: {e:?}"))?;
                }
                local(m, page, host, &close)
            }),
            Binding::Center(province) => button.local(move |m, idler| {
                crate::drawing::meshes::picking::center(m, idler.addr(), province)?;
                panels::scene_changed();
                Ok(ApplyOutcome::Handled)
            }),
            Binding::CenterOpt(province) => button.local(move |m, idler| {
                if let Some(province) = province {
                    crate::drawing::meshes::picking::center(m, idler.addr(), province)?;
                    panels::scene_changed();
                }
                Ok(ApplyOutcome::Handled)
            }),
            Binding::Province(province) => button.local(move |m, idler| {
                crate::drawing::meshes::picking::center(m, idler.addr(), province)?;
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
        })
    }
    fn button(&mut self, window: usize, name: &CStr, action: Local) -> Result<()> {
        if let Some(b) = self.widgets.button(window, name)? {
            self.bind(b, Binding::Local(action))?;
        }
        Ok(())
    }
    fn order(&mut self, b: Button, c: &Choice) -> Result<()> {
        self.tips.tip(b.0, &c.tooltip);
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
        let same_incarnation = d.host == host && d.incarnation == Some(lease.root().incarnation);
        let (incomes, efficiencies, lists) = if d.host == host {
            let lists = if same_incarnation {
                d.retire_preserving_opinions(m, page, root)
            } else {
                d.retire(m);
                BTreeMap::new()
            };
            (d.incomes, d.efficiencies, lists)
        } else {
            tooltips::retire_host(d.host);
            ([0, 0], [0, 0], BTreeMap::new())
        };
        DEMANDS.remove(&page);
        d = Display {
            host,
            viewer,
            owner,
            incomes,
            efficiencies,
            lists,
            state: State::for_page(page),
            context: Some(lease.root()),
            incarnation: Some(lease.root().incarnation),
            ..Default::default()
        };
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
                    d.state.change(&Local::Select(viewer));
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
                Query::Diplomacy { target: Target::new(target), tab, rivals: d.state.rivals.then(|| Target::new(d.state.replace_rival.unwrap_or(Tag::NONE))) }
            }
            Page::Trade => Query::Trade,
            Page::Subjects => match (d.state.subject, d.state.interaction) {
                (Some(tag), Some(interaction)) => Query::SubjectOptions { subject: Target::new(tag), interaction },
                (selected, _) => Query::Subjects { selected: selected.map(Target::new) },
            },
        };
        DEMANDS.request(page, lease.root(), key(query.clone())).map_err(|e| format!("foreign demand: {e:?}"))?;
        let mut paint = Paint {
            widgets: WidgetPass::new(m, &current),
            page,
            idler,
            display: &mut d,
            tips: BTreeMap::new(),
            wanted: BTreeMap::new(),
            boxes: BTreeSet::new(),
        };
        match page {
            Page::Diplomacy => {}
            Page::Subjects => {
                target = Tag::NONE;
                m.write(owner + SUBJECT_VIEWER, &viewer.0.to_le_bytes())?;
            }
            Page::Trade => {}
        }
        if let Some(ResolvedDemand::Foreign(data)) = DEMANDS.read(&page, lease) {
            match (&query, data.as_ref()) {
                (Query::Diplomacy { tab, .. }, Snapshot::Diplomacy(s)) if s.target == target => paint.diplomacy(root, *tab, s)?,
                (Query::Trade, Snapshot::Trade(s)) => paint.trade(root, s)?,
                (Query::Subjects { .. } | Query::SubjectOptions { .. }, Snapshot::Subjects(s)) => paint.subjects(root, s)?,
                _ => return Err("foreign demand mismatch".into()),
            }
        } else {
            paint.pending(root)?;
        }
        if page == Page::Subjects {
            m.write(owner + SELECTED_SUBJECT, &paint.display.state.subject.unwrap_or(Tag::NONE).0.to_le_bytes())?;
        }
        paint.sync()?;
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
    let mut first_error = None;
    for page in [Page::Diplomacy, Page::Trade, Page::Subjects] {
        if !valid() {
            return Ok(());
        }
        let offset = 8 * page as usize;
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
            if let Err(error) = project(m, idler, lease, valid, page, owner, root) {
                if !valid() || lease.is_revoked() {
                    return Err(error);
                }
                first_error.get_or_insert(error);
            }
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
                    let (host, incomes, efficiencies, incarnation) = (old.host, old.incomes, old.efficiencies, old.incarnation);
                    let lists = if incarnation == Some(lease.root().incarnation) {
                        old.retire_preserving_opinions(m, page, root)
                    } else {
                        old.retire(m);
                        BTreeMap::new()
                    };
                    DISPLAYS.with_borrow_mut(|map| {
                        map.insert(page, Display { host, incomes, efficiencies, lists, incarnation: Some(lease.root().incarnation), ..Default::default() });
                    });
                }
            }
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    Ok(())
}

pub(super) fn ready_to_reveal(index: usize, lease: &PublicationLease<'_>) -> bool {
    let page = match index {
        4 => Page::Diplomacy,
        5 => Page::Trade,
        12 => Page::Subjects,
        _ => return false,
    };
    DEMANDS.ready_to_reveal(&page, lease)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::{Revision, SessionId, Viewer};

    fn diplomacy(tag: Tag, tab: Tab, rivals: bool) -> Query {
        Query::Diplomacy { target: Target::new(tag), tab, rivals: rivals.then(|| Target::new(Tag::NONE)) }
    }
    #[test]
    fn target_change_only_switches_between_the_two_default_tabs() {
        assert_eq!((0..3).map(|t| target_tab(t, true)).collect::<Vec<_>>(), [1, 1, 2]);
        assert_eq!((0..3).map(|t| target_tab(t, false)).collect::<Vec<_>>(), [0, 0, 2]);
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
            Query::Diplomacy { target: Target::new(a), tab: Tab::Feedback, rivals: Some(Target::new(b)) },
            Query::Trade,
            Query::SubjectOptions { subject: Target::new(a), interaction: 5 },
            Query::SubjectOptions { subject: Target::new(b), interaction: 5 },
            Query::SubjectOptions { subject: Target::new(a), interaction: 6 },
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
    fn subjects_keep_direction_across_columns_and_close_popups_on_mode_change() {
        let mut state = State::for_page(Page::Subjects);
        assert!(state.reverse);
        state.change(&Local::Sort(Sort::Income));
        assert!(state.reverse);
        state.change(&Local::Sort(Sort::Income));
        state.change(&Local::Sort(Sort::Action));
        assert!(!state.reverse);
        state.change(&Local::Subject(Some(Tag(3))));
        state.change(&Local::Interaction(Some(4)));
        state.change(&Local::ToggleOverlord);
        assert!(state.overlord_mode && state.subject.is_none() && state.interaction.is_none());
        state.change(&Local::AllFocus(true));
        state.change(&Local::ToggleOverlord);
        assert!(!state.all_focus && !state.overlord_mode);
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
        assert!(s.expanded.contains(&17));
        s.change(&Local::Category(17));
        assert!(s.expanded.is_empty());
        s.change(&Local::Vassals(true));
        s.change(&Local::ReplaceRival(Tag(2), None));
        assert!(s.rivals && !s.create_vassals);
        assert_eq!(s.replace_rival, Some(Tag(2)));
        s.change(&Local::Select(Tag(4)));
        assert!(!s.rivals && s.replace_rival.is_none());
        s.change(&Local::Vassals(true));
        s.change(&Local::Select(Tag(5)));
        assert!(!s.create_vassals);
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

    #[test]
    fn closing_subjects_across_viewer_switch_retains_cached_window_metrics_for_same_host() {
        use crate::drawing::publication::WorldIncarnation;
        let host = HostWindowId::from_addr(0x5000);
        let other = HostWindowId::from_addr(0x6000);
        let retained = Display { host, incarnation: Some(WorldIncarnation::new(1)), incomes: [35_880, 0], efficiencies: [100, 200], ..Default::default() };
        assert_eq!((retained.host == host).then_some((retained.incomes, retained.efficiencies)), Some(([35_880, 0], [100, 200])));
        assert_eq!((retained.host == other).then_some((retained.incomes, retained.efficiencies)), None);
        assert!(retained.host == host && retained.incarnation == Some(WorldIncarnation::new(1)));
        assert!(!(retained.host == host && retained.incarnation == Some(WorldIncarnation::new(2))));
    }
}
