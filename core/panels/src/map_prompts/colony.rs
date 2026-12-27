//! The native dialog owns the answer and its checkbox until it closes.
use super::*;
use crate::{
    gui_queue,
    panels::{foreign, widgets::WidgetPass},
};
use eu4_harmony_core_domain::foreign::Command;
use eu4_harmony_core_native::objects::{
    gui::{
        checkbox,
        functions::{SET_FIRST_SHIELD, SET_SECOND_SHIELD},
    },
    GuiDialog, GuiWindow,
};

const COLONY_SIZE: usize = 0x1d8;
const POSITION: usize = 0x58;
const CONTROLLER_CHANGED: usize = 0x28;
const COLONY_PAGE: usize = 2;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf63d5d, "b9 d8 01 00 00", "allocate a colony release dialog").uses(&[COLONY_SIZE]),
        Point::keep(0xf667d6, "49 8b 4e 08 48 8b 01 33 d2 ff 50 58", "position the colony dialog").uses(&[GuiDialog::WINDOW, POSITION]),
        Point::keep(0xf63dd2, "48 8b 01 ff 50 60", "raise the queued colony dialog").uses(&[GuiWindow::RAISE_NODE]),
        Point::keep(0xf66a72, "44 8b b0 00 01 00 00", "read the colony checkbox at agreement").uses(&[checkbox::FRAME]),
        Point::keep(0xf66b90, "41 83 fe 01 0f 85 d6 00 00 00", "only frame one transfers control"),
        Point::keep(0xf66c5d, "ba 02 00 00 00 48 8b 89 b0 00 00 00 e8 22 9d 8b ff", "country page after taking control").uses(&[COLONY_PAGE]),
        Point::keep(0x6ebc50, "c6 41 28 01 c3", "notify the idler of a controller change").uses(&[CONTROLLER_CHANGED]),
        Point::keep(0x278850, "8b 56 2c 83 fa 12 74 05 83 fa 05", "reapply the current map mode after taking control").uses(&[InGameIdler::MODE]),
        Point::keep(0x27887b, "c6 86 38 03 00 00 01 81 8e 88 03 00 00 80 00 00 00", "invalidate map layers and straits").uses(&[InGameIdler::REFRESH_MASK]),
    ]
}

// The GUI can still be showing the overlord when the native command
// assigns the new controller.
struct Handover {
    expected: PublicationRoot,
    open_colony_page: bool,
}
static EXPECTED: Mutex<Option<Handover>> = Mutex::new(None);

pub fn switching(root: PublicationRoot, subject: Tag, open_colony_page: bool) {
    let expected = PublicationRoot { viewer: Viewer::Player(subject), viewer_serial: root.viewer_serial.next(), ..root };
    *EXPECTED.lock().unwrap() = Some(Handover { expected, open_colony_page });
}

pub(crate) fn adopt_viewer(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    let Some(change) = EXPECTED.lock().unwrap().take().filter(|change| change.expected.same_context(&root)) else {
        return Ok(());
    };
    m.write(idler + CONTROLLER_CHANGED, &[1])?;
    // The map pass consumes these bits for colors, provinces, names and straits.
    let mut mask = m.u32(idler + InGameIdler::REFRESH_MASK)? | 2 | 4 | 0x80;
    if matches!(m.u32(idler + InGameIdler::MODE)?, 5 | 0x12) {
        mask |= 0x40;
    }
    m.write(idler + InGameIdler::REFRESH_MASK, &mask.to_le_bytes())?;
    if change.open_colony_page {
        open_country_page(m, idler, CountryPageIndex::try_from_usize(COLONY_PAGE).unwrap())?;
    }
    Ok(())
}

pub(super) struct Release {
    actor: Tag,
    subject: Tag,
    colony: bool,
    can_play: bool,
    dialog: usize,
}

fn checkbox(m: &Memory, window: usize) -> Result<usize> {
    game_string::with_string(m, b"play_as_released_vassal", |s| m.call(m.vslot(window, GuiWindow::FIND_CHECKBOX)?, &[window, s]))
}

fn checked(m: &Memory, toggle: usize) -> Result<bool> {
    Ok(toggle != 0 && m.i32(toggle + checkbox::FRAME)? == 1)
}

impl Release {
    pub(super) fn actor(&self) -> Tag {
        self.actor
    }

    fn play_as(&self, m: &Memory) -> Result<bool> {
        if !self.can_play {
            return Ok(false);
        }
        let window = m.ptr(self.dialog + GuiDialog::WINDOW)?;
        if window == 0 {
            return Err("missing release dialog".into());
        }
        checked(m, checkbox(m, window)?)
    }

