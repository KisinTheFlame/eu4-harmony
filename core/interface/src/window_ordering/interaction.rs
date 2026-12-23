//! Ordered sessions run the manager on the GUI thread under the presentation lock.
//! Other sessions retain their limited display pass.
mod buttons;
mod caret;
mod drag;
mod events;
mod pointer;
mod scroll;

pub(super) use buttons::{native_end, reset};
pub(super) use events::{batch_end, forget_input};
pub use events::{recheck_input, reserve_input};
pub(crate) use pointer::{established_hover, established_tooltip_hit};

use super::native;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::gui::globals::OTHER_CAMERA;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::probes::wheel_deferred;
use eu4_harmony_core_render::{
    drawing::{
        interaction::{Progress, Remaining},
        main_owns_presentation,
    },
    input::{game_cursor, GuiPos},
};

const EVENT_MODE: usize = 0x19;
const FILTER_OWNERS: usize = 0x1a;
const INPUT_BLOCKED: usize = 0x138;
const FOCUS: usize = 0x140;
const INPUT_LISTENERS: usize = 0x188;
pub(super) const SHOW_CONTEXT: usize = 0x2340088;

fn trace(args: std::fmt::Arguments<'_>) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    if eu4_harmony_core_render::drawing::interaction::TRACE_BUTTONS && COUNT.fetch_add(1, Ordering::Relaxed) < 180 {
        log!("drawing: GUI dispatch {args}");
    }
}

