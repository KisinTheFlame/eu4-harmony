//! The drawing thread owns event delivery, selection, flags and window construction.
use super::{
    actions,
    panels::{self, pass::idler, sliders},
    publication::*,
    tooltip,
};
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_domain::{
    alerts::TradeNodeId,
    builders::Table,
    dialogs::{outgoing::Action, OfferId, Rule},
    input::{DisplayedObjectId, GameCursor, HostWindowId, IdlerId},
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::DiplomaticAction;
use eu4_harmony_core_panels::{
    actions::{ButtonPress, Receivers, TimeControl},
    host::{AlertBanners, Dialogs, Extensions, MapInteraction, PanelActions, PanelBus, Presentation},
    HostedDialog, PanelHost, ShieldHighlight, UnitSelection,
};
use eu4_harmony_core_world::domain::{
    builders::IdentifyTable,
    dialogs::{offers::OfferIdExt, outgoing::ActionExt},
};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

thread_local! {
    static PENDING_MOVEMENT: RefCell<Vec<(PublicationRoot, WritebackKind)>> = const { RefCell::new(Vec::new()) };
    static PENDING_GUI: RefCell<Vec<(PublicationRoot, WritebackKind)>> = const { RefCell::new(Vec::new()) };
}
fn drain(m: &Memory, current: &dyn Fn() -> bool) {
    let bus = world_executor();
    let present = |root: PublicationRoot, kind: &WritebackKind| {
        if !current() || !bus.active_context().is_some_and(|ctx| ctx.root().same_context(&root)) {
            return;
        }
        if idler() == 0 {
            // A pass can drain receipts before the first in-game idler is known.
            PENDING_MOVEMENT.with_borrow_mut(|pending| {
                pending.retain(|(old, _)| old.same_context(&root));
                if pending.len() < MAX_OUTPUT_EVENTS {
                    pending.push((root, kind.clone()));
                } else {
                    eu4_harmony_core_base::log_once!("drawing: movement writeback queue full");
                }
            });
        } else if let Err(error) = panels::map_prompts::present(m, idler(), root, kind) {
            eu4_harmony_core_base::log_once!("drawing: failed to show movement prompt: {error}");
        }
    };
    if idler() != 0 {
        for (root, kind) in PENDING_MOVEMENT.take() {
            present(root, &kind);
        }
        if !current() {
            return;
        }
    }
    let batch = bus.take_events();
    for event in batch.events() {
        if !current() {
            break;
        }
        match event {
            PublicationEvent::Receipt(r) => match r.transition {
                ReceiptTransition::Posted => actions::posted(m, r.ticket),
                ReceiptTransition::Settled { outcome, applied_revision, settled_speed, .. } => {
                    actions::time::settled(r.ticket, outcome, applied_revision, settled_speed);
                    actions::settled(r.ticket);
                    tooltip::hover_settled(r.ticket);
                }
            },
            PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::ConsoleOutput { succeeded, text, piped }, root: Some(root) }) => {
                if bus.active_context().is_some_and(|c| c.session == root.session && c.root().incarnation == root.incarnation) {
                    if let Err(error) = super::console::print(m, *succeeded, text, piped.as_ref()) {
                        eu4_harmony_core_base::log_once!("game console: {error}");
                    }
                    panels::request_rebuild();
                    super::staged::bump_gui_reuse_epoch();
                }
            }
            PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::EconomySliders(wb), root }) => {
                if root.is_some_and(|r| r.viewer.seen_as() == wb.actor() && bus.active_context().is_some_and(|ctx| ctx.root().same_context(&r))) && idler() != 0
                {
                    let _ = sliders::writeback(m, idler(), *wb);
                }
            }
            PublicationEvent::Writeback(SimulationWriteback {
                kind:
                    kind @ (WritebackKind::SelectionChanged { .. }
                    | WritebackKind::MessageAction { .. }
                    | WritebackKind::HeirNameSample { .. }
                    | WritebackKind::MessageSettingsSaved),
                root: Some(root),
            }) => {
                // The pass pins its publication after draining. Province
                // controllers need that same lease and the live idler.
                if bus.active_context().is_some_and(|ctx| ctx.root().same_context(root)) {
                    PENDING_GUI.with_borrow_mut(|pending| {
                        pending.retain(|(old, _)| old.same_context(root));
                        if pending.len() < MAX_OUTPUT_EVENTS {
                            pending.push((*root, kind.clone()));
                        } else {
                            eu4_harmony_core_base::log_once!("drawing: pending GUI queue full");
                        }
                    });
                }
            }
            PublicationEvent::Writeback(SimulationWriteback {
                kind: kind @ (WritebackKind::HideMissionStatusPanel(_) | WritebackKind::MissionCancelPrompt(_) | WritebackKind::AutoTransportPrompt { .. }),
                root: Some(root),
            }) => present(*root, kind),
            PublicationEvent::HoverResolved(ev) => tooltip::receive_resolved_hover((**ev).clone()),
            _ => {}
        }
    }
    batch.acknowledge();
    if current() {
        actions::maintain_windows(m);
    }
}