    pub(super) fn accept(&self, root: PublicationRoot) -> std::result::Result<Admission<Vec<BusTicket>>, SubmitRefusal> {
        if !ordered_root().is_some_and(|now| now.same_context(&root)) {
            return Err(SubmitRefusal::Expired);
        }
        let play_as = self.play_as(&eu4_harmony_core_native::hooked_memory()).map_err(|_| SubmitRefusal::Expired)?;
        let release = if self.colony { Command::release } else { Command::release_vassal };
        let command = DomainCommand::Foreign(release(self.actor, self.subject, play_as));
        let admission = submit(root, [OrderedCommand::Domain { actor: Some(self.actor), command }])?;
        if self.colony {
            foreign::close_colonies(root);
        } else {
            foreign::close_vassals(root);
        }
        Ok(admission)
    }
}

pub fn confirm_colony(m: &Memory, idler: usize, root: PublicationRoot, actor: Tag, subject: Tag, can_play: bool, text: &ConfirmPrompt) -> Result<()> {
    confirm_release(m, idler, root, Release { actor, subject, colony: true, can_play, dialog: 0 }, text)
}

pub fn confirm_vassal(m: &Memory, idler: usize, root: PublicationRoot, actor: Tag, subject: Tag, can_play: bool, text: &ConfirmPrompt) -> Result<()> {
    confirm_release(m, idler, root, Release { actor, subject, colony: false, can_play, dialog: 0 }, text)
}

fn confirm_release(m: &Memory, idler: usize, root: PublicationRoot, release: Release, text: &ConfirmPrompt) -> Result<()> {
    let Release { actor, subject, can_play, .. } = release;
    let current = || ordered_root().is_some_and(|now| now.same_context(&root));
    if !on_gui_thread()
        || idler == 0
        || idler != gui_idler_addr()
        || root.viewer.sender_tag() != actor
        || root.viewer.acting_country() != Some(actor)
        || !current()
    {
        return Ok(());
    }
    let widgets = WidgetPass::new(m, &current);
    let window = std::cell::Cell::new(0);
    game_string::with_string(m, b"VassalCreationDialog", |name| {
        gui_queue::construct(
            m,
            idler,
            COLONY_SIZE,
            |dialog| {
                let prompt = Prompt::Colony(Release { dialog, ..release });
                let callback = Callback { table: &TABLE, answer: Rc::new(Answer { root, prompt, used: AtomicBool::new(false) }) };
                let mut agree = [0usize; 8];
                agree[7] = std::ptr::from_ref(&callback) as usize;
                let decline = [0usize; 8];
                crate::layout::MAKE.call(m, [dialog, idler, name, agree.as_ptr() as usize, decline.as_ptr() as usize])
            },
            |dialog| {
                let at = m.ptr(dialog + GuiDialog::WINDOW)?;
                if at == 0 {
                    return Err("missing VassalCreationDialog".into());
                }
                window.set(at);
                // The shield hooks resolve clickability against the displayed publication.
                with_shield_flags(m, idler, || -> Result<()> {
                    for shield in [SET_FIRST_SHIELD, SET_SECOND_SHIELD] {
                        shield.call(m, [at, subject.0 as usize, 0, 0, 1])?;
                    }
                    Ok(())
                })
                .ok_or("missing colony flags")??;
                let mut canvas = HostReconciler::<()>::default();
                canvas.attach(m, HostWindowId::from_addr(at), root);
                let mut view = canvas.begin_pass(&widgets, IdlerId::from_addr(idler))?;
                required_label(&mut view, c"Title", &text.title)?;
                required_label(&mut view, c"Description", &text.body)?;
                widgets.set(at, POSITION, &[at, 0])?;
                if !can_play {
                    // The native checkbox owns its value until agreement.
                    // Hiding it must leave its current frame untouched.
                    let toggle = checkbox(m, at)?;
                    if toggle != 0 {
                        let node = ButtonNode::new(c"play_as_released_vassal", Click::Inactive, TipSpec::Empty).show(Visibility::Element(false));
                        view.button_at(widgets::Button(toggle), node, |w, b| w.m.write(b.0 + checkbox::HIDDEN, &[1]))?;
                    }
                    view.field(LabelNode::new(c"play_as_released_text", None, TipSpec::Empty).show(Visibility::Scripted(false)))?;
                }
                widgets.check()
            },
        )
    })?;
    widgets.set(window.get(), GuiWindow::RAISE_NODE, &[window.get()])?;
    scene_changed();
    Ok(())
}

#[test]
fn only_a_visible_checked_choice_requests_control() {
    use eu4_harmony_core_native::test_image::Object;
    let m = Memory { base: 0 };
    let release = Release { actor: Tag(1), subject: Tag(2), colony: true, can_play: false, dialog: 0 };
    assert!(!release.play_as(&m).unwrap());
    assert!(!checked(&m, 0).unwrap());
    let toggle = Object::new(checkbox::FRAME + 4).i32(checkbox::FRAME, 2);
    assert!(!checked(&m, toggle.at()).unwrap());
    toggle.set(checkbox::FRAME, &1i32.to_le_bytes());
    assert!(checked(&m, toggle.at()).unwrap());
}
