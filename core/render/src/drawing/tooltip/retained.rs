//! Keep one completed native hover with its scene. Running a provider for
//! nearby controls would also run actions such as temporary map highlights.
//! The original update still owns every new hit and every world refresh.
use super::{
    published::{FLAGS, POSITION, TARGET},
    GuiPos, TooltipContent, IDLER_TOOLTIPS,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{gui::classes, GuiButton},
};

use std::{
    cell::Cell,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
};

const TEXT_LIMIT: u64 = 64 * 1024;

/// The native addresses are comparison keys only. No control or provider
/// is borrowed by the publication.
pub struct Retained {
    generation: u64,
    owner: usize,
    target: usize,
    binding: Binding,
    value: TooltipContent,
}

/// The scene may be retired between the hit test and text selection.
/// This key crosses the native call without borrowing its publication.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedOwner {
    owner: usize,
    generation: u64,
}

impl CachedOwner {
    pub(super) fn current(self) -> bool {
        self.generation == GENERATION.load(Ordering::Acquire)
    }

    pub(super) fn same_hit(self, m: &Memory, owner: usize, hit: usize) -> Result<bool> {
        Ok(self.current() && self.owner == owner && m.ptr(owner + TARGET)? == hit)
    }
}

/// A row or shield can change its binding without replacing the button.
/// Never follow an address saved by an earlier presentation.
#[derive(PartialEq, Eq)]
struct Binding {
    provider: usize,
    index: i32,
    definition: usize,
    key: i32,
    modifier: i32,
    fallback: Vec<u8>,
}

impl Binding {
    fn read(m: &Memory, target: usize) -> Result<Option<Self>> {
        if target == 0 || m.ptr(target)? != m.at(classes::BUTTON) {
            return Ok(None);
        }
        let definition = m.ptr(target + GuiButton::DEFINITION)?;
        if definition == 0 || m.u64(definition + GuiButton::SHORTCUT + game_string::SIZE)? > TEXT_LIMIT {
            return Ok(None);
        }
        Ok(Some(Self {
            provider: m.ptr(target + GuiButton::PROVIDER)?,
            index: m.i32(target + GuiButton::INDEX)?,
            definition,
            key: m.i32(target + GuiButton::KEY)?,
            modifier: m.i32(target + GuiButton::KEY + GuiButton::MODIFIER)?,
            fallback: game_string::read(m, definition + GuiButton::SHORTCUT)?,
        }))
    }
}

enum Capture {
    Idle,
    Watching { generation: u64 },
    Offered(Retained),
    Placed(Retained),
    Finished(Retained),
}

// A control or world may disappear off the OS main thread while a main-thread
// tooltip presentation or retained hit is active. Share the generation and
// tracked button atomically across threads, while keeping capture state local.
static GENERATION: AtomicU64 = AtomicU64::new(1);
static TRACKED_BUTTON: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static CAPTURE: Cell<Capture> = const { Cell::new(Capture::Idle) };
}

pub(super) fn invalidate() {
    if crate::drawing::on_main_or_test_gui() || eu4_harmony_core_base::main_thread() != 0 || eu4_harmony_core_base::is_sim_thread() {
        TRACKED_BUTTON.store(0, Ordering::Release);
        GENERATION.fetch_add(1, Ordering::AcqRel);
    }
    if crate::drawing::on_main_or_test_gui() {
        CAPTURE.set(Capture::Idle);
    }
}

pub(super) fn capture(update: impl FnOnce()) -> Option<Retained> {
    TRACKED_BUTTON.store(0, Ordering::Release);
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    CAPTURE.set(Capture::Watching { generation });
    update();
    match CAPTURE.replace(Capture::Idle) {
        Capture::Finished(hit) if hit.current() => Some(hit),
        _ => None,
    }
}

