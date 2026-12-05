//! Glyphs from system and bundled fonts (GLOSSARY), drawn with DirectWrite
//! into 8-bit coverage bitmaps, anti-aliased across and down: for every
//! character the game draws (ADR game-text-in-system-fonts). Anti-aliased
//! across only, as DirectWrite's natural mode draws, the slanting strokes of
//! Chinese characters show steps.
//!
//! Font files placed in `fonts/` beside the loaded core DLL are added to a
//! private DirectWrite font collection and checked before Windows' system
//! fonts, so default Chinese fonts work without installing them in Windows.
//!
//! A character goes to the first of the chosen family and the fallback
//! families that has it, in the chosen weight when that family has it, else
//! the weight just below ([`weight_for`]). Weights are only those a family's
//! maker made; none is simulated.
use crate::base::Result;
use eu4_harmony_loc::Language;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use windows::core::{Interface, HSTRING};
use windows::Win32::Graphics::DirectWrite::*;

/// Families tried after the chosen one, in groups: Latin, Greek and Cyrillic
/// letters; Simplified Chinese; Traditional Chinese; Japanese; Korean; the
/// rest of Unicode.
const LETTERS: &[&str] = &["Segoe UI"];
const SIMPLIFIED: &[&str] = &["Microsoft YaHei", "SimSun", "SimSun-ExtB", "SimSun-ExtG", "HarmonySerifSC-Body"];
const TRADITIONAL: &[&str] = &["Microsoft JhengHei", "MingLiU", "MingLiU-ExtB"];
const JAPANESE: &[&str] = &["Yu Gothic", "Meiryo", "Source Han Serif JP"];
const KOREAN: &[&str] = &["Malgun Gothic", "Godo M"];
const OTHERS: &[&str] = &["Segoe UI Symbol", "Segoe UI Emoji", "Nirmala UI"];

/// The families tried after the chosen one for `language`, in order: its
/// own group first, so that a character Chinese, Japanese and Korean share
/// takes the shape its reader writes it in.
fn fallback(language: Language) -> impl Iterator<Item = &'static str> {
    let own = match language {
        Language::SimpChinese => SIMPLIFIED,
        Language::TradChinese => TRADITIONAL,
        Language::Japanese => JAPANESE,
        Language::Korean => KOREAN,
        _ => LETTERS,
    };
    std::iter::once(own)
        .chain([LETTERS, SIMPLIFIED, TRADITIONAL, JAPANESE, KOREAN, OTHERS].into_iter().filter(move |g| !std::ptr::eq(*g, own)))
        .flatten()
        .copied()
}

pub use crate::base::settings::{Face, REGULAR};

/// Of a family's weights, lightest first, the index of the one that draws
/// `wanted`: that weight, else the heaviest one lighter than it, else the
/// lightest.
fn weight_for(have: &[u16], wanted: u16) -> Option<usize> {
    have.iter().rposition(|&w| w <= wanted).or((!have.is_empty()).then_some(0))
}

/// `face` as a family with the weights `have`, lightest first, draws it: in
/// the weight [`weight_for`] picks; None when it has none.
pub fn drawn_in(have: &[u16], face: &Face) -> Option<Face> {
    weight_for(have, face.weight).map(|i| Face::new(face.family.clone(), have[i]))
}

/// DirectWrite's names for its weights.
const NAMES: &[(u16, &str)] = &[
    (100, "Thin"),
    (200, "ExtraLight"),
    (300, "Light"),
    (350, "SemiLight"),
    (400, "Regular"),
    (500, "Medium"),
    (600, "SemiBold"),
    (700, "Bold"),
    (800, "ExtraBold"),
    (900, "Black"),
    (950, "ExtraBlack"),
];

/// The standard DirectWrite weight bucket nearest `weight`
/// (`100, 200, 300, 350, 400, 500, 600, 700, 800, 900, 950`).
pub fn weight_bucket(weight: u16) -> u16 {
    NAMES.iter().min_by_key(|(w, _)| w.abs_diff(weight)).map_or(REGULAR, |&(w, _)| w)
}