fn prepare_windows(m: &Memory, projected_idler: usize, lease: &PublicationLease<'_>, frame: bool, current: &dyn Fn() -> bool) -> bool {
    let root = lease.root();
    if let Some(flags) = lease.publication().flags.as_ref() {
        super::flags::install_published(projected_idler, flags);
    }
    // The lease and flags must precede window construction, and
    // construction must precede both projection and GUI reuse.
    if frame {
        super::gui_queue::drain(m, projected_idler);
    }
    if !current() || lease.is_revoked() {
        return false;
    }
    for (source, kind) in PENDING_GUI.take() {
        if source.same_context(&root) {
            let result = match kind {
                WritebackKind::SelectionChanged { target } => super::interaction::apply_selection(m, projected_idler, lease.publication(), target),
                WritebackKind::HeirNameSample { window, name } => super::gui_queue::edits::apply_sample(m, window, root, &name),
                WritebackKind::MessageSettingsSaved => super::gui_queue::settings::refresh(m, projected_idler),
                WritebackKind::MessageAction { close_window, effects } => {
                    super::gui_queue::effects::replay(m, projected_idler, lease.publication(), close_window, &effects)
                }
                _ => unreachable!(),
            };
            if let Err(error) = result {
                eu4_harmony_core_base::log_once!("drawing: could not apply GUI writeback: {error}");
            }
            if !current() || lease.is_revoked() {
                return false;
            }
        }
    }
    true
}
struct RenderPanelHost {
    receivers: Receivers,
}

#[called_by_game]
extern "C" fn install() {
    static HOST: RenderPanelHost = RenderPanelHost { receivers: Receivers::new() };
    eu4_harmony_core_panels::install_host(&HOST);
}

// Hooks and standalone render tests can enter a pass before app bootstrap.
#[used]
#[unsafe(link_section = ".CRT$XCU")]
static INSTALL: extern "C" fn() = install;

fn typed<'a>(lease: &'a PanelLease<'_>) -> &'a PublicationLease<'static> {
    lease.as_any().downcast_ref().expect("lease acquired by the drawing host")
}

