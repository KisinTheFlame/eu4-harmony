//! GUI demand belongs to a single presentation turn. A probe can run in
//! the middle of the native editor. Only the outer input and publication
//! paths may use the recording queue, and neither can enter a world loader.
pub mod sprite;
mod text;

use super::{drawing_on, flags, main_owns_presentation, staged};
use crate::d3d9::stream;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, points::Point};
use eu4_harmony_core_text::unicode::{prepare_glyph, CaptionGlyph, GlyphRequest};
use std::cell::Cell;

pub use text::caption;
pub(super) use text::tooltip;

pub(super) fn points() -> Vec<Point> {
    let mut all = text::points();
    all.extend(sprite::points());
    all
}

pub(super) fn texture_ready(m: &Memory, slot: usize) -> Result<bool> {
    let wrapper = m.ptr(slot)?;
    Ok(wrapper != 0 && m.ptr(wrapper)? != 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    /// Retry the original probe. A completed upload cannot certify a
    /// caption, which may now name a different font or flag.
    Pending,
    /// Only the ordinary pass can supply or safely interpret this resource.
    Native,
}

impl Readiness {
    pub fn ready(self) -> bool {
        self == Self::Ready
    }
}

// Four fills cover the measured cold banner set. Keep at most one more
// turn's worth of real misses, never text, native addresses or input events.
const FILLS: usize = 4;
const LIMIT: usize = 2 * FILLS;

struct Batch<K> {
    pending: Vec<K>,
}

impl<K: Copy + Eq> Batch<K> {
    const fn new() -> Self {
        Self { pending: Vec::new() }
    }

    fn request(&mut self, key: K) {
        if self.pending.len() < LIMIT && !self.pending.contains(&key) {
            self.pending.push(key);
        }
    }

    fn prepare(&mut self, mut attempt: impl FnMut(K) -> CaptionGlyph) {
        let done = self.pending.iter().take(FILLS).take_while(|&&key| attempt(key) != CaptionGlyph::Busy).count();
        self.pending.drain(..done);
    }
}

struct Outstanding<K> {
    sequence: u64,
    work: Batch<K>,
}

impl<K: Copy + Eq> Outstanding<K> {
    fn for_publication(last: Option<Self>, sequence: u64) -> Batch<K> {
        last.filter(|turn| turn.sequence.wrapping_add(1) == sequence).map_or_else(Batch::new, |turn| turn.work)
    }
}

thread_local! {
    // The editor hook cannot borrow the suspended caller's stack.
    static INPUT: Cell<Option<Batch<GlyphRequest>>> = const { Cell::new(None) };
    static OUTSTANDING: Cell<Option<Outstanding<GlyphRequest>>> = const { Cell::new(None) };
}

fn busy(sequence: u64) -> bool {
    !drawing_on() || !main_owns_presentation() || stream::full() || !staged::resource_frame_current(sequence)
}

fn attempt(sequence: u64, key: GlyphRequest) -> CaptionGlyph {
    if busy(sequence) {
        return CaptionGlyph::Busy;
    }
    prepare_glyph(key, || busy(sequence))
}

fn report(missing: Vec<GlyphRequest>) {
    if !missing.is_empty() {
        if let Some(mut work) = INPUT.take() {
            for key in missing {
                work.request(key);
            }
            INPUT.set(Some(work));
        }
    }
}

struct Restore(Option<Batch<GlyphRequest>>);

impl Drop for Restore {
    fn drop(&mut self) {
        INPUT.set(self.0.take());
    }
}

/// A missed control may still affect input propagation. Check it normally,
/// but never spend the hit's preparation budget on its labels.
pub fn probe_only<R>(probe: impl FnOnce() -> R) -> R {
    let _restore = Restore(INPUT.take());
    probe()
}

pub(super) fn interact<R>(sequence: u64, run: impl FnOnce() -> R) -> R {
    let _restore = Restore(INPUT.replace(Some(Batch::new())));
    // Probe current demand again. A new hit must never queue behind a
    // previous hover. All event and control borrows end before preparation.
    OUTSTANDING.set(None);
    let result = run();
    if let Some(mut work) = INPUT.take() {
        work.prepare(|key| attempt(sequence, key));
        if !work.pending.is_empty() && staged::resource_frame_current(sequence) {
            OUTSTANDING.set(Some(Outstanding { sequence, work }));
        }
    }
    result
}

pub(super) fn reset() {
    INPUT.set(None);
    OUTSTANDING.set(None);
}

/// Give unserved real demand the first slots. Predictions are cheap to
/// regenerate each publication, so discard any that do not fit this turn.
pub(super) fn publish<'a>(
    m: &Memory,
    sequence: u64,
    flags: &flags::Snapshot,
    titles: impl Iterator<Item = &'a [u8]>,
    font: impl FnOnce() -> Result<Option<usize>>,
) {
    let mut work = Outstanding::for_publication(OUTSTANDING.take(), sequence);
    if busy(sequence) {
        return;
    }
    if work.pending.len() < FILLS {
        if let Err(error) = text::predict(m, flags, titles, font, &mut work) {
            log_once!("drawing: GUI text prediction unavailable: {error}");
        }
    }
    work.prepare(|key| attempt(sequence, key));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_misses_precede_predictions_with_one_budget_and_no_duplicates() {
        let mut work = Batch::new();
        for key in [1, 1, 2, 3, 4, 5, 5, 6] {
            work.request(key);
        }
        let mut attempted = Vec::new();
        work.prepare(|key| {
            attempted.push(key);
            CaptionGlyph::Ready
        });
        assert_eq!(attempted, [1, 2, 3, 4]);
        let mut publish = Outstanding::for_publication(Some(Outstanding { sequence: 11, work }), 12);
        for key in [7, 6, 8, 9] {
            publish.request(key);
        }
        publish.prepare(|key| {
            attempted.push(key);
            CaptionGlyph::Ready
        });
        assert_eq!(attempted, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(publish.pending, [9]);
    }

    #[test]
    fn busy_stops_the_turn_and_reset_discards_unserved_keys() {
        let mut work = Batch::new();
        for key in 0..100 {
            work.request(key);
        }
        assert_eq!(work.pending.len(), LIMIT);
        let mut attempted = Vec::new();
        work.prepare(|key| {
            attempted.push(key);
            if key == 1 {
                CaptionGlyph::Busy
            } else {
                CaptionGlyph::InvalidFont
            }
        });
        assert_eq!(attempted, [0, 1]);
        assert_eq!(work.pending[0], 1);
        let next = Outstanding::for_publication(Some(Outstanding { sequence: 11, work }), 13);
        assert!(next.pending.is_empty());
    }

    #[test]
    fn a_missed_control_can_check_but_cannot_request_work() {
        let active = || {
            let value = INPUT.take();
            let present = value.is_some();
            INPUT.set(value);
            present
        };
        interact(1, || {
            assert!(active());
            probe_only(|| {
                assert!(!active());
                probe_only(|| assert!(!active()));
            });
            assert!(active());
        });
        assert!(!active());
    }

    #[test]
    fn resetting_inside_input_cancels_both_the_probe_and_the_handoff() {
        interact(42, || {
            OUTSTANDING.set(Some(Outstanding { sequence: 41, work: Batch::new() }));
            reset();
            assert!(INPUT.take().is_none());
            assert!(OUTSTANDING.take().is_none());
        });
        assert!(INPUT.take().is_none());
        assert!(OUTSTANDING.take().is_none());
    }
}
