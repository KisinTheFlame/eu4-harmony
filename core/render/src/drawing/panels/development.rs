//! The country page and each of its child controls belong to the GUI thread.
//! Keep receivers through equal projections so an outstanding press survives.
mod chart;
mod guards;
pub(in crate::drawing) mod icons;
mod project;
pub(super) mod rows;
use super::{
    actions::ApplyOutcome,
    bindings::{self, BindingSet},
    economy::{self, Pricing},
    page_demand::PageDemands,
    pass, sliders, staged, tooltips,
    widgets::WidgetPass,
    DisplayedObjectId, DomainCommand, GuiPassGuard, HostWindowId, PublicationLease, ResolvedDemand, Tag, ROOT,
};
use crate::drawing::publication::{DemandKey, DemandScope, EconomyControlSlots, EconomyPricingAction, EconomySliders, HoverContent, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::GuiWindow,
    points::{GameFunction, Point},
    replace_hook,
};
use eu4_harmony_core_world::domain::{
    development::{Command, InstitutionTips, Preview, Query, Snapshot},
    ConfirmPrompt,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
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
            Self::Ideas => Query::Ideas { picker: state.local.open },
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct Local {
    open: bool,
    institution: Option<i32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Toggle {
    Open,
    Close,
    Select(i32),
}
impl Local {
    fn apply(&mut self, change: Toggle) {
        match change {
            Toggle::Open => {
                self.open = true;
                self.institution = None;
            }
            Toggle::Close => self.open = false,
            Toggle::Select(i) => {
                self.open = true;
                self.institution = Some(i)
            }
        }
    }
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
    Local(Toggle),
    Origin(eu4_harmony_core_world::domain::ProvinceId),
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
struct State {
    root: usize,
    page: usize,
    context: Option<super::PublicationRoot>,
    balanced_root: Option<super::PublicationRoot>,
    actor: Option<Tag>,
    local: Local,
    picker_visible: bool,
    visible: bool,
    preview: Option<Preview>,
    detail: PageDemands<()>,
    sample: Option<Sample>,
    chart: Option<(usize, Vec<i32>)>,
    rows: rows::Rows,
    images: BTreeMap<usize, super::GameText>,
    receivers: BindingSet<Action>,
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
        } else if kind != Page::Technology || !self.local.open {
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
        if self.visible {
            tooltips::retire_host(HostWindowId::from_addr(self.root));
            self.receivers.clear();
            self.detail.reset();
            self.local = Local::default();
            self.sample = None;
            self.balanced_root = None;
            self.visible = false;
        }
    }
}
static DEMANDS: PageDemands<Page> = PageDemands::new();
thread_local! {
    static PAGES: RefCell<BTreeMap<Page, State>> = const { RefCell::new(BTreeMap::new()) };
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
    let states = PAGES.take();
    for state in states.into_values() {
        tooltips::retire_host(HostWindowId::from_addr(state.root))
    }
}

fn close_picker(_: &Memory, _: usize) {
    PAGES.with_borrow_mut(|pages| {
        if let Some(state) = pages.get_mut(&Page::Ideas) {
            state.local.apply(Toggle::Close);
        }
    });
    pass::invalidate_projection();
    staged::bump_gui_reuse_epoch();
}

fn picker_visibility(w: &WidgetPass, idler: usize, root: usize, open: bool) -> Result<()> {
    if idler != 0 {
        let common = w.m.ptr(idler + super::COMMON)?;
        if common != 0 && w.m.u8(common + GuiWindow::DEAD)? == 0 {
            w.window(super::tabs(w.m, common)?, !open)?;
        }
    }
    if root != 0 && w.m.u8(root + GuiWindow::DEAD)? == 0 {
        for name in [c"domesticpanel_bg", c"topGold"] {
            if let Some(icon) = w.icon(root, name)? {
                w.scripted(icon.0, !open)?;
            }
        }
        if !open {
            w.window(w.subwindow(root, b"countryideaview_ideagroupunlock")?, false)?;
        }
    }
    Ok(())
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
            let Some(root) = PAGES.with_borrow(|pages| {
                pages.get(&kind).filter(|state| state.visible && state.root == host.addr() && state.actor == Some(actor)).and_then(|state| state.context)
            }) else {
                return Ok(ApplyOutcome::Handled);
            };
            let question = choices.select(crate::input::modifiers_held().shift);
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
                if let Some(p) = map.provinces().get(m, id.get() as usize, eu4_harmony_core_world::MAX_PROVINCES + 1)? {
                    if idler.addr() != 0 && p.id(m)? as u32 == id.get() {
                        LOOK_AT_PROVINCE.call(m, [idler.addr(), p.addr()])?;
                    }
                }
            }
            Ok(ApplyOutcome::Rebuild)
        }),
        Action::Local(change) => button.local(move |_, _| {
            PAGES.with_borrow_mut(|pages| {
                if let Some(page) = pages.get_mut(&kind).filter(|s| s.visible && s.root == host.addr() && s.actor == Some(actor)) {
                    page.local.apply(change);
                }
            });
            Ok(ApplyOutcome::Rebuild)
        }),
    }
}

