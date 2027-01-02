//! Immutable icon content. Widget names identify controls in the effective
//! template. Neither the controls nor the objects supplying their values
//! survive here as native addresses.
use crate::drawing::{
    publication::{MapUnitId, ProvinceId},
    routes,
};
use eu4_harmony_core_world::{
    domain::{alerts::TradeNodeId, builders::Tab, DomainCommand},
    Tag,
};
use std::ffi::CStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PoolId(pub u8);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IconKey {
    pub pool: PoolId,
    pub province: ProvinceId,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapPoint(pub [f32; 3]);
impl MapPoint {
    pub fn offset(self, x: f32, z: f32) -> Self {
        let [a, b, c] = self.0;
        Self([a + x, b, c + z])
    }
}
#[derive(Debug, PartialEq, Default)]
pub struct PublishedMapIcons {
    pub resets: std::sync::Arc<MarkerResets>,
    pub centers: Vec<Option<MapPoint>>,
    pub geometry: Vec<super::province::Province>,
    pub items: Vec<MapIcon>,
    pub armies: std::collections::HashMap<MapUnitId, ArmyPosition>,
    pub forts: Vec<Fort>,
}

// Publications can be skipped. Keep the latest reset per province so the
// GUI can retire every affected holder without retaining a history of frames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkerResets {
    pub serial: u64,
    latest: std::collections::HashMap<ProvinceId, u64>,
    previous: u64,
}

impl MarkerResets {
    pub fn push(&mut self, province: Option<ProvinceId>) {
        self.serial += 1;
        self.previous = province.and_then(|id| self.latest.insert(id, self.serial)).unwrap_or_default();
    }

    pub fn since(&self, province: ProvinceId, applied: u64) -> Option<u64> {
        let serial = *self.latest.get(&province)?;
        // A second reset finds no holder. Its pool purge still destroys
        // the window released on the first visit.
        let serial = if serial == self.serial && self.previous > applied { self.previous } else { serial };
        (serial > applied).then_some(serial)
    }
}

#[derive(Debug, PartialEq)]
pub struct ArmyPosition {
    pub return_province: Option<ProvinceId>,
}

#[derive(Debug, PartialEq)]
pub struct Fort {
    pub province: ProvinceId,
    pub anchor: MapPoint,
    pub visible: bool,
    pub with_army: bool,
    pub allied: bool,
    pub base: i32,
    pub in_range: bool,
    pub own_control: bool,
    pub origin: bool,
    pub shared: bool,
}
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Action {
    Unit(MapUnitId),
    Flagship(ProvinceId),
    Province(ProvinceId),
    Node(TradeNodeId),
    Order(Tag, Box<DomainCommand>),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Text(&'static CStr, Vec<u8>),
    LabelVisibility(&'static CStr, bool),
    SiegeProgress(Option<i32>),
    OwnGroup(&'static CStr, usize),
    Sprite(&'static CStr, Option<i32>),
    Progress(&'static CStr, Option<i32>),
    BarFrame(&'static CStr, Option<i32>),
    Shield(&'static CStr, Option<Tag>),
    Button(&'static CStr, Option<Action>),
    Tooltip(&'static CStr, Vec<u8>, Vec<u8>),
    Image(&'static CStr, Vec<u8>),
    Wind(i32),
    TradeModifiers { center: Option<Vec<u8>>, images: Vec<Vec<u8>> },
}
pub struct Sprite {
    pub name: &'static CStr,
    pub frame: Option<i32>,
}
impl Field {
    pub fn sprite_frame(&self, selected: usize) -> Option<Sprite> {
        match self {
            Self::OwnGroup(name, ordinal) => Some(Sprite { name, frame: Some(if *ordinal < selected { 5 } else { 1 }) }),
            Self::Sprite(name, frame) => Some(Sprite { name, frame: *frame }),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedLeader {
    pub unit: MapUnitId,
    pub stars: Option<i32>,
}

#[derive(Debug, PartialEq)]
pub struct MapIcon {
    pub key: IconKey,
    pub anchor: MapPoint,
    pub route: Option<routes::Bounds>,
    pub tab: Option<Tab>,
    pub units: Vec<MapUnitId>,
    pub selected_leader: Option<SelectedLeader>,
    pub fields: Vec<Field>,
}
impl MapIcon {
    pub fn new(pool: u8, province: ProvinceId, anchor: MapPoint) -> Self {
        Self { key: IconKey { pool: PoolId(pool), province, index: 0 }, anchor, route: None, tab: None, units: vec![], selected_leader: None, fields: vec![] }
    }
    pub fn text(&mut self, name: &'static CStr, text: impl AsRef<[u8]>) {
        self.fields.push(Field::Text(name, text.as_ref().to_vec()));
    }
    pub fn show_label(&mut self, name: &'static CStr, show: bool) {
        self.fields.push(Field::LabelVisibility(name, show));
    }
    pub fn sprite(&mut self, name: &'static CStr, frame: Option<i32>) {
        self.fields.push(Field::Sprite(name, frame));
    }
    pub fn show(&mut self, name: &'static CStr, show: bool) {
        self.sprite(name, show.then_some(0));
    }
    pub fn bar(&mut self, name: &'static CStr, percent: Option<i32>) {
        self.fields.push(Field::Progress(name, percent));
    }
    pub fn shield(&mut self, name: &'static CStr, tag: Option<Tag>) {
        self.fields.push(Field::Shield(name, tag));
    }
    pub fn button(&mut self, name: &'static CStr, action: Option<Action>) {
        self.fields.push(Field::Button(name, action));
    }
    pub fn tooltip(&mut self, name: &'static CStr, main: &[u8], delayed: &[u8]) {
        if !main.is_empty() || !delayed.is_empty() {
            self.fields.push(Field::Tooltip(name, main.to_vec(), delayed.to_vec()));
        }
    }
}
