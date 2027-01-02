//! Execute ordered inputs and track native command tickets through settlement.
use super::*;
use eu4_harmony_core_world::domain::{provinces::BannerOrders, units::TemplateOrders};

pub(super) struct TrackedBusTicket {
    bus_ticket: Ticket,
    reported_postponements: u32,
    pub(super) event_claim: Option<native_commands::EventClaim>,
    pub(super) group: Option<std::sync::Arc<Mutex<TicketOutcome>>>,
    pub(super) mission_cancel: Option<(Tag, MapUnitId, ArmyMissionKind)>,
    pub(super) control_after: Option<native_commands::CommandTicket>,
}
pub(super) static TRACKED_TICKETS: LazyLock<Mutex<HashMap<native_commands::CommandTicket, TrackedBusTicket>>> = LazyLock::new(Mutex::default);

pub(super) fn clear_tracked_tickets() {
    let mut tracked = TRACKED_TICKETS.lock().unwrap();
    #[cfg(feature = "dev")]
    for (&ticket, entry) in tracked.iter() {
        log_order(entry.bus_ticket, "revoked", entry.reported_postponements, native_commands::ticket_object_trace(ticket).unwrap_or_default());
    }
    *tracked = HashMap::new();
}

#[cfg(feature = "dev")]
pub(super) fn log_order(ticket: Ticket, status: &str, postponements: u32, trace: native_commands::CommandObjectTrace) {
    log!(
        "publication: order={} status={} postponements={} orig={:#x} incoming={:#x} exec={:#x} orig_destroyed={} incoming_destroyed={} exec_destroyed={}",
        ticket.get(),
        status,
        postponements,
        trace.orig_cmd,
        trace.incoming_cmd,
        trace.exec_cmd,
        trace.orig_destroyed,
        trace.incoming_destroyed,
        trace.exec_destroyed
    );
}

impl TrackedBusTicket {
    pub(super) fn new(bus_ticket: Ticket) -> Self {
        Self { bus_ticket, group: None, reported_postponements: 0, event_claim: None, mission_cancel: None, control_after: None }
    }

    // Dropping a ticket also releases an unanswered question on revocation,
    // including a missing native ticket or clearing the whole table.
    // A native confirmation has one input receipt and multiple native tickets.
    // Report the first failure once the last native ticket has settled.
    fn finish_group(&self, outcome: TicketOutcome) -> Option<TicketOutcome> {
        let Some(group) = &self.group else { return Some(outcome) };
        let mut result = group.lock().unwrap();
        if *result == TicketOutcome::Executed {
            *result = outcome;
        }
        (std::sync::Arc::strong_count(group) == 1).then_some(*result)
    }

    pub(super) fn settle(self, outcome: TicketOutcome, settled_speed: Option<GameSpeedStep>) -> PostedTicketUpdate {
        if outcome == TicketOutcome::Executed {
            if let Some(claim) = self.event_claim {
                claim.posted();
            }
        }
        PostedTicketUpdate::Settled { ticket: self.bus_ticket, outcome, settled_speed }
    }

    pub(super) fn update(&mut self, updates: &mut Vec<PostedTicketUpdate>, postponements: u32) {
        if postponements > self.reported_postponements {
            updates.push(PostedTicketUpdate::Postponed { ticket: self.bus_ticket, count: postponements - self.reported_postponements });
            self.reported_postponements = postponements;
        }
    }
}

pub(super) fn session_speed(m: &Memory, session: Session) -> Option<GameSpeedStep> {
    let speed = World::from_addr(session.world)?.speed(m).ok()?;
    Some(GameSpeedStep::new(speed.clamp(0, 4) as u8))
}

