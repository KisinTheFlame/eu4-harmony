//! The native confirmation owns this form, including the receivers of its
//! fixed list. No live subject, CB or upgrade pointer escapes the publication.
use super::*;
use crate::{
    reconciler::{CheckboxNode, Lookup},
    widgets::WidgetPass,
};
use eu4_harmony_core_domain::foreign::{Command, Interaction, InteractionAction, SubjectOption};
use std::collections::BTreeSet;

const CONFIGURE_LIST: usize = 0x70;

thread_local! {
    static HOSTS: RefCell<BTreeSet<HostWindowId>> = const { RefCell::new(BTreeSet::new()) };
}

pub(super) fn reset() {
    for host in HOSTS.take() {
        tooltips::retire_host(host);
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x13bf23d, "48 8b 07 b2 01 48 8b cf ff 50 70", "Configure the subject interaction list").uses(&[CONFIGURE_LIST]),
        Point::method(classes::LIST_BOX, CONFIGURE_LIST, 0x15305e0, "Configure subject list selection"),
        Point::method(classes::BUTTON, GuiButton::SET_LEFT_CLICK, 0x1593850, "Disable left clicks on subject dialog flags"),
    ]
}

pub(super) struct Form {
    pub(super) actor: Tag,
    subject: Tag,
    actor_name: GameText,
    subject_name: GameText,
    options: Box<[SubjectOption]>,
    initial: GameText,
    selected: Cell<Option<usize>>,
    canvas: RefCell<HostReconciler<usize>>,
}

impl Drop for Form {
    fn drop(&mut self) {
        // The native dialog destroys its list entries. Only retire the
        // published controls and hover text here.
        let canvas = self.canvas.get_mut();
        if let Some((host, _)) = canvas.owner() {
            if HOSTS.with_borrow_mut(|hosts| hosts.remove(&host)) {
                canvas.discard();
            }
        }
    }
}

fn passive_flag(pass: &WidgetPass, flag: widgets::Button) -> Result<()> {
    for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
        pass.set(flag.0, slot, &[flag.0, 0])?;
    }
    Ok(())
}

impl Form {
    fn select(&self, index: usize) {
        if self.options.get(index).is_some_and(|row| row.enabled) {
            self.selected.set((self.selected.get() != Some(index)).then_some(index));
        }
    }

    fn choice(&self) -> Option<&SubjectOption> {
        self.selected.get().and_then(|i| self.options.get(i)).filter(|row| row.enabled)
    }

    fn command(&self) -> Option<&Command> {
        self.choice()?.command.as_ref()
    }

    pub(super) fn accept(&self, root: PublicationRoot) -> std::result::Result<Admission<Vec<BusTicket>>, SubmitRefusal> {
        let command = self.command().ok_or(SubmitRefusal::Expired)?;
        submit(root, [OrderedCommand::Domain { actor: Some(self.actor), command: DomainCommand::Foreign(command.clone()) }])
    }

    fn row(&self, row: &mut Scope<usize>, index: usize) -> Result<()> {
        passive_background(row.widgets(), row.window().addr())?;
        let option = &self.options[index];
        let tip = (&option.tooltip, &option.delayed_tooltip);
        row.field(LabelNode::new(c"info_text", Some(option.name.as_bytes()), tip).row())?;
        // All three native row classes use the viewer's flag.
        let flag = ButtonNode::new(c"country_flag", Click::Inactive, tip).country_button(self.actor).show(Visibility::RowScripted(true));
        row.paint_button(flag, passive_flag)?;
        let click = if option.enabled { Click::Action { enabled: true, intent: index } } else { Click::Decorative { enabled: false } };
        let checked = self.selected.get() == Some(index);
        let mut toggle = CheckboxNode::new(c"interact_button", checked, click, tip);
        toggle.0.lookup = Lookup::Checkbox(checked);
        if !row.checkbox(toggle)? {
            return Err("missing interaction toggle".into());
        }
        Ok(())
    }

