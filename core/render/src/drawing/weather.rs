//! The native generator consumes the province rectangles and advances the
//! two weather histories together. Its last two calls only transfer pixels.
//! Keep creation and synchronous rebuilds in place. A scheduled rebuild can
//! defer both updates once the complete pair is owned.
use super::textures::{Extent, Image as _, Renderer, Texture, TEXEL_BYTES, UPDATE_TEXTURE, WEATHER};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::cell::Cell;
use std::sync::Mutex;

const LAYERS: usize = 0x14a0;
const FOG: usize = 0x208;
const MUD: usize = 0x1a8;
const FOG_PIXELS: usize = 0x2458fd0;
const MUD_PIXELS: usize = 0x2458fc8;
const AFTER_FOG: usize = 0x12efe03;
const AFTER_MUD: usize = 0x12eff21;
const TRANSFER_TEXTURE: GameFunction<5> = GameFunction::at(0x12ef4e0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x12dabc9, "48 8d 91 a0 14 00 00 45 0f b6 c1 48 8b 49 08 48 8b 89 88 00 00 00 e8 5c 52 01 00", "weather layers in the map passes").uses(&[LAYERS]),
        Point::keep(0x12eff03, "4c 8d 87 a8 01 00 00 40 88 74 24 20 48 8d 97 08 02 00 00 4c 8b cb 48 8b cd e8 af f6 ff ff", "fog and mud texture slots at generation").uses(&[FOG, MUD]),
        Point::keep(AFTER_MUD, "48 8b 03 48 8b 6c 24 60", "return after the mud transfer"),
        Point::keep(0x12ef6e9, "4c 8b 3d e0 98 16 01 4c 89 7d b0 4d 85 ff 75 45", "persistent fog and snow pixels").uses(&[FOG_PIXELS]),
        Point::keep(0x12ef73e, "4c 8b 35 83 98 16 01 4c 89 75 88 4d 85 f6 75 45", "persistent fog and monsoon pixels").uses(&[MUD_PIXELS]),
        Point::keep(0x12efdeb, "48 8b 55 78 45 8b cd 48 8b 4d 70 4d 8b c7 44 89 64 24 20 e8 dd f6 ff ff", "first transfer with both weather images complete"),
        Point::keep(AFTER_FOG, "4c 8b 45 88 45 8b cd 48 8b 95 80 00 00 00 48 8b 4d 70 44 89 a5 90 00 00 00 48 81 c4 28 01 00 00 41 5f 41 5e 41 5d 41 5c 5f 5e 5b 5d e9 ac f6 ff ff", "unconditional tail transfer of the mud image"),
        Point::replace_hook(TRANSFER_TEXTURE, "48 89 5c 24 08 48 89 74 24 10", "create or update one weather texture", &TRANSFER),
        Point::keep(0x12ef507, "44 8b 94 24 a0 00 00 00 8d 48 0b 44 89 4c 24 30 45 33 c9 4c 89 4c 24 48 44 89 54 24 34 c7 44 24 38 01 00 00 00 48 c7 44 24 3c 0b 00 00 00 c6 44 24 44 01", "map texture dimensions and format"),
        Point::keep(0x12ef579, "48 8b 05 a0 1d ce 00 41 0f 95 c1 ff d0 48 89 06", "create a map texture with initial pixels and store its wrapper"),
        Point::keep(0x12ef59b, "44 8b 8c 24 a0 00 00 00 45 8b c3 48 89 44 24 28 48 8b d3 c7 44 24 20 04 00 00 00 ff 15 bc 1d ce 00", "weather transfer height, width, texture and texel size").uses(&[TEXEL_BYTES, UPDATE_TEXTURE]),
    ]
}

