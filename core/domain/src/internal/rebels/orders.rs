use super::*;
use crate::ProvinceId;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub faction: u64,
    pub seed: u32,
    pub kind: Kind,
    pub province: Option<ProvinceId>,
    pub owner: Tag,
    pub confirmed_amount: i32,
}

impl Order {
    pub fn uses_country_message_dialog(&self) -> bool {
        matches!(self.kind, Kind::HarshTreatment | Kind::ProvokeRevolt)
    }
}
