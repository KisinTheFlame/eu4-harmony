//! Text on whole pixels. The game places text in GUI units, which the
//! interface scale stretches to pixels, so at a scale above 1 a glyph's
//! corners fall between pixels, and the text effect's linear filter spreads
//! each texel over two. Its own correction, an origin of (-0.5, 0.5) GUI
//! units, is Direct3D 9's half pixel only at a scale of 1
//! (docs/game/interface/font-textures.md). A glyph drawn a texel to a pixel, as
//! `fill` draws system glyphs, is moved here so that its edges fall on pixel
//! edges and it is whole texels wide and tall:
//!
//! - in main text (0x15988e0), which draws straight to the screen;
//! - in button and tooltip text (0x1596660), which draws into a texture of
//!   its own and snaps each glyph to whole GUI units, cutting a glyph down or
//!   stretching it by up to one: the exact corners are kept instead, and
//!   snapped to the texture's pixels.
//!
//! Where the pixels are comes from the device: the projection in the first
//! four vertex shader constants and the viewport, as the text effect uses
//! them.
//!
//! The texture button and tooltip text is drawn into is then shown at the
//! element's place, in whole GUI units and with the same half pixel, and over
//! the text's size in GUI units, which the texture rounds up to whole pixels
//! (0x1551840): a texture made a texel to a pixel, and not a power of two, is
//! moved to pixel edges and shown at its own size.
use super::buttons;
use super::fill;
use super::glyphs::Glyph;
use eu4_harmony_core_native::objects::{BitmapFont, TextTexture};
use eu4_harmony_core_native::points::Point;
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{LazyLock, Mutex};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D9::{IDirect3DDevice9, IDirect3DTexture9, D3DSURFACE_DESC, D3DVIEWPORT9};

/// Main text, once a call, where the origin is set: `mov rax, -1`.
const MAIN_TEXT_BEGIN: usize = 0x159a1ea;
const MAIN_TEXT_BEGUN: usize = 0x159a1f1;
/// Main text, once a glyph's corners are known: `movsx eax, word [rdx];
/// movd xmm0, [r14+0x978]`.
const MAIN_TEXT_QUAD: usize = 0x159a954;
const MAIN_TEXT_QUAD_DONE: usize = 0x159a960;
/// Button text (`0x1596660`), once per call right after the render target,
/// viewport, and text projection constants are bound and right before the glyph
/// loop: `mov [rbp-0x18], rax; mov edx, esi; mov [rbp-0x10], edx`.
const BUTTON_TEXT_BEGIN: usize = 0x1597c48;
const BUTTON_TEXT_BEGUN: usize = 0x1597c51;
/// Button text, where the glyph's bottom is cut to whole GUI units:
/// `cvttss2si eax, xmm1; movd xmm2, eax`.
const BUTTON_QUAD: usize = 0x159858c;
const BUTTON_QUAD_DONE: usize = 0x1598594;
/// A text texture shown, before its matrix goes to the constants: `mov r9d,
/// -1; lea r8, [rbp-0x40]`.
const TEXTURE_SHOWN: usize = 0x1551a73;
const TEXTURE_SHOWN_DONE: usize = 0x1551a7d;

/// How GUI units become pixels: x in pixels is `ax * x + bx`, y is
/// `ay * y + by`; GUI y grows upward, so `ay` is negative.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Transform {
    ax: f32,
    bx: f32,
    ay: f32,
    by: f32,
}

impl Transform {
    /// Whether `m` is an axis-aligned 2D orthographic projection matrix.
    fn is_plain_2d(m: &[f32; 16]) -> bool {
        m[1] == 0.0 && m[4] == 0.0 && m[8] == 0.0 && m[9] == 0.0 && m[3] == 0.0 && m[7] == 0.0 && m[11] == 0.0 && m[15] == 1.0
    }

    /// From a projection, the constants `c0` to `c3` as 16 floats, and the
    /// viewport: None for anything but a plain 2D projection.
    fn new(m: &[f32; 16], viewport: &D3DVIEWPORT9) -> Option<Self> {
        let plain = Self::is_plain_2d(m);
        let (w, h) = (viewport.Width as f32, viewport.Height as f32);
        let t = Transform {
            ax: m[0] * w / 2.0,
            bx: (m[12] + 1.0) * w / 2.0 + viewport.X as f32,
            ay: -m[5] * h / 2.0,
            by: (1.0 - m[13]) * h / 2.0 + viewport.Y as f32,
        };
        let finite = t.ax.is_finite() && t.bx.is_finite() && t.ay.is_finite() && t.by.is_finite();
        (plain && finite && t.ax > 0.0 && t.ay < 0.0).then_some(t)
    }

    fn of(device: &IDirect3DDevice9) -> Option<DeviceProjection> {
        let (mut m, mut viewport) = ([0f32; 16], D3DVIEWPORT9::default());
        unsafe {
            if let Err(e) = device.GetVertexShaderConstantF(0, m.as_mut_ptr(), 4) {
                log_once!("text pixels: GetVertexShaderConstantF failed, text snapping skipped: {e}");
                return None;
            }
            if let Err(e) = device.GetViewport(&mut viewport) {
                log_once!("text pixels: GetViewport failed, text snapping skipped: {e}");
                return None;
            }
        }
        Self::new(&m, &viewport).map(|transform| DeviceProjection { transform, viewport })
    }

    /// Puts `self` into `m`, a plain 2D projection with `viewport`.
    fn write(self, m: &mut [f32; 16], viewport: &D3DVIEWPORT9) {
        let (w, h) = (viewport.Width as f32, viewport.Height as f32);
        m[0] = self.ax * 2.0 / w;
        m[12] = (self.bx - viewport.X as f32) * 2.0 / w - 1.0;
        m[5] = -self.ay * 2.0 / h;
        m[13] = 1.0 - (self.by - viewport.Y as f32) * 2.0 / h;
    }
}

