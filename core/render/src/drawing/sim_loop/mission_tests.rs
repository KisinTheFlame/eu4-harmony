use super::*;
use eu4_harmony_core_native::test_image::{Image, Object};
use eu4_harmony_core_native::{
    game_heap,
    objects::{
        army_rva::FIND_ID,
        campaign::{classes, functions::ROUTE_QUERY, globals},
        list, CountryManager, Map, Unit,
    },
};
use game::{player::Player, CountryTable, Province};
use std::cell::Cell;

thread_local! {
    static SESSION: Cell<usize> = const { Cell::new(0) };
    static UNITS: Cell<[usize; 5]> = const { Cell::new([0; 5]) };
    static COUNT: Cell<i32> = const { Cell::new(1) };
    static STORAGE: Cell<usize> = const { Cell::new(0) };
    static ATTACHED: Cell<usize> = const { Cell::new(0) };
    static FREED: Cell<usize> = const { Cell::new(0) };
}
extern "C" fn post(session: usize, cmd: usize) -> usize {
    native_commands::simulate_local_post(session, cmd);
    1
}
extern "C" fn session(_: usize) -> usize {
    SESSION.get()
}
extern "C" fn find(id: usize) -> usize {
    let id = (Memory { base: 0 }).u64(id).unwrap() as usize;
    UNITS.get()[id] + Unit::ID_HOLDER
}
extern "C" fn kind(task: usize) -> usize {
    (Memory { base: 0 }).u32(task + 8).unwrap() as usize
}
extern "C" fn allowed(_: usize, _: usize) -> usize {
    1
}
extern "C" fn setting(_: usize) -> usize {
    1
}
extern "C" fn drill(_: usize, _: usize, _: usize) -> usize {
    1
}
extern "C" fn load(location: usize, fleet: usize, array: usize) -> usize {
    let m = Memory { base: 0 };
    if fleet != UNITS.get()[2] || m.ptr(fleet + Unit::LOCATION).unwrap() != location {
        return 0;
    }
    m.write(array + 8, &ATTACHED.get().to_le_bytes()).unwrap();
    m.write(array + 16, &COUNT.get().to_le_bytes()).unwrap();
    m.write(array + 20, &COUNT.get().to_le_bytes()).unwrap();
    1
}
extern "C" fn free(data: usize, _: usize) -> usize {
    FREED.set(data);
    0
}

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
const ARMY: MapUnitId = MapUnitId { kind: MapUnitKind::Army, id: 1 };
const FLEET: MapUnitId = MapUnitId { kind: MapUnitKind::Navy, id: 2 };
const CARGO: [MapUnitId; 2] = [MapUnitId { kind: MapUnitKind::Army, id: 4 }, MapUnitId { kind: MapUnitKind::Army, id: 3 }];

fn with_units(test: impl FnOnce(&Image, &game::World, &Object)) {
    let _guard = crate::drawing::panels::test_publication_lock();
    let actor = ACTOR;
    let image = Image::new();
    extern "C" fn empty(_: usize) -> usize {
        0
    }
    for rva in native_commands::movement::prompt_test_functions() {
        image.function(rva, empty as *const ());
    }
    extern "C" fn name(_: usize) -> usize {
        static EMPTY: [usize; 4] = [0, 0, 0, 15];
        EMPTY.as_ptr() as usize
    }
    for class in [classes::ARMY, classes::FLEET] {
        image.u64(class + Unit::DISPLAY_NAME, name as *const () as usize as u64);
    }
    let m = image.memory();
    let provinces = Object::new(Province::SIZE * 3).i32(Province::SIZE + Province::ID, 1).i32(2 * Province::SIZE + Province::ID, 2);
    let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, provinces.at() as u64).u64(Map::PROVINCES + 8, (provinces.at() + 3 * Province::SIZE) as u64);
    let manager = Object::new(8).u64(0, m.at(MAP_MANAGER) as u64);
    let native =
        Object::new(World::CLEARING + 1).u64(World::PLAYER, actor.0).u64(World::MAP_MANAGER, manager.at() as u64).u64(World::PROVINCES, provinces.at() as u64);
    let country = Object::new(Country::UNITS + list::SIZE).u64(Country::TAG, actor.0);
    let table = Object::new(16).u64(8, country.at() as u64);
    let countries = Object::new(CountryManager::LIST + 8).u64(CountryManager::LIST, table.at() as u64);
    image.u64(globals::WORLD, native.at() as u64).u64(globals::COUNTRY_MANAGER, countries.at() as u64).u64(APP, 0);
    let ctx = game::World {
        world: World::from_addr(native.at()).unwrap(),
        countries: CountryTable::from_addr(table.at()).unwrap(),
        date: 0,
        player: Player::Plays(actor),
    };
    let game_session = Object::new(crate::drawing::SESSION_CALLBACK_FN + 8).u64(0, m.at(GameSession::CLASS) as u64).u64(0x58, manager.at() as u64);
    SESSION.set(game_session.at());
    image
        .i32(globals::SPECIAL_COUNTRIES[0], 7)
        .u64(globals::MAP, map.at() as u64)
        .function(GameSession::OF_MAP_MANAGER.rva(), session as *const ())
        .function(FIND_ID.rva(), find as *const ())
        .function(0xd40ce0, drill as *const ())
        .function(0xcfc70, setting as *const ())
        .function(0xd42090, load as *const ())
        .function(game_heap::DELETE.rva(), free as *const ());
    let task = Object::new(16).points_to(0, Object::new(0x58).u64(0x50, kind as *const () as usize as u64));
    let make_unit = |class: usize, id| {
        Object::new(0x300)
            .u64(0, m.at(class) as u64)
            .u64(Unit::ID, id)
            .u64(Unit::OWNER, actor.0)
            .u64(Unit::LOCATION, provinces.at() as u64)
            .u64(0x140, manager.at() as u64)
            .vector(Unit::REGIMENTS, &[1])
    };
    let army = make_unit(classes::ARMY, 1).u64(Unit::TASK, task.at() as u64).u8(0x20d, 1);
    let fleet = make_unit(classes::FLEET, 2);
    let attached = Object::new(8).u64(0, army.at() as u64);
    ATTACHED.set(attached.at());
    let cargo = CARGO.map(|id| make_unit(classes::ARMY, id.id).u64(Unit::FLEET, fleet.at() as u64));
    UNITS.set([0, army.at(), fleet.at(), cargo[1].at(), cargo[0].at()]);
    let _fleet = fleet.list(Unit::ABOARD, cargo.into_iter().map(|unit| (unit, false)).collect());
    let _country = country.list(Country::UNITS, vec![(army, false), (_fleet, false)]);

    struct ActiveSessionGuard(Option<Session>);
    impl Drop for ActiveSessionGuard {
        fn drop(&mut self) {
            *ACTIVE_SESSION.lock().unwrap() = self.0;
        }
    }
    let _active_guard = ActiveSessionGuard(ACTIVE_SESSION.lock().unwrap().replace(Session { session: SESSION.get(), world: ctx.world.addr() }));
    test(&image, &ctx, &task);
}

