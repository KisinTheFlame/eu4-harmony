use super::*;
use eu4_harmony_core_native::test_image::{Image, Object};

#[test]
fn unpause_checks_the_live_end_date_player_and_tutorial_chapter() {
    let image = Image::new();
    image.i32(END_DATE, 100);
    let m = image.memory();
    let chapter = Object::new(CHAPTER_UNLOCK + 8);
    let tutorial = Object::new(0xe8).vector(CHAPTERS, &[0, chapter.at() as u64]).i32(CHAPTER, -1);
    let manager = Object::new(TUTORIAL + 8);
    let object = Object::new(World::OBSERVER_RUNS_TIME + 1).u64(World::MAP_MANAGER, manager.at() as u64).i32(World::DATE, 100);
    let world = World::from_addr(object.at()).unwrap();
    let allowed = || speed_permissions(m, world, None).unwrap().unpause_allowed;
    assert!(!allowed());
    object.set(World::OBSERVER_RUNS_TIME, &[1]);
    assert!(allowed());
    object.set(World::OBSERVER_RUNS_TIME, &[0]);
    object.set(World::PLAYER_KIND, &[World::OBSERVE]);
    object.set(World::IN_VIEW_VALID, &[1]);
    assert!(allowed());
    object.set(World::IN_VIEW_VALID, &[0]);
    assert!(!allowed());
    object.set(World::PLAYER + 7, &[1]);
    assert!(allowed());
    object.set(World::DATE, &101i32.to_le_bytes());
    assert!(!allowed());
    object.set(World::PLAY_ON, &[1]);
    manager.set(TUTORIAL, &tutorial.at().to_le_bytes());
    assert!(allowed());
    tutorial.set(CHAPTER, &1i32.to_le_bytes());
    assert!(!allowed());
    chapter.set(CHAPTER_UNLOCK, &1usize.to_le_bytes());
    assert!(allowed());
}

#[test]
fn the_session_policy_and_the_two_delay_limits_are_independent() {
    extern "C" fn denied(_: usize) -> usize {
        0
    }
    extern "C" fn delayed(limit: usize, out: usize) -> usize {
        usize::from(limit == 7 && out == 0)
    }
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    image.function(SPEED_POLICY.rva(), denied as *const ()).function(DELAY.rva(), delayed as *const ());
    let session = Object::new(USE_POLICY + 1);
    let object = Object::new(World::OBSERVER_RUNS_TIME + 1);
    let world = World::from_addr(object.at()).unwrap();
    let read = || speed_permissions(image.memory(), world, Some(Session { world: object.at(), session: session.at() })).unwrap();
    image.i32(RESUME_LIMIT, 7).i32(FASTER_LIMIT, 12);
    assert!(read().can_change);
    assert_eq!(read(), SpeedPermissions { unpause_allowed: false, can_change: true, resume_blocked: true, faster_blocked: false, achievements_enabled: false });
    session.set(USE_POLICY, &[1]);
    image.i32(RESUME_LIMIT, 12).i32(FASTER_LIMIT, 7);
    assert!(!read().can_change);
    assert_eq!(
        read(),
        SpeedPermissions { unpause_allowed: false, can_change: false, resume_blocked: false, faster_blocked: true, achievements_enabled: false }
    );
}

fn with_time_world(test: impl FnOnce(&Image, &Object, WorldContext)) {
    use eu4_harmony_core_native::objects::{campaign::globals, CountryManager, InGameIdler};
    let _guard = crate::drawing::panels::test_publication_lock();
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let actor = Tag(0x0100_0001_0041_5246);
    let image = Image::new();
    let manager = Object::new(InGameIdler::SELECTION + 8).u64(0, image.memory().at(MAP_MANAGER) as u64);
    let state = Object::new(PauseState::MANAGER + 8).u64(PauseState::MANAGER, manager.at() as u64);
    manager.set(InGameIdler::PAUSE, &state.at().to_le_bytes());
    let world = Object::new(World::CLEARING + 1).u64(World::MAP_MANAGER, manager.at() as u64).u64(World::PLAYER, actor.0).i32(World::DATE, 101);
    let countries = Object::new(CountryManager::LIST + 8).points_to(CountryManager::LIST, Object::new(16));
    image.u64(WORLD, world.at() as u64).u64(globals::COUNTRY_MANAGER, countries.at() as u64).u64(APP, 0).i32(END_DATE, 100);
    let context = WORLD_EXECUTOR.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    test(&image, &world, context);
}

