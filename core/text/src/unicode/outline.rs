//! The fixed outline drawn around system map glyphs. Map fonts draw dark ink
//! inside a lighter band that fades out over a few pixels so names stand out
//! from the map. Rather than sampling whatever bitmap page a mod loaded,
//! Harmony uses a fixed ink color and outline profile modeled after the legacy
//! Chinese language mod's map font (`zh-hans-map.dds`).
use super::distance::distances;
use eu4_harmony_core_fonts::system_font::Bitmap;

/// Map font ink color (0x00RRGGBB), modeled after the legacy Chinese language
/// mod's map font (`zh-hans-map.dds`).
pub const MAP_INK: u32 = 0x10_0c10;

/// Map font outline color (0x00RRGGBB), modeled after `zh-hans-map.dds`.
const MAP_OUTLINE_COLOR: u32 = 0x83_8283;

/// Map font outline opacity one to six pixels from the ink, modeled after
/// `zh-hans-map.dds`.
const MAP_OUTLINE_ALPHA: &[u8] = &[190, 141, 94, 50, 21, 7];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outline {
    /// 0x00RRGGBB.
    pub color: u32,
    /// How opaque the outline is one pixel from the ink, two pixels, and so on.
    alpha: &'static [u8],
}

impl Outline {
    /// The fixed outline profile used for map fonts when `map_outline` is on.
    pub const fn map_default() -> Self {
        Self { color: MAP_OUTLINE_COLOR, alpha: MAP_OUTLINE_ALPHA }
    }

    #[cfg(test)]
    pub const fn new(color: u32, alpha: &'static [u8]) -> Self {
        Self { color, alpha }
    }

    /// How opaque the outline is one pixel from the ink, two pixels, and so
    /// on, out to its reach.
    pub fn alpha(&self) -> &[u8] {
        self.alpha
    }

    /// How many pixels beyond the ink the outline reaches.
    pub fn reach(&self) -> u32 {
        self.alpha.len() as u32
    }

    /// How opaque the outline is `distance` pixels from the ink, 0.0..=255.0;
    /// under the ink as next to it.
    fn at(&self, distance: f32) -> f32 {
        let d = distance.max(1.0);
        let (whole, part) = (d.floor() as usize, d.fract());
        let alpha = |at: usize| self.alpha.get(at - 1).map_or(0.0, |&a| a as f32);
        alpha(whole) * (1.0 - part) + alpha(whole + 1) * part
    }

    /// A glyph drawn in `ink` (0x00RRGGBB) with `bitmap`'s coverage, inside
    /// the outline: the bitmap made larger by the outline's reach on every
    /// side, its alpha the outlined glyph's, and its pixels as 0xAARRGGBB,
    /// the ink over the outline.
    pub fn around(&self, bitmap: &Bitmap, ink: u32) -> (Bitmap, Vec<u32>) {
        let reach = self.reach();
        let (width, height) = (bitmap.width + 2 * reach, bitmap.height + 2 * reach);
        let mut coverage = vec![0u8; (width * height) as usize];
        for y in 0..bitmap.height {
            let from = (y * bitmap.width) as usize;
            let to = ((y + reach) * width + reach) as usize;
            coverage[to..to + bitmap.width as usize].copy_from_slice(&bitmap.alpha[from..from + bitmap.width as usize]);
        }
        let is_ink: Vec<bool> = coverage.iter().map(|&c| c >= 0x80).collect();
        let distance = distances(&is_ink, width, height);
        let pixels: Vec<u32> = coverage.iter().zip(&distance).map(|(&c, &d)| over(ink, c, self.color, self.at(d))).collect();
        let alpha = pixels.iter().map(|p| (p >> 24) as u8).collect();
        let outlined = Bitmap { width, height, left: bitmap.left - reach as i32, top: bitmap.top - reach as i32, advance: bitmap.advance, alpha };
        (outlined, pixels)
    }
}

/// `ink` at `coverage` over `color` at `under` (0.0..=255.0), as one
/// 0xAARRGGBB pixel, its color not premultiplied: the map blends a page's
/// colors by their alpha.
fn over(ink: u32, coverage: u8, color: u32, under: f32) -> u32 {
    let (top, under) = (coverage as f32 / 255.0, under / 255.0);
    let alpha = top + under * (1.0 - top);
    if alpha <= 0.0 {
        return 0;
    }
    let channel = |shift: u32| {
        let (i, o) = ((ink >> shift & 0xff) as f32, (color >> shift & 0xff) as f32);
        ((i * top + o * under * (1.0 - top)) / alpha).round() as u32
    };
    ((alpha * 255.0).round() as u32) << 24 | channel(16) << 16 | channel(8) << 8 | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_default_uses_fixed_profile() {
        let outline = Outline::map_default();
        assert_eq!(MAP_INK, 0x10_0c10);
        assert_eq!(outline.color, 0x83_8283);
        assert_eq!(outline.reach(), 6);
        assert_eq!(outline.alpha(), &[190, 141, 94, 50, 21, 7]);
        assert!(outline.alpha().windows(2).all(|w| w[0] > w[1]));
    }

    #[test]
    fn draws_the_outline_around_a_glyph() {
        let outline = Outline::new(0x80_8080, &[200, 100]);
        // A 2×1 glyph: one pixel of solid ink and one a quarter covered.
        let bitmap = Bitmap { width: 2, height: 1, left: 1, top: -1, advance: 3.0, alpha: vec![255, 64] };
        let (outlined, pixels) = outline.around(&bitmap, MAP_INK);
        assert_eq!((outlined.width, outlined.height, outlined.left, outlined.top, outlined.advance), (6, 5, -1, -3, 3.0));
        let at = |x: u32, y: u32| pixels[(y * 6 + x) as usize];
        // The ink, opaque, in its color.
        assert_eq!(at(2, 2), 0xff10_0c10);
        // The quarter-covered pixel, one from the ink: ink over the outline
        // at 200, more opaque than either, its color between theirs.
        assert_eq!(at(3, 2) >> 24, 214);
        assert_eq!(at(3, 2) & 0xff, 0x5e);
        // Two pixels out, the outline alone at 100; three out, nothing.
        assert_eq!(at(0, 2), 100 << 24 | 0x80_8080);
        assert_eq!(at(2, 0), 100 << 24 | 0x80_8080);
        assert_eq!(at(4, 2), 100 << 24 | 0x80_8080);
        assert_eq!(at(5, 2), 0);
        // Between: 2.24 pixels from the ink, a quarter of the way to none.
        assert_eq!(at(0, 1) >> 24, 76);
        assert_eq!(outlined.alpha[2 * 6 + 2], 255);
    }

    #[test]
    fn opacity_falls_off_between_whole_pixels() {
        let outline = Outline::new(0, &[200, 100]);
        assert_eq!(outline.at(0.0), 200.0);
        assert_eq!(outline.at(1.0), 200.0);
        assert_eq!(outline.at(1.5), 150.0);
        assert_eq!(outline.at(2.5), 50.0);
        assert_eq!(outline.at(3.0), 0.0);
        assert_eq!(outline.at(40.0), 0.0);
    }
}