#[test]
fn mission_prompts_settle_without_posting_and_release_the_native_array() {
    with_units(|image, ctx, task| {
        let m = image.memory();
        allow_fleet_move(image);
        let actor = ACTOR;
        let destination = ProvinceId::new(1).unwrap();
        for (code, expected) in
            [(15, MissionCancelKind::Drilling), (13, MissionCancelKind::RebelHunt), (14, MissionCancelKind::CarpetSiege), (15, MissionCancelKind::DrillingLoad)]
        {
            let loading = expected == MissionCancelKind::DrillingLoad;
            let unit = if loading { FLEET } else { ARMY };

            task.set(8, &i32::to_le_bytes(code));
            let world = Executor::new();
            let context = world.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
            let order = UnitMove::Direct { unit, shift: true, force_transport: true };
            let command = OrderedCommand::MoveUnits { actor, destination, order };
            let payload = InputPayload::Command { binding: world.next_binding_lifetime(), command };
            let ticket = world.submit(OrderedInput::new(InputSerial::new(1), context.session, context.incarnation, context.viewer_serial, payload)).unwrap();
            let dispatch = world.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(mut batch) = dispatch.work else { panic!() };
            let InputPayload::Command { command, .. } = batch.inputs.pop().unwrap().payload else { panic!() };
            let mut tracked = TrackedBusTicket::new(ticket);
            let Some(CommandResult::Prompt(kind)) = post_command(m, ctx, command, &mut tracked, &mut MovementBatch::default()) else {
                panic!("expected {expected:?}")
            };
            let report = movement_prompt(batch.root, ticket, kind);
            world.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], build: batch.build, ..Default::default() });
            let events = world.take_events();
            let [PublicationEvent::Writeback(wb), PublicationEvent::Receipt(receipt)] = events.events() else { panic!() };
            assert_eq!(
                wb.kind,
                WritebackKind::MissionCancelPrompt(MissionCancelPrompt {
                    text: eu4_harmony_core_domain::ConfirmPrompt::country_message(GameText::empty(), GameText::empty()),
                    actor,
                    destination,
                    order: MissionCancelOrder::Direct { unit, shift: true, force_transport: true },
                    kind: expected,
                    cancel_armies: Box::new([ARMY]),
                })
            );
            assert_eq!(receipt.ticket, ticket);
            assert_eq!(
                receipt.transition,
                ReceiptTransition::Settled { outcome: TicketOutcome::Executed, postponed_count: 0, applied_revision: None, settled_speed: None }
            );
            assert!(!world.settle_posted_ticket(ticket, TicketOutcome::Executed, None));
            assert_eq!(world.metrics().event_variable_bytes, size_of::<MapUnitId>());
            assert!(events.acknowledge());
            assert_eq!(world.metrics().event_variable_bytes, 0);
        }

        assert_eq!(FREED.get(), ATTACHED.get());
    });
}

fn send(image: &Image, ctx: &game::World, batch: &mut MovementBatch, command: OrderedCommand) -> Option<CommandResult> {
    let mut tracked = TrackedBusTicket::new(Ticket::new(1));
    post_command(image.memory(), ctx, command, &mut tracked, batch)
}

fn move_order(order: UnitMove) -> OrderedCommand {
    OrderedCommand::MoveUnits { actor: ACTOR, destination: ProvinceId::new(1).unwrap(), order }
}

#[test]
fn changed_mission_rejects_the_old_cancellation_and_asks_again() {
    with_units(|image, ctx, task| {
        task.set(8, &15i32.to_le_bytes());
        let command = move_order(UnitMove::Direct { unit: ARMY, shift: false, force_transport: false });
        let Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt))) = send(image, ctx, &mut MovementBatch::default(), command) else {
            panic!()
        };
        assert_eq!(prompt.kind, MissionCancelKind::Drilling);
        task.set(8, &13i32.to_le_bytes());
        let mut batch = MovementBatch::default();
        let mut commands = OrderedCommand::confirmed_mission_move(&prompt);
        assert!(send(image, ctx, &mut batch, commands.next().unwrap()).is_none());
        assert!(batch.posted_cancellations.is_empty());
        let Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(next))) = send(image, ctx, &mut batch, commands.next().unwrap()) else { panic!() };
        assert_eq!(next.kind, MissionCancelKind::RebelHunt);
    });
}

fn allow_fleet_move(image: &Image) {
    allow_unloading(image);
    image.function(0xa1d2d0, allowed as *const ()).function(0xd446c0, allowed as *const ());
}

fn allow_unloading(image: &Image) {
    extern "C" fn zero(_: usize) -> usize {
        0
    }
    extern "C" fn no(_: usize, _: usize) -> usize {
        0
    }
    extern "C" fn no_route(_: usize, _: usize, _: usize, _: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
        0
    }
    extern "C" fn allocate(_: usize) -> usize {
        STORAGE.get()
    }
    extern "C" fn construct(cmd: usize, unit: usize, _: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
        (Memory { base: 0 }).write(cmd + 0x50, &unit.to_le_bytes()).unwrap();
        cmd
    }
    image
        .u64(classes::FLEET + Unit::LOCKED_IN_MOVE_SLOT, zero as *const () as usize as u64)
        .function(0xd42850, no as *const ())
        .function(0xd511a0, zero as *const ())
        .function(ROUTE_QUERY.rva(), no_route as *const ())
        .function(0xa1d2d0, no as *const ())
        .function(0x90aee0, allowed as *const ())
        .function(0xd45910, drill as *const ())
        .function(game_heap::NEW.rva(), allocate as *const ())
        .function(0xd674b0, setting as *const ())
        .function(0xd5cd20, construct as *const ())
        .function(0xd5dee0, setting as *const ());
}

#[test]
fn blocked_fleet_confirms_attached_drilling_before_rejecting_the_move() {
    with_units(|image, ctx, task| {
        task.set(8, &15i32.to_le_bytes());
        allow_unloading(image);
        image.function(0xd42850, allowed as *const ());
        let order = UnitMove::Direct { unit: FLEET, shift: true, force_transport: false };
        let direct = move_order(order.clone());
        let cargo = move_order(UnitMove::Unload { fleet: FLEET, army: CARGO[0], shift: true });
        let mut batch = MovementBatch::from_commands([&direct, &cargo].into_iter());
        let Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt))) = send(image, ctx, &mut batch, direct) else { panic!() };
        assert_eq!(prompt.kind, MissionCancelKind::DrillingLoad);
        assert_eq!(&*prompt.cancel_armies, &[ARMY]);
        assert_eq!(prompt.order.moves().next(), Some(order));
        assert!(send(image, ctx, &mut batch, cargo).is_none());

        let storage = Object::new(0xa0);
        STORAGE.set(storage.at());
        image.function(native_commands::SESSION_POST_RAW.rva(), post as *const ());
        let mut confirmed = MovementBatch::default();
        let mut commands = OrderedCommand::confirmed_mission_move(&prompt);
        assert!(matches!(send(image, ctx, &mut confirmed, commands.next().unwrap()), Some(CommandResult::Posted(_))));
        assert!(send(image, ctx, &mut confirmed, commands.next().unwrap()).is_none());
        assert_eq!(native_commands::revoke_session_tickets(GameSession::from_addr(SESSION.get()).unwrap()).len(), 1);
    });
}

