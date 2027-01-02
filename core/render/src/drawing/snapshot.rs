//! Complete frame values published by the world owner. Never hold the
//! publication lock while traversing game memory or consuming a frame.
use super::{arrows, borders, canals, glyphs, map, meshes, minimap, names, routes, straits, textures, vegetation, APP, PDX_MAP};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Application, GraphicalMap};
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct WorldSnapshot {
    pub(super) arrows: arrows::Snapshot,
    pub(super) meshes: meshes::Snapshot,
    pub(super) routes: routes::Snapshot,
    inline_layers: Arc<MapLayersSnapshot>,
}

/// Only the identity of the immutable allocation participates in publication equality.
#[derive(Clone)]
pub struct PublishedLayers(Arc<MapLayersSnapshot>);

impl PublishedLayers {
    pub(in crate::drawing) fn label_resources_current(&self) -> bool {
        self.0.label_resources_current()
    }
}

impl std::fmt::Debug for PublishedLayers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PublishedLayers").field(&Arc::as_ptr(&self.0)).finish()
    }
}

impl PartialEq for PublishedLayers {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for PublishedLayers {}

#[derive(Default)]
pub(super) struct MapLayersSnapshot {
    idler: usize,
    device: Option<super::publication::DeviceGeneration>,
    pub(super) mode: super::map_dirty::PanelMode,
    weather_fade_gen: u64,
    pub(super) borders: borders::Snapshot,
    pub(super) map: map::Inputs,
    pub(super) straits: Arc<straits::Vertices>,
    pub(super) vegetation: vegetation::Snapshot,
    images: textures::Images,
    canals: canals::Snapshot,
    minimap: minimap::Snapshot,
    pub(super) names: names::Snapshot,
    glyphs: glyphs::Snapshot,
}

thread_local! {
    static PRODUCING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn producing_layers() -> bool {
    PRODUCING.get()
}

/// Native mode changes can generate both names and colors synchronously.
/// Keep the same staging scope for those calls and the scheduled passes.
pub(super) fn produce<T>(f: impl FnOnce() -> T) -> T {
    debug_assert!(super::on_sim());
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRODUCING.set(self.0)
        }
    }
    let _restore = Restore(PRODUCING.replace(true));
    minimap::prepare(|| glyphs::prepare(f))
}

pub(super) fn capture_layers(m: &Memory) -> Result<PublishedLayers> {
    produce(|| {
        let app = m.ptr(m.at(APP))?;
        let idler = m.ptr(app + Application::CURRENT_IDLER)?;
        let map = m.ptr(app + Application::MAP)?;
        if super::idler_owners(m, idler).is_none() || map == 0 {
            return Err("no map for simulation capture".into());
        }
        super::sim_loop::with_scoped_native_selection(m, idler, || {
            super::map_dirty::produce_map(m);
            if super::FORCE_MAP_NAMES_REBUILD.swap(false, Ordering::AcqRel) {
                if let Err(e) = GraphicalMap::REBUILD_NAMES.call(m, [map]) {
                    super::FORCE_MAP_NAMES_REBUILD.store(true, Ordering::Release);
                    return Err(e);
                }
            }
            super::prepare::frame(m, idler, &mut super::prepare::Completed::None)?;
            routes::ensure_constructed(m, map)
        })?;
        let mut layers = Arc::<MapLayersSnapshot>::default();
        let data = Arc::get_mut(&mut layers).unwrap();
        data.capture(m, idler)?;
        data.device = Some(super::WORLD_EXECUTOR.device_generation());
        data.mode = super::map_dirty::PanelMode::read(m, idler)?;
        Ok(PublishedLayers(layers))
    })
}

impl WorldSnapshot {
    pub(super) fn reconciled(meshes: meshes::Snapshot, routes: routes::Snapshot) -> Self {
        Self { meshes, routes, ..Self::default() }
    }
    pub(super) fn layers(&self, idler: usize) -> Result<Arc<MapLayersSnapshot>> {
        if !super::panels::uses_ordered_inputs() {
            return Ok(self.inline_layers.clone());
        }
        Self::published_layers(idler)
    }

    pub(super) fn published_layers(idler: usize) -> Result<Arc<MapLayersSnapshot>> {
        let lease = super::WORLD_EXECUTOR.acquire().ok_or("no published map")?;
        let published = lease.layers.as_ref().ok_or("missing map layers")?;
        let layers = &published.0;
        if lease.is_revoked() || layers.idler != idler || layers.device != Some(super::WORLD_EXECUTOR.device_generation()) {
            return Err("retired map layers".into());
        }
        Ok(layers.clone())
    }

    pub(super) fn submit(&self, m: &Memory, idler: usize) -> Result<()> {
        if !self.meshes.current() {
            return Err("retired mesh bindings".into());
        }
        self.layers(idler)?.submit(m)
    }

    /// Only the reference path consumes native marker lists.
    pub(super) fn capture(&mut self, m: &Memory, idler: usize, repaint: bool) -> Result<()> {
        #[cfg(feature = "dev")]
        super::display_test::world_access("world capture");
        if !super::panels::uses_ordered_inputs() {
            self.arrows = arrows::snapshot()?;
        }
        if !repaint {
            let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
            self.meshes.capture(m, map)?;
            self.routes = routes::capture()?;
        } else if !self.meshes.current() {
            return Err("scene resources retired".into());
        }
        if !super::panels::uses_ordered_inputs() {
            Arc::get_mut(&mut self.inline_layers).ok_or("borrowed inline layers")?.capture(m, idler)?;
        }
        Ok(())
    }
}