/// A plain 2D projection captured together with its Direct3D viewport.
#[derive(Clone, Copy)]
struct DeviceProjection {
    transform: Transform,
    viewport: D3DVIEWPORT9,
}

/// Relative scale tolerance for direct-to-screen unscaled text and textures:
/// absorbs float rounding in the projection matrix and font scale while
/// rejecting any non-1:1 interface scale (such as 0.9 or 0.99).
const SCREEN_SCALE_TOLERANCE: f32 = 1e-3;

/// Maximum relative mismatch accepted when the game truncates the virtual GUI
/// viewport size `(W / ui_scale, H / ui_scale)` to integers (`0x14d9581`):
/// even at EU4's minimum logical height and `MOST_DENSE = 4.0`, dropping under
/// one GUI unit shifts the scale by less than 0.6%, while capping at 1% stops
/// tiny viewports from accepting an unrelated scale via the 1-unit slack.
const TRUNCATED_SCALE_CAP: f32 = 1.01;

/// Whether a texture dimension `texels` matches `expected` pixels rounded up
/// by less than one pixel, as `buttons::texture_pixels` sizes render targets.
fn is_rounded_up(expected: f32, texels: f32) -> bool {
    texels >= expected - 0.01 && texels < expected + 1.01
}

/// Whether a virtual GUI dimension `actual` matches `exact` truncated down by
/// less than one GUI unit, as `0x14d9581` / `0x14d9588` compute `[r15+0x490]`
/// and `[r15+0x494]` from `backbuffer / interface_scale`.
fn is_truncated_down(exact: f32, actual: f32) -> bool {
    actual <= exact + 0.01 && actual > exact - 1.01
}

/// A glyph's corners in GUI units, before the origin is added.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Quad {
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
}

/// Projection and glyph density validated once per text draw call, so tiny
/// punctuation and full-sized letters always make the same snap decision.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GlyphSnap {
    transform: Transform,
    /// Pixels per GUI unit used to choose the snapped pixel origin:
    /// - for direct-to-screen main text, `transform.ax` / `-transform.ay`
    ///   (already verified equal to `1 / font_scale`), keeping displacement
    ///   within half a pixel even at large screen coordinates;
    /// - for button/tooltip text textures whose dimensions round up to whole
    ///   pixels, the font's own `1 / font_scale` so glyphs do not drift apart
    ///   along a line.
    density_x: f32,
    density_y: f32,
}

impl GlyphSnap {
    /// For main text drawn straight to the screen: enabled only when the
    /// projection draws the font's glyphs one texel to one screen pixel.
    /// When `font_scale < 1.0`, accounts for EU4 truncating the virtual GUI
    /// viewport size (`W / ui_scale`, `H / ui_scale`) to integers at
    /// `0x14d9581`, which makes `transform.ax * font_scale` slightly above 1.
    fn for_screen(transform: Transform, viewport: &D3DVIEWPORT9, font_scale: f32) -> Option<Self> {
        if !(font_scale > 0.0 && font_scale.is_finite()) || viewport.Width == 0 || viewport.Height == 0 {
            return None;
        }
        let sx = transform.ax * font_scale;
        let sy = -transform.ay * font_scale;
        let matches = if font_scale < 1.0 {
            let (vp_w, vp_h) = (viewport.Width as f32, viewport.Height as f32);
            let (gui_w, gui_h) = (vp_w / transform.ax, vp_h / -transform.ay);
            let (exact_w, exact_h) = (vp_w * font_scale, vp_h * font_scale);
            is_truncated_down(exact_w, gui_w)
                && is_truncated_down(exact_h, gui_h)
                && sx >= 1.0 - SCREEN_SCALE_TOLERANCE
                && sy >= 1.0 - SCREEN_SCALE_TOLERANCE
                && sx <= TRUNCATED_SCALE_CAP
                && sy <= TRUNCATED_SCALE_CAP
        } else {
            (sx - 1.0).abs() <= SCREEN_SCALE_TOLERANCE && (sy - 1.0).abs() <= SCREEN_SCALE_TOLERANCE
        };
        matches.then_some(Self { transform, density_x: transform.ax, density_y: -transform.ay })
    }

    /// For button/tooltip text drawn into a texture of `viewport` pixels:
    /// enabled when `viewport` matches the font's texel density (exact at
    /// `font_scale == 1.0`, or rounded up by less than one pixel as
    /// `buttons::texture_pixels` does when `font_scale < 1.0`).
    fn for_texture(transform: Transform, viewport: &D3DVIEWPORT9, font_scale: f32) -> Option<Self> {
        if !(font_scale > 0.0 && font_scale.is_finite()) || viewport.Width == 0 || viewport.Height == 0 {
            return None;
        }
        let density = 1.0 / font_scale;
        let (tex_w, tex_h) = (viewport.Width as f32, viewport.Height as f32);
        let matches = if font_scale < 1.0 {
            let (gui_w, gui_h) = (tex_w / transform.ax, tex_h / -transform.ay);
            is_rounded_up(gui_w * density, tex_w) && is_rounded_up(gui_h * density, tex_h)
        } else {
            (transform.ax * font_scale - 1.0).abs() <= SCREEN_SCALE_TOLERANCE && (-transform.ay * font_scale - 1.0).abs() <= SCREEN_SCALE_TOLERANCE
        };
        matches.then_some(Self { transform, density_x: density, density_y: density })
    }

    /// Moves `exact` (`width` by `height` texels) so that with `origin` added
    /// its edges fall on pixel edges and it is as many pixels wide and tall.
    /// In Direct3D 9 pixel `k` is centred on `k`, so its edges are at
    /// `k - 0.5` and `k + 0.5`.
    fn snap(self, origin: (f32, f32), exact: Quad, width: u16, height: u16) -> Option<Quad> {
        let (width, height) = (width as f32, height as f32);
        if width < 1.0 || height < 1.0 {
            return None;
        }
        let t = self.transform;
        let (ox, oy) = origin;
        let left = (self.density_x * (exact.left + ox) + t.bx + 0.5).round();
        let top = (-self.density_y * (exact.top + oy) + t.by + 0.5).round();
        let x = |edge: f32| (edge - 0.5 - t.bx) / t.ax - ox;
        let y = |edge: f32| (edge - 0.5 - t.by) / t.ay - oy;
        Some(Quad { left: x(left), right: x(left + width), bottom: y(top + height), top: y(top) })
    }
}

