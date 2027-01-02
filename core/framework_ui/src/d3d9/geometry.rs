//! The producer lays out text and clips geometry against the same viewport
//! the game used for this frame. No UI or device objects cross into replay.
use crate::text::{UiFont, PAGE};
use crate::widgets::{Color, Command, Rect};
use std::ops::Range;
use std::sync::Arc;
use windows::Win32::Foundation::RECT;

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Vertex {
    x: f32,
    y: f32,
    z: f32,
    rhw: f32,
    color: u32,
    u: f32,
    v: f32,
}

pub(super) struct Batch {
    pub(super) vertices: Range<usize>,
    pub(super) textured: bool,
    pub(super) clip: Option<RECT>,
}

pub(crate) struct Overlay {
    pub(super) vertices: Vec<Vertex>,
    pub(super) batches: Vec<Batch>,
    pub(super) coverage: Arc<[u8]>,
}

/// A rectangle in GUI units, in pixels.
fn pixels(r: Rect, scale: f32) -> Rect {
    let (x0, y0) = ((r.x * scale).round(), (r.y * scale).round());
    Rect { x: x0, y: y0, w: ((r.x + r.w) * scale).round() - x0, h: ((r.y + r.h) * scale).round() - y0 }
}

/// Clamps a GUI clip rectangle to the active Direct3D viewport bounds. Returns
/// `None` when the clamped scissor rectangle is empty or inverted, so callers
/// skip drawing instead of passing an invalid `RECT` to `SetScissorRect`.
fn clamp_scissor_rect(rect: Rect, scale: f32, bounds: RECT) -> Option<RECT> {
    let p = pixels(rect, scale);
    let left = (p.x.round() as i32).clamp(bounds.left, bounds.right);
    let top = (p.y.round() as i32).clamp(bounds.top, bounds.bottom);
    let right = ((p.x + p.w).round() as i32).clamp(bounds.left, bounds.right);
    let bottom = ((p.y + p.h).round() as i32).clamp(bounds.top, bounds.bottom);
    (left < right && top < bottom).then_some(RECT { left, top, right, bottom })
}

fn quad(out: &mut Vec<Vertex>, r: Rect, color: Color, uv: Option<Rect>) {
    // Direct3D 9 puts pixel centres on whole coordinates.
    let (x0, y0, x1, y1) = (r.x - 0.5, r.y - 0.5, r.x + r.w - 0.5, r.y + r.h - 0.5);
    let (u0, v0, u1, v1) = uv.map_or((0.0, 0.0, 0.0, 0.0), |t| (t.x / PAGE as f32, t.y / PAGE as f32, (t.x + t.w) / PAGE as f32, (t.y + t.h) / PAGE as f32));
    let v = |x, y, u, v| Vertex { x, y, z: 0.0, rhw: 1.0, color, u, v };
    out.extend([v(x0, y0, u0, v0), v(x1, y0, u1, v0), v(x0, y1, u0, v1), v(x1, y0, u1, v0), v(x1, y1, u1, v1), v(x0, y1, u0, v1)]);
}

const CORNER_STEPS: usize = 6;

fn rounded_ring(r: Rect, radius: f32) -> [(f32, f32); (CORNER_STEPS + 1) * 4] {
    use std::f32::consts::{FRAC_PI_2, PI};
    let (x0, y0, x1, y1) = (r.x - 0.5, r.y - 0.5, r.x + r.w - 0.5, r.y + r.h - 0.5);
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let corners = [(x0 + rad, y0 + rad, PI), (x1 - rad, y0 + rad, PI + FRAC_PI_2), (x1 - rad, y1 - rad, 0.0), (x0 + rad, y1 - rad, FRAC_PI_2)];
    let mut ring = [(0.0, 0.0); (CORNER_STEPS + 1) * 4];
    let mut k = 0;
    for (cx, cy, start) in corners {
        for s in 0..=CORNER_STEPS {
            let a = start + FRAC_PI_2 * (s as f32 / CORNER_STEPS as f32);
            ring[k] = (cx + a.cos() * rad, cy + a.sin() * rad);
            k += 1;
        }
    }
    ring
}

