use super::super::{active, Page, OPINIONS};
use super::{capture, Column, Filter, Input, Request, Selection};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string, hooked_memory,
    memory::Memory,
    objects::{
        campaign::Tag,
        gui::{functions::TEXT_SET, list_entry, window},
        list, Country,
    },
    points::Point,
};
use std::{cell::RefCell, ffi::CStr, sync::Arc};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

const TAB: usize = 0x9b8;
const TARGET: usize = 0x138;
const FILTER: usize = 0x9ac;
const QUERY: usize = 0xa78;
const SORT: usize = 0x9a8;
const REVERSE: usize = 0x9b5;
const ROW_INTERFACE: usize = 0x38;
const ROW_TARGET: usize = 0x140;
const ROW_COUNTRY: usize = 0x148;
const TOWARDS_TARGET: usize = 0x150;
const FROM_TARGET: usize = 0x154;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0xefc090, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 e1", "diplomatic opinion refresh", &REFRESH),
        Point::keep(0xefc0b4, "83 b9 b8 09 00 00 01", "diplomatic opinion tab").uses(&[TAB]),
        Point::keep(0xefc1b1, "49 8b 85 38 01 00 00", "diplomatic opinion target").uses(&[TARGET]),
        Point::keep(0xefc416, "41 8b 8d ac 09 00 00", "diplomatic opinion filter").uses(&[FILTER]),
        Point::keep(0xefc349, "4d 8d 8d 78 0a 00 00", "diplomatic opinion query").uses(&[QUERY]),
        Point::mid_hook(0xefc230, "48 8b 32 4c 8b 86 38 13 00 00", "diplomatic opinion candidate", &CANDIDATE).uses(&[Country::OWNED]),
        Point::keep(0xefc23a, "48 63 86 44 13 00 00", "native opinion visibility").uses(&[Country::OWNED_COUNT]),
        Point::keep(0xefc2b3, "4c 8d 66 20 49 8b 04 24", "diplomatic opinion candidate tag").uses(&[Country::TAG]),
        Point::keep(0xefc5e1, "48 85 ff 74 1c 48 8b 0f 48 8b 7f 10 4d 8b 04 24 49 8b 95 38 01 00 00 e8 73 77 ff ff", "bind a diplomatic opinion row"),
        Point::keep(0xefc76f, "48 83 c2 08 48 89 55 87", "next diplomatic opinion candidate"),
        Point::mid_hook(0xef3ed7, "4c 89 be 40 01 00 00 4c 89 b6 48 01 00 00", "opinion row tags", &COLUMNS).uses(&[ROW_TARGET, ROW_COUNTRY]),
        Point::keep(0xef3ee5, "4c 8b 05 e4 99 44 01", "native opinion lookup"),
        Point::keep(0xef3f3b, "44 39 a6 50 01 00 00", "opinion towards the selected country").uses(&[TOWARDS_TARGET]),
        Point::keep(0xef44ba, "44 89 b6 54 01 00 00", "opinion from the selected country").uses(&[FROM_TARGET]),
        Point::keep(0xef3f48, "48 8b 4e 40 48 8b 01 48 8d 15 52 95 e4 00 ff 90 98 00 00 00", "opinion text lookup")
            .uses(&[list_entry::WINDOW, window::FIND_TEXT]),
        Point::keep(0xef44c1, "48 8b 4e 40 48 85 c9", "opinion row button refresh"),
        Point::keep(0xefc79a, "48 8d 4b 38 48 8b 01", "opinion row list interface").uses(&[ROW_INTERFACE]),
        Point::keep(0xefc7c5, "49 8d 9f e0 00 00 00", "opinion list for sorting"),
        Point::mid_hook(0xefc7cc, "41 8b 8d a8 09 00 00", "diplomatic opinion ordering", &ORDER).uses(&[SORT]),
        Point::keep(0xefc7d3, "85 c9 74 2b 83 f9 01 75 7a", "native opinion order"),
        Point::keep(0xefc7e2, "41 80 bd b5 09 00 00 00", "diplomatic opinion direction").uses(&[REVERSE]),
        Point::keep(0xefc826, "48 8b 03 48 85 c0 74 28 48 8b 48 10 48 85 c9", "repair opinion list links").uses(&[list::NEXT]),
    ]
}

