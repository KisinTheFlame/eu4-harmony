use super::*;
use crate::alerts::TradeNodeId;
use crate::mechanics::Window;
use crate::ProvinceId;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Request {
    Building(ProvinceId),
    Merchant { province: ProvinceId, page: Option<u8> },
    Country(u8),
    Empire,
    Papacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Camera { select: Option<ProvinceId>, position: finder::Destination },
    Open { trade: Option<TradeNodeId>, page: Option<u8> },
    Window(Window),
    None,
}