pub(super) fn collect_posted_ticket_updates(settled_speed: Option<GameSpeedStep>) -> Vec<PostedTicketUpdate> {
    use native_commands::{CommandOutcome, TicketStatus as NativeStatus};
    let mut tracked = TRACKED_TICKETS.lock().unwrap();
    let mut updates = Vec::new();
    let receipts = if tracked.is_empty() { Vec::new() } else { native_commands::take_settled_traced_receipts() };
    for settled in receipts {
        let receipt = settled.receipt;
        let Some(mut entry) = tracked.remove(&receipt.ticket) else { continue };
        entry.update(&mut updates, receipt.postponements);
        let (outcome, _status) = match receipt.outcome {
            CommandOutcome::Executed => (TicketOutcome::Executed, "executed"),
            CommandOutcome::Rejected => (TicketOutcome::Rejected, "rejected"),
            CommandOutcome::Discarded => (TicketOutcome::Discarded, "discarded"),
            CommandOutcome::Revoked => (TicketOutcome::Revoked, "revoked"),
        };
        #[cfg(feature = "dev")]
        log_order(entry.bus_ticket, _status, receipt.postponements, settled.trace);
        if let Some(result) = entry.finish_group(outcome) {
            updates.push(entry.settle(result, settled_speed));
        }
    }
    tracked.retain(|&ticket, entry| {
        match native_commands::ticket_status(ticket) {
            Some(NativeStatus::Transferred { postponements }) => entry.update(&mut updates, postponements),
            None => {
                #[cfg(feature = "dev")]
                log_order(entry.bus_ticket, "revoked", entry.reported_postponements, Default::default());
                if let Some(outcome) = entry.finish_group(TicketOutcome::Revoked) {
                    updates.push(PostedTicketUpdate::Settled { ticket: entry.bus_ticket, outcome, settled_speed: None });
                }
                return false;
            }
            _ => {}
        }
        true
    });
    if tracked.is_empty() && tracked.capacity() > MAX_TASK_WRITEBACKS {
        tracked.shrink_to_fit();
    }
    updates
}

use native_commands::movement::TransportGroup;

pub(super) enum CommandResult {
    SettledDirect,
    Transport(TransportGroup, MapUnitId),
    Posted(native_commands::CommandTicket),
    Prompt(WritebackKind),
}

pub(super) fn movement_prompt(root: PublicationRoot, ticket: Ticket, kind: WritebackKind) -> OrderedInputReport {
    OrderedInputReport::MovementPrompt { ticket, posted: false, writeback: SimulationWriteback { root: Some(root), kind } }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct UnloadGroup {
    actor: Tag,
    fleet: MapUnitId,
    destination: ProvinceId,
    shift: bool,
}

struct PendingTransport {
    pub(super) group: TransportGroup,
    ticket: Ticket,
    report_index: usize,
    armies: Vec<MapUnitId>,
}

#[derive(Default)]
pub(super) struct MovementBatch {
    pub(super) selection_changed: bool,
    transports: Vec<PendingTransport>,
    cargo: HashMap<UnloadGroup, Vec<MapUnitId>>,
    pub(super) posted_cancellations: Vec<(Tag, MapUnitId, ArmyMissionKind)>,
    prompted_fleets: Vec<UnloadGroup>,
}

impl MovementBatch {
    // Mission commands can toggle. The world still shows the old task until
    // the session runs, even across separate submissions while paused.
    pub(super) fn cancellation_posted(&self, actor: Tag, army: MapUnitId, kind: ArmyMissionKind) -> bool {
        use native_commands::TicketStatus::{Queued, Transferred};
        let key = (actor, army, kind);
        self.posted_cancellations.contains(&key)
            || TRACKED_TICKETS.lock().unwrap().iter().any(|(&ticket, entry)| {
                entry.mission_cancel == Some(key) && matches!(native_commands::ticket_status(ticket), Some(Queued | Transferred { .. }))
            })
    }

    pub(super) fn from_commands<'a>(commands: impl Iterator<Item = &'a OrderedCommand>) -> Self {
        let mut batch = Self::default();
        for command in commands {
            let OrderedCommand::MoveUnits { actor, destination, order } = command else { continue };
            match *order {
                UnitMove::Unload { fleet, army, shift } => {
                    batch.cargo.entry(UnloadGroup { actor: *actor, fleet, destination: *destination, shift }).or_default().push(army);
                }
                UnitMove::Direct { .. } | UnitMove::AutoTransport(_) => {}
            }
        }
        batch
    }
}