/// A text texture of `texels` that `t` shows over a mesh of `size` GUI units,
/// from `corner` (the texture's bottom left) to `extent` from it: `t`
/// changed so that the texture's edges fall on pixel edges and it is shown
/// a texel to a pixel. None when the mesh is cut or turned (`extent` is not
/// `size`), when the interface scales the texture down (`< 1.0`), or when `t`
/// does not show the texture about a texel to a pixel: the texture is the
/// size in pixels rounded up.
fn show(t: Transform, corner: (f32, f32), extent: (f32, f32), size: [i32; 2], texels: [u32; 2]) -> Option<Transform> {
    let (width, height) = (size[0] as f32, size[1] as f32);
    let (across, down) = (texels[0] as f32, texels[1] as f32);
    if width < 1.0
        || height < 1.0
        || extent != (width, height)
        || t.ax < 1.0 - SCREEN_SCALE_TOLERANCE
        || -t.ay < 1.0 - SCREEN_SCALE_TOLERANCE
        || !is_rounded_up(t.ax * width, across)
        || !is_rounded_up(-t.ay * height, down)
    {
        return None;
    }
    let (ax, ay) = (across / width, -down / height);
    let left = (t.ax * corner.0 + t.bx + 0.5).round() - 0.5;
    let bottom = (t.ay * corner.1 + t.by + 0.5).round() - 0.5;
    Some(Transform { ax, bx: left - ax * corner.0, ay, by: bottom - ay * corner.1 })
}

fn record(glyph: usize) -> Glyph {
    unsafe { std::ptr::read_unaligned(glyph as *const Glyph) }
}

thread_local! {
    /// Main text's validated snap state for the call drawing on this thread,
    /// None when its font is not filled or not drawn a texel to a pixel.
    static MAIN: Cell<Option<GlyphSnap>> = const { Cell::new(None) };
    /// Button/tooltip text's validated snap state for the active `0x1596660`
    /// call on this thread, hoisted out of the per-glyph `BUTTON_QUAD_HOOK`.
    static BUTTON: Cell<Option<GlyphSnap>> = const { Cell::new(None) };
}

/// Main text with `font` begins.
fn main_text_begins(font: Option<BitmapFont>) {
    let snap = font.and_then(|f| {
        let scale = unsafe { f.scale_raw() };
        let proj = fill::with_device_of(f, Transform::of).flatten()?;
        GlyphSnap::for_screen(proj.transform, &proj.viewport, scale)
    });
    MAIN.set(snap);
}

/// Button/tooltip text with `font` begins: captures the render target's
/// viewport and projection once before the glyph loop (and before any inline
/// icon draw can overwrite vertex-shader constants).
fn button_text_begins(font: Option<BitmapFont>) {
    let snap = font.and_then(|f| {
        let scale = unsafe { f.scale_raw() };
        let proj = fill::with_device_of(f, Transform::of).flatten()?;
        GlyphSnap::for_texture(proj.transform, &proj.viewport, scale)
    });
    BUTTON.set(snap);
}

/// Main text's glyph `glyph`: its corners, `left` and `bottom` and the
/// `right` and `top` after them, snapped in place; the origin at `origin`.
unsafe fn main_text_quad(glyph: usize, left: *mut f32, bottom: *mut f32, right_top: *mut [f32; 2], origin: *const [f32; 3]) {
    let Some(snapping) = MAIN.get() else { return };
    let g = record(glyph);
    let (o, [right, top]) = unsafe { (*origin, *right_top) };
    let exact = Quad { left: unsafe { *left }, right, bottom: unsafe { *bottom }, top };
    if let Some(q) = snapping.snap((o[0], o[1]), exact, g.width, g.height) {
        unsafe {
            (*left, *bottom, *right_top) = (q.left, q.bottom, [q.right, q.top]);
        }
    }
}

mid_hook! {
    /// Replaces `movsx eax, word [rdx]; movd xmm0, [r14+0x978]`, with the glyph
    /// in `rdx`, its left in `xmm4` (and the game's `[rsp+0x50]`), its right in
    /// `xmm14`, its bottom in `xmm2` (and `[rsp+0x70]`) and its top in `xmm15`;
    /// the origin at the game's `[rbp-0x20]`.
    MAIN_TEXT_QUAD_HOOK(ctx) -> Done = MAIN_TEXT_QUAD_DONE => {
        let mut left = ctx.xmm_f32(4);
        let mut bottom = ctx.xmm_f32(2);
        let mut right_top = [ctx.xmm_f32(14), ctx.xmm_f32(15)];
        unsafe { main_text_quad(ctx.rdx, &mut left, &mut bottom, &mut right_top, ctx.frame_addr(-0x20) as *const [f32; 3]) };
        ctx.set_xmm_f32(4, left);
        ctx.set_xmm_f32(2, bottom);
        ctx.set_xmm_f32(14, right_top[0]);
        ctx.set_xmm_f32(15, right_top[1]);
        unsafe {
            *(ctx.stack_addr(0x50) as *mut f32) = left;
            *(ctx.stack_addr(0x70) as *mut f32) = bottom;
        }
        ctx.set_eax(unsafe { *(ctx.rdx as *const i16) } as i32 as u32);
        let page_width = BitmapFont::from_addr(ctx.r14).and_then(|font| unsafe { font.page_size().get_raw(0) }).unwrap_or(0);
        ctx.xmm[0] = [0; 16];
        ctx.xmm[0][..4].copy_from_slice(&page_width.to_le_bytes());
        Exit::Done
    }
}

