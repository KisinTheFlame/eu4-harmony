//! Deliver queued text only while the GUI owns presentation. Posting an
//! event does not grant access to the focus owner or the document.
use super::*;
use eu4_harmony_core_native::{
    game_heap,
    objects::{
        gui::{classes, events::NEXT},
        list, GuiEditBox, GuiElement, GuiManager, MouseInput,
    },
};

const ENQUEUE: usize = 0x81f9c7;
const DISPATCH: usize = 0x14e9c80;
const CHAR_BRANCH: usize = 0x14e9c9b;
const FOCUS_CHECK: usize = 0x14e9ca7;
const SCENE_BRANCH: usize = 0x14e9cc1;
const CONSUMED: usize = 0x14e9cf5;
const POST_FILTERS: usize = 0x14e9cfc;
const EDIT_DEVICE: usize = 0x1534211;
const EDIT_DONE: usize = 0x153423d;
const EDIT_GATE: usize = 0x138;
const KEY_FILTERS: usize = 0x188;
const ON_CHAR: usize = 8;
const CHARACTER: usize = 0x10;
const HANDLED: usize = 0x54;
const CAPTURE: usize = 0x56;
const PREVIOUS: usize = 0x58;
const REMOVED: usize = 0x68;
const NODE_SIZE: usize = 0x70;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x81f9c0, "48 81 c1 08 12 00 00", "schedule a presentation for keyboard input", &POST).uses(&[InGameIdler::EVENTS]),
        Point::keep(ENQUEUE, "e9 44 75 01 00", "append the event to the idler"),
        Point::keep(0x14e9c56, "48 8b 86 90 01 00 00 ff c5 48 2b 86 88 01 00 00", "global input filters").uses(&[KEY_FILTERS]),
        Point::keep(0x14e9ccb, "44 38 a6 38 01 00 00", "blocked GUI input").uses(&[EDIT_GATE]),
        Point::keep(0x14ea1f3, "83 7f 50 01", "keyboard device").uses(&[MouseInput::DEVICE]),
        Point::keep(0x14ea24b, "66 83 7f 54 00", "keyboard consumption").uses(&[HANDLED]),
        Point::keep(0x14ea256, "48 8b 01 4d 8b c4 48 8b d7 ff 50 48", "deliver a key to an element").uses(&[GuiElement::INPUT]),
        Point::keep(0x14e9c6e, "0f b7 4b 54 8b 43 50 83 f8 01 75 0d", "choose the input device").uses(&[HANDLED, MouseInput::DEVICE]),
        Point::mid_hook(CHAR_BRANCH, "83 f8 02 75 21", "check focus before character input", &CHAR),
        Point::keep(FOCUS_CHECK, "48 85 c9 74 49", "skip character without a focused listener"),
        Point::keep(SCENE_BRANCH, "83 f8 03 75 2f", "scene pointer branch"),
        Point::keep(0x14e9caf, "48 8d 53 10 ff 50 08 b8 ff ff 00 00", "focused character input").uses(&[CHARACTER, ON_CHAR]),
        Point::mid_hook(0x14e9c7a, "48 8b d3 48 8b ce", "route keys after an earlier pointer event", &KEY),
        Point::keep(DISPATCH, "e8 cb 04 00 00", "ordinary keyboard input"),
        Point::mid_hook(CONSUMED, "48 8b 86 90 01 00 00", "retire a key before the post filters", &FINISH).uses(&[KEY_FILTERS + 8]),
        Point::keep(POST_FILTERS, "41 8b ec 48 2b 86 88 01 00 00", "post filters"),
        Point::mid_hook(0x1534208, "80 b9 60 02 00 00 00 74 2c", "avoid offering a key twice to the same editor", &CHECK_FOCUS).uses(&[GuiEditBox::FOCUSED]),
        Point::keep(EDIT_DEVICE, "83 f8 01 75 27", "edit box keyboard device"),
        Point::keep(EDIT_DONE, "48 8b 5c 24 38 48 83 c4 20 5f c3", "edit box input return"),
    ]
}