#[test]
fn ordered_map_selection_schedules_only_changes_and_scopes_native_items_to_capture() {
    use crate::drawing::{
        interaction::{SELECTION_COUNT, SELECTION_LIST},
        prepare,
    };
    use eu4_harmony_core_native::objects::{
        army_rva::FIND_ID,
        campaign::{classes, functions::MAKE_NAMES, globals},
        Map, Province, Unit,
    };
    use std::cell::Cell;
    thread_local! {
        static MODES: RefCell<Vec<usize>> = const {RefCell::new(Vec::new())};
        static HOLDERS: Cell<[usize; 3]> = const {Cell::new([0;3])};
        static NAMES: Cell<usize> = const {Cell::new(0)};
    }
    extern "C" fn province_modes(_: usize) -> usize {
        MODES.with_borrow_mut(|modes| modes.push(0));
        0
    }
    extern "C" fn mode(_: usize, mode: usize) -> usize {
        MODES.with_borrow_mut(|modes| modes.push(mode));
        0
    }
    extern "C" fn find(id: *const u64) -> usize {
        HOLDERS.get().get(unsafe { *id } as usize).copied().unwrap_or(0)
    }
    extern "C" fn playing(_: usize) -> usize {
        1
    }
    extern "C" fn names(_: usize, level: usize, force: usize) -> usize {
        NAMES.set(NAMES.get() + usize::from(level == 7 && force == 1));
        0
    }
    with_time_world(|image, world, context| {
        selection::reset();
        let m = image.memory();
        let idler = m.ptr(world.at() + World::MAP_MANAGER).unwrap();
        let controller = Object::new(0x80);
        m.write(idler + InGameIdler::SELECTION, &controller.at().to_ne_bytes()).unwrap();
        m.write(idler + prepare::IDLER_MAP_MODE_ARG, &0x1au32.to_ne_bytes()).unwrap();
        image
            .function(0x9f2e80, province_modes as *const ())
            .function(0x6ea0b0, mode as *const ())
            .u64(MAP_MANAGER + 0xb8, mode as *const () as u64)
            .u64(MAP_MANAGER + 0x388, playing as *const () as u64)
            .function(MAKE_NAMES.rva(), names as *const ())
            .function(FIND_ID.rva(), find as *const ());
        let app = Object::new(Application::MAP + 8).points_to(Application::MAP, Object::new(0x700).u32(prepare::MAP_NAMES_LEVEL, 7));
        image.u64(APP, app.at() as u64);
        let provinces = Object::new(2 * Province::SIZE).i32(Province::SIZE + Province::ID, 1);
        let map =
            Object::new(Map::PROVINCES + 24).u64(Map::PROVINCES, provinces.at() as u64).u64(Map::PROVINCES + 8, (provinces.at() + 2 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64);
        world.set(World::PROVINCES, &provinces.at().to_ne_bytes());
        let actor = context.viewer.acting_country().unwrap();
        let army = |id, owner| Object::new(0x100).u64(0, m.at(classes::ARMY) as u64).u64(Unit::ID, id).u64(Unit::OWNER, owner);
        let armies = [army(0, actor.0), army(1, actor.0), army(2, 0)];
        HOLDERS.set(armies.each_ref().map(|u| u.at() + Unit::ID_HOLDER));
        let active = Session { world: world.at(), session: 1 };
        *ACTIVE_SESSION.lock().unwrap() = Some(active);
        let dispatch = |units: &[u64], province, changed| {
            let units = units.iter().map(|&id| MapUnitId { kind: MapUnitKind::Army, id }).collect();
            let payload = InputPayload::SyncMapSelection { units, province };
            let ticket = WORLD_EXECUTOR
                .submit(OrderedInput::new(WORLD_EXECUTOR.next_input_serial(), context.session, context.incarnation, context.viewer_serial, payload))
                .unwrap();
            let dispatch = WORLD_EXECUTOR.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!() };
            let mut batch = MovementBatch::default();
            let report = execute_dispatched_input(m, context.root(), task.inputs.pop().unwrap(), 0, &mut batch);
            WORLD_EXECUTOR.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], build: task.build, ..Default::default() });
            assert_eq!(WORLD_EXECUTOR.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
            assert_eq!(batch.selection_changed, changed);
        };
        let id = ProvinceId::new(1);
        dispatch(&[], id, true);
        assert_eq!(MODES.take(), [0]);
        dispatch(&[], id, false);
        assert!(MODES.take().is_empty());
        let list = controller.at() + SELECTION_LIST;
        let count = controller.at() + SELECTION_COUNT;
        let empty = || {
            assert_eq!(m.ptr(list), Ok(0));
            assert_eq!(m.ptr(list + 8), Ok(0));
            assert_eq!(m.i32(count), Ok(0));
        };
        let item = provinces.at() + Province::SIZE + crate::drawing::interaction::PROVINCE_SELECTABLE;
        with_scoped_native_selection(m, idler, || {
            assert_eq!(m.i32(count), Ok(1));
            assert_eq!(m.ptr(list), m.ptr(list + 8));
            assert_eq!(m.ptr(m.ptr(list)?), Ok(item));
            assert_eq!(m.u8(item + 8), Ok(1));
            Ok(())
        })
        .unwrap();
        empty();
        assert_eq!(m.u8(item + 8), Ok(0));
        assert_eq!(NAMES.get(), 1);
        dispatch(&[0, 1, 2, 3], None, true);
        assert_eq!(MODES.take(), [0, 0x10, 0x39, 0x3a, 0x42, 0x4b, 0xc, 0x1a]);
        dispatch(&[0, 1, 2, 3], None, false);
        assert!(MODES.take().is_empty());
        armies[1].set(Unit::SELECTED, &[1]);
        let result: Result<(), String> = with_scoped_native_selection(m, idler, || {
            let head = m.ptr(list)?;
            let tail = m.ptr(list + 8)?;
            assert_eq!(m.i32(count), Ok(2));
            assert_eq!(m.ptr(head), Ok(armies[0].at()));
            assert_eq!(m.ptr(tail), Ok(armies[1].at()));
            assert_eq!(m.ptr(head + 16), Ok(tail));
            assert_eq!(m.ptr(tail + 8), Ok(head));
            assert_eq!(m.u8(armies[0].at() + 8), Ok(1));
            assert_eq!(m.u8(armies[2].at() + 8), Ok(0));
            Err("capture interrupted".into())
        });
        assert_eq!(result.unwrap_err(), "capture interrupted");
        empty();
        assert_eq!(m.u8(armies[0].at() + 8), Ok(0));
        assert_eq!(m.u8(armies[1].at() + 8), Ok(1));
        assert_eq!(NAMES.get(), 2);
        dispatch(&[], None, true);
        assert_eq!(MODES.take(), [0x10, 0x39, 0x3a, 0x42, 0x4b, 0xc, 0x1a]);
        *ACTIVE_SESSION.lock().unwrap() = None;
        selection::reset();
    });
}

