//! Shared visual liveness and non-blank frame assertions for scenarios.
//!
//! Scenarios never compare against brittle golden bitmaps. Instead they verify
//! that rendered frames are genuinely live and non-blank:
//! - non-blank checks ensure mean luminance, luminance variance and non-black
//!   pixel share stay above black/solid-screen floors;
//! - liveness checks compare a low-resolution frame before and after a camera
//!   or UI action and require a visible pixel change, catching frozen rendering
//!   where time keeps advancing while the picture stops;
//! - shield checks confirm EU4's top-left country shield rendered cleanly after
//!   session transitions and flag-atlas reuse.
use super::{game::read_setting, Game, Played, Stop};
use eu4_harmony_folders::UserFolder;
use eu4_harmony_remote::{
    screenshot::{Screenshot, ScreenshotRequest},
    session::Session,
    time::TimeRequest,
};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

/// Unscaled images kept beside a tour's measurements.
pub(super) fn screenshot(path: &Path) -> Played<Frame> {
    let bytes = fs::read(path).map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))?;
    let (width, height, bgr) = decode_png_bgr(&bytes).map_err(Stop::Failed)?;
    Ok(Frame { width, height, frame_width: width, frame_height: height, bgr })
}

pub(super) fn read_table<T: serde::de::DeserializeOwned>(path: &Path) -> Played<Vec<T>> {
    let text = fs::read_to_string(path).map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))?;
    let mut lines = text.lines();
    let names = lines.next().unwrap_or_default().split('\t').collect::<Vec<_>>();
    lines
        .map(|line| {
            let mut row = serde_json::json!({});
            for (key, cell) in names.iter().zip(line.split('\t')) {
                row[*key] = cell.parse::<u64>().map_err(|_| Stop::Failed(format!("invalid measurement {line}")))?.into();
            }
            serde_json::from_value(row).map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))
        })
        .collect()
}

/// Decoded 24-bit BGR frame returned by `screenshot.take`.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub bgr: Vec<u8>,
}

/// Whole-frame luminance statistics used to detect blank/solid frames.
#[derive(Clone, Copy, Debug)]
pub struct FrameStats {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f64,
    pub luma_stddev: f64,
    pub non_black_ratio: f64,
}

impl FrameStats {
    /// Whether this frame clears the blank/solid-color thresholds.
    pub fn is_not_blank(&self) -> bool {
        self.mean_luma >= 8.0 && self.luma_stddev >= 4.0 && self.non_black_ratio >= 0.15
    }
}

/// Summary statistics of the top-left player country shield interior.
#[derive(Clone, Copy, Debug)]
pub struct ShieldStats {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f64,
    pub non_black_ratio: f64,
}

impl Frame {
    /// Whole-frame luminance statistics.
    pub fn stats(&self) -> FrameStats {
        let pixels = (self.width as usize).saturating_mul(self.height as usize);
        if pixels == 0 || self.bgr.len() < pixels * 3 {
            return FrameStats { width: self.width, height: self.height, mean_luma: 0.0, luma_stddev: 0.0, non_black_ratio: 0.0 };
        }
        let mut sum = 0.0f64;
        let mut sum_sq = 0.0f64;
        let mut non_black = 0u64;
        for px in self.bgr.chunks_exact(3).take(pixels) {
            let luma = 0.299 * f64::from(px[2]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[0]);
            sum += luma;
            sum_sq += luma * luma;
            if px[0].max(px[1]).max(px[2]) >= 20 {
                non_black += 1;
            }
        }
        let n = pixels as f64;
        let mean = sum / n;
        let variance = (sum_sq / n - mean * mean).max(0.0);
        FrameStats { width: self.width, height: self.height, mean_luma: mean, luma_stddev: variance.sqrt(), non_black_ratio: non_black as f64 / n }
    }

