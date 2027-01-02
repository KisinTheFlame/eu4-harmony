//! The native drag receiver, shared by input dispatch and window projection.
use super::{classes, GuiButton, GuiSignal, GuiWindow};
use crate::{
    memory::Memory,
    objects::list,
    points::{GameFunction, Point},
};
use eu4_harmony_core_base::Result;
pub const WINDOW_BACKGROUND: usize = 0x198;
pub const HOST: usize = 0x1a0;
pub const MOVEABLE: usize = 0x5b0;
pub const MOVE: GameFunction<4> = GameFunction::at(0x1547170);
pub const LISTENER_METHOD: usize = 0x20;
pub const DISPATCH: usize = 0x8361d0;
pub const CONTEXT: usize = 8;
pub const TARGET: usize = 0x40;
pub const ADJUSTMENT: usize = 0x48;
const DRAG_LISTENER: usize = 0x1a0;
const BACKGROUND_LISTENER: usize = 0x280;

pub(crate) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            0x1545f27,
            "49 8d 96 a0 01 00 00 ff 50 08 49 8b 8e 20 05 00 00 48 81 c1 c8 00 00 00 48 8b 01 49 8d 96 80 02 00 00 ff 50 08",
            "Window background subscriptions",
        )
        .uses(&[DRAG_LISTENER, BACKGROUND_LISTENER, GuiWindow::BACKGROUND, GuiButton::SIGNAL, GuiSignal::SUBSCRIBE]),
        Point::keep(0x1545f53usize, "c6 80 98 01 00 00 01 4c 89 b0 a0 01 00 00", "background window binding").uses(&[WINDOW_BACKGROUND, HOST]),
        Point::keep(0x15719d9usize, "48 8b 8f e8 00 00 00", "single drag listener").uses(&[GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS]),
        Point::keep(0x15719fcusize, "48 8b 9f d0 00 00 00", "background drag listeners").uses(&[GuiButton::SIGNAL + GuiSignal::LISTENERS]),
        Point::keep(0x1571a29usize, "ff 50 20", "background movement callback").uses(&[LISTENER_METHOD]),
        Point::keep(DISPATCH, "4c 8b 51 40 48 8b c1 4d 85 d2 74 0b 48 63 49 48 48 03 48 08 49 ff e2", "window movement delegate")
            .uses(&[TARGET, ADJUSTMENT, CONTEXT]),
        Point::keep(MOVE, "40 57 48 83 ec 20 80 b9 b0 05 00 00 00 48 8b f9", "drag and clamp a movable window").uses(&[MOVEABLE]),
    ]
}

pub struct Receiver {
    pub listener: usize,
    pub object: usize,
}

/// 0x1571870 dispatches either the single listener or every element in the
/// chain. All delegates except the one native move must be empty for this signal.
pub fn only_move(m: &Memory, background: usize, expected: GameFunction<4>) -> Result<Option<Receiver>> {
    movement(m, background, expected, |_| true)
}

