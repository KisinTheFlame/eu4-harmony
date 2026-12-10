//! Registration seam allowing `eu4-harmony-core-speed` to supply a fast
//! in-memory text lexer (`0x170e700`) invoked directly from
//! `eu4-harmony-core-text`'s `text_token` replacement without introducing a
//! crate dependency between `text` and `speed`.
use std::sync::atomic::{AtomicPtr, Ordering};

pub type NativeNextToken = unsafe extern "C" fn(usize) -> i32;
pub type FastTextTokenHook = unsafe fn(usize, NativeNextToken) -> i32;

static FAST_HOOK: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// Installs (or clears when `None`) the fast text-token handler.
pub fn register_fast_text_token(hook: Option<FastTextTokenHook>) {
    let ptr = match hook {
        Some(f) => f as *mut (),
        None => std::ptr::null_mut(),
    };
    FAST_HOOK.store(ptr, Ordering::Release);
}

/// Runs the registered fast text-token handler when installed. Returns
/// `Some(0 | 1)` when the token was fully handled, or `None` to fall back to
/// the standard `next_token_with` path.
///
/// # Safety
/// `lexer` must point to a valid native text lexer instance (`0x170e700`), and
/// `original` must be the genuine trampoline for `0x170e700`.
#[inline]
pub unsafe fn try_fast_text_token(lexer: usize, original: NativeNextToken) -> Option<i32> {
    let ptr = FAST_HOOK.load(Ordering::Acquire);
    if ptr.is_null() {
        return None;
    }
    let hook: FastTextTokenHook = unsafe { std::mem::transmute(ptr) };
    let res = unsafe { hook(lexer, original) };
    (res >= 0).then_some(res)
}
