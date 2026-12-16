//! The GUI submits through the same slots as the game, including the
//! redirects installed by crossings. No device state is cached here.
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            0x16d22e0,
            "4d 8b d0 48 8b c2 48 85 d2 74 1c 41 83 f9 ff 75 03 44 8b 0a 48 8b 48 08 49 8b d2 4d 63 c1 49 c1 e0 02",
            "constant buffer word count",
        )
        .uses(&[8]),
        Point::keep(0x16d85cc, "48 85 c0 74 0c 49 8b 1c 2f 48 85 db 74 03 8b 73 08", "read one optional sampler per texture"),
        Point::keep(0x156ca49, "ff 15 41 47 a6 00", "upload four GUI vertices").uses(&[0x1fd1190]),
        Point::keep(0x1551a83, "ff 15 47 f7 a7 00", "fill the GUI constant buffer").uses(&[0x1fd11d0]),
        Point::keep(0x1551aa6, "ff 15 3c f7 a7 00", "upload GUI constants").uses(&[0x1fd11e8]),
        Point::keep(0x1551ad0, "ff 15 1a f7 a7 00", "bind the GUI texture and sampler").uses(&[0x1fd11f0]),
        Point::keep(0x1551add, "ff 15 f5 f6 a7 00", "bind the GUI blend state").uses(&[0x1fd11d8]),
        Point::keep(0x1551ae9, "ff 15 b1 f6 a7 00", "bind GUI shaders").uses(&[0x1fd11a0]),
        Point::keep(0x15bd1ae, "ff 15 e4 3f a1 00", "bind the GUI vertex buffer").uses(&[0x1fd1198]),
        Point::keep(0x15bd1ba, "ff 15 b0 3f a1 00", "select GUI topology").uses(&[0x1fd1170]),
        Point::keep(0x15bd1cc, "ff 15 0e 40 a1 00", "bind the GUI index buffer").uses(&[0x1fd11e0]),
        Point::keep(0x15bd1e7, "48 ff 25 7a 3f a1 00", "draw indexed GUI geometry").uses(&[0x1fd1168]),
        Point::keep(0x15bd1f3, "ff 15 0f 40 a1 00", "draw GUI geometry").uses(&[0x1fd1208]),
    ]
}

// Only the presenting thread calls these slots. All handles are borrowed
// for one uninterrupted run of nodes under the same presentation lock.
pub(super) struct Backend {
    context: usize,
    fill: unsafe extern "C" fn(usize, usize, *const u32, i32),
    upload_constants: unsafe extern "C" fn(usize, usize, u32, u32, u32, i32),
    bind_texture: unsafe extern "C" fn(usize, u32, *const usize, u32, u32, *const usize),
    set_blend: unsafe extern "C" fn(usize, usize),
    set_shaders: unsafe extern "C" fn(usize, usize),
    write: unsafe extern "C" fn(usize, usize, *const u32, u32, u32, u32),
    bind_vertices: unsafe extern "C" fn(usize, u32, *const usize, u32, usize, usize),
    topology: unsafe extern "C" fn(usize, u32),
    draw: unsafe extern "C" fn(usize, u32, u32),
    bind_indices: unsafe extern "C" fn(usize, usize),
    draw_indexed: unsafe extern "C" fn(usize, u32, u32, u32),
}

impl Backend {
    pub(super) fn new(m: &Memory, context: usize) -> Self {
        // Resolve each checked slot once per list, after hooks are installed.
        unsafe {
            Self {
                context,
                fill: *(m.at(0x1fd11d0usize) as *const _),
                upload_constants: *(m.at(0x1fd11e8usize) as *const _),
                bind_texture: *(m.at(0x1fd11f0usize) as *const _),
                set_blend: *(m.at(0x1fd11d8usize) as *const _),
                set_shaders: *(m.at(0x1fd11a0usize) as *const _),
                write: *(m.at(0x1fd1190usize) as *const _),
                bind_vertices: *(m.at(0x1fd1198usize) as *const _),
                topology: *(m.at(0x1fd1170usize) as *const _),
                draw: *(m.at(0x1fd1208usize) as *const _),
                bind_indices: *(m.at(0x1fd11e0usize) as *const _),
                draw_indexed: *(m.at(0x1fd1168usize) as *const _),
            }
        }
    }
    pub(super) fn constants(&self, buffer: usize, words: &[u32; 28]) {
        unsafe {
            (self.fill)(self.context, buffer, words.as_ptr(), -1);
            (self.upload_constants)(self.context, buffer, 3, 0, 0, -1);
        }
    }

    pub(super) fn texture(&self, texture: usize, index: u32, sampler: usize) {
        unsafe {
            (self.bind_texture)(self.context, 1, &texture, 1, index, &sampler);
        }
    }

    pub(super) fn states(&self, blend: usize, shaders: usize) {
        unsafe {
            (self.set_blend)(self.context, blend);
            (self.set_shaders)(self.context, shaders);
        }
    }

    pub(super) fn upload(&self, buffer: usize, vertices: &[u32; 20]) {
        unsafe {
            (self.write)(self.context, buffer, vertices.as_ptr(), 4, 0, 0);
        }
    }

    pub(super) fn vertices(&self, buffer: usize) {
        unsafe {
            (self.bind_vertices)(self.context, 1, &buffer, 0, 0, 0);
        }
    }

    pub(super) fn topology(&self, topology: u32) {
        unsafe {
            (self.topology)(self.context, topology);
        }
    }

    pub(super) fn draw(&self) {
        unsafe {
            (self.draw)(self.context, 0, 0);
        }
    }

    pub(super) fn indexed(&self, indices: usize) {
        unsafe {
            (self.bind_indices)(self.context, indices);
            (self.draw_indexed)(self.context, 0, 0, 0);
        }
    }
}
