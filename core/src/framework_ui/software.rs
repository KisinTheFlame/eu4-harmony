//! Software rasterizer for [`super::widgets::Command`]s, producing a 32-bit
//! premultiplied BGRA bitmap for pre-game native layered windows (such as the
//! `version.dll` restart notice shown before `eu4.exe` creates its D3D9 device).
//!
//! Draws the exact same `Window` layout, Scheme A palette, rounded geometry,
//! and DirectWrite [`UiFont`] glyphs as the in-game D3D9 backend so pre-game
//! prompts cannot drift from the in-game framework UI style.
use super::text::{Quad, UiFont, PAGE};
use super::widgets::{Color, Command, Rect, Widget, Window};
use super::NOTICE_WIDTH;
use crate::base::settings::Settings;

/// A top-down 32-bit premultiplied BGRA bitmap ready for Win32
/// `CreateDIBSection` + `UpdateLayeredWindow`.
#[derive(Clone, Debug)]
pub(crate) struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
}

/// Converts a GUI-unit rectangle to pixel coordinates using the same rounding
/// as [`super::d3d9`].
fn pixels(r: Rect, scale: f32) -> Rect {
    let (x0, y0) = ((r.x * scale).round(), (r.y * scale).round());
    Rect { x: x0, y: y0, w: ((r.x + r.w) * scale).round() - x0, h: ((r.y + r.h) * scale).round() - y0 }
}

