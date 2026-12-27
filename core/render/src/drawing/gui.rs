//! Produce ordered GUI draws from the current scene, after tooltip filtering.
//! Both trees and every GUI refresh sample their own controls. Only commands
//! that cannot retire or overwrite each other's resources can share a run.
//! Commands retain the device resources, never the controls' wrappers.
//! The native draw barriers below protect
//! their contents. A reference alone cannot prevent an in-place rewrite.
mod backend;
mod direct_text;
mod projected;
mod resources;
mod sprite;
mod text;
pub(super) use projected::release_projection;

use backend::{Geometry, Packet};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        campaign::functions::{NO_OP, ZERO},
        gui::classes::{CONTAINER as WINDOW, IMAGE as SPRITE, TEXT_RENDERER},
        TextTexture,
    },
    points::Point,
};
const CLIPPED: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::CLIP_ENABLED;
const SCISSOR: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::CLIP_RECT;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

const LIST: usize = 0x14dd376;
const NATIVE: usize = 0x14dd37d;
const DONE: usize = 0x14dd530;
const TRANSFORM: usize = 0xac;
const HEIGHT: usize = 0x325bc;
const WIDTH: usize = 0x325c0;
const NORMAL_STATE: usize = 0xb0;
const CLIP_STATE: usize = 0xc0;
const SET_RASTERIZER: usize = 0x1fd1350;
const SET_SCISSOR: usize = 0x1fd12a8;
const DRAW: usize = 0x58;
const TIME: usize = 0x98;
const STATE: usize = 0xb8;
const ICON: usize = 0x1d93c08;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x14dd360, "48 8b 05 99 3e af 00 4c 8b f1 48 8b 89 88 00 00 00 48 8b da ff d0", "GUI graphics, draw list and context"),
        Point::mid_hook_after_call(LIST, "4c 8b 43 08 4c 8b f8", "consume GUI scene commands", &DRAW_LIST),
        Point::keep(NATIVE, "4c 2b 03 49 c1 f8 03 4d 63 e8 45 85 c0 0f 8e a0 01 00 00", "native GUI draw list count"),
        Point::keep(DONE, "48 83 c4 58 41 5f 41 5e 41 5d 5b c3", "return from GUI drawing"),
        Point::keep(0x14dd3b0, "48 8b 03 48 8b 34 e8 44 0f b6 a6 30 01 00 00", "GUI node and clip flag").uses(&[CLIPPED]),
        Point::keep(0x14dd3f0, "48 8b 86 28 01 00 00", "GUI node scissor rectangle").uses(&[SCISSOR]),
        Point::keep(0x14dd436, "41 0f b7 86 bc 25 03 00", "GUI vertical clip limit").uses(&[HEIGHT]),
        Point::keep(0x14dd458, "41 0f b7 86 c0 25 03 00", "GUI horizontal clip limit").uses(&[WIDTH]),
        Point::keep(0x14dd48b, "49 8b 96 c0 00 00 00 49 8b cf ff 15 b5 3e af 00", "enable GUI scissor").uses(&[CLIP_STATE, SET_RASTERIZER]),
        Point::keep(0x14dd49b, "48 8d 94 24 80 00 00 00 49 8b cf ff 15 fc 3d af 00", "set GUI scissor rectangle").uses(&[SET_SCISSOR]),
        Point::keep(0x14dd4ac, "48 8b 3e 48 8b ce ff 97 b8 00 00 00 48 8b 16 48 8b ce 0f b7 d8 ff 92 98 00 00 00", "GUI visual state and animation time")
            .uses(&[STATE, TIME]),
        Point::keep(
            0x14dd4c7,
            "48 c7 44 24 30 00 00 00 00 4c 8d 8e ac 00 00 00 66 89 5c 24 28 4d 8b c7 49 8b d6 f3 0f 11 44 24 20 48 8b ce ff 57 58",
            "GUI draw arguments",
        )
        .uses(&[TRANSFORM, DRAW]),
        Point::keep(0x14dd4f3, "49 8b 96 b0 00 00 00 49 8b cf ff 15 4d 3e af 00", "restore GUI rasterizer").uses(&[NORMAL_STATE, SET_RASTERIZER]),
        Point::keep(0x15449a6, "48 8d 05 8b b8 81 00", "window container").uses(&[WINDOW]),
        Point::method(WINDOW, DRAW, NO_OP, "container has no drawing"),
        Point::method(WINDOW, STATE, ZERO, "constant window visual state"),
        Point::method(WINDOW, TIME, 0xe3f90, "constant window time"),
        Point::keep(0xe3f90, "0f 57 c0 c3", "zero animation time"),
        Point::keep(0x1558889, "48 8d 05 78 b3 83 00", "GUI icon node").uses(&[ICON]),
        Point::method(SPRITE, DRAW, 0x15bd540, "draw GUI sprite"),
        Point::method(ICON, DRAW, 0x1558b90, "draw GUI icon"),
        Point::method(SPRITE, STATE, 0x15bd820, "sprite visual state"),
        Point::method(SPRITE, TIME, 0x15bd7f0, "sprite animation time"),
        Point::keep(0x15bd820, "0f b7 81 f0 01 00 00 c3", "read only sprite visual state"),
        Point::keep(0x15bd7f0, "f3 0f 10 81 e0 01 00 00 c3", "read only sprite animation time"),
        Point::keep(0x1550b20, "0f b7 81 bc 01 00 00 c3", "read only icon or label visual state"),
        Point::keep(0x1550af0, "f3 0f 10 81 b8 01 00 00 c3", "read only icon or label animation time"),
    ];
    for class in [TextTexture::CLASS, ICON] {
        points.push(Point::method(class, STATE, 0x1550b20, "icon or label visual state"));
        points.push(Point::method(class, TIME, 0x1550af0, "icon or label animation time"));
    }
    points.extend(backend::points());
    points.extend(direct_text::points());
    points.extend(projected::points());
    points.extend(resources::points());
    points.extend(sprite::points());
    points.extend(text::points());
    points
}

