//! A nested native call shares the publication of the enclosing GUI pass.
//! A world reset clears the nesting depth so unwinding an older pass
//! cannot release a new pass's lease.
use super::{actions, projection, sliders, types::*, SPEED_UP};
use crate::drawing::{self, publication::ViewerSerial, tooltip};
use eu4_harmony_core_native::{memory::Memory, speed_up};
#[cfg(any(test, feature = "testing", feature = "dev"))]
use std::sync::Mutex;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

pub fn next_input_serial() -> InputSerial {
    drawing::WORLD_EXECUTOR.next_input_serial()
}

pub fn next_intent_serial() -> IntentSerial {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    IntentSerial::new(NEXT.fetch_add(1, Ordering::Relaxed))
}

thread_local! {
    static ACTIVE_LEASE: RefCell<Option<Rc<PublicationLease<'static>>>> = const { RefCell::new(None) };
    static DEPTH: Cell<usize> = const { Cell::new(0) };
    static PENDING_MOVEMENT: RefCell<Vec<(PublicationRoot,WritebackKind)>> = const { RefCell::new(Vec::new()) };
    static PENDING_GUI: RefCell<Vec<(PublicationRoot, WritebackKind)>> = const { RefCell::new(Vec::new()) };
    static PASS_DRAINED: Cell<bool> = const { Cell::new(false) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static LAST_PROJECTED_SEQ: Cell<Option<PublicationSeq>> = const { Cell::new(None) };
    static LAST_PROJECTED_ROOT: Cell<Option<PublicationRoot>> = const { Cell::new(None) };
    static LAST_PROJECTED_IDLER: Cell<usize> = const { Cell::new(0) };
    static LAST_KNOWN_IDLER: Cell<usize> = const { Cell::new(0) };
    static LAST_ADOPTED_CONTEXT: Cell<Option<(usize, SessionId, WorldIncarnation, ViewerSerial)>> = const { Cell::new(None) };
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static TEST_MAIN: Cell<bool> = const { Cell::new(false) };
    pub(super) static TEST_WITHOUT_PRESENTATION: Cell<bool> = const { Cell::new(false) };
}

#[inline]
fn test_main() -> bool {
    #[cfg(any(test, feature = "testing"))]
    {
        TEST_MAIN.get()
    }
    #[cfg(not(any(test, feature = "testing")))]
    {
        false
    }
}

pub fn uses_ordered_inputs() -> bool {
    ordered_mode() && (drawing::WORLD_EXECUTOR.active_context().is_some() || drawing::live_single_player_idler().is_some())
}

pub(in crate::drawing) fn ordered_mode() -> bool {
    (drawing::drawing_on() || test_main()) && !speed_up::game_path(&SPEED_UP) && !drawing::simulation_offload_disabled() && !drawing::in_multiplayer_session()
}

fn owns_presentation() -> bool {
    #[cfg(any(test, feature = "testing"))]
    if TEST_WITHOUT_PRESENTATION.get() {
        return false;
    }
    drawing::on_main() || test_main()
}

#[cfg(any(feature = "dev", test))]
static HOLD_EVENTS_FILE: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

#[cfg(any(feature = "dev", test))]
pub fn set_test_hold_events_file(path: std::path::PathBuf) {
    *HOLD_EVENTS_FILE.lock().unwrap() = Some(path);
}

#[cfg(any(feature = "dev", test))]
fn events_held_for_test() -> bool {
    HOLD_EVENTS_FILE.lock().unwrap().as_ref().is_some_and(|p| p.is_file())
}

pub(super) fn idler() -> usize {
    let cached = LAST_KNOWN_IDLER.get();
    if cached != 0 {
        cached
    } else if on_gui_thread() {
        drawing::live_single_player_idler().unwrap_or(0)
    } else {
        0
    }
}

pub(in crate::drawing) fn display_sequence() -> Option<PublicationSeq> {
    if !on_gui_thread() {
        return None;
    }
    if DEPTH.get() != 0 {
        return with_active_lease(|lease| lease.sequence());
    }
    LAST_PROJECTED_ROOT.get()?.same_context(&ordered_root()?).then(|| LAST_PROJECTED_SEQ.get()).flatten()
}

#[cfg(test)]
pub(super) fn projected_sequence() -> Option<PublicationSeq> {
    LAST_PROJECTED_SEQ.get()
}

pub(super) fn projected_root() -> Option<PublicationRoot> {
    LAST_PROJECTED_ROOT.get()
}

pub(super) fn projection_ready(idler: usize) -> bool {
    !uses_ordered_inputs()
        || with_active_lease(|lease| {
            LAST_PROJECTED_SEQ.get() == Some(lease.sequence()) && LAST_PROJECTED_ROOT.get() == Some(lease.root()) && LAST_PROJECTED_IDLER.get() == idler
        }) == Some(true)
}

/// Force the next GUI pass to reproject after navigation or device resource loss.
pub(in crate::drawing) fn invalidate_projection() {
    LAST_PROJECTED_SEQ.set(None);
}

/// Retire all GUI passes and forget the last projection and idler on world reset.
pub(super) fn reset() {
    drawing::interaction::reset_map();
    PENDING_MOVEMENT.take();
    PENDING_GUI.take();
    GENERATION.set(GENERATION.get().wrapping_add(1));
    DEPTH.set(0);
    PASS_DRAINED.set(false);
    ACTIVE_LEASE.take();
    invalidate_projection();
    #[cfg(feature = "dev")]
    if LAST_PROJECTED_ROOT.get().is_some() {
        log!("publication: transition kind=world_reset");
    }
    LAST_PROJECTED_ROOT.set(None);
    LAST_PROJECTED_IDLER.set(0);
    LAST_KNOWN_IDLER.set(0);
    LAST_ADOPTED_CONTEXT.set(None);
}

pub fn with_active_lease<R>(read: impl FnOnce(&PublicationLease<'_>) -> R) -> Option<R> {
    // Native setters may reenter or reset the GUI. Never borrow the cell
    // itself across such a call.
    let lease = ACTIVE_LEASE.with_borrow(Clone::clone)?;
    (!lease.is_revoked()).then(|| read(&lease))
}

// The crossings tool keeps drawing active while simulation runs on the OS main thread.
fn uses_publication(drawing_on: bool, simulation_offload_disabled: bool) -> bool {
    drawing_on && !simulation_offload_disabled
}

/// Read the GUI pass's session or pin the latest publication outside a pass.
/// A missing or revoked publication never permits a live read or a new viewer.
pub fn with_interface_session<R>(published: impl FnOnce(&Publication) -> R, main: impl FnOnce() -> R) -> Option<R> {
    if drawing::in_multiplayer_session() || !uses_publication(drawing::drawing_on() || test_main(), drawing::simulation_offload_disabled()) {
        return Some(main());
    }
    if DEPTH.get() != 0 {
        return with_active_lease(|lease| published(lease.publication()));
    }
    let lease = world_executor().acquire()?;
    (!lease.is_revoked()).then(|| published(lease.publication()))
}

#[test]
fn crossings_keeps_drawing_but_reads_the_session_on_the_main_thread() {
    assert!(!uses_publication(true, true));
    assert!(uses_publication(true, false));
    assert!(!uses_publication(false, false));
}

#[test]
fn drawing_fallback_leaves_input_to_native_handlers() {
    let _guard = test_publication_lock();
    assert!(!drawing::drawing_on());
    assert!(!uses_ordered_inputs());
    world_executor().install_world(true, SessionId::FIRST, Viewer::Player(eu4_harmony_core_world::Tag(0x0100_0001_0041_5246))).unwrap();
    assert!(uses_ordered_inputs());
    TEST_MAIN.set(false);
    assert!(!uses_ordered_inputs());
}

/// Before the first publication, the installed viewer can already submit
/// input. Never retarget input from a revoked pass to a different viewer.
pub(super) fn input_root() -> Option<PublicationRoot> {
    if DEPTH.get() == 0 {
        return None;
    }
    match ACTIVE_LEASE.with_borrow(Clone::clone) {
        Some(lease) => (!lease.is_revoked()).then(|| lease.root()),
        None => world_executor().active_context().map(|context| context.root()),
    }
}

pub fn on_gui_thread() -> bool {
    drawing::on_main() || test_main()
}

/// A constructor can run before the first publication. A revoked pass
/// must never fall through to the next viewer's context.
pub fn ordered_root() -> Option<PublicationRoot> {
    if !uses_ordered_inputs() {
        return None;
    }
    if DEPTH.get() != 0 {
        return input_root();
    }
    world_executor().active_context().map(|c| c.root())
}

fn drain(m: &Memory, generation: u64) {
    #[cfg(any(feature = "dev", test))]
    if events_held_for_test() {
        return;
    }
    let bus = world_executor();
    let present = |root: PublicationRoot, kind: &WritebackKind| {
        if generation != GENERATION.get() || !bus.active_context().is_some_and(|ctx| ctx.root().same_context(&root)) {
            return;
        }
        if idler() == 0 {
            // A pass can drain receipts before the first in-game idler is known.
            PENDING_MOVEMENT.with_borrow_mut(|pending| {
                pending.retain(|(old, _)| old.same_context(&root));
                if pending.len() < MAX_OUTPUT_EVENTS {
                    pending.push((root, kind.clone()));
                } else {
                    eu4_harmony_core_base::log_once!("drawing: movement writeback queue full");
                }
            });
        } else if let Err(error) = super::map_prompts::present(m, idler(), root, kind) {
            eu4_harmony_core_base::log_once!("drawing: failed to show movement prompt: {error}");
        }
    };
    if idler() != 0 {
        for (root, kind) in PENDING_MOVEMENT.take() {
            present(root, &kind);
        }
        if generation != GENERATION.get() {
            return;
        }
    }
    let batch = bus.take_events();
    for event in batch.events() {
        if generation != GENERATION.get() {
            break;
        }
        match event {
            PublicationEvent::Receipt(r) => match r.transition {
                ReceiptTransition::Posted => actions::posted(m, r.ticket),
                ReceiptTransition::Settled { outcome, applied_revision, settled_speed, .. } => {
                    actions::time::settled(r.ticket, outcome, applied_revision, settled_speed);
                    actions::settled(r.ticket);
                    tooltip::hover_settled(r.ticket);
                }
            },
            PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::ConsoleOutput { succeeded, text, piped }, root: Some(root) }) => {
                if bus.active_context().is_some_and(|c| c.session == root.session && c.root().incarnation == root.incarnation) {
                    if let Err(error) = drawing::console::print(m, *succeeded, text, piped.as_ref()) {
                        eu4_harmony_core_base::log_once!("game console: {error}");
                    }
                    super::REBUILD.set(true);
                    super::staged::bump_gui_reuse_epoch();
                }
            }
            PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::EconomySliders(wb), root }) => {
                if root.is_some_and(|r| r.viewer.seen_as() == wb.actor() && bus.active_context().is_some_and(|ctx| ctx.root().same_context(&r))) && idler() != 0
                {
                    let _ = sliders::writeback(m, idler(), *wb);
                }
            }
            PublicationEvent::Writeback(SimulationWriteback {
                kind:
                    kind @ (WritebackKind::SelectionChanged { .. }
                    | WritebackKind::MessageAction { .. }
                    | WritebackKind::HeirNameSample { .. }
                    | WritebackKind::MessageSettingsSaved),
                root: Some(root),
            }) => {
                // The pass pins its publication after draining. Province
                // controllers need that same lease and the live idler.
                if bus.active_context().is_some_and(|ctx| ctx.root().same_context(root)) {
                    PENDING_GUI.with_borrow_mut(|pending| {
                        pending.retain(|(old, _)| old.same_context(root));
                        if pending.len() < MAX_OUTPUT_EVENTS {
                            pending.push((*root, kind.clone()));
                        } else {
                            eu4_harmony_core_base::log_once!("drawing: pending GUI queue full");
                        }
                    });
                }
            }
            PublicationEvent::Writeback(SimulationWriteback {
                kind: kind @ (WritebackKind::HideMissionStatusPanel(_) | WritebackKind::MissionCancelPrompt(_) | WritebackKind::AutoTransportPrompt { .. }),
                root: Some(root),
            }) => present(*root, kind),
            PublicationEvent::HoverResolved(ev) => tooltip::receive_resolved_hover((**ev).clone()),
            _ => {}
        }
    }
    batch.acknowledge();
    if generation == GENERATION.get() {
        actions::maintain_windows(m);
    }
}