#[test]
fn fleet_keeps_confirmation_without_an_eligible_landing_in_the_submission() {
    with_units(|image, ctx, _| {
        allow_unloading(image);
        let direct = move_order(UnitMove::Direct { unit: FLEET, shift: true, force_transport: false });
        let detached = move_order(UnitMove::Unload { fleet: FLEET, army: ARMY, shift: true });
        let other_shift = move_order(UnitMove::Unload { fleet: FLEET, army: CARGO[0], shift: false });
        for submitted in [vec![&direct], vec![&direct, &detached, &other_shift]] {
            let mut batch = MovementBatch::from_commands(submitted.into_iter());
            let Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt))) = send(image, ctx, &mut batch, direct.clone()) else { panic!() };
            assert_eq!(prompt.kind, MissionCancelKind::DrillingLoad);
            assert_eq!(prompt.order, MissionCancelOrder::Direct { unit: FLEET, shift: true, force_transport: false });
        }
    });
}

#[test]
fn unloading_asks_once_then_posts_the_drilling_cancellation_and_each_cargo_move() {
    with_units(|image, ctx, task| {
        task.set(8, &15i32.to_le_bytes());
        allow_unloading(image);
        let unload = |army| move_order(UnitMove::Unload { fleet: FLEET, army, shift: true });
        let direct = move_order(UnitMove::Direct { unit: FLEET, shift: true, force_transport: false });
        let submitted = [direct.clone(), unload(CARGO[1]), unload(CARGO[0])];
        let mut batch = MovementBatch::from_commands(submitted.iter());
        let [None, Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt))), None] = submitted.map(|cmd| send(image, ctx, &mut batch, cmd))
        else {
            panic!()
        };
        assert!(send(image, ctx, &mut batch, direct).is_none());
        assert_eq!(prompt.kind, MissionCancelKind::DrillingLoad);
        assert_eq!(prompt.order, MissionCancelOrder::Unload { fleet: FLEET, armies: Box::new([CARGO[1], CARGO[0]]), shift: true });
        assert_eq!(prompt.variable_bytes(), 3 * size_of::<MapUnitId>());
        let commands = OrderedCommand::confirmed_mission_move(&prompt).collect::<Vec<_>>();
        assert_eq!(
            commands,
            [OrderedCommand::CancelUnitMission { actor: ACTOR, army: ARMY, kind: ArmyMissionKind::Drilling }, unload(CARGO[1]), unload(CARGO[0])]
        );

        // A handoff without an incoming queue push cannot authorize any move.
        let storage = [(); 3].map(|_| Object::new(0xa0));
        STORAGE.set(storage[0].at());
        image.function(native_commands::SESSION_POST_RAW.rva(), allowed as *const ());
        let mut failed = MovementBatch::from_commands(commands.iter());
        assert!(send(image, ctx, &mut failed, commands[0].clone()).is_none());
        assert!(matches!(send(image, ctx, &mut failed, unload(CARGO[0])), Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(_)))));

        image.function(native_commands::SESSION_POST_RAW.rva(), post as *const ());
        let mut confirmed = MovementBatch::from_commands(commands.iter());
        for ((command, raw), id) in commands.into_iter().zip(&storage).zip([ARMY, CARGO[1], CARGO[0]]) {
            STORAGE.set(raw.at());
            let Some(CommandResult::Posted(ticket)) = send(image, ctx, &mut confirmed, command) else { panic!() };
            assert_eq!(native_commands::ticket_object_trace(ticket).unwrap().orig_cmd, raw.at());
            assert_eq!(image.memory().ptr(raw.at() + 0x50).unwrap(), UNITS.get()[id.id as usize]);
        }
        assert_eq!(native_commands::revoke_session_tickets(GameSession::from_addr(SESSION.get()).unwrap()).len(), 3);
    });
}

#[test]
fn unloading_only_confirms_submitted_eligible_cargo_for_the_same_destination_and_shift() {
    with_units(|image, ctx, _| {
        allow_unloading(image);
        let unload = |army, shift| move_order(UnitMove::Unload { fleet: FLEET, army, shift });
        for mut commands in [vec![unload(CARGO[0], true)], vec![unload(CARGO[0], true), unload(ARMY, true), unload(CARGO[1], false)]] {
            let mut batch = MovementBatch::from_commands(commands.iter());
            let Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt))) = send(image, ctx, &mut batch, commands.remove(0)) else { panic!() };
            assert_eq!(prompt.order, MissionCancelOrder::Unload { fleet: FLEET, armies: Box::new([CARGO[0]]), shift: true });
            if !commands.is_empty() {
                assert!(send(image, ctx, &mut batch, commands.remove(0)).is_none());
                let Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(other))) = send(image, ctx, &mut batch, commands.remove(0)) else { panic!() };
                assert_eq!(other.order, MissionCancelOrder::Unload { fleet: FLEET, armies: Box::new([CARGO[1]]), shift: false });
            }
        }
    });
}

#[test]
fn drilling_load_rejects_a_confirmation_larger_than_the_input_queue() {
    with_units(|image, ctx, _| {
        allow_fleet_move(image);
        let command = move_order(UnitMove::Direct { unit: FLEET, shift: false, force_transport: false });
        COUNT.set(MAX_ORDERED_INPUTS as i32);
        assert!(send(image, ctx, &mut MovementBatch::default(), command).is_none());
        assert_eq!(FREED.get(), ATTACHED.get());
        allow_unloading(image);
        let attached = Object::new(MAX_ORDERED_INPUTS * 8);
        for i in 0..MAX_ORDERED_INPUTS - 1 {
            attached.set(8 * i, &UNITS.get()[1].to_le_bytes());
        }
        ATTACHED.set(attached.at());
        let unload = move_order(UnitMove::Unload { fleet: FLEET, army: CARGO[0], shift: true });
        let other = move_order(UnitMove::Unload { fleet: FLEET, army: CARGO[1], shift: true });
        let submitted = [unload.clone(), other];
        COUNT.set(MAX_ORDERED_INPUTS as i32 - 1);
        assert!(send(image, ctx, &mut MovementBatch::from_commands(submitted.iter()), unload.clone()).is_none());
        COUNT.set(MAX_ORDERED_INPUTS as i32 - 2);
        let Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt))) =
            send(image, ctx, &mut MovementBatch::from_commands(submitted.iter()), unload)
        else {
            panic!()
        };
        let world = Executor::new();
        let context = world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        let binding = world.next_binding_lifetime();
        let inputs = OrderedCommand::confirmed_mission_move(&prompt)
            .enumerate()
            .map(|(i, command)| {
                let payload = InputPayload::Command { binding, command };
                OrderedInput::new(InputSerial::new(i as u64 + 1), context.session, context.incarnation, context.viewer_serial, payload)
            })
            .collect();
        let tickets = world.submit_batch(inputs).unwrap();
        assert_eq!(tickets.len(), MAX_ORDERED_INPUTS);
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        assert_eq!(batch.inputs.iter().map(|item| item.ticket).collect::<Vec<_>>(), tickets);
        world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
    });
}