mid_hook! {
    /// Replaces `mov rax, -1` once main text has set its origin; the font is in
    /// `r14`.
    MAIN_TEXT_BEGIN_HOOK(ctx) -> Begun = MAIN_TEXT_BEGUN => {
        main_text_begins(BitmapFont::from_addr(ctx.r14));
        ctx.rax = usize::MAX;
        Exit::Begun
    }
}

mid_hook! {
    /// Replaces `mov [rbp-0x18], rax; mov edx, esi; mov [rbp-0x10], edx` once
    /// button/tooltip text (`0x1596660`) has bound its render target and
    /// projection constants; the font is in `rdi`.
    BUTTON_TEXT_BEGIN_HOOK(ctx) -> Begun = BUTTON_TEXT_BEGUN => {
        unsafe { *(ctx.frame_addr(-0x18) as *mut usize) = ctx.rax };
        let edx = ctx.rsi as u32;
        ctx.set_edx(edx);
        unsafe { *(ctx.frame_addr(-0x10) as *mut u32) = edx };
        button_text_begins(BitmapFont::from_addr(ctx.rdi));
        Exit::Begun
    }
}

/// Button text's glyph `glyph`, at pen `pen` with the font's `scale`, its
/// bottom `bottom` exact, its origin (`ox`, `oy`): the corners its vertices
/// take, as floats, where the game cut them to whole GUI units. `ints` holds
/// the game's left and right (`r10d`, `r11d`) and `top` its top (the game's
/// `[rbp+0x2c]`); all three are replaced by their floats' bits, and the
/// bottom's bits are returned.
#[expect(clippy::too_many_arguments, reason = "mirrors the button-text quad hook inputs")]
unsafe fn button_quad(glyph: usize, ints: *mut [u64; 2], top: *mut i32, bottom: u32, pen: u32, scale: u32, ox: u32, oy: u32) -> u32 {
    let (bottom, pen, scale) = (f32::from_bits(bottom), f32::from_bits(pen), f32::from_bits(scale));
    let g = record(glyph);
    let left = pen + g.x_offset as f32 * scale;
    let exact = Quad { left, right: left + g.width as f32 * scale, bottom, top: bottom + g.height as f32 * scale };
    let snapped = BUTTON.get().and_then(|s| s.snap((f32::from_bits(ox), f32::from_bits(oy)), exact, g.width, g.height));
    // Without pixels to snap to, the game's own whole units.
    let q = snapped.unwrap_or(Quad { left: exact.left.trunc(), right: exact.right.trunc(), bottom: exact.bottom.trunc(), top: exact.top.trunc() });
    unsafe {
        *ints = [q.left.to_bits() as u64, q.right.to_bits() as u64];
        *top = q.top.to_bits() as i32;
    }
    q.bottom.to_bits()
}

mid_hook! {
    /// Replaces `cvttss2si eax, xmm1; movd xmm2, eax`: the glyph's exact bottom
    /// is in `xmm1`, its left and right cut to whole GUI units in `r10d` and
    /// `r11d`, its top in the game's `[rbp+0x2c]`; the glyph in `r8`, the pen
    /// in `xmm10`, the scale in `xmm11`, the origin in `xmm14` and `xmm15`.
    /// The conversions of the four back to floats are written out (see
    /// [`points`]), so floats' bits go where the ints were.
    BUTTON_QUAD_HOOK(ctx) -> Done = BUTTON_QUAD_DONE => {
        let mut ints = [ctx.r10 as u64, ctx.r11 as u64];
        let top = ctx.frame_addr(0x2c) as *mut i32;
        let bottom_bits = unsafe {
            button_quad(
                ctx.r8,
                &mut ints,
                top,
                ctx.xmm_f32(1).to_bits(),
                ctx.xmm_f32(10).to_bits(),
                ctx.xmm_f32(11).to_bits(),
                ctx.xmm_f32(14).to_bits(),
                ctx.xmm_f32(15).to_bits(),
            )
        };
        ctx.r10 = ints[0] as usize;
        ctx.r11 = ints[1] as usize;
        ctx.set_eax(bottom_bits);
        ctx.xmm[2] = [0; 16];
        ctx.xmm[2][..4].copy_from_slice(&bottom_bits.to_le_bytes());
        Exit::Done
    }
}

/// Bounded cache of `(wrapper -> (raw IDirect3DTexture9*, [width, height]))`
/// avoiding per-widget `IDirect3DTexture9::GetLevelDesc(0)` COM locks in
/// `TEXTURE_SHOWN_HOOK`. Entries are validated by raw texture pointer (guarding
/// against in-place texture swaps) and invalidated on `DESTROY_TEXTURE`,
/// device reset, and shutdown.
const MAX_CACHED_TEXTURES: usize = 4096;

#[derive(Default)]
struct TextureSizeCache {
    entries: HashMap<usize, (usize, [u32; 2])>,
}

impl TextureSizeCache {
    fn get(&self, wrapper: usize, raw_texture: usize) -> Option<[u32; 2]> {
        let &(cached_raw, dims) = self.entries.get(&wrapper)?;
        (cached_raw == raw_texture).then_some(dims)
    }

    fn insert(&mut self, wrapper: usize, raw_texture: usize, dims: [u32; 2]) {
        if self.entries.len() >= MAX_CACHED_TEXTURES && !self.entries.contains_key(&wrapper) {
            self.entries.clear();
        }
        self.entries.insert(wrapper, (raw_texture, dims));
    }