    fn display(self: &Rc<Self>, pass: &WidgetPass, idler: IdlerId, dialog: GuiDialog, title: Option<&GameText>) -> Result<()> {
        let mut canvas = self.canvas.try_borrow_mut().map_err(|_| "subject confirmation already updating")?;
        let (host, root) = canvas.owner().ok_or("missing subject confirmation")?;
        let window = host.addr();
        let mut view = canvas.begin_pass(pass, idler)?;
        if let Some(title) = title {
            required_label(&mut view, c"Title", title)?;
            passive_background(pass, window)?;
        }
        for (key, tag, name) in [(c"LeftShield", self.actor, &self.actor_name), (c"RightShield", self.subject, &self.subject_name)] {
            let flag = ButtonNode::new(key, Click::Inactive, name).shield(Some(tag), true).keep_receiver();
            view.paint_button(flag, passive_flag)?;
        }
        view.list_tip(b"list", TipSpec::Empty, |w, list| {
            if w.m.ptr(list.addr())? != w.m.at(classes::LIST_BOX) {
                return Err("invalid subject list".into());
            }
            w.set(list.addr(), CONFIGURE_LIST, &[list.addr(), 1])
        })?
        .ok_or("missing subject interaction list")?;
        // The options are fixed for the lifetime of this confirmation.
        view.list(b"list", b"subject_interaction_entry2", 0..self.options.len(), |row, i| self.row(row, i))?;
        let description = self.choice().map_or(&self.initial, |choice| &choice.description);
        required_label(&mut view, c"Description", description)?;
        let agree = Click::Decorative { enabled: self.command().is_some() };
        if !view.button(ButtonNode::new(c"AgreeButton", agree, TipSpec::Empty))? {
            return Err("missing interaction agreement".into());
        }
        pass.check()?;
        canvas.commit_controls(None, |button, index| {
            let weak = Rc::downgrade(self);
            button.local(move |m, id| {
                let Some(form) = weak.upgrade() else { return Ok(actions::ApplyOutcome::Handled) };
                let current = || idler == id && active_form(m, idler, root, dialog, host);
                if current() {
                    form.select(index);
                    form.display(&WidgetPass::new(m, &current), idler, dialog, None)?;
                    scene_changed();
                }
                Ok(actions::ApplyOutcome::Handled)
            })
        })
    }
}

