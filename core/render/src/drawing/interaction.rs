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

/// A checked drag owns the delta even when it reached a limit.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Drag {
    #[default]
    None,
    Clamped,
    Window,
    Scrollbar,
}

impl Drag {
    pub fn moved(self) -> bool {
        matches!(self, Self::Window | Self::Scrollbar)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// Wheel events removed, including ones accepted at a list's end.
    pub wheel: u32,
    /// At least one accepted wheel event moved the list or text.
    pub scrolled: bool,
    pub drag: Drag,
    /// The native dispatcher already established this exact hover and
    /// the current publication served its content. Independent of redraw.
    pub hover_served: bool,
    pub pointer: bool,
    pub caret: bool,
    /// New visible content, including delayed text.
    pub tooltip: bool,
    /// Retire any pending tooltip change before the next presentation.
    pub tooltip_hidden: bool,
    /// Position or opacity changed without selecting a new tooltip.
    pub tooltip_motion: bool,
    pub remaining: Remaining,
}

impl Progress {
    pub fn changed(self) -> bool {
        self.wheel != 0 || self.drag.moved() || self.pointer || self.caret || self.tooltip || self.tooltip_hidden || self.tooltip_motion
    }

    #[cfg(feature = "dev")]
    pub(super) fn sample(self) -> eu4_harmony_core_native::probes::Interaction {
        eu4_harmony_core_native::probes::Interaction {
            wheel: self.wheel,
            scrolled: self.scrolled || self.drag == Drag::Scrollbar,
            dragged: self.drag == Drag::Window,
            pointer: self.pointer,
            caret: self.caret,
            tooltip: self.tooltip,
            tooltip_hidden: self.tooltip_hidden,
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

    #[test]
    fn moving_or_fading_a_tooltip_refreshes_geometry_without_counting_a_content_change() {
        let turn = Progress { tooltip_motion: true, ..Default::default() };
        assert!(turn.changed());
        assert!(!turn.sample().tooltip);
        let turn = Progress { tooltip: true, ..Default::default() };
        assert!(turn.changed());
        assert!(turn.sample().tooltip);
        let turn = Progress { tooltip_hidden: true, ..Default::default() };
        assert!(turn.changed());
        assert!(turn.sample().tooltip_hidden);
        assert!(!turn.sample().tooltip);
    }
}