/// Signed distance from point `(px, py)` to the boundary of rounded rectangle
/// `r` with corner radius `radius` (negative inside, positive outside).
fn rounded_box_sdf(px: f32, py: f32, r: Rect, radius: f32) -> f32 {
    let hx = r.w * 0.5;
    let hy = r.h * 0.5;
    let rad = radius.min(hx).min(hy).max(0.0);
    let cx = r.x + hx;
    let cy = r.y + hy;
    let qx = (px - cx).abs() - (hx - rad);
    let qy = (py - cy).abs() - (hy - rad);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

#[derive(Clone, Copy)]
struct ClipRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl ClipRect {
    fn full(width: u32, height: u32) -> Self {
        Self { left: 0, top: 0, right: width as i32, bottom: height as i32 }
    }

    fn intersect(self, r: Rect, scale: f32) -> Option<Self> {
        let p = pixels(r, scale);
        let left = (p.x.round() as i32).clamp(self.left, self.right);
        let top = (p.y.round() as i32).clamp(self.top, self.bottom);
        let right = ((p.x + p.w).round() as i32).clamp(self.left, self.right);
        let bottom = ((p.y + p.h).round() as i32).clamp(self.top, self.bottom);
        (left < right && top < bottom).then_some(Self { left, top, right, bottom })
    }
}

struct Canvas {
    width: usize,
    height: usize,
    /// Premultiplied `[r, g, b, a]` in `0.0..=1.0`, row-major top-down.
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        let (w, h) = (width as usize, height as usize);
        Self { width: w, height: h, pixels: vec![[0.0; 4]; w * h] }
    }

    #[inline]
    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        if coverage <= 0.0 || x < 0 || y < 0 || (x as usize) >= self.width || (y as usize) >= self.height {
            return;
        }
        let a = (((color >> 24) & 0xff) as f32 / 255.0) * coverage.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let r = ((color >> 16) & 0xff) as f32 / 255.0;
        let g = ((color >> 8) & 0xff) as f32 / 255.0;
        let b = (color & 0xff) as f32 / 255.0;
        let inv = 1.0 - a;
        let dst = &mut self.pixels[y as usize * self.width + x as usize];
        dst[0] = r * a + dst[0] * inv;
        dst[1] = g * a + dst[1] * inv;
        dst[2] = b * a + dst[2] * inv;
        dst[3] = a + dst[3] * inv;
    }

    fn fill_rect(&mut self, r: Rect, color: Color, clip: ClipRect) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let x0 = (r.x.round() as i32).max(clip.left);
        let y0 = (r.y.round() as i32).max(clip.top);
        let x1 = ((r.x + r.w).round() as i32).min(clip.right);
        let y1 = ((r.y + r.h).round() as i32).min(clip.bottom);
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend(x, y, color, 1.0);
            }
        }
    }

    fn round_fill(&mut self, r: Rect, color: Color, radius: f32, clip: ClipRect) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        if radius <= 0.5 {
            self.fill_rect(r, color, clip);
            return;
        }
        let x0 = (r.x.floor() as i32 - 1).max(clip.left);
        let y0 = (r.y.floor() as i32 - 1).max(clip.top);
        let x1 = ((r.x + r.w).ceil() as i32 + 1).min(clip.right);
        let y1 = ((r.y + r.h).ceil() as i32 + 1).min(clip.bottom);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let cov = (0.5 - rounded_box_sdf(px, py, r, radius)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(x, y, color, cov);
                }
            }
        }
    }

    fn round_stroke(&mut self, r: Rect, color: Color, radius: f32, thickness: f32, clip: ClipRect) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let t = thickness.max(1.0).min(r.w * 0.5).min(r.h * 0.5);
        let inner = Rect { x: r.x + t, y: r.y + t, w: (r.w - 2.0 * t).max(0.0), h: (r.h - 2.0 * t).max(0.0) };
        let inner_radius = (radius - t).max(0.0);
        let x0 = (r.x.floor() as i32 - 1).max(clip.left);
        let y0 = (r.y.floor() as i32 - 1).max(clip.top);
        let x1 = ((r.x + r.w).ceil() as i32 + 1).min(clip.right);
        let y1 = ((r.y + r.h).ceil() as i32 + 1).min(clip.bottom);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let outer_cov = (0.5 - rounded_box_sdf(px, py, r, radius)).clamp(0.0, 1.0);
                if outer_cov <= 0.0 {
                    continue;
                }
                let inner_cov = if inner.w > 0.0 && inner.h > 0.0 { (0.5 - rounded_box_sdf(px, py, inner, inner_radius)).clamp(0.0, 1.0) } else { 0.0 };
                let cov = (outer_cov - inner_cov).max(0.0);
                if cov > 0.0 {
                    self.blend(x, y, color, cov);
                }
            }
        }
    }

    fn blit_glyph(&mut self, quad: Quad, dx: f32, dy: f32, color: Color, page: &[u8], clip: ClipRect) {
        let sx = (quad.screen.x + dx).round() as i32;
        let sy = (quad.screen.y + dy).round() as i32;
        let pw = quad.page.w.round() as i32;
        let ph = quad.page.h.round() as i32;
        let px0 = quad.page.x.round() as i32;
        let py0 = quad.page.y.round() as i32;
        if pw <= 0 || ph <= 0 {
            return;
        }
        let start_y = (clip.top - sy).max(0);
        let end_y = (clip.bottom - sy).min(ph);
        let start_x = (clip.left - sx).max(0);
        let end_x = (clip.right - sx).min(pw);
        for row in start_y..end_y {
            let page_y = py0 + row;
            if page_y < 0 || page_y >= PAGE as i32 {
                continue;
            }
            let row_offset = page_y as usize * PAGE as usize;
            for col in start_x..end_x {
                let page_x = px0 + col;
                if page_x < 0 || page_x >= PAGE as i32 {
                    continue;
                }
                let alpha = page[row_offset + page_x as usize];
                if alpha != 0 {
                    self.blend(sx + col, sy + row, color, alpha as f32 / 255.0);
                }
            }
        }
    }

    fn into_bitmap(self) -> Bitmap {
        let mut bgra_premul = Vec::with_capacity(self.pixels.len() * 4);
        for [r, g, b, a] in self.pixels {
            let a_clamped = a.clamp(0.0, 1.0);
            let a_u8 = (a_clamped * 255.0).round() as u8;
            // Clamp premultiplied channels to `a_u8` so `UpdateLayeredWindow` never sees channel > alpha.
            let b_u8 = ((b.clamp(0.0, a_clamped) * 255.0).round() as u8).min(a_u8);
            let g_u8 = ((g.clamp(0.0, a_clamped) * 255.0).round() as u8).min(a_u8);
            let r_u8 = ((r.clamp(0.0, a_clamped) * 255.0).round() as u8).min(a_u8);
            bgra_premul.extend_from_slice(&[b_u8, g_u8, r_u8, a_u8]);
        }
        Bitmap { width: self.width as u32, height: self.height as u32, bgra_premul }
    }
}