pub(crate) fn show(
    m: &Memory,
    idler: usize,
    root: PublicationRoot,
    actor_name: &GameText,
    subject: Tag,
    subject_name: &GameText,
    interaction: &Interaction,
) -> Result<()> {
    let InteractionAction::Dialog(options) = &interaction.action else { return Ok(()) };
    let Some(actor) = root.viewer.acting_country() else { return Ok(()) };
    let current = || idler != 0 && idler == gui_idler_addr() && ordered_root().is_some_and(|now| now.same_context(&root));
    if !on_gui_thread() || root.viewer.sender_tag() != actor || !current() || !interaction.can || options.is_empty() {
        return Ok(());
    }
    let pass = WidgetPass::new(m, &current);
    let form = Rc::new(Form {
        actor,
        subject,
        actor_name: actor_name.clone(),
        subject_name: subject_name.clone(),
        options: options.clone(),
        initial: interaction.tip.delayed.clone(),
        selected: Cell::new(None),
        canvas: RefCell::default(),
    });
    game_string::with_string(m, b"SubjectInteractionDialog", |name| {
        gui_queue::construct(
            m,
            idler,
            SIZE,
            |object| {
                let prompt = Prompt::Subject(form.clone());
                let accept = Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt, used: AtomicBool::new(false) }) };
                let mut agree = [0usize; 8];
                agree[7] = std::ptr::from_ref(&accept) as usize;
                let decline = [0usize; 8];
                crate::layout::MAKE.call(m, [object, idler, name, agree.as_ptr() as usize, decline.as_ptr() as usize])
            },
            |object| {
                let dialog = GuiDialog::from_addr(object).ok_or("missing subject dialog")?;
                let window = dialog.window(m)?.ok_or("missing subject interaction window")?.addr();
                let host = HostWindowId::from_addr(window);
                form.canvas.borrow_mut().attach(m, host, root);
                HOSTS.with_borrow_mut(|hosts| hosts.insert(host));
                form.display(&pass, IdlerId::from_addr(idler), dialog, Some(&interaction.name))
            },
        )
    })?;
    scene_changed();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_selected_and_allowed_row_can_be_confirmed() {
        let actor = Tag(1);
        let tag = Tag(2);
        let first = Command::release(actor, tag, false);
        let second = Command::release(actor, tag, true);
        let row = |enabled, command| SubjectOption {
            name: GameText::empty(),
            description: GameText::empty(),
            tooltip: GameText::empty(),
            delayed_tooltip: GameText::empty(),
            enabled,
            command,
        };
        let form = Form {
            actor,
            subject: tag,
            actor_name: GameText::empty(),
            subject_name: GameText::empty(),
            options: Box::new([row(true, Some(first.clone())), row(false, None), row(true, Some(second.clone())), row(true, None)]),
            initial: GameText::empty(),
            selected: Cell::new(None),
            canvas: RefCell::default(),
        };
        assert!(form.command().is_none());
        form.select(0);
        form.select(1);
        form.select(8);
        assert_eq!(form.command(), Some(&first));
        form.select(2);
        assert_eq!(form.command(), Some(&second));
        form.select(2);
        assert!(form.choice().is_none());
        form.select(3);
        assert!(form.choice().is_some() && form.command().is_none());
    }

    #[test]
    fn the_subject_toggle_tracks_selection_and_keeps_the_disabled_explanation() {
        use eu4_harmony_core_native::{
            objects::gui::{checkbox, globals},
            points::register_checked,
            test_image::{Image, Object},
        };
        extern "C" fn no_label(_: usize, _: usize) -> usize {
            0
        }
        extern "C" fn toggle(row: usize, _: usize) -> usize {
            row + 0x800
        }
        extern "C" fn frame(at: usize, sprite: i32) {
            unsafe { *((at + 8) as *mut i32) = sprite };
        }
        extern "C" fn enable(at: usize, allowed: usize) {
            unsafe { *((at + 12) as *mut u8) = allowed as u8 };
        }
        let _guard = test_publication_lock();
        register_checked(&crate::testing::declared());
        let actor = Tag(1);
        let root = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        let image = Image::new();
        let m = image.memory();
        image
            .u64(globals::MANAGER, 1)
            .function(functions::FIND_TEXT.rva(), no_label as *const ())
            .u64(classes::TOGGLE + GuiElement::FRAME, frame as *const () as u64)
            .u64(classes::TOGGLE + GuiElement::ENABLE, enable as *const () as u64);
        let row = Object::new(0xc00)
            .points_to(0, Object::new(0x200).u64(GuiWindow::FIND_CHECKBOX, toggle as *const () as u64))
            .u64(0x800, m.at(classes::TOGGLE) as u64);
        let button = DisplayedObjectId::from_addr(row.at() + 0x800);
        let option = |enabled, reason: &str| SubjectOption {
            name: GameText::empty(),
            description: GameText::empty(),
            tooltip: GameText::empty(),
            delayed_tooltip: GameText::from_bytes(reason).unwrap(),
            enabled,
            command: None,
        };
        let form = Form {
            actor,
            subject: Tag(2),
            actor_name: GameText::empty(),
            subject_name: GameText::empty(),
            options: Box::new([option(true, "available"), option(false, "unavailable")]),
            initial: GameText::empty(),
            selected: Cell::new(None),
            canvas: RefCell::default(),
        };
        let pass = WidgetPass::new(m, &|| true);
        let mut canvas = HostReconciler::default();
        canvas.attach(m, HostWindowId::from_addr(row.at()), root);
        for (index, selected) in [(0, true), (0, false), (1, false)] {
            form.select(index);
            let mut view = canvas.begin_pass(&pass, IdlerId::from_addr(1)).unwrap();
            form.row(&mut view, index).unwrap();
            let option = &form.options[index];
            assert_eq!(m.i32(button.addr() + checkbox::FRAME), Ok(i32::from(selected)));
            assert_eq!(m.i32(button.addr() + 8), Ok(1 + i32::from(selected)));
            assert_eq!(m.u8(button.addr() + 12), Ok(u8::from(option.enabled)));
            assert_eq!(canvas.pending_actions().get(&button), option.enabled.then_some(&index));
            assert_eq!(canvas.pending_tip(button).unwrap().delayed, option.delayed_tooltip);
        }
    }
}
