//! A display-only page bypasses the sprite's Show method. Give the draw
//! list a share of each cold texture it needs, without showing the node
//! or changing its native position. The type outlives the node. The
//! device stream owns its own references once the list is submitted.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::sprite_type,
    points::{GameFunction, Point},
};
use std::cell::Cell;

const SHOW: usize = 0x15bd460;
const LOAD: GameFunction<1> = GameFunction::at(0x156e0a0);
const RELEASE: GameFunction<1> = GameFunction::at(0x156e800);
const TYPE: usize = 0x1b8;
const PATH_LENGTH: usize = 0x80;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(SHOW, "40 53 48 83 ec 20 48 8b 01 48 8b d9 ff 50 70 84 c0", "show a counted sprite"),
        Point::keep(0x15bd478, "48 8b bb b8 01 00 00 8b 87 88 02 00 00 85 c0 75 29 80 bf 8c 02 00 00 01 75 20 83 bf 58 02 00 00 ff 75 17 48 39 87 80 00 00 00 74 0e 48 8b cf e8 f4 0b fb ff 8b 87 88 02 00 00 ff c0 48 8d 54 24 30 89 87 88 02 00 00", "first visible sprite loads its texture")
            .uses(&[TYPE, sprite_type::SHOWN, sprite_type::LAZY, sprite_type::TEXTURE, PATH_LENGTH]),
        Point::keep(0x15bd513, "48 8b 8b b8 01 00 00 83 a9 88 02 00 00 01 75 0e 80 b9 8c 02 00 00 01 75 05 e8 cf 12 fb ff", "last sprite releases its texture"),
        Point::keep(LOAD, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41", "load a sprite type texture"),
        Point::keep(RELEASE, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 30 48 8b f9", "return a sprite type texture"),
    ]
}

pub(super) struct Textures<'a> {
    m: &'a Memory,
    held: Vec<usize>,
}

// Only the main thread draws the projected lists. Keep one reference per
// cold type across display turns until the next native interface pass.
// Take the vector out before calling game code, including during cleanup.
thread_local! {
    static HELD: Cell<Vec<usize>> = const { Cell::new(Vec::new()) };
}

pub(in crate::drawing) fn release_projection(m: &Memory) {
    drop(Textures::new(m));
}

impl<'a> Textures<'a> {
    pub(super) fn new(m: &'a Memory) -> Self {
        Self { m, held: HELD.take() }
    }

    pub(super) fn keep(mut self) {
        self.held.append(&mut HELD.take());
        HELD.set(std::mem::take(&mut self.held));
    }

    pub(super) fn prepare(&mut self, node: usize, flush: impl FnOnce()) -> Result<()> {
        let m = self.m;
        if m.vslot(node, 0x60)? != m.at(SHOW) {
            return Ok(());
        }
        let kind = m.ptr(node + TYPE)?;
        // Shields use their own atlas. Their type has no texture path,
        // so native Show also skips the lazy load regardless of the ID.
        if m.u8(kind + sprite_type::LAZY)? != 1 || m.i32(kind + sprite_type::TEXTURE)? != -1 || m.ptr(kind + PATH_LENGTH)? == 0 {
            return Ok(());
        }
        // Hide leaves the old wrapper at +0x1d8. Even native fallback
        // would dereference it after logging a missing texture.
        if m.u32(kind + sprite_type::SHOWN)? != 0 {
            return Err("cold sprite has no first show".into());
        }
        flush();
        LOAD.call(m, [kind])?;
        if m.i32(kind + sprite_type::TEXTURE)? == -1 {
            return Err("sprite texture did not load".into());
        }
        let count = m.u32(kind + sprite_type::SHOWN)?;
        m.write(kind + sprite_type::SHOWN, &(count + 1).to_le_bytes())?;
        self.held.push(kind);
        Ok(())
    }

    fn release(&self, kind: usize) -> Result<()> {
        let m = self.m;
        let left = m.u32(kind + sprite_type::SHOWN)?.checked_sub(1).ok_or("missing sprite reference")?;
        m.write(kind + sprite_type::SHOWN, &left.to_le_bytes())?;
        if left == 0 {
            RELEASE.call(m, [kind])?;
        }
        Ok(())
    }
}

impl Drop for Textures<'_> {
    fn drop(&mut self) {
        for &kind in &self.held {
            if let Err(error) = self.release(kind) {
                log_once!("drawing: projected sprite cleanup failed: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn load(kind: usize) {
        unsafe { *((kind + sprite_type::TEXTURE) as *mut i32) = 3 }
    }

    extern "C" fn release(kind: usize) {
        unsafe { *((kind + sprite_type::TEXTURE) as *mut i32) = -1 }
    }

    #[test]
    fn the_projected_list_owns_one_reference_across_frames_and_none_after_handoff() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(LOAD.rva(), load as *const ()).function(RELEASE.rva(), release as *const ());
        let m = image.memory();
        let class = Object::new(0x68).u64(0x60, m.at(SHOW) as u64);
        let kind = Object::new(0x290).u64(PATH_LENGTH, 8).i32(sprite_type::TEXTURE, -1).u8(sprite_type::LAZY, 1);
        let node = Object::new(0x1c0).u64(0, class.at() as u64).u64(TYPE, kind.at() as u64);
        let shown = || m.u32(kind.at() + sprite_type::SHOWN).unwrap();
        let texture = || m.i32(kind.at() + sprite_type::TEXTURE).unwrap();
        for frame in 0..3 {
            let mut textures = Textures::new(m);
            textures.prepare(node.at(), || assert_eq!(frame, 0)).unwrap();
            textures.prepare(node.at(), || panic!("loaded twice")).unwrap();
            assert_eq!(shown(), 1);
            assert_eq!(texture(), 3);
            textures.keep();
        }
        release_projection(m);
        assert_eq!(shown(), 0);
        assert_eq!(texture(), -1);

        // An aborted list drops its own reference. A native Show that
        // took another share must still have a live texture afterwards.
        let mut textures = Textures::new(m);
        textures.prepare(node.at(), || {}).unwrap();
        kind.set(sprite_type::SHOWN, &2u32.to_le_bytes());
        drop(textures);
        assert_eq!(shown(), 1);
        assert_eq!(texture(), 3);

        kind.set(sprite_type::TEXTURE, &(-1i32).to_le_bytes());
        assert!(Textures::new(m).prepare(node.at(), || panic!("unbalanced load")).is_err());
        kind.set(PATH_LENGTH, &0usize.to_le_bytes());
        Textures::new(m).prepare(node.at(), || panic!("shield uses an atlas")).unwrap();
        assert_eq!(shown(), 1);
    }
}
