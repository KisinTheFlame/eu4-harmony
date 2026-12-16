//! Inputs and outputs of the game's river geometry builder. It traces the
//! bitmap, samples the map's fixed height grid and builds both buffer sets
//! synchronously. The native layer retains ownership of all three vectors.
use super::super::textures::Extent;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{campaign::globals::MAP, Map};
use eu4_harmony_core_native::points::{GameFunction, Point};

const CANAL_BITMAP: usize = 0x300;
const WIDTH: usize = 8;
const HEIGHT: usize = 0xc;
const STEP: usize = 0x10;
const PITCH: usize = 0x1c;
const PIXELS: usize = 0x28;
const PADDING: u32 = 7;

const GRAPHICS: usize = 8;
const RENDERER: usize = 0x88;
pub(super) const BUILT: usize = 0x20;
const MODE: usize = 0x28;
const VERTICES: usize = 0x38;
const INDICES: usize = 0x50;
const BATCHES: usize = 0x68;
const BATCH_SIZE: usize = 0x2c;
const VERTEX_LIMIT: usize = 0x10000;
const GEOMETRY: GameFunction<6> = GameFunction::at(0x12e18b0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x12e42a0, "48 8b 05 31 bc 05 01 48 8b 80 00 03 00 00 c3", "canal bitmap in the map").uses(&[MAP, CANAL_BITMAP]),
        Point::keep(0x12e1ddb, "41 8b 7e 28 89 7d 40 45 8b 7e 2c", "dimensions of the river layer scan").uses(&[Map::GRID_WIDTH, Map::GRID_HEIGHT]),
        Point::keep(0x12e3373, "41 8b 50 08 89 54 24 28 41 8b 48 0c", "dimensions of the traced bitmap").uses(&[WIDTH, HEIGHT]),
        Point::keep(0x12e1e95, "41 0f af 48 10 41 8b c6 41 0f af 40 1c 03 c8 48 63 c9 49 8b 40 28 0f b6 14 01", "bitmap pixel stride, pitch and base").uses(&[STEP, PITCH, PIXELS]),
        Point::keep(0x78f1bd, "8b 41 1c 0f af 41 0c 83 c0 07 4c 63 c0 ba ff 00 00 00 48 8b 49 28 e8 28 6c 2a 01", "canal bitmap size including padding on removal").uses(&[PITCH, HEIGHT, PADDING as usize, PIXELS]),
        Point::keep(0x12e0ddf, "48 8b 41 08 48 8b f1 8b 59 28 48 8b b8 88 00 00 00 48 8b 01 ff 50 38", "river layer renderer, mode and bitmap getter").uses(&[GRAPHICS, MODE, RENDERER]),
        Point::keep(0x12e0df6, "85 db 48 8d 56 38 b9 ff ff ff ff 4c 8d 4e 68 41 ba 00 00 01 00 4c 8b c7 44 0f 45 d1 48 8b ce 44 89 54 24 28 48 89 54 24 20 48 8b d0 e8 89 0a 00 00", "geometry destinations and mode-dependent vertex limit").uses(&[VERTICES, BATCHES, VERTEX_LIMIT]),
        Point::keep(GEOMETRY, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "build river geometry from the supplied bitmap"),
        Point::keep(0x12e1947, "e8 84 03 00 00 8b d0 48 8b cf e8 8a fc ff ff", "build the batches and vertices then the indices"),
        Point::keep(0x12e0e88, "49 8b 45 70 49 3b 45 68", "empty batches draw nothing").uses(&[BATCHES, BATCHES + 8]),
        Point::keep(0x12e1132, "48 6b c8 2c 42 0f b6 44 09 28", "river batch stride").uses(&[BATCH_SIZE]),
        Point::keep(0x12e0d00, "48 8b 49 38 41 8b de 48 8b 46 40", "river vertex buffer range").uses(&[VERTICES, VERTICES + 8]),
        Point::keep(0x12e160d, "48 8b 41 58 48 8d 79 50 48 2b 07", "river index buffer range").uses(&[INDICES, INDICES + 8]),
        Point::keep(0x12e0f25, "41 8b 45 28 ff c8 83 f8 01 77 10 49 8b 55 50 49 8b cf 48 8b 12", "modes one and two bind a shared index buffer").uses(&[MODE, INDICES]),
        Point::keep(0x12e143e, "43 8b 04 26 3b 85 18 02 00 00 74 2f 8b c8 45 33 c9 49 8b 45 38 4c 8d 04 c8", "first batch field selects its vertex buffer").uses(&[VERTICES]),
        Point::keep(0x12e1479, "49 8b 55 50 49 8b cf 48 8b 44 24 38 48 8b 14 c2", "index buffer selected by batch number").uses(&[INDICES]),
        Point::keep(0x16d65d0, "48 85 c9 74 5b 53 48 83 ec 20 48 8b d9 48 8b 09 48 85 c9", "vertex buffer wrapper and device object"),
        Point::keep(0x16d6fc0, "48 85 c9 74 5b 53 48 83 ec 20 48 8b d9 48 8b 09 48 85 c9", "index buffer wrapper and device object"),
    ]
}

