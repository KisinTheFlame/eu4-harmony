//! The minimap widget has two independent updates. Its image comes from
//! the world. Its outline and left-button handler only need the live camera.
use super::{current_widget, is_current};
use crate::drawing::{main_owns_presentation, staged};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{GuiElement, InGameIdler},
    points::{GameFunction, Point},
};

use std::cell::Cell;

const CLASS: usize = 0x1d58d58;
const OUTLINE: GameFunction<1> = GameFunction::at(0x10b7fa0);
pub const MINIMAP_INPUT: GameFunction<2> = GameFunction::at(0x10b8ad0);
const MAP: usize = 0x1f8;
const CAMERA: usize = 0x200;
const MAP_CAMERA: usize = 0x20;
const HIT: usize = 0x8f;
const MASK: usize = 0xa8;
const HANDLED: usize = 0x54;

pub(super) fn points() -> Vec<Point> {
    let points = vec![
        Point::keep(0x10b68ad, "48 8d 05 a4 24 ca 00 48 89 07", "minimap image widget class").uses(&[CLASS]),
        Point::method(CLASS, 0x40, OUTLINE.rva(), "minimap camera outline"),
        Point::method(CLASS, GuiElement::INPUT, MINIMAP_INPUT.rva(), "minimap camera input"),
        Point::keep(OUTLINE, "48 8b c4 48 89 58 10 48 89 70 20", "update both visible parts of the minimap outline"),
        Point::keep(0x10b7fd2, "48 8b 86 00 02 00 00", "camera used to outline the viewport").uses(&[CAMERA]),
        Point::keep(MINIMAP_INPUT, "40 55 56 48 83 ec 58 83 7a 50 00 48 8b ea", "minimap left press"),
        Point::keep(0x10b8af4, "83 7a 14 03 0f 85 54 01 00 00 83 7a 18 01 0f 85 4a 01 00 00", "minimap ignores other mouse events"),
        Point::keep(0x10b8ae7, "80 b9 8f 00 00 00 00 0f 84 5e 01 00 00", "minimap press requires a qualified hit").uses(&[HIT]),
        Point::keep(0x10b8c00, "48 8b 8e f8 01 00 00 f3 0f 59 d1 0f 57 c9 48 8b 49 20", "minimap press targets the graphical map camera")
            .uses(&[MAP, MAP_CAMERA]),
        Point::keep(0x10b8c47, "0f b7 86 a8 00 00 00 66 09 45 54", "minimap press consumption mask").uses(&[MASK, HANDLED]),
    ];
    #[cfg(feature = "dev")]
    let points = {
        let mut points = points;
        points.push(
            Point::keep(
                0x10b801b,
                "f3 0f 10 86 10 02 00 00 0f 2e c1 7a 24 75 22 f3 0f 10 86 14 02 00 00 0f 2e c2 7a 15 75 13 f3 0f 10 86 18 02 00 00",
                "minimap cached camera coordinates and height",
            )
            .uses(&[VIEW, VIEW + 4, VIEW + 8]),
        );
        points
    };
    points
}

fn live(m: &Memory, idler: usize, widget: usize) -> Result<bool> {
    if m.ptr(widget)? != m.at(CLASS) || m.u8(widget + GuiElement::DEAD)? != 0 || m.u8(widget + GuiElement::VISIBLE)? == 0 {
        return Ok(false);
    }
    let camera = m.ptr(idler + InGameIdler::CAMERA)?;
    let map = m.ptr(widget + MAP)?;
    Ok(camera != 0 && map != 0 && m.ptr(widget + CAMERA)? == camera && m.ptr(map + MAP_CAMERA)? == camera)
}

pub(in crate::drawing) fn follow_camera(m: &Memory, idler: usize) -> Result<()> {
    if let Some(widget) = current_widget(m, idler) {
        if live(m, idler, widget)? {
            #[cfg(feature = "dev")]
            let sequence = staged::current_sequence(idler);
            OUTLINE.call(m, [widget])?;
            #[cfg(feature = "dev")]
            if let Some(sequence) = sequence.filter(|&s| trace() && staged::resource_frame_current(s) && is_current(m, idler, widget)) {
                trace_outline(m, widget, sequence)?;
            }
        }
    }
    Ok(())
}

thread_local! {
    // A release remains in the native queue. It can accompany later
    // navigation on this publication only if its press was local too.
    static LAST_PRESS: Cell<Option<u64>> = const { Cell::new(None) };
}