    /// Asserts that this frame is neither black nor a flat solid-color frame.
    pub fn assert_not_blank(&self, game: &Game, what: &str) -> Played<FrameStats> {
        let stats = self.stats();
        game.check(
            stats.is_not_blank(),
            format!(
                "{what}: frame appears blank or flat ({}x{}, mean_luma={:.1}, luma_stddev={:.1}, non_black_ratio={:.3})",
                stats.width, stats.height, stats.mean_luma, stats.luma_stddev, stats.non_black_ratio
            ),
        )?;
        Ok(stats)
    }

    /// Fraction of pixels whose summed BGR channel difference reaches at least
    /// `channel_threshold` (returns `0.0` if frame dimensions differ).
    pub fn diff_ratio(&self, other: &Self, channel_threshold: u32) -> f64 {
        if self.width != other.width || self.height != other.height {
            return 0.0;
        }
        let pixels = (self.width as usize).saturating_mul(self.height as usize);
        if pixels == 0 || self.bgr.len() < pixels * 3 || other.bgr.len() < pixels * 3 {
            return 0.0;
        }
        let mut changed = 0u64;
        for (a, b) in self.bgr.chunks_exact(3).zip(other.bgr.chunks_exact(3)).take(pixels) {
            let diff = u32::from(a[0].abs_diff(b[0])) + u32::from(a[1].abs_diff(b[1])) + u32::from(a[2].abs_diff(b[2]));
            if diff >= channel_threshold {
                changed += 1;
            }
        }
        changed as f64 / pixels as f64
    }

    /// Fraction of pixels inside `[x0..x1] x [y0..y1]` whose summed BGR
    /// channel difference reaches at least `channel_threshold`.
    ///
    /// Returns `None` when dimensions mismatch, the pixel buffer is truncated
    /// or overflows, or the clipped ROI is empty/out-of-bounds so callers fail
    /// explicitly rather than silently passing threshold checks.
    pub fn region_diff_ratio(&self, other: &Self, x0: u32, y0: u32, x1: u32, y1: u32, channel_threshold: u32) -> Option<f64> {
        if self.width != other.width || self.height != other.height {
            return None;
        }
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        if x0 >= self.width || y0 >= self.height || x1 <= x0 || y1 <= y0 {
            return None;
        }
        let stride = (self.width as usize).checked_mul(3)?;
        let required = (self.height as usize).checked_mul(stride)?;
        if self.bgr.len() < required || other.bgr.len() < required {
            return None;
        }
        let mut total = 0u64;
        let mut changed = 0u64;
        for y in y0..y1 {
            let row = y as usize * stride;
            for x in x0..x1 {
                let at = row + x as usize * 3;
                let diff = u32::from(self.bgr[at].abs_diff(other.bgr[at]))
                    + u32::from(self.bgr[at + 1].abs_diff(other.bgr[at + 1]))
                    + u32::from(self.bgr[at + 2].abs_diff(other.bgr[at + 2]));
                if diff >= channel_threshold {
                    changed += 1;
                }
                total += 1;
            }
        }
        Some(changed as f64 / total as f64)
    }
}

/// Captures a screenshot at `scale` (percent of frame, `None` for 100%) and
/// decodes it into 24-bit BGR pixels.
pub fn capture(game: &mut Game, scale: Option<u32>) -> Played<Frame> {
    let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale })?;
    let (width, height, bgr) = decode_png_bgr(&shot.image.bytes).map_err(|e| Stop::Failed(format!("decode screenshot: {e}")))?;
    Ok(Frame { width, height, frame_width: shot.frame_width, frame_height: shot.frame_height, bgr })
}