    fn remove(&mut self, wrapper: usize) {
        self.entries.remove(&wrapper);
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

static TEXTURE_SIZES: LazyLock<Mutex<TextureSizeCache>> = LazyLock::new(Default::default);

/// Invalidates cached texture dimensions when `DESTROY_TEXTURE` (`0x16d80f0`)
/// frees `wrapper`.
pub(super) fn texture_destroyed(wrapper: usize) {
    TEXTURE_SIZES.lock().unwrap_or_else(|e| e.into_inner()).remove(wrapper);
}

/// Clears cached text-texture dimensions on D3D9 device reset or shutdown.
pub(super) fn clear_caches() {
    TEXTURE_SIZES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

unsafe fn texture_dimensions(wrapper: usize, raw: *mut c_void) -> Option<[u32; 2]> {
    let raw_key = raw as usize;
    if let Some(dims) = TEXTURE_SIZES.lock().unwrap_or_else(|e| e.into_inner()).get(wrapper, raw_key) {
        return Some(dims);
    }
    let texture = unsafe { IDirect3DTexture9::from_raw_borrowed(&raw) }?;
    let mut desc = D3DSURFACE_DESC::default();
    if let Err(e) = unsafe { texture.GetLevelDesc(0, &mut desc) } {
        log_once!("text pixels: GetLevelDesc failed in texture_shown: {e}");
        return None;
    }
    let dims = [desc.Width, desc.Height];
    TEXTURE_SIZES.lock().unwrap_or_else(|e| e.into_inner()).insert(wrapper, raw_key, dims);
    Some(dims)
}

unsafe fn current_viewport(raw_texture: *mut c_void) -> Option<D3DVIEWPORT9> {
    if let Some(result) = fill::with_device(|device| {
        let mut viewport = D3DVIEWPORT9::default();
        match unsafe { device.GetViewport(&mut viewport) } {
            Ok(()) => Some(viewport),
            Err(e) => {
                log_once!("text pixels: GetViewport failed in texture_shown: {e}");
                None
            }
        }
    }) {
        return result;
    }
    let texture = unsafe { IDirect3DTexture9::from_raw_borrowed(&raw_texture) }?;
    let device = match unsafe { texture.GetDevice() } {
        Ok(d) => d,
        Err(e) => {
            log_once!("text pixels: GetDevice failed in texture_shown: {e}");
            return None;
        }
    };
    let mut viewport = D3DVIEWPORT9::default();
    if let Err(e) = unsafe { device.GetViewport(&mut viewport) } {
        log_once!("text pixels: GetViewport failed in texture_shown: {e}");
        return None;
    }
    Some(viewport)
}

/// The text texture of `element` is shown with `matrix`, which goes to the
/// vertex shader's constants next.
unsafe fn texture_shown(element: TextTexture, matrix: *mut [f32; 16]) {
    unsafe {
        let wrapper = element.texture_raw();
        // A texture a power of two across shows only the part of it the text
        // takes.
        if wrapper == 0 || buttons::powers_of_two() {
            return;
        }
        // Pure-memory early exits before touching cached state or D3D9:
        // skip degenerate, clipped/rotated, and non-plain-2D text elements.
        let size = element.size().read_array_raw();
        let (width, height) = (size[0] as f32, size[1] as f32);
        if width < 1.0 || height < 1.0 {
            return;
        }
        let [ex, ey] = element.extent().read_array_raw();
        if (ex, ey) != (width, height) {
            return;
        }
        let m = &mut *matrix;
        if !Transform::is_plain_2d(m) {
            return;
        }
        let raw = *(wrapper as *const *mut c_void);
        if raw.is_null() {
            return;
        }
        let Some(texels) = texture_dimensions(wrapper, raw) else { return };
        let Some(viewport) = current_viewport(raw) else { return };
        let Some(t) = Transform::new(m, &viewport) else { return };
        let [cx, cy] = element.corner().read_array_raw();
        if let Some(shown) = show(t, (cx, cy), (ex, ey), size, texels) {
            shown.write(m, &viewport);
        }
    }
}

mid_hook! {
    /// Replaces `mov r9d, -1; lea r8, [rbp-0x40]` as a text texture is shown:
    /// the element is in `rbx`, the matrix at the game's `[rbp-0x40]`.
    TEXTURE_SHOWN_HOOK(ctx) -> Done = TEXTURE_SHOWN_DONE => {
        if let Some(element) = TextTexture::from_addr(ctx.rbx) {
            unsafe { texture_shown(element, ctx.frame_addr(-0x40) as *mut [f32; 16]) };
        }
        ctx.set_r9d(u32::MAX);
        ctx.r8 = ctx.frame_addr(-0x40);
        Exit::Done
    }
}

pub fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(MAIN_TEXT_BEGIN, "48 c7 c0 ff ff ff ff", "text drawing begins", &MAIN_TEXT_BEGIN_HOOK),
        Point::mid_hook(MAIN_TEXT_QUAD, "0f bf 02 66 41 0f 6e 86 78 09 00 00", "text drawing glyph corners", &MAIN_TEXT_QUAD_HOOK)
            .uses(&[BitmapFont::PAGE_SIZE]),
        Point::mid_hook(BUTTON_TEXT_BEGIN, "48 89 45 e8 8b d6 89 55 f0", "button text drawing begins", &BUTTON_TEXT_BEGIN_HOOK),
        Point::mid_hook(BUTTON_QUAD, "f3 0f 2c c1 66 0f 6e d0", "button text glyph corners", &BUTTON_QUAD_HOOK),
        // The four corners go into the vertices as floats already.
        Point::write(0x1598594usize, "0f 5b d2", "button text bottom kept", "0f 1f 00"),
        Point::write(0x159859cusize, "0f 5b c0", "button text left kept", "0f 1f 00"),
        Point::write(0x1598601usize, "0f 5b ff", "button text top kept", "0f 1f 00"),
        Point::write(0x1598643usize, "0f 5b c0", "button text right kept", "0f 1f 00"),
        Point::mid_hook(TEXTURE_SHOWN, "41 b9 ff ff ff ff 4c 8d 45 c0", "text texture matrix", &TEXTURE_SHOWN_HOOK),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport(width: u32, height: u32) -> D3DVIEWPORT9 {
        D3DVIEWPORT9 { X: 0, Y: 0, Width: width, Height: height, MinZ: 0.0, MaxZ: 1.0 }
    }

    /// The interface's projection at `width`x`height` and a scale of `s`,
    /// moved by `(tx, ty)`, matching EU4's integer truncation of virtual GUI
    /// dimensions at `0x14d9581`.
    fn screen_at(width: u32, height: u32, s: f32, tx: f32, ty: f32) -> (Transform, D3DVIEWPORT9) {
        let (w, h) = ((width as f32 / s).trunc(), (height as f32 / s).trunc());
        let vp = viewport(width, height);
        let mut m = [0f32; 16];
        (m[0], m[5], m[10], m[12], m[13], m[15]) = (2.0 / w, 2.0 / h, 1.0, tx, ty, 1.0);
        (Transform::new(&m, &vp).unwrap(), vp)
    }

    /// The interface's projection at 3840x2160 and a scale of `s`, moved by
    /// `(tx, ty)`, as the game sets it.
    fn screen(s: f32, tx: f32, ty: f32) -> (Transform, D3DVIEWPORT9) {
        screen_at(3840, 2160, s, tx, ty)
    }

    fn on_pixel_edges(t: Transform, origin: (f32, f32), q: Quad) {
        let px = |v: f32| t.ax * (v + origin.0) + t.bx + 0.5;
        let py = |v: f32| t.ay * (v + origin.1) + t.by + 0.5;
        for e in [px(q.left), px(q.right), py(q.top), py(q.bottom)] {
            assert!((e - e.round()).abs() < 1e-3, "{e} is no pixel edge in {q:?}");
        }
    }

    #[test]
    fn glyphs_drawn_a_texel_to_a_pixel_land_on_pixel_edges_whole_texels_wide() {
        for (s, tx) in [(1.5f32, 0.56875f32), (1.6, -0.22416669), (1.0, 0.3)] {
            let (t, vp) = screen(s, tx, -0.1377778);
            let snapping = GlyphSnap::for_screen(t, &vp, 1.0 / s).unwrap();
            // A 22 by 21 glyph and a 2 by 2 period at a pen between pixels.
            for (w, h) in [(22u16, 21u16), (2, 2), (1, 1)] {
                let exact = Quad { left: 103.3, right: 103.3 + w as f32 / s, bottom: 40.1, top: 40.1 + h as f32 / s };
                let q = snapping.snap((-0.5, 0.5), exact, w, h).unwrap();
                on_pixel_edges(t, (-0.5, 0.5), q);
                assert!((t.ax * (q.right - q.left) - w as f32).abs() < 1e-3);
                assert!((-t.ay * (q.top - q.bottom) - h as f32).abs() < 1e-3);
                // Moved by less than a pixel.
                assert!((t.ax * (q.left - exact.left)).abs() <= 1.0);
                assert!((-t.ay * (q.top - exact.top)).abs() <= 1.0);
            }
        }
    }

    #[test]
    fn screen_text_snaps_when_virtual_gui_resolution_is_truncated_to_integers() {
        // Resolutions and UI scales where trunc(H / s) shifts -t.ay / s above
        // 1.001 (e.g. 1280x800 @ 1.2 -> gui_h = 666, sy = 1.001001).
        for (w, h, s) in [
            (1280u32, 800u32, 1.2f32),
            (1280, 720, 1.3),
            (1366, 768, 1.3),
            (1366, 768, 1.7),
            (1600, 900, 1.4),
            (1920, 1080, 1.45),
            (1920, 1080, 2.2),
            (2560, 1440, 1.9),
            (3840, 2160, 2.9),
        ] {
            let (t, vp) = screen_at(w, h, s, 0.25, -0.15);
            let snapping = GlyphSnap::for_screen(t, &vp, 1.0 / s).unwrap_or_else(|| panic!("{w}x{h} @ {s} must snap"));
            let exact = Quad { left: 400.3, right: 400.3 + 16.0 / s, bottom: 250.2, top: 250.2 + 18.0 / s };
            let q = snapping.snap((-0.5, 0.5), exact, 16, 18).unwrap();
            on_pixel_edges(t, (-0.5, 0.5), q);
            assert!((t.ax * (q.left - exact.left)).abs() <= 0.5 + 1e-3);
            assert!((-t.ay * (q.top - exact.top)).abs() <= 0.5 + 1e-3);
        }
    }

    #[test]
    fn a_text_texture_slightly_denser_than_the_glyphs_still_takes_them_whole() {
        // 149 by 31 GUI units drawn into a texture of 239 by 50 pixels, as a
        // button's text is at 1.6: 1.604 and 1.613 pixels a unit.
        let mut m = [0f32; 16];
        (m[0], m[5], m[10], m[12], m[13], m[15]) = (2.0 / 149.0, 2.0 / 31.0, 1.0, -1.0, -1.0, 1.0);
        let vp = viewport(239, 50);
        let t = Transform::new(&m, &vp).unwrap();
        let snapping = GlyphSnap::for_texture(t, &vp, 1.0 / 1.6).unwrap();
        let glyph = |pen: f32| Quad { left: pen, right: pen + 13.75, bottom: 9.125, top: 22.25 };
        let (a, b) = (snapping.snap((-0.5, 0.5), glyph(46.5), 22, 21).unwrap(), snapping.snap((-0.5, 0.5), glyph(46.5 + 13.75 * 20.0), 22, 21).unwrap());
        on_pixel_edges(t, (-0.5, 0.5), a);
        on_pixel_edges(t, (-0.5, 0.5), b);
        assert!((t.ax * (a.right - a.left) - 22.0).abs() < 1e-3);
        // Twenty glyphs on, still 22 pixels a glyph: the texture's slightly
        // larger unit does not spread them.
        assert!((t.ax * (b.left - a.left) - 440.0).abs() < 1e-2, "{}", t.ax * (b.left - a.left));
    }

    #[test]
    fn compact_button_textures_above_scale_one_still_snap() {
        // Single-line, narrow, tiny, and multi-frame button textures have
        // larger relative rounding from ceil(gui * density), which must still
        // snap.
        for (gui_w, gui_h, scale, tex_w, tex_h) in [
            (100.0f32, 16.0f32, 1.2f32, 120u32, 20u32),
            (100.0, 21.0, 1.1, 110, 24),
            (100.0, 17.0, 1.25, 125, 22),
            (13.0, 18.0, 1.5, 20, 27),
            (1.0, 1.0, 1.5, 2, 2),
            (2.0, 2.0, 1.25, 3, 3),
            // 3-frame button texture (101 * 3 = 303 GUI units wide @ 1.6x).
            (303.0, 24.0, 1.6, 485, 39),
        ] {
            let mut m = [0f32; 16];
            (m[0], m[5], m[10], m[12], m[13], m[15]) = (2.0 / gui_w, 2.0 / gui_h, 1.0, -1.0, -1.0, 1.0);
            let vp = D3DVIEWPORT9 { X: 12, Y: 7, Width: tex_w, Height: tex_h, MinZ: 0.0, MaxZ: 1.0 };
            let t = Transform::new(&m, &vp).unwrap();
            let snapping = GlyphSnap::for_texture(t, &vp, 1.0 / scale).expect("compact button texture must snap");
            let exact = Quad { left: 2.3, right: 2.3 + 15.0 / scale, bottom: 1.2, top: 1.2 + 16.0 / scale };
            let q = snapping.snap((-0.5, 0.5), exact, 15, 16).unwrap();
            on_pixel_edges(t, (-0.5, 0.5), q);
            assert!((t.ax * (q.right - q.left) - 15.0).abs() < 1e-3);
            assert!((-t.ay * (q.top - q.bottom) - 16.0).abs() < 1e-3);
        }
    }

    #[test]
    fn button_textures_at_scale_one_or_below_snap_only_when_unscaled() {
        let mut m = [0f32; 16];
        (m[0], m[5], m[10], m[12], m[13], m[15]) = (2.0 / 80.0, 2.0 / 20.0, 1.0, -1.0, -1.0, 1.0);
        // At ui_scale <= 1.0 the font keeps scale 1.0 and draws 1:1 into its
        // own 80x20 texture.
        let vp = viewport(80, 20);
        let t = Transform::new(&m, &vp).unwrap();
        assert!(GlyphSnap::for_texture(t, &vp, 1.0).is_some());
        // A font stretched above scale 1.0, a power-of-two padded texture, or
        // an empty viewport does not match the font density.
        assert_eq!(GlyphSnap::for_texture(t, &vp, 2.0), None);
        assert_eq!(GlyphSnap::for_texture(t, &viewport(0, 20), 1.0), None);
        assert_eq!(GlyphSnap::for_texture(t, &viewport(80, 0), 1.0), None);
        let pot_vp = viewport(256, 32);
        let pot_t = Transform::new(&m, &pot_vp).unwrap();
        assert_eq!(GlyphSnap::for_texture(pot_t, &pot_vp, 1.0 / 1.5), None);
        assert_eq!(GlyphSnap::for_texture(pot_t, &pot_vp, 1.0), None);
    }

    #[test]
    fn glyphs_in_a_scaled_interface_are_left_alone_regardless_of_size() {
        // An unscaled font (scale = 1.0) drawn through any non-1.0 screen
        // projection must skip snapping for the whole draw call so tiny
        // punctuation (1x1, 2x2) is never displaced while letters stay put.
        for s in [0.5f32, 0.9, 0.95, 0.98, 0.99, 1.01, 1.1, 1.6] {
            let (t, vp) = screen(s, 0.3, -0.1377778);
            assert_eq!(GlyphSnap::for_screen(t, &vp, 1.0), None, "scale {s}");
        }
        // A font scaled for 1.5 drawn at 1.6, or a UI scale above MOST_DENSE
        // (5.0 vs font density 4.0), is also not 1:1.
        let (t16, vp16) = screen(1.6, 0.0, 0.0);
        assert_eq!(GlyphSnap::for_screen(t16, &vp16, 1.0 / 1.5), None);
        let (t5, vp5) = screen(5.0, 0.0, 0.0);
        assert_eq!(GlyphSnap::for_screen(t5, &vp5, 1.0 / 4.0), None);
        // Invalid scales and empty viewports are rejected.
        let (t1, vp1) = screen(1.0, 0.3, -0.1377778);
        for bad in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(GlyphSnap::for_screen(t1, &vp1, bad), None, "scale {bad}");
        }
        assert_eq!(GlyphSnap::for_screen(t1, &viewport(0, 2160), 1.0), None);
        // At 1.0, snapping stays active for tiny and full-sized glyphs alike.
        let snapping = GlyphSnap::for_screen(t1, &vp1, 1.0).unwrap();
        let period = Quad { left: 10.0, right: 12.0, bottom: 5.0, top: 7.0 };
        assert!(snapping.snap((-0.5, 0.5), period, 2, 2).is_some());
    }

    #[test]
    fn only_a_plain_projection_has_pixels() {
        let mut m = [0f32; 16];
        (m[0], m[5], m[10], m[15]) = (0.001, 0.001, 1.0, 1.0);
        assert!(Transform::new(&m, &viewport(100, 100)).is_some());
        m[1] = 0.0005;
        assert_eq!(Transform::new(&m, &viewport(100, 100)), None);
        // Non-finite projection entries (e.g. 2.0 / 0.0) must be rejected.
        m[1] = 0.0;
        for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            m[0] = bad;
            assert_eq!(Transform::new(&m, &viewport(100, 100)), None);
        }
    }