pub(super) fn post_command(
    m: &Memory,
    ctx: &game::World,
    command: OrderedCommand,
    tracked: &mut TrackedBusTicket,
    batch: &mut MovementBatch,
) -> Option<CommandResult> {
    use native_commands::NativeCommand;
    let session = if on_sim() || super::super::on_sim_work() {
        let pair = current_sp_session().filter(|pair| pair.world == ctx.world.addr())?;
        GameSession::from_addr(pair.session)?
    } else {
        game::command_session(m, ctx).ok()?
    };
    let player = ctx.player.seen_as();
    let valid = |actor: Tag| actor == player && actor.normal();
    let mut cancellation = None;
    let mut control_colony = None;
    let native = match command {
        OrderedCommand::AiPreferences { actor, preferences } if valid(actor) => NativeCommand::ai_preferences(m, actor, &preferences).ok()?,
        OrderedCommand::ChangeSpeed(direction) => {
            let pair = current_sp_session()?;
            if pair.session != session.addr() || can_change_speed(m, ctx.world, pair) != Ok(true) {
                return None;
            }
            NativeCommand::from_written(
                m,
                match direction {
                    SpeedStepDirection::Faster => "increase_game_speed={ }",
                    SpeedStepDirection::Slower => "decrease_game_speed={ }",
                },
            )
            .ok()?
        }
        OrderedCommand::MoveUnits { actor, destination, order } if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&crate::drawing::SPEED_UP) => {
            let fleet = match order {
                UnitMove::Direct { unit: fleet, shift, .. } if fleet.kind == MapUnitKind::Navy => Some(UnloadGroup { actor, fleet, destination, shift }),
                UnitMove::Unload { fleet, shift, .. } => Some(UnloadGroup { actor, fleet, destination, shift }),
                _ => None,
            };
            if fleet.is_some_and(|group| batch.prompted_fleets.contains(&group)) {
                return None;
            }
            let armies = fleet.and_then(|group| batch.cargo.get(&group)).map_or(&[][..], Vec::as_slice);
            match NativeCommand::move_units(m, ctx, actor, destination, &order, |army, kind| batch.cancellation_posted(actor, army, kind), armies) {
                Ok(native_commands::movement::MoveOutcome::Command(cmd)) => cmd,
                Ok(native_commands::movement::MoveOutcome::Transport(group, army)) => return Some(CommandResult::Transport(group, army)),
                Ok(native_commands::movement::MoveOutcome::MissionCancel(prompt)) => {
                    if let Some(fleet) = fleet {
                        batch.prompted_fleets.push(fleet);
                    }
                    return Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt)));
                }
                Err(_) => return None,
            }
        }
        OrderedCommand::CancelUnitMission { actor, army, kind } if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&crate::drawing::SPEED_UP) => {
            if batch.cancellation_posted(actor, army, kind) {
                return None;
            }
            cancellation = Some((actor, army, kind));
            NativeCommand::cancel_unit_mission(m, ctx, actor, army, kind).ok()?
        }
        OrderedCommand::SelectEventOption { actor, pending_id, event_id, seed, option }
            if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&crate::drawing::SPEED_UP) =>
        {
            let answer = native_commands::EventAnswer { actor, pending_id, event_id, seed, option };
            let posted = answer.post(m, ctx, session).ok()?;
            tracked.event_claim = Some(posted.claim);
            return Some(CommandResult::Posted(posted.ticket));
        }
        OrderedCommand::ExecuteDecision { actor, decision_name, seed }
            if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&crate::drawing::SPEED_UP) =>
        {
            NativeCommand::execute_decision(m, ctx, actor, &decision_name, seed).ok()?
        }
        OrderedCommand::ColonialMaintenance { actor, permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_colonial_maintenance(actor, permille.raw())).ok()?
        }
        OrderedCommand::RootOutCorruption { actor, permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_root_out_corruption(actor, permille.raw())).ok()?
        }
        OrderedCommand::MissionaryMaintenance { actor, permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_missionary_maintenance(actor, permille.raw())).ok()?
        }
        OrderedCommand::LandNavalMaintenance { actor, land_permille, naval_permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_army_fleet_maintenance(actor, land_permille.raw(), naval_permille.raw())).ok()?
        }
        OrderedCommand::Outliner { actor, key, order } if valid(actor) => {
            let written = domain::outliner::written(m, ctx, actor, key, order).ok()??;
            NativeCommand::from_written(m, &written).ok()?
        }
        OrderedCommand::CustomButton(click) if click.from == player => NativeCommand::click_custom_button(m, &click).ok()?,
        OrderedCommand::Domain { actor, command }
            if (actor.is_none_or(valid)
                || matches!(&command, domain::DomainCommand::Dialogs(domain::dialogs::Command::Answer { offer, .. }) if actor == Some(offer.to) && offer.to.normal()))
                && !eu4_harmony_core_native::speed_up::game_path(&crate::drawing::SPEED_UP) =>
        {
            use domain::dialogs::{self, DialogCommandBuild};
            let orders = match &command {
                domain::DomainCommand::Units(units) if units.is_template() => Some(units.template_orders(m, ctx, actor?)?),
                domain::DomainCommand::Provinces(province) if province.action == domain::provinces::Action::RaiseBanners => {
                    Some(province.banner_orders(m, ctx, actor?)?)
                }
                _ => None,
            };
            if let Some(orders) = orders {
                if orders.is_empty() || TRACKED_TICKETS.lock().unwrap().len() + orders.len() > native_commands::MAX_TRACKED_TICKETS {
                    return None;
                }
                let (results, mut refused) = match native_commands::post_session_command_batch(m, session, orders) {
                    Ok(submissions) => (submissions, false),
                    Err(failure) => (failure.committed, true),
                };
                let mut posted = results
                    .into_iter()
                    .filter_map(|submission| match submission {
                        native_commands::CommandSubmission::Posted(ticket) => Some(ticket),
                        _ => {
                            refused = true;
                            None
                        }
                    })
                    .collect::<Vec<_>>();
                let last = posted.pop()?;
                let group = std::sync::Arc::new(Mutex::new(if refused { TicketOutcome::Rejected } else { TicketOutcome::Executed }));
                tracked.group = Some(group.clone());
                let mut tickets = TRACKED_TICKETS.lock().unwrap();
                for ticket in posted {
                    let mut next = TrackedBusTicket::new(tracked.bus_ticket);
                    next.group = Some(group.clone());
                    tickets.insert(ticket, next);
                }
                return Some(CommandResult::Posted(last));
            }
            if let domain::DomainCommand::Dialogs(dialogs::Command::SuccessionWar { key, accept }) = command {
                if actor != Some(key.actor) {
                    return None;
                }
                match dialogs::succession::build(m, ctx, key, accept)? {
                    DialogCommandBuild::ExecutedDirect => return Some(CommandResult::SettledDirect),
                    DialogCommandBuild::Post(native) => native,
                }
            } else {
                let native = eu4_harmony_core_world::domain::build_domain_command(&command, m, ctx, session, actor)?;
                if let domain::DomainCommand::Foreign(foreign) = &command {
                    if let Some(colony) = foreign.play_as() {
                        if TRACKED_TICKETS.lock().unwrap().len() + 2 > native_commands::MAX_TRACKED_TICKETS {
                            return None;
                        }
                        control_colony = Some(NativeCommand::control_colony(m, session, colony).ok()?);
                    }
                }
                native
            }
        }
        OrderedCommand::Written { actor, written } if actor.is_none_or(|a| a == player) => {
            NativeCommand::from_written(m, std::str::from_utf8(written.as_bytes()).ok()?).ok()?
        }
        _ => return None,
    };
    match native_commands::post_session_command(m, session, native).ok()? {
        native_commands::CommandSubmission::Posted(ticket) => {
            // Only post the controller command after the session admits release.
            if let Some(control) = control_colony {
                let group = std::sync::Arc::new(Mutex::new(TicketOutcome::Executed));
                tracked.group = Some(group.clone());
                if let Ok(native_commands::CommandSubmission::Posted(controller)) = native_commands::post_session_command(m, session, control) {
                    let mut next = TrackedBusTicket::new(tracked.bus_ticket);
                    next.group = Some(group);
                    next.control_after = Some(ticket);
                    TRACKED_TICKETS.lock().unwrap().insert(controller, next);
                } else {
                    *group.lock().unwrap() = TicketOutcome::Rejected;
                }
            }
            if let Some((_, _, kind)) = cancellation {
                writeback::queue_hide(kind);
            }
            tracked.mission_cancel = cancellation;
            batch.posted_cancellations.extend(cancellation);
            Some(CommandResult::Posted(ticket))
        }
        _ => None,
    }
}