#[test]
fn continuing_past_the_end_date_requests_a_new_time_publication() {
    with_time_world(|image, world, context| {
        let m = image.memory();
        let ctx = game::world_context_any(m).unwrap();
        let previous = native_time(m, &ctx, None).unwrap();
        assert!(!previous.permissions.unpause_allowed);
        *LAST_NATIVE_TIME.lock().unwrap() = Some((context.root(), previous));
        let ExplicitAccess::Normal { lease: _lease, .. } = WORLD_EXECUTOR.acquire_normal() else { panic!() };
        LAST_WORLD_STATE_SEQ.store(eu4_harmony_core_native::speed_up::world_state_seq(), Ordering::Release);
        assert!(!native_time_changed(m, context.root()));
        world.set(World::PLAY_ON, &[1]);
        assert!(native_time_changed(m, context.root()));
        finish_native_update(m, false);
        *LAST_NATIVE_TIME.lock().unwrap() = None;
        assert_eq!(WORLD_EXECUTOR.active_context().unwrap().revision, context.revision.next());
    });
}

#[test]
fn dispatched_speed_change_rechecks_the_session_policy() {
    extern "C" fn denied(_: usize) -> usize {
        0
    }
    with_time_world(|image, world, context| {
        image.function(SPEED_POLICY.rva(), denied as *const ());
        extern "C" fn resolve_session(_: usize) -> usize {
            current_sp_session().unwrap().session
        }
        image.function(GameSession::OF_MAP_MANAGER.rva(), resolve_session as *const ());
        let session = Object::new(USE_POLICY + 1).u64(0, image.memory().at(GameSession::CLASS) as u64);
        let active = Session { world: world.at(), session: session.at() };
        *ACTIVE_SESSION.lock().unwrap() = Some(active);
        let m = image.memory();
        let native = World::from_addr(world.at()).unwrap();
        assert!(can_change_speed(m, native, active).unwrap());
        let payload = InputPayload::Command { binding: BindingLifetime::NONE, command: OrderedCommand::ChangeSpeed(SpeedStepDirection::Faster) };
        let ticket =
            WORLD_EXECUTOR.submit(OrderedInput::new(InputSerial::new(1), context.session, context.incarnation, context.viewer_serial, payload)).unwrap();
        let dispatch = WORLD_EXECUTOR.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!() };
        session.set(USE_POLICY, &[1]);
        let report = execute_dispatched_input(m, context.root(), task.inputs.pop().unwrap(), 0, &mut MovementBatch::default());
        WORLD_EXECUTOR.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], build: task.build, ..Default::default() });
        *ACTIVE_SESSION.lock().unwrap() = None;
        assert_eq!(WORLD_EXECUTOR.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Rejected));
        assert_eq!(native.speed(m).unwrap(), 0);
    });
}

fn submit_hover(world: &Executor, ctx: WorldContext) -> Ticket {
    let hover = OrderedHoverInput {
        target: HoverTargetId::new(1),
        binding: world.next_binding_lifetime(),
        intent: IntentSerial::new(1),
        route: HoverRoute::PlayerFallbackOnly,
        hit: HoverHitTarget::MissionEntry { mission: ContentKey::new("test_hover").unwrap(), scripted_fallback: None },
        scope: DemandScope::Viewer,
        modifiers: HeldModifiers::default(),
    };
    world.submit(OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::HoverScript(hover))).unwrap()
}