mid_hook! { POST(ctx)->Native=ENQUEUE=>{
    ctx.rcx=ctx.rcx.wrapping_add(InGameIdler::EVENTS);
    if active() && matches!(eu4_harmony_core_native::hooked_memory().u32(ctx.rdx+MouseInput::DEVICE),Ok(1|2)){
        panels::pass::invalidate_projection();
    }
    Exit::Native
}}

pub(super) fn focused(m: &Memory) -> Result<Option<GuiEditBox>> {
    let Some(manager) = GuiManager::current(m)? else { return Ok(None) };
    let iface = manager.focused_listener(m)?;
    if iface == 0 || m.ptr(iface)? != m.at(classes::EDIT_BOX_LISTENER) {
        return Ok(None);
    }
    let Some(editor) = iface.checked_sub(GuiEditBox::LISTENER).and_then(GuiEditBox::from_addr) else { return Ok(None) };
    if !editor.focused(m)? || m.u8(editor.addr() + GuiElement::DEAD)? != 0 || m.u8(editor.addr() + GuiElement::VISIBLE)? == 0 {
        return Ok(None);
    }
    Ok(Some(editor))
}

impl<I> Scope<'_, '_, I> {
    // Only seed a new editor or refresh a name after its binding accepts a change.
    // A focused editor owns its draft and caret until it commits.
    pub(super) fn seed_editor(&self, edit: GuiEditBox, value: &panels::GameText, refresh: EditorRefresh) -> Result<()> {
        use eu4_harmony_core_native::game_string;
        use panels::provinces;
        let w = self.widgets();
        let at = edit.editor().addr();
        game_string::with_string(w.m, value.as_bytes(), |s| w.set(at, provinces::SET_EDITOR_TEXT, &[at, s]))?;
        match refresh {
            EditorRefresh::Unit => {
                rename::REFRESH.target().call(w.m, [edit.addr()])?;
            }
            EditorRefresh::NameAndCaret => {
                provinces::DRAW_NAME.target().call(w.m, [edit.addr()])?;
                w.check()?;
                provinces::CARET.target().call(w.m, [edit.addr()])?;
            }
        }
        w.check()
    }
}

pub(super) enum EditorRefresh {
    Unit,
    NameAndCaret,
}

fn deliver(m: &Memory, editor: GuiEditBox, event: usize, device: u32) -> Result<u16> {
    if device == 2 {
        let iface = editor.addr() + GuiEditBox::LISTENER;
        m.call(m.vslot(iface, ON_CHAR)?, &[iface, event + CHARACTER])?;
        crate::host().bump_gui_reuse_epoch();
        Ok(u16::MAX)
    } else {
        key(m, editor, event)
    }
}

// Local input stops at the first declined key. Keep its identity until
// the manager finishes with it, even across several display turns.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Declined {
    node: usize,
    editor: usize,
}

thread_local! {
    static DECLINED: std::cell::Cell<Option<Declined>> = const { std::cell::Cell::new(None) };
}

pub(super) fn reset() {
    DECLINED.set(None);
}

fn key(m: &Memory, editor: GuiEditBox, node: usize) -> Result<u16> {
    let offer = Declined { node, editor: editor.addr() };
    if DECLINED.get() == Some(offer) {
        return Ok(0);
    }
    m.call(editor.vslot(m, GuiElement::INPUT)?, &[editor.addr(), node])?;
    crate::host().bump_gui_reuse_epoch();
    // The outer method returns void. The inner result is reflected
    // in the mask, which can be a subset of the available bits.
    let handled = m.u16(node + HANDLED)?;
    if handled == 0 {
        DECLINED.set(Some(offer));
    } else if m.u32(node)? == 13 && m.u32(node + 8)? == 0 {
        // A refused rename does not undo acceptance by the editor.
        if let Err(e) = rename::enter(m, editor) {
            log_once!("drawing: cannot commit the name on Return: {e}");
        }
    }
    Ok(handled)
}

