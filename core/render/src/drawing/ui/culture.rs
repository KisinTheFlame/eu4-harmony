//! The government view still chooses the child window and the refresh
//! cadence. Prepare only the two ordered input lists that its row builders
//! consume, before the native sort, scroll restoration and button binding.
mod arrays;
mod capture;
mod initial;
#[cfg(test)]
mod tests;

use super::{active, Page, CULTURE};
use capture::{capture, prefetch, Mode};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::hooked_memory;
use eu4_harmony_core_native::objects::Country;
use eu4_harmony_core_native::points::Point;
use std::collections::HashSet;
use std::sync::Arc;

/// A dense ordinal in one capture. A new capture with the same equality
/// relationships can reuse the plan even if every native address changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Id(u32);

#[derive(PartialEq, Eq)]
pub(super) struct Core {
    owned: bool,
    culture: Id,
    in_group: bool,
}

#[derive(PartialEq, Eq)]
pub(super) struct Owned {
    colonial: bool,
    culture: Id,
    group: Id,
}

#[derive(PartialEq, Eq)]
pub(super) enum Input {
    Ordinary { primary: Id, members: Option<Vec<Id>>, promoted: Vec<Id>, cores: Vec<Core> },
    Assimilation(Vec<Owned>),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Output {
    cultures: Vec<Id>,
    // Accepted cultures in the ordinary view, groups in the assimilation view.
    related: Vec<Id>,
}

pub(super) fn compute(input: &Input) -> Output {
    let mut cultures = vec![];
    let mut related = vec![];
    let mut seen = HashSet::new();
    match input {
        Input::Ordinary { primary, members, promoted, cores } => {
            // Native group order is copied verbatim. Only promotions
            // suppress duplicates against that initial list.
            related = members.clone().unwrap_or_else(|| vec![*primary]);
            seen.extend(related.iter().copied());
            related.extend(promoted.iter().copied().filter(|id| seen.insert(*id)));

            // The other list tests the group pointer, even for an invalid
            // group. It never tests membership of the first list itself.
            seen.clear();
            seen.insert(*primary);
            seen.extend(promoted.iter().copied());
            for core in cores {
                if core.owned && !core.in_group && seen.insert(core.culture) {
                    cultures.push(core.culture);
                }
            }
        }
        Input::Assimilation(owned) => {
            let mut groups = HashSet::new();
            for province in owned {
                if !province.colonial && seen.insert(province.culture) {
                    cultures.push(province.culture);
                    if groups.insert(province.group) {
                        related.push(province.group);
                    }
                }
            }
        }
    }
    Output { cultures, related }
}

const WINDOW: usize = 0xa0;
const ACCEPTED_LIST: usize = 0x6e8;
const OTHER_LIST: usize = 0x778;
const ACCEPTED_SLOT: usize = 0xc0;
const OTHER_SLOT: usize = 0xc8;
const CULTURES: usize = 0x20;
const ACCEPTED: usize = 0x20;
const GROUPS: usize = 0x60;
const UPDATE: usize = 0xf3596c;
const REFRESH: usize = 0xf37bab;
const NATIVE_ORDINARY: usize = 0xf39bf5;
const NATIVE_ASSIMILATION: usize = 0xf3a3ba;
const APPLY_ORDINARY: usize = 0xf39f13;
const APPLY_ASSIMILATION: usize = 0xf3a4e6;

pub(super) fn points() -> Vec<Point> {
    let mut points = capture::points();
    points.extend(initial::points());
    points.extend([
        Point::keep(0xf3595d, "4c 8b 2c d0 4c 89 6d 90", "government update country"),
        Point::mid_hook(0xf35965, "48 8b 89 a0 00 00 00", "prepare cultures before government controls update", &PREFETCH_UPDATE).uses(&[WINDOW]),
        Point::keep(UPDATE, "48 8b 01 48 8d 15 8a ac e0 00", "look up government change control"),
        Point::keep(0xf37b95, "48 8b 14 c8 48 8b 42 20 49 89 86 d8 06 00 00", "government refresh country"),
        Point::mid_hook(0xf37ba4, "48 8b 9a 28 12 00 00", "prepare cultures before the primary culture label", &PREFETCH_REFRESH).uses(&[Country::PRIMARY_CULTURE]),
        Point::keep(REFRESH, "48 8d 53 68", "read the primary culture name"),
        Point::keep(0xf399e0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 98 48 81 ec 68 01 00 00 4c 8b e1", "ordinary culture frame and page"),
        Point::keep(0xf39ba3, "48 8b 15 26 3d 40 01 49 8b 84 24 d8 06 00 00 48 c1 e8 20 48 0f bf c8 48 8b 82 18 01 00 00 4c 8b 2c c8", "ordinary list country"),
        Point::keep(0xf39bcf, "0f 11 45 e0 48 c7 45 f0 0c 00 00 00 48 8d 3d 9e 09 d0 00 48 89 7d e0 48 8d 45 f8 48 89 45 e8", "empty other cultures array").uses(&[arrays::INLINE]),
        Point::mid_hook(0xf39bee, "48 8d 55 e0 49 8b cd", "ordinary government culture lists", &ORDINARY),
        Point::keep(NATIVE_ORDINARY, "e8 76 28 3c ff", "collect other cultures"),
        Point::keep(0xf39bfa, "49 8b 84 24 78 07 00 00 48 89 85 c8 00 00 00 49 8b 84 24 e8 06 00 00 48 89 85 c0 00 00 00", "save the two list controls").uses(&[OTHER_LIST, OTHER_SLOT, ACCEPTED_LIST, ACCEPTED_SLOT]),
        Point::keep(0xf39c18, "0f 57 c0 0f 11 44 24 20 48 c7 44 24 30 0c 00 00 00 48 89 7c 24 20 48 8d 44 24 38 48 89 44 24 28", "empty accepted cultures array").uses(&[ACCEPTED, arrays::INLINE]),
        Point::keep(APPLY_ORDINARY, "4c 89 a5 b0 00 00 00 4c 8d 4c 24 20 4c 8b 85 c0 00 00 00 49 8d 94 24 e8 06 00 00 48 8d 8d b0 00 00 00 e8 a6 00 00 00 4c 8d 4d e0 4c 8b 85 c8 00 00 00 49 8d 94 24 78 07 00 00 48 8d 8d b0 00 00 00 e8 87 00 00 00", "update accepted cultures then other cultures"),
        Point::keep(0xf3a36d, "0f 57 c0 0f 11 45 e0 48 c7 45 f0 0c 00 00 00 48 8d 05 fd 01 d0 00 48 89 45 e0 48 8d 45 f8 48 89 45 e8 0f 11 44 24 60 48 c7 44 24 70 0c 00 00 00 48 8d 05 c4 01 d0 00 48 89 44 24 60 48 8d 44 24 78 48 89 44 24 68", "empty assimilation culture and group arrays").uses(&[GROUPS, arrays::INLINE]),
        Point::keep(0xf39f6b, "48 8d 44 24 38 48 8b 4c 24 28 48 3b c8 74 0a 48 85 c9 74 05 e8 6c f5 7f 00", "release non-inline accepted rows"),
        Point::keep(0xf39fa2, "48 8d 45 f8 48 8b 4d e8 48 3b c8 74 0a 48 85 c9 74 05 e8 37 f5 7f 00", "release non-inline other rows"),
        Point::keep(0xf3a140, "48 8b c4 48 89 58 10 48 89 70 18 48 89 78 20 48 89 48 08 55 41 54 41 55 41 56 41 57 48 8d 6c 24 80 48 81 ec 80 01 00 00 0f 29 70 c8 0f 29 78 b8", "assimilation frame and saved page"),
        Point::keep(0xf3a170, "4c 8b f9 48 8b 3d 56 37 40 01 48 8b 81 d8 06 00 00 48 c1 e8 20 48 0f bf d0 48 8b 87 18 01 00 00 4c 8b 34 d0", "assimilation page and country"),
        Point::mid_hook(0xf3a194, "48 8b 89 a0 00 00 00", "prepare assimilation while switching children", &PREFETCH_ASSIMILATION).uses(&[WINDOW]),
        Point::keep(0xf3a19b, "48 8b 01 48 8b b8 80 01 00 00", "look up culture children"),
        Point::mid_hook(0xf3a3b3, "48 8d 55 e0 49 8b ce", "government assimilation culture and group lists", &ASSIMILATION),
        Point::keep(NATIVE_ASSIMILATION, "e8 41 22 3c ff", "collect assimilation cultures"),
        Point::keep(APPLY_ASSIMILATION, "8b 4d f4 48 8b 75 e8 4c 8b bd b0 00 00 00", "reload assimilation culture count, data and page"),
        Point::keep(0xf3a80a, "48 8d 44 24 78 48 8b 4c 24 68 48 3b c8 74 0a 48 85 c9 74 05 e8 cd ec 7f 00", "release non-inline assimilation groups"),
        Point::keep(0xf3a846, "48 8d 45 f8 48 8b 4d e8 48 3b c8 74 0a 48 85 c9 74 05 e8 93 ec 7f 00", "release non-inline assimilation cultures"),
    ]);
    points
}

mid_hook! {
    PREFETCH_UPDATE(ctx) -> Continue = UPDATE => {
        prefetch(ctx.r13);
        ctx.rcx = unsafe { *((ctx.rcx + WINDOW) as *const usize) };
        Exit::Continue
    }
}

mid_hook! {
    PREFETCH_REFRESH(ctx) -> Continue = REFRESH => {
        prefetch(ctx.rdx);
        ctx.rbx = unsafe { *((ctx.rdx + Country::PRIMARY_CULTURE) as *const usize) };
        Exit::Continue
    }
}

mid_hook! {
    PREFETCH_ASSIMILATION(ctx) -> Continue = 0xf3a19b => {
        // The native dispatch has already checked government and mechanic
        // and resolved the final country, even when the page tag changed.
        let page = ctx.r15;
        if active() || initial::active(page) {
            if let Some(country) = Country::from_addr(ctx.r14) {
                match capture::assimilation(&hooked_memory(), page, country) {
                    Ok(Some(input)) if initial::active(page) => CULTURE.prefetch(input, || initial::active(page)),
                    Ok(Some(input)) => CULTURE.prefetch(input, active),
                    Ok(None) => {
                        #[cfg(feature = "dev")]
                        log_once!("drawing: assimilation refresh skipped by native gate");
                    }
                    Err(_e) => {
                        #[cfg(feature = "dev")]
                        log_once!("drawing: assimilation capture unavailable: {_e}");
                    }
                }
            }
        }
        ctx.rcx = unsafe { *((ctx.rcx + WINDOW) as *const usize) };
        Exit::Continue
    }
}

fn rows(page: &Page<Input, Output>, input: Input, initial: Option<impl FnOnce() -> bool>) -> Option<Arc<Output>> {
    if let Some(valid) = initial {
        // The native gate has closed for this value. A second calculation
        // after a miss would have no consumer.
        page.ready_only(input, valid)
    } else {
        page.request(input, active)
    }
}

fn prepare(mode: Mode, page: usize, country: usize, vtable: usize) -> Result<Option<arrays::Pair>> {
    let constructing = matches!(mode, Mode::Assimilation) && initial::active(page);
    if !constructing && !active() {
        return Ok(None);
    }
    let m = hooked_memory();
    let country = Country::from_addr(country).ok_or("missing government country")?;
    let snapshot = capture(&m, mode, country)?;
    let rows = rows(&CULTURE, snapshot.input, constructing.then_some(|| initial::active(page)));
    let Some(rows) = rows else {
        #[cfg(feature = "dev")]
        if matches!(mode, Mode::Assimilation) {
            log!("drawing: assimilation rows not ready, using native collector (construction={constructing})");
        }
        return Ok(None);
    };
    let pair = arrays::Pair::new(&m, &rows, &snapshot.objects)?;
    #[cfg(feature = "dev")]
    capture::verify(&m, mode, country, vtable, &pair)?;
    #[cfg(not(feature = "dev"))]
    let _ = vtable;
    Ok(Some(pair))
}

mid_hook! {
    ORDINARY(ctx) -> Native = NATIVE_ORDINARY, Apply = APPLY_ORDINARY => {
        ctx.rdx = ctx.rbp - CULTURES;
        ctx.rcx = ctx.r13;
        match prepare(Mode::Ordinary, ctx.r12, ctx.r13, ctx.rdi) {
            Ok(Some(pair)) => unsafe {
                // At this point the native function has built only the
                // second array. Both use the same vtable in RDI.
                *((ctx.rbp + ACCEPTED_SLOT) as *mut usize) = *((ctx.r12 + ACCEPTED_LIST) as *const usize);
                *((ctx.rbp + OTHER_SLOT) as *mut usize) = *((ctx.r12 + OTHER_LIST) as *const usize);
                pair.install(ctx, Mode::Ordinary);
                Exit::Apply
            },
            Err(e) => { log_once!("drawing: ordinary cultures unavailable: {e}"); Exit::Native }
            Ok(None) => Exit::Native,
        }
    }
}

mid_hook! {
    ASSIMILATION(ctx) -> Native = NATIVE_ASSIMILATION, Apply = APPLY_ASSIMILATION => {
        ctx.rdx = ctx.rbp - CULTURES;
        ctx.rcx = ctx.r14;
        let table = unsafe { *(ctx.rdx as *const usize) };
        match prepare(Mode::Assimilation, ctx.r15, ctx.r14, table) {
            Ok(Some(pair)) => unsafe {
                pair.install(ctx, Mode::Assimilation);
                Exit::Apply
            },
            Err(e) => { log_once!("drawing: assimilation cultures unavailable: {e}"); Exit::Native }
            Ok(None) => Exit::Native,
        }
    }
}
