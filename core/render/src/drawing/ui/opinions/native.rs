#[cfg(test)]
mod tests;

use super::super::{fallback, installed, Refresh, OPINIONS};
use super::capture;
use super::rows::{Binding, BoundRow, Column, Filter, Pair, Step};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{
        campaign::Tag,
        gui::{
            diplomacy_page::{TAB, TARGET},
            functions::TEXT_SET,
        },
        list, Country, GuiListEntry, GuiWindow, World,
    },
    points::Point,
};

use std::{cell::RefCell, ffi::CStr};

const FILTER: usize = 0x9ac;
const QUERY: usize = 0xa78;
const SORT: usize = 0x9a8;
const REVERSE: usize = 0x9b5;
const ROW_INTERFACE: usize = 0x38;
const ROW_TARGET: usize = 0x140;
const ROW_COUNTRY: usize = 0x148;
const TOWARDS_TARGET: usize = 0x150;
const FROM_TARGET: usize = 0x154;
// Frame locals below RBP in the opinion list refresh.
const CURSOR: usize = 0x79;
const END: usize = 0x11;
const TAG: usize = 0x19;
const CACHE_FIRST: usize = 0xef41da;
const COPY_TEXT: usize = 0x152ad90;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0xefc090, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 e1", "diplomatic opinion refresh", &REFRESH),
        Point::keep(0xefc0b4, "83 b9 b8 09 00 00 01", "diplomatic opinion tab").uses(&[TAB]),
        Point::keep(0xefc1b1, "49 8b 85 38 01 00 00", "diplomatic opinion target").uses(&[TARGET]),
        Point::keep(0xefc416, "41 8b 8d ac 09 00 00", "diplomatic opinion filter").uses(&[FILTER]),
        Point::keep(0xefc349, "4d 8d 8d 78 0a 00 00", "diplomatic opinion query").uses(&[QUERY]),
        Point::keep(
            0xefc182,
            "41 80 bc 24 66 1e 00 00 07 75 15 41 80 bc 24 6f 1e 00 00 00 74 0a 49 8b 9c 24 68 1e 00 00 eb 08 49 8b 9c 24 60 1e 00 00",
            "opinion viewer in RBX",
        )
        .uses(&[World::IN_VIEW, World::PLAYER]),
        Point::keep(0xefc209, "49 8b 94 24 08 1d 00 00 48 89 55 87 49 63 84 24 14 1d 00 00 48 8d 04 c2 48 89 45 ef", "opinion candidate range")
            .uses(const { &[World::COUNTRIES, World::COUNTRIES_COUNT, CURSOR.wrapping_neg(), END.wrapping_neg()] }),
        Point::mid_hook(0xefc230, "48 8b 32 4c 8b 86 38 13 00 00", "diplomatic opinion candidate", &CANDIDATE).uses(&[Country::OWNED]),
        Point::keep(0xefc23a, "48 63 86 44 13 00 00", "native opinion visibility").uses(&[Country::OWNED_COUNT]),
        Point::keep(0xefc2b3, "4c 8d 66 20 49 8b 04 24", "diplomatic opinion candidate tag").uses(&[Country::TAG]),
        Point::keep(0xefc4f8, "49 8b 04 24 48 89 45 e7", "opinion candidate tag scratch slot").uses(const { &[TAG.wrapping_neg()] }),
        Point::keep(0xefc5e1, "48 85 ff 74 1c 48 8b 0f 48 8b 7f 10 4d 8b 04 24 49 8b 95 38 01 00 00 e8 73 77 ff ff", "bind a diplomatic opinion row"),
        Point::keep(0xefc745, "4d 8b 04 24 49 8b 95 38 01 00 00 49 8b ce e8 18 76 ff ff", "bind a new diplomatic opinion row"),
        Point::keep(
            0xefc767,
            "4c 8b 65 8f 48 8b 55 87 48 83 c2 08 48 89 55 87 4c 8b 7d b7 48 3b 55 ef 74 09 4c 8b 75 bf e9 a6 fa ff ff",
            "next diplomatic opinion candidate",
        ),
        Point::keep(0xefc78a, "48 85 ff 74 36 90", "remove surplus diplomatic opinion rows"),
        Point::mid_hook(0xef3dd3, "48 8b d8 45 33 c9", "diplomatic opinion country name", &NAME),
        Point::keep(0xef3dd9, "45 33 c0 33 d2 48 8d 4d 77 e8 b9 54 39 ff 45 33 c0 48 8b d0 48 8b cb e8 9b 6f 63 00", "native opinion name lookup and copy"),
        Point::keep(0xef3df5, "48 8b 46 50 4c 8b 68 58", "bind the country flag after copying the name"),
        Point::keep(COPY_TEXT, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 83 7a 18 10", "copy country name into a text box"),
        Point::mid_hook(0xef3ed7, "4c 89 be 40 01 00 00 4c 89 b6 48 01 00 00", "opinion row tags", &COLUMNS).uses(&[ROW_TARGET, ROW_COUNTRY]),
        Point::keep(0xef3ee5, "4c 8b 05 e4 99 44 01", "native opinion lookup"),
        Point::keep(0xef3f3b, "44 39 a6 50 01 00 00", "opinion towards the selected country").uses(&[TOWARDS_TARGET]),
        Point::keep(0xef44ba, "44 89 b6 54 01 00 00", "opinion from the selected country").uses(&[FROM_TARGET]),
        Point::keep(0xef3f48, "48 8b 4e 40 48 8b 01 48 8d 15 52 95 e4 00 ff 90 98 00 00 00", "opinion text lookup")
            .uses(&[GuiListEntry::WINDOW, GuiWindow::FIND_TEXT]),
        Point::keep(0xef44c1, "48 8b 4e 40 48 85 c9", "opinion row button refresh"),
        Point::keep(
            CACHE_FIRST,
            "44 89 a6 50 01 00 00 4c 8b be 40 01 00 00 4c 8b b6 48 01 00 00 4c 8b 05 da 96 44 01",
            "cache the first opinion and reload both row tags",
        )
        .uses(&[TOWARDS_TARGET, ROW_TARGET, ROW_COUNTRY]),
        Point::keep(0xefc79a, "48 8d 4b 38 48 8b 01", "opinion row list interface").uses(&[ROW_INTERFACE]),
        Point::keep(0xefc7c5, "49 8d 9f e0 00 00 00", "opinion list for sorting"),
        Point::mid_hook(0xefc7cc, "41 8b 8d a8 09 00 00", "diplomatic opinion ordering", &ORDER).uses(&[SORT]),
        Point::keep(0xefc7d3, "85 c9 74 2b 83 f9 01 75 7a", "native opinion order"),
        Point::keep(0xefc7e2, "41 80 bd b5 09 00 00 00", "diplomatic opinion direction").uses(&[REVERSE]),
        Point::keep(0xefc826, "48 8b 03 48 85 c0 74 28 48 8b 48 10 48 85 c9", "repair opinion list links").uses(&[list::NEXT]),
    ]
}

