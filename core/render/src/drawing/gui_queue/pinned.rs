//! The game writes pointers back into these allocations. Moving a Box can
//! reassert unique provenance over them. Keep raw pointers until Drop and
//! reconstruct each Box exactly once.
use eu4_harmony_core_native::{
    game_string,
    objects::{campaign::functions::SCOPE_DESTROY, world::scope},
};

pub(super) const MESSAGE_LIST_DESTROY: usize = 0x1af710;
pub(super) const MESSAGE_ACTION_DESTROY: usize = 0x9b210;
pub(super) const MESSAGE_LIST_OFFSET: usize = 0x10;
pub(super) const MESSAGE_STRING_OFFSET: usize = 0x60;
const MESSAGE_SIZE: usize = 0x90;
const ACTION_SIZE: usize = 0x40;
#[repr(C, align(16))]
struct RawMessageStorage {
    msg: [u8; MESSAGE_SIZE],
    action: [u8; ACTION_SIZE],
}

/// Native message and cloned MSVC callable with a small-buffer self-pointer.
pub(super) struct PinnedMessage {
    storage: std::ptr::NonNull<RawMessageStorage>,
    msg_consumed: bool,
    destroy_msg: fn(usize),
    destroy_action: fn(usize),
}

// SAFETY: The allocation has one owner. The queues transfer ownership
// without moving the message or its callable in memory.
unsafe impl Send for PinnedMessage {}

pub(super) struct MessageParts {
    pub(super) msg: usize,
    pub(super) action: usize,
}

impl PinnedMessage {
    /// Allocates pinned storage and initializes `msg` and `action` in place.
    ///
    /// # Safety
    /// `init` must leave `storage.msg` and `storage.action` in a state valid to
    /// pass to `destroy_msg` / `destroy_action` (and, for `msg`, to pass to
    /// `ORIGINAL_MESSAGE_DISPATCH`).
    pub(super) unsafe fn new_pinned(init: impl FnOnce(usize, usize), destroy_msg: fn(usize), destroy_action: fn(usize)) -> Self {
        let raw = Box::into_raw(Box::new(RawMessageStorage { msg: [0; MESSAGE_SIZE], action: [0; ACTION_SIZE] }));
        let storage = unsafe { std::ptr::NonNull::new_unchecked(raw) };
        let MessageParts { msg: msg_ptr, action: action_ptr } = Self::field_ptrs(storage);
        init(msg_ptr, action_ptr);
        Self { storage, msg_consumed: false, destroy_msg, destroy_action }
    }

    fn field_ptrs(storage: std::ptr::NonNull<RawMessageStorage>) -> MessageParts {
        let base = storage.as_ptr();
        let msg_ptr = unsafe { std::ptr::addr_of_mut!((*base).msg) } as usize;
        let action_ptr = unsafe { std::ptr::addr_of_mut!((*base).action) } as usize;
        MessageParts { msg: msg_ptr, action: action_ptr }
    }

    pub(super) fn borrowed_parts(&self) -> MessageParts {
        Self::field_ptrs(self.storage)
    }
    pub(super) fn take_for_dispatch(&mut self) -> MessageParts {
        self.msg_consumed = true;
        Self::field_ptrs(self.storage)
    }
}

impl Drop for PinnedMessage {
    fn drop(&mut self) {
        let MessageParts { msg: msg_ptr, action: action_ptr } = Self::field_ptrs(self.storage);
        (self.destroy_action)(action_ptr);
        if !self.msg_consumed {
            (self.destroy_msg)(msg_ptr);
        }
        drop(unsafe { Box::from_raw(self.storage.as_ptr()) });
    }
}

pub(super) fn destroy_game_message(msg_ptr: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    let destroy_string: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(game_string::DESTROY_AT.rva())) };
    let destroy_list: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(MESSAGE_LIST_DESTROY)) };
    unsafe {
        destroy_string(msg_ptr + MESSAGE_STRING_OFFSET);
        destroy_list(msg_ptr + MESSAGE_LIST_OFFSET);
    }
}

pub(super) fn destroy_game_action(action_ptr: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    let destroy_action: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(MESSAGE_ACTION_DESTROY)) };
    unsafe { destroy_action(action_ptr) };
}

#[repr(C, align(16))]
struct RawEventScopeStorage {
    scope: [u8; scope::SIZE],
}

/// A deep copy made by 0xcf6a0. ROOT, FROM and PREV can point back into it.
pub(super) struct PinnedEventScope {
    storage: std::ptr::NonNull<RawEventScopeStorage>,
    destroy: fn(usize),
}

// SAFETY: The scope owns its allocation and all deep-copied child scopes.
// The GUI takes ownership through the queue or accesses the copy under a mutex.
unsafe impl Send for PinnedEventScope {}

impl PinnedEventScope {
    /// Allocates pinned storage and initializes the `CEventScope` in place.
    ///
    /// # Safety
    /// `init` must leave `storage.scope` in a valid state for `destroy` (and
    /// for reading as the `scope` parameter of `CInGameIdler::ShowEvent`).
    pub(super) unsafe fn new_pinned(init: impl FnOnce(usize), destroy: fn(usize)) -> Self {
        let raw = Box::into_raw(Box::new(RawEventScopeStorage { scope: [0; scope::SIZE] }));
        let storage = unsafe { std::ptr::NonNull::new_unchecked(raw) };
        init(Self::raw_ptr(storage));
        Self { storage, destroy }
    }

