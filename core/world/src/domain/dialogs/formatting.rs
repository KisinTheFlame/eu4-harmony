//! Native tooltip writers selected by name. The caller supplies only the
//! values read by that branch. No window, element or list is passed here.
use super::*;
use eu4_harmony_core_base::called_by_game;
pub use eu4_harmony_core_domain::dialogs::formatting::{tip_bytes, trim_tooltip_whitespace};
use eu4_harmony_core_native::points::GameFunction;
use std::{cell::Cell, ffi::CStr};

pub use crate::domain::Tip;

#[repr(C)]
struct Selector {
    methods: *const usize,
    name: usize,
    frame: i32,
}
#[called_by_game]
extern "C" fn frame(selector: &Selector) -> i32 {
    selector.frame
}
#[called_by_game]
extern "C" fn name(selector: &Selector) -> usize {
    selector.name
}

#[repr(C)]
pub(super) struct EmptyList {
    pub methods: *const usize,
    pub head: usize,
}
#[called_by_game]
pub(super) extern "C" fn empty_entries(list: &EmptyList) -> usize {
    std::ptr::from_ref(&list.head) as usize
}

#[repr(C)]
pub(super) struct EmptyWindow {
    pub methods: *const usize,
    pub list: usize,
}
#[called_by_game]
pub(super) extern "C" fn empty_list(window: &EmptyWindow, _name: usize) -> usize {
    window.list
}

thread_local! {
    static INPUT: Cell<(usize,usize)> = const { Cell::new((0,0)) };
}

// Only a synchronous call on this thread with these exact arguments
// may enter the game's formatter through the intercepted entry.
pub fn formatting(owner: usize, selector: usize) -> bool {
    owner != 0 && selector != 0 && INPUT.get() == (owner, selector)
}

/// Private selectors have no scripted GUI tree.
pub fn private_selector(selector: usize) -> bool {
    selector != 0 && INPUT.get().1 == selector
}

pub(in crate::domain) fn with_private_selector<T>(owner: usize, selector: usize, write: impl FnOnce() -> T) -> T {
    let prior = INPUT.replace((owner, selector));
    let result = write();
    INPUT.set(prior);
    result
}

pub(in crate::domain) fn native(m: &Memory, writer: GameFunction<3>, owner: usize, key: &CStr) -> GResult<Tip> {
    native_frame(m, writer, owner, key, 1)
}
pub(super) fn native_frame(m: &Memory, writer: GameFunction<3>, owner: usize, key: &CStr, value: i32) -> GResult<Tip> {
    let (main, delayed) = write_raw(m, writer, owner, key, value)?;
    Ok(Tip { main: text(main)?, delayed: text(delayed)? })
}

/// Formats a diplomacy-dialog tooltip routed through `0xb7caf0`, which trims
/// leading and trailing ASCII whitespace on both strings at `0xb8141a`
/// (`0x17043c0`) before handing the aggregate to `0x1415390` (unlike
/// `0xb81870` map-manager views such as `CPeaceView` and `CWarOverview`).
pub(in crate::domain) fn native_trimmed(m: &Memory, writer: GameFunction<3>, owner: usize, key: &CStr) -> GResult<Tip> {
    native_frame_trimmed(m, writer, owner, key, 1)
}
pub(super) fn native_frame_trimmed(m: &Memory, writer: GameFunction<3>, owner: usize, key: &CStr, value: i32) -> GResult<Tip> {
    let (main, delayed) = write_raw(m, writer, owner, key, value)?;
    Ok(Tip { main: text(trim_tooltip_whitespace(&main).to_vec())?, delayed: text(trim_tooltip_whitespace(&delayed).to_vec())? })
}

fn write_raw(m: &Memory, writer: GameFunction<3>, owner: usize, key: &CStr, value: i32) -> GResult<(Vec<u8>, Vec<u8>)> {
    let mut methods = [0usize; 23];
    methods[22] = frame as *const () as usize;
    methods[20] = name as *const () as usize;
    Ok(game_string::with_string(m, key.to_bytes(), |at| {
        let selector = Selector { methods: methods.as_ptr(), name: at, frame: value };
        let input = std::ptr::from_ref(&selector) as usize;
        hover::topbar::with_tooltip_aggregate(m, |out| with_private_selector(owner, input, || writer.call(m, [owner, out, input]).map(|_| ())))
    })?)
}

// The native row writers borrow their preformatted values, and in-place native
// objects such as `CPeaceTreaty` store self-pointers into their own buffer.
// Boxing `words` keeps that address stable across moves while keeping strings
// alive until both parts of the last tooltip have been copied.
pub(in crate::domain) struct Values<'a, const N: usize> {
    m: &'a Memory,
    words: Box<[usize; N]>,
    strings: Vec<usize>,
}
impl<'a, const N: usize> Values<'a, N> {
    pub fn new(m: &'a Memory) -> Self {
        Self { m, words: Box::new([0; N]), strings: Vec::new() }
    }
    pub fn addr(&mut self) -> usize {
        self.words.as_mut_ptr() as usize
    }
    pub fn put(&mut self, offset: usize, bytes: &[u8]) -> GResult<()> {
        assert!(offset + bytes.len() <= N * 8);
        self.m.write(self.addr() + offset, bytes)?;
        Ok(())
    }
    pub fn string(&mut self, offset: usize, value: &GameText) -> GResult<()> {
        let start = offset / 8;
        self.words[start..start + 4].copy_from_slice(&game_string::empty());
        self.strings.push(offset);
        game_string::append_checked(self.m, self.addr() + offset, value.as_bytes())?;
        Ok(())
    }
}
impl<const N: usize> Drop for Values<'_, N> {
    fn drop(&mut self) {
        for offset in &self.strings {
            let _ = game_string::destroy_checked(self.m, self.words.as_mut_ptr() as usize + offset);
        }
    }
}

pub(super) fn yellow(value: impl std::fmt::Display) -> GResult<GameText> {
    let mut bytes = b"\xa7Y".to_vec();
    bytes.extend(value.to_string().as_bytes());
    bytes.extend(b"\xa7!");
    text(bytes)
}
pub(super) fn signed(m: &Memory, value: i32, decimals: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| crate::domain::mechanics::SIGNED_BALANCE.call(m, [out, std::ptr::from_ref(&value) as usize, decimals, 1, 0]))?.1)
}
