//! The map renderer produces one complete BGRA image. Terrain and water
//! sample different parts of it. Keep its native fill and the update of
//! province records in place, moving only the scheduled transfer to drawing.
use super::textures::{self, Extent, Renderer, Texture, COLORS, TEXEL_BYTES, UPDATE_TEXTURE};
use super::PDX_MAP;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use std::cell::Cell;

const COLOR_TEXTURE: usize = 0x1698;
const COLOR_MODE: usize = 0x16c8;
const COLOR_OPTION: usize = 0x16cc;
const PIXELS: usize = 0x16d8;
const LAYER_ROWS: usize = 0x16e0;
const COLUMNS: usize = 0x16e4;
const BEFORE_TRANSFER: usize = 0x10a8c91;
const TEST_TEXTURE: usize = 0x10a8c98;
const UPDATE_RECORDS: usize = 0x10a8d3d;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10a8c4a, "48 8b 69 58 48 8b f9 8b f2", "map layers and graphical map for the color fill").uses(&[PDX_MAP]),
        Point::keep(0x10a8c53, "48 8d 8d d8 16 00 00 89 95 c8 16 00 00 44 89 85 cc 16 00 00 e8 44 4d 25 00", "province color mode and option before fill")
            .uses(&[PIXELS, COLOR_MODE, COLOR_OPTION]),
        Point::keep(
            0x10a8c6c,
            "48 8b 45 08 33 db 44 8b 8d e0 16 00 00 44 8b 95 e4 16 00 00 45 03 c9 4c 8b 9d d8 16 00 00 4c 8b b0 88 00 00 00",
            "completed color layers, combined height, width, pixels and renderer",
        )
        .uses(&[LAYER_ROWS, COLUMNS, PIXELS, textures::GRAPHICS, textures::RENDERER]),
        Point::mid_hook(BEFORE_TRANSFER, "48 8b 85 98 16 00 00", "province color texture before creation or update", &TRANSFER).uses(&[COLOR_TEXTURE]),
        Point::keep(TEST_TEXTURE, "48 85 c0 0f 85 80 00 00 00", "create or update the province color texture"),
        Point::keep(
            0x10a8d21,
            "48 89 44 24 28 45 8b c2 49 8b d3 c7 44 24 20 04 00 00 00 49 8b ce ff 15 3b 86 f2 00",
            "update both color layers through the graphics back end",
        )
        .uses(&[TEXEL_BYTES, UPDATE_TEXTURE]),
        Point::keep(UPDATE_RECORDS, "39 5f 7c 7e 1d 48 63 c3", "update province records after the color transfer"),
    ]
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct Image {
    mode: u32,
    option: u32,
    size: Extent,
    pixels: Vec<u8>,
}

impl Image {
    fn copy(m: &Memory, layers: usize, pixels: usize, width: u32, height: u32) -> Result<Self> {
        // One texel per 16-bit province index. Include the padding of both
        // layers and the bytes the native fill deliberately leaves alone.
        if width != 256 || height == 0 || height > 512 || !height.is_multiple_of(2) {
            return Err(format!("invalid province color texture {width}x{height}"));
        }
        Ok(Self {
            mode: m.u32(layers + COLOR_MODE)?,
            option: m.u32(layers + COLOR_OPTION)?,
            size: Extent { width, height },
            pixels: m.bytes(pixels, width as usize * height as usize * TEXEL_BYTES)?,
        })
    }
}

impl textures::Image for Image {
    type Handles = Texture;
    const NAME: &'static str = "province color layers";

    fn handles(m: &Memory, layers: usize) -> Result<Texture> {
        Texture::read(m, layers + COLOR_TEXTURE)
    }

    fn resolve(&self, m: &Memory, layers: usize, renderer: Renderer) -> Result<Texture> {
        Texture::resolve(m, layers + COLOR_TEXTURE, renderer, self.size, &self.pixels)
    }

    fn upload(&self, texture: Texture, mut upload: impl FnMut(Texture, Extent, &[u8]) -> Result<()>) -> Result<()> {
        upload(texture, self.size, &self.pixels)?;
        #[cfg(feature = "dev")]
        log!("drawing: province colors submitted, mode {}, option {}, {}x{}", self.mode, self.option, self.size.width, self.size.height);
        Ok(())
    }

    fn read(m: &Memory, layers: usize) -> Result<Self> {
        let height = m.u32(layers + LAYER_ROWS)?.checked_mul(2).ok_or("province color height overflow")?;
        Self::copy(m, layers, m.ptr(layers + PIXELS)?, m.u32(layers + COLUMNS)?, height)
    }
}