    fn raw_ptr(storage: std::ptr::NonNull<RawEventScopeStorage>) -> usize {
        let base = storage.as_ptr();
        let ptr = unsafe { std::ptr::addr_of_mut!((*base).scope) };
        ptr as usize
    }

    pub(super) fn scope_ptr(&self) -> usize {
        Self::raw_ptr(self.storage)
    }
}

impl Drop for PinnedEventScope {
    fn drop(&mut self) {
        // Unlike `CMessageHandler` (`0x8c07b0`), `CInGameIdler::ShowEvent`
        // (`0x828c00`) only reads `scope` (copying it into `CEventWindow` via
        // `0xcf6a0`), so our cloned scope is always destroyed here whether
        // displayed or discarded.
        (self.destroy)(self.scope_ptr());
        drop(unsafe { Box::from_raw(self.storage.as_ptr()) });
    }
}

pub(super) fn destroy_game_scope(scope_ptr: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    let destroy: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(SCOPE_DESTROY.rva())) };
    unsafe { destroy(scope_ptr) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    static MSG_DROP_LOG: Mutex<Vec<(&'static str, usize)>> = Mutex::new(Vec::new());

    fn record_msg_destroy(ptr: usize) {
        MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).push(("msg", ptr));
    }

    fn record_action_destroy(ptr: usize) {
        // Read back the simulated MSVC `std::function` SBO self-pointer stored
        // at `+0x38` and dereference it to verify provenance stayed intact
        // across moves of the queue entries.
        let sbo_self = unsafe { *((ptr + 0x38) as *const *const u64) };
        assert_eq!(sbo_self as usize, ptr);
        assert_eq!(unsafe { *sbo_self }, 0x1234_5678_9abc_def0);
        MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).push(("action", ptr));
    }

    #[test]
    fn message_pins_storage_across_queue_moves_and_frees_only_unconsumed_parts() {
        MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();

        let (mut m1_init, mut a1_init) = (0usize, 0usize);
        let (mut m2_init, mut a2_init) = (0usize, 0usize);
        let msg1 = unsafe {
            PinnedMessage::new_pinned(
                |m, a| {
                    m1_init = m;
                    a1_init = a;
                    *(a as *mut u64) = 0x1234_5678_9abc_def0;
                    *((a + 0x38) as *mut usize) = a;
                },
                record_msg_destroy,
                record_action_destroy,
            )
        };
        let msg2 = unsafe {
            PinnedMessage::new_pinned(
                |m, a| {
                    m2_init = m;
                    a2_init = a;
                    *(a as *mut u64) = 0x1234_5678_9abc_def0;
                    *((a + 0x38) as *mut usize) = a;
                },
                record_msg_destroy,
                record_action_destroy,
            )
        };

        let mut drained = Vec::from([msg1]);
        drained.push(msg2);

        // First message is dispatched (callee destroys `msg`; Drop destroys `action` only).
        let mut dispatched = drained.remove(0);
        let MessageParts { msg: m1_dispatch, action: a1_dispatch } = dispatched.take_for_dispatch();
        assert_eq!(m1_dispatch, m1_init);
        assert_eq!(a1_dispatch, a1_init);
        drop(dispatched);

        // Second message is discarded (Drop destroys both `action` and `msg`).
        drop(drained);

        let log = MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(log, vec![("action", a1_init), ("action", a2_init), ("msg", m2_init)]);
    }
    static SCOPE_DROP_LOG: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    fn record_scope_destroy(ptr: usize) {
        // Read back the simulated `CEventScope` ROOT/FROM/PREV self-pointers
        // at `+0x10`, `+0x18`, `+0x20` to verify provenance stayed intact
        // across moves of the queue entries.
        for offset in [scope::ROOT, scope::FROM, scope::PREV] {
            let self_ptr = unsafe { *((ptr + offset) as *const *const u64) };
            assert_eq!(self_ptr as usize, ptr);
            assert_eq!(unsafe { *self_ptr }, 0x0165_0000_cafe_babe);
        }
        SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).push(ptr);
    }

    #[test]
    fn event_scope_keeps_self_pointers_across_moves_and_destroys_on_drop() {
        SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();

        let make_scope = |slot: &mut usize| unsafe {
            PinnedEventScope::new_pinned(
                |dst| {
                    *slot = dst;
                    *(dst as *mut u64) = 0x0165_0000_cafe_babe;
                    for offset in [scope::ROOT, scope::FROM, scope::PREV] {
                        *((dst + offset) as *mut usize) = dst;
                    }
                },
                record_scope_destroy,
            )
        };

        let (mut s1_init, mut s2_init, mut s3_init) = (0usize, 0usize, 0usize);
        let s1 = make_scope(&mut s1_init);
        let s2 = make_scope(&mut s2_init);
        let s3 = make_scope(&mut s3_init);

        let mut drained = Vec::from([s1]);
        drained.push(s3);
        drained.push(s2);
        assert_eq!(drained[0].scope_ptr(), s1_init);
        assert_eq!(drained[1].scope_ptr(), s3_init);
        assert_eq!(drained[2].scope_ptr(), s2_init);
        drop(drained);

        let log = SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(log, vec![s1_init, s3_init, s2_init]);
    }
}
