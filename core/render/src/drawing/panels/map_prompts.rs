//! Confirmations retain owned orders until the last native copy is destroyed.
pub(in crate::drawing) mod colony;
use super::*;
use crate::drawing::gui_queue;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_world::domain::ConfirmPrompt;
use std::sync::atomic::AtomicBool;

const DIALOG: GameFunction<7> = GameFunction::at(0xe42740);
const SIZE: usize = 0x1c0;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(DIALOG,"48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 48 89 4c","construct confirmation with title and description"),
        Point::keep(0xe42833,"b9 c0 01 00 00","confirmation allocation").uses(&[SIZE]),
        Point::keep(0xe42845,"48 8b 84 24 80 00 00 00 48 89 44 24 30 48 89 5c 24 28 40 88 74 24 20 4c 8b cd 4d 8b c6 48 8b 97 00 1e 00 00 e8 d2 fe ff ff 48 8b d8 48 8b d0 48 8b 8f 00 1e 00 00 e8 60 a2 8a ff","dialog construction and popup ownership"),
        Point::keep(0x10a0543,"48 8d bb 38 01 00 00 48 89 7c 24 48 48 89 6f 38 48 8b 4e 38 48 85 c9 74 0c 48 8b 01 48 8b d7 ff 10 48 89 47 38","copy agree function into dialog storage").uses(&[0x38]),
        Point::keep(0x10a0568,"48 8d bb 78 01 00 00 48 89 7c 24 48 48 89 6f 38 48 8b 44 24 60 48 8b 48 38 48 85 c9 74 0c 48 8b 01 48 8b d7 ff 10 48 89 47 38","optional decline function"),
        Point::keep(0x10a0f20,"48 83 ec 28 48 8b 49 38 48 85 c9 74 0b 48 8b 01 48 83 c4 28 48 ff 60 10","invoke callback").uses(&[0x10]),
        Point::keep(0x10a0661,"48 8d bb 38 01 00 00 48 8b 4f 38 48 85 c9 74 14 48 8b 01 48 3b cf 0f 95 c2 ff 50 20","destroy inline callback").uses(&[0x20]),
    ];
    points.extend(colony::points());
    points
}

pub(in crate::drawing) fn submit(
    root: PublicationRoot,
    commands: impl IntoIterator<Item = OrderedCommand>,
) -> std::result::Result<Admission<Vec<BusTicket>>, SubmitRefusal> {
    let bus = world_executor();
    if !uses_ordered_inputs() || !bus.active_context().is_some_and(|ctx| ctx.root().same_context(&root)) {
        return Err(SubmitRefusal::Expired);
    }
    let binding = bus.next_binding_lifetime();
    let inputs: Vec<_> = commands
        .into_iter()
        .take(MAX_ORDERED_INPUTS + 1)
        .map(|command| OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, InputPayload::Command { command, binding }))
        .collect();
    GuiInputs::batch(root, inputs)
}

enum Prompt {
    Mission(MissionCancelPrompt),
    Transport(AutoTransportPrompt),
    Domain { actor: Tag, command: Box<DomainCommand>, after_accept: Option<fn(&Memory, usize)> },
    Colony(colony::Release),
}

impl Prompt {
    fn valid_for(&self, root: PublicationRoot) -> bool {
        let actor = match self {
            Self::Mission(p) => p.actor,
            Self::Transport(p) => p.actor,
            Self::Domain { actor, .. } => *actor,
            Self::Colony(release) => release.actor(),
        };
        root.viewer.sender_tag() == actor && root.viewer.acting_country() == Some(actor)
    }
    fn uses_country_message_dialog(&self) -> bool {
        use eu4_harmony_core_world::domain::governance::{Command, RoyalAction};
        match self {
            Self::Mission(_) | Self::Transport(_) => true,
            Self::Colony(_) => false,
            Self::Domain { command, .. } => match command.as_ref() {
                DomainCommand::Builders(_) | DomainCommand::Governance(Command::Written(_)) => true,
                DomainCommand::Governance(Command::Succession(s)) => s.action() == RoyalAction::Introduce,
                _ => false,
            },
        }
    }
    fn accept(&self, root: PublicationRoot) -> std::result::Result<Admission<Vec<BusTicket>>, SubmitRefusal> {
        if !self.valid_for(root) {
            return Err(SubmitRefusal::Expired);
        }
        match self {
            Self::Domain { actor, command, after_accept } => {
                let admission = submit(root, [OrderedCommand::Domain { actor: Some(*actor), command: (**command).clone() }])?;
                if let Some(close) = after_accept {
                    let idler = gui_idler_addr();
                    if idler != 0 {
                        close(&eu4_harmony_core_native::memory::hooked_memory(), idler);
                    }
                }
                Ok(admission)
            }
            Self::Colony(release) => release.accept(root),
            Self::Mission(p) => submit(root, OrderedCommand::confirmed_mission_move(p)),
            Self::Transport(p) => {
                let Some(order) = ConfirmedTransport::new(&p.armies, &p.candidate_fleets, p.force, p.shift) else { return Err(SubmitRefusal::Expired) };
                submit(root, [OrderedCommand::MoveUnits { actor: p.actor, destination: p.destination, order: UnitMove::AutoTransport(order) }])
            }
        }
    }
}