// The priority element may also appear in the ordinary scene walk.
// Suppress only the editor already consulted for this exact key.
mid_hook! { CHECK_FOCUS(ctx)->Device=EDIT_DEVICE,Done=EDIT_DONE=>{
    if ctx.rax as u32 == 1 && DECLINED.get() == Some(Declined { node: ctx.rdi, editor: ctx.rbx }) {
        return Exit::Done
    }
    if eu4_harmony_core_native::hooked_memory().u8(ctx.rcx+GuiEditBox::FOCUSED).unwrap_or_default()!=0 {
        Exit::Device
    } else {
        Exit::Done
    }
}}

mid_hook! { FINISH(ctx)->Native=POST_FILTERS=>{
    if DECLINED.get().is_some_and(|key| key.node==ctx.rbx) {
        reset();
    }
    ctx.rax=eu4_harmony_core_native::hooked_memory().ptr(ctx.rsi+KEY_FILTERS+8).unwrap_or_default();
    Exit::Native
}}

// A click can establish focus in the same batch. At this point the GUI
// manager owns the event and will unlink it itself.
mid_hook! { KEY(ctx)->Native=DISPATCH,Consumed=CONSUMED=>{
    ctx.rdx=ctx.rbx;
    ctx.rcx=ctx.rsi;
    if !active(){return Exit::Native}
    let m=&eu4_harmony_core_native::hooked_memory();
    let Ok(Some(editor))=focused(m) else{return Exit::Native};
    if m.u16(ctx.rbx+HANDLED)==Ok(0){
        match key(m,editor,ctx.rbx) {
            Ok(0)=>return Exit::Native,
            Ok(_)=>{},
            Err(e)=>{
                log_once!("drawing: cannot deliver focused key: {e}");
                return Exit::Native
            }
        }
    }
    Exit::Consumed
}}

// An input method can deliver a character without a preceding key.
// Preserve the game's character dispatch and Unicode support.
mid_hook! { CHAR(ctx)->Native=FOCUS_CHECK,Other=SCENE_BRANCH,Consumed=CONSUMED=>{
    if ctx.eax()!=2{return Exit::Other;}
    let m=&eu4_harmony_core_native::hooked_memory();
    let iface=m.ptr(ctx.rsi+GuiManager::FOCUSED_LISTENER).unwrap_or_default();
    ctx.rcx=iface;
    if active() && iface!=0 && m.ptr(iface)==Ok(m.at(classes::EDIT_BOX_LISTENER)) {
        let handled=m.u16(ctx.rbx+HANDLED).unwrap_or_default();
        if handled!=0 || !matches!(focused(m),Ok(Some(_))) {
            return Exit::Consumed;
        }
    }
    Exit::Native
}}

fn eligible(device: u32, handled: u16, captured: u8, removed: u8) -> bool {
    matches!(device, 1 | 2) && handled == 0 && captured == 0 && removed == 0
}

// Delivery can pump input, so restore a declined key ahead of the
// current head, even if the previous successor is no longer there.
fn restore(m: &Memory, queue: usize, node: usize) -> Result<()> {
    let head = m.ptr(queue + list::HEAD)?;
    let count = m.i32(queue + list::COUNT)?;
    let back = if head == 0 { queue + list::TAIL } else { head + PREVIOUS };
    m.write(node + NEXT, &head.to_le_bytes())?;
    m.write(back, &node.to_le_bytes())?;
    m.write(queue + list::HEAD, &node.to_le_bytes())?;
    m.write(queue + list::COUNT, &(count + 1).to_le_bytes())
}

thread_local! {
    static IN_NATIVE_INPUT_PASS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static INPUT_PASS: std::cell::Cell<Option<NativeInputPass>> = const { std::cell::Cell::new(None) };
}

pub struct NativeInputPass;

pub fn manager_pass() -> Option<NativeInputPass> {
    if IN_NATIVE_INPUT_PASS.replace(true) {
        None
    } else {
        Some(NativeInputPass)
    }
}
impl Drop for NativeInputPass {
    fn drop(&mut self) {
        IN_NATIVE_INPUT_PASS.set(false);
    }
}

