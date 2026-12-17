//! Inspect live GUI sprites under presentation ownership. Measurement
//! must be read-only. Visibility changes keep the game's paired Show/Hide
//! calls, which may release a texture and acquire it again during layout.
use super::{texture_ready, Readiness};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::{classes, sprite_type},
    points::Point,
};

const NODE_SIZE: usize = 0x180;
const TILED_SIZE: usize = 0x162edf0;
const STRETCHED_SIZE: usize = 0x162f0a0;
const ICON_SIZE: usize = 0x1558d80;
const IMAGE_SIZE: usize = 0x15bd8b0;
const ICON_SPRITE: usize = 0x1b0;
const IMAGE_SPRITE: usize = 0x1b8;
const SPRITE_SIZE: usize = 0x78;
const READ_SIZE: usize = 0x156da40;
const CACHED_SIZE: usize = 0xa8;
const ANIMATIONS: usize = 0x150;
const SHIELD: usize = 0x1d7e848;
const SHIELD_TYPE: usize = 0x1d6ac00;
const TEXTURE_PATH_LENGTH: usize = 0x80;
const TEXTURE_WRAPPER: usize = 0x1d8;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x13a8e26, "48 8d 05 1b 5a 9d 00", "row shield").uses(&[SHIELD]),
        Point::keep(0x15bd49b, "48 39 87 80 00 00 00", "sprite with an explicit texture path").uses(&[TEXTURE_PATH_LENGTH]),
        Point::keep(0x12329ee, "48 8d 05 0b 82 b3 00", "row shield type").uses(&[SHIELD_TYPE]),
        Point::method(classes::IMAGE_TYPE, SPRITE_SIZE, READ_SIZE, "sprite size"),
        Point::method(SHIELD_TYPE, SPRITE_SIZE, 0x1233dc0, "shield size"),
        Point::keep(TILED_SIZE, "48 8b 81 d8 01 00 00 48 89 02 48 8b c2 c3", "fixed background dimensions"),
        Point::keep(STRETCHED_SIZE, "48 8b 81 b4 01 00 00 48 89 02 48 8b c2 c3", "stretched background dimensions"),
        Point::keep(
            ICON_SIZE,
            "48 89 5c 24 18 57 48 83 ec 30 48 8b d9 0f 29 74 24 20 48 8b 89 b0 01 00 00 48 8b fa 48 8d 54 24 40 48 8b 01 ff 50 78",
            "icon dimensions from sprite",
        )
        .uses(&[ICON_SPRITE, SPRITE_SIZE]),
        Point::keep(IMAGE_SIZE, "40 53 48 83 ec 50 0f 29 74 24 40 0f 57 c0", "image dimensions from sprite"),
        Point::keep(0x15bd8d5usize, "48 8b 89 b8 01 00 00", "image sprite type").uses(&[IMAGE_SPRITE]),
        Point::keep(
            READ_SIZE,
            "48 89 5c 24 08 57 48 83 ec 20 83 b9 a8 00 00 00 00 48 8b fa 48 8b d9 75 32 83 b9 ac 00 00 00 00 75 29",
            "cached sprite dimensions",
        )
        .uses(&[CACHED_SIZE, CACHED_SIZE + 4]),
        Point::keep(0x156e15c, "49 8b 86 58 01 00 00 49 2b 86 50 01 00 00", "sprite animations on texture load").uses(&[ANIMATIONS, ANIMATIONS + 8]),
    ];
    for class in [classes::IMAGE, SHIELD] {
        points.extend([
            Point::method(class, 0x60, 0x15bd460, "show image"),
            Point::method(class, 0x68, 0x15bd500, "hide image"),
            Point::method(class, 0x70, 0x1148230, "image visibility"),
            Point::method(class, 0x168, 0x15ba180, "position image when shown"),
            Point::method(class, NODE_SIZE, IMAGE_SIZE, "image dimensions"),
        ]);
    }
    points
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Measure,
    Relayout,
    RowVisibility,
    Blink,
}

/// Re-read on every use. The last Hide releases the texture and resets
/// its index, but leaves the old wrapper address in the shared type.
fn visibility(m: &Memory, sprite: usize, operation: Operation) -> Result<Readiness> {
    let lazy = m.u8(sprite + sprite_type::LAZY)? == 1;
    // A later Show in the same layout may reload even a warm type. Never
    // let that invoke animation handlers, or blink an animated caret.
    if (lazy || operation == Operation::Blink) && m.ptr(sprite + ANIMATIONS)? != m.ptr(sprite + ANIMATIONS + 8)? {
        return Ok(Readiness::Native);
    }
    if !lazy || m.ptr(sprite + TEXTURE_PATH_LENGTH)? == 0 {
        return Ok(Readiness::Ready);
    }
    if m.i32(sprite + sprite_type::TEXTURE)? == -1 {
        // Let an ordinary hidden caret or bar recover through its native
        // Show. A positive count suppresses that load. Keep cold rows
        // with the full input pass before any listener can run.
        return Ok(if operation != Operation::RowVisibility && m.u32(sprite + sprite_type::SHOWN)? == 0 { Readiness::Ready } else { Readiness::Native });
    }
    Ok(if texture_ready(m, sprite + TEXTURE_WRAPPER)? { Readiness::Ready } else { Readiness::Native })
}

