//! Construct a native dialog and transfer ownership only after it is filled.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{game_heap, memory::Memory, objects::campaign::functions::QUEUE_POPUP};
pub fn construct(m: &Memory, idler: usize, size: usize, make: impl FnOnce(usize) -> Result<usize>, fill: impl FnOnce(usize) -> Result<()>) -> Result<()> {
    let at = game_heap::new(m, size)?;
    if at == 0 {
        return Err("out of game memory".into());
    }
    if let Err(e) = make(at) {
        game_heap::delete(m, at, size)?;
        return Err(e);
    }
    if let Err(e) = fill(at).and_then(|()| QUEUE_POPUP.call(m, [idler, at]).map(drop)) {
        m.call(m.vslot(at, 0)?, &[at, 1])?;
        return Err(e);
    }
    Ok(())
}