#[test]
fn oversized_army_and_selectable_lists_preserve_the_live_hover_and_its_publication() {
    use eu4_harmony_core_base::{set_sim_thread, sim_thread, thread_id};
    use eu4_harmony_core_native::objects::{
        campaign::{classes, globals, tag},
        CountryManager, InGameIdler, Map, Province, Regiment, Unit,
    };
    extern "C" fn unlocked(_: usize) -> usize {
        0
    }

    let _guard = crate::drawing::panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let observer = Tag(u64::from(World::OBSERVE) << tag::KIND);
    let manager = Object::new(InGameIdler::PAUSE + 8).u64(0, m.at(MAP_MANAGER) as u64);
    let pause = Object::new(PauseState::MANAGER + 8).u64(PauseState::MANAGER, manager.at() as u64);
    manager.set(InGameIdler::PAUSE, &pause.at().to_le_bytes());
    let countries = Object::new(CountryManager::COUNT + 4).points_to(CountryManager::LIST, Object::new(8));
    let province = Object::new(Province::SIZE).i32(Province::ID, 1);
    let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, province.at() as u64).u64(Map::PROVINCES + 8, (province.at() + Province::SIZE) as u64);
    let regiment = Object::new(Regiment::STRENGTH + 4).i32(Regiment::STRENGTH, 1);
    let army = |id, count| {
        Object::new(0x300)
            .u64(0, m.at(classes::ARMY) as u64)
            .u64(Unit::ID, id)
            .u64(Unit::LOCATION, province.at() as u64)
            .vector(Unit::REGIMENTS, &vec![regiment.at() as u64; count])
    };
    let native = Object::new(World::CLEARING + 1)
        .u64(World::PLAYER, observer.0)
        .u64(World::MAP_MANAGER, manager.at() as u64)
        .u64(World::PROVINCES, province.at() as u64)
        .list(units::SELECTABLES, vec![(army(1, native_commands::movement::MAX_UNITS + 1), false), (army(2, 16_385), false)]);
    use eu4_harmony_core_native::{containers, objects::list};
    let tail = m.ptr(native.at() + units::SELECTABLES + list::TAIL).unwrap();
    let extra = Object::new(containers::MOST * list::NODE_SIZE);
    for i in 1..containers::MOST {
        extra.set((i - 1) * list::NODE_SIZE + list::NEXT, &(extra.at() + i * list::NODE_SIZE).to_le_bytes());
    }
    m.write(tail + list::NEXT, &extra.at().to_le_bytes()).unwrap();
    image
        .u64(WORLD, native.at() as u64)
        .u64(globals::MAP, map.at() as u64)
        .u64(globals::COUNTRY_MANAGER, countries.at() as u64)
        .u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, unlocked as *const () as usize as u64)
        .u64(APP, 0);

    let world = &WORLD_EXECUTOR;
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Observe { session_sender: observer, country_in_view: None }).unwrap();
    let ticket = submit_hover(world, ctx);
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    let root = batch.root;
    let previous = LAST_DATE.lock().unwrap().replace(FormattedDate { root, date: SessionDate::new(0), text: GameText::from_vec(b"1444".to_vec()).unwrap() });
    let sim = sim_thread();
    set_sim_thread(thread_id());
    let completion = execute(m, SimulationWork::OrderedInputs(batch));
    set_sim_thread(sim);
    *LAST_DATE.lock().unwrap() = previous;
    world.complete_simulation(dispatch.token, completion);
    assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
    let lease = world.acquire().unwrap();
    assert!(!lease.publication().map_units_complete());
    let [unit] = lease.publication().map_units() else { panic!() };
    assert_eq!(unit.id.id, 2);
    assert_eq!(unit.sort_key.regiment_count, 16_385);
    let events = world.take_events();
    assert!(events.events().iter().any(|event| matches!(event, PublicationEvent::HoverResolved(h) if h.ticket == ticket && h.root == lease.root())));
    assert!(events.acknowledge());
}

#[test]
fn synchronous_session_replies_pass_a_live_hover_on_the_main_thread() {
    use crate::drawing::{PACING, RANDOM_FORBIDDEN, SESSION_CALLBACK_FN, SESSION_UPDATE};
    use eu4_harmony_core_base::{set_sim_thread, sim_thread, thread_id, MAIN_THREAD};
    use std::cell::Cell;
    thread_local! {
        static ALLOWED: Cell<bool> = const { Cell::new(false) };
    }
    extern "C" fn update(_: usize) -> u8 {
        let m = Memory { base: 0 };
        ALLOWED.set(ready_for_untracked_session_post(&m));
        1
    }
    struct RestoreThreads {
        main: u32,
        sim: u32,
    }
    impl Drop for RestoreThreads {
        fn drop(&mut self) {
            PACING.set_on(false);
            set_sim_thread(self.sim);
            MAIN_THREAD.store(self.main, Ordering::Relaxed);
        }
    }
    let _guard = crate::drawing::panels::test_publication_lock();
    let world = &WORLD_EXECUTOR;
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    let ExplicitAccess::Normal { lease: _lease, .. } = world.acquire_normal() else { panic!() };
    let ticket = submit_hover(world, ctx);
    let image = Image::new();
    image.u64(WORLD, 0).i32(RANDOM_FORBIDDEN, 1).function(SESSION_UPDATE.rva(), update as *const ());
    let session = Object::new(SESSION_CALLBACK_FN + 8);
    let _restore = RestoreThreads { main: MAIN_THREAD.swap(thread_id(), Ordering::Relaxed), sim: sim_thread() };
    set_sim_thread(u32::MAX);
    PACING.set_on(true);
    assert!(on_main() && drawing_on() && !on_sim());
    assert!(!ready_for_untracked_session_post(image.memory()));
    run_session_update(image.memory(), Session { session: session.at(), world: 0 });
    assert!(ALLOWED.get());
    assert!(!ready_for_untracked_session_post(image.memory()));
    assert_eq!(world.ticket_status(ticket).unwrap().delivery, TicketDelivery::Queued);
}

#[test]
fn releasing_a_window_hold_does_not_require_a_readable_native_world() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let world = &WORLD_EXECUTOR;
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    let id = world.reserve_window_hold().unwrap();
    let payload = InputPayload::Pause(PauseInput::ReleaseWindowHold(id));
    let ticket = world.submit(OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
    dispatch_test_inputs(Image::new().memory(), |_| {});
    assert!(!world.has_window_hold(id));
    assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
}

#[test]
fn simulation_replies_precede_inputs_admitted_during_execution() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let world = &WORLD_EXECUTOR;
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    let submit = |serial| {
        let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
        world.submit(OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap()
    };
    submit(1);
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    let next = submit(2);
    let allowed = ready_for_untracked_session_post(&Memory { base: 0 });
    world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
    assert!(!on_main());
    assert!(allowed);
    assert_eq!(world.ticket_status(next).unwrap().delivery, TicketDelivery::Queued);
}

