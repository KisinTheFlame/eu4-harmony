//! The native confirmation owns this form, including the receivers of its
//! fixed list. No live subject, CB or upgrade pointer escapes the publication.
use super::*;
use crate::drawing::{
    panels::{lists::ManagedList, tooltips, widgets::WidgetPass},
    publication::HoverContent,
};
use eu4_harmony_core_native::objects::{gui::classes, GuiButton, GuiListBox, GuiManager};
use eu4_harmony_core_world::domain::foreign::{Command, Interaction, InteractionAction, SubjectOption};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
};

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
    host: Cell<HostWindowId>,
    options: Box<[SubjectOption]>,
    initial: GameText,
    selected: Cell<Option<usize>>,
    bindings: RefCell<Vec<local_actions::PublishedLocalAction>>,
}

impl Drop for Form {
    fn drop(&mut self) {
        let host = self.host.get();
        if host != HostWindowId::NONE {
            HOSTS.with_borrow_mut(|hosts| {
                hosts.remove(&host);
            });
            tooltips::retire_host(host);
        }
    }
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

    fn display(&self, pass: &WidgetPass, window: usize, rows: &[usize]) -> Result<()> {
        for (i, &row) in rows.iter().enumerate() {
            let toggle = pass.checkbox(row, b"interact_button", self.selected.get() == Some(i))?.ok_or("missing subject choice")?;
            pass.enabled(toggle, self.options[i].enabled)?;
        }
        let description = self.choice().map_or(&self.initial, |choice| &choice.description);
        let label = pass.label(window, c"Description")?.ok_or("missing interaction description")?;
        pass.text(label, description.as_bytes())?;
        let agree = pass.button(window, c"AgreeButton")?.ok_or("missing interaction agreement")?;
        pass.enabled(agree, self.command().is_some())
    }

    fn populate(
        self: &Rc<Self>,
        pass: &WidgetPass,
        idler: usize,
        root: PublicationRoot,
        dialog: GuiDialog,
        window: usize,
        mut tips: BTreeMap<DisplayedObjectId, HoverContent>,
    ) -> Result<()> {
        let host = HostWindowId::from_addr(window);
        self.host.set(host);
        HOSTS.with_borrow_mut(|hosts| {
            hosts.insert(host);
        });
        let manager = GuiManager::current(pass.m)?.ok_or("missing subject GUI manager")?;
        let list = GuiListBox::from_addr(pass.listbox(window, b"list")?).ok_or("missing subject interaction list")?;
        if pass.m.ptr(list.addr())? != pass.m.at(classes::LIST_BOX) {
            return Err("invalid subject list".into());
        }
        pass.set(list.addr(), CONFIGURE_LIST, &[list.addr(), 1])?;
        let keys = (0..self.options.len()).collect::<Vec<_>>();
        let mut view = ManagedList::new(list);
        // The dialog owns the attached rows and destroys them on close.
        let rows: Rc<[usize]> = view.update(pass, manager, b"subject_interaction_entry2", &keys)?.iter().map(|row| row.root.addr()).collect();
        for (index, (&row, option)) in rows.iter().zip(&self.options).enumerate() {
            passive_background(pass, row)?;
            let row_tip = (!option.tooltip.is_empty() || !option.delayed_tooltip.is_empty())
                .then(|| HoverContent::new(option.tooltip.clone(), option.delayed_tooltip.clone()));
            if let Some(label) = pass.row_label(row, c"info_text")? {
                pass.text(label, option.name.as_bytes())?;
                if let Some(tip) = &row_tip {
                    tips.insert(DisplayedObjectId::from_addr(label.0), tip.clone());
                }
            }
            if let Some(flag) = pass.button(row, c"country_flag")? {
                // All three vanilla row classes return the viewer for the flag.
                pass.row_country_shield(idler, row, flag, self.actor, true)?;
                for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
                    pass.set(flag.0, slot, &[flag.0, 0])?;
                }
                if let Some(tip) = &row_tip {
                    tips.insert(DisplayedObjectId::from_addr(flag.0), tip.clone());
                }
            }
            let toggle = pass.checkbox(row, b"interact_button", false)?.ok_or("missing interaction toggle")?;
            if let Some(tip) = row_tip {
                tips.insert(DisplayedObjectId::from_addr(toggle.0), tip);
            }
            if !option.enabled {
                continue;
            }
            let weak = Rc::downgrade(self);
            let rows = rows.clone();
            let receiver = local_actions::register(host, DisplayedObjectId::from_addr(toggle.0), move |m, id| {
                let Some(form) = weak.upgrade() else { return Ok(actions::ApplyOutcome::Handled) };
                let current = || {
                    idler == id.addr()
                        && idler == gui_idler_addr()
                        && ordered_root().is_some_and(|now| now.same_context(&root))
                        && dialog.done(m) == Ok(false)
                        && m.ptr(dialog.addr() + GuiDialog::WINDOW) == Ok(window)
                        && m.u8(window + GuiWindow::DEAD) == Ok(0)
                };
                if current() {
                    form.select(index);
                    form.display(&WidgetPass::new(m, &current), window, &rows)?;
                    scene_changed();
                }
                Ok(actions::ApplyOutcome::Handled)
            })
            .ok_or("subject interaction control capacity")?;
            self.bindings.borrow_mut().push(receiver);
        }
        if !tooltips::publish_window_host(host, root, tips) {
            return Err("subject interaction tooltip capacity".into());
        }
        self.display(pass, window, &rows)
    }
}

pub(in crate::drawing::panels) fn show(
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
        host: Cell::new(HostWindowId::NONE),
        options: options.clone(),
        initial: interaction.tip.delayed.clone(),
        selected: Cell::new(None),
        bindings: RefCell::default(),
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
                gui_queue::MAKE.call(m, [object, idler, name, agree.as_ptr() as usize, decline.as_ptr() as usize])
            },
            |object| {
                let dialog = GuiDialog::from_addr(object).ok_or("missing subject dialog")?;
                let window = dialog.window(m)?.ok_or("missing subject interaction window")?.addr();
                let label = pass.label(window, c"Title")?.ok_or("missing subject dialog title")?;
                pass.text(label, interaction.name.as_bytes())?;
                passive_background(&pass, window)?;
                let mut tips = BTreeMap::new();
                for (key, tag, tip_name) in [(c"LeftShield", actor, actor_name), (c"RightShield", subject, subject_name)] {
                    if let Some(shield) = pass.button_or_shield(window, key)? {
                        pass.country_shield(idler, shield, tag, true)?;
                        for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
                            pass.set(shield.0, slot, &[shield.0, 0])?;
                        }
                        if !tip_name.is_empty() {
                            tips.insert(DisplayedObjectId::from_addr(shield.0), HoverContent::new(tip_name.clone(), GameText::empty()));
                        }
                    }
                }
                form.populate(&pass, idler, root, dialog, window, tips)
            },
        )
    })?;
    scene_changed();
    Ok(())
}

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
        host: Cell::new(HostWindowId::NONE),
        options: Box::new([row(true, Some(first.clone())), row(false, None), row(true, Some(second.clone())), row(true, None)]),
        initial: GameText::empty(),
        selected: Cell::new(None),
        bindings: RefCell::default(),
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