thread_local! {
    static PREPARING: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn prepare<T>(map: usize, render: impl FnOnce() -> T) -> T {
    struct Restore(usize);
    impl Drop for Restore {
        fn drop(&mut self) {
            PREPARING.set(self.0);
        }
    }
    let _restore = Restore(PREPARING.replace(map));
    render()
}

mid_hook! {
    TRANSFER(ctx) -> Native = TEST_TEXTURE, Records = UPDATE_RECORDS => {
        // A mode change can call the renderer directly before the scheduled
        // pass. Neither path may even load the live texture on simulation.
        if super::producing_layers() || (super::on_sim() && super::panels::uses_ordered_inputs()) {
            COLORS.invalidate_pixels();
            return Exit::Records;
        }
        ctx.rax = unsafe { *((ctx.rbp + COLOR_TEXTURE) as *const usize) };
        // Initial creation, explicit mode changes, extension tickets and
        // inline draws must submit the update at its original position.
        // The separate CPU-only map export never reaches this point.
        if ctx.rax != 0 && ctx.rdi != 0 && PREPARING.get() == ctx.rdi {
            let m = eu4_harmony_core_native::hooked_memory();
            let staged = Texture::read(&m, ctx.rbp + COLOR_TEXTURE).and_then(|texture| {
                let image = Image::copy(&m, ctx.rbp, ctx.r11, ctx.r10 as u32, ctx.r9 as u32)?;
                COLORS.stage(image, texture, Renderer(ctx.r14));
                Ok(())
            });
            match staged {
                Ok(()) => {
                    return Exit::Records;
                }
                Err(e) => log!("drawing: using native province color transfer: {e}"),
            }
        }
        COLORS.reset();
        Exit::Native
    }
}

#[cfg(test)]
mod tests {
    use super::textures::Image as _;
    use super::*;

    #[test]
    fn complete_layers_keep_padding_and_survive_the_next_fill() {
        let m = Memory { base: 0 };
        let mut map = vec![0u8; COLUMNS + 4];
        let mut native = vec![0u8; 256 * 40 * 4];
        let stride = native.len() / 2;
        let province = 183 * 4;
        native[province..province + 4].copy_from_slice(&[210, 50, 20, 7]);
        native[stride + province..stride + province + 4].copy_from_slice(&[14, 26, 189, 255]);
        native[stride - 1] = 9;
        native[stride * 2 - 1] = 23;
        map[COLOR_MODE..][..4].copy_from_slice(&1u32.to_le_bytes());
        map[COLOR_OPTION..][..4].copy_from_slice(&2u32.to_le_bytes());
        map[PIXELS..][..8].copy_from_slice(&(native.as_ptr() as usize).to_le_bytes());
        map[LAYER_ROWS..][..4].copy_from_slice(&20u32.to_le_bytes());
        map[COLUMNS..][..4].copy_from_slice(&256u32.to_le_bytes());
        let image = Image::read(&m, map.as_ptr() as usize).unwrap();
        assert_eq!(image.size.width, 256);
        assert_eq!(image.size.height, 40);
        assert_eq!(image.mode, 1);
        assert_eq!(image.option, 2);
        assert_eq!(image.pixels, native);
        native.fill(0);
        assert_eq!(&image.pixels[province..][..4], &[210, 50, 20, 7]);
        assert_eq!(&image.pixels[stride + province..][..4], &[14, 26, 189, 255]);
        assert_eq!(image.pixels[stride - 1], 9);
        assert_eq!(image.pixels[stride * 2 - 1], 23);
    }

    #[test]
    fn invalid_extents_cannot_read_past_the_province_index_space() {
        let m = Memory { base: 0 };
        for (width, height) in [(0, 2), (257, 40), (256, 0), (256, 39), (256, 514), (256, u32::MAX)] {
            assert!(Image::copy(&m, 0, 0, width, height).is_err_and(|e| e.starts_with("invalid province color texture")));
        }
    }

    #[test]
    fn only_the_scheduled_call_receives_the_preparation_scope() {
        assert_eq!(PREPARING.get(), 0);
        prepare(5, || {
            assert_eq!(PREPARING.get(), 5);
            prepare(8, || {
                assert_eq!(PREPARING.get(), 8);
                0
            });
            assert_eq!(PREPARING.get(), 5);
            0
        });
        assert_eq!(PREPARING.get(), 0);
    }
}
