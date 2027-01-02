//! The simulation resolves game objects to values. Only the GUI turns
//! definitions into entities and places their map icons.
mod capture;
mod city;
mod gui;
mod map_icons;
mod points;
mod travel;
mod units;
use super::{
    flags,
    icons::province::*,
    meshes, panels,
    publication::{GameSpeedStep, ProvinceId, Publication, PublicationRoot, SessionId, WorldIncarnation},
    routes,
};
use crate::drawing::publication::units::place;
pub(super) use capture::capture;
use city::CityEntitySpec;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::objects::campaign::functions;
use eu4_harmony_core_native::{
    containers, game_heap, game_string,
    memory::Memory,
    objects::{list, Province, Unit},
    points::GameFunction,
};
use eu4_harmony_core_world::{self as game, Tag};
#[cfg(feature = "dev")]
pub(super) use gui::has_pending_floating_text;
pub(super) use gui::{needs_camera_reconcile, reconcile_published_scene, step_floating_texts_on_draw, FloatingMapTextItem, FloatingMapTextQueue};
pub(super) use points::points;
use std::{
    collections::{HashMap, HashSet},
    num::NonZeroUsize as Address,
    sync::{Arc, LazyLock, Mutex},
};
pub(super) use travel::PublishedTradeRoute;
use travel::{EnvoyTripKey, PublishedEnvoy};
pub(super) use units::PublishedUnitSlot;
#[derive(Default)]
pub(super) struct PlacePass {
    pub dt: Option<f32>,
    pub stepped: HashSet<usize>,
    pub settling: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lifetime {
    session: SessionId,
    incarnation: WorldIncarnation,
}
impl From<PublicationRoot> for Lifetime {
    fn from(r: PublicationRoot) -> Self {
        Self { session: r.session, incarnation: r.incarnation }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Models {
    land: Option<Address>,
    naval: Option<Address>,
}
#[derive(Default)]
struct Cache {
    lifetime: Option<Lifetime>,
    resets_incarnation: Option<WorldIncarnation>,
    marker_resets: Arc<super::icons::values::MarkerResets>,
    cities: Vec<Option<city::CachedCity>>,
    routes: travel::RouteSource,
    trips: HashMap<EnvoyTripKey, travel::Spline>,
}
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);
pub(super) fn reset() {
    {
        let mut cache = CACHE.lock().unwrap();
        let resets_incarnation = cache.resets_incarnation;
        let marker_resets = std::mem::take(&mut cache.marker_resets);
        *cache = Cache { resets_incarnation, marker_resets, ..Default::default() };
    }
    gui::reset();
}

#[derive(Debug, PartialEq)]
pub struct PublishedScene {
    pub(in crate::drawing) icons: super::icons::values::PublishedMapIcons,
    in_game_world: bool,
    rnw_generating: bool,
    pub(in crate::drawing) map_mode: i32,
    speed: GameSpeedStep,
    trade_nodes_enabled: bool,
    papal_smoke_province: Option<ProvinceId>,
    flag: Option<Address>,
    provinces: Vec<PublishedProvinceScene>,
    envoys: Vec<PublishedEnvoy>,
    routes: Vec<PublishedTradeRoute>,
}
impl PublishedScene {
    /// Model selection and the corresponding icon share one set of strength totals.
    pub(in crate::drawing) fn unit_slots(&self, id: ProvinceId) -> &[PublishedUnitSlot] {
        self.provinces.get(id.get() as usize).map_or(&[], |p| &p.units)
    }
}

fn city_yaw(m: &Memory, marker: usize, id: ProvinceId) -> Result<f32> {
    let angle = float(m, marker + 0x5b0)?;
    Ok(if angle == 0. { (id.get() % 100) as f32 * 0.02 * std::f32::consts::PI } else { angle })
}

// All floating point inputs are checked before publication.
impl Eq for PublishedScene {}
#[derive(Default, Debug, PartialEq)]
struct PublishedProvinceScene {
    discovered: bool,
    fog_flag: bool,
    under_fog: bool,
    land: bool,
    owner: Option<Tag>,
    flag_owner: Option<Tag>,
    port_desc: Option<Address>,
    tradepost_desc: Option<Address>,
    smoke: Smoke,
    city_entities: Arc<[CityEntitySpec]>,
    port_blockade: bool,
    capital_indicator: bool,
    coin_count: u8,
    trade_node_desc: Option<Address>,
    caravan: Models,
    units: Vec<PublishedUnitSlot>,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
struct Smoke {
    siege: u8,
    devastation: Option<Address>,
    white: bool,
}
fn float(m: &Memory, at: usize) -> Result<f32> {
    let value = f32::from_bits(m.u32(at)?);
    value.is_finite().then_some(value).ok_or_else(|| "non-finite scene value".into())
}
fn position(m: &Memory, at: usize) -> Result<[f32; 3]> {
    Ok([float(m, at)?, float(m, at + 4)?, float(m, at + 8)?])
}
fn span(m: &Memory, at: usize, stride: usize) -> Result<impl DoubleEndedIterator<Item = usize>> {
    let start = m.ptr(at)?;
    let count = containers::span(start, m.ptr(at + 8)?, stride, containers::MOST)?;
    Ok((0..count).map(move |i| start + i * stride))
}
fn height(m: &Memory, map: usize, x: f32, z: f32) -> f32 {
    let sample: unsafe extern "C" fn(usize, f32, f32) -> f32 = unsafe { std::mem::transmute(m.at(points::HEIGHT)) };
    unsafe { sample(map + 0x1d8, x, z) * 0.2 }
}
fn pixel(m: &Memory, map: usize, x: i32, z: i32) -> Result<Option<ProvinceId>> {
    let w = m.i32(map + 0x28)?;
    if x < 0 || z < 0 || x >= w || z >= m.i32(map + 0x2c)? {
        return Ok(None);
    }
    Ok(ProvinceId::new(m.u16(m.ptr(map + 0x10)? + 2 * (z as usize * w as usize + x as usize))? as u32))
}

fn method(m: &Memory, object: usize, slot: usize) -> Result<usize> {
    m.call(m.vslot(object, slot)?, &[object])
}

#[cfg(test)]
pub(super) fn test_root() -> PublicationRoot {
    use super::publication::{Revision, Viewer, ViewerSerial};
    PublicationRoot {
        session: SessionId::FIRST,
        incarnation: WorldIncarnation::new(1),
        viewer: Viewer::Player(Tag(1 << 32)),
        viewer_serial: ViewerSerial::new(1),
        revision: Revision::new(1),
    }
}
