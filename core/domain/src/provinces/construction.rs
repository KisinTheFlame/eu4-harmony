use super::*;
use crate::builders::Tab;
pub use plots::GridBuilding;
pub use plots::GridOverlay;
pub use plots::Plot;
pub use plots::PlotKind;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapProgressKind {
    Army,
    Navy,
    Construction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapProgressBar {
    pub slot: usize,
    pub kind: MapProgressKind,
    pub percent: u8,
}

pub struct MapConstruction {
    pub index: usize,
    pub tab: Tab,
    pub frame: i32,
    pub percent: u8,
    pub cancel: Option<Command>,
}

pub mod plots;
