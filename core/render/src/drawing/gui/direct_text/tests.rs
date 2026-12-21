use super::super::{tests::declared, Batch, Rect, Target, CLIPPED, CLIP_STATE, HEIGHT, SCISSOR, SET_RASTERIZER, SET_SCISSOR, WIDTH};
use super::*;
use eu4_harmony_core_native::test_image::{Image, Object};

pub(in super::super) fn bitmap_font(image: &Image, restore: extern "C" fn(usize)) {
    extern "C" fn set(_: usize, _: *const Color) {}
    extern "C" fn text(_: usize, _: *const usize, _: i32, _: i32, _: i32, _: *const f32, _: *const Bounds, _: Border, _: *const ParentSize, _: i32, _: u8) {}
    let class = BitmapFont::CLASS;
    image
        .u64(class + PRIMARY, set as *const () as u64)
        .u64(class + SECONDARY, set as *const () as u64)
        .u64(class + DRAW_TEXT, text as *const () as u64)
        .u64(class + RESTORE, restore as *const () as u64);
}

#[test]
fn a_short_heap_string_and_both_colors_reach_the_font_by_value_between_the_two_stores() {
    #[derive(Debug, PartialEq)]
    enum Call {
        Rasterizer(usize, [i32; 4]),
        Scissor(Rect, [i32; 4]),
        Primary(u32, [u32; 4], u8, [i32; 4]),
        Secondary(u32, [u32; 4], u8),
        Text(Vec<u8>, [i32; 3], f32, [i32; 4], u64, [i32; 2], i32, u8),
        Restore,
    }
    thread_local! {
        static CALLS: std::cell::RefCell<Vec<Call>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    extern "C" fn rasterizer(node: usize, state: usize) {
        CALLS.with_borrow_mut(|calls| calls.push(Call::Rasterizer(state, unsafe { *((node + BOUNDS) as *const [i32; 4]) })));
    }
    extern "C" fn scissor(node: usize, rect: *const Rect) {
        CALLS.with_borrow_mut(|calls| unsafe { calls.push(Call::Scissor(*rect, *((node + BOUNDS) as *const [i32; 4]))) });
    }
    extern "C" fn primary(font: usize, color: *const Color) {
        let color = color as usize;
        CALLS.with_borrow_mut(|calls| unsafe {
            let node = *((font + 8) as *const usize);
            game_string::text_mut((node + TEXT) as *mut u8)[0] = b'X';
            std::ptr::write_bytes((node + COLOR) as *mut u8, 0, 80);
            *((node + GuiTextRenderer::WORLD_TX) as *mut f32) = 31.5;
            *((node + GuiTextRenderer::PARENT_SIZE) as *mut [i32; 2]) = [0; 2];
            calls.push(Call::Primary(
                *((color + 8) as *const u32),
                *((color + 16) as *const [u32; 4]),
                *((color + 32) as *const u8),
                *((node + BOUNDS) as *const [i32; 4]),
            ));
        });
    }
    extern "C" fn secondary(_: usize, color: *const Color) {
        let color = color as usize;
        CALLS.with_borrow_mut(|calls| unsafe {
            calls.push(Call::Secondary(*((color + 8) as *const u32), *((color + 16) as *const [u32; 4]), *((color + 32) as *const u8)));
        });
    }
    extern "C" fn text(
        _: usize,
        bytes: *const usize,
        h: i32,
        v: i32,
        o: i32,
        matrix: *const f32,
        bounds: *const Bounds,
        border: Border,
        parent: *const ParentSize,
        effect: i32,
        formatting: u8,
    ) {
        CALLS.with_borrow_mut(|calls| unsafe {
            let raw_border = (&raw const border).cast::<u64>().read_unaligned();
            calls.push(Call::Text(
                game_string::text(bytes.cast()).to_vec(),
                [h, v, o],
                *matrix.add(12),
                *bounds.cast(),
                raw_border,
                *parent.cast(),
                effect,
                formatting,
            ));
        });
    }
    extern "C" fn restore(_: usize) {
        CALLS.with_borrow_mut(|calls| calls.push(Call::Restore));
    }
    eu4_harmony_core_native::points::register_checked(&declared());
    let image = Image::new();
    image
        .u64(SET_RASTERIZER, rasterizer as *const () as u64)
        .u64(SET_SCISSOR, scissor as *const () as u64)
        .u64(BitmapFont::GAME_CLASS + PRIMARY, primary as *const () as u64)
        .u64(BitmapFont::GAME_CLASS + SECONDARY, secondary as *const () as u64)
        .u64(BitmapFont::GAME_CLASS + DRAW_TEXT, text as *const () as u64)
        .u64(BitmapFont::GAME_CLASS + RESTORE, restore as *const () as u64);
    let m = image.memory();
    let font = Object::new(16).u64(0, (m.base + BitmapFont::GAME_CLASS) as u64);
    let bytes = Object::new(32);
    bytes.set(0, b"123456789012345");
    let node = Object::new(0x288)
        .u64(0, (m.base + TEXT_RENDERER) as u64)
        .u8(CLIPPED, 1)
        .i32(SCISSOR, -1)
        .i32(SCISSOR + 4, 120 | (200 << 16))
        .u64(FONT, font.at() as u64)
        .u64(TEXT, bytes.at() as u64)
        .u64(TEXT + game_string::SIZE, 15)
        .u64(TEXT + game_string::CAPACITY, 31)
        .u32(COLOR + 8, 3)
        .u32(COLOR + 0x10, 4)
        .u8(COLOR + 0x20, 5)
        .u32(SECOND_COLOR + 8, 6)
        .u32(SECOND_COLOR + 0x1c, 7)
        .u8(SECOND_COLOR + 0x20, 8)
        .i32(GuiTextRenderer::POS, -5)
        .i32(GuiTextRenderer::POS + 4, -12)
        .u32(OFFSET_Y, 0.25f32.to_bits())
        .i32(GuiTextRenderer::WIDTH, 100)
        .i32(GuiTextRenderer::HEIGHT, 40)
        .u32(GuiTextRenderer::WORLD_TX, 23.5f32.to_bits())
        .u32(GuiTextRenderer::WORLD_TY, 41.75f32.to_bits())
        .i32(HORIZONTAL, 2)
        .i32(VERTICAL, 1)
        .i32(GuiTextRenderer::ORIENTATION, 7)
        .i32(GuiTextRenderer::PARENT_SIZE, 640)
        .i32(GuiTextRenderer::PARENT_SIZE + 4, 480)
        .i32(BORDER, 9)
        .i32(BORDER + 4, 10)
        .i32(EFFECT, -1)
        .u8(FORMATTING, 1);
    font.set(8, &node.at().to_le_bytes());
    let bounds = || unsafe { *((node.at() + BOUNDS) as *const [i32; 4]) };
    let graphics = Object::new(WIDTH + 8).i32(WIDTH, 640).i32(HEIGHT, 480).u64(CLIP_STATE, 1);
    let target = Target { graphics: graphics.at(), context: node.at() };
    let list = Object::new(24).vector(0, &[node.at() as u64]);
    let counts = Batch::dispatch(m, &target, list.at(), 1, |_| panic!("unexpected batch"));
    assert_eq!(counts.direct.short, 1);
    assert_eq!(bounds(), [31, -1, 100, 40]);
    assert_eq!(
        CALLS.take(),
        [
            Call::Rasterizer(1, [0; 4]),
            Call::Scissor(Rect { left: 0, top: 0, right: 120, bottom: 200 }, [0; 4]),
            Call::Primary(3, [4, 0, 0, 0], 5, [-5, -11, 100, 40]),
            Call::Secondary(6, [0, 0, 0, 7], 8),
            Call::Text(b"123456789012345".to_vec(), [2, 1, 7], 23.5, [-5, -11, 100, 40], (10 << 32) | 9, [640, 480], -1, 1),
            Call::Restore,
            Call::Rasterizer(0, [31, -1, 100, 40]),
        ]
    );
}

#[test]
fn long_text_reuses_one_game_string_until_the_list_ends() {
    use std::sync::atomic::Ordering;
    #[derive(Debug, PartialEq)]
    enum Call {
        Grow(usize),
        Reuse,
        Draw(Vec<u8>, u8, u8),
        Destroy(usize),
    }
    thread_local! {
        static CALLS: std::cell::RefCell<Vec<Call>> = const { std::cell::RefCell::new(Vec::new()) };
        static STORAGE: std::cell::RefCell<Vec<Object>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    unsafe extern "C" fn append(slot: usize, bytes: *const u8, len: usize) -> usize {
        let capacity = (slot + game_string::CAPACITY) as *mut usize;
        if *capacity < len {
            *capacity = len.max(63);
            let object = Object::new(*capacity + 1);
            *(slot as *mut usize) = object.at();
            STORAGE.with_borrow_mut(|storage| storage.push(object));
            CALLS.with_borrow_mut(|calls| calls.push(Call::Grow(*capacity)));
        } else {
            CALLS.with_borrow_mut(|calls| calls.push(Call::Reuse));
        }
        let data = *(slot as *const *mut u8);
        std::ptr::copy_nonoverlapping(bytes, data, len);
        *data.add(len) = 0;
        *((slot + game_string::SIZE) as *mut usize) = len;
        slot
    }
    unsafe extern "C" fn destroy(slot: *mut u8) {
        let capacity = slot.add(game_string::CAPACITY).cast::<usize>().read_unaligned();
        let data = slot.cast::<usize>().read_unaligned();
        CALLS.with_borrow_mut(|calls| calls.push(Call::Destroy(capacity)));
        STORAGE.with_borrow_mut(|storage| storage.retain(|object| object.at() != data));
    }
    extern "C" fn set(_: usize, _: *const Color) {}
    extern "C" fn restore(_: usize) {}
    unsafe extern "C" fn text(
        font: usize,
        string: *const usize,
        _: i32,
        _: i32,
        _: i32,
        _: *const f32,
        _: *const Bounds,
        _: Border,
        _: *const ParentSize,
        _: i32,
        formatting: u8,
    ) {
        let original = *((font + 8) as *const usize);
        game_string::text_mut((original + TEXT) as *mut u8)[0] = b'X';
        let bytes = game_string::text(string.cast());
        let data = if bytes.len() > game_string::INLINE { *string as *const u8 } else { string.cast() };
        CALLS.with_borrow_mut(|calls| calls.push(Call::Draw(bytes.to_vec(), *data.add(bytes.len()), formatting)));
    }
    let image = Image::new();
    image
        .u64(BitmapFont::GAME_CLASS + PRIMARY, set as *const () as u64)
        .u64(BitmapFont::GAME_CLASS + SECONDARY, set as *const () as u64)
        .u64(BitmapFont::GAME_CLASS + DRAW_TEXT, text as *const () as u64)
        .u64(BitmapFont::GAME_CLASS + RESTORE, restore as *const () as u64);
    let m = image.memory();
    let label = |bytes: &[u8], formatting| {
        let node = Object::new(0x288).u64(0, (m.base + TEXT_RENDERER) as u64).u8(FORMATTING, formatting);
        let font = Object::new(16).u64(0, (m.base + BitmapFont::GAME_CLASS) as u64).u64(8, node.at() as u64);
        let storage = Object::new(bytes.len().max(16) + 1);
        storage.set(0, bytes);
        node.points_to(FONT, font)
            .points_to(TEXT, storage)
            .u64(TEXT + game_string::SIZE, bytes.len() as u64)
            .u64(TEXT + game_string::CAPACITY, bytes.len().max(16) as u64)
    };
    let full = b"abc ".repeat(8000);
    let first = b"1234567890123456";
    let mixed = game_text::from_str("§R大§!\r\n£icon_tax£\0abc");
    let icon = b"\xa3icon_tax\xa3 10 ducats";
    let values = [label(first, 1), label(b"@FRA", 0), label(&mixed, 1), label(icon, 1), label(&full, 1)];
    let list = Object::new(24).vector(0, &values.each_ref().map(|v| v.at() as u64));
    let target = Target { graphics: 0, context: 0 };
    let old_append = game_string::APPEND.slot().swap(append as *const () as usize, Ordering::AcqRel);
    let old_destroy = game_string::DESTROY.slot().swap(destroy as *const () as usize, Ordering::AcqRel);
    let counts = Batch::dispatch(m, &target, list.at(), values.len(), |_| panic!("unexpected batch"));
    let calls = CALLS.take();
    // Exercise the same guarded call as a failed allocation. The game
    // string it would have replaced must still be intact and released.
    unsafe extern "C" {
        fn eu4h_test_access_violation() -> usize;
    }
    let mut previous = LongText::default();
    previous.copy(m, first).unwrap();
    game_string::APPEND.slot().store(eu4h_test_access_violation as *const () as usize, Ordering::Release);
    let failed = label(&full, 1).i32(GuiTextRenderer::WIDTH, 40);
    let mut error = Counts::default();
    let submitted = draw(m, failed.at(), &mut previous, &mut error);
    let kept = unsafe { game_string::text(previous.0.as_ptr().cast()).to_vec() };
    drop(previous);
    game_string::DESTROY.slot().store(old_destroy, Ordering::Release);
    game_string::APPEND.slot().store(old_append, Ordering::Release);
    assert!(!submitted);
    assert_eq!(kept, first);
    assert_eq!((error.copy_error, error.long), (1, 0));
    assert_eq!(m.u32(failed.at() + BOUNDS + 8), Ok(0));
    assert_eq!(CALLS.take(), [Call::Grow(63), Call::Destroy(63)]);
    assert!(STORAGE.take().is_empty());
    assert_eq!(
        calls,
        [
            Call::Grow(63),
            Call::Draw(first.to_vec(), 0, 1),
            Call::Draw(b"@FRA".to_vec(), 0, 0),
            Call::Reuse,
            Call::Draw(mixed, 0, 1),
            Call::Reuse,
            Call::Draw(icon.to_vec(), 0, 1),
            Call::Grow(32000),
            Call::Destroy(63),
            Call::Draw(full, 0, 1),
            Call::Destroy(32000),
        ]
    );
    let Counts { short, long, color, icon, .. } = counts.direct;
    assert_eq!((short, long, color, icon, counts.batches), (1, 4, 1, 1, 5));
    let too_long = label(&vec![b' '; 32001], 0).i32(GuiTextRenderer::WIDTH, 90);
    let mut counts = Counts::default();
    assert!(!draw(m, too_long.at(), &mut LongText::default(), &mut counts));
    assert_eq!(counts.length, 1);
    assert_eq!(m.u32(too_long.at() + BOUNDS + 8), Ok(0));
}

#[test]
fn markers_are_distinct_from_continuation_bytes() {
    for bytes in [b"abc$".as_slice(), b"abc\xa7", b"abc{", b"abc{1"] {
        assert!(incomplete(bytes));
    }
    let mut counts = Counts::default();
    for bytes in ["大".as_bytes(), b"\xa7Y10\xa7!", b"\xa3icon\xa3", b"\xa4", b"{12", b"$W", b"\r\n"] {
        assert!(!incomplete(bytes));
        counts.record(bytes, true);
    }
    assert_eq!((counts.short, counts.color, counts.icon, counts.other, counts.lines), (7, 1, 1, 3, 1));
}