#[test]
fn paused_confirmations_post_one_drilling_toggle_and_both_moves() {
    with_units(|image, _, task| {
        extern "C" fn allocate(_: usize) -> usize {
            let raw = STORAGE.get();
            STORAGE.set(raw + 0x100);
            raw
        }
        task.set(8, &15i32.to_le_bytes());
        allow_fleet_move(image);
        let storage = Object::new(0x400);
        STORAGE.set(storage.at());
        image.function(game_heap::NEW.rva(), allocate as *const ()).function(native_commands::SESSION_POST_RAW.rva(), post as *const ());
        let world = &WORLD_EXECUTOR;
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        let _hold = world.reserve_window_hold().unwrap();
        let binding = world.next_binding_lifetime();
        let prompt = MissionCancelPrompt {
            text: Default::default(),
            actor: ACTOR,
            destination: ProvinceId::new(1).unwrap(),
            order: MissionCancelOrder::Direct { unit: ARMY, shift: true, force_transport: false },
            kind: MissionCancelKind::Drilling,
            cancel_armies: Box::new([ARMY]),
        };
        let submit = |start| {
            let inputs = OrderedCommand::confirmed_mission_move(&prompt)
                .enumerate()
                .map(|(i, command)| {
                    OrderedInput::new(
                        InputSerial::new(start + i as u64),
                        ctx.session,
                        ctx.incarnation,
                        ctx.viewer_serial,
                        InputPayload::Command { binding, command },
                    )
                })
                .collect();
            world.submit_batch(inputs).unwrap()
        };
        let first = submit(1);
        dispatch_test_inputs(image.memory(), |_| {});
        assert!(world.pause_snapshot().is_paused());
        let second = submit(3);
        dispatch_test_inputs(image.memory(), |_| {});
        for ticket in [first[0], first[1], second[1]] {
            assert_eq!(world.ticket_status(ticket).unwrap().delivery, TicketDelivery::Posted { postponed_count: 0 });
        }
        let duplicate = world.ticket_status(second[0]).unwrap();
        assert_eq!(duplicate.delivery, TicketDelivery::RefusedBeforePost);
        assert_eq!(duplicate.outcome, Some(TicketOutcome::Rejected));
        assert_eq!(STORAGE.get(), storage.at() + 0x300);
        assert_eq!(image.memory().u32(storage.at() + 0x44).unwrap(), 0x370a);

        task.set(8, &13i32.to_le_bytes());
        let changed = submit(5);
        dispatch_test_inputs(image.memory(), |_| {});
        assert_eq!(world.ticket_status(changed[1]).unwrap().outcome, Some(TicketOutcome::Executed));
        let events = world.take_events();
        assert!(events.events().iter().any(|event| matches!(
            event,
            PublicationEvent::Writeback(SimulationWriteback {
                kind: WritebackKind::MissionCancelPrompt(MissionCancelPrompt { kind: MissionCancelKind::RebelHunt, .. }),
                ..
            })
        )));
        assert!(events.acknowledge());
        assert_eq!(native_commands::revoke_session_tickets(GameSession::from_addr(SESSION.get()).unwrap()).len(), 3);
        assert_eq!(collect_posted_ticket_updates(None).len(), 3);
        assert!(!MovementBatch::default().cancellation_posted(ACTOR, ARMY, ArmyMissionKind::Drilling));
    });
}

#[test]
fn separate_unload_submissions_in_one_dispatch_prompt_for_their_own_cargo() {
    with_units(|image, _, task| {
        task.set(8, &15i32.to_le_bytes());
        allow_unloading(image);
        let world = &WORLD_EXECUTOR;
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        let binding = world.next_binding_lifetime();
        let submit =
            |serial, payload| world.submit(OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
        let unload = |army, destination| {
            let order = UnitMove::Unload { fleet: FLEET, army, shift: true };
            InputPayload::Command { binding, command: OrderedCommand::MoveUnits { actor: ACTOR, destination: ProvinceId::new(destination).unwrap(), order } }
        };
        for (serial, destination) in [(1, 2), (4, 1)] {
            submit(serial, unload(CARGO[0], 1));
            submit(serial + 1, InputPayload::Pause(PauseInput::SetPlayerPaused(false)));
            submit(serial + 2, unload(CARGO[1], destination));
            dispatch_test_inputs(image.memory(), |prefix| {
                assert_eq!(prefix.inputs.len(), 3);
                assert!(prefix.inputs.windows(2).all(|pair| pair[0].submission_group < pair[1].submission_group));
            });
            let events = world.take_events();
            let prompts: Vec<_> = events
                .events()
                .iter()
                .filter_map(|event| match event {
                    PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::MissionCancelPrompt(prompt), .. }) => Some(prompt),
                    _ => None,
                })
                .collect();
            assert_eq!(prompts.len(), 2);
            for (i, prompt) in prompts.into_iter().enumerate() {
                assert_eq!(prompt.kind, MissionCancelKind::DrillingLoad);
                assert_eq!(prompt.destination, ProvinceId::new([1, destination][i]).unwrap());
                assert_eq!(prompt.order, MissionCancelOrder::Unload { fleet: FLEET, armies: Box::new([CARGO[i]]), shift: true });
                assert_eq!(&*prompt.cancel_armies, &[ARMY]);
            }
            assert!(events.acknowledge());
        }
    });
}

