//! Collect bounded GUI writebacks while a simulation task owns the native world.
use super::*;

struct WritebackSink {
    root: Option<PublicationRoot>,
    limit: usize,
    entries: Vec<SimulationWriteback>,
}
// One simulation task at a time. Its parallel work joins the same FIFO.
static SIM_WRITEBACK_SINK: Mutex<Option<WritebackSink>> = Mutex::new(None);

pub(super) fn arm_sink(root: Option<PublicationRoot>, limit: usize) {
    *SIM_WRITEBACK_SINK.lock().unwrap() = Some(WritebackSink { root, limit, entries: Vec::new() });
}
pub(super) fn take_writebacks() -> Vec<SimulationWriteback> {
    SIM_WRITEBACK_SINK.lock().unwrap().take().map(|sink| sink.entries).unwrap_or_default()
}

pub(in crate::drawing) fn queue_selection(target: SelectionTarget) {
    if crate::drawing::gui_queue::effects::record(MessageGuiEffect::Selection(target)) {
        if let Some(root) = WORLD_EXECUTOR.active_context().map(|c| c.root()) {
            selection::writeback(root, target);
        }
        return;
    }
    let mut slot = SIM_WRITEBACK_SINK.lock().unwrap();
    let Some(sink) = slot.as_mut() else { return };
    // At capacity a replacement can supersede earlier selections in this task.
    if sink.entries.len() == sink.limit && matches!(target, SelectionTarget::Cleared | SelectionTarget::Province(_)) {
        sink.entries.retain(|wb| !matches!(wb.kind, WritebackKind::SelectionChanged { .. }));
    }
    let kind = WritebackKind::SelectionChanged { target };
    if sink.entries.len() < sink.limit {
        if let Some(root) = sink.root {
            selection::writeback(root, target);
        }
        sink.entries.push(SimulationWriteback { root: sink.root, kind });
    } else {
        eu4_harmony_core_base::log_once!("drawing: selection writeback queue full");
    }
}

pub(super) fn queue_hide(panel: ArmyMissionKind) {
    if panel == ArmyMissionKind::Drilling {
        return;
    }
    let kind = WritebackKind::HideMissionStatusPanel(panel);
    let mut slot = SIM_WRITEBACK_SINK.lock().unwrap();
    let Some(sink) = slot.as_mut() else { return };
    if sink.entries.len() < sink.limit && !sink.entries.iter().any(|entry| entry.kind == kind) {
        sink.entries.push(SimulationWriteback { root: sink.root, kind });
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x5d988a, "48 8b 41 50", "read spending command country tag").uses(&[CMD_TAG]),
        Point::keep(0x5d98a7, "8b 47 58 4a 8b 0c c2 8b 57 5c", "read army and fleet maintenance command permilles").uses(&[CMD_PERMILLE, CMD_NAVAL_PERMILLE]),
        Point::keep(0x5dc007, "89 91 d4 0e 00 00", "store root-out-corruption spending setting").uses(&[COUNTRY_CORRUPTION_SPENDING]),
        Point::mid_hook(0x5d9920, "48 8b 81 00 1e 00 00", "intercept army and fleet maintenance scrollbar writeback", &WRITEBACK_LAND_NAVAL_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5d99e1, "48 8b 5c 24 30 48 83 c4 20 5f c3", "army and fleet maintenance command epilogue"),
        Point::mid_hook(0x5d9d94, "48 8b 81 00 1e 00 00", "intercept colonial maintenance scrollbar writeback", &WRITEBACK_COLONIAL_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5d9e20, "c3", "colonial maintenance command epilogue"),
        Point::mid_hook(0x5da164, "48 8b 81 00 1e 00 00", "intercept missionary maintenance scrollbar writeback", &WRITEBACK_MISSIONARY_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5da1f0, "c3", "missionary maintenance command epilogue"),
        Point::mid_hook(0x5dc014, "48 8b 81 00 1e 00 00", "intercept root-out-corruption scrollbar writeback", &WRITEBACK_CORRUPTION_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5dc0a0, "c3", "root-out-corruption command epilogue"),
    ]
}
pub(super) enum Spending {
    LandNaval,
    Colonial,
    Missionary,
    RootOutCorruption,
}

pub(super) fn writeback(m: &Memory, world: usize, cmd: usize, kind: Spending) -> Option<()> {
    let actor = game::player::read(m, World::from_addr(world)?).ok()?.seen_as();
    let tag = Tag(m.u64(cmd + CMD_TAG).ok()?);
    if tag.index() != actor.index() {
        return None;
    }
    let permille = Permille::new(m.i32(cmd + CMD_PERMILLE).ok()?);
    let value = match kind {
        Spending::LandNaval => EconomySliderWriteback::LandNaval { actor, land: permille, naval: Permille::new(m.i32(cmd + CMD_NAVAL_PERMILLE).ok()?) },
        Spending::Colonial => EconomySliderWriteback::Colonial { actor, permille },
        Spending::Missionary => EconomySliderWriteback::Missionary { actor, permille },
        Spending::RootOutCorruption => EconomySliderWriteback::RootOutCorruption { actor, permille },
    };
    {
        let mut slot = SIM_WRITEBACK_SINK.lock().unwrap();
        let sink = slot.as_mut()?;
        let same_slider = |entry: &SimulationWriteback| {
            matches!(entry.kind, WritebackKind::EconomySliders(old)
            if std::mem::discriminant(&old) == std::mem::discriminant(&value))
        };
        if sink.entries.len() == sink.limit {
            let oldest = sink.entries.iter().position(same_slider)?;
            sink.entries.remove(oldest);
        } else if sink.entries.last().is_some_and(same_slider) {
            sink.entries.pop();
        }
        sink.entries.push(SimulationWriteback { root: sink.root, kind: WritebackKind::EconomySliders(value) });
        Some(())
    }
}

mid_hook! {
    WRITEBACK_LAND_NAVAL_HOOK(ctx) -> Native = 0x5d9927, Skip = 0x5d99e1 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.rdi, Spending::LandNaval);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}

mid_hook! {
    WRITEBACK_COLONIAL_HOOK(ctx) -> Native = 0x5d9d9b, Skip = 0x5d9e20 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.r9, Spending::Colonial);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}

mid_hook! {
    WRITEBACK_MISSIONARY_HOOK(ctx) -> Native = 0x5da16b, Skip = 0x5da1f0 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.r9, Spending::Missionary);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}

mid_hook! {
    WRITEBACK_CORRUPTION_HOOK(ctx) -> Native = 0x5dc01b, Skip = 0x5dc0a0 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.r9, Spending::RootOutCorruption);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}