/// Rasterizes `commands` (in GUI units, at `scale` pixels per GUI unit) into a
/// `width × height` premultiplied BGRA bitmap using `font`.
pub(crate) fn rasterize(commands: &[Command], font: &UiFont, width: u32, height: u32, scale: f32) -> Bitmap {
    let texts: Vec<(Option<&crate::base::settings::Face>, &str, f32, f32, f32)> = commands
        .iter()
        .filter_map(|c| match c {
            Command::Text { x, y, text, size, face, .. } => Some((face.as_ref(), text.as_str(), *size, *x, *y)),
            Command::Fill { .. } | Command::RoundFill { .. } | Command::RoundStroke { .. } | Command::Clip(_) => None,
        })
        .collect();
    let laid_out = font.layout_frame(&texts);
    let mut canvas = Canvas::new(width, height);
    let full = ClipRect::full(width, height);
    let mut clip = Some(full);
    let outline_step = scale.max(1.0).round();

    font.with_page(|page| {
        let mut next_text = laid_out.iter();
        for cmd in commands {
            match cmd {
                Command::Clip(rect) => {
                    clip = match rect {
                        Some(r) => full.intersect(*r, scale),
                        None => Some(full),
                    };
                }
                Command::Fill { rect, color } => {
                    if let Some(c) = clip {
                        canvas.fill_rect(pixels(*rect, scale), *color, c);
                    }
                }
                Command::RoundFill { rect, color, radius } => {
                    if let Some(c) = clip {
                        canvas.round_fill(pixels(*rect, scale), *color, *radius * scale, c);
                    }
                }
                Command::RoundStroke { rect, color, radius, thickness } => {
                    if let Some(c) = clip {
                        canvas.round_stroke(pixels(*rect, scale), *color, *radius * scale, (*thickness * scale).max(1.0), c);
                    }
                }
                Command::Text { color, outline, .. } => {
                    let quads = next_text.next().expect("one layout per text");
                    let Some(c) = clip else { continue };
                    if *outline {
                        const OFFSETS: [(f32, f32); 8] = [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)];
                        for q in quads {
                            for (dx, dy) in OFFSETS {
                                canvas.blit_glyph(*q, dx * outline_step, dy * outline_step, 0xd805080d, page, c);
                            }
                        }
                    }
                    for q in quads {
                        canvas.blit_glyph(*q, 0.0, 0.0, *color, page, c);
                    }
                }
            }
        }
    });

    canvas.into_bitmap()
}

