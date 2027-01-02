use super::super::{draw_list, resources::TestResource, tests::declared, text, Pass, DRAW, SPRITE, STATE, TIME};
use super::*;
use eu4_harmony_core_native::{
    objects::TextTexture,
    points::register_checked,
    test_image::{Image, Object},
};

#[test]
fn only_readable_effect_records_and_the_native_fallback_round_trip() {
    register_checked(&declared());
    let image = Image::new();
    let m = image.memory();
    image.u64(DEFAULT_EFFECT, 1);
    let graphics = Object::new(EFFECTS + (EFFECT_COUNT as usize + 1) * EFFECT_SIZE);
    let base = graphics.at() + EFFECTS;
    let text = |address| Effect::text(m, graphics.at(), address);
    assert_eq!(text(base), Some(Effect(0)));
    assert_eq!(text(base + EFFECT_SIZE), Some(Effect(1)));
    assert_eq!(text(m.at(DEFAULT_EFFECT)), Some(Effect(-1)));
    assert_eq!(text(base - EFFECT_SIZE), None);
    assert_eq!(text(base + 1), None);
    assert_eq!(text(base + 1023 * EFFECT_SIZE), Some(Effect(1023)));
    assert_eq!(text(base + 1024 * EFFECT_SIZE), None);
    assert_eq!(Effect::checked(m, graphics.at(), 1024, false), None);
    assert_eq!(text(base + (i32::MAX as usize + 1) * EFFECT_SIZE), None);
    assert_eq!(Effect::checked(m, graphics.at(), -2, true), None);
    let samplers = [0usize; 6];
    graphics.set(EFFECTS + 0x20, &(samplers.as_ptr() as usize).to_le_bytes());
    graphics.set(EFFECTS + 0x28, &(samplers[..5].as_ptr_range().end as usize).to_le_bytes());
    assert_eq!(Effect::checked(m, graphics.at(), 0, true), None);
    assert_eq!(text(base), Some(Effect(0)));
    graphics.set(EFFECTS + 0x20, &usize::MAX.to_le_bytes());
    assert_eq!(text(base), None);
}

#[derive(Debug, PartialEq)]
enum Call {
    Fill(usize),
    Upload(usize),
    Sample(usize, u8, u32, usize),
    Blend(usize),
    Shader(usize),
    Topology(u32),
    Write(usize),
    Vertices(usize),
    Indices(usize),
    Draw,
    Indexed,
    Native(usize),
}
use Call::*;