struct Walk {
    refresh: Refresh,
    binding: Binding,
}

thread_local! {
    static CURRENT: RefCell<Option<Walk>> = const { RefCell::new(None) };
}

fn select(refresh: Refresh, m: &Memory, view: usize) -> Result<Option<Walk>> {
    let filter = Filter::new(m.i32(view + FILTER)?);
    let target = Tag(m.u64(view + TARGET)?);
    let query = game_string::read(m, view + QUERY)?;
    if query.contains(&0) {
        return Err("unsupported opinion query".into());
    }
    // Sample again at each native entry, including edits and sort changes.
    // An earlier callback can have changed the world within the same frame.
    let sample = capture::read(&refresh, m, target, filter)?;
    let Some(binding) = sample.select(&OPINIONS, || refresh.valid(), query) else { return Ok(None) };
    Ok(Some(Walk { refresh, binding }))
}

replace_hook! {
    REFRESH(ctx) => {
        // A nested refresh may replace the page or its controls. Retire
        // the outer cursor too, so neither can consume the other's rows.
        let permit = Refresh::scheduled();
        if CURRENT.take().is_some() {
            fallback("diplomacy", "reentered");
            return Replace::Original;
        }
        let Some(permit) = permit else {
            fallback("diplomacy", "no_permit");
            return Replace::Original;
        };
        let m = hooked_memory();
        // The native routine immediately returns on another tab. There
        // is no opinion walk to sample or to fall back to in that case.
        match m.i32(ctx.rcx + TAB) {
            Ok(1) => {}
            Ok(_) => return Replace::Original,
            Err(_) => { fallback("diplomacy", "tab"); return Replace::Original; }
        }
        let plan = match select(permit, &m, ctx.rcx) {
            Ok(Some(plan)) => plan,
            Ok(None) => { fallback("diplomacy", "expired"); return Replace::Original; }
            Err(_error) => {
                fallback("diplomacy", "capture");
                #[cfg(feature = "dev")]
                log_once!("drawing: opinion capture failed: {}", _error);
                return Replace::Original;
            }
        };
        CURRENT.replace(Some(plan));
        let refresh: unsafe extern "C" fn(usize) = unsafe { REFRESH.original() };
        unsafe { refresh(ctx.rcx) };
        CURRENT.take();
        Replace::Return
    }
}

