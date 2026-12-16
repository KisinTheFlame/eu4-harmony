//! Writes to existing resources travel in the same stream as the draws
//! that read them. The builders' scratch arrays, handle wrappers and map
//! slots all stay on the producing side.
use super::stream;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::{hooked_memory, Memory};
use eu4_harmony_core_native::mid_hook::{MidContext, Replace};
use eu4_harmony_core_native::points::Point;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use windows::core::HRESULT;

mod texture;
pub(crate) mod vertices;

pub(crate) use texture::upload as queue_texture;

pub(crate) fn points() -> Vec<Point> {
    vertices::points().into_iter().chain(texture::points()).collect()
}

// A discarded command must not leave an upload permanently in flight.
// Only the map tracks completion. The game's four void updates never did.
const PENDING: u8 = 0;
const SUCCESS: u8 = 1;
const FAILURE: u8 = 2;

#[derive(Default)]
pub(crate) struct Ticket(Option<Arc<AtomicU8>>);

struct Report(Arc<AtomicU8>);

impl Drop for Report {
    fn drop(&mut self) {
        let _ = self.0.compare_exchange(PENDING, FAILURE, Ordering::Release, Ordering::Relaxed);
    }
}

impl Ticket {
    #[cfg(test)]
    pub(crate) fn deferred() -> (Self, impl FnOnce(bool)) {
        let mut ticket = Self::default();
        let report = ticket.begin();
        (ticket, move |success| report.finish(HRESULT(if success { 0 } else { -1 })))
    }

    pub(crate) fn result(&self) -> Option<bool> {
        match &self.0 {
            None => Some(true),
            Some(value) => match value.load(Ordering::Acquire) {
                PENDING => None,
                status => Some(status == SUCCESS),
            },
        }
    }

    fn begin(&mut self) -> Report {
        let value = Arc::new(AtomicU8::new(PENDING));
        self.0 = Some(value.clone());
        Report(value)
    }
}

impl Report {
    fn finish(self, result: HRESULT) {
        self.0.store(if result.is_ok() { SUCCESS } else { FAILURE }, Ordering::Release);
    }
}

fn record(bytes: usize, ticket: Option<&mut Ticket>, copy: impl FnOnce() -> HRESULT + Send + 'static) {
    let report = ticket.map(Ticket::begin);
    stream::record(bytes, move |_| {
        let result = copy();
        if let Some(report) = report {
            report.finish(result);
        }
        result
    });
}

fn storage(size: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| "cannot reserve upload storage")?;
    bytes.resize(size, 0);
    Ok(bytes)
}

fn copy_source(m: &Memory, source: usize, size: usize) -> Result<Vec<u8>> {
    if size == 0 {
        return Ok(Vec::new());
    }
    if source == 0 || source.checked_add(size).is_none() {
        return Err("invalid upload source".into());
    }
    let mut bytes = storage(size)?;
    m.read_into(source, &mut bytes)?;
    Ok(bytes)
}

fn capture(ctx: &MidContext, copy: fn(&Memory, &MidContext) -> Result<()>) -> Replace {
    if !stream::active() {
        return Replace::Original;
    }
    match copy(&hooked_memory(), ctx) {
        Ok(()) => Replace::Return,
        Err(e) => {
            // E.g. a texture with a non-32-bit pitch. Native execution
            // must not overwrite bytes still needed by an older draw.
            log_once!("drawing: synchronous resource update: {e}");
            if stream::drain() {
                Replace::Original
            } else {
                Replace::Return
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{E_FAIL, S_OK};

    #[test]
    fn source_bounds_are_checked_before_allocating() {
        let m = Memory { base: 0 };
        assert_eq!(copy_source(&m, 0, 0), Ok(Vec::new()));
        assert_eq!(copy_source(&m, 0, 4).unwrap_err(), "invalid upload source");
        assert_eq!(copy_source(&m, usize::MAX - 1, 4).unwrap_err(), "invalid upload source");
        assert!(storage(usize::MAX).is_err());
    }

    #[test]
    fn only_the_current_attempt_can_confirm_a_copy() {
        let mut ticket = Ticket::default();
        assert_eq!(ticket.result(), Some(true));
        let old = ticket.begin();
        let current = ticket.begin();
        old.finish(S_OK);
        assert_eq!(ticket.result(), None);
        current.finish(E_FAIL);
        assert_eq!(ticket.result(), Some(false));
        drop(ticket.begin());
        assert_eq!(ticket.result(), Some(false));
        ticket.begin().finish(S_OK);
        assert_eq!(ticket.result(), Some(true));
    }
}