/// The name of the standard weight nearest `weight`: for a weight whose font
/// gives it no English name, or that no installed font has.
pub fn weight_name(weight: u16) -> &'static str {
    NAMES.iter().min_by_key(|(w, _)| w.abs_diff(weight)).map_or("Regular", |(_, name)| name)
}

/// The framework localisation key for the standard weight bucket nearest `weight`.
pub fn weight_key(weight: u16) -> &'static str {
    match weight_bucket(weight) {
        100 => "EU4HARMONY_WEIGHT_100",
        200 => "EU4HARMONY_WEIGHT_200",
        300 => "EU4HARMONY_WEIGHT_300",
        350 => "EU4HARMONY_WEIGHT_350",
        500 => "EU4HARMONY_WEIGHT_500",
        600 => "EU4HARMONY_WEIGHT_600",
        700 => "EU4HARMONY_WEIGHT_700",
        800 => "EU4HARMONY_WEIGHT_800",
        900 => "EU4HARMONY_WEIGHT_900",
        950 => "EU4HARMONY_WEIGHT_950",
        _ => "EU4HARMONY_WEIGHT_400",
    }
}

/// One glyph's coverage, positioned against the pen on the baseline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    /// From the pen to the bitmap's left edge, in pixels.
    pub left: i32,
    /// From the baseline to the bitmap's top edge, in pixels; negative is up.
    pub top: i32,
    /// How far the pen moves, in pixels.
    pub advance: f32,
    /// Row-major coverage, 0..=255, `width * height` bytes.
    pub alpha: Vec<u8>,
}

/// One of a family's weights.
struct Weight {
    weight: u16,
    /// What the font calls it in English.
    name: String,
    font: IDWriteFont,
}

pub struct SystemFonts {
    factory: IDWriteFactory2,
    collection: IDWriteFontCollection,
    /// Private collection built from font files in `fonts/` beside the core,
    /// when any are present.
    bundled: Option<IDWriteFontCollection>,
    /// Each family's weights, lightest first; None when it is not available.
    families: Mutex<HashMap<String, Option<Vec<Weight>>>>,
}

/// Logs bundled font loading once per process instead of every time the
/// settings window queries available fonts.
static LOGGED_BUNDLED: Once = Once::new();

/// Whether `path` has a font file extension DirectWrite's font set builder
/// understands.
fn is_font_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "otc"))
}

/// Font files directly inside `dir`, sorted by path for deterministic loading.
fn font_files_in(dir: &Path, log_load: bool) -> Vec<PathBuf> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            if log_load {
                log!("fonts: cannot read bundled font directory {}: {e}", dir.display());
            }
            return Vec::new();
        }
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_file() && is_font_file(path)).collect();
    files.sort();
    files
}

/// Builds a private DirectWrite font collection from every readable font file
/// in `dir`; None when `dir` has none or DirectWrite lacks `IDWriteFactory5`.
fn load_bundled(factory: &IDWriteFactory2, dir: &Path, log_load: bool) -> Option<IDWriteFontCollection> {
    let files = font_files_in(dir, log_load);
    if files.is_empty() {
        return None;
    }
    unsafe {
        let factory5: IDWriteFactory5 = match factory.cast() {
            Ok(f) => f,
            Err(e) => {
                if log_load {
                    log!("fonts: DirectWrite lacks IDWriteFactory5; skipping bundled fonts in {}: {e}", dir.display());
                }
                return None;
            }
        };
        let builder = match factory5.CreateFontSetBuilder() {
            Ok(b) => b,
            Err(e) => {
                if log_load {
                    log!("fonts: CreateFontSetBuilder failed; skipping bundled fonts: {e}");
                }
                return None;
            }
        };
        let mut added = 0usize;
        for path in &files {
            let wide = HSTRING::from(path.as_os_str());
            match factory5.CreateFontFileReference(&wide, None).and_then(|file| builder.AddFontFile(&file)) {
                Ok(()) => added += 1,
                Err(e) if log_load => log!("fonts: skipping {}: {e}", path.display()),
                Err(_) => {}
            }
        }
        if added == 0 {
            return None;
        }
        let set = match builder.CreateFontSet() {
            Ok(s) => s,
            Err(e) => {
                if log_load {
                    log!("fonts: CreateFontSet failed for bundled fonts: {e}");
                }
                return None;
            }
        };
        let collection = match factory5.CreateFontCollectionFromFontSet(&set) {
            Ok(c) => c,
            Err(e) => {
                if log_load {
                    log!("fonts: CreateFontCollectionFromFontSet failed for bundled fonts: {e}");
                }
                return None;
            }
        };
        if log_load {
            log!("fonts: loaded {added} bundled font file(s) from {}", dir.display());
        }
        match collection.cast() {
            Ok(c) => Some(c),
            Err(e) => {
                if log_load {
                    log!("fonts: failed to cast bundled font collection: {e}");
                }
                None
            }
        }
    }
}