#[test]
fn transport_prompts_follow_submission_groups_and_confirmation_counts_all_regiments() {
    use eu4_harmony_core_native::objects::ProvinceGeometry;
    use native_commands::movement::{SHIP_ROOM, TRANSPORTS};
    thread_local! {
        static SEARCHES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }
    extern "C" fn eligible(_: usize, _: usize, _: usize, _: usize) -> usize {
        1
    }
    extern "C" fn transports(_: usize, out: usize, army: usize) -> usize {
        SEARCHES.with_borrow_mut(|v| v.push(army));
        let start = ATTACHED.get();
        let end = start + if army == UNITS.get()[4] { 16 } else { 8 };
        let m = Memory { base: 0 };
        for (i, ptr) in [start, end, end].into_iter().enumerate() {
            m.write(out + 8 * i, &ptr.to_le_bytes()).unwrap();
        }
        out
    }
    extern "C" fn construct(raw: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
        raw
    }
    extern "C" fn room(_: usize) -> usize {
        2
    }
    with_units(|image, ctx, task| {
        let m = image.memory();
        let province = m.ptr(ctx.world.addr() + World::PROVINCES).unwrap();
        let land = Object::new(0x240).u8(ProvinceGeometry::TERRAIN, ProvinceGeometry::LAND);
        m.write(province + Province::SIZE + Province::GEOMETRY, &land.at().to_le_bytes()).unwrap();
        let unit = |class: usize, id, regiments: &[u64]| {
            Object::new(0x300)
                .u64(0, m.at(class) as u64)
                .u64(Unit::ID, id)
                .u64(Unit::OWNER, ACTOR.0)
                .u64(Unit::LOCATION, province as u64)
                .u64(0x140, ctx.world.addr() as u64)
                .vector(Unit::REGIMENTS, regiments)
        };
        let first = unit(classes::ARMY, 4, &[1, 2]);
        let second = unit(classes::ARMY, 1, &[3]);
        let a = unit(classes::FLEET, 2, &[4]);
        let b = unit(classes::FLEET, 3, &[5]);
        UNITS.set([0, second.at(), a.at(), b.at(), first.at()]);
        let candidates = [a.at(), b.at()];
        ATTACHED.set(candidates.as_ptr() as usize);
        allow_unloading(image);
        image
            .function(0xd45a70, eligible as *const ())
            .function(TRANSPORTS.rva(), transports as *const ())
            .function(0xd59fd0, allowed as *const ())
            .function(SHIP_ROOM.rva(), setting as *const ())
            .function(0xd6c1a0, construct as *const ())
            .function(native_commands::SESSION_POST_RAW.rva(), post as *const ());
        let world = &WORLD_EXECUTOR;
        let context = world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        let binding = world.next_binding_lifetime();
        let input = |n, unit| {
            let command = move_order(UnitMove::Direct { unit, shift: true, force_transport: true });
            OrderedInput::new(InputSerial::new(n), context.session, context.incarnation, context.viewer_serial, InputPayload::Command { binding, command })
        };
        let armies = [CARGO[0], ARMY];
        let fleets = [FLEET, MapUnitId { kind: MapUnitKind::Navy, id: 3 }];
        let together = world.submit_batch(vec![input(1, armies[0]), input(2, armies[1])]).unwrap();
        let one = world.submit(input(3, armies[0])).unwrap();
        let two = world.submit(input(4, armies[1])).unwrap();
        dispatch_test_inputs(m, |_| {});
        let events = world.take_events();
        let prompts: Vec<_> = events
            .events()
            .iter()
            .filter_map(|event| match event {
                PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::AutoTransportPrompt { ticket, prompt }, .. }) => Some((*ticket, prompt)),
                _ => None,
            })
            .collect();
        assert_eq!(prompts.len(), 3);
        for ((ticket, prompt), (expected, group)) in prompts.iter().zip([(together[0], &armies[..]), (one, &armies[..1]), (two, &armies[1..])]) {
            assert_eq!(*ticket, expected);
            assert_eq!(&*prompt.armies, group);
            assert_eq!(world.ticket_status(*ticket).unwrap().outcome, Some(TicketOutcome::Executed));
        }
        assert_eq!(SEARCHES.take(), [first.at(), first.at(), second.at()]);
        let sibling = world.ticket_status(together[1]).unwrap();
        assert_eq!(sibling.delivery, TicketDelivery::RefusedBeforePost);
        assert_eq!(sibling.outcome, Some(TicketOutcome::Rejected));

        let prompt = prompts[0].1;
        assert_eq!(&*prompt.candidate_fleets, &fleets);
        let confirmed = ConfirmedTransport::new(&prompt.armies, &prompt.candidate_fleets, prompt.force, prompt.shift).unwrap();
        assert!(ConfirmedTransport::new(&[armies[0]; 2], &fleets, true, true).is_none());
        assert!(ConfirmedTransport::new(&armies, &[FLEET; 2], true, true).is_none());
        let confirm = || send(image, ctx, &mut MovementBatch::default(), move_order(UnitMove::AutoTransport(confirmed.clone())));
        let storage = Object::new(0x88);
        STORAGE.set(storage.at());
        assert!(confirm().is_none(), "three regiments cannot share two places");
        assert_eq!(SEARCHES.take(), [first.at()]);
        image.function(SHIP_ROOM.rva(), room as *const ());
        second.set(Unit::MOVEMENT_LOCKED, &[1]);
        assert!(confirm().is_none());
        second.set(Unit::MOVEMENT_LOCKED, &[0]);
        assert!(matches!(confirm(), Some(CommandResult::Posted(_))));
        assert_eq!(SEARCHES.take(), [first.at()]);
        assert_eq!(native_commands::revoke_session_tickets(GameSession::from_addr(SESSION.get()).unwrap()).len(), 1);

        assert!(events.acknowledge());

        // The second army is still drilling when the first input runs.
        task.set(8, &15i32.to_le_bytes());
        let country = game::country(m, ctx, ACTOR).unwrap();
        let head = m.ptr(country.addr() + Country::UNITS + list::HEAD).unwrap();
        m.write(head + list::ITEM, &second.at().to_le_bytes()).unwrap();
        second.set(Unit::TASK, &task.at().to_le_bytes());
        second.set(0x20d, &[1]);
        let cancellation = Object::new(0x100);
        STORAGE.set(cancellation.at());
        let command = OrderedCommand::CancelUnitMission { actor: ACTOR, army: ARMY, kind: ArmyMissionKind::Drilling };
        let cancel =
            OrderedInput::new(InputSerial::new(6), context.session, context.incarnation, context.viewer_serial, InputPayload::Command { binding, command });
        let tickets = world.submit_batch(vec![input(5, armies[0]), cancel, input(7, armies[1])]).unwrap();
        dispatch_test_inputs(m, |_| {});
        assert_eq!(world.ticket_status(tickets[1]).unwrap().delivery, TicketDelivery::Posted { postponed_count: 0 });
        assert_eq!(m.u32(cancellation.at() + 0x44).unwrap(), 0x370a);
        assert_eq!(world.ticket_status(tickets[2]).unwrap().delivery, TicketDelivery::RefusedBeforePost);
        let events = world.take_events();
        let mut prompts = events.events().iter().filter_map(|event| match event {
            PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::AutoTransportPrompt { ticket, prompt }, .. }) => Some((*ticket, prompt)),
            _ => None,
        });
        let (ticket, prompt) = prompts.next().unwrap();
        assert_eq!(ticket, tickets[0]);
        assert_eq!(&*prompt.armies, &armies);
        assert!(prompts.next().is_none());
        assert_eq!(native_commands::revoke_session_tickets(GameSession::from_addr(SESSION.get()).unwrap()).len(), 1);
        assert_eq!(collect_posted_ticket_updates(None).len(), 1);
    });
}

