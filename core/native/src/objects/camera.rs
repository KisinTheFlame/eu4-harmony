//! The map camera (`CCamera`, at [`InGameIdler::CAMERA`]) and its view tables
//! (docs/game/interface/camera.md).
//!
//! The camera works in the map's world: x across the map from its left edge,
//! z up the map from its bottom edge, both in pixels of the province map, and
//! y the height above it.
pub use super::generated::camera::*;
use super::{campaign::globals::MAP, InGameIdler, Map};
use crate::{memory::Memory, points::Point};
use eu4_harmony_core_base::Result;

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

    /// Active view addresses in priority order (main first, then active wrap
    /// views) together with the valid count (`1..=3`).
    pub const fn active_addrs(self) -> ([usize; 3], usize) {
        let mut out = [self.main, 0, 0];
        let mut len = 1;
        if self.left_active {
            out[len] = self.left;
            len += 1;
        }
        if self.right_active {
            out[len] = self.right;
            len += 1;
        }
        (out, len)
    }

    /// Camera view pointer for each of the 3 mesh render lists: uses the wrap
    /// view when active and falls back to the main view when inactive so
    /// uninitialized wrap transforms never feed LOD selection.
    pub const fn mesh_submission_views(self) -> [usize; 3] {
        [self.main, if self.left_active { self.left } else { self.main }, if self.right_active { self.right } else { self.main }]
    }
}

pub fn points() -> Vec<Point> {
    vec![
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
