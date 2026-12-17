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
use std::{cell::Cell, collections::HashSet, hash::Hash, time::Instant};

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

// Keep only distinct eligible scalars from the current probes, in first
// use order. Repeated text in a long tooltip must not grow the batch.
struct Batch<K> {
    pending: Vec<K>,
    seen: HashSet<K>,
}

impl<K: Copy + Eq + Hash> Batch<K> {
    fn new() -> Self {
        Self { pending: Vec::new(), seen: HashSet::new() }
    }

    fn request(&mut self, key: K) {
        if self.seen.insert(key) {
            self.pending.push(key);
        }
    }

    fn merge(&mut self, other: Self) {
        if self.seen.is_empty() {
            *self = other;
        } else {
            for key in other.pending {
                self.request(key);
            }
        }
    }

    // A missing face can leave the same unsupported key at the front on
    // every probe. Resume only at a key the new probe actually requested.
    fn resume(&mut self, key: K) {
        if let Some(index) = self.pending.iter().position(|&k| k == key) {
            self.pending.rotate_left(index);
        }
    }

    fn prepare(&mut self, real: bool, mut time_left: impl FnMut() -> bool, mut attempt: impl FnMut(K) -> CaptionGlyph) {
        let mut done = 0;
        for &key in &self.pending {
            // A slow frame must still advance real demand. A glyph is
            // indivisible, but never start another one past the deadline.
            if (!(real && done == 0) && !time_left()) || attempt(key) == CaptionGlyph::Busy {
                break;
            }
            done += 1;
        }
        self.pending.drain(..done);
    }
}

struct Outstanding<K> {
    sequence: u64,
    work: Batch<K>,
}

impl<K: Copy + Eq + Hash> Outstanding<K> {
    fn for_publication(last: Option<Self>, sequence: u64) -> Batch<K> {
        last.filter(|turn| turn.sequence.wrapping_add(1) == sequence).map_or_else(Batch::new, |turn| turn.work)
    }
}

thread_local! {
    // The editor hook cannot borrow the suspended caller's stack.
    static INPUT: Cell<Option<Batch<GlyphRequest>>> = const { Cell::new(None) };
    static OUTSTANDING: Cell<Option<Outstanding<GlyphRequest>>> = const { Cell::new(None) };
    static RESUME: Cell<Option<(u64, GlyphRequest)>> = const { Cell::new(None) };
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

fn report(missing: Batch<GlyphRequest>) {
    if !missing.pending.is_empty() {
        if let Some(mut work) = INPUT.take() {
            work.merge(missing);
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
    let resume = RESUME.take();
    let result = run();
    if let Some(mut work) = INPUT.take() {
        if let Some((_, key)) = resume.filter(|&(s, _)| s == sequence) {
            work.resume(key);
        }
        if prepare_real(sequence, &mut work) {
            OUTSTANDING.set(Some(Outstanding { sequence, work }));
        }
    }
    result
}

pub(super) fn reset() {
    INPUT.set(None);
    OUTSTANDING.set(None);
    RESUME.set(None);
}

fn prepare_real(sequence: u64, work: &mut Batch<GlyphRequest>) -> bool {
    if work.pending.is_empty() {
        return false;
    }
    let until = super::TURN.with(|turn| turn.resource_deadline());
    work.prepare(true, || Instant::now() < until, |key| attempt(sequence, key));
    if let Some(&key) = work.pending.first().filter(|_| staged::resource_frame_current(sequence)) {
        RESUME.set(Some((sequence, key)));
        return true;
    }
    false
}

/// Give unserved real demand priority. Predictions are cheap to
/// regenerate each publication, so discard any that do not fit this turn.
pub(super) fn publish<'a>(
    m: &Memory,
    sequence: u64,
    flags: &flags::Snapshot,
    titles: impl Iterator<Item = &'a [u8]>,
    font: impl FnOnce() -> Result<Option<usize>>,
) {
    let mut work = Outstanding::for_publication(OUTSTANDING.take(), sequence);
    RESUME.set(None);
    prepare_real(sequence, &mut work);
    if !work.pending.is_empty() {
        return;
    }
    let until = super::TURN.with(|turn| turn.resource_deadline());
    let time_left = || Instant::now() < until;
    if !time_left() || busy(sequence) {
        return;
    }
    if let Err(error) = text::predict(m, flags, titles, font, &mut work, time_left) {
        log_once!("drawing: GUI text prediction unavailable: {error}");
    }
    work.prepare(false, time_left, |key| attempt(sequence, key));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_turn_can_prepare_every_distinct_key_in_a_long_caption() {
        let mut work = Batch::new();
        for key in (0..256).cycle().take(300_000) {
            work.request(key);
        }
        assert_eq!(work.pending.len(), 256);
        let mut attempted = Vec::new();
        work.prepare(
            true,
            || true,
            |key| {
                attempted.push(key);
                CaptionGlyph::Ready
            },
        );
        assert!(attempted.into_iter().eq(0..256));
        assert!(work.pending.is_empty());
    }

    #[test]
    fn real_misses_precede_predictions_and_elapsed_time_decides_where_to_stop() {
        let mut work = Batch::new();
        for key in 0..40 {
            work.request(key);
        }
        let clock = Cell::new(0);
        let mut attempted = Vec::new();
        let mut attempt = |key| {
            attempted.push(key);
            clock.set(clock.get() + if key == 10 { 5 } else { 1 });
            CaptionGlyph::Ready
        };
        work.prepare(true, || clock.get() < 12, &mut attempt);
        assert_eq!(work.pending[0], 11);
        let mut publish = Outstanding::for_publication(Some(Outstanding { sequence: 11, work }), 12);
        publish.prepare(true, || clock.get() < 45, &mut attempt);
        let mut predictions = Batch::new();
        for key in [3, 39, 40, 41] {
            predictions.request(key);
        }
        publish.merge(predictions);
        publish.prepare(false, || clock.get() < 45, &mut attempt);
        assert!(attempted.into_iter().eq(0..41));
        assert_eq!(publish.pending, [41]);
    }

    #[test]
    fn a_late_turn_advances_only_real_demand_and_skips_repeated_missing_faces() {
        let probe = |keys| {
            let mut work = Batch::new();
            for key in keys {
                work.request(key);
            }
            work
        };
        let mut work = probe([1, 2, 3]);
        work.prepare(
            true,
            || false,
            |key| {
                assert_eq!(key, 1);
                CaptionGlyph::Unsupported
            },
        );
        let resume = work.pending[0];
        let mut fresh = probe([1, 2, 3]);
        fresh.resume(resume);
        fresh.prepare(
            true,
            || false,
            |key| {
                assert_eq!(key, 2);
                CaptionGlyph::Ready
            },
        );
        let mut different = probe([4, 5, 6]);
        different.resume(resume);
        different.prepare(false, || false, |_| panic!("no time for predictions"));
        assert_eq!(different.pending, [4, 5, 6]);
    }

    #[test]
    fn busy_stops_the_turn_and_reset_discards_unserved_keys() {
        let mut work = Batch::new();
        for key in 0..100 {
            work.request(key);
        }
        let mut attempted = Vec::new();
        work.prepare(
            true,
            || true,
            |key| {
                attempted.push(key);
                if key == 1 {
                    CaptionGlyph::Busy
                } else {
                    CaptionGlyph::InvalidFont
                }
            },
        );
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