#[derive(Clone, Copy)]
struct Pass {
    gui_frame: bool,
    overlay: bool,
}

thread_local! {
    static NEXT: Cell<Option<Pass>> = const { Cell::new(None) };
    static WALK: Cell<Option<Walk>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Walk {
    generation: &'static AtomicU64,
    sequence: u64,
}

// Device waits can pump a reset. Invalidate both trees, including a
// pending overlay and a native fallback after a failed command capture.
#[inline]
fn current() -> bool {
    WALK.get().is_none_or(|walk| walk.generation.load(Ordering::Acquire) == walk.sequence)
}

/// Only the two outer lists in the prepared draw. While consuming either
/// list, leave a nested draw (or a separately presented tooltip) native.
pub(super) fn enter(gui_frame: bool, generation: &'static AtomicU64, sequence: u64) -> impl Drop {
    struct Restore(Option<Pass>, Option<Walk>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            NEXT.set(self.0);
            WALK.set(self.1);
        }
    }
    Restore(NEXT.replace(Some(Pass { gui_frame, overlay: false })), WALK.replace(Some(Walk { generation, sequence })), std::marker::PhantomData)
}

mid_hook! {
    DRAW_LIST(ctx) -> Native = NATIVE, Done = DONE => {
        // Just after the context query. The game's extra nonvolatile saves
        // below this point are paired only with the native loop's restores.
        if !current() {
            return Exit::Done;
        }
        let end = unsafe { *((ctx.rbx + 8) as *const usize) };
        let Some(pass) = NEXT.take() else {
            ctx.r8 = end;
            ctx.r15 = ctx.rax;
            return Exit::Native;
        };
        let target = Target { graphics: ctx.r14, context: ctx.rax };
        let count = (end.wrapping_sub(unsafe { *(ctx.rbx as *const usize) }) >> 3) as i32;
        draw_list(&eu4_harmony_core_native::hooked_memory(), &target, ctx.rbx, count.max(0) as usize, pass);
        NEXT.set((!pass.overlay).then_some(Pass { overlay: true, ..pass }));
        Exit::Done
    }
}

struct Target {
    graphics: usize,
    context: usize,
}

struct Pose {
    transform: [f32; 16],
    time: f32,
    state: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
struct Rect {
    left: i16,
    top: i16,
    right: i16,
    bottom: i16,
}

impl Rect {
    fn intersect(self, width: i16, height: i16) -> Option<Self> {
        let visible = Self { top: self.top.max(0), left: self.left.max(0), bottom: self.bottom.min(height), right: self.right.min(width) };
        (visible.top < visible.bottom && visible.left < visible.right).then_some(visible)
    }
}

impl Target {
    fn rasterizer(&self, m: &Memory, state: usize) {
        unsafe {
            let set: unsafe extern "C" fn(usize, usize) = *(m.at(SET_RASTERIZER) as *const _);
            set(self.context, *((self.graphics + state) as *const usize));
        }
    }