#[test]
fn transport_prompts_use_each_commands_reserved_slot_and_settle_once_without_posting() {
    let actor = Tag(0x0100_0001_0041_5246);
    let army = MapUnitId { kind: MapUnitKind::Army, id: 1 };
    let fleet = MapUnitId { kind: MapUnitKind::Navy, id: 2 };
    let destination = ProvinceId::new(183).unwrap();
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    let binding = world.next_binding_lifetime();
    let inputs = (1..=MAX_INPUT_BATCH_PREFIX)
        .map(|i| {
            let order = UnitMove::Direct { unit: army, shift: true, force_transport: true };
            let command = OrderedCommand::MoveUnits { actor, destination, order };
            OrderedInput::new(InputSerial::new(i as u64), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Command { binding, command })
        })
        .collect();
    let tickets = world.submit_batch(inputs).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    let root = batch.root;
    let input_reports = batch
        .inputs
        .iter()
        .map(|item| {
            movement_prompt(
                root,
                item.ticket,
                WritebackKind::AutoTransportPrompt {
                    ticket: item.ticket,
                    prompt: native_commands::movement::AutoTransportPrompt {
                        text: Default::default(),
                        actor,
                        destination,
                        shift: true,
                        force: true,
                        armies: Box::new([army]),
                        candidate_fleets: Box::new([fleet]),
                    },
                },
            )
        })
        .collect();
    world.complete_simulation(dispatch.token, SimulationCompletion { input_reports, build: batch.build, ..Default::default() });
    let events = world.take_events();
    assert_eq!(events.len(), tickets.len() * 2);
    for (pair, ticket) in events.events().chunks_exact(2).zip(tickets) {
        let PublicationEvent::Writeback(wb) = &pair[0] else { panic!() };
        assert_eq!(wb.root, Some(root));
        assert_eq!(wb.variable_bytes(), 2 * std::mem::size_of::<MapUnitId>());
        assert_eq!(
            wb.kind,
            WritebackKind::AutoTransportPrompt {
                ticket,
                prompt: AutoTransportPrompt {
                    text: Default::default(),
                    actor,
                    destination,
                    shift: true,
                    force: true,
                    armies: Box::new([army]),
                    candidate_fleets: Box::new([fleet])
                }
            }
        );
        let PublicationEvent::Receipt(receipt) = &pair[1] else { panic!() };
        assert_eq!(receipt.ticket, ticket);
        assert_eq!(
            receipt.transition,
            ReceiptTransition::Settled { outcome: TicketOutcome::Executed, postponed_count: 0, applied_revision: None, settled_speed: None }
        );
        assert!(!world.settle_posted_ticket(ticket, TicketOutcome::Executed, None));
    }
}

#[test]
fn native_province_slots_include_the_last_one_based_id() {
    use eu4_harmony_core_native::objects::{campaign::globals, Map};
    use game::Province;
    let image = Image::new();
    let m = image.memory();
    // Only the last slot needs backing memory. Walk the real stride
    // without allocating a half-gigabyte map for this test.
    let last = Object::new(Province::SIZE).i32(Province::ID, 50_000);
    let first = last.at() - 50_000 * Province::SIZE;
    let end = last.at() + Province::SIZE;
    let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, end as u64);
    image.u64(globals::MAP, map.at() as u64);
    let world = Object::new(World::PROVINCES + 8).u64(World::PROVINCES, first as u64);
    let read = || game::province_array(m, World::from_addr(world.at()).unwrap());
    let mut slots = province_slots(read().unwrap());
    assert_eq!(slots.next().unwrap().0.get(), 1);
    let (id, p) = slots.next_back().unwrap();
    assert_eq!(id.get(), 50_000);
    assert_eq!(p.addr(), last.at());
    assert_eq!(p.id(m).unwrap(), 50_000);
    assert_eq!(slots.count(), 49_998);
    map.set(Map::PROVINCES + 8, &((end + Province::SIZE) as u64).to_le_bytes());
    assert!(read().is_err());
}

#[test]
fn active_order_walks_late_slots_and_rejects_unreadable_entries() {
    let image = Image::new();
    let tag = Tag(0x0100_7ffe_0041_5246);
    let c = Object::new(Country::TAG + 8).u64(Country::TAG, tag.0);
    let count = game::MAX_COUNTRY_TAG_SLOTS;
    let list = Object::new(count * 8).u64((count - 1) * 8, c.at() as u64);
    let w = Object::new(World::COUNTRIES_COUNT + 8).u64(World::COUNTRIES, list.at() as u64).i32(World::COUNTRIES_COUNT, count as i32);
    let read = || active_countries(image.memory(), World::from_addr(w.at()).unwrap());
    assert_eq!(read().unwrap(), [tag]);
    list.set(8, &1u64.to_le_bytes());
    assert!(read().is_err());
}