    /// A text texture's matrix at 3840x2160 and a scale of `s`, for an
    /// element at `place` in GUI units, y from the bottom.
    fn placed(s: f32, place: (f32, f32)) -> [f32; 16] {
        let (w, h) = (3840.0 / s, 2160.0 / s);
        let mut m = [0f32; 16];
        (m[0], m[5], m[10], m[12], m[13], m[15]) = (2.0 / w, 2.0 / h, 1.0, 2.0 * place.0 / w - 1.0, 2.0 * place.1 / h - 1.0, 1.0);
        m
    }

    #[test]
    fn a_text_texture_made_a_texel_to_a_pixel_is_shown_on_pixel_edges_at_its_size() {
        // The treasury tooltip at 1.5 and a button's text at 1.6, both at
        // places between pixels; the mesh starts at the half pixel.
        let v = viewport(3840, 2160);
        let corner = (-0.5, 0.5);
        for (s, size, texels, place) in [(1.5f32, [358, 292], [537, 438], (1001.0, 517.0)), (1.6, [149, 31], [239, 50], (931.0, 420.0))] {
            let mut m = placed(s, place);
            let t = Transform::new(&m, &v).unwrap();
            let shown = show(t, corner, (size[0] as f32, size[1] as f32), size, texels).unwrap();
            shown.write(&mut m, &v);
            let back = Transform::new(&m, &v).unwrap();
            for (a, b) in [(back.ax, shown.ax), (back.bx, shown.bx), (back.ay, shown.ay), (back.by, shown.by)] {
                assert!((a - b).abs() < 1e-2, "{back:?} is not {shown:?}");
            }
            let (left, bottom) = (back.ax * corner.0 + back.bx + 0.5, back.ay * corner.1 + back.by + 0.5);
            let (right, top) = (left + back.ax * size[0] as f32, bottom + back.ay * size[1] as f32);
            for e in [left, right, bottom, top] {
                assert!((e - e.round()).abs() < 1e-2, "{e} is no pixel edge");
            }
            assert!((right - left - texels[0] as f32).abs() < 1e-2 && (bottom - top - texels[1] as f32).abs() < 1e-2);
            // Moved by half a pixel at most.
            assert!((left - 0.5 - (t.ax * corner.0 + t.bx)).abs() <= 0.5);
            assert!((bottom - 0.5 - (t.ay * corner.1 + t.by)).abs() <= 0.5);
        }
    }