fn round_quad(out: &mut Vec<Vertex>, r: Rect, color: Color, radius: f32) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    if radius <= 0.5 {
        quad(out, r, color, None);
        return;
    }
    let ring = rounded_ring(r, radius);
    let center = Vertex { x: r.x + r.w / 2.0 - 0.5, y: r.y + r.h / 2.0 - 0.5, z: 0.0, rhw: 1.0, color, u: 0.0, v: 0.0 };
    let v = |(x, y): (f32, f32)| Vertex { x, y, z: 0.0, rhw: 1.0, color, u: 0.0, v: 0.0 };
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        out.extend([center, v(a), v(b)]);
    }
}

fn round_stroke(out: &mut Vec<Vertex>, r: Rect, color: Color, radius: f32, thickness: f32) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let t = thickness.max(1.0).min(r.w / 2.0).min(r.h / 2.0);
    if radius <= 0.5 {
        quad(out, Rect { x: r.x, y: r.y, w: r.w, h: t }, color, None);
        quad(out, Rect { x: r.x, y: r.y + r.h - t, w: r.w, h: t }, color, None);
        if r.h > 2.0 * t {
            quad(out, Rect { x: r.x, y: r.y + t, w: t, h: r.h - 2.0 * t }, color, None);
            quad(out, Rect { x: r.x + r.w - t, y: r.y + t, w: t, h: r.h - 2.0 * t }, color, None);
        }
        return;
    }
    let inner = Rect { x: r.x + t, y: r.y + t, w: (r.w - 2.0 * t).max(0.0), h: (r.h - 2.0 * t).max(0.0) };
    let outer_ring = rounded_ring(r, radius);
    let inner_ring = rounded_ring(inner, (radius - t).max(0.0));
    let v = |(x, y): (f32, f32)| Vertex { x, y, z: 0.0, rhw: 1.0, color, u: 0.0, v: 0.0 };
    for i in 0..outer_ring.len() {
        let j = (i + 1) % outer_ring.len();
        let (o0, o1, i0, i1) = (v(outer_ring[i]), v(outer_ring[j]), v(inner_ring[i]), v(inner_ring[j]));
        out.extend([o0, o1, i0, o1, i1, i0]);
    }
}

impl Overlay {
    pub(super) fn bytes(&self) -> usize {
        self.vertices.capacity() * size_of::<Vertex>() + self.batches.capacity() * size_of::<Batch>() + self.coverage.len()
    }