    fn clipped(&self, m: &Memory, rect: Option<Rect>, draw: impl FnOnce()) {
        if let Some(rect) = rect {
            self.rasterizer(m, CLIP_STATE);
            if !current() {
                return;
            }
            unsafe {
                let set: unsafe extern "C" fn(usize, *const Rect) = *(m.at(SET_SCISSOR) as *const _);
                set(self.context, &rect);
            }
            if current() {
                draw();
            }
            if current() {
                self.rasterizer(m, NORMAL_STATE);
            }
        } else {
            draw();
        }
    }
}

struct Visual {
    state: u16,
    time: f32,
}

fn visual(node: usize) -> Option<Visual> {
    unsafe {
        let state: unsafe extern "C" fn(usize) -> u16 = *((*(node as *const usize) + STATE) as *const _);
        let state = state(node);
        if !current() {
            return None;
        }
        let time: unsafe extern "C" fn(usize) -> f32 = *((*(node as *const usize) + TIME) as *const _);
        let time = time(node);
        current().then_some(Visual { state, time })
    }
}

type Draw = unsafe extern "C" fn(usize, usize, usize, usize, f32, u16, usize);

fn draw_native(node: usize, target: &Target, pose: &Pose) {
    unsafe {
        let draw: Draw = *((*(node as *const usize) + DRAW) as *const _);
        draw(node, target.graphics, target.context, pose.transform.as_ptr() as usize, pose.time, pose.state, 0);
    }
}

struct Command {
    clip: Option<Rect>,
    packet: Packet,
}

impl Command {
    fn submit(&self, m: &Memory, target: &Target, backend: &backend::Backend) {
        target.clipped(m, self.clip, || backend.submit(&self.packet));
    }
}

fn draw_list(m: &Memory, target: &Target, list: usize, count: usize, pass: Pass) {
    let backend = backend::Backend::new(m, target);
    Batch::dispatch(m, target, list, count, |item| item.submit(m, target, &backend)).report(pass, count);
}

// Fixed stack space per list. Device objects cannot escape the call.
const LIMIT: usize = 8;
struct Batch<F> {
    items: [Option<Command>; LIMIT],
    count: usize,
    submit: F,
    long_text: direct_text::LongText,
    counts: Counts,
}

impl<F: FnMut(&Command)> Batch<F> {
    fn dispatch(m: &Memory, target: &Target, list: usize, count: usize, submit: F) -> Counts {
        let mut batch = Self { items: [const { None }; LIMIT], count: 0, submit, long_text: direct_text::LongText::default(), counts: Counts::default() };
        let mut textures = super::panels::projected().then(|| projected::Textures::new(m));
        for i in 0..count {
            if !current() {
                break;
            }
            // As in the original loop, retain the count but reload the vector's
            // storage after native calls. Never retain a slice of borrowed nodes.
            let node = unsafe { *((*(list as *const usize) as *const usize).add(i)) };
            if let Some(textures) = &mut textures {
                if let Err(error) = textures.prepare(node, || batch.flush()) {
                    log_once!("drawing: projected sprite unavailable: {error}");
                    continue;
                }
            }
            if current() {
                batch.draw(m, target, node);
            }
        }
        batch.flush();
        if let Some(textures) = textures {
            if current() && super::panels::projected() {
                textures.keep();
            }
        }
        batch.counts
    }