    #[test]
    fn a_text_texture_stretched_by_the_interface_scale_is_left_alone() {
        // A bitmap font's text, drawn a texel to a GUI unit.
        let t = Transform::new(&placed(1.5, (1001.0, 517.0)), &viewport(3840, 2160)).unwrap();
        assert_eq!(show(t, (-0.5, 0.5), (358.0, 292.0), [358, 292], [358, 292]), None);
    }

    #[test]
    fn small_text_textures_below_scale_one_are_left_alone() {
        // Below scale 1.0, text textures keep size == texels; small widgets
        // must not pass the +1 px rounding tolerance and get rescaled to 1.0.
        for (s, size) in [(0.9f32, [1i32, 1i32]), (0.9, [2, 2]), (0.9, [8, 10]), (0.95, [16, 18]), (0.99, [40, 20])] {
            let t = Transform::new(&placed(s, (200.0, 100.0)), &viewport(3840, 2160)).unwrap();
            let texels = [size[0] as u32, size[1] as u32];
            assert_eq!(show(t, (-0.5, 0.5), (size[0] as f32, size[1] as f32), size, texels), None, "scale {s} size {size:?}");
        }
        // A bitmap font's tiny 1:1 texture stretched at scale 1.2 is also left alone.
        let t12 = Transform::new(&placed(1.2, (200.0, 100.0)), &viewport(3840, 2160)).unwrap();
        assert_eq!(show(t12, (-0.5, 0.5), (2.0, 2.0), [2, 2], [2, 2]), None);
        // At scale 1.0, the same 1:1 texture still snaps to pixel edges.
        let t = Transform::new(&placed(1.0, (200.0, 100.0)), &viewport(3840, 2160)).unwrap();
        assert!(show(t, (-0.5, 0.5), (2.0, 2.0), [2, 2], [2, 2]).is_some());
        assert!(show(t, (-0.5, 0.5), (16.0, 18.0), [16, 18], [16, 18]).is_some());
    }