    pub(super) fn prepare(font: &UiFont, commands: &[Command], scale: f32, bounds: RECT) -> Self {
        let mut next_text = font.layout_commands(commands).into_iter();
        let mut vertices = Vec::new();
        let mut batches = Vec::<Batch>::new();
        let mut clip = None;
        let mut clipped_out = false;
        for c in commands {
            let start = vertices.len();
            match c {
                Command::Clip(rect) => {
                    clip = rect.and_then(|r| clamp_scissor_rect(r, scale, bounds));
                    clipped_out = rect.is_some() && clip.is_none();
                    continue;
                }
                Command::Text { color, outline, .. } => {
                    let quads = next_text.next().expect("one layout per text");
                    if clipped_out {
                        continue;
                    }
                    if *outline {
                        let outline_step = scale.max(1.0).round();
                        const OFFSETS: [(f32, f32); 8] = [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)];
                        for q in &quads {
                            for (dx, dy) in OFFSETS {
                                let shifted = Rect { x: q.screen.x + dx * outline_step, y: q.screen.y + dy * outline_step, ..q.screen };
                                quad(&mut vertices, shifted, 0xd805080d, Some(q.page));
                            }
                        }
                    }
                    for q in quads {
                        quad(&mut vertices, q.screen, *color, Some(q.page));
                    }
                }
                _ if clipped_out => continue,
                Command::Fill { rect, color } => quad(&mut vertices, pixels(*rect, scale), *color, None),
                Command::RoundFill { rect, color, radius } => round_quad(&mut vertices, pixels(*rect, scale), *color, *radius * scale),
                Command::RoundStroke { rect, color, radius, thickness } => {
                    round_stroke(&mut vertices, pixels(*rect, scale), *color, *radius * scale, (*thickness * scale).max(1.0));
                }
            }
            if start == vertices.len() {
                continue;
            }
            let textured = matches!(c, Command::Text { .. });
            if let Some(batch) = batches.last_mut().filter(|b| b.textured == textured && b.clip == clip) {
                batch.vertices.end = vertices.len();
            } else {
                batches.push(Batch { vertices: start..vertices.len(), textured, clip });
            }
        }
        Self { vertices, batches, coverage: font.coverage() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_base::settings::{Face, LAST_RESORT};

    #[test]
    fn batches_keep_painter_order_scissors_and_their_own_glyphs() {
        let Ok(font) = UiFont::new(&Face::regular(LAST_RESORT)) else { return };
        let bounds = RECT { left: 5, top: 10, right: 100, bottom: 100 };
        let rect = Rect { x: 0.0, y: 0.0, w: 40.0, h: 40.0 };
        let fill = Command::Fill { rect, color: 0xff001122 };
        let overlay = Overlay::prepare(
            &font,
            &[
                fill.clone(),
                fill.clone(),
                Command::Clip(Some(Rect { x: 200.0, ..rect })),
                Command::text(200.0, 12.0, "hidden".into(), 16.0, 0),
                fill.clone(),
                Command::Clip(Some(rect)),
                Command::text(10.0, 12.0, "A".into(), 16.0, 0xff123456),
                fill.clone(),
                Command::Clip(None),
                fill,
            ],
            1.0,
            bounds,
        );
        assert_eq!(overlay.batches.len(), 4);
        let clip = Some(RECT { left: 5, top: 10, right: 40, bottom: 40 });
        assert_eq!(overlay.batches[0].vertices, 0..12);
        assert!(!overlay.batches[0].textured);
        assert_eq!(overlay.batches[0].clip, None);
        assert_eq!(overlay.batches[1].vertices, 12..18);
        assert!(overlay.batches[1].textured);
        assert_eq!(overlay.batches[1].clip, clip);
        assert_eq!(overlay.vertices[12].color, 0xff123456);
        assert!(overlay.vertices[12].x < 40.0);
        assert!(!overlay.batches[2].textured);
        assert_eq!(overlay.batches[2].clip, clip);
        assert_eq!(overlay.batches[3].clip, None);
        assert_eq!(overlay.batches[3].vertices, 24..30);

        let unchanged = font.coverage();
        assert!(Arc::ptr_eq(&overlay.coverage, &unchanged));
        let original = unchanged.to_vec();
        let _ = font.layout_commands(&[Command::text(10.0, 12.0, "X".into(), 16.0, 0)]);
        assert!(!Arc::ptr_eq(&overlay.coverage, &font.coverage()));
        drop(font);
        assert_eq!(&*overlay.coverage, original);
    }

    #[test]
    fn clamp_scissor_rect_bounds_and_rejects_empty_or_offscreen_clips() {
        let bounds = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
        // Partially off-screen right/bottom (e.g., 720p at 2x GUI scale) clamps safely.
        assert_eq!(
            clamp_scissor_rect(Rect { x: -10.0, y: 100.0, w: 800.0, h: 500.0 }, 2.0, bounds),
            Some(RECT { left: 0, top: 200, right: 1280, bottom: 720 })
        );
        // Entirely below viewport returns None instead of an inverted/empty RECT.
        assert_eq!(clamp_scissor_rect(Rect { x: 20.0, y: 800.0, w: 400.0, h: 200.0 }, 1.0, bounds), None);
        // Zero or negative dimensions return None.
        assert_eq!(clamp_scissor_rect(Rect { x: 10.0, y: 10.0, w: 0.0, h: 50.0 }, 1.0, bounds), None);
        assert_eq!(clamp_scissor_rect(Rect { x: 10.0, y: 10.0, w: -5.0, h: 50.0 }, 1.0, bounds), None);
    }
}
