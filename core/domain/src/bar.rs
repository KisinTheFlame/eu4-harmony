use super::ProvinceId;
pub use super::PublishedTopbar;

/// An integer define in the game image. Only dependency points and test images need its RVA.
#[derive(Clone, Copy)]
pub struct IntDefine(usize);

impl IntDefine {
    pub const fn rva(self) -> usize {
        self.0
    }
}

pub const GOLDEN_ERA_YEARS: IntDefine = IntDefine(0x233e2d0);

pub const MIN_LIBERTY_DESIRE: IntDefine = IntDefine(0x233dda4);

pub const MAX_LIBERTY_DESIRE: IntDefine = IntDefine(0x233dbcc);

/// One entry per pool position. Only locatable envoys advance the match
/// count, but the final-position fallback and wrap use the full pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvoySlotTarget {
    Unlocatable,
    IdleCapital(Option<ProvinceId>),
    AssignedWithoutProvince,
    Province(ProvinceId),
}