    fn draw(&mut self, m: &Memory, target: &Target, node: usize) {
        let clip = if unsafe { *((node + CLIPPED) as *const u8) } != 0 {
            let rect = unsafe { *((node + SCISSOR) as *const Rect) };
            let width = unsafe { *((target.graphics + WIDTH) as *const i16) };
            let height = unsafe { *((target.graphics + HEIGHT) as *const i16) };
            let Some(rect) = rect.intersect(width, height) else {
                self.counts.culled += 1;
                return;
            };
            Some(rect)
        } else {
            None
        };
        let table = unsafe { *(node as *const usize) };
        let class = table.wrapping_sub(m.base);
        if class == WINDOW && clip.is_none() {
            self.counts.containers += 1;
            return;
        }
        if matches!(class, SPRITE | ICON | TextTexture::CLASS) {
            // Only these getters are verified reads without side effects.
            // Rejected paths are safe to run in full after draining.
            let Some(Visual { state, time }) = visual(node) else { return };
            let pose = Pose { state, time, transform: unsafe { *((node + TRANSFORM) as *const [f32; 16]) } };
            let packet = if class == TextTexture::CLASS { text::capture(m, node, target, &pose) } else { sprite::capture(m, node, target, &pose) };
            if !current() {
                return;
            }
            if let Some(packet) = packet {
                self.push(Command { clip, packet });
                return;
            }
            self.counts.native_text += usize::from(class == TextTexture::CLASS);
            self.counts.native_sprites += usize::from(class != TextTexture::CLASS);
        }
        // A native draw can change textures, render targets or the device
        // state. Finish all earlier commands before even querying its state.
        self.flush();
        if !current() {
            return;
        }
        target.clipped(m, clip, || {
            // The font can load a page or replace a vertex buffer. It
            // counts as one batch of its own, but never enters the queue.
            if class == TEXT_RENDERER && direct_text::draw(m, node, &mut self.long_text, &mut self.counts.direct) {
                self.counts.batches += 1;
                return;
            }
            if !current() {
                return;
            }
            self.counts.native += 1;
            let Some(Visual { state, time }) = visual(node) else { return };
            unsafe {
                let draw: Draw = *((table + DRAW) as *const _);
                draw(node, target.graphics, target.context, node + TRANSFORM, time, state, 0);
            }
        });
    }

    fn push(&mut self, item: Command) {
        match item.packet.geometry {
            Geometry::Sprite { .. } => self.counts.sprites += 1,
            Geometry::Text(_) => self.counts.text += 1,
        }
        self.items[self.count] = Some(item);
        self.count += 1;
        if self.count == LIMIT {
            self.flush();
        }
    }

    fn flush(&mut self) {
        self.counts.batches += usize::from(self.count != 0);
        self.counts.multi += usize::from(self.count > 1);
        for item in &mut self.items[..self.count] {
            if current() {
                (self.submit)(item.as_ref().unwrap());
            }
            *item = None;
        }
        self.count = 0;
    }
}

#[cfg(test)]
mod tests;

#[derive(Default)]
struct Counts {
    culled: usize,
    containers: usize,
    sprites: usize,
    text: usize,
    direct: direct_text::Counts,
    native: usize,
    native_sprites: usize,
    native_text: usize,
    batches: usize,
    multi: usize,
}

impl Counts {
    fn report(&self, pass: Pass, nodes: usize) {
        if !cfg!(feature = "dev") {
            return;
        }
        use std::sync::atomic::{AtomicU64, Ordering};
        static SAMPLES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
        let index = usize::from(pass.gui_frame) * 2 + usize::from(pass.overlay);
        let sample = SAMPLES[index].fetch_add(1, Ordering::Relaxed) + 1;
        if sample <= 4 || sample.is_power_of_two() {
            let mode = if pass.gui_frame { "GUI" } else { "native" };
            let tree = if pass.overlay { "overlay" } else { "main" };
            let Self { culled, containers, sprites, text, direct, native, native_sprites, native_text, batches, multi } = self;
            let direct_text::Counts { empty, short, long, color, icon, other, lines, clip, font, length, copy_error, flag, incomplete } = direct;
            let direct_text = empty + short + long;
            let format = flag + incomplete;
            let native_direct_text = clip + font + length + format + copy_error;
            log!("drawing: GUI commands mode={mode} tree={tree} sample={sample} nodes={nodes} culled={culled} containers={containers} sprites={sprites} text={text} \
                native={native} native_sprites={native_sprites} native_text={native_text} batches={batches} multi={multi} \
                direct_text={direct_text} native_direct_text={native_direct_text} direct_clip={clip} direct_font={font} direct_length={length} direct_format={format} \
                direct_copy_error={copy_error} direct_empty={empty} direct_short={short} direct_long={long} direct_flag={flag} direct_incomplete={incomplete} \
                first_color={color} first_icon={icon} first_other={other} first_break={lines}");
        }
    }
}
