use super::*;
pub(super) fn log_unexpected_scene(role: ThreadRole) {
    let ctx = eu4_harmony_core_base::stack::Context::capture();
    let mut frames = [0u64; 24];
    eu4_harmony_core_base::stack::walk(&ctx.0, &mut frames);
    let stack = eu4_harmony_core_base::stack::describe(&frames);
    log!(
        "drawing: {} (thread {}) began a scene of the renderer while the main thread may be drawing: {stack}",
        role.label(),
        eu4_harmony_core_base::thread_id()
    );
}

/// Whether the OS main thread is currently inside an active Direct3D 9
/// `BeginScene..EndScene` pair started through `0x16d4e00` / `0x16d4e50`.
static MAIN_IN_SCENE: AtomicBool = AtomicBool::new(false);

pub(crate) fn in_main_scene() -> bool {
    MAIN_IN_SCENE.load(Ordering::Acquire)
}

pub(super) fn scene_begins(_call: &mut Call) {
    probes::thread_boundary(Boundary::SimRendererScene);
    let role = current_thread_role();
    if drawing_on() && (role.in_simulation_domain() || (role != ThreadRole::Main && WORLD_EXECUTOR.active_context().is_some())) {
        #[cfg(feature = "dev")]
        log_off_thread_renderer_call(_call.observed().unwrap_or(0));
        log_unexpected_scene(role);
    }
}
pub(super) fn scene_began(call: &mut Call) {
    if call.result().is_some_and(|r| (r & 0xff) != 0) && current_thread_role() == ThreadRole::Main {
        MAIN_IN_SCENE.store(true, Ordering::Release);
    }
}

pub(super) fn scene_ended(call: &mut Call) {
    if !call.faulted() && current_thread_role() == ThreadRole::Main {
        MAIN_IN_SCENE.store(false, Ordering::Release);
    }
}

#[cfg(feature = "dev")]
static LOG_RENDERER_FALLBACKS: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "dev")]
static RENDERER_FALLBACK_STACKS: Mutex<Vec<(usize, [u64; 12])>> = Mutex::new(Vec::new());
#[cfg(feature = "dev")]
const MAX_RENDERER_FALLBACK_STACKS: usize = 256;

#[cfg(feature = "dev")]
pub fn set_log_renderer_fallbacks(enabled: bool) {
    LOG_RENDERER_FALLBACKS.store(enabled, Ordering::Release);
}
#[cfg(feature = "dev")]
pub(super) fn log_off_thread_renderer_call(into: usize) {
    if !LOG_RENDERER_FALLBACKS.load(Ordering::Acquire) {
        return;
    }
    let context = eu4_harmony_core_base::stack::Context::capture();
    let mut raw = [0u64; 24];
    eu4_harmony_core_base::stack::walk(&context.0, &mut raw);
    let base = eu4_harmony_core_native::hooked_memory().at(0usize) as u64;
    let into_rva = into.wrapping_sub(base as usize);
    let mut frames = [0u64; 12];
    let mut count = 0usize;
    for &addr in &raw {
        if addr == 0 {
            break;
        }
        // Keep game-image frames (and skip our own core DLL trampoline frames)
        // so deduplication and audit matching stay stable across core rebuilds.
        if addr >= base && addr < base.saturating_add(0x400_0000) {
            frames[count] = addr;
            count += 1;
            if count == frames.len() {
                break;
            }
        }
    }
    {
        let mut seen = RENDERER_FALLBACK_STACKS.lock().unwrap_or_else(|e| e.into_inner());
        if seen.len() >= MAX_RENDERER_FALLBACK_STACKS || seen.iter().any(|&(rva, s)| rva == into_rva && s == frames) {
            return;
        }
        seen.push((into_rva, frames));
    }
    let described = if count > 0 { eu4_harmony_core_base::stack::describe(&frames[..count]) } else { eu4_harmony_core_base::stack::describe(&raw) };
    log!("drawing: off-thread renderer fallback {into_rva:#x}: {described}");
}

/// Day-to-interface entry points isolated by publication, interception or queued values.
pub fn guarded_crossing_rvas() -> Vec<u32> {
    let mut rvas = vec![
        0x8c1430,
        0x10a03f0,
        0x1347a50,
        0xded0f0,
        0xde6300,
        0x11bc630,
        0x11bcdc0,
        0x123f800,
        0x1240490,
        0x158bf50,
        0x169e5e0,
        0x16a08f0,
        0x1588560,
        0x169e6d0,
        0x169e780,
        0x16b79a0,
        0x16b8060,
        0x1448880,
        0xd3b130,
        CLOSE_PANELS.rva() as u32,
        OPEN_VIEW.rva() as u32,
        TOGGLE_VIEW.rva() as u32,
    ];
    rvas.extend_from_slice(meshes::guarded_rvas());
    rvas.extend_from_slice(map_dirty::guarded_rvas());
    rvas.extend(gui_queue::guarded_rvas());
    rvas.extend_from_slice(scene::FloatingMapTextQueue::guarded_rvas());
    rvas.extend(audio::guarded_rvas());
    rvas.sort_unstable();
    rvas.dedup();
    rvas
}

/// Sub-function address ranges `[lo, hi)` guarded by mid-function hooks.
pub fn guarded_crossing_ranges() -> &'static [(u32, u32)] {
    static RANGES: std::sync::LazyLock<Vec<(u32, u32)>> = std::sync::LazyLock::new(|| {
        let mut ranges = [meshes::guarded_ranges(), map_dirty::guarded_ranges(), scene::FloatingMapTextQueue::guarded_ranges()].concat();
        ranges.extend(gui_queue::guarded_ranges());
        ranges
    });
    &RANGES
}