#[test]
fn blocked_native_post_replays_between_ordered_inputs_and_reset_destroys_the_rest() {
    thread_local! {
        static DESTROYED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
        static REPLAY: Cell<Option<(usize, u32, bool)>> = const { Cell::new(None) };
    }
    extern "C" fn destroy(cmd: usize, flag: usize) -> usize {
        // A virtual destructor may reenter the executor.
        let _ = WORLD_EXECUTOR.active_context();
        if flag == 1 {
            DESTROYED.with_borrow_mut(|seen| seen.push(cmd));
        }
        0
    }
    extern "C" fn replay(_: usize, cmd: usize) {
        REPLAY.set(Some((cmd, WORLD_EXECUTOR.pause_snapshot().active_window_holds(), on_sim())));
        destroy(cmd, 1);
    }
    with_units(|image, ctx, _| {
        native_commands::set_before_untracked_post(test_ready_for_post);
        native_commands::set_defer_untracked_local_post(defer_untracked_local_post);
        let world = &WORLD_EXECUTOR;
        let context = world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        let old = ACTIVE_SESSION.lock().unwrap().replace(Session { session: SESSION.get(), world: ctx.world.addr() });
        image.function(0x1580370, replay as *const ());
        let vtable = Object::new(8).u64(0, destroy as *const () as usize as u64);
        let command = || Object::new(8).u64(0, vtable.at() as u64);
        let submit = || {
            let op = PauseInput::ReleaseWindowHold(world.reserve_window_hold().unwrap());
            world
                .submit(OrderedInput::new(world.next_input_serial(), context.session, context.incarnation, context.viewer_serial, InputPayload::Pause(op)))
                .unwrap()
        };
        submit();
        let slots = world.saturate_events();
        let cmd = command();
        native_commands::simulate_local_post(SESSION.get(), cmd.at());
        assert!(DESTROYED.with_borrow(Vec::is_empty));
        world.release_events(slots);
        submit();
        assert!(matches!(world.acquire_normal(), ExplicitAccess::Display));
        dispatch_test_inputs(image.memory(), |_| {});
        assert_eq!(REPLAY.take(), Some((cmd.at(), 1, true)));
        assert_eq!(DESTROYED.take(), [cmd.at()]);
        assert!(world.ordered_inputs_drained());
        assert_eq!(world.pause_snapshot().active_window_holds(), 0);

        // Only the GUI owns the first release when the native command arrives.
        use crate::drawing::panels::{Admission, GuiInputs};
        let slots = world.saturate_events();
        let op = PauseInput::ReleaseWindowHold(world.reserve_window_hold().unwrap());
        let input = OrderedInput::new(world.next_input_serial(), context.session, context.incarnation, context.viewer_serial, InputPayload::Pause(op));
        let serial = input.serial;
        assert_eq!(GuiInputs::batch(context.root(), vec![input]), Ok(Admission::Deferred));
        assert_eq!(world.pending_input_count(), 0);
        let later = command();
        native_commands::simulate_local_post(SESSION.get(), later.at());
        assert!(REPLAY.get().is_none());
        world.release_events(slots);
        let last = submit();
        assert!(!world.sim_active());
        GuiInputs::retry(image.memory(), 0);
        dispatch_test_inputs(image.memory(), |batch| {
            assert_eq!(batch.inputs[0].serial, serial);
            assert_eq!(batch.inputs[1].ticket, last);
        });
        assert_eq!(REPLAY.take(), Some((later.at(), 1, true)));
        assert_eq!(DESTROYED.take(), [later.at()]);
        assert_eq!(world.pause_snapshot().active_window_holds(), 0);

        submit();
        use crate::drawing::world::MAX_DEFERRED_NATIVE_POSTS;

        let commands: Vec<_> = (0..=MAX_DEFERRED_NATIVE_POSTS).map(|_| command()).collect();
        for cmd in &commands {
            native_commands::simulate_local_post(SESSION.get(), cmd.at());
        }
        assert_eq!(DESTROYED.take(), [commands[MAX_DEFERRED_NATIVE_POSTS].at()]);
        world.reset_world(true);
        assert_eq!(DESTROYED.take(), commands[..MAX_DEFERRED_NATIVE_POSTS].iter().map(Object::at).collect::<Vec<_>>());
        *ACTIVE_SESSION.lock().unwrap() = old;
    });
}

