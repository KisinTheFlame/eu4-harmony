//! The map camera (`CCamera`, at [`InGameIdler::CAMERA`]) and its view tables
//! (docs/game/interface/camera.md).
//!
//! The camera works in the map's world: x across the map from its left edge,
//! z up the map from its bottom edge, both in pixels of the province map, and
//! y the height above it.
use super::{campaign::globals::MAP, InGameIdler, Map};
use crate::{layout::InlineArray, memory::Memory, points::Point};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_macros::native_object;

pub mod functions {
    use crate::points::GameFunction;

    pub const LOOK_AT_PROVINCE: GameFunction<2> = GameFunction::at(0x80fe20);
    /// Build a world-space ray from a view and normalized device coordinates, writing direction and origin.
    pub const VIEW_RAY: GameFunction<4> = GameFunction::at(0x1581ff0);
    /// The map manager aims at the nearest wrapped copy of (x, z), retaining the height.
    pub const LOOK_AT_POSITION: GameFunction<3> = GameFunction::at(0x80fd70);
    /// Aim at (x, height, z), clamping to the map. A locked camera ignores the goal.
    pub const LOOK_FROM: GameFunction<2> = GameFunction::at(0x109d140);
    /// Move to the goal immediately and rebuild the main and wrap views.
    pub const SETTLE: GameFunction<1> = GameFunction::at(0x109cd80);
}

native_object! {
    /// The map camera (`CCamera`, vtable [`Self::CLASS`]).
    ///
    /// A 3D point is `[f32; 3]`: `(x, y /* height */, z)`.
    pub struct Camera {
        /// Main camera view struct (`+0x80..+0xbf` holds the 4×4 projection matrix).
        addr main_view @ 0x30,
        /// Left horizontal world-wrap camera view struct.
        addr left_wrap_view @ 0x248,
        /// Right horizontal world-wrap camera view struct.
        addr right_wrap_view @ 0x460,
        /// Nonzero while the left world-wrap view is active for the current frame.
        left_wrap_active: bool @ 0x678,
        /// Nonzero while the right world-wrap view is active for the current frame.
        right_wrap_active: bool @ 0x679,
        /// Current camera position `[x, y, z]`.
        sub position: InlineArray<f32, 3> @ 0x67c,
        /// Current look-at point `[x, y, z]`.
        sub look_at: InlineArray<f32, 3> @ 0x688,
        /// Target camera position `[x, y, z]`.
        sub goal_position: InlineArray<f32, 3> @ 0x694,
        /// Target look-at point `[x, y, z]`.
        sub goal_look_at: InlineArray<f32, 3> @ 0x6a0,
        /// Minimum allowed height (`i32`, from `NFrontend.CAMERA_MIN_HEIGHT`).
        min_height: i32 @ 0x6ec,
        /// Maximum allowed height (`i32`, from `NFrontend.CAMERA_MAX_HEIGHT`).
        max_height: i32 @ 0x6f0,
        /// Nonzero while camera movement is locked.
        mut locked: bool @ 0x758,
        /// Nonzero when the map wraps horizontally from right edge to left.
        wraps: bool @ 0x778,
    }
}

impl Camera {
    /// Vtable RVA of `CCamera`.
    pub const CLASS: usize = 0x1d57348;
    /// Global RVA of `NFrontend.CAMERA_MIN_HEIGHT` (`f32`).
    pub const MIN_HEIGHT_DEFINE: usize = 0x233e714;
    /// Global RVA of `NFrontend.CAMERA_MAX_HEIGHT` (`f32`).
    pub const MAX_HEIGHT_DEFINE: usize = 0x233e770;

    /// Reads the live main and horizontal-wrap view addresses for this camera.
    #[inline]
    pub fn views(self, m: &Memory) -> Result<CameraViews> {
        let wraps = self.wraps(m)?;
        let left_active = wraps && self.left_wrap_active(m)?;
        let right_active = wraps && self.right_wrap_active(m)?;
        Ok(CameraViews { main: self.main_view_addr(), left: self.left_wrap_view_addr(), right: self.right_wrap_view_addr(), left_active, right_active })
    }
}

