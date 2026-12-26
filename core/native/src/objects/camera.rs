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

/// Camera values shared with simulation without exposing the live camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraSnapshot {
    pub position: [f32; 3],
    pub look_at: [f32; 3],
    pub goal_position: [f32; 3],
    pub goal_look_at: [f32; 3],
    pub min_height: i32,
    pub max_height: i32,
    pub locked: bool,
    pub wraps: bool,
}

/// Camera movement for the OS main thread to apply in submission order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CameraOrder {
    LookAt { x: i32, y: i32, settle: bool },
    Zoom { height: f32 },
}

impl CameraSnapshot {
    // 0x890540 uses CVTTSS2SI, including its indefinite result for overflow.
    fn height_grid_byte(m: &Memory, grid: usize, gx: i32, gz: i32) -> Result<u8> {
        let data = m.ptr(grid + 0x40)?;
        let cols = m.i32(grid + 0x48)?;
        let rows = m.i32(grid + 0x4c)?;
        if data == 0 || cols <= 0 || rows <= 0 {
            return Ok(0);
        }
        let stride = m.i32(grid + 0x50)?;
        let scale_x = f32::from_bits(m.u32(grid + 0x54)?);
        let scale_y = f32::from_bits(m.u32(grid + 0x58)?);
        let trunc_i32 = |v: f32| if (i32::MIN as f32..2_147_483_648.0).contains(&v) { v as i32 } else { i32::MIN };
        let rx = trunc_i32(gx as f32 * scale_x).clamp(0, cols - 1);
        let ry = trunc_i32(gz as f32 * scale_y).clamp(0, rows - 1);
        let offset = ry.wrapping_mul(cols).wrapping_add(rx).wrapping_mul(stride) as isize;
        m.u8((data as isize).wrapping_add(offset) as usize)
    }

    fn clamp_pair(&self, m: &Memory, pos: &mut [f32; 3], look: &mut [f32; 3]) -> Result<()> {
        let Some(map) = Map::current(m)? else { return Ok(()) };
        if m.u8(map.addr() + 0x30)? == 0 {
            return Ok(());
        }
        let width = map.grid_width(m)? as f32;
        let height = map.grid_height(m)? as f32;
        let delta = [pos[0] - look[0], pos[1] - look[1], pos[2] - look[2]];
        if look[2] < 0.0 {
            look[2] = 0.0;
        } else if look[2] > height {
            look[2] = height;
        }
        if !self.wraps {
            if look[0] < 0.0 {
                look[0] = 0.0;
            } else if look[0] > width {
                look[0] = width;
            }
        }
        *pos = [look[0] + delta[0], look[1] + delta[1], look[2] + delta[2]];

        // 0x109cd00 samples the ground under the camera after moving it.
        let gx = (pos[0] + 0.5) as i32 as i16 as i32;
        let gz = (pos[2] + 0.5) as i32 as i16 as i32;
        let raw = Self::height_grid_byte(m, map.addr() + 0x1d8, gx, gz)? as f32 * f32::from_bits(0x3e4ccccd);
        let floor = (if raw > 19.0 { raw } else { 19.0 }).max(self.min_height as f32);
        let ceil = self.max_height as f32;
        if pos[1] < floor {
            pos[1] = floor;
        } else if pos[1] > ceil {
            pos[1] = ceil;
        }
        Ok(())
    }

    fn clamp_on_map(&mut self, m: &Memory) -> Result<()> {
        let (mut pos, mut look) = (self.position, self.look_at);
        self.clamp_pair(m, &mut pos, &mut look)?;
        self.position = pos;
        self.look_at = look;
        let (mut pos, mut look) = (self.goal_position, self.goal_look_at);
        self.clamp_pair(m, &mut pos, &mut look)?;
        self.goal_position = pos;
        self.goal_look_at = look;
        Ok(())
    }

    fn apply_goal(&mut self, m: &Memory, goal: [f32; 3], settle: bool) -> Result<()> {
        let settings = m.ptr(m.at(super::application::globals::SETTINGS))?;
        let tilt = if settings != 0 { f32::from_bits(m.u32(settings + 0x27c)?) } else { 0.0 };
        self.goal_position = [goal[0], goal[1], goal[2] - tilt * f32::from_bits(0x3e99999a)];
        self.goal_look_at = [goal[0], 0.0, goal[2]];
        self.clamp_on_map(m)?;
        if settle {
            self.position = self.goal_position;
            self.look_at = self.goal_look_at;
            self.clamp_on_map(m)?;
        }
        Ok(())
    }

    /// Predict the result from the map and settings without calling the game.
    pub fn apply_order(&mut self, m: &Memory, order: CameraOrder) -> Result<()> {
        match order {
            CameraOrder::LookAt { mut x, y, settle } => {
                if self.wraps {
                    let Some(map) = Map::current(m)? else { return Err("map is null".into()) };
                    let w = map.grid_width(m)?;
                    let diff = self.position[0] - x as f32;
                    if diff < -((w / 2) as f32) {
                        x -= w;
                    } else if diff > (w / 2) as f32 {
                        x += w;
                    }
                }
                self.apply_goal(m, [x as f32, self.goal_position[1], y as f32], settle)
            }
            CameraOrder::Zoom { height } => self.apply_goal(m, [self.goal_look_at[0], height, self.goal_look_at[2]], true),
        }
    }
}