pub(super) struct Bitmap {
    size: Extent,
    step: u32,
    pitch: u32,
    pixels: Vec<u8>,
}

// The scanner and tracer read only these five fields. Leave unused fields
// zero and bind the pixel pointer for the duration of one synchronous call.
#[repr(C)]
struct NativeBitmap {
    reserved: u64,
    width: u32,
    height: u32,
    step: u32,
    unused: [u32; 2],
    pitch: u32,
    tail: u64,
    pixels: *const u8,
}

const _: () = {
    assert!(std::mem::offset_of!(NativeBitmap, width) == WIDTH);
    assert!(std::mem::offset_of!(NativeBitmap, height) == HEIGHT);
    assert!(std::mem::offset_of!(NativeBitmap, step) == STEP);
    assert!(std::mem::offset_of!(NativeBitmap, pitch) == PITCH);
    assert!(std::mem::offset_of!(NativeBitmap, pixels) == PIXELS);
};

impl Bitmap {
    #[cfg(test)]
    pub(super) fn sample(fill: u8) -> Self {
        Self { size: Extent { width: 3, height: 2 }, step: 2, pitch: 8, pixels: vec![fill; 16 + PADDING as usize] }
    }

    pub(super) fn capture(m: &Memory) -> Result<Self> {
        let map = m.ptr(m.at(MAP))?;
        let size = Extent { width: m.u32(map + Map::GRID_WIDTH)?, height: m.u32(map + Map::GRID_HEIGHT)? };
        let bitmap = Self::copy(m, m.ptr(map + CANAL_BITMAP)?, size)?;
        #[cfg(feature = "dev")]
        log!("drawing: canal bitmap captured, {}x{}, pitch {}", size.width, size.height, bitmap.pitch);
        Ok(bitmap)
    }

    fn copy(m: &Memory, source: usize, size: Extent) -> Result<Self> {
        let step = m.u32(source + STEP)?;
        let pitch = m.u32(source + PITCH)?;
        if size.width == 0
            || size.height == 0
            || step == 0
            || size.width != m.u32(source + WIDTH)?
            || size.height != m.u32(source + HEIGHT)?
            || size.width.checked_mul(step).is_none_or(|row| row > pitch)
        {
            return Err("canal bitmap does not cover the map".into());
        }
        let bytes = pitch.checked_mul(size.height).and_then(|n| n.checked_add(PADDING)).filter(|&n| n <= i32::MAX as u32).ok_or("invalid canal bitmap size")?;
        Ok(Self { size, step, pitch, pixels: m.bytes(m.ptr(source + PIXELS)?, bytes as usize)? })
    }