impl PanelBus for RenderPanelHost {
    fn acquire(&'static self) -> Option<Rc<PanelLease<'static>>> {
        world_executor().acquire().map(|lease| Rc::new(lease) as Rc<PanelLease<'static>>)
    }
    fn active_context(&self) -> Option<WorldContext> {
        world_executor().active_context()
    }
    fn next_binding_lifetime(&self) -> BindingLifetime {
        world_executor().next_binding_lifetime()
    }
    fn next_input_serial(&self) -> InputSerial {
        world_executor().next_input_serial()
    }
    fn note_world_dirty(&self, revision: Revision) {
        world_executor().note_world_dirty(revision)
    }
    fn register_demand(&self, context: PublicationRoot, key: DemandKey, binding: BindingLifetime, intent: IntentSerial) -> Result<DemandHandle, DemandError> {
        world_executor().register_demand(context, key, binding, intent)
    }
    fn invalidate_binding(&self, binding: BindingLifetime) {
        world_executor().invalidate_binding(binding)
    }
    fn capture_press(&self, binding: BindingLifetime) -> Option<PressStamp> {
        world_executor().capture_press(binding)
    }
    fn validate_press(&self, stamp: PressStamp, binding: BindingLifetime) -> bool {
        world_executor().validate_press(stamp, binding)
    }
    fn ticket_status(&self, ticket: Ticket) -> Option<TicketStatus> {
        world_executor().ticket_status(ticket)
    }
    fn reserve_admission_orders(&self, count: usize) -> Option<u64> {
        world_executor().reserve_admission_orders(count)
    }
    fn set_pending_gui_head_order(&self, order: Option<u64>) {
        world_executor().set_pending_gui_head_order(order)
    }
    fn submit(&self, input: OrderedInput) -> Result<Ticket, SubmitRefusal> {
        world_executor().submit(input)
    }
    fn submit_batch(&self, inputs: Vec<OrderedInput>) -> Result<Vec<Ticket>, SubmitRefusal> {
        world_executor().submit_batch(inputs)
    }
    fn submit_batch_with_first_order(&self, inputs: Vec<OrderedInput>, first: Option<u64>) -> Result<Vec<Ticket>, SubmitRefusal> {
        world_executor().submit_batch_with_first_order(inputs, first)
    }
}

impl PanelHost for RenderPanelHost {
    fn drawing_on(&self) -> bool {
        super::drawing_on()
    }
    fn game_path(&self) -> bool {
        eu4_harmony_core_native::speed_up::game_path(&super::SPEED_UP)
    }
    fn simulation_offload_disabled(&self) -> bool {
        super::simulation_offload_disabled()
    }
    fn on_main(&self) -> bool {
        super::on_main()
    }
    fn on_sim(&self) -> bool {
        super::on_sim()
    }
    fn on_sim_work(&self) -> bool {
        super::on_sim_work()
    }
    fn has_normal_lease(&self) -> bool {
        world_executor().active_normal_lease_id().is_some()
    }
    fn live_single_player_idler(&self) -> Option<usize> {
        super::live_single_player_idler()
    }
    fn drain(&self, m: &Memory, current: &dyn Fn() -> bool) {
        drain(m, current)
    }
    fn prepare_windows(&self, m: &Memory, idler: usize, lease: &PanelLease<'_>, frame: bool, current: &dyn Fn() -> bool) -> bool {
        prepare_windows(m, idler, typed(lease), frame, current)
    }
    fn bump_gui_reuse_epoch(&self) {
        super::staged::bump_gui_reuse_epoch()
    }
    fn clear_gui_queue(&self) {
        super::gui_queue::clear()
    }
    fn reset_map(&self) {
        super::interaction::reset_map();
        PENDING_MOVEMENT.take();
        PENDING_GUI.take();
    }

    #[cfg(any(test, feature = "testing"))]
    fn reset_for_test(&self) {
        #[cfg(any(test, feature = "dev"))]
        world_executor().set_test_hold_inputs_file(None);
        actions::reset();
        world_executor().reset_world(true);
    }
}

impl PanelActions for RenderPanelHost {
    fn receivers(&self) -> &Receivers {
        &self.receivers
    }
    fn event_posted(&self, m: &Memory, host: HostWindowId, lifetime: BindingLifetime, pending: QuestionId) {
        actions::event_posted(m, host, lifetime, pending)
    }
    fn reserve_window_pause_hold(&self, owner: HostWindowId) {
        actions::reserve_window_pause_hold(owner)
    }
    fn defer_native_pause_removal(&self, owner: HostWindowId) {
        actions::defer_native_pause_removal(owner)
    }
    fn time_published(&self, root: PublicationRoot) {
        actions::time::published(root)
    }
    fn timeline(&self, m: &Memory, idler: IdlerId) -> bool {
        super::displayed_map_mode(m, idler.addr()) == Ok(actions::time::TIMELINE as u32)
    }
    fn time_click(&self, m: &Memory, idler: IdlerId, control: TimeControl, button: Option<ButtonPress<'_>>, serial: InputSerial) -> Result<(), SubmitRefusal> {
        actions::time::click(m, idler, control, button, serial)
    }
    fn enqueue_time(&self, control: TimeControl, stamp: PressStamp, serial: InputSerial) -> Result<Ticket, SubmitRefusal> {
        actions::time::enqueue_serial(control, stamp, serial)
    }
    fn hide_banners(&self, m: &Memory, idler: IdlerId) {
        actions::time::hide_banners(m, idler)
    }
    fn invalidate_time(&self) {
        actions::time::invalidate()
    }
    fn project_time(&self, m: &Memory, idler: IdlerId, lease: &PanelLease<'_>) -> bool {
        actions::time::project(m, idler, lease)
    }
}

impl AlertBanners for RenderPanelHost {
    fn seed_alerts(&self, m: &Memory, idler: usize) {
        super::alerts::seed(m, idler)
    }
    fn prepare_alerts(&self, m: &Memory, idler: usize) -> bool {
        super::alerts::prepare(m, idler)
    }
    fn reset_alerts(&self) {
        super::alerts::reset()
    }
    fn capture_alert(&self, button: usize) -> Option<PressStamp> {
        super::alerts::capture(button)
    }
    fn alert_owns_button(&self, button: usize) -> bool {
        super::alerts::owns_button(button)
    }
    fn release_alert(&self, m: &Memory, idler: usize, button: usize, right: bool, stamp: PressStamp) -> Result<(), String> {
        super::alerts::gui_release(m, idler, button, right, stamp)
    }
    fn dispatch_alert(&self, m: &Memory, idler: usize, stamp: PressStamp, action: AlertAction) {
        super::alerts::dispatch(m, idler, stamp, action)
    }
    fn enable_alert(&self, m: &Memory, idler: usize, slot: AlertSlotId) -> Result<(), String> {
        super::alerts::enable(m, idler, slot)
    }
    fn open_trade(&self, m: &Memory, idler: usize, id: TradeNodeId) -> Result<(), String> {
        super::alerts::open_trade(m, idler, id)
    }
    #[cfg(feature = "dev")]
    fn alert_roots(&self, m: &Memory, idler: usize) -> Result<Vec<usize>, String> {
        super::alerts::inspection_roots(m, idler)
    }
}

impl Dialogs for RenderPanelHost {
    fn hosted_dialog(&self, at: usize) -> Option<HostedDialog> {
        super::gui_queue::offers::hosted_dialog(at)
    }
    fn hosted_offer(&self, at: usize) -> Option<OfferId> {
        super::gui_queue::offers::hosted_offer(at)
    }
    fn retire_offer(&self, key: OfferId) {
        super::gui_queue::offers::retire(key)
    }
    fn window_has_action(&self, window: HostWindowId) -> bool {
        super::gui_queue::messages::window_has_action(window)
    }
    fn trigger_window_action(&self, window: HostWindowId) -> bool {
        super::gui_queue::stored::trigger_window(window)
    }
    fn accept_country_message(&self, m: &Memory, at: usize) -> Result<(), String> {
        super::gui_queue::stored::accept_country_message(m, at)
    }
    fn follow_shield(&self, m: &Memory, button: usize) -> Result<(), String> {
        super::gui_queue::shields::follow(m, button)
    }
    fn recording_effects(&self) -> bool {
        super::gui_queue::effects::active()
    }
    fn simulation_goto(&self, m: &Memory, message: usize) -> Result<bool, String> {
        super::panel_goto::simulation_goto(m, message)
    }
    fn close_map(&self, m: &Memory) -> bool {
        super::gui_queue::effects::close_map(m)
    }
    fn dismiss(&self, m: &Memory, idler: usize) -> Result<(), String> {
        super::gui_queue::effects::dismiss(m, idler)
    }
    fn formatting(&self, owner: usize, selector: usize) -> bool {
        eu4_harmony_core_world::domain::dialogs::formatting::formatting(owner, selector)
    }
    fn read_action(&self, m: &Memory, action: DiplomaticAction) -> Result<Action, String> {
        Action::read(m, action)
    }
    fn read_offer(&self, m: &Memory, action: DiplomaticAction, rule: Rule) -> Result<OfferId, String> {
        OfferId::read(m, action, rule)
    }
    fn identify_table(&self, rows: usize, value: usize) -> Option<Table> {
        Table::identify(rows, value)
    }
}

impl MapInteraction for RenderPanelHost {
    fn center(&self, m: &Memory, idler: usize, id: ProvinceId) -> Result<(), String> {
        super::meshes::picking::center(m, idler, id)
    }
    fn goto_province(&self, m: &Memory, idler: usize, id: ProvinceId) -> Result<(), String> {
        tooltip::goto_province(m, idler, id)
    }
    fn highlight_provinces(&self, m: &Memory, idler: usize, provinces: &[ProvinceId]) -> Result<(), String> {
        tooltip::lock_province_highlights(m, idler, provinces)
    }
    fn clear_province_highlights(&self, m: &Memory, idler: usize, respect_tutorial: bool) -> Result<(), String> {
        tooltip::clear_province_highlights(m, idler, respect_tutorial)
    }
    fn province(&self, m: &Memory, idler: usize, pos: GameCursor) -> Result<Option<ProvinceId>, String> {
        super::meshes::picking::province(m, idler, pos)
    }
    fn select_map_province(&self, root: PublicationRoot, id: ProvinceId) {
        super::interaction::select_map_province(root, id)
    }
    fn selected_province(&self) -> Option<ProvinceId> {
        super::interaction::selected_province()
    }
    fn clear_map(&self, m: &Memory, idler: usize, root: PublicationRoot) -> Result<bool, String> {
        super::interaction::clear_map(m, idler, root)
    }
    fn select_map_unit(&self, root: PublicationRoot, unit: MapUnitId) {
        super::interaction::select_map_unit(root, unit)
    }
    fn select_map_units(&self, root: PublicationRoot, units: &[MapUnitId]) {
        super::interaction::select_map_units(root, units)
    }
    fn gui_selected_units(&self, p: &PublicationData) -> Vec<MapUnitId> {
        super::interaction::gui_selected_units(p)
    }
    fn replace_map_units(&self, source: MapUnitId, ids: &[MapUnitId]) -> bool {
        super::interaction::replace_map_units(source, ids)
    }
    fn edit_map_units(&self, change: UnitSelection) -> bool {
        super::interaction::edit_map_units(change)
    }
    fn cycle_units(&self, m: &Memory, idler: usize, source: MapUnitId, target: MapUnitId) -> Result<(), String> {
        super::interaction::cycle_units(m, idler, source, target)
    }
    fn project_shortcuts(&self, m: &Memory, idler: usize, lease: &PanelLease<'_>, valid: &dyn Fn() -> bool) -> Result<(), String> {
        super::minimap::project_shortcuts(m, idler, typed(lease), valid)
    }
}

impl Presentation for RenderPanelHost {
    fn with_shield_flags(&self, m: &Memory, idler: usize, run: &mut dyn FnMut()) {
        let _ = super::flags::with_shield_flags(m, idler, run);
    }
    fn bind_shields(&self, sequence: PublicationSeq, host: HostWindowId, entries: BTreeMap<DisplayedObjectId, ShieldHighlight>) {
        tooltip::bind_shields(sequence, host, entries)
    }
    fn host_window_hover(&self, m: &Memory, window: HostWindowId, out: usize, hit: DisplayedObjectId, scope: ScriptedHostScope) -> Result<bool, String> {
        tooltip::host_window_hover(m, window, out, hit, scope)
    }
    fn invalidate_hover_element(&self, hit: DisplayedObjectId) {
        tooltip::invalidate_hover_element(hit)
    }
    fn invalidate_hover_window(&self, host: HostWindowId) {
        tooltip::invalidate_hover_window(host)
    }
    fn note_gui_displayed_revision(&self, root: PublicationRoot) {
        tooltip::note_gui_displayed_revision(root)
    }
    fn reset_tooltip(&self) {
        tooltip::reset()
    }
    fn read_element_shortcut_key(&self, m: &Memory, hit: DisplayedObjectId) -> Result<Vec<u8>, String> {
        tooltip::read_element_shortcut_key(m, hit)
    }
    fn ledger_search(&self, query: Vec<u8>, simplified_chinese: bool) -> Option<panels::LedgerSearch> {
        let mut search = eu4_harmony_core_text::unicode::LedgerSearch::new(query, simplified_chinese)?;
        Some(Box::new(move |name| search.matches(name)))
    }
    fn country_matches(&self, name: &[u8], query: &[u8]) -> bool {
        eu4_harmony_core_text::unicode::CountrySearchKey::new(name).matches(query)
    }
    fn game_cursor(&self, m: &Memory) -> Option<GameCursor> {
        crate::input::game_cursor(m)
    }
    fn modifiers_held(&self) -> HeldModifiers {
        crate::input::modifiers_held()
    }
    fn play_named_sound_once(&self, m: &Memory, name: &[u8]) -> Result<bool, String> {
        super::audio::play_named_sound_once(m, name)
    }
}

impl Extensions for RenderPanelHost {
    fn refresh_army_panel(&self, m: &Memory, panel: usize) {
        if let Some(hooks) = super::HOOKS.get() {
            (hooks.refresh_army_panel)(m, panel);
        }
    }
    fn close_extension_panels(&self) {
        if let Some(hooks) = super::HOOKS.get() {
            (hooks.close_extension_panels)();
        }
    }
    fn set_selected_army_id(&self, id: Option<u64>) {
        if let Some(hooks) = super::HOOKS.get() {
            (hooks.set_selected_army_id)(id);
        }
    }
    fn army_panel_extensions_ready(&self, target: Option<u64>, observing: bool) -> bool {
        super::HOOKS.get().is_none_or(|hooks| (hooks.army_panel_extensions_ready)(target, observing))
    }
}