struct Refresh {
    selection: Arc<Selection>,
    next: usize,
    applied: usize,
}

thread_local! {
    static CURRENT: RefCell<Option<Refresh>> = const { RefCell::new(None) };
}

fn select(m: &Memory, view: usize) -> Result<Option<Refresh>> {
    if !active() || m.i32(view + TAB)? != 1 {
        return Ok(None);
    }
    let filter = Filter::new(m.i32(view + FILTER)?);
    let target = Tag(m.u64(view + TARGET)?);
    let query = game_string::read(m, view + QUERY)?;
    if query.contains(&0) {
        return Ok(None);
    }
    select_rows(&OPINIONS, active, target, filter, query, |filter| capture::read(m, target, filter))
}

fn select_rows(
    page: &Page<Request, Selection>,
    valid: impl Fn() -> bool,
    target: Tag,
    mut filter: Filter,
    query: Vec<u8>,
    sample: impl FnOnce(&mut Filter) -> Result<Input>,
) -> Result<Option<Refresh>> {
    // Overlap search and grouping with the live sample. Do not trust
    // the previous sample, even on a second refresh in the same frame.
    let previous = page.previous(|last| {
        if last.source.input.target != target {
            return None;
        }
        if let Some(edit) = last.edit(&filter, &query) {
            page.prefetch(edit, &valid);
        }
        Some(last.source.clone())
    });
    let input = sample(&mut filter)?;
    let request = Request::checked(previous, input, filter, query);
    Ok(page.request(request, valid).map(|selection| Refresh { selection, next: 0, applied: 0 }))
}

