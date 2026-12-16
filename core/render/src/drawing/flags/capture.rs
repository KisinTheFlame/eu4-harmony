//! Country reads stop here. The owning thread computes native flag predicates
//! with a complete world, including the related country's own government.
//! No country, province, texture or color pointer survives capture.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{
    campaign::{globals::WORLD, Tag},
    Country, CountryManager, Province, World,
};
use eu4_harmony_core_native::points::{GameFunction, Point};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

const GOVERNMENT_FLAG: GameFunction<1> = GameFunction::at(0x3c8bd0);
const SPECIAL_FLAG: GameFunction<1> = GameFunction::at(0x3e6c50);
const PALETTE: GameFunction<2> = GameFunction::at(0x452020);
const GOVERNMENT_STATE: usize = 0x1420;
const WORLD_OPTIONS: usize = 0x2150;
const RELATED: usize = 0xbc0;
const FORCE_CUSTOM: usize = 0x2648;
const USUAL: usize = 0x2560;
const ALTERNATE: usize = 0x2598;
const COLOR_INDICES: usize = 0x20;
const BUCKETS: usize = 64;
const BUCKET: usize = 0x18;
const TAGS: usize = 0x148;
const COUNT: usize = 0x154;
const MAX_COUNTRIES: usize = i16::MAX as usize + 1;
const MISSING: Tag = Tag(0x002d_2d2d);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(GOVERNMENT_FLAG, "40 53 48 83 ec 20 48 8b 99 20 14 00 00", "government flag variant").uses(&[GOVERNMENT_STATE]),
        Point::keep(SPECIAL_FLAG, "80 b9 70 28 00 00 00 74 09 83 b9 60 26 00 00 00 7f 4c", "custom country flag predicate"),
        Point::keep(0x3e6c62, "48 8b 05 0f 92 f5 01 48 8b 90 50 21 00 00 83 7a 40 00", "world setting in flag selection").uses(&[WORLD, WORLD_OPTIONS]),
        Point::keep(PALETTE, "48 89 5c 24 10 48 89 6c 24 18 48 89 7c 24 20 41 56 48 83 ec 20", "resolve a custom flag palette color"),
        Point::keep(0x452061, "48 8b 45 20 48 89 74 24 30 48 8b 35 97 b8 ee 01 8b 1c 98", "flag color indices").uses(&[COLOR_INDICES]),
        Point::keep(0x2861a4, "25 3f 00 00 80", "country tag hash mask"),
        Point::keep(0x2861bb, "48 8d 0c 40 4d 8d 3c ca 4d 63 b7 54 01 00 00", "country tag bucket count").uses(&[COUNT]),
        Point::keep(0x2861d1, "49 8b 87 48 01 00 00 41 b8 03 00 00 00 48 8b 0c d8", "case sensitive three-byte tag search").uses(&[TAGS]),
        Point::keep(0x109a465, "48 8b 4e 20", "original country tag for inline flags").uses(&[Country::TAG]),
        Point::keep(
            0x109a48a,
            "44 38 b9 c7 0b 00 00 74 71 80 fa 01 75 6c 44 38 be 48 26 00 00 75 63 48 8b 9e c0 0b 00 00",
            "conditional switch to related country",
        )
        .uses(&[RELATED + 7, FORCE_CUSTOM, RELATED]),
        Point::keep(0x109a4fa, "44 0f b6 bd c7 01 00 00", "retain the validity of the original country's related tag"),
        Point::keep(0x109a5a6, "45 84 ff 74 1c", "choose the alternate pattern source"),
        Point::keep(0x109a5f7, "45 84 ff 74 1c", "choose the usual pattern source"),
        Point::keep(
            0x109a61b,
            "8b 82 68 25 00 00 89 44 24 68 8b 82 70 25 00 00 89 44 24 70 8b 82 74 25 00 00 89 44 24 74 8b 82 78 25 00 00 48 81 c2 80 25 00 00",
            "custom flag texture and emblem identifiers",
        )
        .uses(&[USUAL + 0x14, USUAL + 0x18, USUAL + COLOR_INDICES]),
        Point::keep(0x109a646, "89 44 24 78 48 8d 45 80 48 3b c2 74 10 4c 8b 42 08 48 8b 12 48 8d 4d 80", "copy the emblem and color vector"),
        Point::keep(
            0x109aa24,
            "f3 0f 11 85 a0 00 00 00 48 8b 86 b0 14 00 00 48 8b 88 a0 08 00 00 48 8b 41 10 0f 10 40 38 0f 11 44 24 40 0f 11 85 90 00 00 00",
            "colonial capital, region and original tint",
        )
        .uses(&[Country::CAPITAL, Province::COLONIAL_REGION, 0x10, 0x38]),
        Point::keep(0x10b5252, "ba 98 25 00 00 84 c0 b9 60 25 00 00 0f 45 ca ba 02 00 00 00", "choose either custom flag record").uses(&[ALTERNATE, USUAL]),
        Point::keep(
            0x10b52e5,
            "41 8b 46 08 89 87 58 02 00 00 41 0f 10 46 10 0f 11 87 60 02 00 00 41 0f b6 46 20 88 87 70 02 00 00",
            "copy a complete flag color to a shield",
        )
        .uses(&[8, 0x10, 0x20]),
    ]
}