#[test]
fn native_order_then_ordered_cancellation_then_native_post_precede_the_session_batch() {
    use crate::drawing::{InGameIdler, APP_SESSION, LOCAL_HANDLER_VTABLE, PAUSE_QUERY, RANDOM_FORBIDDEN, SESSION_HANDLER, SESSION_UPDATE};
    use eu4_harmony_core_base::{set_sim_thread, sim_thread, thread_id};
    thread_local! { static TRACE: RefCell<Vec<char>> = const { RefCell::new(Vec::new()) }; }
    extern "C" fn allocate(_: usize) -> usize {
        STORAGE.get()
    }
    extern "C" fn ordered_post(session: usize, cmd: usize) -> usize {
        TRACE.with_borrow_mut(|t| t.push('B'));
        usize::from(native_commands::simulate_local_push(session, cmd))
    }
    extern "C" fn native_post(_: usize, cmd: usize) {
        if native_commands::simulate_local_push(SESSION.get(), cmd) {
            TRACE.with_borrow_mut(|t| t.push(if cmd == STORAGE.get() { 'A' } else { 'C' }));
        }
    }
    extern "C" fn unpaused(_: usize) -> u8 {
        0
    }
    extern "C" fn update(session: usize) -> u8 {
        native_commands::simulate_local_transfer(session);
        TRACE.with_borrow_mut(|t| t.push('U'));
        1
    }
    with_units(|image, ctx, task| {
        native_commands::set_before_untracked_post(test_ready_for_post);
        native_commands::set_defer_untracked_local_post(defer_untracked_local_post);
        task.set(8, &15i32.to_le_bytes());
        allow_fleet_move(image);
        let storage = Object::new(0x100);
        STORAGE.set(storage.at());
        let deferred = Object::new(8);
        let m = image.memory();
        let handler = Object::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        m.write(SESSION.get() + SESSION_HANDLER, &handler.at().to_le_bytes()).unwrap();
        image
            .function(game_heap::NEW.rva(), allocate as *const ())
            .function(native_commands::SESSION_POST_RAW.rva(), ordered_post as *const ())
            .function(0x1580370, native_post as *const ())
            .function(SESSION_UPDATE.rva(), update as *const ())
            .i32(RANDOM_FORBIDDEN, 1);
        let world = &WORLD_EXECUTOR;
        let root = world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        let session = Session { session: SESSION.get(), world: ctx.world.addr() };
        let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.session as u64);
        let idler =
            Object::new(InGameIdler::RETURN.max(InGameIdler::PAUSE) + 8).u64(0, m.at(MAP_MANAGER) as u64).points_to(InGameIdler::PAUSE, Object::new(128));
        m.write(session.world + World::MAP_MANAGER, &idler.at().to_le_bytes()).unwrap();
        extern "C" fn step(_: usize, _: f32) {}
        image.u64(APP, app.at() as u64).function(PAUSE_QUERY.rva(), unpaused as *const ()).function(crate::drawing::TIME_STEP.rva(), step as *const ());
        let old = ACTIVE_SESSION.lock().unwrap().replace(session);
        let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
        TRACE.take();
        native_post(0, storage.at());
        let command = OrderedCommand::CancelUnitMission { actor: ACTOR, army: ARMY, kind: ArmyMissionKind::Drilling };
        let payload = InputPayload::Command { binding: world.next_binding_lifetime(), command };
        // A preallocated serial must not move C ahead of B.
        world.submit(OrderedInput::new(InputSerial::new(u64::MAX), root.session, root.incarnation, root.viewer_serial, payload)).unwrap();
        native_commands::simulate_local_post(session.session, deferred.at());
        let lease = lease.handoff_commands(session).unwrap_err();
        lease.release();
        dispatch_test_inputs(image.memory(), |_| {});
        assert_eq!(TRACE.with_borrow(Clone::clone), ['A', 'B', 'C']);
        // The input batch omitted its build. The incomplete country table
        // also prevents the ensuing pure capture from publishing.
        image.u64(globals::COUNTRY_MANAGER, 0);
        let previous = sim_thread();
        set_sim_thread(thread_id());
        let capture = world.receive_simulation().unwrap();
        let pure = matches!(capture.work, SimulationWork::PureDemand(_));
        let completion = execute(m, capture.work);
        world.complete_simulation(capture.token, completion);
        assert!(pure);
        let dispatch = world.receive_simulation().unwrap();
        let checks_session = matches!(dispatch.work, SimulationWork::TimeStep(ref t) if t.check_session);
        let completion = execute(m, dispatch.work);
        set_sim_thread(previous);
        let ran_session = completion.ran_session;
        world.complete_simulation(dispatch.token, completion);
        assert!(checks_session && ran_session);
        assert_eq!(TRACE.take(), ['A', 'B', 'C', 'U']);
        native_commands::revoke_session_tickets(GameSession::from_addr(SESSION.get()).unwrap());
        collect_posted_ticket_updates(None);
        *ACTIVE_SESSION.lock().unwrap() = old;
    });
}

#[test]
fn native_confirmation_posts_one_cancellation_and_the_move_or_every_landing() {
    extern "C" fn allocate(_: usize) -> usize {
        let raw = STORAGE.get();
        STORAGE.set(raw + 0x100);
        raw
    }
    for fleet in [false, true] {
        with_units(|image, ctx, task| {
            let m = image.memory();
            task.set(8, &15i32.to_le_bytes());
            if fleet {
                allow_unloading(image);
            } else {
                allow_fleet_move(image);
            }
            let storage = Object::new(0x400);
            STORAGE.set(storage.at());
            image.function(game_heap::NEW.rva(), allocate as *const ()).function(native_commands::SESSION_POST_RAW.rva(), post as *const ());
            let world = &WORLD_EXECUTOR;
            world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
            let destination = game::province_array(m, ctx.world).unwrap().get(1).unwrap().addr();
            let callback = Object::new(0x40)
                .u64(8, ACTOR.0)
                .u64(0x10, UNITS.get()[if fleet { 2 } else { 1 }] as u64)
                .u64(0x20, ATTACHED.get() as u64)
                .i32(0x2c, 1)
                .u64(0x30, destination as u64)
                .u8(0x38, 1);
            let stale = Object::new(0x68).u64(0, m.at(0x1d1c588usize) as u64).u32(0x44, 0x3753);
            assert!(intercept_perform_action(m, stale.at()));
            super::super::with_session_execution(|| assert!(intercept_perform_action(m, stale.at())));
            let array = Object::new(0x18).u64(8, callback.at() as u64).i32(0x14, 1);
            let func = Object::new(0x20).u64(0, m.at(0x1ce2a28usize) as u64);
            let addr = confirmation::FuncObjAddr(func.at());
            confirmation::begin_move();
            confirmation::capture(m, array.at()).unwrap();
            confirmation::bind(m, func.at() + 8, array.at());
            let ticket = confirmation::submit(addr).unwrap()[0];
            dispatch_test_inputs(m, |batch| assert!(batch.deferred_native_posts.is_empty()));
            let expected: &[usize] = if fleet { &[1, 4, 3] } else { &[1, 1] };
            assert_eq!(world.ticket_status(ticket).unwrap().delivery, TicketDelivery::Posted { postponed_count: 0 });
            assert_eq!(STORAGE.get(), storage.at() + 0x100 * expected.len());
            assert_eq!(m.u32(storage.at() + 0x44).unwrap(), 0x370a);
            for (i, &unit) in expected.iter().enumerate() {
                assert_eq!(m.ptr(storage.at() + 0x100 * i + 0x50).unwrap(), UNITS.get()[unit]);
            }
            let events = world.take_events();
            assert!(!events.events().iter().any(|e| matches!(e, PublicationEvent::Writeback(_))));
            events.acknowledge();
            assert_eq!(native_commands::revoke_session_tickets(GameSession::from_addr(SESSION.get()).unwrap()).len(), expected.len());
            assert_eq!(collect_posted_ticket_updates(None).len(), 1);
        });
    }
}

#[test]
fn native_confirmation_rejects_a_replacement_at_the_same_address_or_a_changed_mission() {
    with_units(|image, ctx, task| {
        let m = image.memory();
        let world = &WORLD_EXECUTOR;
        world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        let destination = game::province_array(m, ctx.world).unwrap().get(1).unwrap().addr();
        for replacement in [true, false] {
            let army = UNITS.get()[1];
            let callback = Object::new(0x40).u64(8, ACTOR.0).u64(0x10, army as u64).u64(0x20, ATTACHED.get() as u64).i32(0x2c, 1).u64(0x30, destination as u64);
            let array = Object::new(0x18).u64(8, callback.at() as u64).i32(0x14, 1);
            task.set(8, &15i32.to_le_bytes());
            m.write(army + Unit::ID, &ARMY.id.to_le_bytes()).unwrap();
            let func = Object::new(0x20).u64(0, m.at(0x1ce2a28usize) as u64);
            let addr = confirmation::FuncObjAddr(func.at());
            confirmation::begin_move();
            confirmation::capture(m, array.at()).unwrap();
            confirmation::bind(m, func.at() + 8, array.at());
            if replacement {
                m.write(army + Unit::ID, &9u64.to_le_bytes()).unwrap();
            } else {
                task.set(8, &13i32.to_le_bytes());
            }
            let ticket = confirmation::submit(addr).unwrap()[0];
            assert!(confirmation::submit(addr).is_none());
            dispatch_test_inputs(m, |batch| {
                let InputPayload::Command { command: OrderedCommand::ConfirmMissionCancelMove(request), .. } = &batch.inputs[0].payload else { panic!() };
                assert_eq!(request.moving_unit, ARMY);
                assert_eq!(&*request.armies, &[(ARMY, ArmyMissionKind::Drilling)]);
            });
            assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Rejected));
        }
    });
}

