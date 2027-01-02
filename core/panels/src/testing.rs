//! In-memory GUI host. A test publishes directly into the three-slot ring and
//! inspects admitted inputs without starting a simulation worker.
use crate::{
    actions::{ButtonPress, Receivers, TimeControl},
    host::{AlertBanners, Dialogs, Extensions, MapInteraction, PanelActions, PanelBus, Presentation},
    HostedDialog, PanelHost, ShieldHighlight, UnitSelection,
};
use eu4_harmony_core_domain::publication::*;
use eu4_harmony_core_domain::{
    alerts::TradeNodeId,
    builders::Table,
    dialogs::{outgoing::Action, OfferId, Rule},
    input::{DisplayedObjectId, GameCursor, HostWindowId, IdlerId},
};
use eu4_harmony_core_native::{
    game_heap, game_string,
    memory::Memory,
    objects::{self, DiplomaticAction},
    points::Point,
};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    LazyLock, Mutex, MutexGuard,
};
use std::{collections::BTreeMap, rc::Rc};

impl PanelBus for TestPanelHost {
    fn acquire(&'static self) -> Option<Rc<PanelLease<'static>>> {
        self.acquire().map(|lease| Rc::new(lease) as Rc<PanelLease<'static>>)
    }
    fn active_context(&self) -> Option<WorldContext> {
        self.state().context
    }
    fn next_binding_lifetime(&self) -> BindingLifetime {
        BindingLifetime::new(self.serial())
    }
    fn next_input_serial(&self) -> InputSerial {
        InputSerial::new(self.serial())
    }
    fn note_world_dirty(&self, revision: Revision) {
        self.state().ring.remember_dirty_revision(revision)
    }
    fn register_demand(&self, context: PublicationRoot, key: DemandKey, binding: BindingLifetime, intent: IntentSerial) -> Result<DemandHandle, DemandError> {
        self.state().register(context, key, binding, intent)
    }
    fn invalidate_binding(&self, binding: BindingLifetime) {
        self.state().demands.remove_binding(binding)
    }
    fn capture_press(&self, binding: BindingLifetime) -> Option<PressStamp> {
        self.state().stamp(binding)
    }
    fn validate_press(&self, stamp: PressStamp, binding: BindingLifetime) -> bool {
        self.state().stamp(binding) == Some(stamp)
    }
    fn ticket_status(&self, ticket: Ticket) -> Option<TicketStatus> {
        self.state().tickets.status(ticket)
    }
    fn reserve_admission_orders(&self, count: usize) -> Option<u64> {
        let mut s = self.state();
        let first = s.next_order + 1;
        s.next_order = s.next_order.checked_add(count as u64)?;
        s.head.get_or_insert(first);
        Some(first)
    }
    fn set_pending_gui_head_order(&self, order: Option<u64>) {
        self.state().head = order
    }
    fn submit(&self, input: OrderedInput) -> Result<Ticket, SubmitRefusal> {
        let order = crate::GuiInputs::reserved_order(input.serial);
        self.state().submit(vec![input], order).map(|v| v[0])
    }
    fn submit_batch(&self, inputs: Vec<OrderedInput>) -> Result<Vec<Ticket>, SubmitRefusal> {
        self.state().submit(inputs, None)
    }
    fn submit_batch_with_first_order(&self, inputs: Vec<OrderedInput>, first: Option<u64>) -> Result<Vec<Ticket>, SubmitRefusal> {
        self.state().submit(inputs, first)
    }
}

impl PanelHost for TestPanelHost {
    fn drawing_on(&self) -> bool {
        false
    }
    fn game_path(&self) -> bool {
        false
    }
    fn simulation_offload_disabled(&self) -> bool {
        false
    }
    fn on_main(&self) -> bool {
        false
    }
    fn on_sim(&self) -> bool {
        false
    }
    fn on_sim_work(&self) -> bool {
        false
    }
    fn has_normal_lease(&self) -> bool {
        false
    }
    fn live_single_player_idler(&self) -> Option<usize> {
        None
    }
    fn drain(&self, _m: &Memory, _current: &dyn Fn() -> bool) {
        self.drain_receipts()
    }
    fn prepare_windows(&self, _m: &Memory, _idler: usize, lease: &PanelLease<'_>, _frame: bool, current: &dyn Fn() -> bool) -> bool {
        current() && !lease.is_revoked()
    }
    fn bump_gui_reuse_epoch(&self) {}
    fn clear_gui_queue(&self) {}
    fn reset_map(&self) {
        self.clear_selection()
    }

    fn reset_for_test(&self) {
        crate::actions::reset_queue();
        crate::on_world_reset();
        self.reset_world(true);
    }
}

impl PanelActions for TestPanelHost {
    fn receivers(&self) -> &Receivers {
        &self.receivers
    }
    fn event_posted(&self, _m: &Memory, _host: HostWindowId, _lifetime: BindingLifetime, _pending: QuestionId) {}
    fn reserve_window_pause_hold(&self, _owner: HostWindowId) {}
    fn defer_native_pause_removal(&self, _owner: HostWindowId) {}
    fn time_published(&self, _root: PublicationRoot) {}
    fn timeline(&self, _m: &Memory, _idler: IdlerId) -> bool {
        false
    }
    fn time_click(
        &self,
        _m: &Memory,
        _idler: IdlerId,
        _control: TimeControl,
        _button: Option<ButtonPress<'_>>,
        _serial: InputSerial,
    ) -> Result<(), SubmitRefusal> {
        Err(SubmitRefusal::Expired)
    }
    fn enqueue_time(&self, _control: TimeControl, _stamp: PressStamp, _serial: InputSerial) -> Result<Ticket, SubmitRefusal> {
        Err(SubmitRefusal::Expired)
    }
    fn hide_banners(&self, _m: &Memory, _idler: IdlerId) {}
    fn invalidate_time(&self) {}
    fn project_time(&self, _m: &Memory, _idler: IdlerId, lease: &PanelLease<'_>) -> bool {
        !lease.is_revoked()
    }
}

impl AlertBanners for TestPanelHost {
    fn seed_alerts(&self, _m: &Memory, _idler: usize) {}
    fn prepare_alerts(&self, _m: &Memory, _idler: usize) -> bool {
        true
    }
    fn reset_alerts(&self) {}
    fn capture_alert(&self, _button: usize) -> Option<PressStamp> {
        None
    }
    fn alert_owns_button(&self, _button: usize) -> bool {
        false
    }
    fn release_alert(&self, _m: &Memory, _idler: usize, _button: usize, _right: bool, _stamp: PressStamp) -> Result<(), String> {
        Ok(())
    }
    fn dispatch_alert(&self, _m: &Memory, _idler: usize, _stamp: PressStamp, _action: AlertAction) {}
    fn enable_alert(&self, _m: &Memory, _idler: usize, _slot: AlertSlotId) -> Result<(), String> {
        Ok(())
    }
    fn open_trade(&self, _m: &Memory, _idler: usize, _id: TradeNodeId) -> Result<(), String> {
        Ok(())
    }
    #[cfg(feature = "dev")]
    fn alert_roots(&self, _m: &Memory, _idler: usize) -> Result<Vec<usize>, String> {
        Ok(Vec::new())
    }
}

impl Dialogs for TestPanelHost {
    fn hosted_dialog(&self, _at: usize) -> Option<HostedDialog> {
        None
    }
    fn hosted_offer(&self, _at: usize) -> Option<OfferId> {
        None
    }
    fn retire_offer(&self, _key: OfferId) {}
    fn window_has_action(&self, _window: HostWindowId) -> bool {
        false
    }
    fn trigger_window_action(&self, _window: HostWindowId) -> bool {
        false
    }
    fn accept_country_message(&self, _m: &Memory, _at: usize) -> Result<(), String> {
        Ok(())
    }
    fn follow_shield(&self, _m: &Memory, _button: usize) -> Result<(), String> {
        Ok(())
    }
    fn recording_effects(&self) -> bool {
        false
    }
    fn simulation_goto(&self, _m: &Memory, _message: usize) -> Result<bool, String> {
        Ok(true)
    }
    fn close_map(&self, _m: &Memory) -> bool {
        false
    }
    fn dismiss(&self, _m: &Memory, _idler: usize) -> Result<(), String> {
        Ok(())
    }
    fn formatting(&self, _owner: usize, _selector: usize) -> bool {
        false
    }
    fn read_action(&self, _m: &Memory, _action: DiplomaticAction) -> Result<Action, String> {
        Err("No diplomatic action".into())
    }
    fn read_offer(&self, _m: &Memory, _action: DiplomaticAction, _rule: Rule) -> Result<OfferId, String> {
        Err("No offer".into())
    }
    fn identify_table(&self, _rows: usize, _value: usize) -> Option<Table> {
        None
    }
}

impl MapInteraction for TestPanelHost {
    fn center(&self, _m: &Memory, _idler: usize, id: ProvinceId) -> Result<(), String> {
        self.state().centered = Some(id);
        Ok(())
    }
    fn goto_province(&self, _m: &Memory, _idler: usize, id: ProvinceId) -> Result<(), String> {
        let mut s = self.state();
        s.centered = Some(id);
        s.flashed_province = Some(id);
        s.highlighted_provinces = vec![id];
        s.keep_temporary_highlights = false;
        Ok(())
    }
    fn highlight_provinces(&self, _m: &Memory, _idler: usize, provinces: &[ProvinceId]) -> Result<(), String> {
        if let Some(&first) = provinces.first() {
            let mut s = self.state();
            s.centered = Some(first);
            s.highlighted_provinces = provinces.to_vec();
            s.keep_temporary_highlights = true;
        }
        Ok(())
    }
    fn clear_province_highlights(&self, _m: &Memory, _idler: usize, _respect_tutorial: bool) -> Result<(), String> {
        let mut s = self.state();
        s.highlighted_provinces.clear();
        s.keep_temporary_highlights = false;
        Ok(())
    }
    fn province(&self, _m: &Memory, _idler: usize, _pos: GameCursor) -> Result<Option<ProvinceId>, String> {
        Ok(self.state().province)
    }
    fn select_map_province(&self, _root: PublicationRoot, id: ProvinceId) {
        self.clear_selection();
        self.state().province = Some(id);
    }
    fn selected_province(&self) -> Option<ProvinceId> {
        self.state().province
    }
    fn clear_map(&self, _m: &Memory, _idler: usize, _root: PublicationRoot) -> Result<bool, String> {
        self.clear_selection();
        Ok(true)
    }
    fn select_map_unit(&self, root: PublicationRoot, unit: MapUnitId) {
        self.select_map_units(root, &[unit])
    }
    fn select_map_units(&self, _root: PublicationRoot, units: &[MapUnitId]) {
        self.clear_selection();
        self.state().units = units.to_vec();
    }
    fn gui_selected_units(&self, _p: &PublicationData) -> Vec<MapUnitId> {
        self.state().units.clone()
    }
    fn replace_map_units(&self, source: MapUnitId, ids: &[MapUnitId]) -> bool {
        let mut s = self.state();
        if !s.units.contains(&source) {
            return false;
        }
        s.units = ids.to_vec();
        true
    }
    fn edit_map_units(&self, change: UnitSelection) -> bool {
        change.apply(&mut self.state().units)
    }
    fn cycle_units(&self, _m: &Memory, _idler: usize, source: MapUnitId, target: MapUnitId) -> Result<(), String> {
        self.replace_map_units(source, &[target]);
        Ok(())
    }
    fn project_shortcuts(&self, _m: &Memory, _idler: usize, _lease: &PanelLease<'_>, _valid: &dyn Fn() -> bool) -> Result<(), String> {
        Ok(())
    }
}

impl Presentation for TestPanelHost {
    fn with_shield_flags(&self, _m: &Memory, _idler: usize, run: &mut dyn FnMut()) {
        run()
    }
    fn bind_shields(&self, _sequence: PublicationSeq, _host: HostWindowId, _entries: BTreeMap<DisplayedObjectId, ShieldHighlight>) {}
    fn host_window_hover(&self, _m: &Memory, _window: HostWindowId, _out: usize, _hit: DisplayedObjectId, _scope: ScriptedHostScope) -> Result<bool, String> {
        Ok(false)
    }
    fn invalidate_hover_element(&self, _hit: DisplayedObjectId) {}
    fn invalidate_hover_window(&self, _host: HostWindowId) {}
    fn note_gui_displayed_revision(&self, _root: PublicationRoot) {}
    fn reset_tooltip(&self) {}
    fn read_element_shortcut_key(&self, _m: &Memory, _hit: DisplayedObjectId) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
    fn ledger_search(&self, query: Vec<u8>, _: bool) -> Option<crate::LedgerSearch> {
        if query.is_empty() {
            return None;
        }
        Some(Box::new(move |name| name.windows(query.len()).any(|s| s.eq_ignore_ascii_case(&query))))
    }
    fn country_matches(&self, name: &[u8], query: &[u8]) -> bool {
        query.is_empty() || name.windows(query.len()).any(|s| s.eq_ignore_ascii_case(query))
    }
    fn game_cursor(&self, _m: &Memory) -> Option<GameCursor> {
        None
    }
    fn modifiers_held(&self) -> HeldModifiers {
        HeldModifiers::default()
    }
    fn play_named_sound_once(&self, _m: &Memory, _name: &[u8]) -> Result<bool, String> {
        let mut s = self.state();
        if s.voice {
            return Ok(false);
        }
        s.played += 1;
        Ok(true)
    }
}

impl Extensions for TestPanelHost {
    fn refresh_army_panel(&self, _m: &Memory, _panel: usize) {}
    fn close_extension_panels(&self) {}
    fn set_selected_army_id(&self, id: Option<u64>) {
        self.state().selected_army_id = id;
    }
    fn army_panel_extensions_ready(&self, _target: Option<u64>, observing: bool) -> bool {
        observing || self.state().army_extensions_ready.unwrap_or(true)
    }
}

pub fn declared() -> Vec<Point> {
    let mut all = objects::points();
    all.extend(game_string::points());
    all.extend(game_heap::points());
    all.extend(crate::points());
    all.extend([
        Point::keep(crate::layout::MAKE, "48 89 5c 24 18", "Create a window"),
        Point::method(crate::layout::NOTICE_TABLE, 0, 0x838b50, "Release a notice"),
        Point::method(crate::layout::TABLE, 0, 0x838b50, "Release country message"),
        Point::method(crate::layout::TRIBUTE, 0, 0x838b50, "Release tribute offer"),
        Point::keep(
            crate::layout::SAVE_SETTINGS,
            "48 89 5c 24 08 57 48 81 ec 90 00 00 00 48 8b d9 48 83 c1 10 e8 27 9b 01 00",
            "save game settings (settings.txt and pdx_settings.txt)",
        ),
        Point::keep(crate::layout::SELECT_SHORTCUT, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20", "Highlight the named minimap shortcut"),
    ]);
    all
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoVisuals;
impl Visuals for NoVisuals {
    type Scene = ();
    type Flags = ();
    type Layers = ();
    type MeshStamp = ();
    const PROVINCE_STRIDE: usize = objects::Province::SIZE;
    const NODE_STRIDE: usize = objects::world::trade_nodes::NODE_SIZE;
    fn mesh_stamp() {}
    fn flag_bytes(_: &()) -> usize {
        0
    }
}

#[derive(Default)]
pub struct TestPanelHost {
    state: Mutex<State>,
    next: AtomicU64,
    receivers: Receivers,
}

pub static TEST_HOST: LazyLock<TestPanelHost> = LazyLock::new(TestPanelHost::default);

pub struct Metrics {
    pub pending_ordered_inputs: usize,
    pub tracked_demands: usize,
    pub unread_events: usize,
    pub occupied_event_slots: usize,
}

#[derive(Default)]
struct State {
    context: Option<WorldContext>,
    ring: PublicationRing<NoVisuals>,
    demands: DemandTable,
    inputs: OrderedInputQueue,
    tickets: TicketLedger,
    events: OutputEventQueue,
    speed: std::collections::BTreeSet<Ticket>,
    next_order: u64,
    head: Option<u64>,
    province: Option<ProvinceId>,
    centered: Option<ProvinceId>,
    flashed_province: Option<ProvinceId>,
    highlighted_provinces: Vec<ProvinceId>,
    keep_temporary_highlights: bool,
    units: Vec<MapUnitId>,
    selected_army_id: Option<u64>,
    army_extensions_ready: Option<bool>,
    voice: bool,
    played: usize,
}

impl State {
    fn register(&mut self, root: PublicationRoot, key: DemandKey, binding: BindingLifetime, intent: IntentSerial) -> Result<DemandHandle, DemandError> {
        let ctx = self.context.filter(|c| c.root().same_context(&root)).ok_or(DemandError::Revoked)?;
        self.demands.apply(DemandRequest::replace_binding(binding, intent, [key.clone()]), self.ring.current_revision_publication(&ctx), false)?;
        self.demands.handle(root, &key, binding).ok_or(DemandError::Revoked)
    }
    fn stamp(&self, binding: BindingLifetime) -> Option<PressStamp> {
        let ctx = self.context?;
        Some(PressStamp { session: ctx.session, incarnation: ctx.incarnation, viewer_serial: ctx.viewer_serial, binding_epoch: self.ring.epoch(), binding })
    }
    fn submit(&mut self, inputs: Vec<OrderedInput>, first_order: Option<u64>) -> Result<Vec<Ticket>, SubmitRefusal> {
        let admission = Admission {
            first_order,
            context: self.context,
            binding_epoch: self.ring.epoch(),
            through_hold: WindowHoldId::new(0),
            in_flight_speed_tickets: &mut self.speed,
        };
        self.inputs.admit_batch(inputs, &mut self.next_order, admission, &mut self.tickets, &mut self.events)
    }
}

impl TestPanelHost {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    fn serial(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }
    pub fn take_focus(&self) -> Option<ProvinceId> {
        self.state().centered.take()
    }
    pub fn take_flashed_province(&self) -> Option<ProvinceId> {
        self.state().flashed_province.take()
    }
    pub fn highlighted_provinces(&self) -> Vec<ProvinceId> {
        self.state().highlighted_provinces.clone()
    }
    pub fn keep_temporary_highlights(&self) -> bool {
        self.state().keep_temporary_highlights
    }
    pub fn metrics(&self) -> Metrics {
        let s = self.state();
        Metrics {
            pending_ordered_inputs: s.inputs.len(),
            tracked_demands: s.demands.demand_count(),
            unread_events: s.events.unread_len(),
            occupied_event_slots: s.events.occupied_slots(),
        }
    }
    pub fn saturate_events(&self) -> usize {
        let mut s = self.state();
        let slots = s.events.available_slots();
        assert!(s.events.reserve_in_flight(slots));
        slots
    }
    pub fn release_events(&self, slots: usize) {
        self.state().events.release_unused_in_flight(slots);
    }
    pub fn take_inputs(&self) -> DispatchedPrefix {
        let mut s = self.state();
        let State { inputs, tickets, events, .. } = &mut *s;
        let batch = inputs.take_dispatch_prefix(events.available_slots(), 0, false, tickets, inputs.len()).expect("admitted inputs");
        for item in &batch.inputs {
            let settled = tickets.settle_dispatched(item.ticket, TicketOutcome::Executed, None).unwrap();
            events.push_settled(settled);
        }
        inputs.finish_in_flight_batch();
        batch
    }
    fn drain_receipts(&self) {
        let batch = { self.state().events.take_events(self) };
        for event in batch.events() {
            if let PublicationEvent::Receipt(r) = event {
                crate::actions::settled(r.ticket);
            }
        }
        batch.acknowledge();
    }
    pub fn queries(&self) -> DemandSnapshot {
        self.state().demands.snapshot_queries()
    }
    fn clear_selection(&self) {
        let mut s = self.state();
        s.province = None;
        s.units.clear();
    }
    pub fn selected_units(&self) -> Vec<MapUnitId> {
        self.state().units.clone()
    }
    pub fn selected_army_id(&self) -> Option<u64> {
        self.state().selected_army_id
    }
    pub fn set_army_extensions_ready(&self, ready: Option<bool>) {
        self.state().army_extensions_ready = ready;
    }
    pub fn set_voice_active(&self, active: bool) {
        self.state().voice = active;
    }
    pub fn played_count(&self) -> usize {
        self.state().played
    }
    pub fn reset_world(&self, _on_main: bool) {
        crate::GuiInputs::clear();
        let mut s = self.state();
        s.ring.revoke_all_and_release_storage(false);
        let ring = std::mem::take(&mut s.ring);
        *s = State { ring, ..Default::default() };
    }
    pub fn install_world(&self, on_main: bool, session: SessionId, viewer: Viewer) -> Option<WorldContext> {
        self.reset_world(on_main);
        let ctx = WorldContext {
            session,
            viewer,
            incarnation: WorldIncarnation::new(self.serial()),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(0),
        };
        self.state().context = Some(ctx);
        Some(ctx)
    }
    pub fn switch_viewer(&self, on_main: bool, viewer: Viewer) -> Option<WorldContext> {
        let old = self.state().context?;
        self.reset_world(on_main);
        let ctx = WorldContext { viewer, viewer_serial: old.viewer_serial.next(), ..old };
        self.state().context = Some(ctx);
        Some(ctx)
    }
    pub fn publish_initial(
        &self,
        revision: Revision,
        populate: impl FnOnce(&mut PublicationBuilder<'_, NoVisuals>) -> Result<(), DemandWriteError>,
    ) -> Result<PublicationRoot, DemandWriteError> {
        let mut build = {
            let mut s = self.state();
            let ctx = s.context.as_mut().unwrap();
            ctx.revision = ctx.revision.max(revision);
            let root = ctx.root();
            let generation = s.demands.generation();
            s.ring.checkout_build(root, generation).expect("free publication slot")
        };
        if let Err(err) = populate(&mut build.builder()) {
            self.state().ring.cancel_build(build);
            return Err(err);
        }
        let mut s = self.state();
        let generation = build.demand_generation;
        let data = s.ring.commit_build(build, Vec::new()).unwrap();
        s.demands.note_published(generation, &data);
        Ok(data.root())
    }
    pub fn acquire(&'static self) -> Option<PublicationLease<'static, NoVisuals>> {
        let mut s = self.state();
        let ctx = s.context?;
        let slot = s.ring.acquire_slot(&ctx)?;
        Some(PublicationLease::new(self, slot.slot, slot.epoch, slot.data))
    }
}

impl LeaseOwner for TestPanelHost {
    fn accepts_demand(&self, epoch: BindingEpoch, handle: &DemandHandle, generation: u64) -> bool {
        let s = self.state();
        s.ring.epoch() == epoch && s.demands.accepts(handle, generation)
    }
    fn is_epoch_current(&self, epoch: BindingEpoch) -> bool {
        self.state().ring.epoch() == epoch
    }
    fn release_publication_lease(&self, slot: SlotIndex, epoch: BindingEpoch) {
        self.state().ring.release_lease(slot, epoch);
    }
}
impl EventOwner for TestPanelHost {
    fn acknowledge_events(&self, ack: EventAck) -> bool {
        self.state().events.acknowledge(ack).is_some()
    }
}
