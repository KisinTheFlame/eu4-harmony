//! Result of an interface turn on the main thread, under presentation
//! ownership but without a loan of the world. The native queue stays in place.

/// The part of the queue the interface did not consume.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Remaining {
    #[default]
    Empty,
    /// Only motion remains. The GUI can still track a captured drag.
    Motion,
    /// Keep the existing camera checks, including GUI wheel interception.
    Camera,
    /// Preserve the whole suffix for the next native input pass.
    World,
}

/// Actual geometry changed by a captured drag during this turn.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Drag {
    #[default]
    None,
    Window,
    Scrollbar,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// Wheel events removed, including ones accepted at a list's end.
    pub wheel: u32,
    /// At least one accepted wheel event moved the list or text.
    pub scrolled: bool,
    pub drag: Drag,
    pub pointer: bool,
    pub caret: bool,
    pub remaining: Remaining,
}

impl Progress {
    pub fn changed(self) -> bool {
        self.wheel != 0 || self.drag != Drag::None || self.pointer || self.caret
    }

    #[cfg(feature = "dev")]
    pub(super) fn sample(self) -> eu4_harmony_core_native::probes::Interaction {
        eu4_harmony_core_native::probes::Interaction {
            wheel: self.wheel,
            scrolled: self.scrolled || self.drag == Drag::Scrollbar,
            dragged: self.drag == Drag::Window,
            pointer: self.pointer,
            caret: self.caret,
        }
    }
}

#[cfg(all(test, feature = "dev"))]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_thumb_reports_scroll_without_a_wheel_or_window_move() {
        let turn = Progress { drag: Drag::Scrollbar, ..Default::default() };
        assert!(turn.changed());
        let changes = turn.sample();
        assert_eq!(changes.wheel, 0);
        assert!(changes.scrolled);
        assert!(!changes.dragged);
    }
}