#[test]
fn repeated_mission_cancellations_keep_only_one_hide_per_panel() {
    let _guard = crate::drawing::panels::test_publication_lock();
    arm_sink(None, MAX_TASK_WRITEBACKS);
    for _ in 0..32 {
        for kind in [ArmyMissionKind::Drilling, ArmyMissionKind::CarpetSiege, ArmyMissionKind::RebelHunt] {
            writeback::queue_hide(kind);
        }
    }
    assert_eq!(take_writebacks().len(), 2);
}

#[test]
fn transport_prompts_and_posted_cancellations_share_a_ticket_beyond_the_writeback_limit() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    let destination = ProvinceId::new(1).unwrap();
    let count = MAX_TASK_WRITEBACKS + 1;
    let input = || {
        let command = OrderedCommand::ConfirmMissionCancelMove(MissionMoveConfirmation {
            actor: ACTOR,
            moving_unit: ARMY,
            armies: Box::new([(ARMY, ArmyMissionKind::Drilling)]),
            destination,
            shift: false,
        });
        let payload = InputPayload::Command { command, binding: world.next_binding_lifetime() };
        OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)
    };
    // A single movement group may exceed the usual dispatch prefix.
    world.submit_batch((0..count).map(|_| input()).collect()).unwrap();
    world.submit(input()).unwrap();
    let slots = world.saturate_events();
    let available = MAX_TASK_WRITEBACKS + 2 * count;
    world.release_events(available);
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert_eq!(batch.inputs.len(), count);
    let input_reports = batch
        .inputs
        .iter()
        .map(|item| {
            let ticket = item.ticket;
            let prompt = native_commands::movement::AutoTransportPrompt {
                text: Default::default(),
                actor: ACTOR,
                destination,
                shift: false,
                force: false,
                armies: Box::new([ARMY]),
                candidate_fleets: Box::new([FLEET]),
            };
            let writeback = SimulationWriteback { root: Some(batch.root), kind: WritebackKind::AutoTransportPrompt { ticket, prompt } };
            OrderedInputReport::MovementPrompt { ticket, writeback, posted: true }
        })
        .collect();
    world.complete_simulation(dispatch.token, SimulationCompletion { input_reports, build: batch.build, ..Default::default() });
    world.release_events(slots - available);
    let events = world.take_events();
    assert_eq!(events.len(), count * 2);
    assert_eq!(events.events().iter().filter(|e| matches!(e, PublicationEvent::Writeback(_))).count(), count);
    assert!(events.acknowledge());
}

#[test]
fn mission_callbacks_expire_after_returning_to_the_original_viewer() {
    with_mission_callback(|addr| {
        let world = &WORLD_EXECUTOR;
        let initial = world.active_context().unwrap();
        world.switch_viewer(true, Viewer::Observe { session_sender: ACTOR, country_in_view: None }).unwrap();
        let current = world.switch_viewer(true, initial.viewer).unwrap();
        assert_ne!(current.viewer_serial, initial.viewer_serial);
        assert!(confirmation::submit(addr).is_none());
    });
}

fn with_mission_callback(test: impl FnOnce(confirmation::FuncObjAddr)) {
    with_units(|image, ctx, task| {
        let m = image.memory();
        WORLD_EXECUTOR.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        task.set(8, &15i32.to_le_bytes());
        let destination = game::province_array(m, ctx.world).unwrap().get(1).unwrap().addr();
        let entries = Object::new(0x80);
        let array = Object::new(0x18).u64(8, entries.at() as u64);
        confirmation::begin_move();
        for i in 0..2 {
            let offset = i * 0x40;
            entries.set(offset + 8, &ACTOR.0.to_le_bytes());
            entries.set(offset + 0x10, &UNITS.get()[1].to_le_bytes());
            entries.set(offset + 0x20, &ATTACHED.get().to_le_bytes());
            entries.set(offset + 0x2c, &1i32.to_le_bytes());
            entries.set(offset + 0x30, &destination.to_le_bytes());
            array.set(0x14, &(i as i32 + 1).to_le_bytes());
            confirmation::capture(m, array.at()).unwrap();
        }
        let func = Object::new(0x20).u64(0, m.at(0x1ce2a28usize) as u64);
        confirmation::bind(m, func.at() + 8, array.at());
        test(confirmation::FuncObjAddr(func.at()));
    });
}

#[test]
fn full_callback_table_preserves_live_orders_and_reclaims_destroyed_addresses() {
    use confirmation::{clone_callback, destroy, submit, FuncObjAddr};
    with_mission_callback(|src| {
        for i in 1..256 {
            clone_callback(src, FuncObjAddr(i));
        }
        let refused = FuncObjAddr(256);
        clone_callback(src, refused);
        assert!(submit(refused).is_none());
        let reused = FuncObjAddr(1);
        destroy(reused);
        assert!(submit(reused).is_none());
        clone_callback(src, refused);
        assert_eq!(submit(refused).unwrap().len(), 2);
        assert!(submit(refused).is_none());
        destroy(refused);
        clone_callback(src, reused);
        assert_eq!(submit(reused).unwrap().len(), 2);
        assert_eq!(submit(src).unwrap().len(), 2);
    });
}

#[test]
fn mission_confirmation_remains_available_when_the_gui_queue_is_full() {
    use crate::drawing::panels::GuiInputs;
    with_mission_callback(|addr| {
        GuiInputs::fill_for_test(WORLD_EXECUTOR.active_context().unwrap().root());
        assert!(confirmation::submit(addr).is_none());
        GuiInputs::retry(&Memory { base: 0 }, 0);
        assert_eq!(confirmation::submit(addr).unwrap().len(), 2);
        assert!(confirmation::submit(addr).is_none());
    });
}

#[test]
fn a_retained_native_confirmation_survives_callback_destruction_and_posts_once() {
    with_mission_callback(|addr| {
        let bus = &WORLD_EXECUTOR;
        let slots = bus.saturate_events();
        bus.release_events(1);
        assert_eq!(confirmation::submit(addr), Some(Vec::new()));
        assert!(confirmation::submit(addr).is_none());
        confirmation::destroy(addr);
        assert_eq!(bus.pending_input_count(), 0);
        bus.release_events(slots - 1);
        for _ in 0..2 {
            crate::drawing::panels::GuiInputs::retry(&Memory { base: 0 }, 0);
            assert_eq!(bus.pending_input_count(), 2);
        }
    });
}