struct Answer {
    root: PublicationRoot,
    prompt: Prompt,
    used: AtomicBool,
}

// MSVC std::function<void()> copies the implementation into its first
// seven words. Only the native copy lives past the constructor.
#[repr(C)]
#[derive(Clone)]
struct Callback {
    table: &'static Table,
    answer: Arc<Answer>,
}
#[repr(C)]
struct Table {
    copy: unsafe extern "C" fn(*const Callback, *mut Callback) -> *mut Callback,
    relocate: unsafe extern "C" fn(*const Callback, *mut Callback) -> *mut Callback,
    invoke: unsafe extern "C" fn(*const Callback),
    type_info: usize,
    destroy: unsafe extern "C" fn(*mut Callback, u8),
}
const _: () = assert!(size_of::<Callback>() <= 0x38);
#[called_by_game]
unsafe extern "C" fn copy(src: *const Callback, dst: *mut Callback) -> *mut Callback {
    unsafe { dst.write((*src).clone()) };
    dst
}
#[called_by_game]
unsafe extern "C" fn destroy(this: *mut Callback, _heap: u8) {
    unsafe { this.drop_in_place() };
}
#[called_by_game]
unsafe extern "C" fn invoke(this: *const Callback) {
    let answer = unsafe { (*this).answer.clone() };
    if on_gui_thread() && !answer.used.swap(true, Ordering::AcqRel) {
        if let Err(reason) = answer.prompt.accept(answer.root) {
            if reason == SubmitRefusal::Full {
                answer.used.store(false, Ordering::Release);
            }
            eu4_harmony_core_base::log_once!("drawing: map confirmation refused: {reason:?}");
        }
    }
}
static TABLE: Table = Table { copy, relocate: copy, invoke, type_info: 0, destroy };

pub(super) fn present(m: &Memory, idler: usize, root: PublicationRoot, kind: &WritebackKind) -> Result<()> {
    let (prompt, text) = match kind {
        WritebackKind::MissionCancelPrompt(p) => (Prompt::Mission(p.clone()), &p.text),
        WritebackKind::AutoTransportPrompt { prompt, .. } => (Prompt::Transport(prompt.clone()), &prompt.text),
        WritebackKind::HideMissionStatusPanel(kind) => {
            hide_mission_window(m, idler, *kind);
            return Ok(());
        }
        _ => return Ok(()),
    };
    if !prompt.valid_for(root) {
        return Ok(());
    }
    show(m, idler, root, prompt, text)
}

pub(in crate::drawing) fn confirm_domain(
    m: &Memory,
    idler: usize,
    root: PublicationRoot,
    actor: Tag,
    command: DomainCommand,
    text: ConfirmPrompt,
    after_accept: Option<fn(&Memory, usize)>,
) -> Result<()> {
    let prompt = Prompt::Domain { actor, command: Box::new(command), after_accept };
    if !on_gui_thread() || idler == 0 || !prompt.valid_for(root) || !world_executor().active_context().is_some_and(|ctx| ctx.root().same_context(&root)) {
        return Ok(());
    }
    show(m, idler, root, prompt, &text)
}

fn show(m: &Memory, idler: usize, root: PublicationRoot, prompt: Prompt, text: &ConfirmPrompt) -> Result<()> {
    let country_message = prompt.uses_country_message_dialog();
    let callback = Callback { table: &TABLE, answer: Arc::new(Answer { root, prompt, used: AtomicBool::new(false) }) };
    let mut agree = [0usize; 8];
    agree[7] = std::ptr::from_ref(&callback) as usize;
    let decline = [0usize; 8];
    if country_message {
        game_string::with_output(m, |title| {
            game_string::append_checked(m, title, text.title.as_bytes())?;
            game_string::with_output(m, |body| {
                game_string::append_checked(m, body, text.body.as_bytes())?;
                gui_queue::construct(
                    m,
                    idler,
                    SIZE,
                    |object| DIALOG.call(m, [object, idler, title, body, 1, agree.as_ptr() as usize, decline.as_ptr() as usize]),
                    |_| Ok(()),
                )
            })
        })?;
    } else {
        let current = || ordered_root().is_some_and(|now| now.same_context(&root));
        let widgets = crate::drawing::panels::widgets::WidgetPass::new(m, &current);
        game_string::with_string(m, b"DefaultConfirm", |name| {
            gui_queue::construct(
                m,
                idler,
                SIZE,
                |object| gui_queue::MAKE.call(m, [object, idler, name, agree.as_ptr() as usize, decline.as_ptr() as usize]),
                |object| {
                    let window = m.ptr(object + eu4_harmony_core_native::objects::GuiDialog::WINDOW)?;
                    if window == 0 {
                        return Err("missing DefaultConfirm".into());
                    }
                    for (field, value) in [(c"Title", &text.title), (c"Description", &text.body)] {
                        if let Some(label) = widgets.label(window, field)? {
                            widgets.text(label, value.as_bytes())?;
                        }
                    }
                    Ok(())
                },
            )
        })?;
    }
    scene_changed();
    Ok(())
}

