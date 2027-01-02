//! The native confirmation owns the editor and its callbacks. Only opening
//! the window or asking for a different name registers a publication demand.
use super::*;
use crate::publication::{DemandKey, DemandScope, PureOperation};
use crate::reconciler::IconNode;
pub(crate) use eu4_harmony_core_domain::internal::leader_prompt::Request;
use eu4_harmony_core_domain::internal::{
    self,
    leader_prompt::{Form, Order},
    Query, Snapshot,
};
use eu4_harmony_core_native::points::CheckedCall;
use std::rc::Weak;
use widgets::WidgetPass;

const READ: usize = 0x98;
static FILTER: CheckedCall<1> = CheckedCall::direct(0x144a847, "e8 54 b0 0e 00", "Exclude reserved characters from a leader name");
static DRAW: CheckedCall<1> = CheckedCall::direct(0x144af75, "e8 36 9c 0e 00", "Redraw the leader name");

pub(super) fn points() -> Vec<Point> {
    vec![
        FILTER.point(),
        DRAW.point(),
        Point::keep(0x144a7de, "ff 90 b8 00 00 00", "Find the leader name editor").uses(&[GuiWindow::FIND_EDIT_BOX]),
        Point::keep(0x144af05, "48 81 c1 c8 00 00 00 48 8b 01 ff 90 98 00 00 00", "Read the current leader name").uses(&[GuiEditBox::EDITOR, READ]),
        Point::keep(0x144af59, "48 81 c1 c8 00 00 00 48 8b 01 48 8d 54 24 40 ff 90 80 00 00 00", "Set the generated leader name")
            .uses(&[GuiEditBox::EDITOR, provinces::SET_EDITOR_TEXT]),
    ]
}

static DEMAND: page_demand::PageDemands<()> = page_demand::PageDemands::new();
thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

struct Pending {
    root: PublicationRoot,
    idler: IdlerId,
    actor: Tag,
    request: Request,
    reroll: Option<Weak<Dialog>>,
}

pub(super) fn reset() {
    PENDING.take();
    DEMAND.reset();
}

impl Pending {
    fn start(mut self) -> Result<actions::ApplyOutcome> {
        if !on_gui_thread()
            || self.idler.addr() == 0
            || self.idler.addr() != gui_idler_addr()
            || self.root.viewer.sender_tag() != self.actor
            || self.root.viewer.acting_country() != Some(self.actor)
            || !ordered_root().is_some_and(|now| now.same_context(&self.root))
        {
            return Ok(actions::ApplyOutcome::Handled);
        }
        reset();
        self.request = self.request.at_click(std::time::SystemTime::now());
        let key = DemandKey::new(DemandScope::Viewer, PureOperation::Internal(Query::Leader(self.request)));
        DEMAND.request((), self.root, key).map_err(|e| format!("leader demand refused: {e:?}"))?;
        PENDING.set(Some(self));
        Ok(actions::ApplyOutcome::Rebuild)
    }
}

pub(crate) fn open(idler: IdlerId, root: PublicationRoot, actor: Tag, request: Request) -> Result<actions::ApplyOutcome> {
    Pending { root, idler, actor, request, reroll: None }.start()
}

pub(crate) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    let Some(pending) = PENDING.take() else { return true };
    if idler != pending.idler.addr() || !pending.root.same_context(&lease.root()) || !valid() {
        DEMAND.reset();
        return true;
    }
    let Some(ResolvedDemand::Internal(data)) = DEMAND.read(&(), lease) else {
        if DEMAND.awaiting_publication(&(), lease) {
            PENDING.set(Some(pending));
        } else {
            DEMAND.reset();
        }
        return true;
    };
    DEMAND.reset();
    let Snapshot::Leader(form) = data.as_ref() else { return true };
    if form.order.request() != pending.request {
        return false;
    }
    let pass = WidgetPass::new(m, valid);
    let result = if let Some(weak) = pending.reroll {
        let Some(dialog) = weak.upgrade() else { return true };
        dialog.replace(&pass, pending.idler, form)
    } else {
        show_dialog(&pass, idler, pending.root, pending.actor, form)
    };
    if let Err(error) = result {
        projection::log_domain_failure("leader confirmation", Some(pending.root), error);
        return false;
    }
    scene_changed();
    true
}