fn key(query: Query) -> DemandKey {
    DemandKey::new(DemandScope::Viewer, PureOperation::Development(query))
}

pub(in crate::drawing) fn open_institutions(m: &Memory, idler: usize) -> Result<()> {
    let kind = Page::Technology;
    let page = m.ptr(super::pages(m, idler)? + 8 * kind as usize)?;
    if page == 0 || m.ptr(page)? != m.at(kind.class()) {
        return Ok(());
    }
    let root = m.ptr(page + ROOT)?;
    let context = super::ordered_root().ok_or("missing technology viewer")?;
    PAGES.with_borrow_mut(|pages| {
        let state = pages.entry(kind).or_default();
        if state.root != root || !state.context.is_some_and(|c| c.same_context(&context)) {
            state.hide();
            DEMANDS.remove(&kind);
            *state = State { root, page, context: Some(context), actor: Some(context.viewer.seen_as()), ..Default::default() };
        }
        state.local.apply(Toggle::Open);
    });
    pass::invalidate_projection();
    staged::bump_gui_reuse_epoch();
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
    let mut state = PAGES.with_borrow_mut(|p| p.remove(&kind)).unwrap_or_default();
    let new_host = state.root != root || !state.context.is_some_and(|c| c.same_context(&lease.root()));
    if new_host {
        if state.root != 0 {
            state.hide();
            DEMANDS.remove(&kind);
        }
        state = State { root, context: Some(lease.root()), actor: Some(actor), ..Default::default() };
    }
    state.page = page;
    state.visible = true;
    let result = (|| {
        let widgets = WidgetPass::new(m, &current);
        state.rows.begin();
        let mut expenses = Vec::new();
        if kind == Page::Economy {
            // Pricing seeds the simulation. Only new controls or a new
            // viewer seed the thumb positions (including on a held day).
            let seed = new_host;
            let settings = lease.player().economy_sliders;
            expenses = project::maintenance(&widgets, &mut state, settings, seed)?;
            let sample = Sample { controls: sliders::read_control_slots(m, page)?, sliders: sliders::read_slider_values(m, page)? };
            if let Some(step) = pricing {
                if step != Pricing::Balance || state.sample != Some(sample) || state.balanced_root != Some(lease.root()) {
                    economy::price(m, page, step)?;
                    state.balanced_root = (step == Pricing::Balance).then_some(lease.root());
                }
            } else if !sliders::applying_writeback() {
                let mut balanced = false;
                for action in sample.projection(actor, state.sample) {
                    balanced |= matches!(action, EconomyPricingAction::BalanceUpdate { .. });
                    super::preview(super::Selection { last: Page::Economy as usize, open: true }, action)?;
                }
                if balanced {
                    state.balanced_root = Some(lease.root());
                }
            }
            state.sample = Some(sample);
            state.preview = (sample.controls.all_present() && sample.sliders != settings).then(|| sample.sliders.into());
        }
        let Some(ResolvedDemand::Development(snapshot)) = state.answer(kind, lease)? else {
            state.receivers.clear();
            tooltips::retire_host(HostWindowId::from_addr(root));
            widgets.refresh_scripted_host(root, actor, actor)?;
            if widgets.changed.get() {
                staged::bump_gui_reuse_epoch()
            }
            return Ok(());
        };
        let mut projection = project::Projection::new(&widgets, &mut state, actor);
        match (kind, snapshot.as_ref()) {
            (Page::Economy, Snapshot::Economy(b)) => projection.budget(b, &expenses)?,
            (Page::Technology, Snapshot::Technology(t)) => projection.research(t, lease)?,
            (Page::Ideas, Snapshot::Ideas(i)) => projection.ideas(i)?,
            _ => return Err("unexpected country page answer".into()),
        }
        projection.finish(kind, lease.sequence())?;
        widgets.check()?;
        if widgets.changed.get() {
            staged::bump_gui_reuse_epoch()
        }
        Ok(())
    })();
    if result.is_err() {
        state.receivers.clear();
        tooltips::retire_host(HostWindowId::from_addr(root));
    }
    if current() {
        PAGES.with_borrow_mut(|p| p.insert(kind, state));
    } else {
        state.hide();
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
                let Some(state) = pages.get(&Page::Economy).filter(|s| s.visible && s.page == page) else { return false };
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
        let state = pages.get(&Page::Economy).filter(|s| s.visible)?;
        Some((state.page, state.root, state.sample?))
    }) else {
        return false;
    };
    if economy::page0(m, idler) != Ok(page) || m.ptr(page + ROOT) != Ok(root) || !super::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)) {
        return true;
    }
    sliders::read_control_slots(m, page) != Ok(previous.controls) || sliders::read_slider_values(m, page) != Ok(previous.sliders)
}