#[test]
fn relations_follow_the_viewer_even_for_subjects_and_in_observe_mode() {
    use game::Province;
    let image = Image::new();
    let m = image.memory();
    let fra = Tag(0x0100_0001_0041_5246);
    let hab = Tag(0x0100_0002_0042_4148);
    let france = Object::new(Country::OPINION_CACHE_END + 8).u64(Country::TAG, fra.0).vector(Country::OPINION_CACHE, &[45 << 32]);
    let austria = Object::new(Country::OPINION_CACHE_END + 8)
        .u64(Country::TAG, hab.0)
        .vector(Country::OPINION_CACHE, &[u64::from(-76i16 as u16) << 16])
        .points_to(Country::OWNED, Object::new(4).i32(0, 1))
        .i32(Country::OWNED_COUNT, 1);
    let countries = Object::new(24).u64(8, france.at() as u64).u64(16, austria.at() as u64);
    let world = Object::new(8);
    let ctx = game::World {
        world: World::from_addr(world.at()).unwrap(),
        date: 0,
        countries: game::CountryTable::from_addr(countries.at()).unwrap(),
        player: game::player::Player::Plays(hab),
    };
    let discovered = Object::new(4).u32(0, 1 << fra.index());
    let provinces = Object::new(2 * Province::SIZE)
        .u8(Province::SIZE + Province::FOGGED, Province::UNDISCOVERED_BIT)
        .i32(Province::SIZE + domain::DISCOVERY + domain::WORD_CAPACITY, 1)
        .i32(Province::SIZE + domain::DISCOVERY + domain::WORD_COUNT, 1)
        .i32(Province::SIZE + domain::DISCOVERY + domain::BIT_COUNT, 3)
        .u64(Province::SIZE + Province::DISCOVERED_BY, discovered.at() as u64);
    let array = game::ProvinceArray { first: provinces.at(), count: 2 };
    let entries = || relations(m, &ctx, &[fra, hab], array, fra).unwrap().entries;
    assert!(entries().is_empty());
    austria.set(Country::OVERLORD, &fra.0.to_le_bytes());
    assert!(entries().is_empty());
    let observe = |in_view| {
        let observe_mode = game::World { player: game::player::Player::Observes { own: Tag(0), in_view }, ..ctx };
        relations(m, &observe_mode, &[fra, hab], array, fra).unwrap().entries
    };
    assert!(observe(Some(hab)).is_empty());
    assert_eq!(observe(None)[0].relation_flags.bits(), RelationFlags::SUBJECT);
    assert_eq!(observe(Some(fra)).len(), 1);
    austria.set(Country::OWNED_COUNT, &0i32.to_le_bytes());
    assert!(observe(None).is_empty());
    austria.set(Country::OWNED_COUNT, &1i32.to_le_bytes());
    austria.set(Country::OVERLORD, &0u64.to_le_bytes());
    discovered.set(0, &(1u32 << hab.index()).to_le_bytes());
    assert_eq!(entries(), [CountryRelationEntry { other: hab, opinion_of_other: 45, other_opinion_of_target: -76, relation_flags: RelationFlags::default() }]);
}

#[test]
fn time_step_and_spending_points_bind_the_fields_they_read() {
    use eu4_harmony_core_native::points::Place;
    let declared = super::super::tests::declared();
    let check = |rva, fields: &[usize]| {
        let point = declared.iter().find(|p| matches!(p.place, Place::Rva(at) if at == rva)).unwrap();
        assert_eq!(point.uses, fields, "missing field at {rva:#x}");
    };
    check(0x815306, &[super::super::IDLER_FRAME_INTERVAL]);
    check(0x814e40, &[IDLER_SELECTED_COUNTRY_PAGE]);
    check(0x5d9927, &[IDLER_COUNTRY_PAGE_VEC_BEGIN, IDLER_COUNTRY_PAGE_VEC_END]);
    check(0x8208e0, &[COUNTRY_PAGE_OPEN_SLOT]);
    check(0x5d988a, &[CMD_TAG]);
    check(0x5d98a7, &[CMD_PERMILLE, CMD_NAVAL_PERMILLE]);
}

#[test]
fn clearing_player_pause_preserves_native_window_holds_until_resume_all() {
    use eu4_harmony_core_native::objects::InGameIdler;
    use std::sync::atomic::AtomicUsize;
    static TOGGLES: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn toggle(state: usize) -> usize {
        TOGGLES.fetch_add(1, Ordering::Relaxed);
        let flag = (state + PauseState::PLAYER_PAUSED) as *mut u8;
        unsafe {
            if *flag != 0 || toggle_window_bytes(state) != 0 {
                *flag = 0;
                *((state + WINDOWS_END) as *mut usize) = *(state as *const usize);
            } else {
                *flag = 1;
            }
        }
        0
    }

    let image = Image::new();
    image.function(game::TOGGLE_PAUSE.rva(), toggle as *const ());
    let m = image.memory();
    let manager = Object::new(InGameIdler::PAUSE + 8).u64(0, m.at(MAP_MANAGER) as u64);
    let state =
        Object::new(PauseState::MANAGER + 8).vector(0, &[0x1234, 0x5678]).u8(PauseState::PLAYER_PAUSED, 1).u64(PauseState::MANAGER, manager.at() as u64);
    manager.set(InGameIdler::PAUSE, &state.at().to_le_bytes());
    let world = Object::new(World::MAP_MANAGER + 8).u64(World::MAP_MANAGER, manager.at() as u64);
    let countries = Object::new(8);
    let ctx = game::World {
        world: World::from_addr(world.at()).unwrap(),
        date: 0,
        countries: game::CountryTable::from_addr(countries.at()).unwrap(),
        player: game::player::Player::Plays(Tag(0x0100_0001_0041_5246)),
    };
    let holds = || [0, 8, 16].map(|offset| m.ptr(state.at() + offset).unwrap());
    let before = holds();
    assert!(before[0] < before[1]);
    apply_native_pause(m, &ctx, PauseInput::SetPlayerPaused(false)).unwrap();
    assert_eq!(m.u8(state.at() + PauseState::PLAYER_PAUSED).unwrap(), 0);
    assert_eq!(holds(), before);
    assert_eq!(TOGGLES.load(Ordering::Relaxed), 0);
    apply_native_pause(m, &ctx, PauseInput::SetPlayerPaused(true)).unwrap();
    assert_eq!(m.u8(state.at() + PauseState::PLAYER_PAUSED).unwrap(), 1);
    assert_eq!(holds(), before);
    apply_native_pause(m, &ctx, PauseInput::SetPlayerPaused(false)).unwrap();
    apply_native_pause(m, &ctx, PauseInput::ResumeAll).unwrap();
    assert_eq!(m.u8(state.at() + PauseState::PLAYER_PAUSED).unwrap(), 0);
    assert_eq!(holds()[0], holds()[1]);
    assert_eq!(TOGGLES.load(Ordering::Relaxed), 2);
}

