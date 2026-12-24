//! Diplomatic actions know the world before they look up a widget. Other
//! callers reach the redraw with a widget already selected. Resolve both
//! requests against the current panel on the GUI thread. Simulation only needs the mask flag.
use super::{deferring, is_current_idler, map_queue, Application, Deferred, DeferredLog, APP, WORLD_EVENT_WINDOW_OPEN};
use crate::drawing::{
    minimap::{current_widget, WIDGET},
    HOOKS,
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{map_rva::DIPLO_MINIMAP_NEXT, InGameIdler, World};
use eu4_harmony_core_native::points::{GameFunction, Point};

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Request {
    Diplomacy(World),
    Widget { idler: usize, widget: usize, flag: u32 },
}

impl Request {
    pub(super) fn enqueue(self, queue: &DeferredLog<Deferred>) {
        queue.push_if_absent(Deferred::Minimap(self), |d| matches!(d, Deferred::Minimap(other) if *other == self));
    }
}

// A war participant batch can hold this request until its outermost guard
// exits. A world transition in the meantime invalidates even a reused address.
fn submit(queue: &DeferredLog<Deferred>, world: World, generation: u64) {
    if generation == queue.generation() {
        Request::Diplomacy(world).enqueue(queue);
    }
}

mid_hook! {
    DIPLOMACY_HOOK(ctx) -> Native = PANEL, Done = DIPLO_MINIMAP_NEXT => {
        let Some(world) = World::from_addr(ctx.rdx) else { return Exit::Done };
        if deferring() {
            let generation = map_queue().generation();
            if let Some(hooks) = HOOKS.get() {
                (hooks.after_participants)(world, generation, |w, g| submit(map_queue(), w, g));
            } else {
                submit(map_queue(), world, generation);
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
            Request::Widget { idler, widget: ctx.rcx, flag: ctx.edx() & 0xff }.enqueue(map_queue());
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
    fn resolve(&mut self, request: Request, idler: usize, widget: usize) -> Option<u32> {
        let flag = match request {
            Request::Diplomacy(_) => 0,
            Request::Widget { idler: owner, widget: target, flag } if owner == idler && target == widget => flag,
            _ => return None,
        };
        if flag == 0 && self.refreshed.replace(widget) == Some(widget) {
            return None;
        }
        Some(flag)
    }

    pub(super) fn replay(&mut self, m: &Memory, idler: usize, request: Request) {
        if matches!(request, Request::Diplomacy(world) if World::current(m).ok().flatten() != Some(world)) || !is_current_idler(m, idler) {
            return;
        }
        if crate::drawing::on_sim() && crate::drawing::panels::uses_ordered_inputs() {
            let flag = match request {
                Request::Diplomacy(_) => 0,
                Request::Widget { idler: owner, flag, .. } if owner == idler => flag,
                _ => return,
            };
            if flag == 0 && self.refreshed.replace(idler) == Some(idler) {
                return;
            }
            if let Err(error) = crate::drawing::minimap::redraw_on_sim(m, flag) {
                log_once!("drawing: minimap refresh failed: {error}");
            }
            return;
        }
        let Some(widget) = current_widget(m, idler) else { return };
        if let Some(flag) = self.resolve(request, idler, widget) {
            const DRAW: GameFunction<2> = GameFunction::at(REDRAW);
            if let Err(error) = DRAW.call(m, [widget, flag as usize]) {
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
        let queue = DeferredLog::new();
        let world = World::from_addr(0x10).unwrap();
        let original = queue.generation();
        queue.revoke_replay();
        submit(&queue, world, original);
        assert!(queue.take_for_execution().is_none());
        submit(&queue, world, queue.generation());
        queue.push(Deferred::LedgerRefresh { idler: 7 });
        submit(&queue, world, queue.generation());
        let (items, _guard) = queue.take_for_execution().unwrap();
        assert!(matches!(
            items.as_slice(),
            [Deferred::Minimap(Request::Diplomacy(w)), Deferred::LedgerRefresh { idler: 7 }] if *w == world
        ));
    }

    #[test]
    fn redraws_coalesce_with_the_live_widget_in_either_order_and_keep_mask_requests() {
        let diplomacy = Request::Diplomacy(World::from_addr(0x10).unwrap());
        let direct = Request::Widget { idler: 3, widget: 7, flag: 0 };
        let rebuild = Request::Widget { idler: 3, widget: 7, flag: 1 };
        for (first, second) in [(diplomacy, direct), (direct, diplomacy)] {
            let mut redraws = Redraws::default();
            assert_eq!(redraws.resolve(direct, 4, 7), None);
            assert_eq!(redraws.resolve(direct, 3, 8), None);
            assert_eq!(redraws.resolve(first, 3, 7), Some(0));
            assert_eq!(redraws.resolve(rebuild, 3, 7), Some(1));
            assert_eq!(redraws.resolve(second, 3, 7), None);
            assert_eq!(redraws.resolve(diplomacy, 3, 8), Some(0));
        }
    }
}