pub fn minimap_pressed(idler: usize) -> bool {
    LAST_PRESS.get().is_some_and(|sequence| staged::current_sequence(idler) == Some(sequence))
}

/// Called only for the first qualified owner. Reuse the native widget's
/// coordinate conversion, strict edge test, height and camera lock checks.
pub fn press_minimap(m: &Memory, idler: usize, owner: usize, event: usize) -> Result<bool> {
    let Some(sequence) = staged::current_sequence(idler) else { return Ok(false) };
    if !main_owns_presentation() || !is_current(m, idler, owner) || !live(m, idler, owner)? || m.u16(owner + MASK)? & 1 == 0 {
        return Ok(false);
    }
    let accepted = dispatch(m, owner, event, || staged::resource_frame_current(sequence) && is_current(m, idler, owner))?;
    if accepted {
        LAST_PRESS.set(Some(sequence));
        #[cfg(feature = "dev")]
        if trace() {
            log!("drawing: minimap press accepted sequence={sequence}");
        }
    }
    Ok(accepted)
}

fn dispatch(m: &Memory, widget: usize, event: usize, valid: impl FnOnce() -> bool) -> Result<bool> {
    let saved = m.u8(widget + HIT)?;
    m.write(widget + HIT, &[1])?;
    let called = MINIMAP_INPUT.call(m, [widget, event]);
    if !valid() {
        return Ok(false);
    }
    m.write(widget + HIT, &[saved])?;
    called?;
    Ok(m.u16(event + HANDLED)? & 1 != 0)
}

#[cfg(feature = "dev")]
const VIEW: usize = 0x210;

#[cfg(feature = "dev")]
fn trace() -> bool {
    static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var("EU4_HARMONY_DEV_CAMERA_INPUT").as_deref() == Ok("1"));
    *ENABLED
}

#[cfg(feature = "dev")]
fn trace_outline(m: &Memory, widget: usize, sequence: u64) -> Result<()> {
    thread_local! {
        static LAST: Cell<Option<[u32; 3]>> = const { Cell::new(None) };
    }
    let view = [m.u32(widget + VIEW)?, m.u32(widget + VIEW + 4)?, m.u32(widget + VIEW + 8)?];
    if LAST.replace(Some(view)) != Some(view) {
        let [x, z, height] = view.map(f32::from_bits);
        log!("drawing: minimap outline sequence={sequence} x={x} z={z} height={height}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn press(widget: usize, event: usize) -> usize {
        // SAFETY: dispatch passes the two writable objects owned by the test.
        unsafe { *((event + HANDLED) as *mut u8) = *((widget + HIT) as *const u8) };
        0
    }

    #[test]
    fn a_minimap_press_borrows_the_hit_bit_only_while_the_same_scene_survives() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(MINIMAP_INPUT.rva(), press as *const ());
        let m = image.memory();
        let widget = Object::new(HIT + 1);
        let event = Object::new(HANDLED + 2);
        assert!(dispatch(m, widget.at(), event.at(), || true).unwrap());
        assert_eq!(m.u8(widget.at() + HIT).unwrap(), 0);
        assert!(!dispatch(m, widget.at(), event.at(), || {
            widget.set(HIT, &[7]);
            false
        })
        .unwrap());
        assert_eq!(m.u8(widget.at() + HIT).unwrap(), 7);
    }

    #[test]
    fn hidden_or_replaced_widgets_cannot_follow_or_target_the_camera() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let m = Memory { base: 0 };
        let idler = Object::new(InGameIdler::CAMERA + 8).u64(InGameIdler::CAMERA, 9);
        let map = Object::new(MAP_CAMERA + 8).u64(MAP_CAMERA, 9);
        let widget = Object::new(CAMERA + 8).u64(0, CLASS as u64).u64(MAP, map.at() as u64).u64(CAMERA, 9).u8(GuiElement::VISIBLE, 1);
        assert!(live(&m, idler.at(), widget.at()).unwrap());
        for (target, offset, wrong) in
            [(&widget, GuiElement::DEAD, 1), (&widget, GuiElement::VISIBLE, 0), (&widget, CAMERA, 7), (&idler, InGameIdler::CAMERA, 8), (&map, MAP_CAMERA, 3)]
        {
            let saved = m.u8(target.at() + offset).unwrap();
            target.set(offset, &[wrong]);
            assert!(!live(&m, idler.at(), widget.at()).unwrap());
            target.set(offset, &[saved]);
        }
    }
}