// The province colors and weather both create format 0xb with one level,
// initial pixels and the same dimensions in the descriptor and source.
pub(super) fn create(m: &Memory, slot: usize, renderer: Renderer, size: Extent, pixels: &[u8]) -> Result<()> {
    if !super::on_main() || size.byte_len()? != pixels.len() {
        return Err("invalid map texture creation".into());
    }
    TRANSFER_TEXTURE.call(m, [renderer.0, slot, pixels.as_ptr() as usize, size.width as usize, size.height as usize])?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Handles {
    pub(super) fog: Texture,
    pub(super) mud: Texture,
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct Image {
    size: Extent,
    fog: Vec<u8>,
    mud: Vec<u8>,
}

// The generator allocates both globals only once, including across device
// restores. Remember the actual transfer size, never a map or buffer pointer.
// A change in dimensions cannot authorize a larger read of either allocation.
#[derive(Default)]
struct Layout {
    allocation: Option<Extent>,
    current: Option<Extent>,
}

impl Layout {
    fn observe(&mut self, size: Extent) {
        let original = *self.allocation.get_or_insert(size);
        self.current = (original == size).then_some(size);
    }
}

static LAYOUT: Mutex<Layout> = Mutex::new(Layout { allocation: None, current: None });

fn current_size() -> Result<Extent> {
    LAYOUT.lock().unwrap_or_else(|e| e.into_inner()).current.ok_or_else(|| "no matching weather allocation".into())
}

impl Image {
    fn copy(m: &Memory, size: Extent, fog: usize, mud: usize) -> Result<Self> {
        let bytes = size.byte_len()?;
        Ok(Self { size, fog: m.bytes(fog, bytes)?, mud: m.bytes(mud, bytes)? })
    }
}

impl super::textures::Image for Image {
    type Handles = Handles;
    const NAME: &'static str = "fog and weather images";

    fn handles(m: &Memory, layers: usize) -> Result<Handles> {
        let base = layers + LAYERS;
        Ok(Handles { fog: Texture::read(m, base + FOG)?, mud: Texture::read(m, base + MUD)? })
    }

    fn resolve(&self, m: &Memory, layers: usize, renderer: Renderer) -> Result<Handles> {
        let base = layers + LAYERS;
        Ok(Handles {
            fog: Texture::resolve(m, base + FOG, renderer, self.size, &self.fog)?,
            mud: Texture::resolve(m, base + MUD, renderer, self.size, &self.mud)?,
        })
    }

    fn read(m: &Memory, _layers: usize) -> Result<Self> {
        let size = current_size()?;
        Self::copy(m, size, m.ptr(m.at(FOG_PIXELS))?, m.ptr(m.at(MUD_PIXELS))?)
    }

    fn upload(&self, handles: Handles, mut upload: impl FnMut(Texture, Extent, &[u8]) -> Result<()>) -> Result<()> {
        upload(handles.fog, self.size, &self.fog)?;
        upload(handles.mud, self.size, &self.mud)?;
        #[cfg(feature = "dev")]
        {
            // Nonzero pixels and active fades distinguish an exercised
            // weather channel from a byte match on a blank image.
            let nonzero = |pixels: &[u8], channel: usize| pixels.chunks_exact(TEXEL_BYTES).filter(|p| p[channel] != 0).count();
            let blending = |pixels: &[u8]| pixels.chunks_exact(TEXEL_BYTES).filter(|p| p[0] != p[1]).count();
            log!(
                "drawing: fog and weather submitted, {}x{}, nonzero A {} R {} snow {} mud {}, changing snow {} mud {}",
                self.size.width,
                self.size.height,
                nonzero(&self.fog, 3),
                nonzero(&self.fog, 2),
                nonzero(&self.fog, 1),
                nonzero(&self.mud, 1),
                blending(&self.fog),
                blending(&self.mud)
            );
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Transfer {
    renderer: Renderer,
    slot: usize,
    source: usize,
    size: Extent,
}

impl Transfer {
    fn stage(self, m: &Memory, layers: usize) -> Result<Self> {
        if self.slot != layers + LAYERS + FOG || self.source != m.ptr(m.at(FOG_PIXELS))? || self.size != current_size()? {
            return Err("unexpected fog transfer".into());
        }
        let handles = Image::handles(m, layers)?;
        let mud = m.ptr(m.at(MUD_PIXELS))?;
        let image = Image::copy(m, self.size, self.source, mud)?;
        WEATHER.stage(image, handles, self.renderer);
        Ok(Self { slot: layers + LAYERS + MUD, source: mud, ..self })
    }
}

#[derive(Clone, Copy)]
enum Pass {
    Prepare(usize),
    ExpectMud(Transfer),
    Suffix,
}

thread_local! {
    static PASS: Cell<Option<Pass>> = const { Cell::new(None) };
}

pub(super) fn preparing() -> bool {
    PASS.get().is_some()
}

pub(super) fn prepare<T>(layers: usize, run: impl FnOnce() -> T) -> T {
    struct Restore(Option<Pass>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PASS.set(self.0);
        }
    }
    let _restore = Restore(PASS.replace(Some(Pass::Prepare(layers))));
    run()
}

replace_hook! {
    TRANSFER(ctx) => {
        let m = eu4_harmony_core_native::hooked_memory();
        let caller = unsafe { *(ctx.stack_addr(0) as *const usize) };
        // Submission may enter the same helper to create a missing texture.
        if caller != m.at(AFTER_FOG) && caller != m.at(AFTER_MUD) {
            return Replace::Original;
        }
        let height = unsafe { *(ctx.stack_addr(0x28) as *const u32) };
        let size = Extent { width: ctx.r9 as u32, height };
        let call = Transfer { renderer: Renderer(ctx.rcx), slot: ctx.rdx, source: ctx.r8, size };
        if caller == m.at(AFTER_FOG) {
            LAYOUT.lock().unwrap_or_else(|e| e.into_inner()).observe(size);
        }
        if super::producing_layers() || (super::on_sim() && super::panels::uses_ordered_inputs()) {
            // Both arrays are complete at the first transfer. The second
            // helper is a tail call, returning directly to the pass.
            WEATHER.invalidate_pixels();
            return Replace::Return;
        }
        if caller == m.at(AFTER_FOG) {
            if let Some(Pass::Prepare(layers)) = PASS.get() {
                match call.stage(&m, layers) {
                    Ok(mud) => {
                        PASS.set(Some(Pass::ExpectMud(mud)));
                        return Replace::Return;
                    }
                    Err(e) => log!("drawing: using native weather transfers: {e}"),
                }
            }
        }
        if let Some(Pass::ExpectMud(expected)) = PASS.get() {
            PASS.set(Some(Pass::Suffix));
            if caller == m.at(AFTER_MUD) && call == expected {
                return Replace::Return;
            }
            // Preserve the first transfer if the second is not the one
            // preflighted. Never swallow an unrelated or synchronous call.
            WEATHER.flush_inline(&m);
        }
        WEATHER.reset();
        Replace::Original
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_rectangles_retain_history_and_untouched_pixels_in_both_images() {
        let m = Memory { base: 0 };
        let size = Extent { width: 3, height: 2 };
        let mut fog = [9u8; 24];
        let mut mud = [17u8; 24];
        fog[8..12].copy_from_slice(&[20, 100, 33, 127]);
        mud[8..12].copy_from_slice(&[90, 0, 33, 127]);
        let first = Image::copy(&m, size, fog.as_ptr() as usize, mud.as_ptr() as usize).unwrap();
        for pixels in [&mut fog, &mut mud] {
            for p in pixels.chunks_exact_mut(TEXEL_BYTES) {
                p[0] = p[1];
            }
            pixels[9..12].copy_from_slice(&[45, 19, 255]);
        }
        let second = Image::copy(&m, size, fog.as_ptr() as usize, mud.as_ptr() as usize).unwrap();
        fog.fill(0);
        mud.fill(0);
        assert_eq!(&first.fog[8..12], &[20, 100, 33, 127]);
        assert_eq!(&first.mud[8..12], &[90, 0, 33, 127]);
        assert_eq!(&second.fog[8..12], &[100, 45, 19, 255]);
        assert_eq!(&second.mud[8..12], &[0, 45, 19, 255]);
        assert_eq!(&second.fog[12..], &[9; 12]);
        assert_eq!(&second.mud[12..], &[17; 12]);
    }

    #[test]
    fn full_images_require_two_sources_and_a_valid_native_allocation_size() {
        let m = Memory { base: 0 };
        assert_eq!(Extent { width: 704, height: 256 }.byte_len().unwrap(), 720_896);
        for (width, height) in [(0, 1), (1, 0), (1 << 29, 1), (65536, 65536), (u32::MAX, u32::MAX)] {
            assert!(Extent { width, height }.byte_len().is_err());
        }
        let pixels = [0u8; 4];
        assert!(Image::copy(&m, Extent { width: 1, height: 1 }, pixels.as_ptr() as usize, 0).is_err());
    }

    #[test]
    fn a_changed_transfer_size_invalidates_cold_reads_too() {
        let mut layout = Layout::default();
        let first = Extent { width: 704, height: 256 };
        layout.observe(first);
        assert_eq!(layout.current, Some(first));
        for width in [512, 1024] {
            layout.observe(Extent { width, ..first });
            assert_eq!(layout.current, None);
        }
        layout.observe(first);
        assert_eq!(layout.current, Some(first));
    }

    #[test]
    fn only_the_scheduled_pass_can_defer_updates_and_skip_the_camera_suffix() {
        assert!(!preparing());
        prepare(11, || {
            assert!(matches!(PASS.get(), Some(Pass::Prepare(11))));
            prepare(12, || PASS.set(Some(Pass::Suffix)));
            assert!(matches!(PASS.get(), Some(Pass::Prepare(11))));
            PASS.set(Some(Pass::Suffix));
            assert!(preparing());
        });
        assert!(!preparing());
    }
}