fn movement(m: &Memory, background: usize, expected: GameFunction<4>, owns: impl Fn(usize) -> bool) -> Result<Option<Receiver>> {
    let signal = background + GuiButton::SIGNAL;
    let single = m.ptr(signal + GuiSignal::AFTER_LISTENERS)?;
    let mut node = if single == 0 { m.ptr(signal + GuiSignal::LISTENERS)? } else { 0 };
    let mut receiver = None;
    for _ in 0..32 {
        let listener = if single != 0 {
            single
        } else if node != 0 {
            m.ptr(node + list::ITEM)?
        } else {
            return Ok(receiver);
        };
        if listener == 0 || !owns(listener) || m.vslot(listener, LISTENER_METHOD)? != m.at(DISPATCH) {
            return Ok(None);
        }
        let target = m.ptr(listener + TARGET)?;
        if target != 0 {
            if receiver.is_some() || target != m.at(expected) || m.i32(listener + ADJUSTMENT)? != 0 {
                return Ok(None);
            }
            receiver = Some(Receiver { listener, object: m.ptr(listener + CONTEXT)? });
        }
        if single != 0 {
            return Ok(receiver);
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(None)
}

/// Keep the native press and captured motion together. The GUI must
/// not treat a stale background or an unrelated callback as a drag.
pub fn window_receiver(m: &Memory, window: GuiWindow) -> Result<Option<GuiButton>> {
    let Some(bg) = window.background(m)? else { return Ok(None) };
    let root = window.addr();
    if m.ptr(bg.addr())? != m.at(classes::BACKGROUND)
        || m.u8(bg.addr() + WINDOW_BACKGROUND)? == 0
        || m.ptr(bg.addr() + HOST)? != root
        || m.u8(root + MOVEABLE)? == 0
    {
        return Ok(None);
    }
    // 0x1545f27 subscribes two embedded delegates. Only the first has
    // a movement target. Additional subscribers may own other actions.
    let owns = |listener| listener == root + DRAG_LISTENER || listener == root + BACKGROUND_LISTENER;
    Ok(movement(m, bg.addr(), MOVE, owns)?.filter(|receiver| receiver.object == root && receiver.listener == root + DRAG_LISTENER).map(|_| bg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_image::Object;

    #[test]
    fn a_window_owns_only_its_live_drag_delegate() {
        crate::points::register_checked(&crate::objects::points());
        let m = &Memory { base: 0 };
        let table = Object::new(LISTENER_METHOD + 8).u64(LISTENER_METHOD, m.at(DISPATCH) as u64);
        let root = Object::new(0xa38).u8(MOVEABLE, 1).u64(DRAG_LISTENER, table.at() as u64).u64(DRAG_LISTENER + TARGET, m.at(MOVE) as u64);
        let window = GuiWindow::from_addr(root.at()).unwrap();
        root.set(DRAG_LISTENER + CONTEXT, &root.at().to_le_bytes());
        let listener = GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS;
        let bg = Object::new(0x200)
            .u64(0, m.at(classes::BACKGROUND) as u64)
            .u8(WINDOW_BACKGROUND, 1)
            .u64(HOST, root.at() as u64)
            .u64(listener, (root.at() + DRAG_LISTENER) as u64);
        root.set(GuiWindow::BACKGROUND, &bg.at().to_le_bytes());
        let bound = || window_receiver(m, window).unwrap().map(|button| button.addr());
        assert_eq!(bound(), Some(bg.at()));
        root.set(MOVEABLE, &[0]);
        assert_eq!(bound(), None);
        root.set(MOVEABLE, &[1]);
        bg.set(HOST, &0usize.to_le_bytes());
        assert_eq!(bound(), None);
        bg.set(HOST, &root.at().to_le_bytes());
        root.set(DRAG_LISTENER + CONTEXT, &0usize.to_le_bytes());
        assert_eq!(bound(), None);
        root.set(DRAG_LISTENER + CONTEXT, &root.at().to_le_bytes());
        let foreign = Object::new(ADJUSTMENT + 8).u64(0, table.at() as u64).u64(CONTEXT, root.at() as u64).u64(TARGET, m.at(MOVE) as u64);
        bg.set(listener, &foreign.at().to_le_bytes());
        assert_eq!(bound(), None);

        let second = Object::new(list::NODE_SIZE).u64(list::ITEM, (root.at() + BACKGROUND_LISTENER) as u64);
        let first = Object::new(list::NODE_SIZE).u64(list::ITEM, (root.at() + DRAG_LISTENER) as u64).u64(list::NEXT, second.at() as u64);
        root.set(BACKGROUND_LISTENER, &table.at().to_le_bytes());
        bg.set(listener, &0usize.to_le_bytes());
        bg.set(GuiButton::SIGNAL + GuiSignal::LISTENERS, &first.at().to_le_bytes());
        assert_eq!(bound(), Some(bg.at()));
        second.set(list::ITEM, &foreign.at().to_le_bytes());
        assert_eq!(bound(), None);
    }
}
