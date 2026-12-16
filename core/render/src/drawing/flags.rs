//! Flag values belong to a complete turn. GUI resources remain native:
//! only the owner reads the country table, and the draw consumes colors,
//! image indices and the original ordered tag buckets.
mod capture;
mod font;
mod shield;

use capture::Values;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::campaign::globals::COUNTRY_MANAGER;
use eu4_harmony_core_native::points::Point;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) fn points() -> Vec<Point> {
    let mut points = capture::points();
    points.extend(font::points());
    points.extend(shield::points());
    points
}

/// No address or publication index. The owner of the complete frame
/// supplies these exact values to both initial and repeated draws.
#[derive(Default, PartialEq, Eq)]
pub(super) struct Snapshot(Arc<Values>);

#[derive(Default)]
struct Scratch {
    epoch: u64,
    spare: Option<Snapshot>,
    retry: bool,
}

fn scratch() -> MutexGuard<'static, Scratch> {
    static SCRATCH: Mutex<Scratch> = Mutex::new(Scratch { epoch: 0, spare: None, retry: false });
    SCRATCH.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn pending() -> bool {
    scratch().retry
}

pub(super) fn reset() {
    let mut state = scratch();
    *state = Scratch { epoch: state.epoch.wrapping_add(1), ..Scratch::default() };
}

impl Snapshot {
    pub(super) fn capture(&mut self, m: &Memory, idler: usize) -> Result<()> {
        if Arc::get_mut(&mut self.0).is_none() {
            self.0 = Arc::default();
        }
        let epoch = scratch().epoch;
        let result = Arc::get_mut(&mut self.0).unwrap().capture(m, idler);
        let mut state = scratch();
        if state.epoch != epoch {
            return Err("GUI reset during flag capture".into());
        }
        state.retry = result.is_err();
        result
    }

    /// A command-only turn can change a control without producing a new
    /// map. Revalidate the complete published values without editing them.
    pub(super) fn unchanged(&self, m: &Memory, idler: usize) -> Result<bool> {
        sample(m, idler, |current| current == self)
    }
}

// Short-lived storage for inline draws and comparisons. Never use it
// for presentation of a prepared frame or hold its lock over game code.
fn sample<T>(m: &Memory, idler: usize, use_values: impl FnOnce(&Snapshot) -> T) -> Result<T> {
    let (epoch, mut values) = {
        let mut state = scratch();
        (state.epoch, state.spare.take().unwrap_or_default())
    };
    values.capture(m, idler)?;
    let result = use_values(&values);
    let mut state = scratch();
    if state.epoch == epoch {
        state.spare = Some(values);
    }
    Ok(result)
}

#[derive(Clone, Copy, Debug)]
enum Draw {
    Inline,
    Prepared,
    L1,
}

struct Active {
    values: Arc<Values>,
    #[cfg(feature = "dev")]
    draw: Draw,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

fn active() -> Option<Arc<Values>> {
    ACTIVE.with_borrow(|slot| slot.as_ref().map(|a| a.values.clone()))
}

fn scope(values: Arc<Values>, _draw: Draw) -> impl Drop {
    struct Restore(Option<Active>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.replace(self.0.take());
        }
    }
    let active = Active {
        values,
        #[cfg(feature = "dev")]
        draw: _draw,
    };
    Restore(ACTIVE.replace(Some(active)), std::marker::PhantomData)
}

pub(super) fn activate(values: &Snapshot, is_l1: bool) -> impl Drop + use<> {
    scope(values.0.clone(), if is_l1 { Draw::L1 } else { Draw::Prepared })
}

pub(super) fn inline(m: &Memory, idler: usize) -> Option<impl Drop> {
    // Inline recovery owns the world throughout the native draw.
    match sample(m, idler, |snapshot| scope(snapshot.0.clone(), Draw::Inline)) {
        Ok(guard) => Some(guard),
        Err(e) => {
            log_once!("drawing: using native flags on a synchronous frame: {e}");
            None
        }
    }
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
    use std::sync::atomic::{AtomicU64, Ordering};
    let Some(draw) = ACTIVE.with_borrow(|slot| slot.as_ref().map(|a| a.draw)) else { return };
    const KINDS: usize = Use::Shield as usize + 1;
    static CALLS: [AtomicU64; 3 * KINDS] = [const { AtomicU64::new(0) }; 3 * KINDS];
    let n = CALLS[draw as usize * KINDS + kind as usize].fetch_add(1, Ordering::Relaxed) + 1;
    if n.is_power_of_two() {
        log!("drawing: GUI flags {draw:?} {kind:?} count={n}");
    }
}