/// The weights of `family` in `collection`: its faces as wide and as upright
/// as its regular one, as their maker made them.
fn load_from(collection: &IDWriteFontCollection, family: &str) -> Option<Vec<Weight>> {
    unsafe {
        let (mut index, mut exists) = (0u32, false.into());
        collection.FindFamilyName(&HSTRING::from(family), &mut index, &mut exists).ok()?;
        if !exists.as_bool() {
            return None;
        }
        let family = collection.GetFontFamily(index).ok()?;
        let regular = family.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?;
        let (stretch, style) = (regular.GetStretch(), regular.GetStyle());
        let mut weights: Vec<Weight> = Vec::new();
        for i in 0..family.GetFontCount() {
            let Ok(font) = family.GetFont(i) else { continue };
            if font.GetStretch() != stretch || font.GetStyle() != style || font.GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE {
                continue;
            }
            let weight = font.GetWeight().0.clamp(1, 999) as u16;
            if weights.iter().any(|w| w.weight == weight) {
                continue;
            }
            let name = font.GetFaceNames().ok().and_then(|names| localized(&names, "en-us")).unwrap_or_else(|| weight_name(weight).to_string());
            weights.push(Weight { weight, name, font });
        }
        weights.sort_by_key(|w| w.weight);
        (!weights.is_empty()).then_some(weights)
    }
}

/// Appends families from `collection` that have every character of `text`,
/// skipping any English family name already in `seen`.
fn collect_families_with(collection: &IDWriteFontCollection, text: &str, language: Language, seen: &mut HashSet<String>, out: &mut Vec<(String, String)>) {
    unsafe {
        for i in 0..collection.GetFontFamilyCount() {
            let Ok(family) = collection.GetFontFamily(i) else { continue };
            let Ok(names) = family.GetFamilyNames() else { continue };
            let Some(english) = localized(&names, "en-us") else { continue };
            if english.starts_with('@') || seen.contains(&english) {
                continue;
            }
            let Ok(regular) = family.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL) else { continue };
            let (stretch, style) = (regular.GetStretch(), regular.GetStyle());
            // Match `load_from`: only offer families that have at least one
            // real (non-simulated) face in their regular stretch/style.
            let mut candidate = None;
            for j in 0..family.GetFontCount() {
                let Ok(font) = family.GetFont(j) else { continue };
                if font.GetStretch() == stretch && font.GetStyle() == style && font.GetSimulations() == DWRITE_FONT_SIMULATIONS_NONE {
                    candidate = Some(font);
                    break;
                }
            }
            let Some(font) = candidate else { continue };
            let has = text.chars().all(|c| font.HasCharacter(c as u32).is_ok_and(|h| h.as_bool()));
            if has {
                let shown = localized(&names, language.locale()).unwrap_or_else(|| english.clone());
                seen.insert(english.clone());
                out.push((english, shown));
            }
        }
    }
}

