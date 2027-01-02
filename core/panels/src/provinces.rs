//! All native window references stay with the GUI. Equal orders retain
//! their registrations across frames. Changing selection retires the press.
mod actions;
mod controllers;
mod plots;
mod project;
mod state;
#[cfg(test)]
mod tests;
use super::{
    self as panels, actions::ApplyOutcome, page_demand::PageDemands, scripted, tooltips, widgets::WidgetPass, DisplayedObjectId, DomainCommand, HostWindowId,
    PublicationLease, PublicationRoot, ResolvedDemand,
};
use crate::publication::{DemandKey, DemandScope, HoverContent, ProvinceId, PureOperation, ScriptedHostScope, ScriptedProvince};
use crate::reconciler::{HostReconciler, Subpanel, TableSort};
pub use controllers::{close_all_on_gui, close_siege, close_trade, open_trade_node_on_gui, select_province_on_gui};
pub use controllers::{close_map_panels, close_province_panels};
pub use controllers::{OPEN_SIEGE, SHOW_SIEGE, SIEGE_VIEW};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::provinces::MinorityPicker;
use eu4_harmony_core_domain::provinces::{Action, Command, CountryRow, Detail, Field, Page, ProgressBar, Query, Snapshot, View};
use eu4_harmony_core_domain::ConfirmPrompt;
use eu4_harmony_core_native::{game_string, hooked_memory, memory::Memory, objects::GuiWindow, points::Point};
pub(super) use project::{CARET, DRAW_NAME, SET_EDITOR_TEXT, SET_REBEL_FLAG, SHOW_REBEL_FLAG};
use state::*;
use std::{cell::RefCell, collections::BTreeMap};

#[cfg(feature = "dev")]
pub(super) use controllers::inspection_roots;