    fn view(&self) -> NativeBitmap {
        NativeBitmap {
            reserved: 0,
            width: self.size.width,
            height: self.size.height,
            step: self.step,
            unused: [0; 2],
            pitch: self.pitch,
            tail: 0,
            pixels: self.pixels.as_ptr(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Layer(pub(super) usize);

impl Layer {
    pub(super) fn build(self, m: &Memory, bitmap: &Bitmap) -> Result<()> {
        let layer = self.0;
        let renderer = m.ptr(m.ptr(layer + GRAPHICS)? + RENDERER)?;
        if renderer == 0 || m.u8(layer + BUILT)? == 0 {
            return Err("canal layer unavailable".into());
        }
        let limit = if m.u32(layer + MODE)? == 0 { VERTEX_LIMIT } else { u32::MAX as usize };
        let view = bitmap.view();
        GEOMETRY.call(m, [layer, &view as *const _ as usize, renderer, layer + BATCHES, layer + VERTICES, limit])?;
        Ok(())
    }

    pub(super) fn verify(self, m: &Memory) -> Result<()> {
        let batches = Vector::read(m, self.0 + BATCHES, BATCH_SIZE)?;
        // 0x12e15e0 returns before releasing previous indices at count zero.
        // Nothing binds those buffers while the batch vector is empty.
        if batches.len != 0 {
            let vertices = Vector::read(m, self.0 + VERTICES, 8)?;
            let indices = Vector::read(m, self.0 + INDICES, 8)?;
            let shared = matches!(m.u32(self.0 + MODE)?, 1 | 2);
            for i in 0..batches.len {
                vertices.check_buffer(m, m.u32(batches.data + i * BATCH_SIZE)? as usize)?;
                indices.check_buffer(m, if shared { 0 } else { i })?;
            }
        }
        #[cfg(feature = "dev")]
        log!("drawing: canal geometry rebuilt, {} batches", batches.len);
        Ok(())
    }
}

struct Vector {
    data: usize,
    len: usize,
}

impl Vector {
    fn read(m: &Memory, address: usize, stride: usize) -> Result<Self> {
        let data = m.ptr(address)?;
        let bytes = m.ptr(address + 8)?.checked_sub(data).ok_or("reversed canal vector")?;
        if (data == 0 && bytes != 0) || !bytes.is_multiple_of(stride) {
            return Err("invalid canal vector".into());
        }
        Ok(Self { data, len: bytes / stride })
    }

    fn check_buffer(&self, m: &Memory, index: usize) -> Result<()> {
        if index >= self.len || m.ptr(m.ptr(self.data + index * 8)?)? == 0 {
            return Err("incomplete canal buffer".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_preserves_pixel_stride_row_padding_and_the_native_tail() {
        let m = Memory { base: 0 };
        let mut bitmap = Bitmap::sample(0xff);
        for (i, b) in bitmap.pixels.iter_mut().enumerate() {
            *b = i as u8;
        }
        let header = bitmap.view();
        let captured = Bitmap::copy(&m, &header as *const _ as usize, bitmap.size).unwrap();
        bitmap.pixels.fill(0xff);
        let view = captured.view();
        assert_eq!((view.width, view.height, view.step, view.pitch), (3, 2, 2, 8));
        assert_ne!(view.pixels, header.pixels);
        assert_eq!(m.bytes(view.pixels as usize, 23).unwrap(), (0..23).collect::<Vec<u8>>());
    }

    #[test]
    fn invalid_source_never_authorizes_a_larger_map_scan() {
        let m = Memory { base: 0 };
        let bitmap = Bitmap::sample(0);
        let copy = |header: NativeBitmap| Bitmap::copy(&m, &header as *const _ as usize, bitmap.size);
        assert!(copy(NativeBitmap { width: 4, ..bitmap.view() }).is_err());
        assert!(copy(NativeBitmap { height: 1, ..bitmap.view() }).is_err());
        assert!(copy(NativeBitmap { step: 0, ..bitmap.view() }).is_err());
        assert!(copy(NativeBitmap { pitch: 5, ..bitmap.view() }).is_err());
        assert!(copy(NativeBitmap { pitch: u32::MAX, ..bitmap.view() }).is_err());
        assert!(copy(NativeBitmap { pixels: std::ptr::null(), ..bitmap.view() }).is_err());
    }

    #[test]
    fn batches_require_both_live_buffers_with_the_native_sharing_rule() {
        let m = Memory { base: 0 };
        let mut fields = [0usize; 16];
        let layer = Layer(fields.as_ptr() as usize);
        let mut batches = [0u8; 2 * BATCH_SIZE];
        fields[BATCHES / 8] = batches.as_ptr() as usize;
        fields[BATCHES / 8 + 1] = fields[BATCHES / 8] + batches.len();
        fields[MODE / 8] = 1;
        assert!(layer.verify(&m).is_err());
        let live = 0x1234usize;
        let wrapper = &live as *const _ as usize;
        let mut handles = [wrapper, wrapper];
        fields[VERTICES / 8] = handles.as_ptr() as usize;
        fields[VERTICES / 8 + 1] = fields[VERTICES / 8] + 8;
        assert!(layer.verify(&m).is_err());
        fields[INDICES / 8] = handles.as_ptr() as usize;
        fields[INDICES / 8 + 1] = fields[INDICES / 8] + 8;
        layer.verify(&m).unwrap();
        fields[MODE / 8] = 2;
        layer.verify(&m).unwrap();
        fields[MODE / 8] = 0;
        assert!(layer.verify(&m).is_err());
        fields[INDICES / 8 + 1] += 8;
        layer.verify(&m).unwrap();
        batches[BATCH_SIZE] = 1;
        assert!(layer.verify(&m).is_err());
        fields[VERTICES / 8 + 1] += 8;
        layer.verify(&m).unwrap();
        let lost = 0usize;
        handles[1] = &lost as *const _ as usize;
        assert!(layer.verify(&m).is_err());
        // Removing the last canal may leave the previous index vector.
        fields[BATCHES / 8 + 1] = fields[BATCHES / 8];
        layer.verify(&m).unwrap();
        std::hint::black_box((fields, handles, batches));
    }
}