pub(super) fn ready_to_reveal(index: usize, lease: &PublicationLease<'_>) -> bool {
    let page = match index {
        0 => Page::Economy,
        1 => Page::Technology,
        9 => Page::Ideas,
        _ => return false,
    };
    DEMANDS.ready_to_reveal(&page, lease)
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
    for kind in [Page::Economy, Page::Technology, Page::Ideas] {
        if !valid() {
            return false;
        }
        let page = m.ptr(first + 8 * kind as usize).unwrap_or(0);
        let root = if page != 0 && m.ptr(page) == Ok(m.at(kind.class())) { m.ptr(page + ROOT).unwrap_or(0) } else { 0 };
        if root == 0 || m.u8(root + GuiWindow::DEAD) != Ok(0) || !super::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)) {
            if kind == Page::Ideas && PAGES.with_borrow(|pages| pages.get(&kind).is_some_and(|s| s.picker_visible)) {
                let w = WidgetPass::new(m, valid);
                if let Err(error) = picker_visibility(&w, idler, root, false) {
                    if !valid() || lease.is_revoked() {
                        return false;
                    }
                    super::projection::log_domain_failure("development", Some(lease.root()), error);
                    success = false;
                } else {
                    staged::bump_gui_reuse_epoch();
                }
            }
            PAGES.with_borrow_mut(|pages| {
                if let Some(state) = pages.get_mut(&kind) {
                    state.picker_visible = false;
                    state.hide();
                    if state.root != root || m.u8(root + GuiWindow::DEAD) != Ok(0) || !state.context.is_some_and(|c| c.same_context(&lease.root())) {
                        DEMANDS.remove(&kind);
                        pages.remove(&kind);
                    }
                }
            });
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
        Point::keep(0x1015105usize, "ff 90 80 02 00 00", "Show technology on tab switch").uses(&[OPEN]),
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