/// Polls frames briefly until one clears [`FrameStats::is_not_blank`] or
/// `timeout` elapses, letting main-menu fade-in animations finish before
/// asserting on the frame.
pub fn capture_after_fade_in(game: &mut Game, scale: Option<u32>, timeout: Duration) -> Played<Frame> {
    let deadline = Instant::now() + timeout;
    loop {
        let frame = capture(game, scale)?;
        if frame.stats().is_not_blank() || Instant::now() >= deadline {
            return Ok(frame);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Asserts that `after` visibly differs from `before`, catching frozen picture
/// regressions where time or state advances without new rendered frames.
pub fn assert_frames_changed(game: &Game, before: &Frame, after: &Frame, min_changed_ratio: f64, what: &str) -> Played<f64> {
    let ratio = before.diff_ratio(after, 18);
    game.check(ratio >= min_changed_ratio, format!("{what}: rendered frame barely changed (changed_ratio={ratio:.4}, required>={min_changed_ratio:.4})"))?;
    Ok(ratio)
}

/// Captures a full-resolution frame and verifies the top-left player shield is
/// rendered (not blank black).
pub fn verify_player_shield(game: &mut Game, user: &UserFolder) -> Played<ShieldStats> {
    let () = game.ask(&TimeRequest::Pause {})?;
    std::thread::sleep(Duration::from_millis(300));
    let _: Session = game.session()?;
    let frame = capture(game, Some(100))?;
    let ui_scale =
        read_setting(&user.path().join("settings.txt"), "game_ui_scale").and_then(|s| s.parse::<f64>().ok()).filter(|&s| s > 0.25 && s <= 4.0).unwrap_or(1.0);
    let scale_x = ui_scale * (frame.width as f64 / frame.frame_width.max(1) as f64);
    let scale_y = ui_scale * (frame.height as f64 / frame.frame_height.max(1) as f64);
    let stats = inspect_player_shield(frame.width, frame.height, &frame.bgr, scale_x, scale_y)
        .ok_or_else(|| Stop::Failed(format!("shield ROI out of bounds for {}x{} frame (ui_scale={ui_scale})", frame.width, frame.height)))?;
    game.check(
        stats.mean_luma >= 20.0 && stats.non_black_ratio >= 0.30,
        format!(
            "player shield appears blank after return-to-menu -> new game (mean_luma={:.1}, non_black_ratio={:.3})",
            stats.mean_luma, stats.non_black_ratio
        ),
    )?;
    Ok(stats)
}

/// Inspects the interior of EU4's top-left player shield (`topbar.gui`:
/// `[30..84] x [22..80]` in GUI units) in a 24-bit BGR image.
pub fn inspect_player_shield(width: u32, height: u32, bgr: &[u8], scale_x: f64, scale_y: f64) -> Option<ShieldStats> {
    let x0 = (30.0 * scale_x).round().max(0.0) as u32;
    let x1 = (84.0 * scale_x).round().min(width as f64) as u32;
    let y0 = (22.0 * scale_y).round().max(0.0) as u32;
    let y1 = (80.0 * scale_y).round().min(height as f64) as u32;
    if x1 <= x0 || y1 <= y0 || bgr.len() < (width as usize * height as usize * 3) {
        return None;
    }
    let mut count = 0u64;
    let mut luma_sum = 0.0f64;
    let mut non_black = 0u64;
    for y in y0..y1 {
        let row = y as usize * width as usize * 3;
        for x in x0..x1 {
            let at = row + x as usize * 3;
            let (b, g, r) = (bgr[at], bgr[at + 1], bgr[at + 2]);
            luma_sum += 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
            if r.max(g).max(b) >= 30 {
                non_black += 1;
            }
            count += 1;
        }
    }
    Some(ShieldStats { width, height, mean_luma: luma_sum / count as f64, non_black_ratio: non_black as f64 / count as f64 })
}

/// Decodes a PNG byte slice to `(width, height, 24-bit BGR pixels)` via WIC.
pub fn decode_png_bgr(png: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    let com_init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let result = (|| -> windows::core::Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromMemory(png)?;
            let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let frame = decoder.GetFrame(0)?;
            let (mut width, mut height) = (0u32, 0u32);
            frame.GetSize(&mut width, &mut height)?;
            let rgb = factory.CreateFormatConverter()?;
            rgb.Initialize(&frame, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut pixels = vec![0u8; (width as usize) * (height as usize) * 3];
            rgb.CopyPixels(std::ptr::null(), width * 3, &mut pixels)?;
            Ok((width, height, pixels))
        }
    })();
    if com_init {
        unsafe { CoUninitialize() };
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_stats_distinguish_blank_flat_and_live_frames() {
        let blank = Frame { width: 16, height: 16, frame_width: 16, frame_height: 16, bgr: vec![0; 16 * 16 * 3] };
        let blank_stats = blank.stats();
        assert!(blank_stats.mean_luma < 1.0 && blank_stats.luma_stddev < 1.0 && blank_stats.non_black_ratio < 0.01);

        let flat = Frame { width: 16, height: 16, frame_width: 16, frame_height: 16, bgr: vec![80; 16 * 16 * 3] };
        let flat_stats = flat.stats();
        assert!(flat_stats.mean_luma > 70.0 && flat_stats.luma_stddev < 0.01);

        let mut varied = vec![0u8; 16 * 16 * 3];
        for (i, px) in varied.chunks_exact_mut(3).enumerate() {
            px[0] = ((i * 13) % 255) as u8;
            px[1] = ((i * 29) % 255) as u8;
            px[2] = ((i * 47) % 255) as u8;
        }
        let live = Frame { width: 16, height: 16, frame_width: 16, frame_height: 16, bgr: varied.clone() };
        let live_stats = live.stats();
        assert!(live_stats.mean_luma >= 40.0 && live_stats.luma_stddev >= 20.0 && live_stats.non_black_ratio >= 0.8);

        // Identical frames have zero diff; shifted frame has high diff.
        assert_eq!(live.diff_ratio(&live, 18), 0.0);
        assert_eq!(live.region_diff_ratio(&live, 2, 2, 10, 10, 18), Some(0.0));
        varied.rotate_left(9);
        let shifted = Frame { width: 16, height: 16, frame_width: 16, frame_height: 16, bgr: varied };
        assert!(live.diff_ratio(&shifted, 18) > 0.5);
        assert!(live.region_diff_ratio(&shifted, 2, 2, 10, 10, 18).unwrap() > 0.5);
        // Partially clipped ROI works; empty, inverted, off-screen, mismatched, or truncated returns None.
        assert!(live.region_diff_ratio(&shifted, 12, 12, 32, 32, 18).unwrap() > 0.5);
        assert_eq!(live.region_diff_ratio(&shifted, 10, 2, 10, 10, 18), None);
        assert_eq!(live.region_diff_ratio(&shifted, 12, 2, 8, 10, 18), None);
        assert_eq!(live.region_diff_ratio(&shifted, 16, 0, 20, 10, 18), None);
        let small = Frame { width: 8, height: 16, frame_width: 8, frame_height: 16, bgr: vec![0; 8 * 16 * 3] };
        assert_eq!(live.region_diff_ratio(&small, 0, 0, 4, 4, 18), None);
        let truncated = Frame { width: 16, height: 16, frame_width: 16, frame_height: 16, bgr: vec![0; 10] };
        assert_eq!(live.region_diff_ratio(&truncated, 0, 0, 4, 4, 18), None);
    }

    #[test]
    fn shield_inspector_distinguishes_blank_black_from_rendered_flag() {
        let (w, h) = (128u32, 128u32);
        let blank = vec![0u8; (w * h * 3) as usize];
        let blank_stats = inspect_player_shield(w, h, &blank, 1.0, 1.0).unwrap();
        assert!(blank_stats.mean_luma < 1.0 && blank_stats.non_black_ratio < 0.01);

        let mut colored = vec![0u8; (w * h * 3) as usize];
        for y in 22..80 {
            for x in 30..84 {
                let at = ((y * w + x) * 3) as usize;
                colored[at] = 170;
                colored[at + 1] = 50;
                colored[at + 2] = 20;
            }
        }
        let ok_stats = inspect_player_shield(w, h, &colored, 1.0, 1.0).unwrap();
        assert!(ok_stats.mean_luma >= 20.0 && ok_stats.non_black_ratio >= 0.99, "{ok_stats:?}");
    }
}