/// Live view addresses and world-wrap activation flags read from one [`Camera`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraViews {
    pub main: usize,
    pub left: usize,
    pub right: usize,
    pub left_active: bool,
    pub right_active: bool,
}

impl CameraViews {
    pub fn read(m: &Memory, camera_ptr: usize) -> Result<Self> {
        let Some(cam) = Camera::from_addr(camera_ptr) else {
            return Err("camera pointer is null".to_string());
        };
        cam.views(m)
    }

    /// All three view addresses `[main, left, right]`.
    pub const fn all_addrs(self) -> [usize; 3] {
        [self.main, self.left, self.right]
    }
}

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(functions::VIEW_RAY, "48 89 5c 24 08 57 48 83 ec 60 48 8d 99 80 01 00 00", "camera view ray from screen point"),
        Point::keep(functions::LOOK_AT_PROVINCE, "48 83 ec 38 83 7a 20 00 0f 8e a9 00 00 00 48 8b 42 28 4c 8b 89 00 12 00 00 8b 50 7c", "camera to a province"),
        Point::keep(functions::LOOK_AT_POSITION, "48 83 ec 38 4c 8b 91 00 12 00 00 44 8b ca 41 80 ba 78 07 00 00 00", "camera to a position")
            .uses(&[InGameIdler::CAMERA, Camera::WRAPS]),
        Point::keep(functions::LOOK_FROM, "80 b9 58 07 00 00 00 75 6b 8b 02 89 81 94 06 00 00", "camera goal").uses(&[Camera::LOCKED, Camera::GOAL_POSITION]),
        Point::keep(functions::SETTLE, "48 89 5c 24 08 57 48 83 ec 20 8b 81 94 06 00 00 48 8b f9 89 81 7c 06 00 00", "camera to its goal")
            .uses(&[Camera::GOAL_POSITION, Camera::POSITION]),
        // The camera's constructor: its class and the heights it may take.
        Point::keep(0x109b871usize, "48 8d 05 d0 ba cb 00 48 89 01", "camera class").uses(&[Camera::CLASS]),
        Point::keep(0x109bbbausize, "f3 0f 2c 05 52 2b 2a 01 89 87 ec 06 00 00 f3 0f 2c 05 a0 2b 2a 01 89 87 f0 06 00 00", "camera heights").uses(&[
            Camera::MIN_HEIGHT_DEFINE,
            Camera::MIN_HEIGHT,
            Camera::MAX_HEIGHT_DEFINE,
            Camera::MAX_HEIGHT,
        ]),
        // Keeping the camera on the map: where it is and looks now, then
        // where it is going and will look.
        Point::keep(
            0x109d0ffusize,
            "4c 8d 81 88 06 00 00 4c 8b cb 48 8d 91 7c 06 00 00 e8 4b fe ff ff 4c 8d 87 a0 06 00 00 4c 8b cb 48 8d 97 94 06 00 00",
            "camera points",
        )
        .uses(&[Camera::LOOK_AT, Camera::POSITION, Camera::GOAL_LOOK_AT, Camera::GOAL_POSITION]),
        // The map manager's camera getter.
        Point::keep(0x5c44e0usize, "48 8b 81 00 12 00 00 c3", "map manager camera").uses(&[InGameIdler::CAMERA]),
        // Finding the province at a point of the map: the map, then its size
        // and the province ID at the point.
        Point::keep(0x109315ausize, "4c 8b 3d 77 cd 2a 01", "map for the province grid").uses(&[MAP]),
        Point::keep(0x10931a5usize, "41 8b 47 28 3b c8 7d 2c 41 3b 5f 2c 7d 26 0f af d8 03 d9 8b cb 49 8b 47 10 48 0f bf 14 58", "province grid").uses(&[
            Map::GRID_WIDTH,
            Map::GRID_HEIGHT,
            Map::GRID_IDS,
        ]),
    ]
}
