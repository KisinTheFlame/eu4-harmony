//! The country page and each of its child controls belong to the GUI thread.
//! Keep receivers through equal projections so an outstanding press survives.
mod chart;
mod economy_page;
mod guards;
pub mod icons;
mod ideas;
pub(super) mod rows;
mod technology;
use super::{
    actions::ApplyOutcome,
    bindings,
    economy::{self, Pricing},
    page_demand::PageDemands,
    pass,
    reconciler::*,
    sliders,
    widgets::WidgetPass,
    DisplayedObjectId, DomainCommand, GameText, GuiPassGuard, HostWindowId, IdlerId, PublicationLease, PublicationRoot, ResolvedDemand, Tag, ROOT,
};
use crate::publication::{DemandKey, DemandScope, EconomyControlSlots, EconomyPricingAction, EconomySliders, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::{
    development::{Command, InstitutionTips, Offer, Preview, Query, Snapshot},
    ConfirmPrompt,
};
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::GuiWindow,
    points::{GameFunction, Point},
    replace_hook,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::CStr,
};

const TECHNOLOGY: usize = 0x1d4e830;
const IDEAS: usize = 0x1d46e98;
const OPEN: usize = 0x280;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Page {
    Economy = 0,
    Technology = 1,
    Ideas = 9,
}
impl Page {
    fn class(self) -> usize {
        match self {
            Self::Economy => economy::CLASS,
            Self::Technology => TECHNOLOGY,
            Self::Ideas => IDEAS,
        }
    }
    fn query(self, state: &State) -> Query {
        match self {
            Self::Economy => Query::Economy { preview: state.preview },
            Self::Technology => Query::Technology,
            Self::Ideas => Query::Ideas { picker: state.menu.is_open(Menu::IdeaGroups) },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Loans,
    Institutions(Option<i32>),
    IdeaGroups,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Question {
    command: Command,
    text: ConfirmPrompt,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Questions {
    ordinary: Question,
    shifted: Option<Question>,
}
impl Questions {
    fn select(&self, shift: bool) -> &Question {
        self.shifted.as_ref().filter(|_| shift).unwrap_or(&self.ordinary)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    NationalIdeas(Tag),
    Post(Command),
    Ineligible,
    Ask(Box<Questions>),
    Local(Subpanel<Menu>),
    Origin(eu4_harmony_core_domain::ProvinceId),
}
type View<'a, 'm> = Scope<'a, 'm, Action>;

fn click(intent: Action, enabled: bool) -> Click<Action> {
    if enabled {
        Click::Action { enabled, intent }
    } else {
        Click::Decorative { enabled }
    }
}

fn offer_click(offer: &Offer, shifted: Option<&Offer>) -> Click<Action> {
    let question = |o: &Offer| o.confirm.clone().map(|text| Question { command: o.command.clone(), text });
    let intent = match question(offer) {
        Some(ordinary) => Action::Ask(Box::new(Questions { ordinary, shifted: shifted.and_then(question) })),
        None => Action::Post(offer.command.clone()),
    };
    click(intent, offer.enabled)
}

impl PanelAction<Action> for Offer {
    fn click(&self) -> Click<Action> {
        offer_click(self, None)
    }
    fn tip(&self) -> TipSpec<'_> {
        (&self.tooltip, &self.delayed).into()
    }
}

impl<'m> View<'_, 'm> {
    fn offer(&mut self, name: &CStr, offer: &Offer) -> Result<()> {
        self.button(ButtonNode::action(name, Some(offer)).show(Visibility::Keep)).map(drop)
    }

    fn open_menu(&mut self, name: &CStr, menu: Menu, enabled: bool, tip: &GameText) -> Result<()> {
        self.button(ButtonNode::new(name, click(Action::Local(Subpanel::Open(menu)), enabled), tip)).map(drop)
    }

    fn drawer(&mut self, name: &[u8], open: bool) -> Result<Option<View<'_, 'm>>> {
        let Some(mut child) = self.subwindow(name, Some(open))? else { return Ok(None) };
        child.local(c"back_button", Action::Local(Subpanel::Closed), TipSpec::Empty)?;
        Ok(Some(child))
    }

    fn raised_drawer(&mut self, name: &[u8], open: bool) -> Result<Option<View<'_, 'm>>> {
        let Some(mut child) = self.raised_subwindow(name, open)? else { return Ok(None) };
        child.local(c"back_button", Action::Local(Subpanel::Closed), TipSpec::Empty)?;
        Ok(Some(child))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    controls: EconomyControlSlots,
    sliders: EconomySliders,
}
impl Sample {
    // A local tab switch submits the seed in local_preview. There is no
    // native refresh on that path. Replay the two subsequent observations
    // once, and only update the balance when controls change thereafter.
    fn projection(self, actor: Tag, previous: Option<Self>) -> impl Iterator<Item = EconomyPricingAction> {
        let sliders = self.sliders;
        [
            previous.is_none().then_some(EconomyPricingAction::RowRefresh { actor, sliders }),
            (previous != Some(self)).then_some(EconomyPricingAction::BalanceUpdate { actor, sliders, controls: self.controls }),
        ]
        .into_iter()
        .flatten()
    }
}
#[derive(Default)]
struct Display {
    canvas: HostReconciler<Action>,
    page: usize,
    visible: bool,
    state: State,
}

impl Display {
    fn attach(&mut self, m: &Memory, kind: Page, page: usize, host: HostWindowId, context: PublicationRoot) -> bool {
        let previous = self.canvas.owner();
        if kind == Page::Economy && previous.is_some_and(|(owner, old)| owner == host && old.incarnation != context.incarnation) {
            economy_page::clear_slots(m, page);
        }
        self.page = page;
        if self.canvas.attach(m, host, context).is_some() {
            DEMANDS.remove(&kind);
            self.state = State { picker_visible: self.state.picker_visible, ..Default::default() };
            return true;
        }
        previous.is_none()
    }

    fn context(&self, host: HostWindowId, actor: Tag) -> Option<PublicationRoot> {
        let (owner, context) = self.canvas.owner()?;
        (self.visible && owner == host && context.viewer.seen_as() == actor).then_some(context)
    }

    fn hide(&mut self, m: &Memory) {
        if self.visible {
            self.canvas.hide(m, true);
            self.state.hide();
            self.visible = false;
        }
    }
}

#[derive(Default)]
struct State {
    balanced_root: Option<PublicationRoot>,
    menu: Subpanel<Menu>,
    picker_visible: bool,
    preview: Option<Preview>,
    detail: PageDemands<()>,
    sample: Option<Sample>,
    chart: Option<(usize, Vec<i32>)>,
    artwork: icons::Artwork,
}
impl State {
    // Keep the ordinary budget registered while pricing a drag. The next
    // publication may already contain the committed settings when the user
    // returns. Closing the idea picker also needs its ordinary page back.
    fn answer<'a>(&self, kind: Page, lease: &'a PublicationLease<'_>) -> Result<Option<&'a ResolvedDemand>> {
        let base = match kind {
            Page::Economy => Query::Economy { preview: None },
            Page::Ideas => Query::Ideas { picker: false },
            Page::Technology => Query::Technology,
        };
        let query = kind.query(self);
        let detailed = query != base;
        DEMANDS.request(kind, lease.root(), key(base)).map_err(|e| format!("country demand failed: {e:?}"))?;
        if detailed {
            self.detail.request((), lease.root(), key(query)).map_err(|e| format!("country detail demand failed: {e:?}"))?;
            if let Some(answer) = self.detail.read(&(), lease) {
                return Ok(Some(answer));
            }
            if kind == Page::Ideas {
                return Ok(None);
            }
        } else if kind != Page::Technology || self.menu.is_closed() {
            self.detail.reset();
        }
        Ok(DEMANDS.read(&kind, lease))
    }

    // The origin tooltip evaluates every owned province. Subscribe only for
    // the displayed institution and never reuse the previous selection's text.
    fn institution_tips<'a>(&self, index: i32, lease: &'a PublicationLease<'_>) -> Result<Option<&'a InstitutionTips>> {
        self.detail.request((), lease.root(), key(Query::Institution { index })).map_err(|e| format!("institution demand failed: {e:?}"))?;
        match self.detail.read(&(), lease) {
            Some(ResolvedDemand::Development(snapshot)) => match snapshot.as_ref() {
                Snapshot::Institution(tips) => Ok(Some(tips)),
                _ => Err("unexpected institution answer".into()),
            },
            _ => Ok(None),
        }
    }

    fn hide(&mut self) {
        self.detail.reset();
        self.menu.close();
        self.sample = None;
        self.balanced_root = None;
    }
}
static DEMANDS: PageDemands<Page> = PageDemands::new();
thread_local! {
    static PAGES: RefCell<BTreeMap<Page, Display>> = const { RefCell::new(BTreeMap::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        BUSY.set(false)
    }
}
pub(super) fn reset() {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    DEMANDS.reset();
    let Some(&m) = eu4_harmony_core_native::memory() else {
        for (_, mut display) in PAGES.take() {
            display.canvas.retire(&Memory { base: 0 }, false);
        }
        return;
    };
    for (kind, mut display) in PAGES.take() {
        let page = display.page;
        let live = super::on_gui_thread()
            && display.canvas.owner().is_some_and(|(host, _)| {
                m.ptr(page) == Ok(m.at(kind.class())) && m.ptr(page + ROOT) == Ok(host.addr()) && m.u8(host.addr() + GuiWindow::DEAD) == Ok(0)
            });
        if live && kind == Page::Economy {
            economy_page::clear_slots(&m, page);
        }
        display.canvas.retire(&m, live);
    }
}

fn close_picker(_: &Memory, _: usize) {
    PAGES.with_borrow_mut(|pages| {
        if let Some(display) = pages.get_mut(&Page::Ideas) {
            display.state.menu.close();
        }
    });
    pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
}

fn bind(kind: Page, host: HostWindowId, button: bindings::Button, actor: Tag, action: Action) -> Result<bindings::Registration> {
    match action {
        Action::NationalIdeas(tag) => button.local(move |m, idler| {
            super::open_diplomacy(m, idler.addr(), tag)?;
            Ok(ApplyOutcome::Rebuild)
        }),
        Action::Ineligible => button.local(|_, _| Ok(ApplyOutcome::Handled)),
        Action::Post(c @ Command::WarTaxes { .. }) => button.command_with_sound(actor, DomainCommand::Development(c), Some(b"war_taxes")),
        Action::Post(c) => button.command(actor, DomainCommand::Development(c)),
        Action::Ask(choices) => button.local(move |m, idler| {
            let Some(root) = PAGES.with_borrow(|pages| pages.get(&kind).and_then(|display| display.context(host, actor))) else {
                return Ok(ApplyOutcome::Handled);
            };
            let question = choices.select(crate::host().modifiers_held().shift);
            let after = matches!(question.command, Command::Choose { abandon: false, .. }).then_some(close_picker as fn(&Memory, usize));
            super::map_prompts::confirm_domain(
                m,
                idler.addr(),
                root,
                actor,
                DomainCommand::Development(question.command.clone()),
                question.text.clone(),
                after,
            )?;
            Ok(ApplyOutcome::Rebuild)
        }),
        Action::Origin(id) => button.local(move |m, idler| {
            use eu4_harmony_core_native::objects::{camera::functions::LOOK_AT_PROVINCE, Map};
            // Like the top bar, resolve only against stable CMap geometry.
            if let Some(map) = Map::current(m)? {
                if let Some(p) = map.provinces().get(m, id.get() as usize, eu4_harmony_core_domain::MAX_PROVINCES + 1)? {
                    if idler.addr() != 0 && p.id(m)? as u32 == id.get() {
                        LOOK_AT_PROVINCE.call(m, [idler.addr(), p.addr()])?;
                    }
                }
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Action::Local(change) => button.local(move |_, _| {
            PAGES.with_borrow_mut(|pages| {
                if let Some(page) = pages.get_mut(&kind).filter(|s| s.context(host, actor).is_some()) {
                    page.state.menu = change;
                }
            });
            Ok(ApplyOutcome::Rebuild)
        }),
    }
}

fn key(query: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Development(query))
}

pub fn open_institutions(m: &Memory, idler: usize) -> Result<()> {
    let kind = Page::Technology;
    let page = m.ptr(super::pages(m, idler)? + 8 * kind as usize)?;
    if page == 0 || m.ptr(page)? != m.at(kind.class()) {
        return Ok(());
    }
    let root = m.ptr(page + ROOT)?;
    let context = super::ordered_root().ok_or("missing technology viewer")?;
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 {
        return Ok(());
    }
    let mut display = PAGES.with_borrow_mut(|pages| pages.remove(&kind)).unwrap_or_default();
    display.attach(m, kind, page, HostWindowId::from_addr(root), context);
    display.state.menu = Subpanel::Open(Menu::Institutions(None));
    PAGES.with_borrow_mut(|pages| pages.insert(kind, display));
    pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}

fn show(m: &Memory, kind: Page, page: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, pricing: Option<Pricing>) -> Result<()> {
    if page == 0 || m.ptr(page)? != m.at(kind.class()) || BUSY.replace(true) {
        return Ok(());
    }
    let _guard = Guard;
    let generation = GENERATION.get();
    let root = m.ptr(page + ROOT)?;
    let actor = lease.root().viewer.seen_as();
    let current =
        || valid() && generation == GENERATION.get() && !lease.is_revoked() && m.ptr(page + ROOT) == Ok(root) && m.u8(root + GuiWindow::DEAD) == Ok(0);
    if root == 0 || !current() || m.ptr(root)? != m.at(eu4_harmony_core_native::objects::gui::classes::WINDOW) {
        return Ok(());
    }
    let host = HostWindowId::from_addr(root);
    let mut display = PAGES.with_borrow_mut(|p| p.remove(&kind)).unwrap_or_default();
    let new_host = display.attach(m, kind, page, host, lease.root());
    display.visible = true;
    let result = (|| {
        let widgets = WidgetPass::new(m, &current);
        let mut view = display.canvas.begin_pass(&widgets, IdlerId::from_addr(super::gui_idler_addr()))?;
        let state = &mut display.state;
        if kind == Page::Economy {
            view.price(state, page, lease, new_host, pricing)?;
        }
        let Some(ResolvedDemand::Development(snapshot)) = state.answer(kind, lease)? else {
            display.canvas.discard();
            widgets.refresh_scripted_host(root, actor, actor)?;
            if widgets.changed.get() {
                crate::host().bump_gui_reuse_epoch()
            }
            return Ok(());
        };
        state.artwork.begin();
        match (kind, snapshot.as_ref()) {
            (Page::Economy, Snapshot::Economy(b)) => view.budget(state, page, b)?,
            (Page::Technology, Snapshot::Technology(t)) => view.research(state, t, lease)?,
            (Page::Ideas, Snapshot::Ideas(i)) => view.ideas(state, i)?,
            _ => return Err("unexpected country page answer".into()),
        }
        state.artwork.finish();
        display.canvas.commit_pass(&widgets, actor, Some(lease.sequence()), |button, action| bind(kind, host, button, actor, action))?;
        widgets.check()?;
        if widgets.changed.get() {
            crate::host().bump_gui_reuse_epoch()
        }
        Ok(())
    })();
    if result.is_err() {
        display.canvas.discard();
    }
    if current() {
        PAGES.with_borrow_mut(|p| p.insert(kind, display));
    } else {
        display.canvas.retire(m, false);
        DEMANDS.remove(&kind);
    }
    result
}

fn refresh(kind: Page, page: usize, pricing: Option<Pricing>) {
    if !super::on_gui_thread() || BUSY.get() {
        return;
    }
    let m = hooked_memory();
    let _pass = GuiPassGuard::enter(&m, None);
    if !m.ptr(page + ROOT).is_ok_and(|root| super::displayed_open(root, true)) {
        return;
    }
    if pricing == Some(Pricing::Balance)
        && super::with_active_lease(|lease| {
            PAGES.with_borrow(|pages| {
                let Some(state) = pages.get(&Page::Economy).filter(|s| s.visible && s.page == page).map(|d| &d.state) else { return false };
                state.balanced_root == Some(lease.root())
                    && state.sample.is_some_and(|prev| {
                        sliders::read_control_slots(&m, page) == Ok(prev.controls) && sliders::read_slider_values(&m, page) == Ok(prev.sliders)
                    })
            })
        }) == Some(true)
    {
        return;
    }
    super::with_active_lease(|lease| {
        if let Err(error) = show(&m, kind, page, lease, &|| true, pricing) {
            eu4_harmony_core_base::log_once!("drawing: country page refresh failed: {error}");
        }
    });
    pass::invalidate_projection();
}
pub(super) fn pricing(page: usize, step: Pricing) {
    refresh(Page::Economy, page, Some(step))
}

// A drag can move a thumb between GUI passes without a native balance
// callback or a new publication. Recheck only the currently displayed page.
pub(super) fn maintenance_changed(m: &Memory, idler: usize) -> bool {
    if idler == 0 || BUSY.get() || sliders::applying_writeback() {
        return false;
    }
    let Some((page, root, previous)) = PAGES.with_borrow(|pages| {
        let display = pages.get(&Page::Economy).filter(|s| s.visible)?;
        Some((display.page, display.canvas.owner()?.0.addr(), display.state.sample?))
    }) else {
        return false;
    };
    if economy::page0(m, idler) != Ok(page) || m.ptr(page + ROOT) != Ok(root) || !super::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)) {
        return true;
    }
    sliders::read_control_slots(m, page) != Ok(previous.controls) || sliders::read_slider_values(m, page) != Ok(previous.sliders)
}

fn page_from_index(index: usize) -> Option<Page> {
    match index {
        0 => Some(Page::Economy),
        1 => Some(Page::Technology),
        9 => Some(Page::Ideas),
        _ => None,
    }
}

fn live_page(m: &Memory, idler: usize, kind: Page) -> Option<(usize, usize)> {
    let first = super::pages(m, idler).ok()?;
    let page = m.ptr(first + 8 * kind as usize).ok()?;
    if page == 0 || m.ptr(page).ok() != Some(m.at(kind.class())) {
        return None;
    }
    let root = m.ptr(page + ROOT).ok()?;
    (root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0)).then_some((page, root))
}

pub(super) fn ensure_demand(m: &Memory, idler: usize, index: usize, context: PublicationRoot) -> Result<bool> {
    let Some(kind) = page_from_index(index) else { return Ok(false) };
    if live_page(m, idler, kind).is_none() {
        return Ok(false);
    }
    let base = match kind {
        Page::Economy => Query::Economy { preview: None },
        Page::Ideas => Query::Ideas { picker: false },
        Page::Technology => Query::Technology,
    };
    DEMANDS.request(kind, context, key(base)).map_err(|e| format!("country demand failed: {e:?}"))?;
    let awaiting = super::with_active_lease(|l| DEMANDS.awaiting_publication(&kind, l))
        .or_else(|| crate::host().acquire().filter(|l| !l.is_revoked()).map(|l| DEMANDS.awaiting_publication(&kind, l.as_ref())))
        .unwrap_or(true);
    if awaiting {
        super::note_world_dirty(context.revision.next());
    }
    Ok(true)
}

pub(super) fn ready_to_reveal(m: &Memory, idler: usize, index: usize, lease: &PublicationLease<'_>) -> bool {
    let Some(kind) = page_from_index(index) else { return false };
    if live_page(m, idler, kind).is_none() {
        return true;
    }
    DEMANDS.ready_to_reveal(&kind, lease)
}

pub(super) fn freeze_bindings(index: usize) {
    let Some(kind) = page_from_index(index) else { return };
    PAGES.with_borrow_mut(|pages| {
        if let Some(display) = pages.get_mut(&kind) {
            display.canvas.clear_bindings();
        }
    });
}

pub(super) fn retire_demands() {
    DEMANDS.reset();
    PAGES.with_borrow_mut(|pages| {
        for display in pages.values_mut() {
            display.state.detail.reset();
        }
    });
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !super::uses_ordered_inputs() || !super::on_gui_thread() || BUSY.get() {
        return valid();
    }
    let Ok(first) = super::pages(m, idler) else {
        reset();
        return valid();
    };
    let mut success = true;
    let pending_target = super::pending_country_page(idler);
    for kind in [Page::Economy, Page::Technology, Page::Ideas] {
        if !valid() {
            return false;
        }
        let index = kind as usize;
        let page = m.ptr(first + 8 * index).unwrap_or(0);
        let root = if page != 0 && m.ptr(page) == Ok(m.at(kind.class())) { m.ptr(page + ROOT).unwrap_or(0) } else { 0 };
        if root == 0 || m.u8(root + GuiWindow::DEAD) != Ok(0) || !super::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)) {
            if pending_target == Some(index) {
                continue;
            }
            if kind == Page::Ideas && PAGES.with_borrow(|pages| pages.get(&kind).is_some_and(|s| s.state.picker_visible)) {
                let w = WidgetPass::new(m, valid);
                if let Err(error) = ideas::hide_picker(&w, idler, root) {
                    if !valid() || lease.is_revoked() {
                        return false;
                    }
                    super::projection::log_domain_failure("development", Some(lease.root()), error);
                    success = false;
                } else {
                    crate::host().bump_gui_reuse_epoch();
                }
            }
            if let Some(mut display) = PAGES.with_borrow_mut(|pages| pages.remove(&kind)) {
                let host = HostWindowId::from_addr(root);
                if root == 0 || m.u8(root + GuiWindow::DEAD) != Ok(0) || !display.canvas.owner().is_some_and(|(owner, _)| owner == host) {
                    display.canvas.retire(m, false);
                    DEMANDS.remove(&kind);
                } else {
                    // Defer attachment until the page opens. A hidden economy
                    // page must still seed the new viewer's maintenance values.
                    if display.canvas.owner().is_some_and(|(_, context)| !context.same_context(&lease.root())) {
                        DEMANDS.remove(&kind);
                    }
                    display.state.picker_visible = false;
                    display.hide(m);
                    PAGES.with_borrow_mut(|pages| pages.insert(kind, display));
                }
            }
            continue;
        }
        if pending_target.is_some_and(|target| target != index) {
            freeze_bindings(index);
            continue;
        }
        if let Err(error) = show(m, kind, page, lease, valid, None) {
            if !valid() || lease.is_revoked() {
                return false;
            }
            super::projection::log_domain_failure("development", Some(lease.root()), error);
            success = false;
        }
    }
    success && valid()
}

macro_rules! page_hook {
    ($hook:ident, $kind:ident) => {
        replace_hook! {
            $hook(ctx) => {
                if !super::uses_ordered_inputs() {
                    return Replace::Original;
                }
                refresh(Page::$kind, ctx.rcx, None);
                Replace::Return
            }
        }
    };
}
page_hook!(TECH_ROWS, Technology);
page_hook!(TECH_UPDATE, Technology);
page_hook!(IDEA_ROWS, Ideas);
page_hook!(IDEA_UPDATE, Ideas);

// The tab-switch path calls the row updater directly a second time and
// resolves the selected institution through the idler before opening.
replace_hook! {
    TECH_OPEN(ctx) => {
        if !super::uses_ordered_inputs() {
            return Replace::Original;
        }
        if super::on_gui_thread() {
            let m = hooked_memory();
            if let Ok(root) = m.ptr(ctx.rcx + ROOT) {
                if root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0) {
                    let live = || m.ptr(ctx.rcx + ROOT) == Ok(root);
                    if WidgetPass::new(&m, &live).call(root, OPEN, &[root]).is_ok() {
                        refresh(Page::Technology, ctx.rcx, None);
                    }
                }
            }
        }
        Replace::Return
    }
}

// A missing or expired published hover must not fall back to a live
// country read. The native return buffer also includes placement flags.
macro_rules! hover_hook {
    ($hook:ident) => {
        replace_hook! {
            $hook(ctx) => {
                if !super::uses_ordered_inputs() {
                    return Replace::Original;
                }
                ctx.rax = super::tooltips::country_hover(ctx.rcx, ctx.rdx, ctx.r8, None);
                Replace::Return
            }
        }
    };
}
hover_hook!(TECH_HOVER);
hover_hook!(IDEA_HOVER);
hover_hook!(ECONOMY_HOVER);

pub(super) fn points() -> Vec<Point> {
    let mut p = vec![
        Point::keep(0x10146deusize, "48 8d 05 4b a1 d3 00 48 89 07", "Technology page class").uses(&[TECHNOLOGY]),
        Point::keep(0xfa631cusize, "48 8d 05 75 0b da 00 48 89 06", "Ideas page class").uses(&[IDEAS]),
        Point::keep(0x1015736, "ff 90 88 00 00 00 49 8b 06 49 8b ce ff 50 60", "Raise institutions drawer graphics node").uses(&[GuiWindow::RAISE_NODE]),
        Point::keep(0x1015105usize, "ff 90 80 02 00 00", "Show technology on tab switch").uses(&[OPEN]),
        Point::keep(0x100fe61usize, "48 8b 08 4c 8b 81 d0 02 00 00", "Measure a technology unlock icon").uses(&[super::widgets::ICON_SIZE]),
        Point::keep(0x100feadusize, "48 8b 07 48 8b 98 88 02 00 00", "Center a technology unlock icon")
            .uses(&[eu4_harmony_core_native::objects::GuiElement::PLACE]),
    ];
    for (class, slot, rva, bytes, description, hook) in [
        (TECHNOLOGY, 0x20, 0x1015000usize, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40", "Open technology from another tab", &TECH_OPEN),
        (TECHNOLOGY, 0x48, 0x10161a0, "40 53 48 83 ec 40 48 8b 89 a0 00 00 00 48 8b 01", "Refresh technology rows", &TECH_ROWS),
        (TECHNOLOGY, 0x50, 0x1015e50, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Update technology", &TECH_UPDATE),
        (IDEAS, 0x48, 0xfa8060, "48 8b c4 55 53 56 57 41 54 41 55 41 56 41 57", "Refresh idea groups", &IDEA_ROWS),
        (IDEAS, 0x50, 0xfa6b90, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Update idea groups", &IDEA_UPDATE),
        (TECHNOLOGY, 0x60, 0x1016390, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54", "Technology hover", &TECH_HOVER),
        (IDEAS, 0x60, 0xfa8b40, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "Ideas hover", &IDEA_HOVER),
        (economy::CLASS, 0x60, 0xec1aa0, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54", "Economy hover", &ECONOMY_HOVER),
    ] {
        p.push(Point::method(class, slot, rva, description));
        p.push(Point::replace_hook(rva, bytes, description, hook));
    }
    p.extend(rows::points());
    p.extend(icons::points());
    p.extend(guards::points());
    p.extend(chart::points());
    p
}

#[cfg(test)]
mod tests;