replace_hook! {
    REFRESH(ctx) => {
        // A nested refresh may replace the page or its controls. Retire
        // the outer cursor too, so neither can consume the other's rows.
        if CURRENT.take().is_some() {
            return Replace::Original;
        }
        let plan = match select(&hooked_memory(), ctx.rcx) {
            Ok(Some(plan)) => plan,
            Ok(None) => return Replace::Original,
            Err(_error) => {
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

mid_hook! {
    CANDIDATE(ctx) -> Native = 0xefc23a, Include = 0xefc5e1, Skip = 0xefc76f => {
        ctx.rsi = unsafe { *(ctx.rdx as *const usize) };
        let include = CURRENT.with_borrow_mut(|state| {
            let refresh = state.as_mut()?;
            let index = refresh.next;
            let table = &refresh.selection.table;
            if !active() || !table.slots.get(index).is_some_and(|slot| {
                slot.tag.0 == unsafe { *((ctx.rsi + Country::TAG) as *const u64) }
            }) {
                *state = None;
                return None;
            }
            refresh.next += 1;
            Some(refresh.selection.ordinal[index].is_some())
        });
        match include {
            Some(true) => {
                ctx.r12 = ctx.rsi + Country::TAG;
                Exit::Include
            }
            Some(false) => Exit::Skip,
            None => {
                ctx.r8 = unsafe { *((ctx.rsi + Country::OWNED) as *const usize) };
                Exit::Native
            }
        }
    }
}

// Called inside the game's row setter. Only inline strings cross this ABI.
// The game moves the text into its control and clears the source.
unsafe fn set_column(m: &Memory, row: usize, at: usize, key: &CStr, column: Column) {
    let cached = (row + at) as *mut i32;
    if unsafe { *cached } == column.value {
        return;
    }
    let window = unsafe { *((row + list_entry::WINDOW) as *const usize) };
    let vtable = unsafe { *(window as *const usize) };
    let find: unsafe extern "C" fn(usize, *const std::ffi::c_char) -> usize = unsafe { *((vtable + window::FIND_TEXT) as *const _) };
    let set: unsafe extern "C" fn(usize, *mut u8, u8) = unsafe { std::mem::transmute(m.at(TEXT_SET)) };
    let mut text = game_string::empty();
    unsafe {
        game_string::set_inline(text.as_mut_ptr().cast(), column.text());
        set(find(window, key.as_ptr()), text.as_mut_ptr().cast(), 0);
        *cached = column.value;
    }
}

mid_hook! {
    COLUMNS(ctx) -> Native = 0xef3ee5, Buttons = 0xef44c1 => {
        // Replay both stores even on a miss. Click and tooltip callbacks
        // read these tags from the row, independently of the text cache.
        unsafe {
            *((ctx.rsi + ROW_TARGET) as *mut usize) = ctx.r15;
            *((ctx.rsi + ROW_COUNTRY) as *mut usize) = ctx.r14;
        }
        let Some(columns) = CURRENT.with_borrow_mut(|state| {
            let refresh = state.as_mut()?;
            let table = &refresh.selection.table;
            let index = refresh.next.checked_sub(1)?;
            let slot = table.slots.get(index)?;
            if !active() || table.target.0 != ctx.r15 as u64 || slot.tag.0 != ctx.r14 as u64
                || refresh.selection.ordinal[index] != Some(refresh.applied) {
                return None;
            }
            let row = slot.row.as_ref()?;
            refresh.applied += 1;
            Some(Columns { towards: row.towards_target, from: row.from_target })
        }) else { return Exit::Native };
        let m = hooked_memory();
        unsafe {
            set_column(&m, ctx.rsi, TOWARDS_TARGET, c"country_opinion", columns.towards);
            set_column(&m, ctx.rsi, FROM_TARGET, c"country_opinion_2", columns.from);
        }
        Exit::Buttons
    }
}

struct Columns {
    towards: Column,
    from: Column,
}

impl Refresh {
    fn ordered_nodes(&self, m: &Memory, head: usize, sort: i32, reverse: bool) -> Option<Vec<usize>> {
        let selection = &self.selection;
        if self.next != selection.table.slots.len() || self.applied != selection.count {
            return None;
        }
        let mut order = selection.order(sort, reverse)?;
        let mut nodes = vec![0; selection.count];
        let mut seen = vec![false; selection.count];
        let mut node = m.ptr(head).ok()?;
        for _ in 0..selection.count {
            let item = m.ptr(node).ok()?.checked_sub(ROW_INTERFACE)?;
            let country = m.u64(item + ROW_COUNTRY).ok()?;
            let &index = selection.table.by_tag.get(&country)?;
            let ordinal = selection.ordinal[index]?;
            if std::mem::replace(&mut seen[ordinal], true) {
                return None;
            }
            let row = selection.table.slots[index].row.as_ref()?;
            if m.u64(item + ROW_TARGET).ok()? != selection.table.target.0
                || m.i32(item + TOWARDS_TARGET).ok()? != row.towards_target.value
                || m.i32(item + FROM_TARGET).ok()? != row.from_target.value
            {
                return None;
            }
            nodes[order(index)] = node;
            node = m.ptr(node + list::NEXT).ok()?;
        }
        if node != 0 {
            return None;
        }
        Some(nodes)
    }
}

mid_hook! {
    ORDER(ctx) -> Native = 0xefc7d3, Relink = 0xefc826 => {
        ctx.rcx = unsafe { *((ctx.r13 + SORT) as *const u32) } as usize;
        let Some(refresh) = CURRENT.take() else { return Exit::Native };
        if !active() {
            return Exit::Native;
        }
        let reverse = unsafe { *((ctx.r13 + REVERSE) as *const u8) } != 0;
        let Some(nodes) = refresh.ordered_nodes(&hooked_memory(), ctx.rbx, ctx.rcx as i32, reverse) else {
            #[cfg(feature = "dev")]
            log_once!("drawing: using native diplomatic opinion order (sort {}, {} candidates, {}/{} rows)", ctx.rcx as i32, refresh.next, refresh.applied, refresh.selection.count);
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
        #[cfg(feature = "dev")]
        refresh.selection.log_application();
        Exit::Relink
    }
}
