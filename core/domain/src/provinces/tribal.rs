use super::*;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colony {
    pub settled: bool,
    pub progress: Option<u8>,
    pub home: Option<ProvinceId>,
    pub natives_icon: i32,
}
