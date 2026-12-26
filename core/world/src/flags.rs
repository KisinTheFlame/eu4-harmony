//! Resolve shield designs while the simulation owns the country table.
//! Only atlas indices, pattern identifiers and color values cross to drawing.
use crate::{fail, globals::WORLD, Country, CountryManager, GResult, NativeWorld, Status, Tag};
use eu4_harmony_core_native::{
    memory::Memory,
    points::{GameFunction, Point},
};
use std::{
    cmp::Ordering,
    hash::{Hash, Hasher},
};

pub const TOTAL_TAGS: usize = 0x100;
pub const GOVERNMENT_FLAG: GameFunction<1> = GameFunction::at(0x3c8bd0);
pub const SPECIAL_FLAG: GameFunction<1> = GameFunction::at(0x3e6c50);
pub const PALETTE: GameFunction<2> = GameFunction::at(0x452020);
pub const GOVERNMENT_STATE: usize = 0x1420;
pub const WORLD_OPTIONS: usize = 0x2150;
pub const RELATED: usize = 0xbc0;
pub const FORCE_CUSTOM: usize = 0x2648;
pub const USUAL: usize = 0x2560;
pub const ALTERNATE: usize = 0x2598;
pub const COLOR_INDICES: usize = 0x20;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(GOVERNMENT_FLAG, "40 53 48 83 ec 20 48 8b 99 20 14 00 00", "government flag variant").uses(&[GOVERNMENT_STATE]),
        Point::keep(SPECIAL_FLAG, "80 b9 70 28 00 00 00 74 09 83 b9 60 26 00 00 00 7f 4c", "custom country flag predicate"),
        Point::keep(0x3e6c62, "48 8b 05 0f 92 f5 01 48 8b 90 50 21 00 00 83 7a 40 00", "world setting in flag selection").uses(&[WORLD, WORLD_OPTIONS]),
        Point::keep(PALETTE, "48 89 5c 24 10 48 89 6c 24 18 48 89 7c 24 20 41 56 48 83 ec 20", "resolve a custom flag palette color"),
        Point::keep(0x452061, "48 8b 45 20 48 89 74 24 30 48 8b 35 97 b8 ee 01 8b 1c 98", "flag color indices").uses(&[COLOR_INDICES]),
        Point::keep(0x10b5252, "ba 98 25 00 00 84 c0 b9 60 25 00 00 0f 45 ca ba 02 00 00 00", "choose either custom flag record").uses(&[ALTERNATE, USUAL]),
        Point::keep(
            0x10b52e5,
            "41 8b 46 08 89 87 58 02 00 00 41 0f 10 46 10 0f 11 87 60 02 00 00 41 0f b6 46 20 88 87 70 02 00 00",
            "copy a complete flag color to a shield",
        )
        .uses(&[8, 0x10, 0x20]),
        Point::keep(0x13a947e, "8b 80 00 01 00 00 2b c7", "translate negative shield tag index from total country count").uses(&[TOTAL_TAGS]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShieldFlagColor {
    pub kind: u32,
    pub rgba: [u32; 4],
    pub white: u8,
}

impl ShieldFlagColor {
    pub const DEFAULT: Self = Self { kind: 0x0000_0165, rgba: [0x3f80_0000; 4], white: 1 };

    pub fn read(m: &Memory, addr: usize) -> eu4_harmony_core_base::Result<Self> {
        let mut rgba = [0; 4];
        for (i, bits) in rgba.iter_mut().enumerate() {
            *bits = m.u32(addr + 0x10 + i * 4)?;
        }
        Ok(Self { kind: m.u32(addr + 8)?, rgba, white: m.u8(addr + 0x20)? })
    }
}

impl Default for ShieldFlagColor {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShieldPatternTextureId(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShieldAtlasSlot(pub u32);

impl ShieldAtlasSlot {
    pub fn from_tag_index(idx: i16, total_tags: i32) -> Self {
        if idx >= 0 {
            Self(idx as u32)
        } else {
            Self((i64::from(total_tags) - i64::from(idx) - 1).max(0) as u32)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShieldVisualMode {
    StandardAtlas,
    CustomPattern { colors: [ShieldFlagColor; 3], emblem: i32, texture_id: ShieldPatternTextureId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShieldVisual {
    pub original_tag: Tag,
    pub displayed_tag_index: i16,
    pub original_atlas_slot: ShieldAtlasSlot,
    pub displayed_atlas_slot: ShieldAtlasSlot,
    pub colonial_tint: Option<ShieldFlagColor>,
    pub mode: ShieldVisualMode,
}

impl ShieldVisual {
    pub fn standard_atlas(tag: Tag, atlas_slot: ShieldAtlasSlot) -> Self {
        Self {
            original_tag: tag,
            displayed_tag_index: tag.index(),
            original_atlas_slot: atlas_slot,
            displayed_atlas_slot: atlas_slot,
            colonial_tint: None,
            mode: ShieldVisualMode::StandardAtlas,
        }
    }
    pub fn from_nonnegative_tag(tag: Tag) -> Option<Self> {
        u32::try_from(tag.index()).ok().map(|idx| Self::standard_atlas(tag, ShieldAtlasSlot(idx)))
    }
    fn key(&self) -> impl Ord + Hash + '_ {
        (self.original_tag.0, self.displayed_tag_index, self.original_atlas_slot, self.displayed_atlas_slot, &self.colonial_tint, &self.mode)
    }
}

impl Ord for ShieldVisual {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}
impl PartialOrd for ShieldVisual {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Hash for ShieldVisual {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key().hash(state)
    }
}

fn colonial_tint(m: &Memory, subject: Country) -> GResult<Option<ShieldFlagColor>> {
    let Some(capital) = subject.capital(m)? else { return Ok(None) };
    let region = capital.colonial_region(m)?;
    if region == 0 {
        return Ok(None);
    }
    let def = m.ptr(region + 0x10)?;
    if def == 0 {
        return Ok(None);
    }
    Ok(Some(ShieldFlagColor::read(m, def + 0x28)?))
}

fn shield_mode(m: &Memory, country: Country) -> GResult<ShieldVisualMode> {
    let addr = country.addr();
    let kind = country.tag(m)?.kind();
    let forced = m.u8(addr + FORCE_CUSTOM)? != 0;
    if !(matches!(kind, 2 | 6) || forced || GOVERNMENT_FLAG.call(m, [addr])? as u8 != 0 || SPECIAL_FLAG.call(m, [addr])? as u8 != 0) {
        return Ok(ShieldVisualMode::StandardAtlas);
    }
    let use_alt = GOVERNMENT_FLAG.call(m, [addr])? as u8 != 0;
    let record = addr + if use_alt { ALTERNATE } else { USUAL };
    let first = m.ptr(record + COLOR_INDICES)?;
    let end = m.ptr(record + COLOR_INDICES + 8)?;
    if first == 0 || end.saturating_sub(first) < 3 * size_of::<u32>() {
        return fail(Status::NotReady, "incomplete shield palette");
    }
    let mut colors = [ShieldFlagColor::DEFAULT; 3];
    for (index, color) in colors.iter_mut().enumerate() {
        *color = ShieldFlagColor::read(m, PALETTE.call(m, [record, index])?)?;
    }
    Ok(ShieldVisualMode::CustomPattern { colors, texture_id: ShieldPatternTextureId(m.u32(record + 0x14)?), emblem: m.i32(record + 0x18)? })
}

/// Resolve a scripted shield with special and government designs enabled.
/// The original country supplies the tint even when its overlord supplies the design.
pub fn resolve_shield_visual(m: &Memory, world: NativeWorld, tag: Tag) -> GResult<ShieldVisual> {
    let Some(manager) = CountryManager::current(m)? else { return fail(Status::NotInGame, "no country manager") };
    if m.ptr(world.addr() + WORLD_OPTIONS)? == 0 {
        return fail(Status::NotReady, "no world options");
    }
    let total_tags = m.i32(manager.addr() + TOTAL_TAGS)?;
    let Some(list) = manager.list(m)? else { return fail(Status::NotInGame, "no country table") };
    let count = manager.count(m)?;
    if !(0..=32767).contains(&count) {
        return fail(Status::NotReady, "invalid country count");
    }
    let lookup = |idx: i16| {
        if idx >= 0 && i32::from(idx) < count {
            list.get(m, idx as usize)
        } else {
            Ok(None)
        }
    };
    let mut visual = ShieldVisual::standard_atlas(tag, ShieldAtlasSlot::from_tag_index(tag.index(), total_tags));
    let Some(original) = lookup(tag.index())? else { return Ok(visual) };
    let stored = original.tag(m)?;
    let forced = m.u8(original.addr() + FORCE_CUSTOM)? != 0;
    let replace = if stored.kind() == 1 && !forced {
        match lookup(stored.index())? {
            Some(canonical) => Tag(m.u64(canonical.addr() + RELATED)?).valid(),
            None => false,
        }
    } else {
        false
    };
    if replace {
        let displayed = Tag(m.u64(original.addr() + RELATED)?);
        visual.displayed_tag_index = displayed.index();
        visual.displayed_atlas_slot = ShieldAtlasSlot::from_tag_index(displayed.index(), total_tags);
        visual.colonial_tint = colonial_tint(m, original)?;
    }
    if let Some(displayed) = lookup(visual.displayed_tag_index)? {
        visual.mode = shield_mode(m, displayed)?;
    }
    Ok(visual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{globals, Province};
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn government(_country: usize) -> usize {
        1
    }
    extern "C" fn palette(record: usize, index: usize) -> usize {
        record + 0x100 + index * 0x28
    }

    #[test]
    fn negative_indices_follow_the_total_tag_count_even_without_a_country() {
        let image = Image::new();
        let manager = Object::new(0x200).i32(TOTAL_TAGS, 120).points_to(CountryManager::LIST, Object::new(8)).i32(CountryManager::COUNT, 1);
        let world = Object::new(0x2200);
        image.u64(globals::COUNTRY_MANAGER, manager.at() as u64);
        let native = NativeWorld::from_addr(world.at()).unwrap();
        let resolve = |tag| resolve_shield_visual(image.memory(), native, tag);
        let tag = Tag(0x0100_fffd_0000_0000);
        assert_eq!(resolve(tag).unwrap_err().status, Status::NotReady);
        world.set(WORLD_OPTIONS, &world.at().to_le_bytes());
        assert_eq!(ShieldVisual::from_nonnegative_tag(tag), None);
        assert_eq!(resolve(tag).unwrap(), ShieldVisual::standard_atlas(tag, ShieldAtlasSlot(122)));
        assert_eq!(resolve(Tag(0)).unwrap(), ShieldVisual::standard_atlas(Tag(0), ShieldAtlasSlot(0)));
        assert_eq!(ShieldAtlasSlot::from_tag_index(-1, -10), ShieldAtlasSlot(0));
    }

    #[test]
    fn colonial_shield_combines_the_capital_tint_with_the_overlord_pattern() {
        let subject = Tag(0x0101_0001_0030_3043);
        let overlord = Tag(0x0102_0002_0041_5246);
        let definition = Object::new(0x58).u32(0x30, 4).u32(0x38, 40).u32(0x44, 43).u8(0x48, 1);
        let region = Object::new(0x20).points_to(0x10, definition);
        let capital = Object::new(0x900).points_to(Province::COLONIAL_REGION, region);
        let colony = Object::new(0x2700).u64(Country::TAG, subject.0).u64(RELATED, overlord.0).points_to(Country::CAPITAL, capital);
        let indices = [0u32, 1, 2];
        let first = indices.as_ptr() as u64;
        let parent = Object::new(0x2800)
            .u64(Country::TAG, overlord.0)
            .u32(ALTERNATE + 0x14, 17)
            .i32(ALTERNATE + 0x18, -1)
            .u64(ALTERNATE + COLOR_INDICES, first)
            .u64(ALTERNATE + COLOR_INDICES + 8, first + 8);
        let colors = std::array::from_fn(|i| {
            let addr = 0x100 + ALTERNATE + i * 0x28;
            let kind = i as u32 + 1;
            parent.set(addr + 8, &kind.to_le_bytes());
            parent.set(addr + 0x10, &(kind * 10).to_le_bytes());
            ShieldFlagColor { kind, rgba: [kind * 10, 0, 0, 0], white: 0 }
        });
        let table = Object::new(24).points_to(8, colony).u64(16, parent.at() as u64);
        let manager = Object::new(0x200).points_to(CountryManager::LIST, table).i32(CountryManager::COUNT, 3);
        let world = Object::new(0x2200).points_to(WORLD_OPTIONS, Object::new(0x48));
        let image = Image::new();
        image
            .u64(globals::COUNTRY_MANAGER, manager.at() as u64)
            .function(GOVERNMENT_FLAG.rva(), government as *const ())
            .function(PALETTE.rva(), palette as *const ());
        let resolve = || resolve_shield_visual(image.memory(), NativeWorld::from_addr(world.at()).unwrap(), subject);
        assert_eq!(resolve().unwrap_err().status, Status::NotReady);
        parent.set(ALTERNATE + COLOR_INDICES + 8, &(first + 12).to_le_bytes());
        assert_eq!(
            resolve().unwrap(),
            ShieldVisual {
                original_tag: subject,
                displayed_tag_index: 2,
                original_atlas_slot: ShieldAtlasSlot(1),
                displayed_atlas_slot: ShieldAtlasSlot(2),
                colonial_tint: Some(ShieldFlagColor { kind: 4, rgba: [40, 0, 0, 43], white: 1 }),
                mode: ShieldVisualMode::CustomPattern { colors, emblem: -1, texture_id: ShieldPatternTextureId(17) },
            }
        );
    }
}
