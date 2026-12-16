//! Geometry queries that cannot start a texture load.
use super::native;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::{classes, sprite_type},
    points::Point,
};

pub(super) const NODE_SIZE: usize = 0x180;
pub(super) const TILED_SIZE: usize = 0x162edf0;
const STRETCHED_SIZE: usize = 0x162f0a0;
const ICON_SIZE: usize = 0x1558d80;
const IMAGE_SIZE: usize = 0x15bd8b0;
const ICON_SPRITE: usize = 0x1b0;
pub(super) const IMAGE_SPRITE: usize = 0x1b8;
const SPRITE_SIZE: usize = 0x78;
const READ_SIZE: usize = 0x156da40;
pub(super) const CACHED_SIZE: usize = 0xa8;
pub(super) const ANIMATIONS: usize = 0x150;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::CONTAINER, NODE_SIZE, 0x1148120, "window container dimensions"),
        Point::keep(0x1571540usize, "40 53 48 83 ec 20 48 8b 89 68 01 00 00 48 8b da 48 8b 01 ff 90 80 01 00 00", "background node dimensions")
            .uses(&[native::ATTACHED_NODE, NODE_SIZE]),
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
        Point::keep(READ_SIZE, "48 89 5c 24 08 57 48 83 ec 20 83 b9 a8 00 00 00 00", "cached sprite dimensions").uses(&[CACHED_SIZE]),
        Point::keep(0x156e15c, "49 8b 86 58 01 00 00 49 2b 86 50 01 00 00", "sprite animations on texture load").uses(&[ANIMATIONS, ANIMATIONS + 8]),
    ]
}

/// Releasing the last reference and showing a lazy sprite again can
/// rebuild its effects and call animation handlers, even if warm on entry.
pub(super) fn static_sprite(m: &Memory, sprite: usize) -> Result<bool> {
    Ok(m.ptr(sprite + ANIMATIONS)? == m.ptr(sprite + ANIMATIONS + 8)?)
}

/// Layout can hide and show images as well as measure them.
pub(super) fn can_relayout(m: &Memory, node: usize) -> Result<bool> {
    if !measured(m, node)? {
        return Ok(false);
    }
    if m.vslot(node, NODE_SIZE)? != m.at(IMAGE_SIZE) {
        return Ok(true);
    }
    let sprite = m.ptr(node + IMAGE_SPRITE)?;
    Ok(m.u8(sprite + sprite_type::LAZY)? != 1 || static_sprite(m, sprite)?)
}

/// Resolving a sprite's size for the first time can load a texture. Leave
/// that case and unknown size methods to the ordinary update.
pub(super) fn measured(m: &Memory, node: usize) -> Result<bool> {
    if node == 0 {
        return Ok(false);
    }
    let size = m.vslot(node, NODE_SIZE)?;
    let sprite = if size == m.at(ICON_SIZE) {
        m.ptr(node + ICON_SPRITE)?
    } else if size == m.at(IMAGE_SIZE) {
        m.ptr(node + IMAGE_SPRITE)?
    } else {
        return Ok(size == m.at(TILED_SIZE) || size == m.at(STRETCHED_SIZE));
    };
    Ok(sprite != 0 && m.vslot(sprite, SPRITE_SIZE)? == m.at(READ_SIZE) && m.u64(sprite + CACHED_SIZE)? != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;
    #[test]
    fn an_unmeasured_sprite_must_not_trigger_lazy_loading() {
        let m = Memory { base: 0 };
        let sprite = Object::new(0x290).points_to(0, Object::new(SPRITE_SIZE + 8).u64(SPRITE_SIZE, m.at(READ_SIZE) as u64));
        let node = Object::new(IMAGE_SPRITE + 8)
            .points_to(0, Object::new(NODE_SIZE + 8).u64(NODE_SIZE, m.at(IMAGE_SIZE) as u64))
            .u64(IMAGE_SPRITE, sprite.at() as u64);
        assert!(!measured(&m, node.at()).unwrap());
        sprite.set(CACHED_SIZE, &144u32.to_le_bytes());
        assert!(measured(&m, node.at()).unwrap());
        sprite.set(sprite_type::LAZY, &[1]);
        assert!(can_relayout(&m, node.at()).unwrap());
        sprite.set(ANIMATIONS + 8, &16usize.to_le_bytes());
        assert!(!can_relayout(&m, node.at()).unwrap());
        assert!(measured(&m, node.at()).unwrap());
    }
}