#[must_use]
pub struct GuiPassGuard {
    generation: Option<u64>,
    _main: std::marker::PhantomData<Rc<()>>,
}

impl GuiPassGuard {
    pub fn enter(m: &Memory, known_idler: Option<usize>) -> Self {
        Self::begin(m, known_idler, false)
    }

    pub(in crate::drawing) fn frame(m: &Memory, idler: usize) -> Self {
        Self::begin(m, Some(idler), true)
    }

    fn begin(m: &Memory, known_idler: Option<usize>, frame: bool) -> Self {
        let mut guard = Self { generation: None, _main: std::marker::PhantomData };
        if !uses_ordered_inputs() || !on_gui_thread() {
            return guard;
        }
        if let Some(addr) = known_idler.filter(|&addr| addr != 0) {
            LAST_KNOWN_IDLER.set(addr);
        }
        let generation = GENERATION.get();
        guard.generation = Some(generation);
        if DEPTH.replace(DEPTH.get() + 1) == 0 {
            PASS_DRAINED.set(false);
        }
        // The first owner may be nested. Claim the pass before writing back
        // economy values can reenter the GUI and consume a second batch.
        if !owns_presentation() || PASS_DRAINED.replace(true) {
            return guard;
        }
        drain(m, generation);
        if GENERATION.get() != generation {
            return guard;
        }
        ACTIVE_LEASE.replace(world_executor().acquire().map(Rc::new));
        if uses_ordered_inputs() && ACTIVE_LEASE.with_borrow(|l| l.as_ref().is_none_or(|lease| lease.is_revoked())) {
            if let Some(idler) = known_idler.filter(|&addr| addr != 0) {
                actions::time::hide_banners(m, IdlerId::from_addr(idler));
            }
            return guard;
        }
        with_active_lease(|lease| {
            let root = lease.root();
            actions::time::published(root);
            let projected_idler = idler();
            if projected_idler != 0 {
                let adopted = (projected_idler, root.session, root.incarnation, root.viewer_serial);
                if LAST_ADOPTED_CONTEXT.get() != Some(adopted) {
                    LAST_ADOPTED_CONTEXT.set(Some(adopted));
                    drawing::alerts::seed(m, projected_idler);
                    let _ = super::sync_country_view_lock(m, projected_idler, root.viewer.acting_country().is_none(), &|| true);
                    super::topbar::invalidate();
                    if generation != GENERATION.get() || lease.is_revoked() {
                        return;
                    }
                    if lease.publication().alerts.is_none() && root.viewer.acting_country().is_some() {
                        world_executor().note_world_dirty(root.revision);
                    }
                }
                if let Some(flags) = lease.publication().flags.as_ref() {
                    drawing::flags::install_published(projected_idler, flags);
                }
                // The lease and flags must precede window construction, and
                // construction must precede both projection and GUI reuse.
                if frame && known_idler == Some(projected_idler) {
                    drawing::gui_queue::drain(m, projected_idler);
                }
                if generation != GENERATION.get() || lease.is_revoked() {
                    return;
                }
                for (source, kind) in PENDING_GUI.take() {
                    if source.same_context(&root) {
                        let result = match kind {
                            WritebackKind::SelectionChanged { target } => {
                                drawing::interaction::apply_selection(m, projected_idler, lease.publication(), target)
                            }
                            WritebackKind::HeirNameSample { window, name } => drawing::gui_queue::edits::apply_sample(m, window, root, &name),
                            WritebackKind::MessageSettingsSaved => drawing::gui_queue::settings::refresh(m, projected_idler),
                            WritebackKind::MessageAction { close_window, effects } => {
                                drawing::gui_queue::effects::replay(m, projected_idler, lease.publication(), close_window, &effects)
                            }
                            _ => unreachable!(),
                        };
                        if let Err(error) = result {
                            eu4_harmony_core_base::log_once!("drawing: could not apply GUI writeback: {error}");
                        }
                        if generation != GENERATION.get() || lease.is_revoked() {
                            return;
                        }
                    }
                }
            }
            if projected_idler != 0
                && ordered_root().is_some()
                && (!projection::controls(m, IdlerId::from_addr(projected_idler), lease) || generation != GENERATION.get() || lease.is_revoked())
            {
                invalidate_projection();
                return;
            }
            if LAST_PROJECTED_SEQ.get() == Some(lease.sequence())
                && LAST_PROJECTED_ROOT.get() == Some(root)
                && LAST_PROJECTED_IDLER.get() == projected_idler
                && !super::development::maintenance_changed(m, projected_idler)
            {
                return;
            }
            if projection::pages(m, projected_idler, lease, || generation == GENERATION.get() && !lease.is_revoked()) {
                super::REBUILD.set(true);
                tooltip::note_gui_displayed_revision(root);
                #[cfg(feature = "dev")]
                {
                    if LAST_PROJECTED_ROOT
                        .get()
                        .is_some_and(|prev| (prev.session, prev.incarnation, prev.viewer_serial) != (root.session, root.incarnation, root.viewer_serial))
                    {
                        log!("publication: transition kind=viewer_switch");
                    }
                    log!(
                        "publication: gui_root seq={} root={}:{}:{}:{}",
                        lease.sequence().get(),
                        root.session.get(),
                        root.incarnation.get(),
                        root.viewer_serial.get(),
                        root.revision.get(),
                    );
                }
                LAST_PROJECTED_SEQ.set(Some(lease.sequence()));
                LAST_PROJECTED_ROOT.set(Some(root));
                LAST_PROJECTED_IDLER.set(projected_idler);
            } else {
                invalidate_projection();
            }
        });
        if generation == GENERATION.get() && with_active_lease(|_| ()).is_some() {
            super::GuiInputs::retry(m, idler());
        }
        guard
    }
}

