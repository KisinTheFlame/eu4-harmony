//! Country reads stop here. The owning thread computes native flag predicates
//! with a complete world, including the related country's own government.
//! No country, province, texture or color pointer survives capture.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Country, CountryManager, Province, World};
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_world::flags::ReadShieldColor;
use eu4_harmony_core_world::flags::{
    ShieldFlagColor, ALTERNATE, COLOR_INDICES, FORCE_CUSTOM, GOVERNMENT_FLAG, GOVERNMENT_STATE, PALETTE, RELATED, SPECIAL_FLAG, TOTAL_TAGS, USUAL,
    WORLD_OPTIONS,
};
use eu4_harmony_core_world::Tag;

#[cfg(test)]
#[path = "tests.rs"]
pub(super) mod tests;

const BUCKETS: usize = 64;
const BUCKET: usize = 0x18;
const TAGS: usize = 0x148;
const COUNT: usize = 0x154;
const MAX_COUNTRIES: usize = i16::MAX as usize + 1;
const MISSING: Tag = Tag(0x002d_2d2d);
const ENTITY_COLORS: GameFunction<2> = GameFunction::at(0x375880);
const THIRD_COLOR: usize = 0x2630;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(ENTITY_COLORS, "48 89 5c 24 10 48 89 6c 24 18 57 48 83 ec 30", "country colors for a map entity"),
        Point::keep(0x3758b9, "48 8d 83 d0 25 00 00 0f 10 40 10", "first country color").uses(&[0x25d0, 0x10]),
        Point::keep(0x3758e6, "48 8d 83 f8 25 00 00 0f 10 40 10 0f 11 45 10 0f 10 8b 30 26 00 00", "second and third country colors").uses(&[
            0x25f8,
            0x10,
            THIRD_COLOR,
        ]),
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
        let ShieldFlagColor { kind, rgba, white } = ShieldFlagColor::read(m, addr)?;
        Ok(Self { kind, rgba, white, ..Default::default() })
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
    fn has_colors(m: &Memory, record: usize, count: usize) -> Result<bool> {
        let first = m.ptr(record + COLOR_INDICES)?;
        let end = m.ptr(record + COLOR_INDICES + 8)?;
        Ok(first != 0 && end.saturating_sub(first) >= count * size_of::<u32>())
    }

    fn read(m: &Memory, record: usize) -> Result<Option<Self>> {
        // Unused tag slots can have no design. Never ask the native
        // palette helper for an element past the end of an empty vector.
        if !Self::has_colors(m, record, 3)? {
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
    base: [[u32; 4]; 3],
    modes: Modes,
    pattern: Option<usize>,
    related: Option<Tag>,
    colonial_parent: Option<Tag>,
    tint: Option<Color>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Texture {
    Atlas(usize),
    Custom(u32),
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::drawing) struct EntityDesign {
    pub(super) colors: [[u32; 4]; 3],
    pub(super) tint: [u32; 4],
    pub(super) texture: Texture,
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
pub(in crate::drawing) struct Values {
    tag_count: i32,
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
    pub(super) fn variable_bytes(&self) -> usize {
        size_of::<Self>()
            + self.entries.capacity() * size_of::<Entry>()
            + self.patterns.capacity() * size_of::<Pattern>()
            + self.tags.capacity() * size_of::<u64>()
            + self.buckets.capacity() * size_of::<usize>()
    }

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
        // it once for the entire capture, and only in a live session.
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
        if tag.kind() == 1 {
            entry.colonial_parent = Some(Tag(m.u64(addr + RELATED)?));
            // 0x375d90 checks the canonical country's relation but takes
            // the source tag and the capital from the original country.
            if let Some(Some(canonical)) = countries.get(tag.index() as usize) {
                if !forced && Tag(m.u64(canonical.addr() + RELATED)?).valid() {
                    entry.related = entry.colonial_parent;
                }
            }
            // A colony with its own design can still take the capital
            // tint when its parent uses the government design.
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
        // 0x109a4ba tests the indexed country's modes. 0x109a576 separately
        // checks the original relation's valid byte before reading its design.
        if modes.custom(true, false) || entry.related.is_some_and(|parent| !parent.valid()) {
            if let Some(pattern) = Pattern::read(m, addr + if government { ALTERNATE } else { USUAL })? {
                entry.pattern = Some(self.patterns.len());
                self.patterns.push(pattern);
            }
        }
        // The native government path reads two unchecked color indices.
        // Unused countries can have an empty palette.
        if government && entry.pattern.is_none() && !Pattern::has_colors(m, addr + ALTERNATE, 2)? {
            entry.base = [ShieldFlagColor::DEFAULT.rgba; 3];
            for (i, bits) in entry.base[2].iter_mut().enumerate() {
                *bits = m.u32(addr + THIRD_COLOR + i * 4)?;
            }
        } else {
            ENTITY_COLORS.call(m, [addr, entry.base.as_mut_ptr() as usize])?;
        }
        Ok(entry)
    }

    pub(super) fn capture(&mut self, m: &Memory, idler: usize) -> Result<()> {
        let world = World::current(m)?.ok_or("missing flag world")?;
        if world.map_manager(m)?.map(|v| v.addr()) != Some(idler) {
            return Err("flag world changed during capture".into());
        }
        let manager = CountryManager::current(m)?.ok_or("missing flag countries")?;
        let tag_count = m.i32(manager.addr() + TOTAL_TAGS)?;
        let countries = manager.countries(m, MAX_COUNTRIES)?;
        if countries.is_empty() {
            *self = Self { tag_count, ..Self::default() };
            return Ok(());
        }
        if m.ptr(world.addr() + WORLD_OPTIONS)? == 0 {
            return Err("missing flag world options".into());
        }
        self.tag_count = tag_count;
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

    pub(super) fn tag_count(&self) -> i32 {
        self.tag_count
    }

    pub(super) fn find_tag(&self, text: [u8; 3]) -> Option<Tag> {
        let i = bucket(text)?;
        let ends = self.buckets.get(i..=i + 1)?;
        self.tags[ends[0]..ends[1]].iter().copied().map(Tag).find(|tag| tag.letters() == text)
    }

    pub(super) fn lookup(&self, text: [u8; 3]) -> Tag {
        self.find_tag(text).unwrap_or(MISSING)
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

    pub(in crate::drawing) fn entity(&self, tag: Tag) -> Option<EntityDesign> {
        if !tag.valid() {
            return None;
        }
        let entry = |tag: Tag| self.entries.get(tag.index() as usize);
        let original = entry(tag)?;
        let display = original.related.unwrap_or(tag);
        let source = entry(display)?;
        let mut colors = original.base;
        let mut tint = [0; 4];
        if original.related.is_some() {
            // The colony keeps its third color on the ordinary atlas.
            colors[..2].copy_from_slice(&source.base[..2]);
            tint = original.tint.map_or(tint, |color| color.rgba);
        }
        let texture = if let Some(pattern) = self.pattern(display, true, false) {
            colors = pattern.colors.map(|color| color.rgba);
            if tag.kind() == 1 && original.colonial_parent.and_then(entry).is_some_and(|parent| parent.modes.government) {
                tint = original.tint.map_or(tint, |color| color.rgba);
            }
            Texture::Custom(pattern.texture)
        } else {
            Texture::Atlas(display.index() as usize)
        };
        Some(EntityDesign { colors, tint, texture })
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
            tint: if related.is_some() && tag.kind() != 0 { self.tint(tag) } else { None },
        }
    }
}