pub(super) struct Dialog {
    pub(super) actor: Tag,
    order: RefCell<Order>,
    canvas: RefCell<HostReconciler<()>>,
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.canvas.get_mut().discard();
    }
}

fn editor(w: &WidgetPass, window: usize) -> Result<GuiEditBox> {
    let at = w.call(window, GuiWindow::FIND_EDIT_BOX, &[window, c"leader_name_editbox".as_ptr() as usize])?;
    GuiEditBox::from_addr(at).filter(|_| w.m.ptr(at) == Ok(w.m.at(classes::EDIT_BOX))).ok_or_else(|| "missing leader name editor".into())
}

fn current_name(w: &WidgetPass, window: usize) -> Result<GameText> {
    let at = editor(w, window)?.editor().addr();
    let string = w.call(at, READ, &[at])?;
    GameText::from_vec(game_string::read(w.m, string)?).map_err(|_| "leader name exceeds capacity".into())
}

fn set_name(w: &WidgetPass, edit: GuiEditBox, name: &GameText) -> Result<()> {
    let at = edit.editor().addr();
    game_string::with_string(w.m, name.as_bytes(), |s| w.set(at, provinces::SET_EDITOR_TEXT, &[at, s]))?;
    DRAW.target().call(w.m, [edit.addr()])?;
    w.check()
}

impl Dialog {
    fn live(m: &Memory, window: usize) -> bool {
        m.u8(window + GuiWindow::DEAD) == Ok(0) && m.u8(window + GuiWindow::OPEN).unwrap_or_default() != 0
    }

    fn display(self: &Rc<Self>, w: &WidgetPass, idler: IdlerId, form: &Form, initial: bool) -> Result<()> {
        let mut canvas = self.canvas.borrow_mut();
        let (host, root) = canvas.owner().ok_or("missing leader confirmation")?;
        let window = host.addr();
        let mut view = canvas.begin_pass(w, idler)?;
        view.label(c"Title", &form.title)?;
        view.label(c"Description", &form.description)?;
        let edit = editor(w, window)?;
        let naming = form.order.name.is_some();
        if initial {
            passive_background(w, window)?;
            w.visible(edit.addr(), naming)?;
            view.image(IconNode::new(c"leader_name_editbox_bg", TipSpec::Empty).show(Visibility::Scripted(naming)))?;
            if naming {
                FILTER.target().call(w.m, [edit.addr()])?;
            }
        }
        let visibility = if initial { Visibility::Scripted(naming) } else { Visibility::Keep };
        view.button(ButtonNode::new(c"random_leader_name_button", Click::Bound(()), &form.random_tip).show(visibility))?;
        if let Some(name) = &form.order.name {
            set_name(w, edit, name)?;
            view.element_tip(DisplayedObjectId::from_addr(edit.addr()), &form.name_tip);
            self.order.replace(form.order.clone());
        }
        w.check()?;
        canvas.commit_controls(None, |button, ()| {
            let weak = Rc::downgrade(self);
            button.local(move |m, current_idler| {
                let Some(dialog) = weak.upgrade() else { return Ok(actions::ApplyOutcome::Handled) };
                let current = || current_idler == idler && ordered_root().is_some_and(|now| now.same_context(&root)) && Self::live(m, window);
                if !current() {
                    return Ok(actions::ApplyOutcome::Handled);
                }
                let old = current_name(&WidgetPass::new(m, &current), window)?;
                let request = dialog.order.borrow().request().reroll(old.as_bytes());
                Pending { root, idler, actor: dialog.actor, request, reroll: Some(weak.clone()) }.start()
            })
        })
    }

