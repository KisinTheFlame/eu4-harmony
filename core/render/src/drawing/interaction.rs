//! The OS main thread handles local input under the presentation lock
//! without a normal world lease. The native queue stays in place.
pub use super::actions::{war_taxes, Action, ApplyOutcome, BoundAction, Refusal, Status, Ticket};
pub use super::minimap::camera::{minimap_pressed, press_minimap, MINIMAP_INPUT};
use super::{staged, GUI_HOVERED, GUI_MANAGER, HOOKS};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Camera, InGameIdler};

/// A long simulation turn can retain thousands of native motion nodes.
/// Validate and inspect the same extent for GUI, wheel and keyboard input.
pub const MAX_EVENTS: usize = 65_536;

pub const TRACE_BUTTONS: bool = cfg!(feature = "dev");

/// A native callback can retire the input list, even while rechecking
/// a binding. Use the command queue's world generation before touching
/// the dispatcher's old event or receiver again.
pub fn input_lifetime() -> impl Fn() -> Result<()> {
    let epoch = super::actions::generation();
    move || {
        if super::actions::generation() == epoch {
            Ok(())
        } else {
            Err("native input list retired".into())
        }
    }
}

/// 0x831137 and 0x109e75f. Only an active desktop camera will take
/// wheel events and then zero their delta under a blocking hover.
pub fn camera_accepts_input(m: &Memory, idler: usize) -> Result<bool> {
    let camera = m.ptr(idler + InGameIdler::CAMERA)?;
    Ok(desktop_camera(m, idler)? && camera != 0 && m.u8(camera + Camera::LOCKED)? == 0)
}

pub(super) fn desktop_camera(m: &Memory, idler: usize) -> Result<bool> {
    let selection = m.ptr(idler + InGameIdler::SELECTION)?;
    let other = m.ptr(idler + super::IDLER_HOLDS_CAMERA_2)?;
    Ok((selection == 0 || m.u8(selection + InGameIdler::SELECTION_ACTIVE)? == 0)
        && (other == 0 || m.u8(other + 0xc8)? == 0)
        && m.u8(m.at(super::OTHER_CAMERA))? == 0
        && m.u8(m.ptr(m.at(super::APP))? + super::APP_FOCUS)? != 0)
}

/// The ordinary manager clears +0x130 before qualifying this frame's
/// hits. A display turn does not run its hover callbacks. Only lend the
/// camera the freshly checked owner for the duration of its wheel read.
pub(super) fn with_wheel_hover<R>(m: &Memory, idler: usize, update: impl FnOnce() -> R) -> Result<R> {
    let sequence = staged::current_sequence(idler).ok_or("camera frame no longer active")?;
    let owner = (HOOKS.get().ok_or("missing GUI hooks")?.hit_list_top_owner)(m)?.unwrap_or(0);
    with_hover(m, owner, update, || staged::resource_frame_current(sequence))
}

fn with_hover<R>(m: &Memory, owner: usize, update: impl FnOnce() -> R, valid: impl FnOnce() -> bool) -> Result<R> {
    let manager = m.ptr(m.at(GUI_MANAGER))?;
    let saved = m.ptr(manager + GUI_HOVERED)?;
    if saved == owner {
        return Ok(update());
    }
    m.write(manager + GUI_HOVERED, &owner.to_le_bytes())?;
    let result = update();
    if valid() && m.ptr(m.at(GUI_MANAGER))? == manager && m.ptr(manager + GUI_HOVERED)? == owner {
        m.write(manager + GUI_HOVERED, &saved.to_le_bytes())?;
    }
    Ok(result)
}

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
    /// A checked button press, release or shortcut, including a held press.
    pub button: bool,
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
        self.button || self.wheel != 0 || self.drag.moved() || self.pointer || self.caret || self.tooltip || self.tooltip_hidden || self.tooltip_motion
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

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn camera_uses_this_wheel_hit_without_restoring_a_retired_hover() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let manager = Object::new(GUI_HOVERED + 8).u64(GUI_HOVERED, 17);
        image.u64(GUI_MANAGER, manager.at() as u64);
        let read = || m.ptr(manager.at() + GUI_HOVERED).unwrap();
        assert_eq!(with_hover(m, 0, read, || true).unwrap(), 0);
        assert_eq!(read(), 17);
        with_hover(m, 0, || manager.set(GUI_HOVERED, &3usize.to_le_bytes()), || true).unwrap();
        assert_eq!(read(), 3);
        with_hover(m, 0, || {}, || false).unwrap();
        assert_eq!(read(), 0);
    }

    #[cfg(feature = "dev")]
    #[test]
    fn dragging_a_thumb_reports_scroll_without_a_wheel_or_window_move() {
        let turn = Progress { drag: Drag::Scrollbar, ..Default::default() };
        assert!(turn.changed());
        let changes = turn.sample();
        assert_eq!(changes.wheel, 0);
        assert!(changes.scrolled);
        assert!(!changes.dragged);
    }

    #[cfg(feature = "dev")]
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