fn hide_mission_window(m: &Memory, idler: usize, kind: ArmyMissionKind) -> Option<()> {
    let offset = match kind {
        ArmyMissionKind::RebelHunt => 0x228,
        ArmyMissionKind::CarpetSiege => 0x230,
        ArmyMissionKind::Drilling => return None,
    };
    let ptr = |addr| m.ptr(addr).ok().filter(|&p| p != 0);
    let panel = ptr(idler + 0x5ba0)?;
    let window = ptr(ptr(panel + offset)? + 8)?;
    if m.u8(window + 0xf5).ok()? != 0 {
        let receiver = window + 0x30;
        m.call(m.vslot(receiver, 0x90).ok()?, &[receiver]).ok()?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::{MissionCancelKind, MissionCancelOrder, SimulationCompletion, SimulationWork};
    const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
    const ARMY: MapUnitId = MapUnitId { kind: MapUnitKind::Army, id: 7 };
    const FLEET: MapUnitId = MapUnitId { kind: MapUnitKind::Navy, id: 9 };

    #[test]
    fn domain_dialog_keeps_the_clicked_order_and_only_agreement_submits_it() {
        use eu4_harmony_core_world::domain::development::Command;
        let _guard = test_publication_lock();
        let bus = world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
        let make = |count| {
            let command = Box::new(DomainCommand::Development(Command::Debase(count)));
            let prompt = Prompt::Domain { actor: ACTOR, command, after_accept: None };
            Callback { table: &TABLE, answer: Arc::new(Answer { root, prompt, used: AtomicBool::new(false) }) }
        };
        drop(make(1));
        let agree = make(4);
        let stale = make(2);
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        unsafe {
            (TABLE.invoke)(&agree);
            (TABLE.invoke)(&agree);
        }
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        assert_eq!(batch.inputs.len(), 1);
        assert!(matches!(
            batch.inputs[0].payload,
            InputPayload::Command { command: OrderedCommand::Domain { actor: Some(ACTOR), command: DomainCommand::Development(Command::Debase(4)) }, .. }
        ));
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
        bus.reset_world(true);
        bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        assert_eq!(stale.answer.prompt.accept(root), Err(SubmitRefusal::Expired));
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    }
    #[test]
    fn map_dialog_copy_confirms_once_and_cancels_before_moving() {
        let _guard = test_publication_lock();
        let bus = world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
        let prompt = MissionCancelPrompt {
            text: Default::default(),
            actor: ACTOR,
            destination: ProvinceId::new(4).unwrap(),
            order: MissionCancelOrder::Direct { unit: ARMY, shift: true, force_transport: false },
            kind: MissionCancelKind::CarpetSiege,
            cancel_armies: Box::new([ARMY]),
        };
        let expected: Vec<_> = OrderedCommand::confirmed_mission_move(&prompt).collect();
        let source = Callback { table: &TABLE, answer: Arc::new(Answer { root, prompt: Prompt::Mission(prompt), used: AtomicBool::new(false) }) };
        GuiInputs::fill_for_test(root);
        unsafe { (TABLE.invoke)(&source) };
        assert!(!source.answer.used.load(Ordering::Acquire));
        GuiInputs::retry(&Memory { base: 0 }, 0);
        let slots = bus.saturate_events();
        bus.release_events(1);
        let mut storage = std::mem::MaybeUninit::uninit();
        unsafe {
            let cloned = (TABLE.copy)(&source, storage.as_mut_ptr());
            (TABLE.invoke)(cloned);
            (TABLE.destroy)(cloned, 0);
            (TABLE.invoke)(&source);
        }
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
        bus.release_events(slots - 1);
        bus.device_reset(true);
        GuiInputs::retry(&Memory { base: 0 }, 0);
        GuiInputs::retry(&Memory { base: 0 }, 0);
        assert_eq!(bus.metrics().pending_ordered_inputs, 2);
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        let actual: Vec<_> = batch
            .inputs
            .iter()
            .map(|item| match &item.payload {
                InputPayload::Command { command, .. } => command.clone(),
                _ => panic!(),
            })
            .collect();
        assert_eq!(actual, expected);
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
    }
    #[test]
    fn map_transport_cannot_retarget_an_old_viewer() {
        let _guard = test_publication_lock();
        let bus = world_executor();
        let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
        let prompt = Prompt::Transport(AutoTransportPrompt {
            text: Default::default(),
            actor: ACTOR,
            destination: ProvinceId::new(2).unwrap(),
            shift: false,
            force: true,
            armies: Box::new([ARMY]),
            candidate_fleets: Box::new([FLEET]),
        });
        assert!(prompt.accept(root).is_ok());
        bus.reset_world(true);
        bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
        assert_eq!(prompt.accept(root), Err(SubmitRefusal::Expired));
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    }
}