/// Renders a non-closable Harmony framework UI notice window (`title` +
/// wrapped `message`) at `scale` into a premultiplied BGRA bitmap.
pub(crate) fn render_notice(title: &str, message: &str, settings: &Settings, scale: f32) -> crate::base::Result<Bitmap> {
    let scale = scale.clamp(1.0, 3.0);
    let font = UiFont::for_settings(settings)?;
    font.set_scale(scale);
    let window = Window::new(title, vec![Widget::Label(message.to_string())], NOTICE_WIDTH).without_close();
    let bounds = pixels(window.bounds(&font), scale);
    let width = (bounds.w.max(1.0).round()) as u32;
    let height = (bounds.h.max(1.0).round()) as u32;
    let commands = window.draw(&font);
    Ok(rasterize(&commands, &font, width, height, scale))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework_ui::widgets::{BACKGROUND, BORDER};
    use eu4_harmony_loc::Language;

    fn pixel_at(bitmap: &Bitmap, x: u32, y: u32) -> [u8; 4] {
        let idx = (y as usize * bitmap.width as usize + x as usize) * 4;
        [bitmap.bgra_premul[idx], bitmap.bgra_premul[idx + 1], bitmap.bgra_premul[idx + 2], bitmap.bgra_premul[idx + 3]]
    }

    /// Every pixel in the rendered notice bitmap is valid premultiplied BGRA,
    /// has transparent rounded corners, carries the deep navy interior, the
    /// warm gold title accent mark, and the warm gold outer border.
    #[test]
    fn render_notice_matches_framework_ui_palette_and_rounded_frame() {
        let settings = Settings { language: Some(Language::English), ..Settings::default() };
        let bmp = render_notice("Harmony", "Harmony has been updated. Restarting the game…", &settings, 1.0).unwrap();
        assert_eq!(bmp.width, NOTICE_WIDTH as u32);
        assert!(bmp.height >= 90 && bmp.height <= 180, "unexpected notice height {}", bmp.height);

        // Premultiplied alpha invariant for UpdateLayeredWindow.
        for px in bmp.bgra_premul.chunks_exact(4) {
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3], "invalid premultiplied pixel {px:?}");
        }

        // Rounded outer corners are transparent.
        for (x, y) in [(0, 0), (bmp.width - 1, 0), (0, bmp.height - 1), (bmp.width - 1, bmp.height - 1)] {
            assert_eq!(pixel_at(&bmp, x, y)[3], 0, "corner ({x},{y}) should be transparent");
        }

        // Interior background away from text/dividers matches `BACKGROUND` (`0xf50e1826`).
        let interior = pixel_at(&bmp, bmp.width - 20, bmp.height - 10);
        let expected_a = ((BACKGROUND >> 24) & 0xff) as u8;
        assert_eq!(interior[3], expected_a, "interior alpha should match BACKGROUND");
        assert!(interior[0] > interior[2], "deep navy interior should be bluer than red: {interior:?}");

        // Vertical gold title mark at x=19, y=21 matches `BORDER` (`0xffb89548`).
        let mark = pixel_at(&bmp, 19, 21);
        assert_eq!(mark[3], 255);
        assert_eq!(mark[2], ((BORDER >> 16) & 0xff) as u8, "gold mark red channel");
        assert_eq!(mark[1], ((BORDER >> 8) & 0xff) as u8, "gold mark green channel");
        assert_eq!(mark[0], (BORDER & 0xff) as u8, "gold mark blue channel");

        // Top straight edge at midpoint carries the warm gold outer border (red > blue).
        let border = pixel_at(&bmp, bmp.width / 2, 0);
        assert!(border[2] > border[0], "top border should be warm gold: {border:?}");
    }

    /// Multi-line / CJK notices wrap cleanly and grow the rendered bitmap height.
    #[test]
    fn render_notice_wraps_and_scales_with_dpi() {
        let zh = Settings { language: Some(Language::SimpChinese), ..Settings::default() };
        let short = render_notice("Harmony", "Harmony 已更新，正在重启游戏……", &zh, 1.0).unwrap();
        let long = render_notice("Harmony", "Harmony 已更新，正在重启游戏……这是一段用于验证自动换行和动态窗口高度的较长测试文案，确保不会出现裁切。", &zh, 1.0)
            .unwrap();
        assert!(long.height > short.height, "wrapped notice should be taller ({} <= {})", long.height, short.height);

        let scaled = render_notice("Harmony", "Harmony 已更新，正在重启游戏……", &zh, 1.5).unwrap();
        assert_eq!(scaled.width, (NOTICE_WIDTH * 1.5).round() as u32);
        assert!(scaled.height > short.height);
    }
}