thread_local! {
    static CALLS: std::cell::RefCell<Vec<Call>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn record(call: Call) {
    CALLS.with_borrow_mut(|calls| calls.push(call));
}

unsafe extern "C" fn sample(_: usize, _: u32, textures: *const *const Texture, _: u32, index: u32, samplers: *const usize) {
    let wrapper = *textures as usize;
    record(Sample(*(wrapper as *const usize), *((wrapper + 8) as *const u8), index, if samplers.is_null() { 0 } else { *samplers }));
}
unsafe extern "C" fn vertices(_: usize, _: u32, buffers: *const *const VertexBuffer, _: u32, _: usize, _: usize) {
    record(Vertices(*(*buffers).cast::<usize>()));
}
unsafe extern "C" fn indices(_: usize, buffer: *const IndexBuffer) {
    record(Indices(*buffer.cast::<usize>()));
}

fn install(image: &Image) {
    extern "C" fn fill(_: usize, buffer: usize, _: *const u32, _: i32) {
        record(Fill(buffer));
    }
    extern "C" fn upload(_: usize, buffer: usize, _: u32, _: u32, _: u32, _: i32) {
        record(Upload(buffer));
    }
    extern "C" fn blend(_: usize, state: usize) {
        record(Blend(state));
    }
    extern "C" fn shader(_: usize, state: usize) {
        record(Shader(state));
    }
    extern "C" fn topology(_: usize, value: u32) {
        record(Topology(value));
    }
    extern "C" fn write(_: usize, buffer: usize, _: *const u32, _: u32, _: u32, _: u32) {
        record(Write(buffer));
    }
    extern "C" fn draw(_: usize, _: u32, _: u32) {
        record(Draw);
    }
    extern "C" fn indexed(_: usize, _: u32, _: u32, _: u32) {
        record(Indexed);
    }
    for (slot, function) in [
        (0x1fd11d0, fill as *const ()),
        (0x1fd11e8, upload as *const ()),
        (0x1fd11f0, sample as *const ()),
        (0x1fd11d8, blend as *const ()),
        (0x1fd11a0, shader as *const ()),
        (0x1fd1170, topology as *const ()),
        (0x1fd1190, write as *const ()),
        (0x1fd1198, vertices as *const ()),
        (0x1fd1208, draw as *const ()),
        (0x1fd11e0, indices as *const ()),
        (0x1fd1168, indexed as *const ()),
    ] {
        image.u64(slot, function as u64);
    }
}

#[test]
fn real_list_binds_retained_resources_in_order_and_releases_them_before_native_drawing() {
    extern "C" fn state(_: usize) -> u16 {
        0
    }
    extern "C" fn time(_: usize) -> f32 {
        0.0
    }
    unsafe extern "C" fn draw(node: usize, graphics: usize, context: usize, transform: usize, _: f32, _: u16, _: usize) {
        if transform == node + super::super::TRANSFORM {
            record(Native((*(context as *const TestResource)).references()));
            return;
        }
        text::test_constants_ready(node, graphics + EFFECTS + EFFECT_SIZE, node + 8);
        // Distinguish resolving the effect on submission from keeping
        // the first shader and blend pointers in the command.
        *((graphics + EFFECTS) as *mut usize) = 10;
        *((graphics + EFFECTS + EFFECT_SIZE + 8) as *mut usize) = 21;
        // Recycle every source wrapper before either command submits.
        for offset in [TextTexture::TEXTURE, 0x2a8, 0x2b0] {
            let wrapper = *((node + offset) as *const *mut u8);
            wrapper.write_bytes(0, 16);
        }
    }

    register_checked(&declared());
    let image = Image::new();
    install(&image);
    let m = image.memory();
    let unknown = 0x1000;
    for class in [SPRITE, TextTexture::CLASS, unknown] {
        image.u64(class + STATE, state as *const () as u64).u64(class + TIME, time as *const () as u64).u64(class + DRAW, draw as *const () as u64);
    }
    let sampler = [30usize, 0, 0, 0, 0, 35];
    let second = EFFECTS + EFFECT_SIZE;
    let graphics = Object::new(0x325c8)
        .u64(EFFECTS, 99)
        .u64(EFFECTS + 8, 20)
        .u64(EFFECTS + 0x20, sampler.as_ptr() as u64)
        .u64(EFFECTS + 0x28, sampler.as_ptr_range().end as u64)
        .u64(second, 11)
        .u64(second + 8, 99)
        .u64(second + 0x20, sampler.as_ptr() as u64)
        .u64(second + 0x28, sampler.as_ptr_range().end as u64);
    let texture = TestResource::new();
    let vb = TestResource::new();
    let ib = TestResource::new();
    let target = Target { graphics: graphics.at(), context: texture.at() };
    let wrapper = Object::new(16).u64(0, texture.at() as u64).u8(8, 1);
    let quad = Object::new(16).u64(0, 123).u32(8, 20).u32(12, 4);
    let constants = Object::new(4).u32(0, 28);
    let node = |class| Object::new(0x300).u64(0, (m.base + class) as u64);
    let sprite_type =
        Object::new(0x290).u64(0, m.at(0x1d952d8usize) as u64).u64(0x48, graphics.at() as u64).u64(0x1d8, wrapper.at() as u64).u64(0x1e0, wrapper.at() as u64);
    let sprite = node(SPRITE).points_to(0x1b8, sprite_type);
    let label = node(TextTexture::CLASS)
        .u32(8, 28)
        .u64(TextTexture::TEXTURE, wrapper.at() as u64)
        .u32(0x298, 4)
        .points_to(0x2a8, Object::new(16).u64(0, vb.at() as u64).u32(8, 20).u32(12, 4))
        .points_to(0x2b0, Object::new(16).u64(0, ib.at() as u64).u32(8, 6))
        .u32(0x2b8, 5);
    let other = node(unknown);
    let list = Object::new(24).vector(0, &[sprite.at() as u64, label.at() as u64, other.at() as u64]);
    let buffer = constants.at();
    let text_buffer = label.at() + 8;
    image.u64(SPRITE_QUAD, quad.at() as u64).u64(SPRITE_CONSTANTS, buffer as u64).u64(TEXT_CONSTANTS, text_buffer as u64);
    draw_list(m, &target, list.at(), 3, Pass { gui_frame: true, overlay: false });
    assert_eq!(
        CALLS.take(),
        [
            Sample(texture.at(), 1, 0, 30),
            Sample(texture.at(), 1, 5, 35),
            Fill(buffer),
            Upload(buffer),
            Blend(20),
            Shader(10),
            Topology(4),
            Write(quad.at()),
            Vertices(123),
            Draw,
            Fill(text_buffer),
            Upload(text_buffer),
            Sample(texture.at(), 1, 0, 30),
            Blend(21),
            Shader(11),
            Vertices(vb.at()),
            Topology(5),
            Indices(ib.at()),
            Indexed,
            Native(1),
        ]
    );
    assert_eq!((texture.references(), vb.references(), ib.references()), (1, 1, 1));

    // Simulate replacing the device inside the first bind. Neither the
    // other sampler, the remainder of this run nor the fallback may run.
    use std::sync::atomic::{AtomicU64, Ordering};
    static GENERATION: AtomicU64 = AtomicU64::new(42);
    unsafe extern "C" fn reset(_: usize, _: u32, _: *const *const Texture, _: u32, _: u32, _: *const usize) {
        record(Draw);
        GENERATION.fetch_add(1, Ordering::Release);
    }
    image.u64(0x1fd11f0, reset as *const () as u64);
    wrapper.set(0, &texture.at().to_le_bytes());
    let list = Object::new(24).vector(0, &[sprite.at() as u64, sprite.at() as u64, other.at() as u64]);
    let _walk = super::super::enter(true, &GENERATION, 42);
    draw_list(m, &target, list.at(), 3, Pass { gui_frame: true, overlay: false });
    assert_eq!(CALLS.take(), [Draw]);
    assert_eq!(texture.references(), 1);
}