fn apply_preview(m: &Memory, ctx: &game::World, preview: EconomyPreviewInput) -> bool {
    use economy::EconomyPreviewAction as Action;
    let from = ctx.player.seen_as();
    let selection = CountryPageSelection { any_country_page_open: preview.any_country_page_open, selected_page: preview.selected_page };
    let action = match preview.action {
        EconomyPricingAction::SeedFromCountrySettings { actor } if actor == from => Action::OpenSeed,
        EconomyPricingAction::RowRefresh { actor, sliders } if actor == from => Action::RowRefresh(sliders),
        EconomyPricingAction::BalanceUpdate { actor, controls, sliders } if actor == from => Action::BalanceUpdate { sliders, controls },
        EconomyPricingAction::PageRecreated => Action::PageRecreated,
        EconomyPricingAction::VisibilityOnly => Action::SelectionOnly,
        _ => return false,
    };
    if economy::apply_economy_preview(m, ctx, selection, action).is_err() {
        return false;
    }
    *SELECTION.lock().unwrap() = selection;
    true
}

pub(super) fn execute_dispatched_input(
    m: &Memory,
    root: PublicationRoot,
    item: DispatchedInput,
    report_index: usize,
    batch: &mut MovementBatch,
) -> OrderedInputReport {
    use OrderedInputReport::*;
    let ticket = item.ticket;
    if matches!(item.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(_))) {
        let ok = WORLD_EXECUTOR.active_context().is_some_and(|active| active.root().same_context(&root))
            && WORLD_EXECUTOR.apply_dispatched_pause(ticket, |_| unreachable!("release is local to the mailbox"));
        if ok {
            *LAST_STEP_AT.lock().unwrap() = None;
        }
        return Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } };
    }
    let ctx = game::world_context_any(m).ok().filter(|c| Viewer::from_player(c.player) == root.viewer);
    use crate::drawing::gui_queue::{edits, settings, stored};
    let rejected = || Settled { ticket, outcome: TicketOutcome::Rejected };
    let writeback = |kind| SimulationWriteback { root: Some(root), kind };
    match item.payload {
        InputPayload::SampleHeirName { window, current } => {
            let Some(ctx) = ctx else { return rejected() };
            let Ok(name) = edits::sample(m, &ctx, &current) else { return rejected() };
            ResultWriteback { ticket, writeback: writeback(WritebackKind::HeirNameSample { window, name }) }
        }
        InputPayload::UpdateMessageSettings { slot, onmap, log, popup, pause, icon } => {
            if ctx.is_none() {
                return rejected();
            }
            let Ok(kind) = settings::save(m, slot, [onmap, log, popup, pause, icon]) else { return rejected() };
            ResultWriteback { ticket, writeback: writeback(kind) }
        }
        InputPayload::StoredGuiAction(input) => {
            let Some(ctx) = ctx else { return rejected() };
            let Ok(idler) = game::map_manager(m, &ctx) else { return rejected() };
            let Ok(out) = stored::execute(m, idler, input) else { return rejected() };
            if out.mode {
                super::super::snapshot::produce(|| super::super::map_dirty::produce_map(m));
                selection::mode_changed(root);
            }
            batch.selection_changed |= out.selection || out.mode;
            if let Some(cmd) = out.posted {
                TRACKED_TICKETS.lock().unwrap().insert(cmd, TrackedBusTicket::new(ticket));
                PostedMessage { ticket, writeback: writeback(out.kind) }
            } else {
                ResultWriteback { ticket, writeback: writeback(out.kind) }
            }
        }
        InputPayload::SyncMapSelection { units, province } => {
            let changed = ctx.and_then(|ctx| {
                let session = current_sp_session().filter(|session| session.world == ctx.world.addr())?;
                let idler = m.ptr(session.world + World::MAP_MANAGER).ok().filter(|&p| p != 0)?;
                selection::sync(m, idler, root, units, province).ok()
            });
            batch.selection_changed |= changed == Some(true);
            Settled { ticket, outcome: if changed.is_some() { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::SetMapMode { mode, arg, force } => {
            let ok = ctx.is_some()
                && current_sp_session().is_some_and(|session| {
                    let Ok(idler) = m.ptr(session.world + World::MAP_MANAGER) else { return false };
                    if idler == 0 || single_player_session(m, idler) != Some(session) {
                        return false;
                    }
                    super::super::snapshot::produce(|| {
                        let applied = super::super::map_dirty::apply_map_mode(m, idler, mode, arg, force).is_ok();
                        if applied {
                            selection::mode_changed(root);
                        }
                        applied
                    })
                });
            Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::ConsoleCommand { line } => {
            if ctx.is_none() {
                return Settled { ticket, outcome: TicketOutcome::Rejected };
            }
            let kind = super::super::console::execute(m, &line);
            ResultWriteback { ticket, writeback: SimulationWriteback { root: Some(root), kind } }
        }
        InputPayload::SetCountryInView { country } => {
            let ok = ctx.is_some_and(|ctx| super::super::snapshot::produce(|| game::player::put_in_view(m, &ctx, country).is_ok()));
            Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::ClearCountryInView => {
            let ok = ctx.is_some_and(|ctx| {
                matches!(root.viewer, Viewer::Observe { country_in_view: Some(_), .. })
                    && super::super::snapshot::produce(|| game::player::clear_in_view(m, &ctx).is_ok())
            });
            Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::Command { command, .. } => {
            // Only the exclusive world owner posts ordered commands. Refuse
            // before handing one to the game if its receipt cannot be tracked.
            if TRACKED_TICKETS.lock().unwrap().len() >= native_commands::MAX_TRACKED_TICKETS {
                #[cfg(feature = "dev")]
                log_order(ticket, "revoked", 0, Default::default());
                return RefusedBeforePost { ticket, outcome: TicketOutcome::Revoked };
            }
            if let OrderedCommand::ConfirmMissionCancelMove(request) = command {
                return confirmation::execute_confirmation(m, ctx.as_ref(), request, ticket, batch, root);
            }
            let mut tracked = TrackedBusTicket::new(ticket);
            match ctx.and_then(|ctx| post_command(m, &ctx, command, &mut tracked, batch)) {
                Some(CommandResult::Transport(group, army)) => {
                    if let Some(pending) = batch.transports.iter_mut().find(|p| p.group == group) {
                        if pending.armies.len() < native_commands::movement::MAX_GROUP && !pending.armies.contains(&army) {
                            pending.armies.push(army);
                        }
                    } else {
                        batch.transports.push(PendingTransport { group, ticket, report_index, armies: vec![army] });
                    }
                    // Only the first report can become a prompt at group end.
                    RefusedBeforePost { ticket, outcome: TicketOutcome::Rejected }
                }
                Some(CommandResult::SettledDirect) => {
                    batch.selection_changed = true;
                    Settled { ticket, outcome: TicketOutcome::Executed }
                }
                Some(CommandResult::Prompt(prompt)) => movement_prompt(root, ticket, prompt),
                Some(CommandResult::Posted(cmd)) => {
                    TRACKED_TICKETS.lock().unwrap().insert(cmd, tracked);
                    #[cfg(feature = "dev")]
                    log_order(ticket, "posted", 0, native_commands::ticket_object_trace(cmd).unwrap_or_default());
                    CommandPosted { ticket, postponements: 0, settled: None }
                }
                None => {
                    #[cfg(feature = "dev")]
                    log_order(ticket, "rejected", 0, Default::default());
                    RefusedBeforePost { ticket, outcome: TicketOutcome::Rejected }
                }
            }
        }
        InputPayload::EconomyPreview(preview) => {
            let ok = ctx.is_some_and(|ctx| apply_preview(m, &ctx, preview));
            Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::Pause(op) => {
            let ok = ctx.is_some_and(|ctx| apply_pause(m, &ctx, ticket, op));
            Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::HoverScript(hover) => {
            let Some(ctx) = ctx else { return Settled { ticket, outcome: TicketOutcome::Rejected } };
            let outcome = evaluate_hover_route(m, &ctx, &hover.scope, hover.route, &hover.hit);
            HoverEvaluated { ticket, target: hover.target, intent: hover.intent, binding: hover.binding, outcome }
        }
    }
}

pub(super) fn ordered(m: &Memory, task: OrderedBatchTask) -> SimulationCompletion {
    debug_assert!(on_sim());
    let OrderedBatchTask { root, inputs, demands, build, mut deferred_native_posts, .. } = task;
    let releases_only = build.is_none()
        && deferred_native_posts.is_empty()
        && inputs.iter().all(|item| matches!(item.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(_))));
    let removed_pause = if !releases_only { flush_native_pause_removals(m, build.is_some()) } else { false };
    let mut replay_before = |next: Option<u64>| {
        while deferred_native_posts.front().is_some_and(|post| next.is_none_or(|order| post.admission_order < order)) {
            let post = deferred_native_posts.pop_front().unwrap();
            if current_sp_session().and_then(|session| m.ptr(session.session + crate::drawing::SESSION_HANDLER).ok()) == Some(post.cmd.handler.addr()) {
                // The same handler now takes sole ownership through its normal entry.
                unsafe { native_commands::replay_deferred_local_post(m, post.cmd.handler.addr(), post.cmd.take()) };
            }
        }
    };
    let mut changes_world = removed_pause
        || inputs.iter().any(|i| {
            matches!(
                i.payload,
                InputPayload::SetMapMode { .. }
                    | InputPayload::ConsoleCommand { .. }
                    | InputPayload::ClearCountryInView
                    | InputPayload::SetCountryInView { .. }
            )
        });
    let requires_publication =
        inputs.iter().any(|i| matches!(i.payload, InputPayload::EconomyPreview(_) | InputPayload::Pause(_) | InputPayload::HoverScript(_)));
    let before_own = game::world_context_any(m).ok().map(|c| c.player.own());
    let mut input_reports = Vec::with_capacity(inputs.len());
    let mut inputs = inputs.into_iter();
    while let Some(first) = inputs.as_slice().first() {
        let count = inputs.as_slice().iter().take_while(|item| item.submission_group == first.submission_group).count();
        let mut batch = MovementBatch::from_commands(inputs.as_slice()[..count].iter().filter_map(|item| match &item.payload {
            InputPayload::Command { command, .. } => Some(command),
            _ => None,
        }));
        for item in inputs.by_ref().take(count) {
            if WORLD_EXECUTOR.active_context().is_none_or(|c| c.incarnation != root.incarnation) {
                return SimulationCompletion::default();
            }
            replay_before(Some(item.admission_order));
            input_reports.push(execute_dispatched_input(m, root, item, input_reports.len(), &mut batch));
        }
        changes_world |= batch.selection_changed;
        for PendingTransport { group, ticket, report_index, armies } in batch.transports {
            let Some(ctx) = game::world_context_any(m).ok().filter(|c| Viewer::from_player(c.player) == root.viewer) else { continue };
            if let Ok(prompt) = group.prompt(m, &ctx, armies) {
                input_reports[report_index] = movement_prompt(root, ticket, WritebackKind::AutoTransportPrompt { ticket, prompt });
            }
        }
    }
    if WORLD_EXECUTOR.active_context().is_none_or(|c| c.incarnation != root.incarnation) {
        return SimulationCompletion::default();
    }
    replay_before(None);
    let mut deferred_session = false;
    if let Some(session) = current_sp_session() {
        if GameSession::from_addr(session.session).is_some_and(|s| native_commands::session_has_pending_commands(m, s)) {
            let idler = m.ptr(session.world + World::MAP_MANAGER).unwrap_or(0);
            let paused = idler == 0 || game_paused(m, idler) != Some(false) || WORLD_EXECUTOR.pause_snapshot().is_paused();
            if !paused {
                WORLD_EXECUTOR.request_unpaused_session_after_ordered(session);
                deferred_session = true;
            } else if idler != 0 && crate::drawing::owns_paused_session(m, idler, session) && crate::drawing::can_dispatch_paused(m, session.session) {
                WORLD_EXECUTOR.request_paused_commands_after_ordered(session);
                deferred_session = true;
            }
        }
    }
    let after_own = game::world_context_any(m).ok().map(|c| c.player.own());
    if after_own != before_own {
        WORLD_EXECUTOR.trigger_safe_point();
    }
    let mut completion = SimulationCompletion { input_reports, ..Default::default() };
    if changes_world {
        completion.advanced_revision = Some(root.revision.next());
    }
    let should_capture = changes_world || requires_publication || after_own != before_own || (!deferred_session && WORLD_EXECUTOR.needs_capture());
    if should_capture {
        if build.is_some() || changes_world {
            capture(m, build, &demands, &mut completion);
        }
    } else {
        completion.unused_build = build;
    }
    sync_pause_and_deadline(m);
    completion
}