/// The string of `names` in `locale`.
fn localized(names: &IDWriteLocalizedStrings, locale: &str) -> Option<String> {
    unsafe {
        let (mut index, mut exists) = (0u32, false.into());
        names.FindLocaleName(&HSTRING::from(locale), &mut index, &mut exists).ok()?;
        if !exists.as_bool() {
            return None;
        }
        let len = names.GetStringLength(index).ok()? as usize;
        let mut buf = vec![0u16; len + 1];
        names.GetString(index, &mut buf).ok()?;
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

// DirectWrite's shared factory and its objects are free-threaded.
unsafe impl Send for SystemFonts {}
unsafe impl Sync for SystemFonts {}

impl SystemFonts {
    pub fn new() -> Result<Self> {
        let mut log_load = false;
        LOGGED_BUNDLED.call_once(|| log_load = true);
        let dir = match crate::base::paths::core_dir() {
            Ok(d) => Some(d.join("fonts")),
            Err(e) => {
                if log_load {
                    log!("fonts: cannot locate core folder for bundled fonts: {e}");
                }
                None
            }
        };
        Self::open(dir.as_deref(), log_load)
    }

    fn open(bundled_dir: Option<&Path>, log_load: bool) -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(|e| format!("DWriteCreateFactory: {e}"))?;
            let mut collection = None;
            factory.GetSystemFontCollection(&mut collection, false).map_err(|e| format!("system font collection: {e}"))?;
            let collection = collection.ok_or("no system font collection")?;
            let bundled = bundled_dir.and_then(|dir| load_bundled(&factory, dir, log_load));
            Ok(Self { factory, collection, bundled, families: Mutex::new(HashMap::new()) })
        }
    }

    /// The weights of a bundled or installed family: its faces as wide and as
    /// upright as its regular one, as their maker made them. When a family
    /// exists both bundled and installed on Windows, merges weights from both
    /// (preferring bundled faces for matching weights) so extra system weights
    /// remain available.
    fn load(&self, family: &str) -> Option<Vec<Weight>> {
        let bundled = self.bundled.as_ref().and_then(|collection| load_from(collection, family));
        let system = load_from(&self.collection, family);
        match (bundled, system) {
            (Some(mut weights), Some(sys)) => {
                for w in sys {
                    if !weights.iter().any(|existing| existing.weight == w.weight) {
                        weights.push(w);
                    }
                }
                weights.sort_by_key(|w| w.weight);
                Some(weights)
            }
            (Some(weights), None) | (None, Some(weights)) => Some(weights),
            (None, None) => None,
        }
    }

    /// What `f` makes of `family`'s weights, when it is available.
    fn with_weights<T>(&self, family: &str, f: impl FnOnce(&[Weight]) -> T) -> Option<T> {
        let mut families = self.families.lock().unwrap_or_else(|e| e.into_inner());
        families.entry(family.to_string()).or_insert_with(|| self.load(family)).as_deref().map(f)
    }

    /// The weight of `face`'s family that draws it (see [`weight_for`]).
    fn font(&self, face: &Face) -> Option<IDWriteFont> {
        self.with_weights(&face.family, |weights| {
            let have: Vec<u16> = weights.iter().map(|w| w.weight).collect();
            weight_for(&have, face.weight).map(|i| weights[i].font.clone())
        })
        .flatten()
    }

    /// Whether `family` is available (bundled or installed in Windows).
    pub fn has_family(&self, family: &str) -> bool {
        self.with_weights(family, |_| ()).is_some()
    }

    /// The weights `family` comes in, lightest first, each with its English
    /// name; none when it is not available.
    pub fn weights(&self, family: &str) -> Vec<(u16, String)> {
        self.with_weights(family, |weights| weights.iter().map(|w| (w.weight, w.name.clone())).collect()).unwrap_or_default()
    }

    /// `face` as it is drawn: in the weight of its family that draws it (see
    /// [`weight_for`]); None when the family is not available.
    pub fn drawn(&self, face: &Face) -> Option<Face> {
        let have: Vec<u16> = self.weights(&face.family).into_iter().map(|(w, _)| w).collect();
        drawn_in(&have, face)
    }

    /// Bundled and installed families that have every character of `text`, as
    /// (English name, name in `language`), sorted by the latter.
    pub fn families_with(&self, text: &str, language: Language) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for collection in self.bundled.iter().chain(std::iter::once(&self.collection)) {
            collect_families_with(collection, text, language, &mut seen, &mut out);
        }
        out.sort_by(|a, b| a.1.cmp(&b.1));
        out
    }

    /// The face that draws `scalar`: `face` when its family has it, else the
    /// first fallback family for `language` that does, in the same weight.
    pub fn face_for_language(&self, face: &Face, scalar: u32, language: Language) -> Option<Face> {
        std::iter::once(face.clone())
            .chain(fallback(language).map(|family| Face::new(family, face.weight)))
            .find(|f| self.font(f).is_some_and(|font| unsafe { font.HasCharacter(scalar).is_ok_and(|has| has.as_bool()) }))
    }

    /// The face that draws `scalar`: `face` when its family has it, else the
    /// first fallback family for the player language that does, in the same
    /// weight.
    pub fn face_for(&self, face: &Face, scalar: u32) -> Option<Face> {
        self.face_for_language(face, scalar, crate::base::lang::player())
    }

    /// How far `face`'s lines reach above and below the baseline, in ems.
    pub fn line_metrics(&self, face: &Face) -> Option<(f32, f32)> {
        let metrics = self.metrics(face)?;
        let em = metrics.designUnitsPerEm as f32;
        (em > 0.0 && (metrics.ascent as u32 + metrics.descent as u32) > 0).then(|| (metrics.ascent as f32 / em, metrics.descent as f32 / em))
    }

    fn metrics(&self, face: &Face) -> Option<DWRITE_FONT_METRICS> {
        let font = self.font(face)?;
        let mut metrics = DWRITE_FONT_METRICS::default();
        unsafe { font.GetMetrics(&mut metrics) };
        Some(metrics)
    }

    /// Draws `scalar` in `face` at an em size of `em` pixels.
    pub fn rasterize(&self, face: &Face, scalar: u32, em: f32) -> Result<Bitmap> {
        let font = self.font(face).ok_or_else(|| format!("no font family {:?}", face.family))?;
        unsafe {
            let face = font.CreateFontFace().map_err(|e| format!("font face: {e}"))?;
            let mut index = 0u16;
            face.GetGlyphIndices(&scalar, 1, &mut index).map_err(|e| format!("glyph index: {e}"))?;
            let mut design = DWRITE_FONT_METRICS::default();
            face.GetMetrics(&mut design);
            if design.designUnitsPerEm == 0 {
                return Err("font has zero designUnitsPerEm".into());
            }
            let mut metrics = DWRITE_GLYPH_METRICS::default();
            face.GetDesignGlyphMetrics(&index, 1, &mut metrics, false).map_err(|e| format!("glyph metrics: {e}"))?;
            let advance = metrics.advanceWidth as f32 * em / design.designUnitsPerEm as f32;
            let zero = 0.0f32;
            let run = DWRITE_GLYPH_RUN {
                fontFace: std::mem::ManuallyDrop::new(Some(face.clone())),
                fontEmSize: em,
                glyphCount: 1,
                glyphIndices: &index,
                glyphAdvances: &zero,
                glyphOffsets: std::ptr::null(),
                isSideways: false.into(),
                bidiLevel: 0,
            };
            let analysis = self.factory.CreateGlyphRunAnalysis(
                &run,
                None,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                DWRITE_MEASURING_MODE_NATURAL,
                DWRITE_GRID_FIT_MODE_DEFAULT,
                DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                0.0,
                0.0,
            );
            drop(std::mem::ManuallyDrop::into_inner(run.fontFace));
            let analysis = analysis.map_err(|e| format!("glyph run analysis: {e}"))?;
            let bounds = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1).map_err(|e| format!("texture bounds: {e}"))?;
            let (width, height) = ((bounds.right - bounds.left).max(0) as u32, (bounds.bottom - bounds.top).max(0) as u32);
            let mut alpha = vec![0u8; (width * height) as usize];
            if !alpha.is_empty() {
                analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut alpha).map_err(|e| format!("alpha texture: {e}"))?;
            }
            Ok(Bitmap { width, height, left: bounds.left, top: bounds.top, advance, alpha })
        }
    }
}