    #[test]
    fn a_cut_or_turned_mesh_is_left_alone() {
        let t = Transform::new(&placed(1.5, (1001.0, 517.0)), &viewport(3840, 2160)).unwrap();
        assert!(show(t, (-0.5, 0.5), (358.0, 292.0), [358, 292], [537, 438]).is_some());
        assert_eq!(show(t, (-0.5, 0.5), (356.0, 292.0), [358, 292], [537, 438]), None);
        assert_eq!(show(t, (-0.5, 0.5), (350.1, 300.3), [358, 292], [537, 438]), None);
    }

    #[test]
    fn texture_size_cache_hits_detects_pointer_swap_invalidates_and_bounds_size() {
        let mut cache = TextureSizeCache::default();
        cache.insert(0x1000, 0xaaaa, [239, 50]);
        assert_eq!(cache.get(0x1000, 0xaaaa), Some([239, 50]));
        // Raw texture pointer swapped in place under the same wrapper must miss.
        assert_eq!(cache.get(0x1000, 0xbbbb), None);
        cache.insert(0x1000, 0xbbbb, [300, 60]);
        assert_eq!(cache.get(0x1000, 0xbbbb), Some([300, 60]));
        // Destruction invalidates the wrapper entry.
        cache.remove(0x1000);
        assert_eq!(cache.get(0x1000, 0xbbbb), None);
        // Bounding prevents unbounded growth across long sessions.
        for i in 0..MAX_CACHED_TEXTURES {
            cache.insert(0x2000 + i * 8, 0x10000 + i, [10, 10]);
        }
        assert_eq!(cache.entries.len(), MAX_CACHED_TEXTURES);
        cache.insert(0xdead_beef, 0x9999, [42, 24]);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.get(0xdead_beef, 0x9999), Some([42, 24]));
        cache.clear();
        assert!(cache.entries.is_empty());
    }
}
