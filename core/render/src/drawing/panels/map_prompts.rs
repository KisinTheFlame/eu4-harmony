//! Confirmations retain owned orders until the last native copy is destroyed.
pub(in crate::drawing) mod colony;
pub(super) mod leader;
pub(super) mod subject;
use super::*;
use crate::drawing::gui_queue;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::{GuiButton, GuiDialog, GuiEditBox, GuiWindow};
use eu4_harmony_core_world::domain::provinces::{Action as ProvinceAction, ClientSetup};
use eu4_harmony_core_world::domain::{provinces::Command as ProvinceCommand, ConfirmPrompt};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

const DIALOG: GameFunction<7> = GameFunction::at(0xe42740);
pub(super) const SIZE: usize = 0x1c0;
const AGREE_STORAGE: usize = 0x138;
const FUNCTION_TARGET: usize = 0x38;

// Every confirmation, including colony release and envoy recall, copies
// our agree function into the dialog before 0x10a06c0 builds its window.
// Resolve the two native buttons on first input, once that window exists.
#[derive(Default)]
struct DialogButtons {
    window: usize,
    agree: usize,
    decline: usize,
}

thread_local! {
    static CONFIRMATIONS: RefCell<std::collections::BTreeMap<usize, DialogButtons>> = const { RefCell::new(std::collections::BTreeMap::new()) };
}

pub(super) fn track_agree(storage: usize) {
    CONFIRMATIONS.with_borrow_mut(|dialogs| {
        dialogs.insert(storage, DialogButtons::default());
    });
}

pub(super) fn forget_agree(storage: usize) {
    CONFIRMATIONS.with_borrow_mut(|dialogs| {
        dialogs.remove(&storage);
    });
}

pub(super) fn reset() {
    leader::reset();
    subject::reset();
    CONFIRMATIONS.with_borrow_mut(|dialogs| dialogs.clear());
}

fn owns_live_button(m: &Memory, hit: usize) -> bool {
    CONFIRMATIONS.with_borrow_mut(|dialogs| {
        dialogs.retain(|&storage, buttons| {
            let Some(dialog) = storage.checked_sub(AGREE_STORAGE) else { return false };
            if m.ptr(storage + FUNCTION_TARGET) != Ok(storage) {
                return false;
            }
            let Ok(window) = m.ptr(dialog + GuiDialog::WINDOW) else { return false };
            if window == 0 || m.u8(window + GuiWindow::DEAD) != Ok(0) || m.u8(window + GuiWindow::OPEN).unwrap_or_default() == 0 {
                return false;
            }
            if buttons.window != window {
                buttons.window = window;
                buttons.agree = find_button_direct(m, window, c"AgreeButton").unwrap_or_default();
                buttons.decline = find_button_direct(m, window, c"DeclineButton").unwrap_or_default();
            }
            true
        });
        hit != 0 && dialogs.values().any(|b| b.agree == hit || b.decline == hit)
    })
}

pub(super) fn owns_button(hit: usize) -> bool {
    eu4_harmony_core_native::memory::memory().is_some_and(|m| owns_live_button(m, hit))
}

// Nonmovable windows keep their decorative background outside the button list.
pub(super) fn passive_background(pass: &widgets::WidgetPass, window: usize) -> Result<()> {
    let background = pass.m.ptr(window + GuiWindow::BACKGROUND)?;
    if background != 0 && pass.m.ptr(background)? == pass.m.at(classes::BACKGROUND) {
        for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
            pass.set(background, slot, &[background, 0])?;
        }
    }
    Ok(())
}

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::method(classes::BACKGROUND, GuiButton::SET_LEFT_CLICK, 0x1593850, "Disable left clicks on a nonmovable dialog background"),
        Point::method(classes::BACKGROUND, GuiButton::SET_RIGHT_CLICK, 0x1593860, "Disable right clicks on a nonmovable dialog background"),
        Point::keep(DIALOG,"48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 48 89 4c","construct confirmation with title and description"),
        Point::keep(0xe42833,"b9 c0 01 00 00","confirmation allocation").uses(&[SIZE]),
        Point::keep(0xe42845,"48 8b 84 24 80 00 00 00 48 89 44 24 30 48 89 5c 24 28 40 88 74 24 20 4c 8b cd 4d 8b c6 48 8b 97 00 1e 00 00 e8 d2 fe ff ff 48 8b d8 48 8b d0 48 8b 8f 00 1e 00 00 e8 60 a2 8a ff","dialog construction and popup ownership"),
        Point::keep(0x10a0543,"48 8d bb 38 01 00 00 48 89 7c 24 48 48 89 6f 38 48 8b 4e 38 48 85 c9 74 0c 48 8b 01 48 8b d7 ff 10 48 89 47 38","copy agree function into dialog storage").uses(&[AGREE_STORAGE, FUNCTION_TARGET]),
        Point::keep(0x10a0568,"48 8d bb 78 01 00 00 48 89 7c 24 48 48 89 6f 38 48 8b 44 24 60 48 8b 48 38 48 85 c9 74 0c 48 8b 01 48 8b d7 ff 10 48 89 47 38","optional decline function"),
        Point::keep(0x10a0f20,"48 83 ec 28 48 8b 49 38 48 85 c9 74 0b 48 8b 01 48 83 c4 28 48 ff 60 10","invoke callback").uses(&[0x10]),
        Point::keep(0x10a0661,"48 8d bb 38 01 00 00 48 8b 4f 38 48 85 c9 74 14 48 8b 01 48 3b cf 0f 95 c2 ff 50 20","destroy inline callback").uses(&[0x20]),
    ];
    points.extend(colony::points());
    points.extend(subject::points());
    points.extend(leader::points());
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
    Leader(Rc<leader::Dialog>),
    Mission(MissionCancelPrompt),
    Transport(AutoTransportPrompt),
    Domain { actor: Tag, command: Box<DomainCommand>, declaration: Option<Rc<()>>, after_accept: Option<fn(&Memory, usize)> },
    Colony(colony::Release),
    Subject(Rc<subject::Form>),
    Setup { actor: Tag, command: Box<ProvinceCommand>, object: usize, form: Rc<ClientForm> },
}

