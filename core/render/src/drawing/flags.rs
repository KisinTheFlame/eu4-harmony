//! Flag values belong to a complete turn. GUI resources remain native:
//! only the owner reads the country table, and the draw consumes colors,
//! image indices and the original ordered tag buckets.
mod capture;
mod entity;
mod font;
mod shield;

pub(super) use capture::Values;
pub(super) use entity::apply_entity_material;
impl Snapshot {
    #[cfg(test)]
    pub(super) fn with_test_colony(texture: u32) -> Self {
        Self(Arc::new(capture::tests::colony(texture)))
    }
    #[cfg(test)]
    pub(super) fn test_colony(&self) -> eu4_harmony_core_world::Tag {
        self.0.lookup(*b"C00")
    }
    pub(super) fn values(&self) -> &Values {
        &self.0
    }
    pub(super) fn changed(&self, previous: &Self, tag: eu4_harmony_core_world::Tag) -> bool {
        !Arc::ptr_eq(&self.0, &previous.0) && self.0.entity(tag) != previous.0.entity(tag)
    }
}
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::campaign::globals::COUNTRY_MANAGER;
use eu4_harmony_core_native::points::Point;
use std::cell::RefCell;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex, MutexGuard,
};

pub(super) fn points() -> Vec<Point> {
    let mut points = capture::points();
    points.extend(entity::points());
    points.extend(font::points());
    points.extend(shield::points());
    points
}

/// No address or publication index. The owner of the complete frame
/// supplies these exact values to both initial and repeated draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Snapshot(Arc<Values>);

#[derive(Default)]
struct Scratch {
    latest: Option<(usize, Snapshot)>,
    spare: Option<Snapshot>,
    retry: bool,
}

// Revoke input without taking the scratch lock while drawing text or tooltips.
static EPOCH: AtomicU64 = AtomicU64::new(0);

fn scratch() -> MutexGuard<'static, Scratch> {
    static SCRATCH: Mutex<Scratch> = Mutex::new(Scratch { latest: None, spare: None, retry: false });
    SCRATCH.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn pending() -> bool {
    scratch().retry
}

pub(super) fn reset() {
    let mut state = scratch();
    EPOCH.fetch_add(1, Ordering::Release);
    *state = Scratch::default();
}

pub(super) fn install_published(idler: usize, flags: &Snapshot) {
    let mut state = scratch();
    state.latest = Some((idler, flags.clone()));
    state.retry = false;
}

impl Snapshot {
    /// Only adoption by the GUI makes a completed capture visible to native draws.
    pub(super) fn publish(m: &Memory, idler: usize) -> Result<Self> {
        let mut values = Values::default();
        values.capture(m, idler)?;
        Ok(Self(Arc::new(values)))
    }

    pub(super) fn variable_bytes(&self) -> usize {
        self.0.variable_bytes()
    }

    pub(super) fn capture(&mut self, m: &Memory, idler: usize) -> Result<()> {
        if Arc::get_mut(&mut self.0).is_none() {
            self.0 = Arc::default();
        }
        let epoch = EPOCH.load(Ordering::Acquire);
        let result = Arc::get_mut(&mut self.0).unwrap().capture(m, idler);
        let mut state = scratch();
        if EPOCH.load(Ordering::Acquire) != epoch {
            return Err("GUI reset during flag capture".into());
        }
        if result.is_ok() && state.latest.as_ref().is_none_or(|(old_idler, old)| *old_idler != idler || old != self) {
            state.latest = Some((idler, Snapshot(self.0.clone())));
        }
        state.retry = result.is_err();
        result
    }

    /// A command-only turn can change a control without producing a new
    /// map. Revalidate the complete published values without editing them.
    pub(super) fn unchanged(&self, m: &Memory, idler: usize) -> Result<bool> {
        sample(m, idler, |current| current == self)
    }

    /// During preparation the draft's values are not yet active for input.
    pub(super) fn caption_flag_ready(&self, m: &Memory, font: usize, letters: [u8; 3]) -> Result<bool> {
        self.0.caption_flag_ready(m, font, letters)
    }
}

// Short-lived storage for inline draws and comparisons. Never use it
// for presentation of a prepared frame or hold its lock over game code.
fn sample<T>(m: &Memory, idler: usize, use_values: impl FnOnce(&Snapshot) -> T) -> Result<T> {
    let (epoch, mut values) = {
        let mut state = scratch();
        (EPOCH.load(Ordering::Acquire), state.spare.take().unwrap_or_default())
    };
    values.capture(m, idler)?;
    let result = use_values(&values);
    let mut state = scratch();
    if EPOCH.load(Ordering::Acquire) == epoch {
        state.spare = Some(values);
    }
    Ok(result)
}

#[derive(Clone, Copy, Debug)]
enum Draw {
    Inline,
    Native,
    Gui,
    Interaction,
}