// The first lost row turns the rest of this walk over to the game.
// Further native candidates have no outstanding plan to reject.
fn abandon(reason: &'static str) {
    if CURRENT.take().is_some() {
        fallback("diplomacy", reason);
    }
}

mid_hook! {
    CANDIDATE(ctx) -> Native = 0xefc23a, Include = 0xefc5e1, Done = 0xefc78a => {
        let step = CURRENT.with_borrow_mut(|state| {
            let walk = state.as_mut().filter(|walk| walk.refresh.valid())?;
            let end = unsafe { *((ctx.rbp - END) as *const usize) };
            let target = unsafe { *((ctx.r13 + TARGET) as *const u64) };
            let bytes = end.checked_sub(ctx.rdx)?;
            if !bytes.is_multiple_of(8) {
                return None;
            }
            walk.binding.advance(Tag(ctx.rbx as u64), Tag(target), bytes / 8)
        });
        match step {
            Some(Step::Bind { skip, country }) => {
                // Both creation and reuse read [R12] by value. Keep the tag
                // in the native frame across constructors and nested calls.
                // Its normal loop increment then resumes at the right country
                // even if a callback revokes our cursor during binding.
                ctx.r12 = ctx.rbp - TAG;
                unsafe {
                    *(ctx.r12 as *mut u64) = country.0;
                    *((ctx.rbp - CURSOR) as *mut usize) = ctx.rdx + skip * 8;
                }
                Exit::Include
            }
            Some(Step::Done) => Exit::Done,
            None => {
                abandon("candidate");
                ctx.rsi = unsafe { *(ctx.rdx as *const usize) };
                ctx.r8 = unsafe { *((ctx.rsi + Country::OWNED) as *const usize) };
                Exit::Native
            }
        }
    }
}

fn current() -> bool {
    CURRENT.with_borrow(|state| state.as_ref().is_some_and(|walk| walk.refresh.valid()))
}