pub(super) fn points() -> Vec<Point> {
    let mut all = controllers::points();
    all.extend(project::points());
    all
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Live {
    owner: usize,
    root: HostWindowId,
    query: Query,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Intent {
    RightOnly(RightClick),
    LeaveSiege(project::SiegeDestination),
    Local(Local),
    Construct(Command, Option<ConfirmPrompt>),
    Enact(Command, Option<ConfirmPrompt>),
    ReassignMerchant(Command),
    SendColonist(MinorityPicker, Command),
    Disabled,
    Order(Command, Option<ConfirmPrompt>),
    Boost(Box<[BoostPrompt; 2]>),
    Setup(Command, ConfirmPrompt, Box<eu4_harmony_core_domain::provinces::ClientSetup>),
    StateCores(Vec<Command>, Option<ConfirmPrompt>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct BoostPrompt {
    command: Command,
    prompt: ConfirmPrompt,
}
struct Host {
    live: Live,
    projected_live: Option<Live>,
    context: PublicationRoot,
    canvas: HostReconciler<Intent>,
    display: Display,
    right_clicks: BTreeMap<DisplayedObjectId, RightClick>,
}
#[derive(Default)]
struct Display {
    local: Settings,
    center_sprite: Option<eu4_harmony_core_domain::economy::GameText>,
    trade_chart: Option<project::TradeChart>,
    trade_income_cache: i32,
    garrison_cache: Option<i32>,
    plots: plots::PlotWindows,
    building_art: BTreeMap<DisplayedObjectId, Vec<u8>>,
    row_selector: Option<usize>,
    edicts_window: Option<EdictsWindow>,
    images: BTreeMap<DisplayedObjectId, eu4_harmony_core_domain::provinces::ModifierIcon>,
}
struct EdictsWindow {
    window: GuiWindow,
    list: eu4_harmony_core_native::objects::GuiListBox,
    parent_root: usize,
}
impl EdictsWindow {
    fn live(&self, m: &Memory) -> bool {
        use eu4_harmony_core_native::objects::gui::classes;
        m.ptr(self.window.addr()) == Ok(m.at(classes::WINDOW)) && self.window.dead(m) == Ok(false)
    }
}
impl Host {
    fn initial_settings(live: Live, context: PublicationRoot) -> Settings {
        if live.query.view == View::Province {
            if let Some((owner, incarnation, saved)) = PRESERVED_PROVINCE_LOCAL.get() {
                if owner == live.owner && incarnation == context.incarnation {
                    return saved;
                }
            }
        }
        let mut local = Settings::default();
        if live.query.view == View::Province && BUILDINGS_BUTTON_SYNCED_OWNER.get() == Some(live.owner) {
            local.buildings_button_synced = true;
        }
        local
    }
    fn new(m: &Memory, live: Live, context: PublicationRoot) -> Self {
        let mut canvas = HostReconciler::default();
        canvas.attach(m, live.root, context);
        Self {
            live,
            projected_live: None,
            context,
            canvas,
            right_clicks: BTreeMap::new(),
            display: Display { local: Self::initial_settings(live, context), ..Display::default() },
        }
    }
    fn freeze_bindings(&mut self) {
        self.right_clicks.clear();
        self.canvas.clear_bindings();
    }
    fn discard(&mut self) {
        self.projected_live = None;
        self.display.building_art.clear();
        self.right_clicks.clear();
        self.display.center_sprite = None;
        self.display.clear_trade_chart();
        self.canvas.discard();
    }
    fn retire_edicts_window(&mut self, m: &Memory) -> Result<()> {
        use eu4_harmony_core_native::objects::gui::window_gui;
        if let Some(edicts) = self.display.edicts_window.take() {
            let live = panels::on_gui_thread() && edicts.live(m);
            self.canvas.release_list(m, edicts.list, live);
            if live {
                let win = edicts.window.addr();
                let id = HostWindowId::from_addr(win);
                tooltips::retire_host(id);
                scripted::scripted_window_destroyed(id);
                let gui = win + GuiWindow::GUI;
                if let Ok(hide) = m.vslot(gui, window_gui::HIDE) {
                    let _ = m.call(hide, &[gui]);
                }
                if let Ok(kill) = m.vslot(win, GuiWindow::KILL) {
                    let _ = m.call(kill, &[win]);
                }
            }
        }
        Ok(())
    }
    fn retire_windows(&mut self, m: &Memory, idler: usize) -> Result<()> {
        self.retire_edicts_window(m)?;
        let live = self.live;
        let valid = || controllers::owns_province(m, idler, live);
        if valid() {
            self.display.plots.retire(&WidgetPass::new(m, &valid), live.root.addr())?;
            self.canvas.retire(m, true);
        }
        Ok(())
    }
}
pub(super) fn retire_edicts_on_gui(m: &Memory) {
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&View::Province) {
            let _ = host.retire_edicts_window(m);
        }
    });
}
pub(super) fn freeze_view_bindings(view: View) {
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(host) = hosts.get_mut(&view) {
            host.freeze_bindings();
        }
    });
}
pub(super) fn has_pending_transition(lease: Option<&PublicationLease<'_>>) -> bool {
    if controllers::has_opening() {
        return true;
    }
    let Some(lease) = lease else { return false };
    HOSTS.with_borrow(|hosts| hosts.keys().any(|view| DEMANDS.awaiting_publication(view, lease)))
}
pub fn building_choice(button: DisplayedObjectId) -> bool {
    HOSTS.with_borrow(|hosts| {
        hosts.get(&View::Province).is_some_and(|host| {
            host.display.local.building_list
                && host.display.building_art.contains_key(&button)
                && matches!(host.canvas.intent(button), Some(Intent::Construct(..) | Intent::Disabled))
        })
    })
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum RightClick {
    Diplomacy(panels::Tag),
    Downgrade { actor: panels::Tag, command: Box<Command>, prompt: ConfirmPrompt },
}
pub(super) struct RightPress {
    live: Live,
    context: PublicationRoot,
    target: RightClick,
    lifetime: panels::BindingLifetime,
}
pub(super) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    HOSTS.with_borrow(|hosts| {
        hosts.values().find_map(|host| {
            let target = host.right_clicks.get(&button)?.clone();
            let lifetime = panels::actions::published(button)?.lifetime();
            Some(RightPress { live: host.live, context: host.context, target, lifetime })
        })
    })
}
impl RightPress {
    pub(super) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(current) = right_press(button, true) else { return Ok(()) };
        let Some(root) = panels::ordered_root().filter(|root| root.same_context(&self.context)) else { return Ok(()) };
        if self.live == current.live
            && self.target == current.target
            && self.lifetime == current.lifetime
            && self.context.same_context(&current.context)
            && controllers::live(m, idler, self.live.query.view)? == Some(self.live)
        {
            match self.target {
                RightClick::Diplomacy(tag) => panels::open_diplomacy(m, idler, tag)?,
                RightClick::Downgrade { actor, command, prompt } => {
                    panels::map_prompts::confirm_domain(m, idler, root, actor, DomainCommand::Provinces(*command), prompt, None)?;
                }
            }
        }
        Ok(())
    }
}
static DEMANDS: PageDemands<View> = PageDemands::new();
thread_local! {
    static HOSTS: RefCell<BTreeMap<View, Host>> = const { RefCell::new(BTreeMap::new()) };
    static BUILDINGS_BUTTON_SYNCED_OWNER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static PRESERVED_PROVINCE_LOCAL: std::cell::Cell<Option<(usize, crate::publication::WorldIncarnation, Settings)>> = const { std::cell::Cell::new(None) };
}
pub(super) fn trade_cursor(m: &Memory, cursor: eu4_harmony_core_domain::input::GameCursor) {
    HOSTS.with(|hosts| {
        let Ok(mut hosts) = hosts.try_borrow_mut() else { return };
        let Some(host) = hosts.get_mut(&View::Province) else { return };
        if let Some(chart) = &mut host.display.trade_chart {
            chart.select(m, cursor);
        }
    });
}
pub(super) fn reset(known_idler: usize) {
    controllers::cancel_open();
    DEMANDS.reset();
    BUILDINGS_BUTTON_SYNCED_OWNER.set(None);
    PRESERVED_PROVINCE_LOCAL.set(None);
    for mut host in HOSTS.take().into_values() {
        host.discard();
        if crate::host().on_main() {
            if let Some(m) = eu4_harmony_core_native::memory() {
                let _ = host.retire_windows(m, known_idler);
            }
        }
    }
}
fn hover(view: View, owner: usize, out: usize, hit: usize) -> usize {
    let out = tooltips::empty(out);
    if !panels::on_gui_thread() || hit == 0 {
        return out;
    }
    let m = hooked_memory();
    let hit = DisplayedObjectId::from_addr(hit);
    if let Some(tip) = tooltips::lookup(hit) {
        let _ = game_string::append_checked(&m, out, &tip.main);
        let _ = game_string::append_checked(&m, out + game_string::OBJECT, &tip.delayed);
        let flags = out + game_string::OBJECT * 2;
        let _ = m.write(flags, &tip.flags);
        let [x, y] = tip.position.xy();
        let _ = m.write(flags + 4, &x.to_ne_bytes());
        let _ = m.write(flags + 8, &y.to_ne_bytes());
        return out;
    }
    let Some(root) = panels::ordered_root() else { return out };
    let mut candidates = HOSTS.with_borrow(|hosts| {
        hosts
            .values()
            .filter(|h| h.context.same_context(&root) && (h.live.owner == owner || (view == View::Province && h.live.query.view == View::Colony)))
            .filter_map(|h| {
                let (scope, windows) = h.canvas.scripted_windows()?;
                Some((h.live, scope, windows.to_vec()))
            })
            .collect::<Vec<_>>()
    });
    candidates.retain(|(live, _, _)| controllers::live(&m, panels::gui_idler_addr(), live.query.view) == Ok(Some(*live)));
    let mut fallback = None;
    for (_, scope, windows) in candidates {
        for window in windows {
            fallback.get_or_insert((window, scope));
            if scripted::scripted_control_at(&m, window, hit).ok().flatten().is_some() {
                let _ = crate::host().host_window_hover(&m, window, out, hit, scope);
                return out;
            }
        }
    }
    if let Some((window, scope)) = fallback {
        let _ = crate::host().host_window_hover(&m, window, out, hit, scope);
    }
    out
}

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let mut first_error = None;
    for view in [View::Province, View::Colony, View::Siege, View::Trade] {
        if !valid() {
            return Err("province projection revoked".into());
        }
        let live = controllers::live(m, idler, view)?;
        let mut old = HOSTS.with_borrow_mut(|hosts| hosts.remove(&view));
        let mut preserved_local = None;
        if old.as_ref().is_some_and(|h| Some(h.live) != live || !h.context.same_context(&lease.root())) {
            let mut stale = old.take().unwrap();
            let in_place_switch = matches!(view, View::Province | View::Colony | View::Trade | View::Siege)
                && live.is_some_and(|next| next.root == stale.live.root)
                && stale.context.same_context(&lease.root())
                && stale.projected_live.is_some();
            if in_place_switch {
                let next_live = live.unwrap();
                stale.retire_edicts_window(m)?;
                stale.live = next_live;
                stale.display.local =
                    if view == View::Province { stale.display.local.preserved_across_selection() } else { Host::initial_settings(next_live, lease.root()) };
                if view == View::Province {
                    PRESERVED_PROVINCE_LOCAL.set(Some((next_live.owner, lease.root().incarnation, stale.display.local)));
                }
                stale.freeze_bindings();
                old = Some(stale);
            } else {
                if view == View::Province {
                    let saved = stale.display.local.preserved_across_close();
                    PRESERVED_PROVINCE_LOCAL.set(Some((stale.live.owner, stale.context.incarnation, saved)));
                    if live.is_some() && stale.context.same_context(&lease.root()) {
                        preserved_local = Some(saved);
                    }
                }
                DEMANDS.remove(&view);
                stale.discard();
                if live == Some(stale.live) && stale.context.incarnation == lease.root().incarnation {
                    stale.retire_edicts_window(m)?;
                    stale.canvas.attach(m, stale.live.root, lease.root());
                    stale.context = lease.root();
                    stale.display.local = Host::initial_settings(stale.live, lease.root());
                    stale.display.garrison_cache = None;
                    stale.display.trade_income_cache = 0;
                    old = Some(stale);
                } else if view == View::Province {
                    stale.retire_windows(m, idler)?;
                } else if live.is_some_and(|v| v.root == stale.live.root) {
                    stale.canvas.retire(m, true);
                }
            }
        }
        let Some(live) = live else {
            if view == View::Province {
                panels::dialogs::rename::flush_places(m)?;
            }
            DEMANDS.remove(&view);
            continue;
        };
        let mut host = old.unwrap_or_else(|| {
            let mut fresh = Host::new(m, live, lease.root());
            if let Some(local) = preserved_local {
                fresh.display.local = local;
            }
            fresh
        });
        host.canvas.attach(m, live.root, lease.root());
        let live_cell = std::cell::Cell::new(live);
        let current = || valid() && !lease.is_revoked() && controllers::live(m, idler, view) == Ok(Some(live_cell.get()));
        let result = (|| {
            let mut query = live_cell.get().query;
            query.detail = host.display.local.detail();
            query.history = host.display.local.history;
            query.minorities = host.display.local.minorities;
            let key = DemandKey::new(DemandScope::Viewer, PureOperation::Provinces(query));
            DEMANDS.request(view, lease.root(), key).map_err(|e| format!("province demand: {e:?}"))?;
            let pass = WidgetPass::new(m, &current);
            pass.check()?;
            if let Some(ResolvedDemand::Provinces(snapshot)) = DEMANDS.read(&view, lease) {
                match snapshot.as_ref() {
                    Snapshot::Page(page) if page.query == query && page.actor == lease.root().viewer.seen_as() => {
                        if view == View::Siege && host.canvas.scripted_windows().is_none() {
                            // Showing the root can synchronously dispatch native signals.
                            project::pending_siege(&pass, idler, &mut host)?;
                        }
                        if view == View::Trade && controllers::route_trade(m, live_cell.get(), page.trade_company_node, valid)? {
                            let local = host.display.local;
                            host.discard();
                            let _ = host.retire_windows(m, idler);
                            let Some(switched) = controllers::live(m, idler, view)? else {
                                return Ok(());
                            };
                            live_cell.set(switched);
                            host = Host::new(m, switched, lease.root());
                            host.display.local = local;
                        }
                        if host.projected_live != Some(live_cell.get()) {
                            host.display.center_sprite = None;
                            host.display.garrison_cache = None;
                            host.display.trade_income_cache = 0;
                            host.display.row_selector = None;
                        }
                        if view != View::Province {
                            controllers::reveal(&pass, live_cell.get())?;
                        }
                        project::run(&pass, idler, lease, &mut host, page)?;
                        host.projected_live = Some(live_cell.get());
                        if view == View::Province {
                            controllers::reveal(&pass, live_cell.get())?;
                        }
                        return pass.check();
                    }
                    Snapshot::Redirect(destination) if matches!(view, View::Province | View::Colony) => {
                        host.discard();
                        host.retire_windows(m, idler)?;
                        return controllers::redirect(&pass, live_cell.get(), *destination);
                    }
                    Snapshot::Empty => {
                        host.discard();
                        host.retire_windows(m, idler)?;
                        controllers::dismiss(&WidgetPass::new(m, valid), idler, live_cell.get())?;
                        return Ok(());
                    }
                    _ => {}
                }
            }
            panels::note_world_dirty(lease.root().revision.next());
            if matches!(view, View::Province | View::Colony | View::Trade | View::Siege) && host.projected_live.is_some() {
                host.freeze_bindings();
            } else {
                host.discard();
                if view == View::Siege {
                    project::pending_siege(&pass, idler, &mut host)?;
                } else if view == View::Colony {
                    project::pending_colony(&pass, idler, &mut host)?;
                }
            }
            Ok(())
        })();
        if !valid() || lease.is_revoked() {
            // The native containers still own their rows. Recheck the live
            // selection on the next pass before using or retiring them.
            HOSTS.with_borrow_mut(|hosts| hosts.insert(view, host));
            return Err("province projection revoked".into());
        }
        if result.is_ok() && current() {
            HOSTS.with_borrow_mut(|hosts| hosts.insert(view, host));
        } else {
            host.discard();
            let _ = host.retire_windows(m, idler);
            DEMANDS.remove(&view);
            if let Err(error) = result {
                if !valid() || lease.is_revoked() {
                    return Err(error);
                }
                if view == View::Siege && current() {
                    // A failed projection must not reactivate native listeners.
                    project::pending_siege(&WidgetPass::new(m, &current), idler, &mut host)?;
                    HOSTS.with_borrow_mut(|hosts| hosts.insert(view, host));
                }
                first_error.get_or_insert(error);
            }
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }
    Ok(())
}
pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if controllers::bypass() || !panels::on_gui_thread() || idler == 0 || !valid() {
        return valid();
    }
    let result = update(m, idler, lease, valid);
    if !valid() || lease.is_revoked() {
        HOSTS.with_borrow_mut(|hosts| {
            for host in hosts.values_mut() {
                host.discard();
            }
        });
        return false;
    }
    if let Err(e) = result {
        panels::projection::log_domain_failure("provinces", Some(lease.root()), e);
        return false;
    }
    valid()
}