#[test]
fn only_an_executed_answer_keeps_its_claim_until_removal() {
    use native_commands::{retire_event, EventClaim};
    let storage = Object::new(8);
    let world = World::from_addr(storage.at()).unwrap();
    let pending = QuestionId::new(83);
    let reserve = || EventClaim::reserve(world, pending);
    let track = || {
        let mut entry = TrackedBusTicket::new(Ticket::new(1));
        entry.event_claim = Some(reserve().unwrap());
        entry
    };
    for outcome in [TicketOutcome::Rejected, TicketOutcome::Discarded, TicketOutcome::Revoked] {
        let mut entry = track();
        entry.update(&mut Vec::new(), 1);
        assert!(reserve().is_none());
        entry.settle(outcome, None);
        assert!(reserve().is_some());
    }
    drop(track());
    let old = track();
    retire_event(world, pending);
    let current = track();
    old.settle(TicketOutcome::Revoked, None);
    assert!(reserve().is_none());
    current.settle(TicketOutcome::Executed, None);
    assert!(reserve().is_none());
    retire_event(world, pending);
    assert!(reserve().is_some());
}

#[test]
fn clearing_tracked_tickets_releases_all_buckets() {
    let _guard = crate::drawing::panels::test_publication_lock();
    TRACKED_TICKETS.lock().unwrap().reserve(native_commands::MAX_TRACKED_TICKETS);
    assert!(TRACKED_TICKETS.lock().unwrap().capacity() > MAX_TASK_WRITEBACKS);
    assert!(collect_posted_ticket_updates(None).is_empty());
    assert_eq!(TRACKED_TICKETS.lock().unwrap().capacity(), 0);
    TRACKED_TICKETS.lock().unwrap().reserve(1);
    assert!(TRACKED_TICKETS.lock().unwrap().capacity() > 0);
    clear_tracked_tickets();
    assert_eq!(TRACKED_TICKETS.lock().unwrap().capacity(), 0);
}

#[cfg(feature = "dev")]
#[test]
fn reference_drain_reports_expense_observations_and_capture_peaks_reset_together() {
    let counts = economy::ExpenseHookCounts { observations: 1, ..Default::default() };
    assert!(should_log_summary(QuiesceMode::DrainSession, false, counts));
    assert!(!should_log_summary(QuiesceMode::DrainSession, false, Default::default()));
    assert!(should_log_summary(QuiesceMode::DrainSession, true, Default::default()));
    assert!(should_log_summary(QuiesceMode::Shutdown, false, Default::default()));
    assert!(!should_log_summary(QuiesceMode::SuspendDevice, true, counts));
    let stats = CaptureStats::default();
    stats.record(Duration::from_micros(17), 80);
    stats.record(Duration::from_micros(3), 99);
    assert_eq!(stats.captures.load(Ordering::Relaxed), 2);
    assert_eq!(stats.capture_us.load(Ordering::Relaxed), 17);
    assert_eq!(stats.capture_bytes.load(Ordering::Relaxed), 99);
    stats.reset();
    assert_eq!(stats.captures.load(Ordering::Relaxed), 0);
    assert_eq!(stats.capture_us.load(Ordering::Relaxed), 0);
    assert_eq!(stats.capture_bytes.load(Ordering::Relaxed), 0);
}

#[test]
fn selection_from_parallel_simulation_work_joins_the_same_fifo() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let root = WORLD_EXECUTOR.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let unit = SelectionTarget::Unit(MapUnitId { kind: MapUnitKind::Navy, id: 9 });
    let province = SelectionTarget::Province(ProvinceId::new(7).unwrap());
    arm_sink(Some(root), 3);
    queue_selection(SelectionTarget::Cleared);
    std::thread::spawn(move || queue_selection(unit)).join().unwrap();
    queue_selection(province);
    let expected =
        [SelectionTarget::Cleared, unit, province].map(|target| SimulationWriteback { root: Some(root), kind: WritebackKind::SelectionChanged { target } });
    assert_eq!(take_writebacks(), expected);
}

