use crate::Tag;
use std::{
    cmp::Ordering,
    hash::{Hash, Hasher},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShieldFlagColor {
    pub kind: u32,
    pub rgba: [u32; 4],
    pub white: u8,
}

impl ShieldFlagColor {
    pub const DEFAULT: Self = Self { kind: 0x0000_0165, rgba: [0x3f80_0000; 4], white: 1 };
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