impl Drop for GuiPassGuard {
    fn drop(&mut self) {
        if self.generation == Some(GENERATION.get()) {
            let remaining = DEPTH.get() - 1;
            DEPTH.set(remaining);
            if remaining == 0 {
                ACTIVE_LEASE.take();
            }
        }
    }
}

/// Render and interface tests share the same executor within each process.
#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub struct TestPublicationGuard {
    _lock: std::sync::MutexGuard<'static, ()>,
}

#[cfg(any(test, feature = "testing"))]
#[doc(hidden)]
pub fn test_publication_lock() -> TestPublicationGuard {
    static LOCK: Mutex<()> = Mutex::new(());
    let guard = TestPublicationGuard { _lock: LOCK.lock().unwrap_or_else(|e| e.into_inner()) };
    TEST_MAIN.set(true);
    actions::reset();
    world_executor().reset_world(true);
    guard
}

#[cfg(any(test, feature = "testing"))]
impl Drop for TestPublicationGuard {
    fn drop(&mut self) {
        #[cfg(any(feature = "dev", test))]
        {
            HOLD_EVENTS_FILE.lock().unwrap().take();
            world_executor().set_test_hold_inputs_file(None);
        }
        TEST_WITHOUT_PRESENTATION.set(false);
        actions::reset();
        world_executor().reset_world(true);
        TEST_MAIN.set(false);
    }
}
