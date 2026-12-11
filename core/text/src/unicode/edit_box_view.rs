//! Single-line `CEditBox` presentation: unfocused ellipsis, hover full-text
//! tooltip source, and focused single-line horizontal scrolling
//! (docs/game/interface/text-input.md).
//!
//! Vanilla `CEditBox` wraps text at `inner.width - width("O")` inside
//! `0x1537480`, leaves the caret on the wrapped line, and renders only
//! `lines[caret_line]` in `0x1534bb0`. For a 7–9 character Chinese mercenary
//! name in the 130 px army-panel `unitname` box, line 1 held only the final
//! character (`团`), which is all the box showed.
//!
//! For single-line `CEditBox` instances (excluding password boxes, masked
//! boxes, and tall/multi-line boxes), this module:
//! - disables width wrapping in `0x1537480` so `inner.text` stays intact on
//!   line 0 and `max_lines = 1` never deletes trailing characters;
//! - displays an ellipsized prefix (`...`) when unfocused and wider than the
//!   box (using the full `inner.width`, without the `"O"` margin), exposing
//!   the full text to the native tooltip seam while truncated;
//! - maintains a character-aligned horizontal viewport (`scroll_byte`) while
//!   focused, keeping display text (`0x1534bb0`), caret position (`0x1536060`),
//!   selection highlight (`0x1535eb0`), and click mapping (`0x1534560`) in sync.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::game_text;
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{
    gui::{classes, edit_box, editor, element},
    text::font,
};
use eu4_harmony_core_native::points::{Function, GameFunction, Point};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const SPLIT_LINES: usize = 0x1537480;
const UPDATE_TEXT: usize = 0x1534bb0;
const UPDATE_CARET: GameFunction<1> = GameFunction::at(0x1534250);
const CARET_PIXEL_OFFSET: usize = 0x1536060;
const SELECTION_PIXEL_OFFSET: usize = 0x1535eb0;
const EDIT_BOX_CLICK: usize = 0x1534560;
const EDIT_BOX_FOCUS: usize = 0x1535250;
const EDIT_BOX_BLUR: usize = 0x15353f0;
const EDIT_BOX_DESTROY: usize = 0x1533d90;

/// Small right-edge breathing room (in GUI units) kept for the caret sprite
/// while scrolling horizontally in a focused box.
const CARET_MARGIN: i32 = 4;

type SplitLines = unsafe extern "C" fn(usize, *mut u8, usize);
type UpdateText = unsafe extern "C" fn(usize);
type PixelOffset = unsafe extern "C" fn(usize, *mut u16) -> *mut u16;
type EditBoxClick = unsafe extern "C" fn(usize, *mut [i32; 2]);
type FontGetWidth = unsafe extern "C" fn(usize, *const u8, i32, u8) -> i32;
type SetNodeText = unsafe extern "C" fn(usize, *const u8, usize, usize, u32, u32, u64, u32, u8);

static ORIGINAL_SPLIT_LINES: Function<SplitLines> = Function::new();
static ORIGINAL_UPDATE_TEXT: Function<UpdateText> = Function::new();
static ORIGINAL_CARET_OFFSET: Function<PixelOffset> = Function::new();
static ORIGINAL_SELECTION_OFFSET: Function<PixelOffset> = Function::new();
static ORIGINAL_CLICK: Function<EditBoxClick> = Function::new();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BoxState {
    scroll_byte: usize,
    visible_end: usize,
    truncated: bool,
}

static STATE: LazyLock<Mutex<HashMap<usize, BoxState>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

// Pure single-line layout and tooltip merging, unit-tested without the game.

/// Character boundary byte offsets of `text`, from `0` through `text.len()`.
fn char_boundaries(text: &[u8]) -> Vec<usize> {
    let mut out = Vec::with_capacity(text.len() + 1);
    out.push(0);
    let mut at = 0;
    while at < text.len() {
        at += game_text::len_at(text, at).max(1);
        out.push(at.min(text.len()));
    }
    out
}