#[test]
fn spending_uses_the_country_in_view_and_keeps_original_values_in_sequence() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let actor = Tag(0x0100_0001_0041_5246);
    let world = Object::new(World::IN_VIEW + 8).u64(World::PLAYER, 0x0107_0384_0030_304f).u64(World::IN_VIEW, actor.0);
    let cmd = Object::new(0x60).u64(CMD_TAG, 0x0100_0002_0042_4148).i32(CMD_PERMILLE, -5).i32(CMD_NAVAL_PERMILLE, 1042);
    arm_sink(None, 4);
    assert!(writeback(m, world.at(), cmd.at(), Spending::Colonial).is_none());
    cmd.set(CMD_TAG, &actor.0.to_le_bytes());
    for kind in [Spending::Colonial, Spending::RootOutCorruption, Spending::Missionary, Spending::LandNaval] {
        writeback(m, world.at(), cmd.at(), kind).unwrap();
    }
    for value in 0i32..32 {
        cmd.set(CMD_PERMILLE, &value.to_le_bytes());
        writeback(m, world.at(), cmd.at(), Spending::Colonial).unwrap();
    }
    let permille = Permille::new(-5);
    let expected = [
        EconomySliderWriteback::RootOutCorruption { actor, permille },
        EconomySliderWriteback::Missionary { actor, permille },
        EconomySliderWriteback::LandNaval { actor, land: permille, naval: Permille::new(1042) },
        EconomySliderWriteback::Colonial { actor, permille: Permille::new(31) },
    ];
    assert!(take_writebacks().into_iter().map(|w| w.kind).eq(expected.map(WritebackKind::EconomySliders)));
    assert!(take_writebacks().is_empty());

    arm_sink(None, MAX_TASK_WRITEBACKS);
    for (kind, value) in [(Spending::Colonial, 200i32), (Spending::Missionary, 600), (Spending::Colonial, 800)] {
        cmd.set(CMD_PERMILLE, &value.to_le_bytes());
        writeback(m, world.at(), cmd.at(), kind).unwrap();
    }
    let expected = [
        EconomySliderWriteback::Colonial { actor, permille: Permille::new(200) },
        EconomySliderWriteback::Missionary { actor, permille: Permille::new(600) },
        EconomySliderWriteback::Colonial { actor, permille: Permille::new(800) },
    ];
    assert!(take_writebacks().into_iter().map(|w| w.kind).eq(expected.map(WritebackKind::EconomySliders)));

    arm_sink(None, MAX_TASK_WRITEBACKS);
    for value in 0i32..100 {
        cmd.set(CMD_PERMILLE, &value.to_le_bytes());
        writeback(m, world.at(), cmd.at(), Spending::Colonial).unwrap();
    }
    let last = EconomySliderWriteback::Colonial { actor, permille: Permille::new(99) };
    assert!(take_writebacks().into_iter().map(|w| w.kind).eq([WritebackKind::EconomySliders(last)]));
}

#[test]
fn country_page_selection_checks_visibility_and_bounds_the_page_vector() {
    extern "C" fn open(_: usize) -> usize {
        1
    }
    let image = Image::new();
    let m = image.memory();
    let page = Object::new(8).points_to(0, Object::new(0x48).u64(COUNTRY_PAGE_OPEN_SLOT, open as *const () as usize as u64));
    let mut pages = vec![0; CountryPageIndex::COUNT + 1];
    pages[CountryPageIndex::COUNT] = page.at() as u64;
    let idler = Object::new(IDLER_COUNTRY_PAGE_VEC_END + 8).vector(IDLER_COUNTRY_PAGE_VEC_BEGIN, &pages);
    assert_eq!(sample_country_page_selection(m, 0), CountryPageSelection::CLOSED);
    assert_eq!(sample_country_page_selection(m, idler.at()), CountryPageSelection::CLOSED);
    pages[2] = page.at() as u64;
    let idler = Object::new(IDLER_COUNTRY_PAGE_VEC_END + 8).vector(IDLER_COUNTRY_PAGE_VEC_BEGIN, &pages);
    assert_eq!(sample_country_page_selection(m, idler.at()), CountryPageSelection::OPEN_ECONOMY);
    idler.set(IDLER_SELECTED_COUNTRY_PAGE, &(-1i32).to_le_bytes());
    assert_eq!(sample_country_page_selection(m, idler.at()), CountryPageSelection { any_country_page_open: true, selected_page: None });
}

#[test]
fn autosave_stage_decision_matches_vanilla_two_frame_drain_before_saving() {
    // Frame 1 (`DailyTick` raised `+0x588 = 1` with same-day AI commands queued):
    // arm `+0x59c = 1` while keeping `+0x588 = 1` so `0x757ad0` suppresses the next
    // `DailyTick` across one intervening command-drain batch.
    assert_eq!(autosave_stage_decision(false, true, true), AutosaveStageDecision::ArmShowing);
    // An intervening `SimSafePoint` before or after `+0x59c = 1` must not pre-empt
    // that pending command-drain batch.
    assert_eq!(autosave_stage_decision(false, true, false), AutosaveStageDecision::WaitPendingBatch);
    assert_eq!(autosave_stage_decision(true, true, false), AutosaveStageDecision::WaitPendingBatch);
    // Frame 2 (`commands_batch` finished draining the autosave day's AI commands,
    // even if their replies are now queued): clear `+0x588/+0x59c` and save now.
    assert_eq!(autosave_stage_decision(true, true, true), AutosaveStageDecision::ReadyToSave);
    // When no dispatchable commands remain, save immediately from either entry.
    assert_eq!(autosave_stage_decision(false, false, true), AutosaveStageDecision::ReadyToSave);
    assert_eq!(autosave_stage_decision(false, false, false), AutosaveStageDecision::ReadyToSave);
    assert_eq!(autosave_stage_decision(true, false, true), AutosaveStageDecision::ReadyToSave);
    assert_eq!(autosave_stage_decision(true, false, false), AutosaveStageDecision::ReadyToSave);
}
