use super::{frame, reset, suspend, FRAME, GENERATION};
use std::sync::atomic::Ordering;

#[test]
fn nested_native_frame_cannot_inherit_page_access_or_restore_a_revoked_generation() {
    assert!(FRAME.get().is_none());
    {
        let _outer = frame();
        let generation = FRAME.get().unwrap();
        {
            let _inner = suspend();
            assert!(FRAME.get().is_none());
        }
        assert_eq!(FRAME.get(), Some(generation));
        {
            let _inner = suspend();
            reset();
        }
        assert_ne!(FRAME.get(), Some(GENERATION.load(Ordering::Acquire)));
    }
    assert!(FRAME.get().is_none());
    let _next = frame();
    assert_eq!(FRAME.get(), Some(GENERATION.load(Ordering::Acquire)));
}