pub(super) fn points() -> Vec<Point> {
    let mut all = vec![
        Point::keep(0x14e9c00usize, "0f b6 46 19", "GUI input event mode").uses(&[EVENT_MODE]),
        Point::keep(0x14ea55ausize, "80 7e 1a 00", "GUI mouse owner filter").uses(&[FILTER_OWNERS]),
        Point::keep(0x14ea551usize, "80 be 38 01 00 00 00", "GUI mouse dispatch suppression").uses(&[INPUT_BLOCKED]),
        Point::keep(0x14ea508usize, "4c 8b ae 40 01 00 00", "GUI focus before mouse dispatch").uses(&[FOCUS]),
        Point::keep(0x14e9c28usize, "48 2b 86 88 01 00 00", "GUI event listener vector").uses(&[INPUT_LISTENERS]),
        Point::keep(0x14e9c1eusize, "48 8b 86 90 01 00 00", "GUI event listener end").uses(&[INPUT_LISTENERS + 8]),
    ];
    all.extend(caret::points());
    all.extend(buttons::points());
    all.extend(events::points());
    all.extend(drag::points());
    all.extend(pointer::points());
    all.extend(scroll::points());
    all
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wheel {
    Pass,
    World,
    Handled,
    Scrolled,
}

/// Only valid for the duration of one scheduler turn. Hit and owner vectors
/// can move on every geometry change; never keep their contents across calls.
struct Scene {
    manager: usize,
    scene: usize,
    gui_cursor: GuiPos,
}

impl Scene {
    fn capture(m: &Memory) -> Result<Option<Self>> {
        if m.u8(m.at(OTHER_CAMERA))? != 0 {
            return Ok(None);
        }
        let Some((manager, scene)) = native::scene(m)? else {
            return Ok(None);
        };
        let Some(cursor) = game_cursor(m) else {
            return Ok(None);
        };
        let scale = [scene.cursor_scale_x(m)?, scene.cursor_scale_y(m)?];
        if !scale.iter().all(|v| v.is_finite() && *v > 0.) {
            return Ok(None);
        }
        Ok(Some(Self { manager: manager.addr(), scene: scene.addr(), gui_cursor: cursor.to_gui(scale) }))
    }

    fn allows_input(&self, m: &Memory) -> Result<bool> {
        Ok(m.u8(self.manager + INPUT_BLOCKED)? == 0 && m.u8(self.manager + EVENT_MODE)? == 0 && m.u8(self.manager + FILTER_OWNERS)? == 0)
    }

    fn allows_wheel(&self, m: &Memory) -> Result<bool> {
        // 0x14e9a70 invokes listeners both before and after dispatch.
        // 0x14ea3d0 treats a wheel notch as a press and can release focus.
        if !self.allows_input(m)? {
            wheel_deferred("input mode");
        } else if m.ptr(self.manager + FOCUS)? != 0 {
            wheel_deferred("focus");
        } else if m.ptr(self.manager + INPUT_LISTENERS)? != m.ptr(self.manager + INPUT_LISTENERS + 8)? {
            wheel_deferred("input listeners");
        } else {
            return Ok(true);
        }
        Ok(false)
    }

    fn hits(&self, m: &Memory) -> Result<Vec<usize>> {
        containers::pointers(m, self.scene + native::HIT_LIST, 100_000)
    }

    fn owners(&self, m: &Memory) -> Result<Vec<usize>> {
        containers::pointers(m, self.scene + native::OWNER_LIST, 100_000)
    }

    fn rebuild(&self, m: &Memory) -> Result<()> {
        native::rebuild_lists(m, self.scene, None)
    }

    fn scroll(&self, m: &Memory, batch: &mut Option<scroll::Batch>, event: usize) -> Result<Wheel> {
        if !self.allows_wheel(m)? {
            return Ok(Wheel::World);
        }
        if batch.is_none() {
            native::move_cursor(m, self.scene, self.gui_cursor)?;
            *batch = scroll::Batch::capture(m, self)?;
        }
        match batch {
            Some(batch) => batch.wheel(m, event),
            None => Ok(Wheel::World),
        }
    }

    fn advance(&self, m: &Memory, idler: usize, progress: &mut Progress) -> Result<bool> {
        // A wheel updates the hit list before dispatch. Remember a move even
        // when it passes through the GUI and only the camera gets the notch.
        let moved = native::cursor_changed(m, self.scene, self.gui_cursor)?;
        events::process(m, idler, self, progress)?;
        if progress.remaining == Remaining::World || !self.allows_input(m)? {
            return Ok(false);
        }
        if moved {
            native::move_cursor(m, self.scene, self.gui_cursor)?;
        }
        if progress.remaining != Remaining::Camera {
            progress.drag = drag::advance(m, self)?;
        }
        let blink = caret::advance(m, self);
        if progress.drag.moved() || matches!(blink, Ok(true)) {
            self.rebuild(m)?;
        }
        progress.caret = blink?;
        if moved || progress.drag.moved() || progress.wheel != 0 || progress.button {
            progress.pointer = pointer::advance(m, self)?;
        }
        progress.button = progress.button || buttons::held() || (moved && buttons::hover(m, idler, self)?);
        // A pending or stationary drag also rules out selecting a tooltip.
        Ok(!drag::captured() && !buttons::held())
    }
}

/// The scheduler holds both the presentation lock and a lease on this
/// idler's prepared frame. Retained keys are for comparison only.
pub(crate) fn interact(m: &Memory, idler: usize, modal: bool, progress: &mut Progress) -> bool {
    if eu4_harmony_core_render::drawing::panels::uses_ordered_inputs() {
        if modal || !main_owns_presentation() {
            return false;
        }
        return events::ordered(m, idler, progress).unwrap_or_else(|error| {
            progress.remaining = Remaining::Empty;
            eu4_harmony_core_base::log_once!("ui: ordered input failed: {error}");
            false
        });
    }
    if !main_owns_presentation() {
        progress.remaining = Remaining::World;
        return false;
    }
    let result = (|| {
        let order = super::live();
        if !modal && order.with_input(|input| input.idle()) && order.with_registry(|registry| registry.ready_for_input()) {
            if let Some(scene) = Scene::capture(m)? {
                return scene.advance(m, idler, progress);
            }
        }
        if events::pending(m, idler)? {
            progress.remaining = Remaining::World;
        }
        Ok(false)
    })();
    result.unwrap_or_else(|error| {
        progress.remaining = Remaining::World;
        super::checked(Err(error));
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn a_wheel_with_focus_or_input_listeners_never_reaches_the_camera() {
        let m = Memory { base: 0 };
        let manager = Object::new(0x1a0);
        let scene = Scene { manager: manager.at(), scene: 0, gui_cursor: GuiPos::new(5, 9) };
        assert!(scene.allows_wheel(&m).unwrap());
        // A retained empty vector has identical non-null begin and end.
        manager.set(INPUT_LISTENERS, &8usize.to_le_bytes());
        manager.set(INPUT_LISTENERS + 8, &8usize.to_le_bytes());
        assert!(scene.allows_wheel(&m).unwrap());
        for field in [INPUT_BLOCKED, FILTER_OWNERS, EVENT_MODE, FOCUS, INPUT_LISTENERS + 8] {
            let old = m.u8(manager.at() + field).unwrap();
            manager.set(field, &[1]);
            // Neither the scene nor the event is valid: this must stop
            // before even touching the hit list or starting dispatch.
            assert_eq!(scene.scroll(&m, &mut None, 0).unwrap(), Wheel::World);
            manager.set(field, &[old]);
        }
    }
}