pub mod functions {
    use crate::points::{Function, GameFunction};

    pub const HEIGHT: GameFunction<3> = GameFunction::at(0x890540);
    /// Lowest allowed camera height at a position on the map.
    pub type MinGroundHeight = unsafe extern "C" fn(usize, *const [f32; 3], usize) -> f32;
    pub static MIN_GROUND_HEIGHT: Function<MinGroundHeight> = Function::new();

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
        /// Nonzero while the map camera moves.
        moving: bool @ 0x6f4,
        /// Nonzero while camera movement is locked.
        mut locked: bool @ 0x758,
        /// Nonzero when the map wraps horizontally from right edge to left.
        wraps: bool @ 0x778,
    }
}

impl Camera {
    pub fn snapshot(self, m: &Memory) -> Result<CameraSnapshot> {
        Ok(CameraSnapshot {
            position: self.position().read_array(m)?,
            look_at: self.look_at().read_array(m)?,
            goal_position: self.goal_position().read_array(m)?,
            goal_look_at: self.goal_look_at().read_array(m)?,
            min_height: self.min_height(m)?,
            max_height: self.max_height(m)?,
            locked: self.locked(m)?,
            wraps: self.wraps(m)?,
        })
    }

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
        Point::keep(functions::LOOK_AT_PROVINCE, "48 83 ec 38 83 7a 20 00 0f 8e a9 00 00 00 48 8b 42 28 4c 8b 89 00 12 00 00 8b 50 7c", "camera to a province")
            .uses(&[0x20, 0x28, 0x7c, InGameIdler::CAMERA]),
        Point::keep(0x109d0ea, "48 8b 1d e7 2d 2a 01 48 8b f9 48 85 db 74 35 80 7b 30 00 74 2f", "camera map clamp guard").uses(&[MAP, 0x30]),
        Point::keep(0x109d187, "48 8b 05 5a ec 38 01 f3 0f 10 42 08 f3 0f 10 88 7c 02 00 00 f3 0f 59 0d b5 43 d2 00 f3 0f 5c c1 f3 0f 11 81 9c 06 00 00", "camera tilt offset")
            .uses(&[super::application::globals::SETTINGS, 0x27c, Camera::GOAL_POSITION + 8]),
        Point::keep(0x109cd00, "48 83 ec 28 f3 0f 10 42 08 4d 8b c8 f3 0f 58 05 80 d0 cf 00 4c 8b d9 49 8d 89 d8 01 00 00 f3 0f 2c c0 f3 0f 10 02 f3 0f 58 05 66 d0 cf 00 44 0f bf c0 f3 0f 2c c0 0f bf d0 e8 02 38 7f ff", "camera terrain height lookup").uses(&[0x1d8]).recorded(functions::MIN_GROUND_HEIGHT.slot()),
        Point::keep(0x109cd3e, "f3 0f 10 0d fa 4a d2 00 0f b6 10 66 0f 6e c2 0f 5b c0 f3 0f 59 05 e8 47 d2 00 0f 2f c1 77 03 0f 28 c1 66 41 0f 6e 8b ec", "camera terrain height floor"),
        Point::keep(functions::HEIGHT, "66 0f 6e c2 8b 51 48 66 41 0f 6e c8 45 33 c0 0f 5b c0 8d 42 ff 0f 5b c9 f3 0f 59 41 54 f3 0f 59 49 58 f3 44 0f 2c c8 f3 44 0f 2c d1 45 85 c9 79 05 45 8b c8 eb 07 44 3b c8 44 0f 4f c8 45 85 d2 78 0f 8b 41 4c 45 8b c2 ff c8 44 3b d0 44 0f 4f c0 41 0f af d0 41 8d 04 11 0f af 41 50 48 98 48 03 41 40 c3", "read map height grid cell")
            .uses(&[0x40, 0x48, 0x4c, 0x50, 0x54, 0x58]),
        Point::keep(functions::LOOK_AT_POSITION, "48 83 ec 38 4c 8b 91 00 12 00 00 44 8b ca 41 80 ba 78 07 00 00 00", "camera to a position")
            .uses(&[InGameIdler::CAMERA, Camera::WRAPS]),
        Point::keep(functions::LOOK_FROM, "80 b9 58 07 00 00 00 75 6b 8b 02 89 81 94 06 00 00", "camera goal").uses(&[Camera::LOCKED, Camera::GOAL_POSITION]),
        Point::keep(functions::SETTLE, "48 89 5c 24 08 57 48 83 ec 20 8b 81 94 06 00 00 48 8b f9 89 81 7c 06 00 00", "camera to its goal")
            .uses(&[Camera::GOAL_POSITION, Camera::POSITION]),
        Point::keep(0x109f856usize, "c6 87 f4 06 00 00 00", "camera moving flag").uses(&[Camera::MOVING]),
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