/// Called at the final content observer, after both providers and the
/// shortcut, before the game's clock selects the delayed part.
pub fn retain_tooltip(m: &Memory, owner: usize, target: usize, aggregate: usize) {
    let Capture::Watching { generation } = CAPTURE.replace(Capture::Idle) else {
        return;
    };
    if GENERATION.load(Ordering::Acquire) != generation {
        return;
    }
    if let Ok(Some(hit)) = read(m, owner, target, aggregate, generation) {
        if hit.current() {
            TRACKED_BUTTON.store(target, Ordering::Release);
            CAPTURE.set(Capture::Offered(hit));
        }
    }
}

fn read(m: &Memory, owner: usize, target: usize, aggregate: usize, generation: u64) -> Result<Option<Retained>> {
    let Some(binding) = Binding::read(m, target)? else { return Ok(None) };
    let flags = m.u32(aggregate + FLAGS)?.to_le_bytes();
    if flags != [1, 0, 0, 1] {
        return Ok(None);
    }
    let delayed = aggregate + game_string::OBJECT;
    let main_len = m.u64(aggregate + game_string::SIZE)?;
    let size = main_len.saturating_add(m.u64(delayed + game_string::SIZE)?).saturating_add(binding.fallback.len() as u64);
    if main_len == 0 || size > TEXT_LIMIT {
        return Ok(None);
    }
    let position = GuiPos::new(m.i32(aggregate + POSITION)?, m.i32(aggregate + POSITION + 4)?);
    let value = TooltipContent { main: game_string::read(m, aggregate)?, delayed: game_string::read(m, delayed)?, flags, position };
    Ok(Some(Retained { generation, owner, target, binding, value }))
}

pub(super) fn placed(owner: usize) {
    let Capture::Offered(hit) = CAPTURE.replace(Capture::Idle) else { return };
    if hit.current() && hit.owner == owner {
        CAPTURE.set(Capture::Placed(hit));
    }
}

/// Placement precedes the game's store of the hit. Only a successful
/// return from the presentation confirms both belong to the same owner.
pub fn finish_tooltip(m: &Memory, owner: usize) {
    let Capture::Placed(hit) = CAPTURE.replace(Capture::Idle) else { return };
    if hit.current() && hit.owner == owner && m.ptr(owner + TARGET) == Ok(hit.target) {
        CAPTURE.set(Capture::Finished(hit));
    }
}

pub fn tooltip_button_destroyed(button: usize) {
    super::invalidate_hover_element(crate::drawing::panels::DisplayedObjectId::from_addr(button));
    if button != 0 && TRACKED_BUTTON.load(Ordering::Acquire) == button {
        super::reject_nested_tooltip();
    }
}

impl Retained {
    pub(in crate::drawing) fn is_banner(&self, alerts: &crate::drawing::AlertTooltips) -> bool {
        alerts.get(self.target).is_some()
    }

    pub(super) fn owns(&self, target: usize) -> bool {
        self.target == target
    }

    fn current(&self) -> bool {
        self.generation == GENERATION.load(Ordering::Acquire)
    }

    pub(super) fn cached_owner(&self, owner: usize, request: &super::TooltipRequest) -> Option<CachedOwner> {
        (self.current() && self.owner == owner && self.target == request.target && self.value == request.content)
            .then_some(CachedOwner { owner, generation: self.generation })
    }

    pub fn revoke(&self) {
        if self.current() {
            invalidate();
        }
    }