mid_hook! {
    NAME(ctx) -> Native = 0xef3dd9, Flag = 0xef3df5 => {
        ctx.rbx = ctx.rax;
        ctx.r9 = 0;
        // Only a changed country index reaches this point. Use the raw
        // display bytes from the same lookup as the native row, never its
        // folded search key. The setter copies even a non-inline name.
        let mut text = game_string::empty();
        let Some(()) = CURRENT.with_borrow(|state| {
            let walk = state.as_ref().filter(|walk| walk.refresh.valid())?;
            let name = walk.binding.name(Pair { target: Tag(ctx.r15 as u64), country: Tag(ctx.r14 as u64) })?;
            // Append only copies bytes. Drop the borrow before calling the
            // text box, which can in turn update other native controls.
            unsafe { game_string::append(text.as_mut_ptr() as usize, name) };
            Some(())
        }) else { abandon("name"); return Exit::Native };
        unsafe {
            let copy: unsafe extern "C" fn(usize, *const u8, u8) = std::mem::transmute(hooked_memory().at(COPY_TEXT));
            copy(ctx.rbx, text.as_ptr().cast(), 0);
            game_string::destroy(text.as_mut_ptr().cast());
        }
        #[cfg(feature = "dev")]
        log_once!("drawing: opinion names bound from captured display bytes");
        Exit::Flag
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Unchanged,
    Deferred,
    Written,
}

// Called inside the game's row setter. Only inline strings cross this ABI.
// The game moves the text into its control and clears the source.
unsafe fn set_column(m: &Memory, row: usize, at: usize, key: &CStr, column: Column, valid: impl Fn() -> bool) -> Change {
    if unsafe { *((row + at) as *const i32) } == column.value {
        return Change::Unchanged;
    }
    let window = unsafe { *((row + GuiListEntry::WINDOW) as *const usize) };
    let vtable = unsafe { *(window as *const usize) };
    let find: unsafe extern "C" fn(usize, *const std::ffi::c_char) -> usize = unsafe { *((vtable + GuiWindow::FIND_TEXT) as *const _) };
    let set: unsafe extern "C" fn(usize, *mut u8, u8) = unsafe { std::mem::transmute(m.at(TEXT_SET)) };
    let control = unsafe { find(window, key.as_ptr()) };
    if !valid() {
        return Change::Deferred;
    }
    let mut text = game_string::empty();
    unsafe {
        game_string::set_inline(text.as_mut_ptr().cast(), column.text());
        set(control, text.as_mut_ptr().cast(), 0);
    }
    Change::Written
}

mid_hook! {
    COLUMNS(ctx) -> Native = 0xef3ee5, Buttons = 0xef44c1, CacheFirst = CACHE_FIRST, CacheSecond = 0xef44ba => {
        // Replay both stores even on a miss. Click and tooltip callbacks
        // read these tags from the row, independently of the text cache.
        unsafe {
            *((ctx.rsi + ROW_TARGET) as *mut usize) = ctx.r15;
            *((ctx.rsi + ROW_COUNTRY) as *mut usize) = ctx.r14;
        }
        let Some(columns) = CURRENT.with_borrow_mut(|state| {
            let walk = state.as_mut().filter(|walk| walk.refresh.valid())?;
            walk.binding.columns(Pair { target: Tag(ctx.r15 as u64), country: Tag(ctx.r14 as u64) })
        }) else { abandon("columns"); return Exit::Native };
        let m = hooked_memory();
        match unsafe { set_column(&m, ctx.rsi, TOWARDS_TARGET, c"country_opinion", columns.towards, current) } {
            Change::Deferred => { abandon("setter"); return Exit::Native; },
            Change::Unchanged => {}
            Change::Written => {
                // The setter may have pumped a nested refresh. Complete the
                // exact native cache store even then. The game reloads both
                // tags and computes the other column from the current row.
                if !current() {
                    abandon("setter");
                    ctx.r12 = columns.towards.value as u32 as usize;
                    ctx.rbx = usize::MAX;
                    return Exit::CacheFirst;
                }
                unsafe { *((ctx.rsi + TOWARDS_TARGET) as *mut i32) = columns.towards.value };
            }
        }
        match unsafe { set_column(&m, ctx.rsi, FROM_TARGET, c"country_opinion_2", columns.from, current) } {
            Change::Deferred => { abandon("setter"); Exit::Native },
            Change::Unchanged => Exit::Buttons,
            Change::Written => {
                // No further captured values are needed. Resume the native
                // cache store and both button updates unconditionally.
                ctx.r14 = columns.from.value as u32 as usize;
                Exit::CacheSecond
            }
        }
    }
}

fn ordered_nodes(binding: &Binding, m: &Memory, head: usize, sort: i32, reverse: bool) -> Option<Vec<usize>> {
    let mut position = binding.positions(sort, reverse)?;
    let mut nodes = vec![0; binding.selection.count];
    let mut node = m.ptr(head).ok()?;
    for _ in 0..nodes.len() {
        let item = m.ptr(node).ok()?.checked_sub(ROW_INTERFACE)?;
        let bound = BoundRow {
            pair: Pair { target: Tag(m.u64(item + ROW_TARGET).ok()?), country: Tag(m.u64(item + ROW_COUNTRY).ok()?) },
            towards: m.i32(item + TOWARDS_TARGET).ok()?,
            from: m.i32(item + FROM_TARGET).ok()?,
        };
        nodes[position(bound)?] = node;
        node = m.ptr(node + list::NEXT).ok()?;
    }
    (node == 0).then_some(nodes)
}

// One sample per filter, search state, column and direction. Read the
// verified chain after installation, including both signed columns. The
// digest excludes native addresses so separate games can be compared.
#[cfg(feature = "dev")]
fn log_application(m: &Memory, binding: &Binding, nodes: &[usize], sort: i32, reverse: bool) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let selection = &binding.selection;
    let filter = selection.filter;
    let searching = selection.searching;
    let bit = 1 << (filter * 8 + usize::from(searching) * 4 + sort as usize * 2 + usize::from(reverse));
    if SEEN.fetch_or(bit, Ordering::Relaxed) & bit != 0 {
        return Ok(());
    }
    let mut digest = 0xcbf29ce484222325u64;
    let mut first = None;
    let mut last = None;
    for &node in nodes {
        let item = m.ptr(node)?.checked_sub(ROW_INTERFACE).ok_or("missing opinion row")?;
        let country = Tag(m.u64(item + ROW_COUNTRY)?);
        first.get_or_insert(country.index());
        last = Some(country.index());
        for value in [m.u64(item + ROW_TARGET)?, country.0, m.u64(item + TOWARDS_TARGET)?] {
            for byte in value.to_le_bytes() {
                digest = (digest ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
        }
    }
    log!(
        "drawing: opinion selection applied (filter {filter}, search {searching}, {} rows from {} candidates) sort={sort} reverse={reverse} first={first:?} last={last:?} digest={digest:016x}",
        nodes.len(),
        selection.ordinal.len()
    );
    Ok(())
}

mid_hook! {
    ORDER(ctx) -> Native = 0xefc7d3, Relink = 0xefc826 => {
        ctx.rcx = unsafe { *((ctx.r13 + SORT) as *const u32) } as usize;
        let Some(Walk { refresh, binding }) = CURRENT.take() else { return Exit::Native };
        if !refresh.valid() {
            fallback("diplomacy", "expired");
            return Exit::Native;
        }
        let reverse = unsafe { *((ctx.r13 + REVERSE) as *const u8) } != 0;
        let Some(nodes) = ordered_nodes(&binding, &hooked_memory(), ctx.rbx, ctx.rcx as i32, reverse) else {
            fallback("diplomacy", "order");
            #[cfg(feature = "dev")]
            log_once!("drawing: using native diplomatic opinion order (sort {}, {} candidates, {}/{} rows)", ctx.rcx as i32, binding.next, binding.applied, binding.selection.count);
            return Exit::Native;
        };
        // No writes until every node matches. As in the native merge,
        // install only forward links and let the game repair prev and tail.
        let mut next = 0;
        for &node in nodes.iter().rev() {
            unsafe { *((node + list::NEXT) as *mut usize) = next };
            next = node;
        }
        unsafe { *(ctx.rbx as *mut usize) = next };
        OPINIONS.applied(nodes.len());
        installed("diplomacy");
        #[cfg(feature = "dev")]
        let _ = log_application(&hooked_memory(), &binding, &nodes, ctx.rcx as i32, reverse);
        Exit::Relink
    }
}