    fn replace(self: &Rc<Self>, w: &WidgetPass, idler: IdlerId, form: &Form) -> Result<()> {
        let Some((host, _)) = self.canvas.borrow().owner() else { return Ok(()) };
        if form.order.name.is_none() || !Self::live(w.m, host.addr()) {
            return Ok(());
        }
        let current = current_name(w, host.addr())?;
        // Do not overwrite typing that happened after the button press.
        if form.order.request().reroll(current.as_bytes()) != form.order.request() {
            return Ok(());
        }
        self.display(w, idler, form, false)
    }

    pub(super) fn accept(&self, root: PublicationRoot) -> std::result::Result<Admission<Vec<BusTicket>>, SubmitRefusal> {
        let current = || ordered_root().is_some_and(|now| now.same_context(&root));
        if !current() {
            return Err(SubmitRefusal::Expired);
        }
        let mut order = self.order.borrow().clone();
        if order.name.is_some() {
            let m = eu4_harmony_core_native::hooked_memory();
            let (host, _) = self.canvas.try_borrow().ok().and_then(|c| c.owner()).ok_or(SubmitRefusal::Expired)?;
            order.name = Some(current_name(&WidgetPass::new(&m, &current), host.addr()).map_err(|_| SubmitRefusal::Expired)?);
        }
        submit(root, [OrderedCommand::Domain { actor: Some(self.actor), command: DomainCommand::Internal(internal::Command::Leader(order)) }])
    }
}

fn show_dialog(w: &WidgetPass, idler: usize, root: PublicationRoot, actor: Tag, form: &Form) -> Result<()> {
    let dialog = Rc::new(Dialog { actor, order: RefCell::new(form.order.clone()), canvas: RefCell::default() });
    let prompt = Prompt::Leader(dialog.clone());
    let callback = Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt, used: AtomicBool::new(false) }) };
    let mut agree = [0usize; 8];
    agree[7] = std::ptr::from_ref(&callback) as usize;
    let decline = [0usize; 8];
    game_string::with_string(w.m, b"ConfirmAndNameLeaderDialog", |name| {
        gui_queue::construct(
            w.m,
            idler,
            SIZE,
            |object| crate::layout::MAKE.call(w.m, [object, idler, name, agree.as_ptr() as usize, decline.as_ptr() as usize]),
            |object| {
                let window = w.m.ptr(object + GuiDialog::WINDOW)?;
                if window == 0 {
                    return Err("missing leader confirmation".into());
                }
                dialog.canvas.borrow_mut().attach(w.m, HostWindowId::from_addr(window), root);
                dialog.display(w, IdlerId::from_addr(idler), form, true)
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::GuiEditor,
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn the_confirmation_reads_the_editor_at_agreement_and_rejects_replaced_windows() {
        extern "C" fn find(window: usize, key: *const std::ffi::c_char) -> usize {
            if unsafe { CStr::from_ptr(key) } == c"leader_name_editbox" {
                window + 0x200
            } else {
                0
            }
        }
        extern "C" fn read(editor: usize) -> usize {
            editor + GuiEditor::TEXT
        }
        let _guard = test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        let text = 0x200 + GuiEditBox::EDITOR + GuiEditor::TEXT;
        let window = Object::new(0x600)
            .points_to(0, Object::new(0xc0).u64(GuiWindow::FIND_EDIT_BOX, find as *const () as u64))
            .u64(0x200, m.at(classes::EDIT_BOX) as u64)
            .points_to(0x200 + GuiEditBox::EDITOR, Object::new(0xa0).u64(READ, read as *const () as u64))
            .string(text, "Jean");
        let pass = WidgetPass::new(m, &|| true);
        let rolled = current_name(&pass, window.at()).unwrap();
        let first = Request::new(0, None).unwrap().reroll(rolled.as_bytes());
        window.set(text, b"Ren\xe9");
        let edited = current_name(&pass, window.at()).unwrap();
        assert_eq!(edited.as_bytes(), b"Ren\xe9");
        assert_ne!(first, first.reroll(edited.as_bytes()));
        assert!(current_name(&WidgetPass::new(m, &|| false), window.at()).is_err());
    }
}