// Only the outer observer owns the guard. Its paired exit runs even on a native exception.
pub fn begin_native_input(call: &mut eu4_harmony_core_native::hooks::Call) {
    if !IN_NATIVE_INPUT_PASS.replace(true) {
        INPUT_PASS.set(Some(NativeInputPass));
        call.set_state(1);
    }
}

pub fn end_native_input(call: &mut eu4_harmony_core_native::hooks::Call) {
    if call.state() == 1 {
        drop(INPUT_PASS.take());
    }
}

pub(super) fn drain(m: &Memory, idler: InGameIdler, valid: &dyn Fn() -> bool) -> Result<()> {
    // Never unlink a node while the native full pass can be iterating it.
    if IN_NATIVE_INPUT_PASS.get() {
        return Ok(());
    }
    drain_queue(m, idler.addr() + InGameIdler::EVENTS, valid)
}

fn drain_queue(m: &Memory, queue: usize, valid: &dyn Fn() -> bool) -> Result<()> {
    for _ in 0..256 {
        if !valid() {
            break;
        }
        let Some(editor) = focused(m)? else { break };
        let Some(gui) = GuiManager::current(m)? else { break };
        if m.u8(gui.addr() + EDIT_GATE)? != 0 || m.ptr(gui.addr() + KEY_FILTERS)? != m.ptr(gui.addr() + KEY_FILTERS + 8)? {
            break;
        }
        let node = m.ptr(queue + list::HEAD)?;
        if node == 0 || m.u8(queue + list::CHANGING)? != 0 || m.ptr(node + PREVIOUS)? != 0 {
            break;
        }
        let device = m.u32(node + MouseInput::DEVICE)?;
        if !eligible(device, m.u16(node + HANDLED)?, m.u8(node + CAPTURE)?, m.u8(node + REMOVED)?) {
            break;
        }
        let next = m.ptr(node + NEXT)?;
        let count = m.i32(queue + list::COUNT)?;
        let back = if next == 0 { queue + list::TAIL } else { next + PREVIOUS };
        if count <= 0 || (count == 1) != (next == 0) || m.ptr(back)? != node {
            break;
        }
        if DECLINED.get().is_some_and(|key| key.node == node) {
            break;
        }
        // The editor may close a window and pump input. Detach first.
        m.write(back, &0usize.to_le_bytes())?;
        m.write(queue + list::HEAD, &next.to_le_bytes())?;
        m.write(queue + list::COUNT, &(count - 1).to_le_bytes())?;
        let result = deliver(m, editor, node, device);
        if !matches!(result, Ok(mask) if mask & 1 != 0) {
            restore(m, queue, node)?;
            result?;
            break;
        }
        game_heap::delete(m, node, NODE_SIZE)?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) use tests::editor_with_focus;

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::globals,
        test_image::{Image, Object},
    };

    #[test]
    fn nested_native_input_preserves_the_outer_guard() {
        use eu4_harmony_core_native::hooks::{Call, HookFrame};
        let m = Memory { base: 0 };
        let mut outer = HookFrame::new(&[1]);
        let mut inner = HookFrame::new(&[1]);
        begin_native_input(&mut Call::new(&mut outer, m));
        begin_native_input(&mut Call::new(&mut inner, m));
        end_native_input(&mut Call::new(&mut inner, m));
        assert!(IN_NATIVE_INPUT_PASS.get());
        end_native_input(&mut Call::new(&mut outer, m));
        assert!(!IN_NATIVE_INPUT_PASS.get());
    }

    #[test]
    fn declined_keys_stay_in_order_for_shortcuts_and_are_offered_only_once() {
        extern "C" fn edit(editor: usize, node: usize) -> usize {
            let m = Memory { base: 0 };
            let count = m.u8(editor + 8).unwrap();
            m.write(editor + 8, &[count + 1]).unwrap();
            if m.u32(node) == Ok(8) {
                m.write(node + HANDLED, &5u16.to_le_bytes()).unwrap();
                return 0;
            }
            // A nonzero return register is not evidence of acceptance.
            1
        }
        let _serial = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        let (editor, _gui) = editor_with_focus(
            &image,
            Object::new(GuiEditBox::FOCUSED + 1).points_to(0, Object::new(GuiElement::INPUT + 8).u64(GuiElement::INPUT, edit as *const () as u64)),
        );
        let focused = focused(m).unwrap().unwrap();
        for (code, count) in [(27, 1), (0x4000_003a, 2)] {
            let next = Object::new(NODE_SIZE).u32(MouseInput::DEVICE, 2);
            let tail = if count == 2 { next.at() } else { 0 };
            let node = Object::new(NODE_SIZE).u32(0, code).u32(MouseInput::DEVICE, 1).u64(NEXT, tail as u64);
            next.set(PREVIOUS, &node.at().to_le_bytes());
            let last = if count == 2 { next.at() } else { node.at() };
            let queue = Object::new(list::SIZE).u64(list::HEAD, node.at() as u64).u64(list::TAIL, last as u64).i32(list::COUNT, count);
            for _ in 0..2 {
                drain_queue(m, queue.at(), &|| true).unwrap();
            }
            assert_eq!(key(m, focused, node.at()), Ok(0));
            assert_eq!(m.u8(editor.at() + 8), Ok(count as u8));
            assert_eq!(m.u16(node.at() + HANDLED), Ok(0));
            assert_eq!(m.ptr(queue.at() + list::HEAD), Ok(node.at()));
            assert_eq!(m.ptr(queue.at() + list::TAIL), Ok(last));
            assert_eq!(m.i32(queue.at() + list::COUNT), Ok(count));
            assert_eq!(m.ptr(node.at() + NEXT), Ok(tail));
            assert_eq!(m.ptr(next.at() + PREVIOUS), Ok(node.at()));
            reset();
        }
        let backspace = Object::new(NODE_SIZE).u32(0, 8).u32(MouseInput::DEVICE, 1);
        assert_eq!(key(m, focused, backspace.at()), Ok(5));
        assert_eq!(m.u16(backspace.at() + HANDLED), Ok(5));
    }

    pub(in crate::dialogs) fn editor_with_focus(image: &Image, editor: Object) -> (Object, Object) {
        let m = image.memory();
        let editor = editor
            .u8(GuiElement::DEAD, 0)
            .u64(GuiEditBox::LISTENER, m.at(classes::EDIT_BOX_LISTENER) as u64)
            .u8(GuiElement::VISIBLE, 1)
            .u8(GuiEditBox::FOCUSED, 1);
        let gui = Object::new(GuiManager::FOCUSED_LISTENER + 8).u64(GuiManager::FOCUSED_LISTENER, (editor.at() + GuiEditBox::LISTENER) as u64);
        image.u64(globals::MANAGER, gui.at() as u64);
        (editor, gui)
    }

    #[test]
    fn a_stale_or_hidden_editor_cannot_take_keyboard_input() {
        let _serial = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        let (editor, _gui) = editor_with_focus(&image, Object::new(GuiEditBox::FOCUSED + 1));
        assert_eq!(focused(m).unwrap().unwrap().addr(), editor.at());
        for field in [GuiEditBox::FOCUSED, GuiElement::VISIBLE] {
            editor.set(field, &[0]);
            assert!(focused(m).unwrap().is_none());
            editor.set(field, &[1]);
        }
        editor.set(GuiElement::DEAD, &[1]);
        assert!(focused(m).unwrap().is_none());
    }

    #[test]
    fn only_unclaimed_keys_and_characters_are_eligible_for_local_delivery() {
        for source in 0..=3 {
            assert_eq!(eligible(source, 0, 0, 0), matches!(source, 1 | 2));
            assert!(!eligible(source, 1, 0, 0));
            assert!(!eligible(source, 0, 1, 0));
            assert!(!eligible(source, 0, 0, 1));
        }
    }
}