// The shield setter consumes the color's type, RGBA bits and last byte.
// Its native copies never read a vtable or any padding.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Color {
    reserved: u64,
    kind: u32,
    padding: u32,
    pub(super) rgba: [u32; 4],
    white: u8,
}

impl Color {
    fn read(m: &Memory, addr: usize) -> Result<Self> {
        let mut color = Self { kind: m.u32(addr + 8)?, white: m.u8(addr + 0x20)?, ..Default::default() };
        for (i, bits) in color.rgba.iter_mut().enumerate() {
            *bits = m.u32(addr + 0x10 + i * 4)?;
        }
        Ok(color)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Pattern {
    reserved: [u32; 5],
    pub(super) texture: u32,
    pub(super) emblem: u32,
    pub(super) colors: [Color; 3],
}

const _: () = {
    assert!(std::mem::offset_of!(Color, kind) == 8);
    assert!(std::mem::offset_of!(Color, rgba) == 0x10);
    assert!(std::mem::offset_of!(Color, white) == 0x20);
    assert!(std::mem::offset_of!(Pattern, texture) == 0x14);
    assert!(std::mem::offset_of!(Pattern, emblem) == 0x18);
};

impl Pattern {
    fn read(m: &Memory, record: usize) -> Result<Option<Self>> {
        // Unused tag slots can have no design. Never ask the native
        // palette helper for an element past the end of an empty vector.
        let first = m.ptr(record + COLOR_INDICES)?;
        let end = m.ptr(record + COLOR_INDICES + 8)?;
        if first == 0 || end.saturating_sub(first) < 3 * size_of::<u32>() {
            return Ok(None);
        }
        let mut colors = [Color::default(); 3];
        for (index, color) in colors.iter_mut().enumerate() {
            *color = Color::read(m, PALETTE.call(m, [record, index])?)?;
        }
        Ok(Some(Self { texture: m.u32(record + 0x14)?, emblem: m.u32(record + 0x18)?, colors, ..Default::default() }))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Modes {
    always: bool,
    government: bool,
    special: bool,
}

impl Modes {
    fn custom(self, allow_special: bool, suppress_government: bool) -> bool {
        self.always || (self.government && !suppress_government) || (self.special && allow_special)
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Entry {
    country: Tag,
    modes: Modes,
    pattern: Option<usize>,
    related: Option<Tag>,
    tint: Option<Color>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Inline<'a> {
    pub(super) tag: Tag,
    pub(super) atlas: usize,
    pub(super) pattern: Option<&'a Pattern>,
    pub(super) colonial: bool,
    pub(super) tint: Option<&'a Color>,
}

// Keep the original order in each of the game's 64 tag buckets. A tag
// can be absent, case-sensitive, or a different spelling of the same index.
#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Values {
    entries: Vec<Entry>,
    patterns: Vec<Pattern>,
    tags: Vec<u64>,
    buckets: Vec<usize>,
}

fn bucket(tag: [u8; 3]) -> Option<usize> {
    let n: i32 = tag.into_iter().map(|b| b.to_ascii_uppercase() as i8 as i32).sum();
    (n >= 0).then_some(n as usize & (BUCKETS - 1))
}

impl Values {
    fn read_tags(&mut self, m: &Memory, manager: CountryManager) -> Result<()> {
        self.tags.clear();
        self.buckets.clear();
        self.buckets.push(0);
        for i in 0..BUCKETS {
            let base = manager.addr() + i * BUCKET;
            let count = m.i32(base + COUNT)? as usize;
            let old = self.tags.len();
            if count > MAX_COUNTRIES * 2 - old {
                return Err("invalid flag tag bucket".into());
            }
            self.tags.resize(old + count, 0);
            if count != 0 {
                // Each entry is one packed u64. All bit patterns are valid.
                let bytes = unsafe { std::slice::from_raw_parts_mut(self.tags[old..].as_mut_ptr().cast(), count * 8) };
                m.read_into(m.ptr(base + TAGS)?, bytes)?;
            }
            self.buckets.push(old + count);
        }
        Ok(())
    }

    fn read_entry(&mut self, m: &Memory, countries: &[Option<Country>], country: Country, no_government: &mut Option<bool>) -> Result<Entry> {
        let tag = country.tag(m)?;
        let addr = country.addr();
        let forced = m.u8(addr + FORCE_CUSTOM)? != 0;
        // The no-government lookup has a shared native fallback. Consult
        // it once for the entire capture, and only in a live campaign.
        let missing = m.ptr(addr + GOVERNMENT_STATE)? == 0;
        let government = match (missing, *no_government) {
            (true, Some(value)) => value,
            _ => {
                let value = GOVERNMENT_FLAG.call(m, [addr])? as u8 != 0;
                if missing {
                    *no_government = Some(value);
                }
                value
            }
        };
        let always = matches!(tag.kind(), 2 | 6) || forced;
        let special = !always && SPECIAL_FLAG.call(m, [addr])? as u8 != 0;
        let modes = Modes { always, government, special };
        let mut entry = Entry { country: tag, modes, ..Default::default() };
        if tag.kind() == 1 && !forced {
            // 0x375d90 checks the canonical country's relation but takes
            // the source tag and the capital from the original country.
            if let Some(Some(canonical)) = countries.get(tag.index() as usize) {
                if Tag(m.u64(canonical.addr() + RELATED)?).valid() {
                    entry.related = Some(Tag(m.u64(addr + RELATED)?));
                    if let Some(capital) = country.capital(m)? {
                        let region = capital.colonial_region(m)?;
                        if region != 0 {
                            let definition = m.ptr(region + 0x10)?;
                            if definition != 0 {
                                entry.tint = Some(Color::read(m, definition + 0x28)?);
                            }
                        }
                    }
                }
            }
        }
        // 0x109a4ba tests the indexed country's modes. 0x109a576 separately
        // checks the original relation's valid byte before reading its design.
        if modes.custom(true, false) || entry.related.is_some_and(|parent| !parent.valid()) {
            if let Some(pattern) = Pattern::read(m, addr + if government { ALTERNATE } else { USUAL })? {
                entry.pattern = Some(self.patterns.len());
                self.patterns.push(pattern);
            }
        }
        Ok(entry)
    }

    pub(super) fn capture(&mut self, m: &Memory, idler: usize) -> Result<()> {
        let world = World::current(m)?.ok_or("missing flag world")?;
        if world.map_manager(m)?.map(|v| v.addr()) != Some(idler) || m.ptr(world.addr() + WORLD_OPTIONS)? == 0 {
            return Err("flag world changed during capture".into());
        }
        let manager = CountryManager::current(m)?.ok_or("missing flag countries")?;
        let countries = manager.countries(m, MAX_COUNTRIES)?;
        if countries.is_empty() {
            return Err("empty flag country table".into());
        }
        self.read_tags(m, manager)?;
        self.entries.clear();
        self.entries.reserve(countries.len());
        self.patterns.clear();
        let mut no_government = None;
        for &country in &countries {
            let entry = match country {
                Some(country) => self.read_entry(m, &countries, country, &mut no_government)?,
                None => Entry::default(),
            };
            self.entries.push(entry);
        }
        Ok(())
    }

    pub(super) fn lookup(&self, text: [u8; 3]) -> Tag {
        let Some(i) = bucket(text) else { return MISSING };
        let Some(ends) = self.buckets.get(i..=i + 1) else { return MISSING };
        self.tags[ends[0]..ends[1]].iter().copied().map(Tag).find(|tag| tag.letters() == text).unwrap_or(MISSING)
    }

    /// A missing lookup normally paints the placeholder at index zero.
    /// Never treat that as evidence for a local input operation. A custom
    /// design also needs a separate texture catalog and an emblem pass.
    pub(super) fn caption_atlas(&self, letters: [u8; 3]) -> Option<usize> {
        let country = |tag: Tag| {
            let entry = self.entries.get(tag.index() as usize)?;
            (tag.normal() && entry.country.normal()).then_some(entry)
        };
        let tag = self.lookup(letters);
        let source = country(tag)?;
        let display = country(source.related.unwrap_or(tag))?;
        if display.modes.custom(true, false) || (source.related.is_some() && tag.kind() != 0 && source.tint.is_none()) {
            return None;
        }
        Some(self.inline(tag).atlas)
    }

    pub(super) fn related(&self, tag: Tag) -> Option<Tag> {
        self.entries.get(tag.index() as usize)?.related
    }

    pub(super) fn tint(&self, tag: Tag) -> Option<&Color> {
        self.entries.get(tag.index() as usize)?.tint.as_ref()
    }

    pub(super) fn pattern(&self, tag: Tag, allow_special: bool, suppress_government: bool) -> Option<&Pattern> {
        let entry = self.entries.get(tag.index() as usize)?;
        if !entry.modes.custom(allow_special, suppress_government) {
            return None;
        }
        self.patterns.get(entry.pattern?)
    }

    pub(super) fn inline(&self, tag: Tag) -> Inline<'_> {
        let related = self.related(tag);
        let display = related.unwrap_or(tag);
        let atlas = display.index() as usize;
        let pattern = if related.is_some_and(|parent| !parent.valid()) {
            self.entries
                .get(atlas)
                .filter(|e| e.modes.custom(true, false))
                .and_then(|_| self.entries.get(tag.index() as usize))
                .and_then(|e| self.patterns.get(e.pattern?))
        } else {
            self.pattern(display, true, false)
        };
        Inline {
            tag,
            atlas: if atlas < self.entries.len() { atlas } else { 0 },
            pattern,
            colonial: related.is_some(),
            tint: if tag.kind() != 0 { self.tint(tag) } else { None },
        }
    }
}
