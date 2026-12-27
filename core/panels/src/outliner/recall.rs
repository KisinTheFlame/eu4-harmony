//! GUI-owned recall confirmation. The simulation revalidates the envoy on acceptance.
use super::super::map_prompts;
use super::*;
use crate::gui_queue;
#[cfg(test)]
use crate::host::PanelBus as _;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_domain::ConfirmPrompt;
use eu4_harmony_core_native::{game_string, objects::GuiDialog};
use std::rc::Rc;

struct Answer {
    root: PublicationRoot,
    command: OrderedCommand,
    used: Cell<bool>,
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
    map_prompts::track_agree(dst as usize);
    dst
}
#[called_by_game]
unsafe extern "C" fn destroy(this: *mut Callback, _heap: u8) {
    map_prompts::forget_agree(this as usize);
    unsafe { this.drop_in_place() };
}
#[called_by_game]
unsafe extern "C" fn invoke(this: *const Callback) {
    let answer = unsafe { (*this).answer.clone() };
    if on_gui_thread() && !answer.used.replace(true) {
        if let Err(reason) = map_prompts::submit(answer.root, [answer.command.clone()]) {
            eu4_harmony_core_base::log_once!("drawing: outliner confirmation refused: {reason:?}");
        }
    }
}
static TABLE: Table = Table { copy, relocate: copy, invoke, type_info: 0, destroy };

pub(super) fn show(m: &Memory, root: PublicationRoot, command: OrderedCommand, text: &ConfirmPrompt) -> Result<()> {
    let idler = gui_idler_addr();
    let current = || panel_bus().active_context().is_some_and(|ctx| ctx.root().same_context(&root));
    if !on_gui_thread() || idler == 0 || !current() {
        return Ok(());
    }
    let callback = Callback { table: &TABLE, answer: Rc::new(Answer { root, command, used: Cell::new(false) }) };
    let mut agree = [0usize; 8];
    agree[7] = std::ptr::from_ref(&callback) as usize;
    let decline = [0usize; 8];
    let widgets = crate::widgets::WidgetPass::new(m, &current);
    game_string::with_string(m, b"DefaultConfirm", |name| {
        gui_queue::construct(
            m,
            idler,
            map_prompts::SIZE,
            |object| crate::layout::MAKE.call(m, [object, idler, name, agree.as_ptr() as usize, decline.as_ptr() as usize]),
            |object| {
                let window = m.ptr(object + GuiDialog::WINDOW)?;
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

    super::super::scene_changed();
    Ok(())
}