/// Truncates `text` with `"..."` to fit within `max_width` on a `game_text`
/// character boundary. Returns `(displayed_bytes, truncated)`.
pub fn ellipsize(text: &[u8], max_width: i32, measure: &mut impl FnMut(&[u8]) -> i32) -> (Vec<u8>, bool) {
    if text.is_empty() || max_width <= 0 || measure(text) <= max_width {
        return (text.to_vec(), false);
    }
    let ellipsis = b"...";
    let bounds = char_boundaries(text);
    if measure(ellipsis) > max_width {
        let mut lo = 0usize;
        let mut hi = bounds.len() - 1;
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if measure(&text[..bounds[mid]]) <= max_width {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        return (text[..bounds[lo]].to_vec(), true);
    }
    let mut lo = 0usize;
    let mut hi = bounds.len() - 2; // full text did not fit
    let mut buf = Vec::with_capacity(text.len() + ellipsis.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        buf.clear();
        buf.extend_from_slice(&text[..bounds[mid]]);
        buf.extend_from_slice(ellipsis);
        if measure(&buf) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    buf.clear();
    buf.extend_from_slice(&text[..bounds[lo]]);
    buf.extend_from_slice(ellipsis);
    (buf, true)
}

/// Computes the focused horizontal viewport `(scroll_byte, visible_end)` that
/// keeps `caret` visible within `box_width - caret_margin`, snapping to
/// `game_text` character boundaries and pulling left when trailing text fits.
pub fn scroll_viewport(
    text: &[u8],
    caret: usize,
    prev_scroll: usize,
    box_width: i32,
    caret_margin: i32,
    measure: &mut impl FnMut(&[u8]) -> i32,
) -> (usize, usize) {
    if text.is_empty() || box_width <= 0 {
        return (0, text.len());
    }
    let caret = game_text::floor_boundary(text, caret.min(text.len()));
    let mut scroll = game_text::floor_boundary(text, prev_scroll.min(text.len()));
    let usable = (box_width - caret_margin.min(box_width / 4)).max(1);
    if measure(text) <= usable {
        return (0, text.len());
    }
    if caret < scroll {
        scroll = caret;
    }
    while scroll < caret && measure(&text[scroll..caret]) > usable {
        let step = game_text::len_at(text, scroll).max(1);
        scroll = (scroll + step).min(caret);
    }
    // Pull the viewport left if deletions or shortening left spare room at the right.
    while scroll > 0 {
        let prev = scroll.saturating_sub(game_text::previous_len(text, scroll).max(1));
        if measure(&text[prev..]) <= usable {
            scroll = prev;
        } else {
            break;
        }
    }
    let rest = &text[scroll..];
    let bounds = char_boundaries(rest);
    let mut lo = 0usize;
    let mut hi = bounds.len() - 1;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if measure(&rest[..bounds[mid]]) <= box_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut visible_end = scroll + bounds[lo];
    if visible_end < caret {
        visible_end = caret;
    }
    (scroll, visible_end)
}

/// Maps a click's horizontal offset `rel_x` within the displayed slice
/// `visible` (starting at `scroll_byte`) to the nearest `game_text` character
/// boundary in the full string.
pub fn click_column(visible: &[u8], scroll_byte: usize, rel_x: i32, measure: &mut impl FnMut(&[u8]) -> i32) -> usize {
    if rel_x <= 0 || visible.is_empty() {
        return scroll_byte;
    }
    let mut best_off = 0usize;
    let mut best_dist = rel_x;
    let mut at = 0usize;
    while at < visible.len() {
        at = (at + game_text::len_at(visible, at).max(1)).min(visible.len());
        let w = measure(&visible[..at]);
        let dist = (w - rel_x).abs();
        if dist < best_dist {
            best_dist = dist;
            best_off = at;
        } else if w >= rel_x {
            break;
        }
    }
    scroll_byte + best_off
}

/// Merges `full_text` into a tooltip's existing main text without duplicating
/// it. Returns `None` when no change is needed.
pub fn merge_tooltip(full_text: &[u8], existing_main: &[u8]) -> Option<Vec<u8>> {
    let color = game_text::color_state(full_text);
    let body = &full_text[..color.complete_len];
    let plain_full = game_text::plain(body);
    if plain_full.is_empty() {
        return None;
    }
    if existing_main.is_empty() {
        let mut out = Vec::with_capacity(body.len() + if color.unclosed { 2 } else { 0 });
        out.extend_from_slice(body);
        if color.unclosed {
            out.extend_from_slice(b"\xa7!");
        }
        return Some(out);
    }
    let plain_existing = game_text::plain(existing_main);
    if plain_existing.contains(&plain_full) {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() + existing_main.len() + 6);
    if !color.has_color {
        out.extend_from_slice(b"\xa7Y");
        out.extend_from_slice(body);
        out.extend_from_slice(b"\xa7!\n");
    } else {
        out.extend_from_slice(body);
        if color.unclosed {
            out.extend_from_slice(b"\xa7!");
        }
        out.push(b'\n');
    }
    out.extend_from_slice(existing_main);
    Some(out)
}

// Game-object helpers and hooks.

unsafe fn font_line_height(font_ptr: usize) -> i32 {
    let raw = *((font_ptr + font::LINE_HEIGHT) as *const i32);
    let scale = *((font_ptr + font::SCALE) as *const f32);
    (raw as f32 * scale) as i32
}

unsafe fn measure_width(font_ptr: usize, bytes: &[u8], formatting: u8) -> i32 {
    if bytes.is_empty() {
        return 0;
    }
    let vtable = *(font_ptr as *const *const usize);
    let get_width: FontGetWidth = std::mem::transmute(*vtable.add(font::GET_WIDTH / 8));
    get_width(font_ptr, bytes.as_ptr(), bytes.len() as i32, formatting)
}

unsafe fn is_single_line_edit_box(edit_box: usize) -> bool {
    if edit_box == 0 {
        return false;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    if *(edit_box as *const usize) != m.at(classes::EDIT_BOX) {
        return false;
    }
    if *((edit_box + edit_box::TEXT_NODE) as *const usize) == 0 {
        return false;
    }
    if *((edit_box + edit_box::PASSWORD) as *const u8) != 0 {
        return false;
    }
    if *((edit_box + edit_box::MASK_LEN) as *const usize) != 0 || *((edit_box + edit_box::MASKED_TEXT_LEN) as *const usize) != 0 {
        return false;
    }
    let inner = edit_box + edit_box::EDITOR;
    if *((inner + editor::NEWLINE_ON_ENTER) as *const u8) != 0 || *((inner + editor::MULTILINE) as *const u8) != 0 {
        return false;
    }
    if *((inner + editor::MAX_LINES) as *const i32) > 1 {
        return false;
    }
    let width = *((inner + editor::WIDTH) as *const u16) as i32;
    let height = *((inner + editor::HEIGHT) as *const u16) as i32;
    let font_ptr = *((inner + editor::FONT) as *const usize);
    if width <= 0 || font_ptr == 0 {
        return false;
    }
    let line_height = font_line_height(font_ptr);
    if line_height > 0 && height >= line_height * 3 {
        return false;
    }
    !game_string::text((inner + editor::TEXT) as *const u8).contains(&b'\n')
}

unsafe fn single_line_box_from_editor(inner: usize) -> Option<usize> {
    if inner < edit_box::EDITOR {
        return None;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    if *(inner as *const usize) != m.at(classes::EDITOR) {
        return None;
    }
    let edit_box = inner - edit_box::EDITOR;
    is_single_line_edit_box(edit_box).then_some(edit_box)
}

fn clamp_bounds(text: &[u8], state: Option<BoxState>) -> (usize, usize) {
    match state {
        Some(s) => {
            let scroll = game_text::floor_boundary(text, s.scroll_byte.min(text.len()));
            let end = game_text::floor_boundary(text, s.visible_end.min(text.len())).max(scroll);
            (scroll, end)
        }
        None => (0, text.len()),
    }
}

unsafe fn set_text_node_display(edit_box: usize, bytes: &[u8]) {
    let m = eu4_harmony_core_native::hooked_memory();
    let mut temp = game_string::empty();
    let temp_ptr = temp.as_mut_ptr() as usize;
    if !bytes.is_empty() && game_string::append_checked(&m, temp_ptr, bytes).is_err() {
        let _ = game_string::destroy_checked(&m, temp_ptr);
        return;
    }
    let text_node = *((edit_box + edit_box::TEXT_NODE) as *const usize);
    let vtable = *(text_node as *const *const usize);
    let set_text: SetNodeText = std::mem::transmute(*vtable.add(edit_box::TEXT_NODE_SET_TEXT / 8));
    let border = *((edit_box + edit_box::INSET_X[1]) as *const u64);
    let size_x = *((edit_box + edit_box::TEXT_SIZE_X) as *const u32);
    let size_y = *((edit_box + edit_box::TEXT_SIZE_Y) as *const u32);
    set_text(text_node, temp_ptr as *const u8, edit_box + edit_box::TEXTURE_NAME, edit_box + edit_box::FONT_NAME, size_x, size_y, border, 0, 0);
    let _ = game_string::destroy_checked(&m, temp_ptr);
}

unsafe fn refresh_single_line(edit_box: usize) -> bool {
    let inner = edit_box + edit_box::EDITOR;
    let full_text = game_string::text((inner + editor::TEXT) as *const u8);
    let focused = *((edit_box + edit_box::FOCUSED) as *const u8) != 0;
    let caret_col = (*((inner + editor::COLUMN) as *const u16) as usize).min(full_text.len());
    let box_width = *((inner + editor::WIDTH) as *const u16) as i32;
    let font_ptr = *((inner + editor::FONT) as *const usize);
    let formatting = *((inner + editor::FORMATTING) as *const u8);
    let mut measure = |slice: &[u8]| measure_width(font_ptr, slice, formatting);

    let prev = STATE.lock().unwrap_or_else(|e| e.into_inner()).get(&edit_box).copied();
    let (displayed, next) = if focused {
        let prev_scroll = prev.map_or(0, |s| s.scroll_byte);
        let (scroll, end) = scroll_viewport(full_text, caret_col, prev_scroll, box_width, CARET_MARGIN, &mut measure);
        (full_text[scroll..end].to_vec(), BoxState { scroll_byte: scroll, visible_end: end, truncated: false })
    } else {
        let (shown, truncated) = ellipsize(full_text, box_width, &mut measure);
        let visible_end = if truncated && shown.ends_with(b"...") && measure(b"...") <= box_width {
            shown.len().saturating_sub(3).min(full_text.len())
        } else {
            shown.len().min(full_text.len())
        };
        (shown, BoxState { scroll_byte: 0, visible_end, truncated })
    };

    STATE.lock().unwrap_or_else(|e| e.into_inner()).insert(edit_box, next);
    set_text_node_display(edit_box, &displayed);
    focused && prev.map(|s| s.scroll_byte) != Some(next.scroll_byte)
}

#[called_by_game]
unsafe extern "C" fn split_lines(inner: usize, text_ptr: *mut u8, out: usize) {
    let original = ORIGINAL_SPLIT_LINES.get();
    let no_wrap_ptr = (inner + editor::NO_WRAP) as *mut u8;
    let bypass = single_line_box_from_editor(inner).is_some() && *no_wrap_ptr == 0 && !game_string::text(text_ptr).contains(&b'\n');
    if bypass {
        *no_wrap_ptr = 1;
        original(inner, text_ptr, out);
        *no_wrap_ptr = 0;
    } else {
        original(inner, text_ptr, out);
    }
}

#[called_by_game]
unsafe extern "C" fn update_text(edit_box: usize) {
    if is_single_line_edit_box(edit_box) {
        let scroll_changed = eu4_harmony_core_base::guarded("edit box display update", || refresh_single_line(edit_box));
        if scroll_changed {
            let m = eu4_harmony_core_native::hooked_memory();
            let _ = UPDATE_CARET.call(&m, [edit_box]);
        }
    } else {
        STATE.lock().unwrap_or_else(|e| e.into_inner()).remove(&edit_box);
        ORIGINAL_UPDATE_TEXT.get()(edit_box);
    }
}

unsafe fn single_line_pixel_offset(
    inner: usize,
    edit_box: usize,
    col_offset: usize,
    extra_x: i32,
    out: *mut u16,
    cache_offset: usize,
    cache_key_offset: usize,
) -> *mut u16 {
    let full_text = game_string::text((inner + editor::TEXT) as *const u8);
    let font_ptr = *((inner + editor::FONT) as *const usize);
    let formatting = *((inner + editor::FORMATTING) as *const u8);
    let box_width = *((inner + editor::WIDTH) as *const u16) as i32;
    let state = STATE.lock().unwrap_or_else(|e| e.into_inner()).get(&edit_box).copied();
    let (scroll, visible_end) = clamp_bounds(full_text, state);
    let col = (*((inner + col_offset) as *const u16) as usize).min(full_text.len());
    let raw_x = if col <= scroll {
        0
    } else {
        let end = col.min(visible_end);
        measure_width(font_ptr, &full_text[scroll..end], formatting).min(box_width)
    };
    let font_x = *((font_ptr + font::OFFSET_X) as *const i32);
    let font_y = *((font_ptr + font::OFFSET_Y) as *const i32);
    let x = (raw_x + extra_x + font_x).clamp(0, u16::MAX as i32) as u16;
    let y = font_y.clamp(0, u16::MAX as i32) as u16;
    *out = x;
    *out.add(1) = y;
    let packed = (x as u32) | ((y as u32) << 16);
    *((inner + cache_offset) as *mut u32) = packed;
    *((inner + cache_key_offset) as *mut u32) = *((inner + col_offset) as *const u32);
    out
}

#[called_by_game]
unsafe extern "C" fn caret_pixel_offset(inner: usize, out: *mut u16) -> *mut u16 {
    if let Some(edit_box) = single_line_box_from_editor(inner) {
        return eu4_harmony_core_base::guarded("edit box caret offset", || {
            single_line_pixel_offset(inner, edit_box, editor::COLUMN, 0, out, editor::CARET_OFFSET_CACHE, editor::CARET_CACHE_KEY)
        });
    }
    ORIGINAL_CARET_OFFSET.get()(inner, out)
}

#[called_by_game]
unsafe extern "C" fn selection_pixel_offset(inner: usize, out: *mut u16) -> *mut u16 {
    if let Some(edit_box) = single_line_box_from_editor(inner) {
        return eu4_harmony_core_base::guarded("edit box selection offset", || {
            single_line_pixel_offset(inner, edit_box, editor::SELECTION_COLUMN, 3, out, editor::SELECTION_OFFSET_CACHE, editor::SELECTION_CACHE_KEY)
        });
    }
    ORIGINAL_SELECTION_OFFSET.get()(inner, out)
}

#[called_by_game]
unsafe extern "C" fn edit_box_click(edit_box: usize, pos: *mut [i32; 2]) {
    if !is_single_line_edit_box(edit_box) {
        ORIGINAL_CLICK.get()(edit_box, pos);
        return;
    }
    eu4_harmony_core_base::guarded("edit box click", || {
        let m = eu4_harmony_core_native::hooked_memory();
        let mut box_pos = [0i32; 2];
        if m.vslot(edit_box, edit_box::PLACE).and_then(|place| m.call(place, &[edit_box, box_pos.as_mut_ptr() as usize])).is_err() {
            return;
        }
        let rel_x = (*pos)[0] - box_pos[0];
        let rel_y = (*pos)[1] - box_pos[1];
        (*pos)[0] = rel_x;
        (*pos)[1] = rel_y;
        if rel_x >= 0 && rel_y >= 0 {
            let inner = edit_box + edit_box::EDITOR;
            let full_text = game_string::text((inner + editor::TEXT) as *const u8);
            let font_ptr = *((inner + editor::FONT) as *const usize);
            let formatting = *((inner + editor::FORMATTING) as *const u8);
            let state = STATE.lock().unwrap_or_else(|e| e.into_inner()).get(&edit_box).copied();
            let (scroll, visible_end) = clamp_bounds(full_text, state);
            let mut measure = |slice: &[u8]| measure_width(font_ptr, slice, formatting);
            let col = click_column(&full_text[scroll..visible_end], scroll, rel_x, &mut measure);
            *((inner + editor::LINE) as *mut u16) = 0;
            *((inner + editor::COLUMN) as *mut u16) = col.min(u16::MAX as usize) as u16;
        }
        refresh_single_line(edit_box);
        let _ = UPDATE_CARET.call(&m, [edit_box]);
    });
}

fn focus_after(call: &mut Call) {
    if call.faulted() {
        return;
    }
    let edit_box = call.arg(0);
    unsafe {
        if is_single_line_edit_box(edit_box) {
            refresh_single_line(edit_box);
            let _ = UPDATE_CARET.call(&call.memory(), [edit_box]);
        }
    }
}

fn blur_after(call: &mut Call) {
    if call.faulted() {
        return;
    }
    let edit_box = call.arg(0);
    if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&edit_box) {
        state.scroll_byte = 0;
    }
    unsafe {
        if is_single_line_edit_box(edit_box) {
            refresh_single_line(edit_box);
        }
    }
}

fn destroy_before(call: &mut Call) {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).remove(&call.arg(0));
}

/// Returns the merged native tooltip text when `target` is a live, visible,
/// unfocused, non-password single-line `CEditBox` whose displayed text is
/// currently ellipsized; `existing` is evaluated only when `target` is
/// truncated, and returning `None` skips the merge so an unreadable native
/// tooltip is never overwritten.
pub fn merged_tooltip(m: &Memory, target: usize, existing: &mut dyn FnMut() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let full = truncated_tooltip(m, target)?;
    let existing = existing()?;
    merge_tooltip(&full, &existing)
}

/// Returns the full text of `target` when it is a live, visible, unfocused,
/// non-password single-line `CEditBox` whose displayed text is currently
/// ellipsized.
fn truncated_tooltip(m: &Memory, target: usize) -> Option<Vec<u8>> {
    let truncated = STATE.lock().unwrap_or_else(|e| e.into_inner()).get(&target).is_some_and(|s| s.truncated);
    if !truncated {
        return None;
    }
    if m.ptr(target).ok()? != m.at(classes::EDIT_BOX) {
        return None;
    }
    if m.u8(target + element::VISIBLE).ok()? == 0 || m.u8(target + edit_box::FOCUSED).ok()? != 0 || m.u8(target + edit_box::PASSWORD).ok()? != 0 {
        return None;
    }
    let full = game_string::read(m, target + edit_box::EDITOR + editor::TEXT).ok()?;
    if full.is_empty() || full.contains(&b'\n') {
        return None;
    }
    Some(full)
}

pub fn points() -> Vec<Point> {
    vec![
        Point::replace(SPLIT_LINES, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "editor split lines", split_lines as SplitLines, &ORIGINAL_SPLIT_LINES),
        Point::replace(
            UPDATE_TEXT,
            "48 89 5c 24 18 48 89 74 24 20 55 57 41 54 41 56",
            "edit box update displayed text",
            update_text as UpdateText,
            &ORIGINAL_UPDATE_TEXT,
        ),
        Point::keep(UPDATE_CARET, "48 89 5c 24 20 55 56 57 41 56 41 57 48 8b ec 48", "edit box update caret"),
        Point::replace(
            CARET_PIXEL_OFFSET,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48",
            "editor caret pixel offset",
            caret_pixel_offset as PixelOffset,
            &ORIGINAL_CARET_OFFSET,
        ),
        Point::replace(
            SELECTION_PIXEL_OFFSET,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48",
            "editor selection pixel offset",
            selection_pixel_offset as PixelOffset,
            &ORIGINAL_SELECTION_OFFSET,
        ),
        Point::replace(EDIT_BOX_CLICK, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "edit box click", edit_box_click as EditBoxClick, &ORIGINAL_CLICK),
        Point::observe(EDIT_BOX_FOCUS, "40 57 48 83 ec 30 80 b9 61 02 00 00 00 48 8b f9", "edit box focus", 1, None, Some(focus_after)),
        Point::observe(EDIT_BOX_BLUR, "48 89 5c 24 10 57 48 83 ec 20 80 b9 70 02 00 00", "edit box blur", 1, None, Some(blur_after)),
        Point::observe(EDIT_BOX_DESTROY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "edit box destroy", 1, Some(destroy_before), None),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simple deterministic width model: 16 px per CJK/non-ASCII char, 8 px per ASCII char, 4 px per `.`.
    fn mock_width(bytes: &[u8]) -> i32 {
        game_text::chars(bytes)
            .map(|(c, _)| match c {
                '.' => 4,
                c if c.is_ascii() => 8,
                _ => 16,
            })
            .sum()
    }

    #[test]
    fn ellipsize_keeps_fitting_text_and_truncates_on_char_boundaries() {
        let name = game_text::from_str("弗里斯兰自由佣兵团"); // 9 * 16 = 144 px
                                                              // Fits exactly in 144 px without subtracting an extra "O" margin.
        let (shown, truncated) = ellipsize(&name, 144, &mut mock_width);
        assert_eq!((shown, truncated), (name.clone(), false));

        // 130 px box (unitname): 7 * 16 + 3 * 4 = 124 <= 130; 8 * 16 + 12 = 140 > 130.
        let (shown, truncated) = ellipsize(&name, 130, &mut mock_width);
        assert_eq!((game_text::to_utf8(&shown), truncated), ("弗里斯兰自由佣...".to_string(), true));

        // Ultra-narrow box smaller than "..." (12 px) still truncates cleanly.
        let (shown, truncated) = ellipsize(b"abcdef", 10, &mut mock_width);
        assert_eq!((shown, truncated), (b"a".to_vec(), true));

        // Empty text never truncates.
        assert_eq!(ellipsize(b"", 130, &mut mock_width), (Vec::new(), false));
    }

    #[test]
    fn scroll_viewport_follows_caret_and_pulls_left_on_delete() {
        let name = game_text::from_str("弗里斯兰自由佣兵团"); // 9 chars, 27 bytes, 144 px
                                                              // Caret at end (27) in 130 px box (usable = 126 px): needs scroll past 2 chars (7 * 16 = 112 <= 126).
        let (scroll, end) = scroll_viewport(&name, 27, 0, 130, 4, &mut mock_width);
        assert_eq!((scroll, end), (6, 27));
        assert_eq!(game_text::to_utf8(&name[scroll..end]), "斯兰自由佣兵团");

        // Moving caret left inside viewport keeps scroll stable.
        let (scroll2, end2) = scroll_viewport(&name, 9, scroll, 130, 4, &mut mock_width);
        assert_eq!((scroll2, end2), (6, 27));

        // Moving caret past left edge scrolls left to caret.
        let (scroll3, end3) = scroll_viewport(&name, 3, scroll2, 130, 4, &mut mock_width);
        assert_eq!((scroll3, end3), (3, 27)); // 8 * 16 = 128 <= 130
        assert_eq!(game_text::to_utf8(&name[scroll3..end3]), "里斯兰自由佣兵团");

        // Moving caret to 0 scrolls back to start and clips the right side cleanly to 130 px.
        let (scroll4, end4) = scroll_viewport(&name, 0, scroll3, 130, 4, &mut mock_width);
        assert_eq!((scroll4, end4), (0, 24)); // 8 * 16 = 128 <= 130
        assert_eq!(game_text::to_utf8(&name[scroll4..end4]), "弗里斯兰自由佣兵");

        // Deleting chars at the end pulls viewport back left when text now fits.
        let shorter = game_text::from_str("弗里斯兰自由佣"); // 7 * 16 = 112 <= 126
        assert_eq!(scroll_viewport(&shorter, shorter.len(), 6, 130, 4, &mut mock_width), (0, shorter.len()));
    }

    #[test]
    fn click_column_maps_relative_x_with_scroll_offset() {
        let name = game_text::from_str("弗里斯兰自由佣兵团");
        let visible = &name[6..27]; // "斯兰自由佣兵团"
                                    // Click at 0 -> start of scrolled slice (byte 6).
        assert_eq!(click_column(visible, 6, 0, &mut mock_width), 6);
        // Click at 7 px (closer to 0 than 16) -> byte 6; click at 9 px -> byte 9 (after "斯").
        assert_eq!(click_column(visible, 6, 7, &mut mock_width), 6);
        assert_eq!(click_column(visible, 6, 9, &mut mock_width), 9);
        // Click past the right end -> byte 27.
        assert_eq!(click_column(visible, 6, 200, &mut mock_width), 27);
    }

    #[test]
    fn merge_tooltip_handles_empty_existing_and_duplicate_cases() {
        let full = game_text::from_str("弗里斯兰自由佣兵团");
        assert_eq!(merge_tooltip(&full, b""), Some(full.clone()));

        let native = game_text::from_str("点击重命名军队");
        let merged = merge_tooltip(&full, &native).unwrap();
        assert_eq!(game_text::to_utf8(&merged), "§Y弗里斯兰自由佣兵团§!\n点击重命名军队");

        // Already contains the full name (even inside color codes): no duplication.
        let already = game_text::from_str("§G弗里斯兰自由佣兵团§!（佣兵）");
        assert_eq!(merge_tooltip(&full, &already), None);

        // Full text containing `§` is prepended without extra `§Y...§!` wrapping.
        let formatted = game_text::from_str("§R特殊§!名称");
        let merged_fmt = merge_tooltip(&formatted, &native).unwrap();
        assert_eq!(game_text::to_utf8(&merged_fmt), "§R特殊§!名称\n点击重命名军队");

        // Mixed-color text keeps its own formatting without prepending `§Y`.
        let mixed = game_text::from_str("士气 §G+10%§!");
        let merged_mixed = merge_tooltip(&mixed, &native).unwrap();
        assert_eq!(game_text::to_utf8(&merged_mixed), "士气 §G+10%§!\n点击重命名军队");

        // UTF-8 characters containing raw byte `0xA7` (such as `大` = `E5 A4 A7`)
        // are not mistaken for `§` color codes and still get the `§Y...§!` wrapper.
        let cjk_0xa7 = game_text::from_str("大明第一军团");
        assert!(cjk_0xa7.contains(&0xa7));
        let merged_cjk = merge_tooltip(&cjk_0xa7, &native).unwrap();
        assert_eq!(game_text::to_utf8(&merged_cjk), "§Y大明第一军团§!\n点击重命名军队");

        // Unclosed color codes are closed before both existing text and any
        // native delayed text that follows an empty main string.
        let unclosed = game_text::from_str("§R赤字");
        let merged_unclosed = merge_tooltip(&unclosed, &native).unwrap();
        assert_eq!(game_text::to_utf8(&merged_unclosed), "§R赤字§!\n点击重命名军队");
        let empty_unclosed = merge_tooltip(&unclosed, b"").unwrap();
        assert_eq!(game_text::to_utf8(&empty_unclosed), "§R赤字§!");

        // A dangling trailing `§` is trimmed so it cannot swallow `§!` or `\n`.
        let dangling = merge_tooltip(b"\xa7Rfoo\xa7", &native).unwrap();
        assert_eq!(game_text::to_utf8(&dangling), "§Rfoo§!\n点击重命名军队");
        let plain_dangling = merge_tooltip(b"foo\xa7", &native).unwrap();
        assert_eq!(game_text::to_utf8(&plain_dangling), "§Yfoo§!\n点击重命名军队");
        assert_eq!(merge_tooltip(b"foo\xa7", b""), Some(b"foo".to_vec()));
        assert_eq!(merge_tooltip(b"foo\xa7", b"foo"), None);
        assert_eq!(merge_tooltip(b"\xa7", &native), None);

        // Color-only text has no visible content and must not prepend a blank line
        // or populate an otherwise empty tooltip with invisible color escapes.
        for invisible in [b"\xa7R".as_slice(), b"\xa7!", b"\xa7R\xa7!", b"\xa7R\xa7"] {
            assert_eq!(merge_tooltip(invisible, &native), None);
            assert_eq!(merge_tooltip(invisible, b""), None);
        }
    }
}
