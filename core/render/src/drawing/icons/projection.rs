//! The two transforms in 0x132e210 use different heights. Only the screen
//! projection uses the icon's y. Depth is evaluated at a fixed 19 map units.
use super::super::IDLER_CAMERA;
use super::province::{Frustum, Province};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{camera::CameraViews, gui::globals::SCALE as GRAPHICS},
    points::Point,
};

const MATRIX: usize = 0x80;
const DEPTH_HEIGHT: usize = 0x1dc2600;
const ONES: usize = 0x1dc25c0;
const HALF: usize = 0x1d99d94;
const MINUS_HALF: usize = 0x1dc19fc;
const SCREEN_SIZE: usize = 0x490;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(DEPTH_HEIGHT, "00 00 98 41 00 00 98 41 00 00 98 41 00 00 98 41", "height 19 in the marker depth transform"),
        Point::keep(ONES, "00 00 80 3f 00 00 80 3f 00 00 80 3f 00 00 80 3f", "unit translation weight in marker projection"),
        Point::keep(HALF, "00 00 00 3f", "marker half scale"),
        Point::keep(MINUS_HALF, "00 00 00 bf", "inverted marker half scale"),
        Point::keep(0x132e210, "48 83 ec 28 0f 10 81 90 00 00 00", "a map icon's projection").uses(&[MATRIX + 0x10]),
        Point::keep(0x132e240, "0f 10 81 80 00 00 00", "first camera row in map icon projection").uses(&[MATRIX]),
        Point::keep(0x132e24e, "0f 10 81 a0 00 00 00", "third camera row in map icon projection").uses(&[MATRIX + 0x20]),
        Point::keep(0x132e25f, "0f 10 81 b0 00 00 00 0f 59 05 53 43 a9 00", "map icon projection translation").uses(&[MATRIX + 0x30, ONES]),
        Point::keep(0x132e27d, "f3 0f 5e c8 0f c6 e4 55 f3 0f 5e e0 f3 41 0f 11 08 f3 41 0f 11 60 04", "map icon perspective divisions"),
        Point::keep(0x132e29b, "0f 28 25 5e 43 a9 00", "map icon depth reference height").uses(&[DEPTH_HEIGHT]),
        Point::keep(0x132e2ec, "f3 0f 5e c4 48 83 c4 28", "map icon depth division"),
        Point::keep(0x132e3ee, "f3 0f 59 1d 06 36 a9 00", "a map icon's place, y").uses(&[MINUS_HALF]),
        Point::keep(0x132e40e, "f3 44 0f 10 0d 7d b9 a6 00", "a map icon's place, the half").uses(&[HALF]),
        Point::keep(0x132e3d5, "48 8b 05 dc b0 01 01", "a map icon's place, the graphics").uses(&[GRAPHICS]),
        Point::keep(0x132e3fe, "48 8b a8 90 04 00 00", "a map icon's place, the screen's size").uses(&[SCREEN_SIZE]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Size {
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Position {
    pub x: i32,
    pub y: i32,
}

impl Position {
    pub const PARKED: Self = Self { x: -100_000, y: -100_000 };

    pub fn from_raw(raw: u64) -> Self {
        Self { x: raw as i32, y: (raw >> 32) as i32 }
    }

    pub fn packed(self) -> usize {
        self.x as u32 as usize | (self.y as u32 as usize) << 32
    }

    // The native screen tests are signed and include the two endpoints.
    pub fn intersects(self, size: Size, viewport: Size) -> bool {
        self.x <= viewport.width && self.y <= viewport.height && self.x.wrapping_add(size.width) >= 0 && self.y.wrapping_add(size.height) >= 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    x: f32,
    y: f32,
}

impl Screen {
    fn place(self, size: Size) -> Position {
        Position { x: (self.x - size.width as f32 * 0.5) as i32, y: (self.y - size.height as f32 * 0.5) as i32 }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Anchor {
    pub point: [f32; 3],
    pub near: f32,
    pub far: f32,
    pub province: Option<Province>,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
struct View([[f32; 4]; 4], Frustum);

impl View {
    fn read(m: &Memory, view: usize) -> Result<Self> {
        let mut bytes = [0; 64];
        m.read_into(view + MATRIX, &mut bytes)?;
        Ok(Self(
            std::array::from_fn(|r| {
                std::array::from_fn(|c| {
                    let i = (4 * r + c) * 4;
                    f32::from_le_bytes(bytes[i..i + 4].try_into().unwrap())
                })
            }),
            Frustum::read(m, view)?,
        ))
    }

    fn project(&self, anchor: Anchor, viewport: Size) -> Option<Screen> {
        let [x, y, z] = anchor.point;
        let lane = |col: usize, height: f32| height * self.0[1][col] + x * self.0[0][col] + z * self.0[2][col] + self.0[3][col];
        let w = lane(3, y);
        // Keep the L1 behind-camera guard. A reflected point must never
        // put an existing window over an unrelated part of the screen.
        if !w.is_finite() || w <= 1e-3 {
            return None;
        }
        let depth = lane(2, 19.0) / lane(3, 19.0);
        if !depth.is_finite() || depth < anchor.near || depth > anchor.far {
            return None;
        }
        let x = (lane(0, y) / w * 0.5 + 0.5) * viewport.width as f32;
        let y = (lane(1, y) / w * -0.5 + 0.5) * viewport.height as f32;
        (x.is_finite() && y.is_finite() && x.abs() <= 1_000_000.0 && y.abs() <= 1_000_000.0).then_some(Screen { x, y })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Camera {
    pub viewport: Size,
    views: [Option<View>; 3],
}

impl Camera {
    #[cfg(test)]
    pub fn test(offset: f32, depth: f32) -> Self {
        let view = View([[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [offset, 0., depth, 1.]], Frustum::default());
        Self { viewport: Size { width: 1920, height: 1080 }, views: [Some(view), None, None] }
    }

    pub fn read(m: &Memory, idler: usize) -> Result<Self> {
        let camera = m.ptr(idler + IDLER_CAMERA)?;
        let views = CameraViews::read(m, camera)?;
        Self::from_views(m, views)
    }

    pub fn from_views(m: &Memory, views: CameraViews) -> Result<Self> {
        let size = m.u64(m.ptr(m.at(GRAPHICS))? + SCREEN_SIZE)?;
        let viewport = Size { width: size as i32, height: (size >> 32) as i32 };
        if viewport.width <= 0 || viewport.height <= 0 {
            return Err("missing map icon viewport".into());
        }
        let mut active = [None; 3];
        let (addrs, count) = views.active_addrs();
        for i in 0..count {
            active[i] = Some(View::read(m, addrs[i])?);
        }
        Ok(Self { viewport, views: active })
    }

    // Units follow their province, even if their screen point is closer to
    // the center of another copy. Other marker families have no such input.
    pub fn place(&self, anchor: Anchor, size: Size) -> Option<Position> {
        if let Some(province) = anchor.province {
            let index = self.province_view(province)?;
            return self.views[index].as_ref()?.project(anchor, self.viewport).map(|p| p.place(size));
        }
        let center = self.viewport.width as f32 * 0.5;
        self.views
            .iter()
            .flatten()
            .filter_map(|view| view.project(anchor, self.viewport))
            .min_by(|a, b| (a.x - center).abs().total_cmp(&(b.x - center).abs()))
            .map(|p| p.place(size))
    }

    pub fn province_view(&self, province: Province) -> Option<usize> {
        province.choose(self.views.iter().flatten().map(|v| &v.1).enumerate())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { width: 31, height: 17 };
    const VIEWPORT: Size = Size { width: 1920, height: 1080 };
    const ANCHOR: Anchor = Anchor { point: [0.0, 0.0, 0.0], near: 0.0, far: 0.995, province: None };
    fn identity() -> View {
        Camera::test(0., 0.5).views[0].unwrap()
    }

    #[test]
    fn truncation_uses_the_original_half_size_without_accumulating_delta_rounding() {
        let original = Screen { x: 16.4, y: 7.7 };
        let moved = Screen { x: 16.6, y: 7.4 };
        assert_eq!(original.place(SIZE), Position { x: 0, y: 0 });
        assert_eq!(moved.place(SIZE), Position { x: 1, y: -1 });
        assert_eq!(Position::from_raw(moved.place(SIZE).packed() as u64), moved.place(SIZE));
        assert_eq!(original.place(SIZE), Position { x: 0, y: 0 });
    }

    #[test]
    fn only_depth_uses_the_reference_height_and_caller_bounds() {
        let mut view = identity();
        view.0[1][2] = 0.01;
        let depth = 0.5 + 19.0 * 0.01;
        let exact = Anchor { point: [0., 0.5, 0.], near: depth, far: depth, ..ANCHOR };
        assert_eq!(view.project(exact, VIEWPORT), Some(Screen { x: 960., y: 270. }));
        assert!(view.project(Anchor { far: 0.68, ..ANCHOR }, VIEWPORT).is_none());
        assert!(view.project(Anchor { near: 0.70, ..ANCHOR }, VIEWPORT).is_none());
        for invalid in [-2., 0., 0.0001, f32::NAN] {
            view.0[3][3] = invalid;
            assert!(view.project(ANCHOR, VIEWPORT).is_none());
        }
    }

    #[test]
    fn wrap_prefers_the_projection_closest_to_center_and_preserves_edge_hits() {
        let mut other = identity();
        other.0[3][0] = -3.;
        let camera = Camera { viewport: VIEWPORT, views: [Some(other), Some(identity()), None] };
        assert_eq!(camera.place(ANCHOR, SIZE), Some(Position { x: 944, y: 531 }));
        let unit = Anchor { province: Some(Province::default()), ..ANCHOR };
        assert_eq!(camera.place(unit, SIZE), Some(Position { x: -1935, y: 531 }));
        assert!(Position { x: -31, y: 1080 }.intersects(SIZE, VIEWPORT));
        assert!(!Position { x: -32, y: 1080 }.intersects(SIZE, VIEWPORT));
        assert!(!Position { x: 1921, y: 1 }.intersects(SIZE, VIEWPORT));
    }
}
