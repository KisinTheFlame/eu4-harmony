use super::{BoundAction, Refusal};
use crate as panels;
use crate::{IdlerId, PressStamp};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiWindow, InGameIdler},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeControl {
    Toggle,
    Faster,
    Slower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeShortcutRefusal {
    Full,
}

impl TimeControl {
    /// Timeline playback exits through the next native world frame.
    pub fn routes_input(self, m: &Memory, idler: IdlerId) -> bool {
        panels::uses_ordered_inputs() && !self.timeline(m, idler)
    }

    pub fn timeline(self, m: &Memory, idler: IdlerId) -> bool {
        self == Self::Toggle && idler.addr() != 0 && crate::host().timeline(m, idler)
    }

    /// A retained shortcut owns its original serial even before the
    /// viewer's first publication. Only the FIFO itself can refuse it.
    pub fn try_shortcut(self, m: &Memory, idler: IdlerId) -> Result<bool, TimeShortcutRefusal> {
        if !self.routes_input(m, idler) {
            return Ok(false);
        }
        let Some(root) = panels::ordered_root() else { return Ok(true) };
        if !menu_closed(m, idler) {
            return Ok(true);
        }
        let serial = panels::next_input_serial();
        let attempt = move |m: &Memory, live: usize, serial| {
            if live == 0 {
                return Err(Refusal::Full);
            }
            if live != idler.addr() || !self.routes_input(m, idler) || !menu_closed(m, idler) {
                return Err(Refusal::Expired);
            }
            if panels::with_interface_session(|p| p.root().same_context(&root), || false) != Some(true) {
                return Err(Refusal::Full);
            }
            crate::host().time_click(m, idler, self, None, serial)
        };
        match panels::GuiInputs::submit(root, serial, || attempt(m, idler.addr(), serial), attempt) {
            Err(Refusal::Full) => Err(TimeShortcutRefusal::Full),
            _ => Ok(true),
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn shortcut(self, m: &Memory, idler: IdlerId) -> bool {
        self.try_shortcut(m, idler).unwrap()
    }
}

pub fn menu_closed(m: &Memory, idler: IdlerId) -> bool {
    idler.addr() != 0 && m.ptr(idler.addr() + InGameIdler::MENU).is_ok_and(|menu| menu == 0 || m.u8(menu + GuiWindow::OPEN) == Ok(0))
}

pub struct ButtonPress<'a> {
    pub order: &'a BoundAction,
    pub stamp: Option<PressStamp>,
}
