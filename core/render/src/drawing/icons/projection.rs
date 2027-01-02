//! The two transforms in 0x132e210 use different heights. Only the screen
//! projection uses the icon's y. Depth is evaluated at a fixed 19 map units.
use super::province::{Frustum, Province};
use crate::drawing::routes;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::globals::SCALE as GRAPHICS, Camera as NativeCamera, CameraViews, GuiScene, InGameIdler},
    points::Point,
};

const MATRIX: usize = 0x80;
const DEPTH_HEIGHT: usize = 0x1dc2600;
const ONES: usize = 0x1dc25c0;
const HALF: usize = 0x1d99d94;
const MINUS_HALF: usize = 0x1dc19fc;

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
        Point::keep(0x132e3fe, "48 8b a8 90 04 00 00", "a map icon's place, the screen's size").uses(&[GuiScene::SIZE]),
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
    #[cfg(any(test, feature = "dev"))]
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
pub(super) struct Projected {
    pub position: Position,
    pub depth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    depth: f32,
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
    pub route: Option<routes::Bounds>,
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
        // Keep the GUI behind-camera guard. A reflected point must never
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
        (x.is_finite() && y.is_finite() && x.abs() <= 1_000_000.0 && y.abs() <= 1_000_000.0).then_some(Screen { x, y, depth })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Camera {
    pub viewport: Size,
    views: [Option<View>; 3],
    active: [bool; 3],
    routes_visible: bool,
}

impl Camera {
    #[cfg(test)]
    pub fn test(offset: f32, depth: f32) -> Self {
        let view = View([[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [offset, 0., depth, 1.]], Frustum::default());
        Self { viewport: Size { width: 1920, height: 1080 }, views: [Some(view), None, None], active: [true, false, false], routes_visible: false }
    }

    pub fn read(m: &Memory, idler: usize) -> Result<Self> {
        let camera = m.ptr(idler + InGameIdler::CAMERA)?;
        Self::from_views(m, camera, CameraViews::read(m, camera)?)
    }

    pub fn from_views(m: &Memory, camera: usize, views: CameraViews) -> Result<Self> {
        let scene = GuiScene::from_addr(m.ptr(m.at(GRAPHICS))?).ok_or("missing map icon viewport")?;
        let [width, height] = scene.size().read_array(m)?;
        let viewport = Size { width, height };
        if viewport.width <= 0 || viewport.height <= 0 {
            return Err("missing map icon viewport".into());
        }
        let routes_visible = routes::visible(m)?;
        let wraps = NativeCamera::from_addr(camera).ok_or("missing map icon camera")?.wraps(m)?;
        let active = [true, views.left_active, views.right_active];
        let mut read = [None; 3];
        for (i, addr) in views.all_addrs().into_iter().enumerate() {
            if active[i] || (routes_visible && wraps) {
                read[i] = Some(View::read(m, addr)?);
            }
        }
        Ok(Self { viewport, views: read, active, routes_visible })
    }

    // Province markers follow the province's chosen view. The trade route
    // pass checks its source province too, but selects the closest eye among
    // the views intersecting the route box, including both wrap copies.
    pub fn project(&self, anchor: Anchor, size: Size) -> Option<Projected> {
        let province_view = match anchor.province {
            Some(province) => self.province_view(province)?,
            None => 0,
        };
        let index = if let Some(bounds) = anchor.route {
            if !self.routes_visible {
                return None;
            }
            bounds.choose(anchor.point, self.views.iter().enumerate().filter_map(|(i, v)| v.as_ref().map(|v| (i, &v.1))))?
        } else {
            province_view
        };
        let screen = self.views[index].as_ref()?.project(anchor, self.viewport)?;
        Some(Projected { position: screen.place(size), depth: screen.depth })
    }

    pub fn province_view(&self, province: Province) -> Option<usize> {
        province.choose(self.views.iter().enumerate().filter(|(i, _)| self.active[*i]).filter_map(|(i, view)| view.as_ref().map(|v| (i, &v.1))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size { width: 31, height: 17 };
    const VIEWPORT: Size = Size { width: 1920, height: 1080 };
    const ANCHOR: Anchor = Anchor { point: [0.0, 0.0, 0.0], near: 0.0, far: 0.995, province: None, route: None };
    fn identity() -> View {
        Camera::test(0., 0.5).views[0].unwrap()
    }

    #[test]
    fn truncation_uses_the_original_half_size_without_accumulating_delta_rounding() {
        let original = Screen { depth: 0.5, x: 16.4, y: 7.7 };
        let moved = Screen { depth: 0.5, x: 16.6, y: 7.4 };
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
        assert_eq!(view.project(exact, VIEWPORT), Some(Screen { depth, x: 960., y: 270. }));
        assert!(view.project(Anchor { far: 0.68, ..ANCHOR }, VIEWPORT).is_none());
        assert!(view.project(Anchor { near: 0.70, ..ANCHOR }, VIEWPORT).is_none());
        for invalid in [-2., 0., 0.0001, f32::NAN] {
            view.0[3][3] = invalid;
            assert!(view.project(ANCHOR, VIEWPORT).is_none());
        }
    }

    #[test]
    fn wrapped_icons_follow_the_province_and_preserve_edge_hits() {
        let mut other = identity();
        other.0[3][0] = -3.;
        let camera = Camera { viewport: VIEWPORT, views: [Some(other), Some(identity()), None], active: [true, true, false], routes_visible: false };
        let unit = Anchor { province: Some(Province::default()), ..ANCHOR };
        assert_eq!(camera.project(unit, SIZE).map(|p| p.position), Some(Position { x: -1935, y: 531 }));
        let mut wrapped = camera;
        wrapped.views[0].as_mut().unwrap().1.planes[0][3] = 1.;
        assert_eq!(wrapped.project(unit, SIZE), Some(Projected { position: Position { x: 944, y: 531 }, depth: 0.5 }));
        wrapped.active[1] = false;
        assert_eq!(wrapped.project(unit, SIZE), None);
        assert!(Position { x: -31, y: 1080 }.intersects(SIZE, VIEWPORT));
        assert!(!Position { x: -32, y: 1080 }.intersects(SIZE, VIEWPORT));
        assert!(!Position { x: 1921, y: 1 }.intersects(SIZE, VIEWPORT));
    }
}