impl Prompt {
    fn valid_for(&self, root: PublicationRoot) -> bool {
        let actor = match self {
            Self::Leader(dialog) => dialog.actor,
            Self::Mission(p) => p.actor,
            Self::Transport(p) => p.actor,
            Self::Domain { actor, .. } | Self::Setup { actor, .. } => *actor,
            Self::Colony(release) => release.actor(),
            Self::Subject(form) => form.actor,
        };
        root.viewer.sender_tag() == actor && root.viewer.acting_country() == Some(actor)
    }
    fn uses_country_message_dialog(&self) -> bool {
        use eu4_harmony_core_world::domain::governance::{Command, RoyalAction};
        match self {
            Self::Mission(_) | Self::Transport(_) => true,
            Self::Leader(_) => false,
            Self::Subject(_) => false,
            Self::Colony(_) | Self::Setup { .. } => false,
            Self::Domain { command, .. } => match command.as_ref() {
                DomainCommand::Internal(eu4_harmony_core_world::domain::internal::Command::PickAncestor(_)) => true,
                DomainCommand::Internal(eu4_harmony_core_world::domain::internal::Command::Rebel(order)) => order.uses_country_message_dialog(),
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
            Self::Domain { actor, command, declaration, after_accept } => {
                if let DomainCommand::Dialogs(eu4_harmony_core_world::domain::dialogs::Command::Declare(boxed)) = command.as_ref() {
                    if !declaration.as_ref().is_some_and(|token| dialogs::outgoing::declare::pending(root, &boxed.0, boxed.1.as_ref(), token)) {
                        return Err(SubmitRefusal::Expired);
                    }
                }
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
            Self::Leader(dialog) => dialog.accept(root),
            Self::Subject(form) => form.accept(root),
            Self::Setup { actor, command, object, form } => {
                if !ordered_root().is_some_and(|now| now.same_context(&root)) {
                    return Err(SubmitRefusal::Expired);
                }
                let name = city_name(&eu4_harmony_core_native::hooked_memory(), *object).map_err(|_| SubmitRefusal::Expired)?;
                let selection = form.government.get();
                let named = if command.action == ProvinceAction::TradingCity {
                    command.with_city_name(&name)
                } else {
                    command.with_client_name(&name, selection.kind, selection.local)
                }
                .ok_or(SubmitRefusal::Expired)?;
                submit(root, [OrderedCommand::Domain { actor: Some(*actor), command: DomainCommand::Provinces(named) }])
            }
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
    answer: Rc<Answer>,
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
    track_agree(dst as usize);
    dst
}
#[called_by_game]
unsafe extern "C" fn destroy(this: *mut Callback, _heap: u8) {
    forget_agree(this as usize);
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
    let declaration = if matches!(command, DomainCommand::Dialogs(eu4_harmony_core_world::domain::dialogs::Command::Declare(..))) {
        Some(dialogs::outgoing::declare::reserve().ok_or("declaration confirmation already closed or pending")?)
    } else {
        None
    };
    let prompt = Prompt::Domain { actor, command: Box::new(command), declaration, after_accept };
    if !on_gui_thread() || idler == 0 || !prompt.valid_for(root) || !world_executor().active_context().is_some_and(|ctx| ctx.root().same_context(&root)) {
        return Ok(());
    }
    show(m, idler, root, prompt, &text)
}

fn show(m: &Memory, idler: usize, root: PublicationRoot, prompt: Prompt, text: &ConfirmPrompt) -> Result<()> {
    let country_message = prompt.uses_country_message_dialog();
    let callback = Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt, used: AtomicBool::new(false) }) };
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

fn city_name(m: &Memory, object: usize) -> Result<Vec<u8>> {
    let window = m.ptr(object + GuiDialog::WINDOW)?;
    let at = m.call(m.vslot(window, GuiWindow::FIND_EDIT_BOX)?, &[window, c"client_state_name".as_ptr() as usize])?;
    let edit = GuiEditBox::from_addr(at).ok_or("Missing client state name field")?;
    edit.editor().text().read(m)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Government {
    kind: u32,
    local: bool,
    revolution: bool,
    own: bool,
}

impl Government {
    fn enabled(self, index: usize) -> bool {
        match index {
            0 | 1 => true,
            2 => self.revolution,
            3 => self.kind == 0 && self.own,
            4 => self.kind == 0,
            _ => false,
        }
    }
    fn selected(self, index: usize) -> bool {
        match index {
            0..=2 => self.kind == index as u32,
            3 => self.kind == 0 && !self.local,
            4 => self.kind == 0 && self.local,
            _ => false,
        }
    }
    fn choose(&mut self, index: usize) {
        if self.enabled(index) {
            match index {
                0..=2 => self.kind = index as u32,
                3 | 4 => self.local = index == 4,
                _ => {}
            }
        }
    }
}

struct ClientForm {
    government: std::cell::Cell<Government>,
    bindings: std::cell::RefCell<Vec<local_actions::PublishedLocalAction>>,
}

const OPTIONS: [(&std::ffi::CStr, &std::ffi::CStr); 5] = [
    (c"monarchy_checkbox", c"MonarchyText"),
    (c"republic_checkbox", c"RepublicText"),
    (c"revolution_checkbox", c"RevolutionText"),
    (c"own_dynasty_checkbox", c"OwnDynastyText"),
    (c"local_dynasty_checkbox", c"LocalDynastyText"),
];

impl ClientForm {
    fn display(&self, pass: &widgets::WidgetPass, window: usize, city: bool) -> Result<()> {
        let government = self.government.get();
        for (index, (field, label)) in OPTIONS.iter().enumerate() {
            let visible = !city && (index != 2 || government.revolution);
            if let Some(label) = pass.label(window, label)? {
                pass.scripted(label.0, visible)?;
            }
            if let Some(b) = pass.button(window, field)? {
                pass.scripted(b.0, visible)?;
                if visible {
                    pass.enabled(b, government.enabled(index))?;
                    pass.button_frame(b, 1 + i32::from(government.selected(index)))?;
                }
            }
        }
        Ok(())
    }

    fn bind(self: &Rc<Self>, pass: &widgets::WidgetPass, window: usize, root: PublicationRoot) -> Result<()> {
        for (index, (field, _)) in OPTIONS.iter().enumerate() {
            let Some(button) = pass.button(window, field)? else { continue };
            let weak = Rc::downgrade(self);
            let binding = local_actions::register(HostWindowId::from_addr(window), DisplayedObjectId::from_addr(button.0), move |m, idler| {
                let current = || idler.addr() == gui_idler_addr() && ordered_root().is_some_and(|now| now.same_context(&root));
                let Some(form) = weak.upgrade().filter(|_| current()) else { return Ok(actions::ApplyOutcome::Handled) };
                let mut next = form.government.get();
                next.choose(index);
                form.government.set(next);
                form.display(&widgets::WidgetPass::new(m, &current), window, false)?;
                scene_changed();
                Ok(actions::ApplyOutcome::Handled)
            })
            .ok_or("Client state control capacity")?;
            self.bindings.borrow_mut().push(binding);
        }
        Ok(())
    }
}

pub(super) fn client_state(
    m: &Memory,
    idler: usize,
    root: PublicationRoot,
    actor: Tag,
    command: ProvinceCommand,
    text: &ConfirmPrompt,
    setup: &ClientSetup,
) -> Result<()> {
    let current = || idler == gui_idler_addr() && ordered_root().is_some_and(|now| now.same_context(&root));
    if !on_gui_thread() || idler == 0 || root.viewer.sender_tag() != actor || root.viewer.acting_country() != Some(actor) || !current() {
        return Ok(());
    }
    let pass = widgets::WidgetPass::new(m, &current);
    let city = command.action == ProvinceAction::TradingCity;
    let form = Rc::new(ClientForm {
        government: std::cell::Cell::new(Government {
            kind: 0,
            local: !setup.own_dynasty_available,
            revolution: setup.revolution_available,
            own: setup.own_dynasty_available,
        }),
        bindings: Default::default(),
    });
    game_string::with_string(m, b"ClientStateSetup", |name| {
        gui_queue::construct(
            m,
            idler,
            SIZE,
            |object| {
                let prompt = Prompt::Setup { actor, command: Box::new(command), object, form: form.clone() };
                let accept = Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt, used: AtomicBool::new(false) }) };
                let mut agree = [0usize; 8];
                agree[7] = std::ptr::from_ref(&accept) as usize;
                let decline = [0usize; 8];
                gui_queue::MAKE.call(m, [object, idler, name, agree.as_ptr() as usize, decline.as_ptr() as usize])
            },
            |object| {
                let window = m.ptr(object + GuiDialog::WINDOW)?;
                if window == 0 {
                    return Err("Missing ClientStateSetup".into());
                }
                for (field, value) in [(c"Title", &text.title), (c"Description", &text.body)] {
                    if let Some(label) = pass.label(window, field)? {
                        pass.text(label, value.as_bytes())?;
                    }
                }
                if city {
                    for (name, value) in [(c"GovDescription", &setup.city_government), (c"trading_city_text", &setup.city_description)] {
                        if let Some(label) = pass.label(window, name)? {
                            pass.text(label, value.as_bytes())?;
                        }
                    }
                }
                let at = pass.call(window, GuiWindow::FIND_EDIT_BOX, &[window, c"client_state_name".as_ptr() as usize])?;
                let edit = GuiEditBox::from_addr(at).ok_or("Missing client state name field")?;
                if m.ptr(at)? != m.at(eu4_harmony_core_native::objects::gui::classes::EDIT_BOX) {
                    return Err("Invalid client state name field".into());
                }
                let editor = edit.editor().addr();
                game_string::with_string(m, setup.default_name.as_bytes(), |s| pass.set(editor, provinces::SET_EDITOR_TEXT, &[editor, s]))?;
                provinces::DRAW_NAME.target().call(m, [at])?;
                pass.check()?;
                provinces::CARET.target().call(m, [at])?;
                pass.check()?;
                if !city {
                    form.bind(&pass, window, root)?;
                }
                form.display(&pass, window, city)
            },
        )
    })?;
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
    #[test]
    fn only_live_confirmation_buttons_pass_through_until_reset_or_destruction() {
        use eu4_harmony_core_native::test_image::{Image, Object};

        extern "C" fn find(window: usize, name: *const std::ffi::c_char, out: *mut usize) -> usize {
            let offset = match unsafe { CStr::from_ptr(name) }.to_bytes() {
                b"AgreeButton" => 8,
                b"DeclineButton" => 16,
                _ => return 0,
            };
            unsafe { *out = window + offset };
            1
        }
        let image = Image::new();
        let m = image.memory();
        image.function(BUTTON.rva(), find as *const ());
        let window = Object::new(0x100).points_to(0, Object::new(0x80).u64(0x78, m.at(BUTTON) as u64)).u8(GuiWindow::OPEN, 1);
        let dialog = Object::new(SIZE).u64(GuiDialog::WINDOW, window.at() as u64);
        let storage = dialog.at() + AGREE_STORAGE;
        dialog.set(AGREE_STORAGE + FUNCTION_TARGET, &storage.to_ne_bytes());
        let owns = |offset| owns_live_button(m, window.at() + offset);
        track_agree(storage);
        assert!(owns(8) && owns(16));
        assert!(!owns(24));
        window.set(GuiWindow::OPEN, &[0]);
        assert!(!owns(8));
        window.set(GuiWindow::OPEN, &[1]);
        assert!(!owns(16));
        track_agree(storage);
        window.set(GuiWindow::DEAD, &[1]);
        assert!(!owns(16));
        window.set(GuiWindow::DEAD, &[0]);
        track_agree(storage);
        forget_agree(storage);
        assert!(!owns(8));
        track_agree(storage);
        reset();
        assert!(!owns(16));
    }

    #[test]
    fn government_choices_preserve_the_last_monarchy_and_reject_unavailable_choices() {
        let mut form = Government { kind: 0, local: false, revolution: true, own: true };
        form.choose(4);
        form.choose(2);
        assert!(form.selected(2));
        for index in [3, 4] {
            assert!(!form.enabled(index) && !form.selected(index));
            form.choose(index);
        }
        form.choose(0);
        assert!(form.selected(4));
        form.choose(3);
        assert!(form.selected(3) && !form.selected(4));
        let mut restricted = Government { kind: 0, local: true, revolution: false, own: false };
        restricted.choose(2);
        restricted.choose(3);
        assert!(restricted.selected(0) && restricted.selected(4));
        restricted.choose(1);
        assert!(restricted.selected(1) && !restricted.enabled(4));
    }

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
            let prompt = Prompt::Domain { actor: ACTOR, command, declaration: None, after_accept: None };
            Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt, used: AtomicBool::new(false) }) }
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
        let source = Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt: Prompt::Mission(prompt), used: AtomicBool::new(false) }) };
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
