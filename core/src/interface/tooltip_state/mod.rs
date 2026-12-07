//! Shared native tooltip handoff state and late-drawing hooks used by both
//! element owners (`ui`, `windows`) and the top-level tooltip aggregator
//! (`tooltips`). Has no dependency on `ui` or `windows`.

mod drawing;
mod handoff;

pub(crate) use drawing::{clear, discard_late, draw_late};
pub(super) use drawing::{points, showing, with_handoff};
pub(super) use handoff::{Content, Handoff};

/// Records the hovered element hit during tooltip presentation (including the
/// alternative camera path whose scene lookup differs from normal cursor hits).
pub(super) fn hit(element: usize) {
    if crate::base::thread_id() == crate::base::main_thread() {
        with_handoff(|handoff| handoff.hit(element));
    }
}