/// For tests: whether this machine has a font that draws Chinese. Some
/// Windows images, a build server's among them, have none, and the tests that
/// draw Chinese then have nothing to draw with; it says so.
#[cfg(test)]
pub(crate) fn chinese_installed() -> bool {
    let found = SystemFonts::new().is_ok_and(|fonts| !fonts.families_with("永", Language::English).is_empty());
    if !found {
        eprintln!("no installed font draws Chinese; skipped");
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_language_falls_back_to_its_own_fonts_first() {
        let order = |language| fallback(language).collect::<Vec<_>>();
        assert_eq!(order(Language::English)[..2], ["Segoe UI", "Microsoft YaHei"]);
        assert_eq!(order(Language::SimpChinese)[..2], ["Microsoft YaHei", "SimSun"]);
        assert_eq!(order(Language::Japanese)[..3], ["Yu Gothic", "Meiryo", "Source Han Serif JP"]);
        assert_eq!(order(Language::Korean)[..2], ["Malgun Gothic", "Godo M"]);
        // Every family once, whatever the language.
        for language in Language::ALL {
            let mut families = order(language);
            families.sort();
            families.dedup();
            assert_eq!(families.len(), order(Language::English).len(), "{language:?}");
        }
    }

    #[test]
    fn draws_a_chinese_character_with_grey_edges() {
        if !chinese_installed() {
            return;
        }
        let fonts = SystemFonts::new().unwrap();
        // Diagonal and curved strokes, so the edges are partly covered.
        let face = fonts.face_for(&Face::regular("Microsoft YaHei"), '永' as u32).unwrap();
        let glyph = fonts.rasterize(&face, '永' as u32, 18.0).unwrap();
        assert!(glyph.width > 8 && glyph.width <= 20 && glyph.height > 8 && glyph.height <= 22, "{glyph:?}");
        assert!(glyph.top < 0, "the glyph sits above the baseline: {}", glyph.top);
        assert!((15.0..=20.0).contains(&glyph.advance), "{}", glyph.advance);
        let levels: std::collections::BTreeSet<u8> = glyph.alpha.iter().copied().collect();
        assert!(levels.len() > 8, "anti-aliased, not two-level: {levels:?}");
    }

    #[test]
    fn grey_edges_run_down_as_well_as_across() {
        if !chinese_installed() {
            return;
        }
        let fonts = SystemFonts::new().unwrap();
        // A horizontal stroke: anti-aliased across only, it is one row of
        // solid ink.
        let face = fonts.face_for(&Face::regular("Microsoft YaHei"), '一' as u32).unwrap();
        let glyph = fonts.rasterize(&face, '一' as u32, 20.1).unwrap();
        let middle: Vec<u8> = (0..glyph.height).map(|y| glyph.alpha[(y * glyph.width + glyph.width / 2) as usize]).collect();
        assert!(middle.iter().any(|a| (32..224).contains(a)), "{middle:?}");
    }

    #[test]
    fn falls_back_for_a_character_the_family_lacks() {
        if !chinese_installed() {
            return;
        }
        let fonts = SystemFonts::new().unwrap();
        // Arial has no ideographs; the family that draws them is asked for
        // the same weight.
        let face = fonts.face_for(&Face::new("Arial", 700), '中' as u32).unwrap();
        assert_ne!(face.family, "Arial");
        assert_eq!(face.weight, 700);
        assert!(!fonts.has_family("No Such Family Anywhere"));
        assert!(fonts.weights("No Such Family Anywhere").is_empty());
        assert_eq!(fonts.drawn(&Face::regular("No Such Family Anywhere")), None);
    }

    /// How much ink `scalar` takes, drawn in `face`.
    fn ink(fonts: &SystemFonts, face: &Face, scalar: char) -> u32 {
        fonts.rasterize(face, scalar as u32, 24.0).unwrap().alpha.iter().map(|&a| a as u32).sum()
    }

    #[test]
    fn draws_the_weights_a_family_comes_in() {
        let fonts = SystemFonts::new().unwrap();
        if !fonts.has_family("Microsoft YaHei") {
            eprintln!("Microsoft YaHei is not installed; skipped");
            return;
        }
        let weights = fonts.weights("Microsoft YaHei");
        let names: Vec<&str> = weights.iter().map(|(_, name)| name.as_str()).collect();
        assert!(names.contains(&"Regular") && names.contains(&"Bold"), "{weights:?}");
        assert!(weights.windows(2).all(|w| w[0].0 < w[1].0), "lightest first: {weights:?}");
        let (regular, bold) = (ink(&fonts, &Face::regular("Microsoft YaHei"), '永'), ink(&fonts, &Face::new("Microsoft YaHei", 700), '永'));
        assert!(bold > regular * 6 / 5, "bold {bold}, regular {regular}");
        // It has no SemiBold: that draws as Regular, the weight below.
        assert_eq!(fonts.drawn(&Face::new("Microsoft YaHei", 600)), Some(Face::regular("Microsoft YaHei")));
        assert_eq!(ink(&fonts, &Face::new("Microsoft YaHei", 600), '永'), regular);
    }

    #[test]
    fn a_weight_a_family_lacks_draws_in_the_one_below() {
        let have = [290, 400, 700];
        assert_eq!(weight_for(&have, 400), Some(1));
        assert_eq!(weight_for(&have, 600), Some(1));
        assert_eq!(weight_for(&have, 900), Some(2));
        assert_eq!(weight_for(&have, 300), Some(0));
        // Nothing lighter: the lightest.
        assert_eq!(weight_for(&have, 100), Some(0));
        assert_eq!(weight_for(&[500, 700], 400), Some(0));
        assert_eq!(weight_for(&[], 400), None);
    }

    #[test]
    fn a_weight_without_an_english_name_takes_the_nearest_standard_one() {
        assert_eq!(weight_name(400), "Regular");
        assert_eq!(weight_name(290), "Light");
        assert_eq!(weight_name(350), "SemiLight");
        assert_eq!(weight_name(999), "ExtraBlack");
        assert_eq!(weight_bucket(290), 300);
        assert_eq!(weight_key(100), "EU4HARMONY_WEIGHT_100");
        assert_eq!(weight_key(350), "EU4HARMONY_WEIGHT_350");
        assert_eq!(weight_key(400), "EU4HARMONY_WEIGHT_400");
        assert_eq!(weight_key(700), "EU4HARMONY_WEIGHT_700");
        assert_eq!(weight_key(999), "EU4HARMONY_WEIGHT_950");
        assert_eq!(Face::new("KaiTi", 700).to_string(), "\"KaiTi\" 700");
    }

    #[test]
    fn loads_the_three_bundled_chinese_fonts_and_deduplicates_them() {
        use crate::base::settings::{default_face, Role};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("fonts");
        let fonts = SystemFonts::open(Some(&dir), false).unwrap();
        let bundled = fonts.bundled.as_ref().expect("bundled font collection loaded from repo fonts/");
        let expected = [
            (Role::Body, "HarmonySerifSC-Body", "HarmonySerifSC-Body"),
            (Role::Heading, "HarmonySerifSC-Heading", "HarmonySerifSC-Heading"),
            (Role::Map, "FZShengShiKaiShuS-EB-GB", "方正盛世楷书简体_大"),
        ];
        let mut bundled_families = Vec::new();
        let mut seen = HashSet::new();
        collect_families_with(bundled, Language::SimpChinese.native_name(), Language::SimpChinese, &mut seen, &mut bundled_families);
        for (role, english, chinese) in expected {
            assert!(load_from(bundled, english).is_some(), "{english} is loaded in the bundled collection");
            assert!(bundled_families.contains(&(english.to_string(), chinese.to_string())), "{english} ({chinese}) missing from {bundled_families:?}");
            assert_eq!(default_face(Language::SimpChinese, role, |f| fonts.has_family(f)), Face::regular(english));
            let glyph = fonts.rasterize(&Face::regular(english), '永' as u32, 20.0).unwrap();
            assert!(glyph.width > 8 && glyph.height > 8 && glyph.alpha.iter().any(|&a| a > 0), "{english}: {glyph:?}");
        }
        // Combined family listing offers each bundled family once even when Windows also has it installed.
        let offered = fonts.families_with(Language::SimpChinese.native_name(), Language::SimpChinese);
        for (_, english, chinese) in expected {
            assert_eq!(offered.iter().filter(|(e, _)| e == english).count(), 1, "{english} appears once");
            assert!(offered.contains(&(english.to_string(), chinese.to_string())), "{english} shown as {chinese}");
        }

        // Bundled Japanese (Source Han Serif JP, Regular + SemiBold) and Korean (Godo M / Godo B) defaults.
        assert_eq!(default_face(Language::Japanese, Role::Body, |f| fonts.has_family(f)), Face::new("Source Han Serif JP", 400));
        assert_eq!(default_face(Language::Japanese, Role::Heading, |f| fonts.has_family(f)), Face::new("Source Han Serif JP", 600));
        assert_eq!(default_face(Language::Japanese, Role::Map, |f| fonts.has_family(f)), Face::new("Source Han Serif JP", 600));
        let jp_weights: Vec<u16> = fonts.weights("Source Han Serif JP").into_iter().map(|(w, _)| w).collect();
        assert!(jp_weights.contains(&400) && jp_weights.contains(&600), "Source Han Serif JP weights: {jp_weights:?}");
        let jp_offered = fonts.families_with(Language::Japanese.native_name(), Language::Japanese);
        assert!(jp_offered.iter().any(|(e, _)| e == "Source Han Serif JP"), "Source Han Serif JP missing from {jp_offered:?}");

        assert_eq!(default_face(Language::Korean, Role::Body, |f| fonts.has_family(f)), Face::regular("Godo M"));
        assert_eq!(default_face(Language::Korean, Role::Heading, |f| fonts.has_family(f)), Face::regular("Godo B"));
        assert_eq!(default_face(Language::Korean, Role::Map, |f| fonts.has_family(f)), Face::regular("Godo B"));
        let ko_offered = fonts.families_with(Language::Korean.native_name(), Language::Korean);
        assert!(ko_offered.iter().any(|(e, _)| e == "Godo M") && ko_offered.iter().any(|(e, _)| e == "Godo B"), "Godo missing from {ko_offered:?}");
    }

    #[test]
    fn missing_empty_or_corrupt_bundled_fonts_do_not_break_system_fonts() {
        let scratch = std::env::temp_dir().join(format!("eu4h-bundled-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        // Missing directory: no bundled collection, system fonts still work.
        let missing = SystemFonts::open(Some(&scratch), false).unwrap();
        assert!(missing.bundled.is_none());
        // Empty directory: no bundled collection.
        std::fs::create_dir_all(&scratch).unwrap();
        assert!(SystemFonts::open(Some(&scratch), false).unwrap().bundled.is_none());
        // Corrupt file alone: skipped without failing SystemFonts::open.
        std::fs::write(scratch.join("broken.ttf"), b"not a font").unwrap();
        assert!(SystemFonts::open(Some(&scratch), false).unwrap().bundled.is_none());
        // Corrupt file beside a real bundled font: the valid font still loads.
        let real = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("fonts").join("simp_chinese_default_body.ttf");
        std::fs::copy(&real, scratch.join("simp_chinese_default_body.ttf")).unwrap();
        let mixed = SystemFonts::open(Some(&scratch), false).unwrap();
        let bundled = mixed.bundled.as_ref().expect("valid font loads beside a corrupt one");
        assert!(load_from(bundled, "HarmonySerifSC-Body").is_some());
        drop(mixed);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn the_default_for_latin_headings_is_a_weight_segoe_ui_has() {
        use crate::base::settings::{default_face, Role};
        let Ok(fonts) = SystemFonts::new() else { return };
        if !fonts.has_family("Segoe UI") {
            eprintln!("Segoe UI is not installed; skipped");
            return;
        }
        let heading = default_face(Language::Polish, Role::Heading, |f| fonts.has_family(f));
        assert_eq!(fonts.drawn(&heading), Some(heading));
    }
}