/// Check the methods that will actually run. A size query with both
/// dimensions zero can load and then release a texture on its own.
pub fn check(m: &Memory, node: usize, operation: Operation) -> Result<Readiness> {
    if node == 0 {
        return Ok(Readiness::Native);
    }
    if matches!(operation, Operation::RowVisibility | Operation::Blink) {
        let class = m.ptr(node)?;
        let row = operation == Operation::RowVisibility;
        if class != m.at(classes::IMAGE) && !(row && class == m.at(SHIELD)) {
            return Ok(Readiness::Native);
        }
        let sprite = m.ptr(node + IMAGE_SPRITE)?;
        if sprite == 0 {
            return Ok(Readiness::Native);
        }
        let kind = m.ptr(sprite)?;
        // Shields have a direct size reader, independent of the cache.
        if !(row && kind == m.at(SHIELD_TYPE)) && (kind != m.at(classes::IMAGE_TYPE) || m.u64(sprite + CACHED_SIZE)? == 0) {
            return Ok(Readiness::Native);
        }
        return visibility(m, sprite, operation);
    }
    let size = m.vslot(node, NODE_SIZE)?;
    let sprite = if size == m.at(ICON_SIZE) {
        m.ptr(node + ICON_SPRITE)?
    } else if size == m.at(IMAGE_SIZE) {
        m.ptr(node + IMAGE_SPRITE)?
    } else {
        return Ok(if size == m.at(TILED_SIZE) || size == m.at(STRETCHED_SIZE) { Readiness::Ready } else { Readiness::Native });
    };
    if sprite == 0 || m.vslot(sprite, SPRITE_SIZE)? != m.at(READ_SIZE) || m.u64(sprite + CACHED_SIZE)? == 0 {
        return Ok(Readiness::Native);
    }
    // Icon Show and Hide do not manage lazy texture references.
    if operation == Operation::Measure || size == m.at(ICON_SIZE) {
        return Ok(Readiness::Ready);
    }
    visibility(m, sprite, operation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::tests::declared;
    use eu4_harmony_core_native::{points::register_checked, test_image::Object};

    #[test]
    fn an_unmeasured_sprite_must_not_trigger_lazy_loading() {
        register_checked(&declared());
        let m = Memory { base: 0 };
        let sprite = Object::new(0x290).points_to(0, Object::new(SPRITE_SIZE + 8).u64(SPRITE_SIZE, m.at(READ_SIZE) as u64));
        let node = Object::new(IMAGE_SPRITE + 8)
            .points_to(0, Object::new(NODE_SIZE + 8).u64(NODE_SIZE, m.at(IMAGE_SIZE) as u64))
            .u64(IMAGE_SPRITE, sprite.at() as u64);
        let ready = |operation| check(&m, node.at(), operation).unwrap().ready();
        assert!(!ready(Operation::Measure));
        sprite.set(CACHED_SIZE, &144u32.to_le_bytes());
        assert!(ready(Operation::Measure));
        sprite.set(sprite_type::LAZY, &[1]);
        assert!(ready(Operation::Relayout));
        sprite.set(ANIMATIONS + 8, &16usize.to_le_bytes());
        assert!(!ready(Operation::Relayout));
        assert!(ready(Operation::Measure));
        let icon =
            Object::new(ICON_SPRITE + 8).points_to(0, Object::new(NODE_SIZE + 8).u64(NODE_SIZE, m.at(ICON_SIZE) as u64)).u64(ICON_SPRITE, sprite.at() as u64);
        assert!(check(&m, icon.at(), Operation::Relayout).unwrap().ready());
        sprite.set(CACHED_SIZE, &0u64.to_le_bytes());
        assert!(!check(&m, icon.at(), Operation::Relayout).unwrap().ready());
    }

    #[test]
    fn a_last_hide_can_leave_a_stale_wrapper_and_a_caret_can_show_again() {
        register_checked(&declared());
        let m = Memory { base: 0x140000000 };
        let wrapper = Object::new(8).u64(0, 1);
        let kind = Object::new(0x290)
            .u64(0, m.at(classes::IMAGE_TYPE) as u64)
            .u8(sprite_type::LAZY, 1)
            .u64(TEXTURE_PATH_LENGTH, 20)
            .u64(TEXTURE_WRAPPER, wrapper.at() as u64);
        let image = Object::new(IMAGE_SPRITE + 8).u64(0, m.at(classes::IMAGE) as u64).u64(IMAGE_SPRITE, kind.at() as u64);
        let row = || check(&m, image.at(), Operation::RowVisibility).unwrap().ready();
        let blink = || check(&m, image.at(), Operation::Blink).unwrap().ready();
        assert!(!row());
        kind.set(CACHED_SIZE, &20u32.to_le_bytes());
        assert!(row());
        wrapper.set(0, &0u64.to_le_bytes());
        assert!(!row());
        wrapper.set(0, &1u64.to_le_bytes());
        kind.set(sprite_type::SHOWN, &1u32.to_le_bytes());
        assert!(row());
        kind.set(ANIMATIONS + 8, &16usize.to_le_bytes());
        assert!(!row() && !blink());
        kind.set(sprite_type::LAZY, &[0]);
        assert!(row() && !blink());
        kind.set(sprite_type::LAZY, &[1]);
        kind.set(ANIMATIONS + 8, &0usize.to_le_bytes());
        kind.set(sprite_type::TEXTURE, &(-1i32).to_le_bytes());
        kind.set(TEXTURE_WRAPPER, &1usize.to_le_bytes());
        assert!(!row() && !blink());
        kind.set(sprite_type::SHOWN, &0u32.to_le_bytes());
        assert!(!row() && blink());
        kind.set(TEXTURE_PATH_LENGTH, &0u64.to_le_bytes());
        assert!(row());
    }
}
