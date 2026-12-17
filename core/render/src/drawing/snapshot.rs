//! Complete frame values published by the world owner. Never hold the
//! publication lock while traversing game memory or consuming a frame.
use super::{arrows, borders, canals, glyphs, map, meshes, minimap, names, routes, straits, textures, vegetation, APP, PDX_MAP};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::Application;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct WorldSnapshot {
    pub(super) arrows: arrows::Snapshot,
    pub(super) meshes: meshes::Snapshot,
    pub(super) routes: routes::Snapshot,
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

impl WorldSnapshot {
    pub(super) fn submit(&self, m: &Memory) -> Result<()> {
        if !self.meshes.current() {
            return Err("retired mesh bindings".into());
        }
        self.images.submit(m)?;
        straits::submit(m, &self.straits)?;
        vegetation::submit(m, &self.vegetation)?;
        self.canals.submit(m)?;
        self.minimap.submit(m)?;
        self.glyphs.submit(m)
    }

    /// Repaint after a map callback must keep the scene captured by the
    /// original native preparation, including its resource identity.
    pub(super) fn capture(&mut self, m: &Memory, idler: usize, repaint: bool) -> Result<()> {
        #[cfg(feature = "dev")]
        super::display_test::world_access("world capture");
        let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
        let layers = m.ptr(map + PDX_MAP)?;
        let state = self.map.capture(m, idler)?;
        self.arrows = arrows::snapshot()?;
        if !repaint {
            self.meshes.capture(m, map)?;
            self.routes = routes::capture()?;
        } else if !self.meshes.current() {
            return Err("scene resources retired".into());
        }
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

pub(super) fn reset() {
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
    glyphs::drain(m);
    names::invalidate();
}

pub(super) fn release_resources() {
    textures::reset();
    straits::reset();
    vegetation::reset();
    canals::reset();
    minimap::reset();
    glyphs::reset();
    names::invalidate();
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