struct Active {
    values: Arc<Values>,
    input_epoch: Option<u64>,
    #[cfg(feature = "dev")]
    draw: Draw,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// All drawing scopes own the flag values used by the font, including
/// scopes that do not accept input.
pub(super) fn composition_active() -> bool {
    ACTIVE.with_borrow(Option::is_some)
}

fn active() -> Option<Arc<Values>> {
    ACTIVE.with_borrow(|slot| slot.as_ref().map(|a| a.values.clone()))
}

fn latest() -> Option<Arc<Values>> {
    scratch().latest.as_ref().map(|(_, flags)| flags.0.clone())
}

// Native constructors can run between GUI passes. Before the first
// publication or after revocation they may use only the default design.
fn draw_values() -> Option<Arc<Values>> {
    active().or_else(|| (super::panels::on_gui_thread() && super::panels::uses_ordered_inputs()).then(|| latest().unwrap_or_default()))
}

fn scope(values: Arc<Values>, draw: Draw) -> impl Drop {
    struct Restore(Option<Active>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.replace(self.0.take());
        }
    }
    let active = Active {
        values,
        input_epoch: matches!(draw, Draw::Interaction).then(|| EPOCH.load(Ordering::Acquire)),
        #[cfg(feature = "dev")]
        draw,
    };
    Restore(ACTIVE.replace(Some(active)), std::marker::PhantomData)
}

pub(super) fn activate(values: &Snapshot, is_display: bool) -> impl Drop + use<> {
    scope(values.0.clone(), if is_display { Draw::Gui } else { Draw::Native })
}

pub(super) fn activate_for_input(values: &Snapshot) -> impl Drop + use<> {
    scope(values.0.clone(), Draw::Interaction)
}

fn input_values<T>(read: impl FnOnce(&Values) -> T) -> Option<T> {
    ACTIVE.with_borrow(|state| {
        let active = state.as_ref()?;
        // A reset revokes new input, even while unwinding a nested draw.
        // Any in-flight font hook still has its owned bytes through active().
        (active.input_epoch? == EPOCH.load(Ordering::Acquire)).then(|| read(&active.values))
    })
}

pub(super) fn input_active() -> bool {
    input_values(|_| ()).is_some()
}

/// Check the exact tag in the same frame the font hook will use in Show.
/// A rejected caption leaves the entire input event with the world owner.
pub(super) fn caption_flag_ready(m: &Memory, font: usize, letters: [u8; 3]) -> Result<bool> {
    input_values(|values| values.caption_flag_ready(m, font, letters)).unwrap_or(Ok(false))
}

impl Values {
    fn caption_flag_ready(&self, m: &Memory, font: usize, letters: [u8; 3]) -> Result<bool> {
        let Some(atlas) = self.caption_atlas(letters) else { return Ok(false) };
        font::ready(m, font, atlas)
    }
}

pub(super) fn inline(m: &Memory, idler: usize) -> Option<impl Drop> {
    if super::panels::uses_ordered_inputs() {
        return draw_values().map(|values| scope(values, Draw::Inline));
    }
    // Inline recovery owns the world throughout the native draw.
    match sample(m, idler, |snapshot| scope(snapshot.0.clone(), Draw::Inline)) {
        Ok(guard) => Some(guard),
        Err(e) => {
            log_once!("drawing: using native flags on a synchronous frame: {e}");
            None
        }
    }
}

pub(super) fn activate_latest(idler: usize) -> Option<impl Drop> {
    let cached = {
        let state = scratch();
        state.latest.as_ref().filter(|(saved, _)| *saved == idler).map(|(_, flags)| flags.clone())
    }?;
    Some(activate_for_input(&cached))
}

pub(in crate::drawing) fn with_shield_flags<R>(m: &Memory, idler: usize, run: impl FnOnce() -> R) -> Option<R> {
    if active().is_some() {
        return Some(run());
    }
    if let Some(_guard) = activate_latest(idler) {
        return input_active().then(run);
    }
    if super::panels::in_exclusive_normal_pass() {
        let _guard = inline(m, idler);
        return Some(run());
    }
    None
}

fn native_manager() -> usize {
    // Only synchronous updates, loading, or a native inline recovery
    // without a prepared GUI reach this instruction.
    let m = eu4_harmony_core_native::hooked_memory();
    unsafe { *(m.at(COUNTRY_MANAGER) as *const usize) }
}

#[cfg(feature = "dev")]
#[derive(Clone, Copy, Debug)]
enum Use {
    Direct,
    Composed,
    Custom,
    Colonial,
    Assignment,
    Shield,
}

#[cfg(feature = "dev")]
fn note(kind: Use) {
    let Some(draw) = ACTIVE.with_borrow(|slot| slot.as_ref().map(|a| a.draw)) else { return };
    const KINDS: usize = Use::Shield as usize + 1;
    const DRAWS: usize = Draw::Interaction as usize + 1;
    static CALLS: [AtomicU64; DRAWS * KINDS] = [const { AtomicU64::new(0) }; DRAWS * KINDS];
    let n = CALLS[draw as usize * KINDS + kind as usize].fetch_add(1, Ordering::Relaxed) + 1;
    if n.is_power_of_two() {
        let mode = match draw {
            Draw::Inline => "Inline",
            Draw::Native => "Native",
            Draw::Gui => "GUI",
            Draw::Interaction => "Interaction",
        };
        log!("drawing: GUI flags {mode} {kind:?} count={n}");
    }
}
