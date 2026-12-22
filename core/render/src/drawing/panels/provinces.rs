//! All native window references stay with the GUI. Equal orders retain
//! their registrations across frames. Changing selection retires the press.
mod controllers;
mod project;
use super::{
    self as panels,
    actions::ApplyOutcome,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    page_demand::PageDemands,
    scripted, tooltips,
    widgets::WidgetPass,
    DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot, PublishedReceiver, ResolvedDemand,
};
use crate::drawing::publication::{DemandKey, DemandScope, HoverContent, ProvinceId, PureOperation, ScriptedHostScope, ScriptedProvince};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{game_string, hooked_memory, memory::Memory, objects::GuiWindow, points::Point};
use eu4_harmony_core_world::domain::provinces::{Action, Command, CountryRow, Detail, Field, Page, ProgressBar, Query, Snapshot, View};
use std::{cell::RefCell, collections::BTreeMap};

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Column {
    Name,
    Merchant,
    Indicator,
    IncomeModifier,
    PowerModifier,
    Income,
    Ships,
    Province,
    #[default]
    Power,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Local {
    State(bool),
    ToggleState,
    SelectProvince(ProvinceId),
    Buildings,
    BuildingList,
    Institutions,
    Goods,
    Cultures,
    Charter,
    Price(i32),
    Edicts,
    Confirm(Action),
    Transfer,
    Sort(Column),
    Close,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Settings {
    state: bool,
    buildings: bool,
    building_list: bool,
    institutions: bool,
    goods: bool,
    cultures: bool,
    edicts: bool,
    confirm: Option<Action>,
    transfer: bool,
    charter: Option<i32>,
    column: Column,
    ascending: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            state: false,
            buildings: true,
            building_list: false,
            institutions: false,
            goods: false,
            cultures: false,
            edicts: false,
            confirm: None,
            transfer: false,
            charter: None,
            column: Column::default(),
            ascending: false,
        }
    }
}
impl Settings {
    fn preserved_across_selection(self) -> Self {
        Self { state: self.state, buildings: self.buildings, building_list: self.building_list, institutions: self.institutions, ..Self::default() }
    }
    fn apply(&mut self, action: Local) {
        self.confirm = None;
        match action {
            Local::State(on) => {
                self.charter = None;
                self.state = on;
                self.edicts = false
            }
            Local::ToggleState => {
                self.charter = None;
                self.state = !self.state;
                self.edicts = false
            }
            Local::SelectProvince(_) => {
                self.charter = None;
                self.state = false;
                self.edicts = false
            }
            Local::Edicts => self.edicts = !self.edicts,
            Local::Confirm(action) => self.confirm = Some(action),
            Local::BuildingList => self.building_list = !self.building_list,
            Local::Buildings => {
                self.buildings = !self.buildings;
                self.institutions = false
            }
            Local::Institutions => {
                self.institutions = !self.institutions;
                self.buildings = false
            }
            Local::Goods => self.goods = !self.goods,
            Local::Charter => {
                self.cultures = false;
                self.transfer = false;
                self.charter = self.charter.is_none().then_some(0);
            }
            Local::Price(change) => {
                if let Some(amount) = &mut self.charter {
                    *amount = amount.saturating_add(change).clamp(0, i32::MAX / 1000);
                }
            }
            Local::Transfer => {
                self.charter = None;
                self.cultures = false;
                self.transfer = !self.transfer;
            }
            Local::Cultures => {
                self.charter = None;
                self.transfer = false;
                self.cultures = !self.cultures;
            }
            Local::Sort(column) => {
                self.ascending = if self.column == column { !self.ascending } else { column == Column::Name };
                self.column = column
            }
            Local::Close => *self = Self::default(),
        }
    }
    fn detail(self) -> Detail {
        if self.state {
            if self.edicts {
                Detail::Edicts
            } else {
                Detail::State
            }
        } else if self.buildings {
            Detail::Buildings
        } else if self.institutions {
            Detail::Institutions
        } else {
            Detail::Main
        }
    }
    fn sorted(self, rows: &[CountryRow]) -> Vec<&CountryRow> {
        let mut sorted = rows.iter().collect::<Vec<_>>();
        sorted.sort_by(|a, b| {
            let cmp = match self.column {
                Column::Name => a.name.as_bytes().cmp(b.name.as_bytes()),
                Column::Merchant => (a.merchant, a.indicator).cmp(&(b.merchant, b.indicator)),
                Column::Indicator => a.indicator.cmp(&b.indicator),
                Column::IncomeModifier => a.income_modifier.cmp(&b.income_modifier),
                Column::PowerModifier => a.power_modifier.cmp(&b.power_modifier),
                Column::Income => a.income.cmp(&b.income),
                Column::Ships => a.ships.cmp(&b.ships),
                Column::Province => a.province.cmp(&b.province),
                Column::Power => a.power.cmp(&b.power),
            };
            (if self.ascending { cmp } else { cmp.reverse() }).then_with(|| a.tag.0.cmp(&b.tag.0))
        });
        sorted
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Intent {
    Local(Local),
    Order(Command),
    StateCores(Vec<Command>),
}
struct Binding {
    intent: Intent,
    _order: Option<PublishedReceiver>,
    _local: Option<PublishedLocalAction>,
}
struct OverlapRow {
    template: Vec<u8>,
    row: panels::lists::NewRow,
}
struct Host {
    live: Live,
    context: PublicationRoot,
    local: Settings,
    bindings: BTreeMap<DisplayedObjectId, Binding>,
    lists: BTreeMap<usize, ManagedList<u64>>,
    scripted: Vec<HostWindowId>,
    scope: Option<ScriptedHostScope>,
    overlaps: BTreeMap<usize, Vec<OverlapRow>>,
    projects: Vec<usize>,
    state_rows: Vec<usize>,
    state_templates: Vec<&'static [u8]>,
    state_lists: BTreeMap<usize, ManagedList<u64>>,
    images: BTreeMap<DisplayedObjectId, eu4_harmony_core_world::economy::GameText>,
}
impl Host {
    fn new(live: Live, context: PublicationRoot) -> Self {
        Self {
            live,
            context,
            local: Settings::default(),
            bindings: BTreeMap::new(),
            lists: BTreeMap::new(),
            scripted: vec![],
            scope: None,
            overlaps: BTreeMap::new(),
            projects: vec![],
            state_rows: vec![],
            state_templates: vec![],
            state_lists: BTreeMap::new(),
            images: BTreeMap::new(),
        }
    }
    fn retire(&mut self) {
        self.bindings.clear();
        tooltips::retire_host(self.live.root);
        for id in self.scripted.drain(..) {
            scripted::scripted_window_destroyed(id)
        }
        self.scope = None;
    }
    fn bind(&mut self, actor: panels::Tag, mut wanted: BTreeMap<DisplayedObjectId, Intent>) -> Result<()> {
        self.bindings.retain(|button, b| {
            if wanted.get(button) == Some(&b.intent) && panels::actions::published(*button).is_some() {
                wanted.remove(button);
                true
            } else {
                false
            }
        });
        let live = self.live;
        for (button, intent) in wanted {
            let mut b = Binding { intent: intent.clone(), _order: None, _local: None };
            match intent {
                Intent::StateCores(commands) => {
                    let context = self.context;
                    b._local = Some(
                        local_actions::register(live.root, button, move |m, idler| {
                            use crate::drawing::publication::{InputPayload, OrderedCommand, OrderedInput};
                            if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                                return Ok(ApplyOutcome::Handled);
                            }
                            let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) else { return Ok(ApplyOutcome::Handled) };
                            let Some(bound) = panels::actions::published(button) else { return Ok(ApplyOutcome::Handled) };
                            let binding = bound.lifetime();
                            let batch = commands
                                .iter()
                                .map(|order| {
                                    let command = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Provinces(order.clone()) };
                                    OrderedInput::new(
                                        panels::next_input_serial(),
                                        root.session,
                                        root.incarnation,
                                        root.viewer_serial,
                                        InputPayload::Command { binding, command },
                                    )
                                })
                                .collect();
                            panels::GuiInputs::batch(root, batch).map_err(|e| format!("state core admission: {e:?}"))?;
                            Ok(ApplyOutcome::Handled)
                        })
                        .ok_or("state core action capacity")?,
                    );
                }
                Intent::Order(command) => {
                    b._order = Some(
                        PublishedReceiver::publish(live.root, button, Some(actor), DomainCommand::Provinces(command)).ok_or("province receiver capacity")?,
                    )
                }
                Intent::Local(change) => {
                    let context = self.context;
                    b._local = Some(
                        local_actions::register(live.root, button, move |m, idler| {
                            if controllers::bypass() || controllers::live(m, idler.addr(), live.query.view)? != Some(live) {
                                return Ok(ApplyOutcome::Handled);
                            }
                            let changed = HOSTS.with_borrow_mut(|hosts| {
                                let Some(host) = hosts.get_mut(&live.query.view).filter(|h| h.live == live) else { return false };
                                host.local.apply(change);
                                true
                            });
                            if !changed {
                                return Ok(ApplyOutcome::Handled);
                            }
                            match change {
                                Local::Close => {
                                    if live.query.view == View::Province {
                                        panels::dialogs::rename::flush_places(m)?;
                                    }
                                    controllers::close(&WidgetPass::new(m, &panels::uses_ordered_inputs), live)?;
                                }
                                Local::SelectProvince(id) => {
                                    if let Some(root) = panels::ordered_root().filter(|r| r.same_context(&context)) {
                                        crate::drawing::interaction::select_map_province(root, id);
                                    }
                                    let _ = crate::drawing::meshes::picking::center(m, idler.addr(), id);
                                    let reference = panels::with_interface_session(
                                        |p| p.root().same_context(&context).then(|| p.provinces().reference(id)).flatten(),
                                        || None,
                                    )
                                    .flatten();
                                    if let Some(reference) = reference {
                                        controllers::select_province(m, live.owner, reference, true)?;
                                    }
                                }
                                _ => {}
                            }
                            panels::pass::invalidate_projection();
                            panels::staged::bump_gui_reuse_epoch();
                            Ok(ApplyOutcome::Rebuild)
                        })
                        .ok_or("province local action capacity")?,
                    )
                }
            }
            self.bindings.insert(button, b);
        }
        Ok(())
    }
}
static DEMANDS: PageDemands<View> = PageDemands::new();
thread_local! {static HOSTS:RefCell<BTreeMap<View,Host>>=const{RefCell::new(BTreeMap::new())};}
pub(super) fn reset() {
    controllers::cancel_open();
    Query::select_siege(0);
    DEMANDS.reset();
    for mut host in HOSTS.take().into_values() {
        host.retire()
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
            .filter_map(|h| Some((h.live, h.scope?, h.scripted.clone())))
            .collect::<Vec<_>>()
    });
    candidates.retain(|(live, _, _)| controllers::live(&m, panels::gui_idler_addr(), live.query.view) == Ok(Some(*live)));
    let mut fallback = None;
    for (_, scope, windows) in candidates {
        for window in windows {
            fallback.get_or_insert((window, scope));
            if scripted::scripted_control_at(&m, window, hit).ok().flatten().is_some() {
                let _ = crate::drawing::tooltip::host_window_hover(&m, window, out, hit, scope);
                return out;
            }
        }
    }
    if let Some((window, scope)) = fallback {
        let _ = crate::drawing::tooltip::host_window_hover(&m, window, out, hit, scope);
    }
    out
}

fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    for view in [View::Province, View::Colony, View::Siege, View::Trade] {
        if !valid() {
            return Err("province projection revoked".into());
        }
        let live = controllers::live(m, idler, view)?;
        let mut old = HOSTS.with_borrow_mut(|hosts| hosts.remove(&view));
        let mut preserved_local = None;
        if old.as_ref().is_some_and(|h| Some(h.live) != live || !h.context.same_context(&lease.root())) {
            let mut stale = old.take().unwrap();
            if view == View::Province && live.is_some() && stale.context.same_context(&lease.root()) {
                preserved_local = Some(stale.local.preserved_across_selection());
            }
            DEMANDS.remove(&view);
            stale.retire();
            if live.is_some_and(|v| v.root == stale.live.root) {
                for list in stale.lists.values_mut() {
                    list.retire(m)?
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
            let mut fresh = Host::new(live, lease.root());
            if let Some(local) = preserved_local {
                fresh.local = local;
            }
            fresh
        });
        let current = || valid() && controllers::live(m, idler, view) == Ok(Some(live));
        let result = (|| {
            let mut query = live.query;
            query.detail = host.local.detail();
            query.charter = host.local.charter;
            let key = DemandKey::new(DemandScope::Viewer, PureOperation::Provinces(query));
            DEMANDS.request(view, lease.root(), key).map_err(|e| format!("province demand: {e:?}"))?;
            let pass = WidgetPass::new(m, &current);
            pass.check()?;
            if let Some(ResolvedDemand::Provinces(snapshot)) = DEMANDS.read(&view, lease) {
                match snapshot.as_ref() {
                    Snapshot::Page(page) if page.query == query && page.actor == lease.root().viewer.seen_as() => {
                        if view == View::Trade && controllers::route_trade(m, live, page.trade_company_node, valid)? {
                            host.retire();
                            return Ok(());
                        }
                        if view != View::Province {
                            controllers::reveal(&pass, live)?;
                        }
                        project::run(&pass, idler, lease, &mut host, page)?;
                        if view == View::Province {
                            controllers::reveal(&pass, live)?;
                        }
                        return pass.check();
                    }
                    Snapshot::Redirect(destination) if matches!(view, View::Province | View::Colony) => {
                        host.retire();
                        return controllers::redirect(&pass, live, *destination);
                    }
                    Snapshot::Empty => {
                        if view == View::Province {
                            panels::dialogs::rename::flush_places(m)?;
                        }
                        if matches!(view, View::Province | View::Colony) {
                            controllers::cancel_open();
                        }
                        host.retire();
                        controllers::close(&WidgetPass::new(m, valid), live)?;
                        return Ok(());
                    }
                    _ => {}
                }
            }
            host.retire();
            Ok(())
        })();
        if result.is_ok() && current() {
            HOSTS.with_borrow_mut(|hosts| hosts.insert(view, host));
        } else {
            host.retire();
            DEMANDS.remove(&view);
        }
        result?;
    }
    Ok(())
}
pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if controllers::bypass() || !panels::on_gui_thread() || idler == 0 || !valid() {
        return valid();
    }
    if let Err(e) = update(m, idler, lease, valid) {
        log_once!("drawing: province projection failed: {e}");
        return false;
    }
    valid()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::economy::GameText;
    #[test]
    fn tabs_preserve_the_province_subwindow_until_close() {
        let mut ui = Settings::default();
        assert_eq!(ui.detail(), Detail::Buildings);
        ui.apply(Local::Buildings);
        assert_eq!(ui.detail(), Detail::Main);
        ui.apply(Local::Buildings);
        assert_eq!(ui.detail(), Detail::Buildings);
        ui.apply(Local::Confirm(Action::Destroy(4)));
        ui.apply(Local::ToggleState);
        assert_eq!(ui.confirm, None);
        assert_eq!(ui.detail(), Detail::State);
        ui.apply(Local::Edicts);
        assert_eq!(ui.detail(), Detail::Edicts);
        ui.apply(Local::ToggleState);
        assert_eq!(ui.detail(), Detail::Buildings);
        ui.apply(Local::Institutions);
        assert_eq!(ui.detail(), Detail::Institutions);
        assert!(!ui.buildings);
        ui.apply(Local::Close);
        assert_eq!(ui, Settings::default());
    }
    #[test]
    fn charter_prices_are_local_and_cannot_wrap() {
        let mut ui = Settings::default();
        ui.apply(Local::Price(1));
        assert_eq!(ui.charter, None);
        ui.apply(Local::Charter);
        ui.apply(Local::Price(100));
        ui.apply(Local::Price(-10));
        assert_eq!(ui.charter, Some(90));
        ui.apply(Local::Price(i32::MAX));
        assert_eq!(ui.charter, Some(i32::MAX / 1000));
        ui.apply(Local::Price(i32::MIN));
        assert_eq!(ui.charter, Some(0));
        ui.apply(Local::Transfer);
        assert_eq!(ui.charter, None);
    }
    #[test]
    fn culture_and_occupation_choosers_are_exclusive() {
        let mut ui = Settings::default();
        ui.apply(Local::Cultures);
        ui.apply(Local::Confirm(Action::Convert(13)));
        ui.apply(Local::Transfer);
        assert!(ui.transfer && !ui.cultures);
        assert_eq!(ui.confirm, None);
        ui.apply(Local::Cultures);
        assert!(!ui.transfer && ui.cultures);
    }
    #[test]
    fn trade_projection_sorts_only_the_borrowed_rows() {
        let row = |id, name: &[u8], power| CountryRow {
            color: None,
            tag: panels::Tag(id),
            name: GameText::from_bytes(name).unwrap(),
            power,
            income: 0,
            ships: 0,
            province: 0,
            indicator: 1,
            income_modifier: 0,
            power_modifier: 0,
            merchant: false,
        };
        let rows = [row(3, b"America", 4), row(1, b"Castile", 4), row(2, b"Byzantium", 1)];
        let mut ui = Settings::default();
        let ids = |ui: Settings| ui.sorted(&rows).into_iter().map(|r| r.tag.0).collect::<Vec<_>>();
        assert_eq!(ids(ui), [1, 3, 2]);
        ui.apply(Local::Sort(Column::Power));
        assert_eq!(ids(ui), [2, 1, 3]);
        ui.apply(Local::Sort(Column::Name));
        assert_eq!(ids(ui), [3, 2, 1]);
        assert_eq!(rows[0].tag.0, 3);
    }
}
