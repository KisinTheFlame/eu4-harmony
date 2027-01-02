use super::*;
pub(super) use crate::drawing::tests::declared;
use eu4_harmony_core_native::test_image::{Image, Object};

#[test]
fn scissor_intersection_keeps_native_word_order_and_rejects_empty_edges() {
    let clipped = Rect { left: -3, top: -4, right: 1900, bottom: 800 }.intersect(1440, 720).unwrap();
    assert_eq!(clipped, Rect { left: 0, top: 0, right: 1440, bottom: 720 });
    assert_eq!(Rect { left: 1440, right: 1441, ..clipped }.intersect(1440, 720), None);
    assert_eq!(Rect { top: -8, bottom: -1, ..clipped }.intersect(1440, 720), None);
    let inside = Rect { left: 7, top: 8, right: 20, bottom: 13 };
    assert_eq!(inside.intersect(1440, 720), Some(inside));
}

#[test]
fn mixed_lists_submit_before_native_access_at_capacity_and_at_each_tree_end() {
    #[derive(Debug, PartialEq, Eq, Clone, Copy)]
    enum Event {
        State(usize),
        Time(usize),
        Capture(usize),
        Native(usize),
        Rasterizer(usize),
        Scissor,
        Sprite,
        Text,
        DirectText,
    }
    use Event::*;
    thread_local! {
        static EVENTS: std::cell::RefCell<Vec<Event>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    fn record(event: Event) {
        EVENTS.with_borrow_mut(|events| events.push(event));
    }
    extern "C" fn state(node: usize) -> u16 {
        record(State(node));
        0
    }
    extern "C" fn time(node: usize) -> f32 {
        record(Time(node));
        0.
    }
    extern "C" fn draw(node: usize, graphics: usize, _: usize, transform: usize, _: f32, _: u16, _: usize) {
        if transform == node + TRANSFORM {
            record(Native(node));
        } else {
            record(Capture(node));
            text::test_constants_ready(node, graphics + 0x580, node + 8);
        }
    }
    extern "C" fn rasterizer(_: usize, state: usize) {
        record(Rasterizer(state));
    }
    extern "C" fn scissor(_: usize, _: *const Rect) {
        record(Scissor);
    }

    eu4_harmony_core_native::points::register_checked(&declared());
    let image = Image::new();
    let m = image.memory();
    let unknown = 0x1000;
    for class in [SPRITE, TextTexture::CLASS, TEXT_RENDERER, unknown] {
        image.u64(class + STATE, state as *const () as u64).u64(class + TIME, time as *const () as u64).u64(class + DRAW, draw as *const () as u64);
    }
    image.u64(SET_RASTERIZER, rasterizer as *const () as u64).u64(SET_SCISSOR, scissor as *const () as u64);
    let graphics = Object::new(WIDTH + 8).i32(WIDTH, 1920).i32(HEIGHT, 1080).u64(CLIP_STATE, 1);
    let target = Target { graphics: graphics.at(), context: 123 };
    let quad = Object::new(16).u64(0, 1).u32(8, 20).u32(12, 4);
    let buffer = Object::new(4).u32(0, 28);
    image.u64(0x23495b0, quad.at() as u64).u64(0x23495c0, buffer.at() as u64);
    let texture = resources::TestResource::new();
    let wrapper = Object::new(16).u64(0, texture.at() as u64);
    let sprite_type = Object::new(0x290).u64(0, m.at(0x1d952d8usize) as u64).u64(0x48, graphics.at() as u64).u64(0x1d8, wrapper.at() as u64);
    let node = |class| Object::new(0x300).u64(0, (m.base + class) as u64);
    let sprite = node(SPRITE).points_to(0x1b8, sprite_type);
    // Each label's stand-in constant buffer starts at +8. Only the first
    // matches the native size, so the second needs a complete native retry.
    let label = node(TextTexture::CLASS).u64(TextTexture::TEXTURE, wrapper.at() as u64).u32(8, 28);
    let rejected = node(TextTexture::CLASS).u64(TextTexture::TEXTURE, wrapper.at() as u64).u32(8, 29);
    let other = node(unknown).u8(CLIPPED, 1).i32(SCISSOR + 4, 20 | (30 << 16));
    let (s, t, r, u) = (sprite.at(), label.at(), rejected.at(), other.at());
    let dispatch = |nodes: &[usize]| {
        let list = Object::new(24).u64(0, nodes.as_ptr() as u64);
        Batch::dispatch(m, &target, list.at(), nodes.len(), |cmd| {
            record(match cmd.packet.geometry {
                Geometry::Sprite { .. } => Sprite,
                Geometry::Text(_) => Text,
            })
        })
    };

    let main = dispatch(&[s, t, r, s, u, t]);
    assert_eq!(texture.references(), 1);
    let mut expected = vec![State(s), Time(s), State(t), Time(t), Capture(t)];
    expected.extend([State(r), Time(r), Capture(r), Sprite, Text, State(r), Time(r), Native(r)]);
    expected.extend([State(s), Time(s), Sprite, Rasterizer(1), Scissor, State(u), Time(u), Native(u), Rasterizer(0)]);
    expected.extend([State(t), Time(t), Capture(t), Text]);
    assert_eq!(EVENTS.take(), expected);
    assert_eq!((main.sprites, main.text, main.native_text, main.native, main.batches, main.multi), (2, 2, 1, 2, 3, 1));

    let overlay = dispatch(&[s; 9]);
    assert_eq!(texture.references(), 1);
    let mut expected = [State(s), Time(s)].repeat(8);
    expected.extend([Sprite; 8]);
    expected.extend([State(s), Time(s), Sprite]);
    assert_eq!(EVENTS.take(), expected);
    assert_eq!((overlay.batches, overlay.multi), (2, 1));
    assert!(size_of::<Batch<fn(&Command)>>() <= 3072);

    extern "C" fn restored(_: usize) {
        record(DirectText);
    }
    direct_text::tests::bitmap_font(&image, restored);
    let font = Object::new(8).u64(0, (m.base + eu4_harmony_core_native::objects::BitmapFont::CLASS) as u64);
    let ordinary = || node(TEXT_RENDERER).string(0x1b0, "1444").u64(0x258, font.at() as u64).i32(0x220, 2).i32(0x238, 9);
    let value = ordinary();
    let inner = ordinary().u8(0x278, 1);
    let special = ordinary().string(0x1b0, "@FRA").u8(0x280, 1);
    let incomplete = ordinary().string(0x1b0, "{1").u8(0x280, 1);
    let empty = ordinary().string(0x1b0, "");
    let other_font = ordinary().points_to(0x258, Object::new(8));
    let native = [inner.at(), special.at(), incomplete.at(), other_font.at()];
    let mut nodes = vec![s, value.at(), t, empty.at()];
    nodes.extend(native);
    let counts = dispatch(&nodes);
    let mut expected = vec![State(s), Time(s), Sprite, DirectText, State(t), Time(t), Capture(t), Text, DirectText];
    for node in native {
        expected.extend([State(node), Time(node), Native(node)]);
        assert_eq!(m.u32(node + 0x268), Ok(0));
    }
    assert_eq!(EVENTS.take(), expected);
    assert_eq!(m.u32(empty.at() + 0x268), Ok(9));
    assert_eq!((counts.direct.short, counts.direct.empty, counts.native, counts.batches, counts.multi), (1, 1, 4, 4, 0));
    let direct_text::Counts { clip, font, flag, incomplete, .. } = counts.direct;
    assert_eq!((clip, font, flag, incomplete), (1, 1, 1, 1));
}

#[test]
fn an_early_end_or_nested_frame_cannot_steal_the_next_tree() {
    static GENERATION: AtomicU64 = AtomicU64::new(1);
    let frame = enter(false, &GENERATION, 1);
    let first = NEXT.take().unwrap();
    assert!(!first.gui_frame && !first.overlay);
    assert!(NEXT.take().is_none());
    NEXT.set(Some(Pass { overlay: true, ..first }));
    {
        let _inner = enter(true, &GENERATION, 1);
        let inner = NEXT.get().unwrap();
        assert!(inner.gui_frame && !inner.overlay);
    }
    let second = NEXT.get().unwrap();
    assert!(!second.gui_frame && second.overlay);
    drop(frame);
    assert!(NEXT.take().is_none());
}

#[test]
fn native_draw_uses_the_original_draw_method_and_transform_but_reloads_the_time_method() {
    extern "C" fn state(node: usize) -> u16 {
        unsafe { *(node as *mut usize) = *((node + 8) as *const usize) };
        0xbeef
    }
    extern "C" fn time(_: usize) -> f32 {
        3.25
    }
    extern "C" fn draw(node: usize, graphics: usize, context: usize, transform: usize, t: f32, visual: u16, extra: usize) {
        let correct = graphics != 0 && context == 123 && transform == node + TRANSFORM && t == 3.25 && visual == 0xbeef && extra == 0;
        unsafe { *(transform as *mut u32) = u32::from(correct) };
    }
    let original = Object::new(STATE + 8).u64(STATE, state as *const () as u64).u64(DRAW, draw as *const () as u64);
    let changed = Object::new(TIME + 8).u64(TIME, time as *const () as u64);
    let live = Object::new(CLIPPED + 1).u64(0, original.at() as u64).u64(8, changed.at() as u64);
    let outside = Object::new(CLIPPED + 1).u8(CLIPPED, 1);
    let window = Object::new(CLIPPED + 1).u64(0, WINDOW as u64);
    let list = Object::new(24).vector(0, &[outside.at() as u64, live.at() as u64, window.at() as u64]);
    let graphics = Object::new(WIDTH + 8).i32(WIDTH, 1920).i32(HEIGHT, 1080);
    let m = Memory { base: 0 };
    let target = Target { graphics: graphics.at(), context: 123 };
    let counts = Batch::dispatch(&m, &target, list.at(), 3, |_| panic!("unexpected command"));
    assert_eq!((counts.culled, counts.native, counts.containers), (1, 1, 1));
    assert_eq!(m.u32(live.at() + TRANSFORM), Ok(1));
}

#[test]
fn a_reset_in_a_native_draw_stops_scissor_restore_and_later_visits_at_the_same_address() {
    static GENERATION: AtomicU64 = AtomicU64::new(3);
    static CALLS: AtomicU64 = AtomicU64::new(0);
    extern "C" fn state(_: usize) -> u16 {
        0
    }
    extern "C" fn time(_: usize) -> f32 {
        0.
    }
    extern "C" fn rasterizer(_: usize, _: usize) {
        CALLS.fetch_add(1, Ordering::Relaxed);
    }
    extern "C" fn scissor(_: usize, _: *const Rect) {}
    extern "C" fn draw(_: usize, _: usize, _: usize, _: usize, _: f32, _: u16, _: usize) {
        CALLS.fetch_add(1, Ordering::Relaxed);
        GENERATION.fetch_add(1, Ordering::Release);
    }
    let image = Image::new();
    let m = image.memory();
    image.u64(SET_RASTERIZER, rasterizer as *const () as u64).u64(SET_SCISSOR, scissor as *const () as u64);
    let class = Object::new(STATE + 8).u64(STATE, state as *const () as u64).u64(TIME, time as *const () as u64).u64(DRAW, draw as *const () as u64);
    let node = Object::new(CLIPPED + 1).u64(0, class.at() as u64).u8(CLIPPED, 1).i32(SCISSOR + 4, 20 | (30 << 16));
    let list = Object::new(24).vector(0, &[node.at() as u64; 2]);
    let graphics = Object::new(WIDTH + 8).i32(WIDTH, 1920).i32(HEIGHT, 1080);
    let target = Target { graphics: graphics.at(), context: 123 };
    let _walk = enter(true, &GENERATION, 3);
    let counts = Batch::dispatch(m, &target, list.at(), 2, |_| panic!("unexpected command"));
    assert_eq!(counts.native, 1);
    assert_eq!(CALLS.load(Ordering::Relaxed), 2);
    assert!(!current());
    {
        let _new_walk = enter(false, &GENERATION, 4);
        assert!(current());
    }
    assert!(!current());
}

#[test]
fn dispatch_and_backend_addresses_are_verified() {
    let checked = eu4_harmony_core_native::points::Checked::of(&declared());
    for address in [LIST, NATIVE, DONE, WINDOW, TextTexture::CLASS, TEXT_RENDERER, SPRITE, ICON, SET_RASTERIZER, SET_SCISSOR] {
        assert!(checked.contains(address), "{address:#x}");
    }
}