impl MapLayersSnapshot {
    pub(super) fn label_resources_current(&self) -> bool {
        self.glyphs.is_current() && self.names.is_current()
    }

    pub(super) fn submit(&self, m: &Memory) -> Result<()> {
        self.images.submit(m)?;
        super::prepare::apply_weather_fade(m, self.weather_fade_gen)?;
        straits::submit(m, &self.straits)?;
        vegetation::submit(m, &self.vegetation)?;
        self.canals.submit(m)?;
        self.minimap.submit(m)?;
        self.glyphs.submit(m)?;
        routes::submit_pending(m)?;
        if self.device.is_some() {
            self.mode.adopt(m, self.idler)?;
        }
        Ok(())
    }

    fn capture(&mut self, m: &Memory, idler: usize) -> Result<()> {
        self.idler = idler;
        self.weather_fade_gen = if producing_layers() { super::prepare::issued_weather_fade_gen() } else { 0 };
        let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
        let layers = m.ptr(map + PDX_MAP)?;
        let state = self.map.capture(m, idler)?;
        self.images = textures::Images::capture(m, layers)?;
        self.straits = straits::capture(m, layers, state.show_borders)?;
        self.vegetation = vegetation::Snapshot::capture(m, layers)?;
        self.canals = canals::Snapshot::capture();
        self.minimap = minimap::capture();
        self.names = names::capture(m, map)?;
        self.glyphs = glyphs::capture();
        self.borders.capture(m, idler, state)
    }
}

/// Clear per-frame draft bindings without invalidating session-scoped scene
/// entities, floating map text, weather fade generations, or cached movement
/// arrow sweeps.
pub(super) fn clear_frame() {
    arrows::clear_frame();
    meshes::clear_frame();
    routes::clear_frame();
}

pub(super) fn reset() {
    super::prepare::reset_weather_fade();
    super::scene::reset();
    arrows::reset();
    meshes::reset();
    routes::reset();
}

/// Check before consuming new requests and again after an inline retry.
/// The first three layers have already consumed native requests. The
/// others can carry new work across frames, but not a failed submission.
pub(super) fn ready_for_native_pass() -> bool {
    let unfinished = textures::pending() || straits::pending() || vegetation::pending();
    !unfinished && !canals::retrying() && !minimap::retrying() && !glyphs::retrying()
}

/// At the frame rate limit, leave deferrable work for a later draw.
/// If any layer blocks the next preparation, submit the whole sealed
/// frame in normal order. Each layer skips its own completed transfers.
pub(super) fn finish_skipped(submit: impl FnOnce()) {
    if !ready_for_native_pass() {
        submit();
    }
}

pub(super) fn flush_unpublished(m: &Memory) {
    minimap::flush_unpublished(m);
    glyphs::flush_unpublished(m);
}

pub(super) fn superseded_layer() -> Option<&'static str> {
    if textures::superseded() {
        Some("map textures")
    } else if straits::superseded() {
        Some("straits")
    } else if vegetation::superseded() {
        Some("vegetation")
    } else if canals::superseded() {
        Some("canals")
    } else if minimap::superseded() {
        Some("minimap")
    } else if names::superseded() {
        Some("map labels")
    } else if glyphs::superseded() {
        Some("map label vertices")
    } else {
        None
    }
}

pub(super) fn flush_inline(m: &Memory) {
    textures::flush_inline(m);
    straits::flush_inline(m);
    vegetation::flush_inline(m);
    canals::flush_inline(m);
    minimap::flush_inline(m);
    glyphs::flush_inline(m);
}

pub(super) fn drain(m: &Memory) {
    textures::drain(m);
    straits::drain(m);
    vegetation::drain(m);
    canals::drain(m);
    minimap::drain(m);
    glyphs::release_staged_map_layers(m);
    names::invalidate();
}

pub(super) fn release_resources() {
    super::prepare::reset_weather_fade();
    textures::reset();
    straits::reset();
    vegetation::reset();
    canals::reset();
    minimap::reset();
    glyphs::reset();
    names::invalidate();
}

#[test]
fn a_display_pass_pins_its_layers_across_another_publication_at_the_same_revision() {
    use super::publication::{Executor, SessionId, SimulationCompletion, SimulationWork, Viewer};
    use eu4_harmony_core_world::Tag;

    let world = Executor::new();
    let context = world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
    let publish = || {
        world.note_world_dirty(context.revision);
        let task = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(mut capture) = task.work else { panic!("expected publication") };
        let layers = PublishedLayers(Arc::default());
        capture.build.buffer.layers = Some(layers.clone());
        world.complete_simulation(task.token, SimulationCompletion { build: Some(capture.build), ..Default::default() });
        layers
    };
    let first = publish();
    world.test_sync_scene();
    let pass = world.acquire().unwrap();
    let next = publish();
    assert_ne!(first, next);
    assert_eq!(world.acquire().unwrap().layers.as_ref(), Some(&first));
    drop(pass);
    let current = world.acquire().unwrap();
    assert_eq!(current.layers.as_ref(), Some(&next));
    assert_eq!(current.root(), context.root());
}

#[test]
fn capped_frames_defer_new_images_but_submit_mixed_batches_and_preserve_failed_transfers() {
    // Keep checks using the live slots together. The per-layer tests
    // own local stores so they can run in parallel with this one.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            textures::COLORS.reset();
            minimap::reset();
            canals::reset();
        }
    }
    let _reset = Reset;
    canals::tests::check_skipped_frame();
    minimap::tests::check_skipped_frame();
}