    /// The native hide helper clears TARGET. Returning to the very same
    /// control after a leave must still run its provider again.
    pub fn continuation(&self, m: &Memory, idler: usize, target: usize) -> Result<Option<&TooltipContent>> {
        if !self.current() || !self.owns(target) {
            return Ok(None);
        }
        let owner = m.ptr(idler + IDLER_TOOLTIPS)?;
        if owner == 0 || owner != self.owner || m.ptr(owner + TARGET)? != target || Binding::read(m, target).ok().flatten().as_ref() != Some(&self.binding) {
            self.revoke();
            return Ok(None);
        }
        Ok(Some(&self.value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    const MEMORY: Memory = Memory { base: 0 };

    struct Scene {
        button: Object,
        owner: Object,
        idler: Object,
        aggregate: Object,
        _lock: Box<dyn std::any::Any>,
    }

    impl Scene {
        fn new() -> Self {
            let _lock = Box::new(crate::drawing::panels::test_publication_lock());
            eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
            let button = Object::new(GuiButton::INDEX + 4)
                .u64(0, classes::BUTTON as u64)
                .points_to(GuiButton::DEFINITION, Object::new(GuiButton::SHORTCUT + game_string::OBJECT).string(GuiButton::SHORTCUT, "G"));
            let owner = Object::new(TARGET + 8).u64(TARGET, button.at() as u64);
            let idler = Object::new(IDLER_TOOLTIPS + 8).u64(IDLER_TOOLTIPS, owner.at() as u64);
            let aggregate = Object::new(POSITION + 8).string(0, "Original (G)").string(game_string::OBJECT, "Later").u32(FLAGS, 0x01000001);
            Self { button, owner, idler, aggregate, _lock }
        }

        fn offer(&self) {
            retain_tooltip(&MEMORY, self.owner.at(), self.button.at(), self.aggregate.at());
        }

        fn complete(&self) -> Option<Retained> {
            capture(|| {
                self.offer();
                placed(self.owner.at());
                finish_tooltip(&MEMORY, self.owner.at());
            })
        }

        fn read<'a>(&self, hit: &'a Retained) -> Option<&'a TooltipContent> {
            hit.continuation(&MEMORY, self.idler.at(), self.button.at()).unwrap()
        }
    }

    impl Retained {
        pub(in crate::drawing::tooltip) fn with_test_button(test: impl FnOnce(&Self, usize, &Object)) {
            let scene = Scene::new();
            test(&scene.complete().unwrap(), scene.idler.at(), &scene.button);
        }

        pub(in crate::drawing) fn test_presentation() -> (Self, impl Fn(&Self) -> bool) {
            let scene = Scene::new();
            (scene.complete().unwrap(), move |hit| scene.read(hit).is_some())
        }
    }

    #[test]
    fn rebinding_a_live_button_retires_the_previous_text_even_if_the_fields_change_back() {
        let scene = Scene::new();
        let replacement = Object::new(GuiButton::SHORTCUT + game_string::OBJECT).string(GuiButton::SHORTCUT, "G");
        for field in [GuiButton::PROVIDER, GuiButton::INDEX, GuiButton::KEY, GuiButton::KEY + GuiButton::MODIFIER] {
            let hit = scene.complete().unwrap();
            scene.button.set(field, &[1]);
            assert!(scene.read(&hit).is_none());
            scene.button.set(field, &[0]);
            assert!(scene.read(&hit).is_none());
        }
        let hit = scene.complete().unwrap();
        scene.button.set(GuiButton::DEFINITION, &replacement.at().to_le_bytes());
        assert!(scene.read(&hit).is_none());
        let hit = scene.complete().unwrap();
        replacement.set(GuiButton::SHORTCUT, b"H");
        assert!(scene.read(&hit).is_none());
    }

    #[test]
    fn reusing_a_layout_requires_the_same_owner_and_complete_presentation() {
        let scene = Scene::new();
        let hit = scene.complete().unwrap();
        let mut request = super::super::TooltipRequest::local(scene.button.at(), scene.read(&hit).unwrap().clone());
        let cached = hit.cached_owner(scene.owner.at(), &request).unwrap();
        assert!(cached.same_hit(&MEMORY, scene.owner.at(), request.target).unwrap());
        assert!(!cached.same_hit(&MEMORY, scene.owner.at(), 1).unwrap());
        assert!(!cached.same_hit(&MEMORY, 0, request.target).unwrap());
        assert!(hit.cached_owner(0, &request).is_none());
        request.content.delayed.push(b'!');
        assert!(hit.cached_owner(scene.owner.at(), &request).is_none());
        request.content.delayed.pop();
        request.target = 1;
        assert!(hit.cached_owner(scene.owner.at(), &request).is_none());
        request.target = scene.button.at();
        hit.revoke();
        assert!(hit.cached_owner(scene.owner.at(), &request).is_none());
        assert!(!cached.same_hit(&MEMORY, scene.owner.at(), request.target).unwrap());
    }

    #[test]
    fn only_a_completed_presentation_can_extend_its_exact_hit() {
        let scene = Scene::new();
        assert!(capture(|| scene.offer()).is_none());
        assert!(capture(|| {
            scene.offer();
            placed(scene.owner.at());
        })
        .is_none());
        let hit = scene.complete().unwrap();
        scene.aggregate.set(0, b"Changed");
        scene.aggregate.set(game_string::OBJECT, b"New");
        let value = scene.read(&hit).unwrap();
        assert_eq!(value.main, b"Original (G)");
        assert_eq!(value.delayed, b"Later");
        assert!(hit.continuation(&MEMORY, scene.idler.at(), 1).unwrap().is_none());
        scene.owner.set(TARGET, &0usize.to_le_bytes());
        assert!(scene.read(&hit).is_none());
        assert!(scene.complete().is_none());
    }

    #[test]
    fn resets_reused_buttons_and_new_publications_cannot_restore_old_values() {
        let scene = Scene::new();
        let first = scene.complete().unwrap();
        let second = scene.complete().unwrap();
        first.revoke();
        assert!(scene.read(&first).is_none());
        assert!(scene.read(&second).is_some());
        tooltip_button_destroyed(scene.button.at());
        assert!(scene.read(&second).is_none());
        let third = scene.complete().unwrap();
        third.revoke();
        assert!(scene.read(&third).is_none());
        assert!(capture(|| {
            scene.offer();
            placed(scene.owner.at());
            invalidate();
            finish_tooltip(&MEMORY, scene.owner.at());
        })
        .is_none());
    }

    #[test]
    fn empty_positioned_and_oversized_values_stay_with_the_native_provider() {
        let scene = Scene::new();
        scene.aggregate.set(FLAGS + 2, &[1]);
        assert!(scene.complete().is_none());
        scene.aggregate.set(FLAGS + 2, &[0]);
        scene.aggregate.set(game_string::SIZE, &0usize.to_le_bytes());
        assert!(scene.complete().is_none());
        scene.aggregate.set(game_string::SIZE, &usize::MAX.to_le_bytes());
        assert!(scene.complete().is_none());
    }

    #[test]
    fn off_main_button_destruction_and_invalidation_retire_main_retained_tooltip() {
        struct SimThreadScope;
        impl Drop for SimThreadScope {
            fn drop(&mut self) {
                eu4_harmony_core_base::set_sim_thread(0);
            }
        }

        let scene = Scene::new();
        let hit = scene.complete().unwrap();
        let request = super::super::TooltipRequest::local(scene.button.at(), scene.read(&hit).unwrap().clone());
        let cached = hit.cached_owner(scene.owner.at(), &request).unwrap();
        assert!(cached.current());

        let button_at = scene.button.at();
        std::thread::spawn(move || {
            let _sim = SimThreadScope;
            eu4_harmony_core_base::set_sim_thread(eu4_harmony_core_base::thread_id());
            assert!(!crate::drawing::on_main_or_test_gui());
            tooltip_button_destroyed(button_at);
        })
        .join()
        .unwrap();

        assert!(!cached.current());
        assert!(scene.read(&hit).is_none());

        let second = scene.complete().unwrap();
        assert!(scene.read(&second).is_some());
        std::thread::spawn(|| {
            let _sim = SimThreadScope;
            eu4_harmony_core_base::set_sim_thread(eu4_harmony_core_base::thread_id());
            invalidate();
        })
        .join()
        .unwrap();
        assert!(scene.read(&second).is_none());
    }
}
