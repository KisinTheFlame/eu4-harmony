//! Only the mask flag is needed by the simulation's minimap.
use super::{on_sim_work, Application, Change, DirtyMap, APP, DIRTY, WORLD_EVENT_WINDOW_OPEN};
use crate::drawing::{minimap::WIDGET, HOOKS};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{map_rva::DIPLO_MINIMAP_NEXT, InGameIdler, World};
use eu4_harmony_core_native::points::Point;

pub(super) const REDRAW: usize = eu4_harmony_core_native::objects::map_rva::MINIMAP_REDRAW;
const DIPLOMACY: usize = 0x4eb08f;
const PANEL: usize = 0x4eb096;
pub(super) const GUARDED: (u32, u32) = (DIPLOMACY as u32, DIPLO_MINIMAP_NEXT as u32);

pub(super) fn points() -> [Point; 4] {
    [
        Point::replace_hook(REDRAW, "48 8b c4 48 89 58 10", "the minimap drawn again", &MINIMAP_HOOK),
        Point::keep(0x4eb086, "80 ba 84 74 00 00 00 74 26", "diplomatic minimap guard after the player check").uses(&[WORLD_EVENT_WINDOW_OPEN]),
        Point::mid_hook(DIPLOMACY, "48 8b 82 00 1e 00 00", "hand off a diplomatic redraw before looking up the map manager", &DIPLOMACY_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(
            PANEL,
            "48 8b 88 e0 10 00 00 48 85 c9 74 13 48 8b 89 78 07 00 00 48 85 c9 74 07 33 d2 e8 9b bb bc 00",
            "resolve the current panel and widget and redraw without rebuilding the minimap mask",
        )
        .uses(&[InGameIdler::MINIMAP, WIDGET]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Diplomacy(World),
    Widget { idler: usize, flag: u32 },
}

// A war participant batch can outlive the world that requested the redraw.
fn submit(dirty: &mut DirtyMap, world: World, generation: u64) {
    if generation == dirty.generation {
        dirty.mark(Change::Minimap(Request::Diplomacy(world)));
    }
}

mid_hook! {
    DIPLOMACY_HOOK(ctx) -> Native = PANEL, Done = DIPLO_MINIMAP_NEXT => {
        let Some(world) = World::from_addr(ctx.rdx) else { return Exit::Done };
        if on_sim_work() {
            let generation = DIRTY.lock().unwrap().generation;
            if let Some(hooks) = HOOKS.get() {
                (hooks.after_participants)(world, generation, |w, g| submit(&mut DIRTY.lock().unwrap(), w, g));
            } else {
                submit(&mut DIRTY.lock().unwrap(), world, generation);
            }
            Exit::Done
        } else {
            // Replay only the displaced mov. Keep both native null checks
            // and the optional war batch hook at the original 0x4eb0b0 call.
            ctx.rax = unsafe { world.map_manager_raw() }.map_or(0, |idler| idler.addr());
            Exit::Native
        }
    }
}

// The frame (0x8143eb) and daily refresh (0x833b7d) also call this entry.
// Only the low byte of the mask flag is significant to the native redraw.
replace_hook! {
    MINIMAP_HOOK(ctx) => {
        if crate::drawing::producing_layers() {
            ctx.rcx = crate::drawing::minimap::sim_stub_addr();
            return Replace::Original;
        }
        if super::queue_map_work() {
            let m = eu4_harmony_core_native::hooked_memory();
            let idler = m.ptr(m.at(APP)).and_then(|app| m.ptr(app + Application::CURRENT_IDLER)).unwrap_or(0);
            DIRTY.lock().unwrap().mark(Change::Minimap(Request::Widget { idler, flag: ctx.edx() & 0xff }));
            super::wake_map_capture();
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

#[derive(Default)]
pub(super) struct Redraws {
    // Only flag zero can occur through both paths.
    refreshed: Option<usize>,
}

impl Redraws {
    fn resolve(&mut self, request: Request, idler: usize) -> Option<u32> {
        let flag = match request {
            Request::Diplomacy(_) => 0,
            Request::Widget { idler: owner, flag } if owner == idler => flag,
            _ => return None,
        };
        if flag == 0 && self.refreshed.replace(idler) == Some(idler) {
            return None;
        }
        Some(flag)
    }

    pub(super) fn apply(&mut self, m: &Memory, idler: usize, request: Request) {
        if matches!(request, Request::Diplomacy(world) if World::current(m).ok().flatten() != Some(world)) || crate::drawing::idler_owners(m, idler).is_none() {
            return;
        }
        if let Some(flag) = self.resolve(request, idler) {
            if let Err(error) = crate::drawing::minimap::redraw_on_sim(m, flag) {
                log_once!("drawing: minimap refresh failed: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_delayed_participant_cannot_target_a_reused_world_address() {
        let mut dirty = DirtyMap::default();
        let world = World::from_addr(0x10).unwrap();
        let original = dirty.generation;
        dirty.clear();
        submit(&mut dirty, world, original);
        assert!(dirty.changes.is_empty());
        let current = dirty.generation;
        submit(&mut dirty, world, current);
        submit(&mut dirty, world, current);
        assert_eq!(dirty.changes, [Change::Minimap(Request::Diplomacy(world))]);
    }

    #[test]
    fn redraws_coalesce_in_either_order_and_keep_mask_requests() {
        let diplomacy = Request::Diplomacy(World::from_addr(0x10).unwrap());
        let direct = Request::Widget { idler: 3, flag: 0 };
        let rebuild = Request::Widget { idler: 3, flag: 1 };
        for (first, second) in [(diplomacy, direct), (direct, diplomacy)] {
            let mut redraws = Redraws::default();
            assert_eq!(redraws.resolve(direct, 4), None);
            assert_eq!(redraws.resolve(first, 3), Some(0));
            assert_eq!(redraws.resolve(rebuild, 3), Some(1));
            assert_eq!(redraws.resolve(second, 3), None);
            assert_eq!(redraws.resolve(diplomacy, 4), Some(0));
        }
    }
}
