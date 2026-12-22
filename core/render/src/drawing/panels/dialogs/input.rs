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
const DEVICE_BRANCH: usize = 0x14e9c75;
const DISPATCH: usize = 0x14e9c80;
const CONSUMED: usize = 0x14e9cf5;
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
        Point::mid_hook(0x14e9c6e, "0f b7 4b 54 8b 43 50", "remember a new editor before character input", &CHAR).uses(&[HANDLED, MouseInput::DEVICE]),
        Point::keep(DEVICE_BRANCH, "83 f8 01 75 0d", "choose the input device"),
        Point::keep(0x14e9caf, "48 8d 53 10 ff 50 08 b8 ff ff 00 00", "focused character input").uses(&[CHARACTER, ON_CHAR]),
        Point::mid_hook(0x14e9c7a, "48 8b d3 48 8b ce", "route keys after an earlier pointer event", &KEY),
        Point::keep(DISPATCH, "e8 cb 04 00 00", "unfocused keyboard input"),
        Point::keep(CONSUMED, "48 8b 86 90 01 00 00", "finish the keyboard event"),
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

fn deliver(m: &Memory, editor: GuiEditBox, event: usize, device: u32) -> Result<()> {
    if device == 2 {
        let iface = editor.addr() + GuiEditBox::LISTENER;
        m.call(m.vslot(iface, ON_CHAR)?, &[iface, event + CHARACTER])?;
    } else if m.u32(event)? == 27 && m.u32(event + 8)? == 0 {
        rename::cancel(m, editor)?;
        m.call(editor.vslot(m, GuiEditBox::BLUR)?, &[editor.addr()])?;
    } else {
        m.call(editor.vslot(m, GuiElement::INPUT)?, &[editor.addr(), event])?;
    }
    panels::staged::bump_gui_reuse_epoch();
    Ok(())
}

// A click can establish focus in the same batch. At this point the GUI
// manager owns the event and will unlink it itself.
mid_hook! { KEY(ctx)->Native=DISPATCH,Consumed=CONSUMED=>{
    ctx.rdx=ctx.rbx;
    ctx.rcx=ctx.rsi;
    if !active(){return Exit::Native}
    let m=&eu4_harmony_core_native::hooked_memory();
    let Ok(Some(editor))=focused(m) else{return Exit::Native};
    if m.u16(ctx.rbx+HANDLED)==Ok(0){
        let _=rename::track(m);
        if let Err(e)=deliver(m,editor,ctx.rbx,1){log_once!("drawing: cannot deliver focused key: {e}");}
        let _=m.write(ctx.rbx+HANDLED,&u16::MAX.to_le_bytes());
    }
    Exit::Consumed
}}

// An input method can deliver a character without a preceding key.
// Preserve the game's character dispatch and Unicode support.
mid_hook! { CHAR(ctx)->Native=DEVICE_BRANCH,Consumed=CONSUMED=>{
    let m=&eu4_harmony_core_native::hooked_memory();
    ctx.rcx=usize::from(m.u16(ctx.rbx+HANDLED).unwrap_or_default());
    ctx.rax=m.u32(ctx.rbx+MouseInput::DEVICE).unwrap_or_default() as usize;
    if ctx.rax==2 && active(){
        if let Ok(iface)=m.ptr(ctx.rsi+GuiManager::FOCUSED_LISTENER){
            if iface!=0 && m.ptr(iface)==Ok(m.at(classes::EDIT_BOX_LISTENER)){
                if ctx.rcx!=0 || !matches!(focused(m),Ok(Some(_))){
                    let _=m.write(ctx.rbx+HANDLED,&u16::MAX.to_le_bytes());
                    return Exit::Consumed
                }
                let _=rename::track(m);
            }
        }
    }
    Exit::Native
}}

fn eligible(device: u32, handled: u16, captured: u8, removed: u8) -> bool {
    matches!(device, 1 | 2) && handled == 0 && captured == 0 && removed == 0
}

pub(super) fn drain(m: &Memory, idler: InGameIdler, valid: &dyn Fn() -> bool) -> Result<()> {
    // Never unlink a node while the native full pass can be iterating it.
    if panels::world_executor().main_owns() {
        return Ok(());
    }
    let queue = idler.addr() + InGameIdler::EVENTS;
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
        rename::track(m)?;
        // The editor may close a window and pump input. Detach first.
        m.write(back, &0usize.to_le_bytes())?;
        m.write(queue + list::HEAD, &next.to_le_bytes())?;
        m.write(queue + list::COUNT, &(count - 1).to_le_bytes())?;
        let result = deliver(m, editor, node, device);
        game_heap::delete(m, node, NODE_SIZE)?;
        result?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_stale_or_hidden_editor_cannot_take_keyboard_input() {
        use eu4_harmony_core_native::{
            objects::gui::globals,
            test_image::{Image, Object},
        };
        let _serial = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let editor = Object::new(GuiEditBox::FOCUSED + 1)
            .u64(GuiEditBox::LISTENER, m.at(classes::EDIT_BOX_LISTENER) as u64)
            .u8(GuiElement::VISIBLE, 1)
            .u8(GuiEditBox::FOCUSED, 1);
        let gui = Object::new(GuiManager::FOCUSED_LISTENER + 8).u64(GuiManager::FOCUSED_LISTENER, (editor.at() + GuiEditBox::LISTENER) as u64);
        image.u64(globals::MANAGER, gui.at() as u64);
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
    fn only_unclaimed_keys_and_characters_leave_the_queue() {
        for source in 0..=3 {
            assert_eq!(eligible(source, 0, 0, 0), matches!(source, 1 | 2));
            assert!(!eligible(source, 1, 0, 0));
            assert!(!eligible(source, 0, 1, 0));
            assert!(!eligible(source, 0, 0, 1));
        }
    }
}
