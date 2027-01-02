//! Reuse the game's hit, clock, fade, text layout and placement. Only the
//! interval between constructing a fresh aggregate and committing it can
//! invoke world providers. A display turn must never enter that interval,
//! even if the pointer moved between the GUI hit list and the native hit.
use super::{readiness, retained::CachedOwner, TooltipContent, IDLER_TOOLTIPS, OTHER_CAMERA, UPDATE};
use crate::drawing::{flags, interaction::Progress, on_main, resources, staged::WallClockDt};
use crate::input::{FrameSize, GameCursor};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{gui::globals::SCALE, GuiElement, TextTexture},
    points::{GameFunction, Point},
};

use std::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

const PROVIDERS: usize = 0x14154f3;
const COMMIT: usize = 0x14156fb;
const CANCEL: usize = 0x1415703;
const PLACE: usize = 0x141570f;
const RELEASE: usize = 0x1415acf;
const COMPARE: usize = 0x1415d45;
const RELEASE_TEXT: usize = 0x1416425;
const HIDE: GameFunction<1> = GameFunction::at(0x1415340);
pub(super) const TARGET: usize = eu4_harmony_core_native::objects::gui::TooltipOwner::HIT_ELEMENT;
pub(super) const ELAPSED: usize = 0xcc;
pub(super) const FLAGS: usize = 2 * game_string::OBJECT;
pub(super) const POSITION: usize = FLAGS + 4;
const FRAME_SIZE: usize = 0x488;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x81f089, "f3 41 0f 10 18 0f 57 c0 0f 2f c3 0f 87 a5 03 00 00 f3 41 0f 10 48 04 0f 2f c1 0f 87 96 03 00 00 48 8b 05 08 a4 b2 01 48 8b 88 88 04 00 00 66 0f 6e c1 0f 5b c0 0f 2f d8 0f 87 78 03 00 00 48 c1 e9 20 66 0f 6e c1 0f 5b c0 0f 2f c8 0f 87 64 03 00 00", "tooltip manager's inclusive pixel bounds").uses(&[SCALE, FRAME_SIZE]),
        Point::keep(0x1415494, "48 8b 9e a8 00 00 00 49 3b de", "previous tooltip target").uses(&[TARGET]),
        Point::keep(0x1415171, "f3 0f 10 83 cc 00 00 00 f3 0f 59 05 57 c6 9a 00", "tooltip fade progress").uses(&[ELAPSED]),
        Point::keep(HIDE, "40 53 48 83 ec 20 48 8b d9 48 8b 49 08 48 85 c9", "hide the current tooltip and forget its hit"),
        Point::keep(0x14154ba, "4c 89 6c 24 50 66 0f 6f 05 c9 c7 9a 00 66 0f 7f 44 24 60 c6 44 24 50 00 4c 89 6c 24 70 66 0f 7f 45 80 c6 44 24 70 00 c7 45 90 01 00 00 01 4c 89 6d 94", "initialize both tooltip strings, flags and position"),
        Point::mid_hook(0x14154ec, "49 c7 c7 ff ff ff ff", "choose the tooltip provider", &PROVIDER),
        Point::keep(PROVIDERS, "4d 85 f6 0f 84 92 00 00 00", "native tooltip providers"),
        Point::keep(COMMIT, "48 8d 54 24 50 48 8b ce", "prepare the tooltip owner and aggregate"),
        Point::keep(CANCEL, "e8 e8 04 00 00", "commit the tooltip or hide empty content"),
        Point::keep(0x1415c08, "48 8d ac 24 40 ff ff ff 48 81 ec c0 01 00 00 48 8b da 4c 8b e9", "tooltip text frame and owner in r13"),
        Point::keep(0x1415d2c, "40 32 f6 4d 8d 75 30 49 8b d6 49 83 7e 18 10 72 03 49 8b 16", "initialize the text-change result and read the cached text")
            .uses(&[readiness::CACHED_TEXT]),
        Point::mid_hook(0x1415d40, "48 8d 4c 24 70", "check the text selected by the tooltip clock", &SELECTED_TEXT),
        Point::keep(COMPARE, "48 83 7d 88 10 48 0f 43 4c 24 70 4c 8b 45 80", "read the selected tooltip string for comparison"),
        Point::keep(0x1415d54, "4d 3b 46 10 75 0d e8 f1 f8 61 00 85 c0 0f 84 9f 06 00 00", "skip layout only for identical lengths and bytes"),
        Point::keep(0x1416406, "49 83 7d 40 00 74 0f 49 8b 4d 08 48 8b 01 ff 90 88 00 00 00 eb 09", "show a nonempty tooltip even without new layout"),
        Point::keep(RELEASE_TEXT, "48 8b 55 88 48 83 fa 10 72 2e", "release the selected tooltip string"),
        Point::mid_hook_after_call(0x1415708, "0f b6 f8 41 8b 0c 24", "place only a committed tooltip", &AFTER_COMMIT),
        Point::keep(PLACE, "39 8e a0 00 00 00 75 11", "compare the tooltip cursor with its previous position"),
        Point::keep(0x141580f, "80 3d 39 a7 f2 00 00 0f 84 7b 01 00 00", "ordinary tooltip placement preserves the change flag"),
        Point::keep(RELEASE, "48 8b 55 88 48 83 fa 10 72 2e", "release the temporary tooltip strings"),
    ]
}

pub struct TooltipRequest {
    pub target: usize,
    pub content: TooltipContent,
    /// When `true`, locally queries the hit element's shortcut (`+0x198`) and
    /// appends the localized `SHORTCUT` line before jumping to `COMMIT`
    /// (`0x14156fb`).
    pub append_shortcut: bool,
    /// A snapshot can reuse the matching owner's pixels without a retained button.
    pub from_snapshot: bool,
}

impl TooltipRequest {
    pub const fn local(target: usize, content: TooltipContent) -> Self {
        Self { target, content, append_shortcut: false, from_snapshot: false }
    }

    pub const fn snapshot(target: usize, content: TooltipContent) -> Self {
        Self { target, content, append_shortcut: true, from_snapshot: true }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Native,
    Selecting { cached_owner: Option<CachedOwner> },
    Pending { hit: usize },
    Deferred { hit: usize },
    Rejected,
    Supplied { hit: usize, cached_owner: Option<CachedOwner>, from_snapshot: bool },
    Placed { changed: bool, moved: bool },
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fade {
    AwaitingPixels,
    Advancing,
    Settled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    Hidden,
    Untextured,
    Textured,
}

impl Holder {
    fn read(m: &Memory, holder: usize) -> Result<Self> {
        if m.u8(holder + GuiElement::VISIBLE)? == 0 {
            return Ok(Self::Hidden);
        }
        let node = m.ptr(holder + super::WINDOW_GUI)?;
        Ok(if node != 0 && resources::texture_ready(m, node + TextTexture::TEXTURE)? { Self::Textured } else { Self::Untextured })
    }
}

impl Fade {
    /// 0x1415171 sets opacity from the previous elapsed time. The first
    /// Show can still be fully transparent even after this turn adds dt.
    fn advance(self, elapsed: f32, was_shown: bool, holder: Holder, changed: bool, progress: &mut Progress) -> Self {
        let shown = holder != Holder::Hidden;
        let pending = shown && (changed || !was_shown || self == Self::AwaitingPixels);
        // Require at least one 8-bit alpha step before claiming a change.
        let visible = holder == Holder::Textured && elapsed.is_finite() && elapsed * 4. >= 1. / 255.;
        let next = if pending && !visible {
            Self::AwaitingPixels
        } else if shown && elapsed < 0.25 {
            Self::Advancing
        } else {
            Self::Settled
        };
        progress.tooltip = pending && visible;
        progress.tooltip_hidden = was_shown && !visible;
        progress.tooltip_motion |= self != Self::Settled || next != Self::Settled;
        next
    }
}

#[derive(Clone, Copy, Debug)]
struct PendingFade {
    hit: usize,
    base_elapsed: f32,
    since: Instant,
}

impl PendingFade {
    fn elapsed_at(self, now: Instant) -> f32 {
        let base = if self.base_elapsed.is_finite() && self.base_elapsed > 0. { self.base_elapsed } else { 0. };
        base + now.saturating_duration_since(self.since).as_secs_f32().min(1.)
    }
}

/// The holder can be hidden or lose its cached placement while the owner
/// still owes only the time since the last display turn.
struct Timing {
    owner: usize,
    clock: WallClockDt,
    spent: bool,
    local: Option<Fade>,
    pending_fade: Option<PendingFade>,
}

impl Timing {
    const fn new(owner: usize) -> Self {
        Self { owner, clock: WallClockDt::new(0., 0.25), spent: false, local: None, pending_fade: None }
    }

    fn select(&mut self, owner: usize) {
        if self.owner != owner {
            *self = Self::new(owner);
        }
    }

    fn display(&mut self, now: Instant) -> f32 {
        self.spent = true;
        self.clock.take_unclamped(now).unwrap_or(0.)
    }

    fn dismiss(&mut self, now: Instant) {
        self.display(now);
        self.local = None;
        self.pending_fade = None;
    }

    fn dismiss_keeping_pending(&mut self, now: Instant) {
        self.display(now);
        self.local = None;
    }

    fn note_pending(&mut self, hit: usize, holder_visible: bool, owner_elapsed: f32, now: Instant) {
        if self.pending_fade.is_some_and(|pending| pending.hit == hit) {
            return;
        }
        let base_elapsed = if holder_visible && owner_elapsed.is_finite() && owner_elapsed > 0. {
            owner_elapsed
        } else if let Some(pending) = self.pending_fade {
            pending.elapsed_at(now)
        } else {
            0.
        };
        self.pending_fade = Some(PendingFade { hit, base_elapsed, since: now });
    }

    fn clear_pending(&mut self) {
        self.pending_fade = None;
    }

    fn take_pending_for(&mut self, hit: usize, now: Instant) -> Option<f32> {
        let pending = self.pending_fade.take()?;
        (pending.hit == hit).then(|| pending.elapsed_at(now))
    }

    fn full(&mut self, now: Instant, native: f32) -> f32 {
        // A native pass owns any first visible pixels from now on.
        self.local = None;
        let elapsed = self.clock.take_clamped(now);
        if std::mem::take(&mut self.spent) {
            elapsed.unwrap_or(native)
        } else {
            native
        }
    }
}

static RESET_EPOCH: AtomicU64 = AtomicU64::new(0);
static REJECT_EPOCH: AtomicU64 = AtomicU64::new(0);

thread_local! {
    // Never borrow a frame across the native call. Even reentry after the
    // request has been consumed cannot fall through to world providers.
    static REQUEST: Cell<Option<TooltipRequest>> = const { Cell::new(None) };
    static STAGE: Cell<Stage> = const { Cell::new(Stage::Native) };
    static NATIVE_HIT: Cell<Option<usize>> = const { Cell::new(None) };
    static TIMING: RefCell<Timing> = const { RefCell::new(Timing::new(0)) };
    static RESTORED_ELAPSED: Cell<Option<f32>> = const { Cell::new(None) };
    static OBSERVED_EPOCHS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

fn reset_local() {
    if STAGE.get() != Stage::Native {
        STAGE.set(Stage::Cancelled);
        REQUEST.set(None);
    }
    NATIVE_HIT.set(None);
    RESTORED_ELAPSED.set(None);
    TIMING.replace(Timing::new(0));
}

fn reject_local() {
    if !matches!(STAGE.get(), Stage::Native | Stage::Cancelled) {
        REQUEST.set(None);
        STAGE.set(Stage::Rejected);
    }
}

fn cross_thread_off_main() -> bool {
    !crate::drawing::on_main_or_test_gui() && (eu4_harmony_core_base::main_thread() != 0 || eu4_harmony_core_base::is_sim_thread())
}

fn sync_cross_thread_state() {
    if !crate::drawing::on_main_or_test_gui() {
        return;
    }
    let reset = RESET_EPOCH.load(Ordering::Acquire);
    let reject = REJECT_EPOCH.load(Ordering::Acquire);
    let (seen_reset, seen_reject) = OBSERVED_EPOCHS.get();
    if seen_reset == reset && seen_reject == reject {
        return;
    }
    OBSERVED_EPOCHS.set((reset, reject));
    if seen_reset != reset {
        reset_local();
    } else if seen_reject != reject {
        reject_local();
    }
}

pub(super) fn revoke_shared() {
    RESET_EPOCH.fetch_add(1, Ordering::AcqRel);
}

pub(super) fn reset() {
    if crate::drawing::on_main_or_test_gui() {
        let reset = RESET_EPOCH.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        OBSERVED_EPOCHS.set((reset, REJECT_EPOCH.load(Ordering::Acquire)));
        reset_local();
    } else if cross_thread_off_main() {
        revoke_shared();
    } else {
        reset_local();
    }
}

pub(super) fn owner_invalidated(owner: usize) {
    if cross_thread_off_main() {
        revoke_shared();
        return;
    }
    sync_cross_thread_state();
    if owner == 0 || TIMING.with_borrow(|timing| timing.owner == owner) {
        reset_local();
    }
}

pub(super) fn has_pending_hit(owner: usize, hit: usize) -> bool {
    sync_cross_thread_state();
    hit != 0 && TIMING.with_borrow(|timing| timing.owner == owner && timing.pending_fade.is_some_and(|pending| pending.hit == hit))
}

/// Keep the original delta unless a display turn already spent part of it.
pub(super) fn full_delta(m: &Memory, idler: usize, native: f32) -> f32 {
    sync_cross_thread_state();
    let owner = m.ptr(idler + IDLER_TOOLTIPS).unwrap_or(0);
    TIMING.with_borrow_mut(|timing| {
        timing.select(owner);
        timing.full(Instant::now(), native)
    })
}

pub(super) fn placed(changed: bool, moved: bool) {
    sync_cross_thread_state();
    if tooltip_supplied() {
        STAGE.set(Stage::Placed { changed, moved });
    }
}

/// A nested presentation must neither consume the outer request nor
/// certify its hit. Invalidation still forbids touching the retired owner.
pub fn reject_nested_tooltip() {
    super::retained::invalidate();
    if crate::drawing::on_main_or_test_gui() {
        let reject = REJECT_EPOCH.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let (seen_reset, _) = OBSERVED_EPOCHS.get();
        let reset = RESET_EPOCH.load(Ordering::Acquire);
        OBSERVED_EPOCHS.set((reset, reject));
        if seen_reset != reset {
            reset_local();
        } else {
            reject_local();
        }
    } else if cross_thread_off_main() {
        REJECT_EPOCH.fetch_add(1, Ordering::AcqRel);
    } else {
        reject_local();
    }
}

/// The aggregate contains both strings from the exact hit. Only the
/// framework's own suppression takes priority.
pub fn tooltip_supplied() -> bool {
    sync_cross_thread_state();
    matches!(STAGE.get(), Stage::Supplied { .. })
}

fn inside(cursor: GameCursor, size: FrameSize) -> bool {
    let [x, y] = cursor.xy();
    !size.is_empty() && x >= 0 && y >= 0 && x as f32 <= size.width as f32 && y as f32 <= size.height as f32
}

fn on_screen(m: &Memory, cursor: usize) -> Result<Option<GameCursor>> {
    let graphics = m.ptr(m.at(SCALE))?;
    if graphics == 0 {
        return Ok(None);
    }
    let size = m.u64(graphics + FRAME_SIZE)?;
    let cursor = GameCursor::from_raw([m.i32(cursor)?, m.i32(cursor + 4)?]);
    Ok(inside(cursor, FrameSize::new(size as u32, (size >> 32) as u32)).then_some(cursor))
}

fn write_aggregate_string(m: &Memory, string_addr: usize, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    if bytes.len() <= game_string::INLINE
        && m.u64(string_addr + game_string::SIZE)? == 0
        && m.u64(string_addr + game_string::CAPACITY)? == game_string::INLINE as u64
    {
        let mut inline = [0u8; game_string::INLINE + 1];
        inline[..bytes.len()].copy_from_slice(bytes);
        m.write(string_addr, &inline[..=bytes.len()])?;
        m.write(string_addr + game_string::SIZE, &bytes.len().to_le_bytes())?;
        return Ok(());
    }
    game_string::append_checked(m, string_addr, bytes)
}

pub(in crate::drawing) use eu4_harmony_core_panels::trim_tooltip_whitespace;

pub(super) fn replace_aggregate(m: &Memory, aggregate: usize, content: &crate::drawing::publication::HoverContent) -> Result<()> {
    for (offset, bytes) in [(0, trim_tooltip_whitespace(content.main.as_bytes())), (game_string::OBJECT, trim_tooltip_whitespace(content.delayed.as_bytes()))] {
        let string = aggregate + offset;
        let data = game_string::text_address(m, string)?;
        m.write(data, &[0])?;
        m.write(string + game_string::SIZE, &0usize.to_le_bytes())?;
        write_aggregate_string(m, string, bytes)?;
    }
    m.write(aggregate + FLAGS, &content.flags.to_raw())
}

fn supply(m: &Memory, aggregate: usize, hit: usize, request: Option<TooltipRequest>) -> Result<Option<bool>> {
    let Some(request) = request.filter(|request| request.target == hit && (hit != 0 || request.from_snapshot)) else {
        return Ok(None);
    };
    let from_snapshot = request.from_snapshot;
    let mut main = request.content.main;
    if hit != 0 && request.append_shortcut {
        let shortcut = super::routing::read_element_shortcut_line(m, crate::drawing::panels::types::DisplayedObjectId::from_addr(hit))?;
        super::routing::append_shortcut_before_commit(&mut main, shortcut.as_deref());
    }
    let delayed = request.content.delayed.as_slice();
    // The dispatcher trims its own output before the shortcut is appended.
    // Other providers keep their whitespace through this handoff.
    for (offset, bytes) in [(0, main.as_slice()), (game_string::OBJECT, delayed)] {
        write_aggregate_string(m, aggregate + offset, bytes)?;
    }
    m.write(aggregate + FLAGS, &request.content.flags)?;
    m.write(aggregate + POSITION, request.content.position.xy().map(i32::to_le_bytes).as_flattened())?;
    Ok(Some(from_snapshot))
}

fn select(m: &Memory, aggregate: usize, hit: usize, in_bounds: bool, pending: bool) -> bool {
    if !in_bounds {
        STAGE.set(Stage::Rejected);
        return false;
    }
    if pending {
        REQUEST.set(None);
        STAGE.set(Stage::Pending { hit });
        return false;
    }
    // Rounding can suggest a neighbor while the precise hit is unchanged.
    let result = supply(m, aggregate, hit, REQUEST.take());
    let Stage::Selecting { cached_owner } = STAGE.get() else { return false };
    STAGE.set(match result {
        Ok(Some(from_snapshot)) => Stage::Supplied { hit, cached_owner, from_snapshot },
        Ok(None) => Stage::Deferred { hit },
        Err(_) => Stage::Rejected,
    });
    tooltip_supplied()
}

#[cfg(feature = "dev")]
pub(super) fn is_settled() -> bool {
    !on_main() || TIMING.with_borrow(|timing| timing.pending_fade.is_none())
}

fn note_pending_fade(m: &Memory, owner: usize, hit: usize) {
    if owner == 0 {
        return;
    }
    let holder_visible = readiness::holder(m, owner).ok().flatten().and_then(|holder| m.u8(holder + GuiElement::VISIBLE).ok()).is_some_and(|v| v != 0);
    let owner_elapsed = m.u32(owner + ELAPSED).map(f32::from_bits).unwrap_or(0.);
    TIMING.with_borrow_mut(|timing| {
        timing.select(owner);
        timing.note_pending(hit, holder_visible, owner_elapsed, Instant::now());
    });
}

fn clear_pending_fade(owner: usize) {
    if owner == 0 {
        return;
    }
    TIMING.with_borrow_mut(|timing| {
        if timing.owner == owner {
            timing.clear_pending();
        }
    });
}

fn restore_pending_fade(m: &Memory, owner: usize, hit: usize) {
    if owner == 0 {
        return;
    }
    let Some(holder) = readiness::holder(m, owner).ok().flatten() else { return };
    if m.u8(holder + GuiElement::VISIBLE).unwrap_or(0) == 0 {
        return;
    }
    let Some(restored) = TIMING.with_borrow_mut(|timing| {
        timing.select(owner);
        timing.take_pending_for(hit, Instant::now())
    }) else {
        return;
    };
    let current = m.u32(owner + ELAPSED).map(f32::from_bits).unwrap_or(0.);
    let applied = if current.is_finite() { current.max(restored) } else { restored };
    if m.write(owner + ELAPSED, &applied.to_le_bytes()).is_ok() {
        RESTORED_ELAPSED.set(Some(applied));
    }
}

enum ExactHover {
    Ready(TooltipRequest),
    Pending,
    Dismiss,
}

/// A native presentation can also run outside a staged frame. Always
/// start a new pass before the hit branches, including map hits.
fn native_provider(m: &Memory, owner: usize, aggregate: usize, hit: usize, cursor: usize) -> Result<Option<bool>> {
    use crate::drawing::panels::{self, DisplayedObjectId, GuiPassGuard};
    let _guard = GuiPassGuard::enter(m, None);
    let element = DisplayedObjectId::from_addr(hit);
    super::routing::begin_pass(element);
    if !panels::uses_ordered_inputs() {
        return Ok(None);
    }
    let ExactHover::Ready(request) = exact_outcome(m, owner, hit, on_screen_if_map(m, hit, cursor)?)? else { return Ok(Some(false)) };
    Ok(Some(supply(m, aggregate, hit, Some(request))?.is_some()))
}

fn on_screen_if_map(m: &Memory, hit: usize, cursor: usize) -> Result<Option<GameCursor>> {
    if hit == 0 {
        on_screen(m, cursor)
    } else {
        Ok(None)
    }
}

// Both presentation paths must use the precise hit. A map hit has no
// element address and must be picked again even if the last hit was zero.
fn exact_outcome(m: &Memory, owner: usize, hit: usize, pos: Option<GameCursor>) -> Result<ExactHover> {
    let hover = if hit == 0 {
        let Some(pos) = pos else {
            super::demands::clear();
            clear_pending_fade(owner);
            return Ok(ExactHover::Dismiss);
        };
        super::demands::map(m, pos)?
    } else {
        super::routing::snapshot_hover(m, crate::drawing::panels::DisplayedObjectId::from_addr(hit))?
    };
    Ok(match hover {
        super::SnapshotHover::Local(content) => ExactHover::Ready(TooltipRequest::local(hit, content)),
        super::SnapshotHover::Ready(content) => ExactHover::Ready(TooltipRequest::snapshot(hit, content)),
        super::SnapshotHover::Pending => {
            note_pending_fade(m, owner, hit);
            ExactHover::Pending
        }
        super::SnapshotHover::Dismiss | super::SnapshotHover::Unmanaged => {
            clear_pending_fade(owner);
            ExactHover::Dismiss
        }
    })
}

fn exact_candidate(hit: usize, candidate: Option<TooltipRequest>, resolve: impl FnOnce() -> Option<TooltipRequest>) -> Option<TooltipRequest> {
    candidate.filter(|c| hit != 0 && c.target == hit).or_else(resolve)
}

mid_hook! {
    PROVIDER(ctx) -> Discard = RELEASE, Native = PROVIDERS, Present = COMMIT, Cancel = CANCEL => {
        ctx.r15 = usize::MAX;
        if !crate::drawing::panels::uses_ordered_inputs() || eu4_harmony_core_native::speed_up::game_path(&crate::drawing::SPEED_UP) {
            NATIVE_HIT.set(None);
            return Exit::Native;
        }
        sync_cross_thread_state();
    match STAGE.get() {
            Stage::Native => {
                let m = eu4_harmony_core_native::hooked_memory();
                // The final content observer can supply managed text even
                // when the snapshot is empty. Check both selections.
                NATIVE_HIT.set(Some(ctx.r14));
                match native_provider(&m, ctx.rsi, ctx.stack_addr(0x50), ctx.r14, ctx.r12) {
                    Ok(Some(true)) => Exit::Present,
                    _ => {
                        // 0x1415703 is the call itself. Supply the two arguments
                        // normally set at COMMIT so empty content hides the prior
                        // tooltip. RELEASE alone would preserve the old pixels.
                        ctx.rcx = ctx.rsi;
                        ctx.rdx = ctx.stack_addr(0x50);
                        Exit::Cancel
                    }
                }
            },
            Stage::Selecting { .. } => {
                let m = eu4_harmony_core_native::hooked_memory();
                let cursor = on_screen(&m, ctx.r12).ok().flatten();
                let in_bounds = cursor.is_some();
                // The hit list can round to a neighbor. Retire any request
                // for the old candidate as soon as the exact hit is known.
                let hit = if in_bounds { ctx.r14 } else { 0 };
                super::coordinator::leave_unless(crate::drawing::panels::DisplayedObjectId::from_addr(hit));
                let mut pending = false;
                if !in_bounds {
                    super::demands::clear();
                    clear_pending_fade(ctx.rsi);
                } else if let Some(existing) = exact_candidate(hit, REQUEST.take(), || None) {
                    if existing.content.main.is_empty() && existing.content.delayed.is_empty() && !existing.append_shortcut {
                        super::demands::clear();
                        clear_pending_fade(ctx.rsi);
                    }
                    REQUEST.set(Some(existing));
                } else {
                    match exact_outcome(&m, ctx.rsi, hit, cursor) {
                        Ok(ExactHover::Ready(req)) => REQUEST.set(Some(req)),
                        Ok(ExactHover::Pending) => pending = true,
                        Ok(ExactHover::Dismiss) | Err(_) => {}
                    }
                }
                if select(&m, ctx.stack_addr(0x50), ctx.r14, in_bounds, pending) {
                    Exit::Present
                } else {
                    Exit::Discard
                }
            }
            _ => {
                reject_nested_tooltip();
                Exit::Discard
            }
        }
    }
}

/// 0x1415bf0 has trimmed the main text and applied the game's delay.
/// The temporary string is complete but the cached text and texture have
/// not changed. Release the selection if recording has to wait.
fn can_commit(ready: impl FnOnce(usize, Option<CachedOwner>, bool) -> Result<bool>) -> bool {
    sync_cross_thread_state();
    match STAGE.get() {
        Stage::Native => {
            let Some(hit) = NATIVE_HIT.get() else { return true };
            // Only an accepted selection may reach placement. A declined
            // selection leaves the hit for AFTER_COMMIT to discard.
            if ready(hit, None, true) == Ok(true) && NATIVE_HIT.get() == Some(hit) {
                NATIVE_HIT.set(None);
                true
            } else {
                false
            }
        }
        Stage::Supplied { hit, cached_owner, from_snapshot } => {
            let supported = ready(hit, cached_owner, from_snapshot) == Ok(true) && cached_owner.is_none_or(CachedOwner::current);
            if !tooltip_supplied() {
                return false;
            }
            if !supported {
                STAGE.set(Stage::Pending { hit });
            }
            supported
        }
        _ => false,
    }
}

fn commit_selected_text(m: &Memory, owner: usize, text: &[u8]) -> bool {
    let accepted = can_commit(|hit, cached_owner, from_snapshot| {
        if let Some(cached) = cached_owner {
            if !cached.same_hit(m, owner, hit)? {
                return Ok(false);
            }
        }
        let Some(holder) = readiness::holder(m, owner)? else { return Ok(false) };
        // An empty selection only hides the holder.
        if text.is_empty() {
            return Ok(true);
        }
        let owner_for_cache = if from_snapshot { (m.ptr(owner + TARGET)? == hit).then_some(owner) } else { cached_owner.map(|_| owner) };
        Ok(readiness::check(m, holder, text, owner_for_cache)?.ready())
    });
    if !accepted {
        sync_cross_thread_state();
        match STAGE.get() {
            Stage::Pending { hit } => note_pending_fade(m, owner, hit),
            Stage::Native => {
                if let Some(hit) = NATIVE_HIT.get() {
                    note_pending_fade(m, owner, hit);
                }
            }
            _ => {}
        }
    }
    accepted
}

mid_hook! {
    SELECTED_TEXT(ctx) -> Compare = COMPARE, Discard = RELEASE_TEXT => {
        ctx.rcx = ctx.stack_addr(0x70);
        // This stack string belongs to the suspended native call.
        let selected_bytes = unsafe { game_string::text(ctx.rcx as *const u8) };
        if commit_selected_text(&eu4_harmony_core_native::hooked_memory(), ctx.r13, selected_bytes) {
            Exit::Compare
        } else {
            Exit::Discard
        }
    }
}

/// A false result can also mean unchanged text. Only a rejected
/// selection skips placement and the writes to the owner's strings and hit.
fn can_place() -> bool {
    sync_cross_thread_state();
    match STAGE.get() {
        Stage::Native => NATIVE_HIT.take().is_none(),
        Stage::Supplied { .. } => true,
        _ => false,
    }
}

mid_hook! {
    AFTER_COMMIT(ctx) -> Place = PLACE, Discard = RELEASE => {
        if can_place() {
            let m = eu4_harmony_core_native::hooked_memory();
            restore_pending_fade(&m, ctx.rsi, ctx.r14);
            ctx.rdi = ctx.rax & 0xff;
            ctx.rcx = unsafe { (ctx.r12 as *const u32).read_unaligned() } as usize;
            Exit::Place
        } else {
            Exit::Discard
        }
    }
}

struct Scope;

impl Drop for Scope {
    fn drop(&mut self) {
        REQUEST.set(None);
        RESTORED_ELAPSED.set(None);
        STAGE.set(Stage::Native);
    }
}

/// The native pass also presents published targets. Recheck those even
/// when rounding, modifiers or missing resources rule out a new request.
fn local_target(previous: usize, request: Option<&TooltipRequest>, was_local: impl FnOnce(usize) -> bool) -> bool {
    TIMING.with_borrow(|timing| timing.local.is_some()) || (previous != 0 && (request.is_some_and(|r| r.target == previous) || was_local(previous)))
}

/// A rounded candidate may have skipped the copied button entirely.
/// Recheck its binding using only the precise hit from this presentation.
fn keep_deferred(m: &Memory, idler: usize, previous: usize, prior: Option<&super::Retained>) -> bool {
    let (Stage::Deferred { hit } | Stage::Pending { hit }) = STAGE.get() else { return false };
    hit != 0 && hit == previous && prior.is_none_or(|old| matches!(old.continuation(m, idler, hit), Ok(Some(_))))
}

/// RELEASE skips the commit but 0x1415171 still advances the holder's
/// fade. Hiding it now would restart every full update at alpha zero
/// and also lose the delayed-text timer.
fn advance_deferred(visible: bool, elapsed: f32, holder: impl FnOnce() -> Result<Holder>, progress: &mut Progress) -> Result<()> {
    // A local change may still be awaiting its first pixels. Never take
    // credit for text supplied by the preceding full update.
    if let Some(fade) = TIMING.with_borrow(|timing| timing.local) {
        let next = fade.advance(elapsed, visible, holder()?, false, progress);
        TIMING.with_borrow_mut(|timing| timing.local = Some(next));
    } else {
        progress.tooltip_motion = visible && elapsed < 0.25;
    }
    Ok(())
}

/// Only the exact hit can consume these bytes. Unsupported hits dismiss a
/// local tooltip and leave subsequent native input and hover work intact.
/// Return true only for a completed placement on the same target, including
/// one with unchanged text. Placement precedes the native hit store.
pub fn display_tooltip(
    m: &Memory,
    idler: usize,
    can_hit: bool,
    request: Option<TooltipRequest>,
    retained: Option<&super::Retained>,
    was_local: impl FnOnce(usize) -> bool,
    progress: &mut Progress,
) -> Result<bool> {
    sync_cross_thread_state();
    if !crate::drawing::panels::uses_ordered_inputs() || STAGE.get() != Stage::Native || !on_main() || !flags::input_active() || m.u8(m.at(OTHER_CAMERA))? != 0
    {
        return Ok(false);
    }
    let owner = m.ptr(idler + IDLER_TOOLTIPS)?;
    if owner == 0 {
        reset();
        return Ok(false);
    }
    TIMING.with_borrow_mut(|timing| timing.select(owner));
    let previous = m.ptr(owner + TARGET)?;
    let prior = retained.filter(|hit| hit.owns(previous));
    let local = prior.is_some() || local_target(previous, request.as_ref(), was_local);
    if request.is_none() && !local && !(can_hit && crate::drawing::panels::uses_ordered_inputs()) {
        return Ok(false);
    }
    let Some(holder) = readiness::holder(m, owner)? else {
        reset();
        return Ok(false);
    };
    let visible = m.u8(holder + GuiElement::VISIBLE)? != 0;
    if can_hit {
        let _scope = Scope;
        let elapsed = f32::from_bits(m.u32(owner + ELAPSED)?);
        let dt = TIMING.with_borrow_mut(|timing| timing.display(Instant::now()));
        // Only the current scene's completed native presentation can
        // supply existing pixels. The exact hit is checked again at commit.
        let cached_owner = prior.zip(request.as_ref()).and_then(|(old, new)| old.cached_owner(owner, new));
        REQUEST.set(request);
        STAGE.set(Stage::Selecting { cached_owner });
        let update: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(UPDATE)) };
        unsafe { update(idler, dt) };
        if STAGE.get() == Stage::Cancelled {
            return Ok(false);
        }
        if keep_deferred(m, idler, previous, prior) {
            advance_deferred(visible, elapsed, || Holder::read(m, holder), progress)?;
            return Ok(false);
        }
        if matches!(STAGE.get(), Stage::Pending { .. }) {
            // Hide stale pixels without consuming the new hit's fade.
            dismiss_keeping_pending(m, owner)?;
            progress.tooltip_hidden = visible;
            return Ok(false);
        }
        if let Stage::Placed { changed, moved } = STAGE.get() {
            let applied_elapsed = RESTORED_ELAPSED.take().map_or(elapsed, |restored| elapsed.max(restored));
            let holder = Holder::read(m, holder)?;
            progress.tooltip_motion = moved;
            TIMING.with_borrow_mut(|timing| {
                let fade = timing.local.unwrap_or(Fade::Settled);
                timing.local = Some(fade.advance(applied_elapsed, visible, holder, changed, progress));
            });
            return Ok(holder == Holder::Textured && previous != 0 && m.ptr(owner + TARGET)? == previous);
        }
    }
    dismiss(m, owner)?;
    progress.tooltip_hidden = visible;
    Ok(false)
}

/// At 0x81f020 a null hit asks the map for content. Keep a GUI hit
/// intact when the map under it moves. Never call the map provider here.
pub(in crate::drawing) fn dismiss_map(m: &Memory, idler: usize) -> Result<bool> {
    sync_cross_thread_state();
    if STAGE.get() != Stage::Native || m.u8(m.at(OTHER_CAMERA))? != 0 {
        return Ok(false);
    }
    let owner = m.ptr(idler + IDLER_TOOLTIPS)?;
    if owner == 0 || m.ptr(owner + TARGET)? != 0 {
        return Ok(false);
    }
    let Some(holder) = readiness::holder(m, owner)? else { return Ok(false) };
    if m.u8(holder + GuiElement::VISIBLE)? == 0 {
        return Ok(false);
    }
    dismiss(m, owner)?;
    Ok(true)
}

/// Immediately dismisses any visible tooltip owned by `idler` when its target
/// control was rebound or left, without invoking any world provider.
pub fn dismiss_tooltip_now(m: &Memory, idler: usize) -> Result<bool> {
    sync_cross_thread_state();
    if STAGE.get() != Stage::Native || m.u8(m.at(OTHER_CAMERA))? != 0 {
        return Ok(false);
    }
    let owner = m.ptr(idler + IDLER_TOOLTIPS)?;
    if owner == 0 {
        return Ok(false);
    }
    clear_pending_fade(owner);
    let Some(holder) = readiness::holder(m, owner)? else { return Ok(false) };
    let visible = m.u8(holder + GuiElement::VISIBLE)? != 0;
    let has_target = m.ptr(owner + TARGET)? != 0;
    if !visible && !has_target {
        super::clear();
        return Ok(false);
    }
    dismiss(m, owner)?;
    Ok(visible)
}

fn dismiss(m: &Memory, owner: usize) -> Result<()> {
    // The native hide helper skips 0x1415253, where an ordinary
    // hidden update zeroes the timer. Keep the wall-clock boundary.
    TIMING.with_borrow_mut(|timing| {
        timing.select(owner);
        timing.dismiss(Instant::now());
    });
    super::clear();
    m.write(owner + ELAPSED, &0f32.to_le_bytes())?;
    HIDE.call(m, [owner])?;
    Ok(())
}

fn dismiss_keeping_pending(m: &Memory, owner: usize) -> Result<()> {
    TIMING.with_borrow_mut(|timing| {
        timing.select(owner);
        timing.dismiss_keeping_pending(Instant::now());
    });
    super::clear();
    m.write(owner + ELAPSED, &0f32.to_le_bytes())?;
    HIDE.call(m, [owner])?;
    Ok(())
}

#[cfg(test)]
pub(in crate::drawing) fn assert_projected_hover(m: &Memory, hit: usize, expected: TooltipContent) {
    use crate::drawing::panels::{self, DisplayedObjectId, SnapshotHover};
    use eu4_harmony_core_native::test_image::Object;
    let aggregate = Object::new(POSITION + 8).string(0, "").string(game_string::OBJECT, "");
    assert_eq!(native_provider(m, 0, aggregate.at(), hit, 0).unwrap(), Some(true));
    assert_eq!(game_string::read(m, aggregate.at()).unwrap(), expected.main);
    assert_eq!(game_string::read(m, aggregate.at() + game_string::OBJECT).unwrap(), expected.delayed);
    assert_eq!(m.u32(aggregate.at() + FLAGS).unwrap().to_le_bytes(), expected.flags);
    assert_eq!(panels::snapshot_hover(m, DisplayedObjectId::from_addr(hit)).unwrap(), SnapshotHover::Ready(expected));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::GuiPos;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn moving_the_map_dismisses_only_visible_map_text_and_resets_its_fade() {
        use super::super::{TOOLTIPS_WINDOW, WINDOW_GUI};
        use eu4_harmony_core_native::test_image::Image;

        extern "C" fn hide(owner: usize) {
            let holder = unsafe { *((owner + TOOLTIPS_WINDOW) as *const usize) };
            unsafe { *((holder + GuiElement::VISIBLE) as *mut u8) = 0 };
        }

        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.i32(OTHER_CAMERA, 0).function(HIDE.rva(), hide as *const ());
        let m = image.memory();
        let node = Object::new(8).u64(0, m.at(TextTexture::CLASS) as u64);
        let holder = Object::new(WINDOW_GUI + 8).u64(0, m.at(readiness::HOLDER) as u64).u8(GuiElement::VISIBLE, 1).points_to(WINDOW_GUI, node);
        let owner = Object::new(ELAPSED + 4)
            .u64(0, m.at(readiness::OWNER) as u64)
            .u64(TOOLTIPS_WINDOW, holder.at() as u64)
            .u64(TARGET, 7)
            .u32(ELAPSED, 0.25f32.to_bits());
        let idler = Object::new(IDLER_TOOLTIPS + 8).u64(IDLER_TOOLTIPS, owner.at() as u64);
        let moved = || dismiss_map(m, idler.at()).unwrap();
        assert!(!moved());
        owner.set(TARGET, &0usize.to_le_bytes());
        image.i32(OTHER_CAMERA, 1);
        assert!(!moved());
        assert_eq!(m.u32(owner.at() + ELAPSED).unwrap(), 0.25f32.to_bits());
        image.i32(OTHER_CAMERA, 0);
        assert!(moved());
        assert_eq!(m.u32(owner.at() + ELAPSED).unwrap(), 0);
        assert_eq!(m.u8(holder.at() + GuiElement::VISIBLE).unwrap(), 0);
        assert!(!moved());
        note_pending_fade(m, owner.at(), 0);
        assert!(!dismiss_tooltip_now(m, idler.at()).unwrap());
        assert!(TIMING.with_borrow(|timing| timing.pending_fade.is_none()));
        note_pending_fade(m, owner.at(), 7);
        restore_pending_fade(m, owner.at(), 7);
        assert!(TIMING.with_borrow(|timing| timing.pending_fade.is_some()));
        assert_eq!(m.u32(owner.at() + ELAPSED).unwrap(), 0);
        holder.set(GuiElement::VISIBLE, &[1]);
        restore_pending_fade(m, owner.at(), 7);
        assert!(TIMING.with_borrow(|timing| timing.pending_fade.is_none()));
        reset();
    }

    #[test]
    fn exact_map_or_changed_control_requires_a_new_answer() {
        for hit in [0, 9] {
            let answer = exact_candidate(hit, Some(request()), || Some(TooltipRequest::snapshot(hit, request().content))).unwrap();
            assert!(answer.from_snapshot);
            assert_eq!(answer.target, hit);
            assert!(exact_candidate(hit, Some(request()), || None).is_none());
        }
        assert!(exact_candidate(0, Some(TooltipRequest::snapshot(0, request().content)), || None).is_none());
        assert!(exact_candidate(7, Some(request()), || panic!("same control")).is_some());
    }

    fn request() -> TooltipRequest {
        TooltipRequest::local(7, TooltipContent { main: Vec::new(), delayed: Vec::new(), flags: [1, 1, 0, 1], position: GuiPos::new(320, -45) })
    }

    #[test]
    fn every_source_retries_the_same_selection_locally_with_its_fade() {
        let _scope = Scope;
        reset();
        readiness::with_active_tooltip(|m, owner, _, _, _, _| {
            let text = b"\xa3adm\xa3\n--------------\n@FRA\xa4";
            for from_snapshot in [false, true] {
                let supplied = Stage::Supplied { hit: 7, cached_owner: None, from_snapshot };
                STAGE.set(supplied);
                assert!(!commit_selected_text(m, owner.at(), text));
                assert!(STAGE.get() == Stage::Pending { hit: 7 });
                assert!(!can_place());
                let since = TIMING.with_borrow(|t| t.pending_fade.unwrap().since);
                STAGE.set(supplied);
                assert!(!commit_selected_text(m, owner.at(), text));
                assert_eq!(TIMING.with_borrow(|t| t.pending_fade.unwrap().since), since);
                let _flags = flags::activate_for_input(&flags::Snapshot::default());
                STAGE.set(supplied);
                assert!(commit_selected_text(m, owner.at(), text));
                assert!(can_place());
                restore_pending_fade(m, owner.at(), 7);
                assert!(TIMING.with_borrow(|t| t.pending_fade.is_none()));
            }
            STAGE.set(Stage::Native);
            NATIVE_HIT.set(Some(7));
            assert!(!commit_selected_text(m, owner.at(), text));
            assert!(!can_place());
            let _flags = flags::activate(&flags::Snapshot::default(), false);
            NATIVE_HIT.set(Some(7));
            assert!(commit_selected_text(m, owner.at(), text));
            assert!(can_place());
        });
        reset();
    }

    #[test]
    fn a_snapshot_can_reuse_matching_inline_icons_without_a_retained_button() {
        let _scope = Scope;
        reset();
        readiness::with_active_tooltip(|m, owner, _, _, _, _| {
            let text = b"\xa3adm\xa3\nShortcut: X";
            owner.set(readiness::CACHED_TEXT, &(text.as_ptr() as usize).to_le_bytes());
            owner.set(readiness::CACHED_TEXT + game_string::SIZE, &text.len().to_le_bytes());
            owner.set(readiness::CACHED_TEXT + game_string::CAPACITY, &text.len().to_le_bytes());
            for hit in [7usize, 0] {
                let stage = Stage::Supplied { hit, cached_owner: None, from_snapshot: true };
                owner.set(TARGET, &8usize.to_le_bytes());
                STAGE.set(stage);
                assert!(!commit_selected_text(m, owner.at(), text));
                assert!(!can_place());
                owner.set(TARGET, &hit.to_le_bytes());
                STAGE.set(stage);
                assert!(commit_selected_text(m, owner.at(), text));
                assert!(can_place());
            }
        });
        reset();
    }

    #[test]
    fn native_and_gui_war_taxes_share_a_lease_and_supply_the_shortcut_once() {
        use crate::drawing::{
            panels::{self, DisplayedObjectId, GuiPassGuard, SnapshotHover},
            publication::*,
        };
        use eu4_harmony_core_native::{
            objects::{campaign::Tag, gui::classes, GuiButton},
            test_image::Image,
        };

        let _lock = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let button = Object::new(0x300)
            .u64(0, m.at(classes::BUTTON) as u64)
            .points_to(GuiButton::DEFINITION, Object::new(GuiButton::SHORTCUT + 32).string(GuiButton::SHORTCUT, "W"));
        let root = Object::new(0x100).u64(0, m.at(classes::WINDOW) as u64).u64(8, button.at() as u64);
        let aggregate = Object::new(POSITION + 8).string(0, "").string(game_string::OBJECT, "");
        let bus = world_executor();
        let actor = Tag(0x0100_0001_0041_5246);
        bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
        let hit = DisplayedObjectId::from_addr(button.at());
        let native = || native_provider(m, 0, aggregate.at(), hit.addr(), 0).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let _pass = GuiPassGuard::enter(m, None);
        let content = HoverContent::new(GameText::from_bytes("Tax").unwrap(), GameText::from_bytes("Cost").unwrap());
        let host = panels::HostWindowId::from_addr(root.at());
        assert!(panels::tooltips::publish_host(host, bus.acquire().unwrap().sequence(), std::collections::BTreeMap::from([(hit, content)])));
        assert_eq!(native(), Some(true));
        assert_eq!(game_string::read(m, aggregate.at()).unwrap(), b"Tax\nShortcut: W");
        assert_eq!(game_string::read(m, aggregate.at() + game_string::OBJECT).unwrap(), b"Cost");
        let SnapshotHover::Ready(content) = panels::snapshot_hover(m, hit).unwrap() else { panic!("expected the active snapshot") };
        assert_eq!(content.main, b"Tax");
        assert_eq!(content.delayed, b"Cost");
        assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    }

    #[test]
    fn a_clipped_banner_cannot_extend_the_manager_beyond_its_inclusive_pixel_bounds() {
        let screen = FrameSize::new(1920, 1080);
        for xy in [[0, 0], [1920, 1080]] {
            assert!(inside(GameCursor::from_raw(xy), screen));
        }
        for xy in [[-1, 5], [5, -1], [1921, 1], [1, 1081]] {
            assert!(!inside(GameCursor::from_raw(xy), screen));
        }
    }

    #[test]
    fn map_content_requires_a_snapshot_and_never_retains_another_province() {
        let _scope = Scope;
        let m = Memory { base: 0 };
        let aggregate = Object::new(POSITION + 8).string(0, "").string(game_string::OBJECT, "");
        let content = request().content;
        assert_eq!(supply(&m, aggregate.at(), 0, Some(TooltipRequest::local(0, content))).unwrap(), None);
        assert_eq!(supply(&m, aggregate.at(), 0, Some(TooltipRequest::snapshot(0, request().content))).unwrap(), Some(true));
        STAGE.set(Stage::Deferred { hit: 0 });
        assert!(!keep_deferred(&m, 0, 0, None));
    }

    #[test]
    fn only_an_exact_nonzero_hit_can_write_the_fresh_aggregate() {
        let m = Memory { base: 0 };
        let aggregate = Object::new(POSITION + 8).string(0, "").string(game_string::OBJECT, "");
        for hit in [0, 8] {
            assert_eq!(supply(&m, aggregate.at(), hit, Some(request())).unwrap(), None);
            assert_eq!(m.u32(aggregate.at() + FLAGS), Ok(0));
        }
        assert_eq!(supply(&m, aggregate.at(), 7, None).unwrap(), None);
        assert_eq!(supply(&m, aggregate.at(), 7, Some(request())).unwrap(), Some(false));
        assert_eq!(m.bytes(aggregate.at() + FLAGS, 4).unwrap(), request().content.flags);
        assert_eq!(m.i32(aggregate.at() + POSITION), Ok(320));
        assert_eq!(m.i32(aggregate.at() + POSITION + 4), Ok(-45));
    }

    #[test]
    fn supply_preserves_provider_whitespace_in_both_strings() {
        let m = Memory { base: 0 };
        let aggregate = Object::new(POSITION + 8).string(0, "").string(game_string::OBJECT, "");
        let mut tip = request();
        tip.content.main = b"\r\nTax \nRate ".to_vec();
        tip.content.delayed = b"\t Cost\xa0\t\r\n".to_vec();
        assert_eq!(supply(&m, aggregate.at(), 7, Some(tip)).unwrap(), Some(false));
        assert_eq!(game_string::read(&m, aggregate.at()).unwrap(), b"\r\nTax \nRate ");
        assert_eq!(game_string::read(&m, aggregate.at() + game_string::OBJECT).unwrap(), b"\t Cost\xa0\t\r\n");
    }

    #[test]
    fn empty_snapshot_commits_a_shortcut_for_each_button_class() {
        use eu4_harmony_core_native::{objects::GuiButton, test_image::Image};

        let image = Image::new();
        let m = image.memory();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        use super::super::routing::{ELEMENT_SHORTCUT_SLOT, SHORTCUT_CLASSES};
        let classes = SHORTCUT_CLASSES;
        for class in classes {
            image.u64(class + ELEMENT_SHORTCUT_SLOT, m.at(0x15aeea0usize) as u64);
        }
        for class in classes {
            let button = Object::new(GuiButton::INDEX + 4)
                .u64(0, (m.at(class + ELEMENT_SHORTCUT_SLOT) - ELEMENT_SHORTCUT_SLOT) as u64)
                .points_to(GuiButton::DEFINITION, Object::new(GuiButton::SHORTCUT + game_string::OBJECT).string(GuiButton::SHORTCUT, "X"));
            let aggregate = Object::new(POSITION + 8).string(0, "").string(game_string::OBJECT, "");
            let request = TooltipRequest::snapshot(
                button.at(),
                TooltipContent { main: Vec::new(), delayed: Vec::new(), flags: [1, 0, 0, 1], position: GuiPos::new(0, 0) },
            );
            assert_eq!(supply(m, aggregate.at(), button.at(), Some(request)).unwrap(), Some(true));
            assert_eq!(game_string::read(m, aggregate.at()).unwrap(), b"\nShortcut: X");
        }
    }

    #[test]
    fn snapshot_supply_appends_shortcut_before_commit_without_touching_delayed_string() {
        use eu4_harmony_core_native::objects::{gui::classes, GuiButton};

        let m = Memory { base: 0 };
        let btn = Object::new(GuiButton::INDEX + 4)
            .u64(0, classes::BUTTON as u64)
            .points_to(GuiButton::DEFINITION, Object::new(GuiButton::SHORTCUT + game_string::OBJECT).string(GuiButton::SHORTCUT, "W"));
        let aggregate = Object::new(POSITION + 8).string(0, "").string(game_string::OBJECT, "");
        let snap_req = TooltipRequest::snapshot(
            btn.at(),
            TooltipContent { main: b"Tax".to_vec(), delayed: b"Cost".to_vec(), flags: [1, 0, 0, 1], position: GuiPos::new(0, 0) },
        );
        // `"Tax\nShortcut: W"` is 15 bytes == `game_string::INLINE`!
        assert_eq!(supply(&m, aggregate.at(), btn.at(), Some(snap_req)).unwrap(), Some(true));
        assert_eq!(game_string::read(&m, aggregate.at()).unwrap(), b"Tax\nShortcut: W");
        assert_eq!(game_string::read(&m, aggregate.at() + game_string::OBJECT).unwrap(), b"Cost");
    }

    #[test]
    fn a_retired_owner_cannot_reopen_dispatch() {
        {
            let _scope = Scope;
            STAGE.set(Stage::Supplied { hit: 7, cached_owner: None, from_snapshot: false });
            assert!(tooltip_supplied());
            reset();
            placed(true, false);
            assert!(STAGE.get() == Stage::Cancelled);
        }
        assert!(STAGE.get() == Stage::Native);
    }

    #[test]
    fn a_native_update_without_an_ordered_hit_keeps_its_own_layout() {
        assert!(can_commit(|_, _, _| panic!("full update owns layout")));
        assert!(can_place());
        let _scope = Scope;
        STAGE.set(Stage::Supplied { hit: 7, cached_owner: None, from_snapshot: false });
        assert!(can_commit(|_, _, _| Ok(true)));
        assert!(can_place());
        placed(true, false);
        assert!(STAGE.get() == Stage::Placed { changed: true, moved: false });
    }

    #[test]
    fn a_deferred_expansion_preserves_only_the_same_hit_and_its_pending_fade() {
        let _scope = Scope;
        STAGE.set(Stage::Supplied { hit: 7, cached_owner: None, from_snapshot: false });
        assert!(!can_commit(|_, _, _| Ok(false)));
        assert!(!can_place());
        placed(true, false);
        assert!(STAGE.get() == Stage::Pending { hit: 7 });
        TIMING.with_borrow_mut(|timing| timing.local = Some(Fade::AwaitingPixels));
        let mut turn = Progress::default();
        let m = Memory { base: 0 };
        assert!(!keep_deferred(&m, 0, 8, None));
        assert!(!turn.tooltip);
        assert!(keep_deferred(&m, 0, 7, None));
        advance_deferred(true, 0.016, || Ok(Holder::Textured), &mut turn).unwrap();
        assert!(turn.tooltip);
        reset();
    }

    #[test]
    fn a_nested_update_or_invalidation_during_checks_cannot_resume_layout() {
        for cancel in [reject_nested_tooltip, reset] {
            let _scope = Scope;
            STAGE.set(Stage::Supplied { hit: 7, cached_owner: None, from_snapshot: false });
            assert!(!can_commit(|_, _, _| {
                cancel();
                Ok(true)
            }));
            assert!(!can_commit(|_, _, _| panic!("rejected presentation")));
            assert!(!can_place());
        }
    }

    #[test]
    fn placement_distinguishes_delayed_content_from_cursor_motion() {
        let _scope = Scope;
        for changed in [true, false] {
            STAGE.set(Stage::Supplied { hit: 7, cached_owner: None, from_snapshot: false });
            placed(changed, !changed);
            assert!(STAGE.get() == Stage::Placed { changed, moved: !changed });
        }
    }

    #[test]
    fn a_shown_holder_requires_a_backing_texture() {
        let m = Memory { base: 0 };
        let wrapper = Object::new(8);
        let node = Object::new(TextTexture::TEXTURE + 8).u64(TextTexture::TEXTURE, wrapper.at() as u64);
        let holder = Object::new(super::super::WINDOW_GUI + 8).u64(super::super::WINDOW_GUI, node.at() as u64);
        assert_eq!(Holder::read(&m, holder.at()), Ok(Holder::Hidden));
        holder.set(GuiElement::VISIBLE, &[1]);
        assert_eq!(Holder::read(&m, holder.at()), Ok(Holder::Untextured));
        wrapper.set(0, &1usize.to_le_bytes());
        assert_eq!(Holder::read(&m, holder.at()), Ok(Holder::Textured));
    }

    #[test]
    fn content_counts_once_when_its_first_pixels_or_delayed_text_appear() {
        let mut turn = Progress::default();
        let fade = Fade::Settled.advance(0., false, Holder::Textured, true, &mut turn);
        assert!(!turn.tooltip && turn.tooltip_motion);
        let fade = fade.advance(0.016, true, Holder::Untextured, false, &mut turn);
        assert!(!turn.tooltip && turn.tooltip_motion);
        let fade = fade.advance(0.024, true, Holder::Textured, false, &mut turn);
        assert!(turn.tooltip);
        let fade = fade.advance(0.030, true, Holder::Textured, false, &mut turn);
        assert!(!turn.tooltip);
        let fade = fade.advance(1.1, true, Holder::Textured, true, &mut turn);
        assert!(turn.tooltip);
        let fade = fade.advance(1.2, true, Holder::Hidden, true, &mut turn);
        assert!(!turn.tooltip && turn.tooltip_hidden);
        assert!(fade == Fade::Settled);
    }

    #[test]
    fn native_takes_over_the_first_visible_pixels_and_only_the_remaining_time() {
        use std::time::Duration;
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut timing = Timing::new(7);
        assert_eq!(timing.full(start, 0.5), 0.5);
        assert_eq!(timing.display(at(8)), 0.008);
        timing.local = Some(Fade::AwaitingPixels);
        assert_eq!(timing.full(at(11), 0.011), 0.003);
        assert!(timing.local.is_none());
        assert_eq!(timing.full(at(15), 0.5), 0.5);
        timing.display(at(17));
        timing.dismiss(at(20));
        assert_eq!(timing.full(at(26), 0.011), 0.006);
        timing.display(at(28));
        timing.select(8);
        assert_eq!(timing.full(at(31), 0.005), 0.005);
    }

    #[test]
    fn inline_keeps_the_clock_until_the_native_update_or_owner_invalidation() {
        let m = Memory { base: 0 };
        let idler = Object::new(IDLER_TOOLTIPS + 8).u64(IDLER_TOOLTIPS, 7);
        reset();
        assert_eq!(full_delta(&m, idler.at(), 0.5), 0.5);
        TIMING.with_borrow_mut(|timing| timing.display(Instant::now()));
        super::super::clear();
        assert!(full_delta(&m, idler.at(), 0.5) <= 0.25);
        TIMING.with_borrow_mut(|timing| timing.display(Instant::now()));
        super::super::clear();
        super::super::owner_invalidated(7);
        assert_eq!(full_delta(&m, idler.at(), 0.5), 0.5);
        reset();
    }

    #[test]
    fn a_native_presentation_of_a_published_target_is_rechecked_even_without_a_request() {
        reset();
        assert!(local_target(7, None, |key| key == 7));
        assert!(local_target(7, Some(&request()), |_| panic!("known hit")));
        assert!(!local_target(0, None, |_| panic!("no previous GUI hit")));
        assert!(!local_target(8, None, |key| key == 7));
        TIMING.with_borrow_mut(|timing| timing.local = Some(Fade::Settled));
        assert!(local_target(8, None, |_| panic!("previous local pass")));
        reset();
    }

    #[test]
    fn a_deferred_pass_keeps_only_the_previous_precise_hit() {
        let m = Memory { base: 0 };
        for (candidate, hit, in_bounds, keep) in [
            (Some(7), 8, true, false),
            (Some(8), 7, true, true),
            (None, 7, true, true),
            (None, 8, true, false),
            (None, 0, true, false),
            (Some(7), 7, false, false),
        ] {
            let _scope = Scope;
            REQUEST.set(candidate.map(|target| TooltipRequest { target, ..request() }));
            STAGE.set(Stage::Selecting { cached_owner: None });
            assert!(!select(&m, 0, hit, in_bounds, false));
            let mut turn = Progress::default();
            assert_eq!(keep_deferred(&m, 0, 7, None), keep);
            if keep {
                advance_deferred(true, 0.05, || Ok(Holder::Textured), &mut turn).unwrap();
            }
            assert_eq!(turn.tooltip_motion, keep);
            assert!(!turn.tooltip);
            reject_nested_tooltip();
            assert!(!keep_deferred(&m, 0, 7, None));
        }
    }

    #[test]
    fn a_rounded_neighbor_cannot_preserve_a_rebound_buttons_tooltip() {
        use eu4_harmony_core_native::objects::gui::GuiButton;

        let _scope = Scope;
        let m = Memory { base: 0 };
        super::super::Retained::with_test_button(|prior, idler, button| {
            REQUEST.set(Some(request()));
            STAGE.set(Stage::Selecting { cached_owner: None });
            assert!(!select(&m, 0, button.at(), true, false));
            let keep = || keep_deferred(&m, idler, button.at(), Some(prior));
            assert!(keep());
            button.set(GuiButton::KEY, &[1]);
            assert!(!keep());
            button.set(GuiButton::KEY, &[0]);
            assert!(!keep());
        });
    }

    #[test]
    fn a_deferred_hit_can_show_a_pending_local_change_only_once() {
        let _scope = Scope;
        STAGE.set(Stage::Deferred { hit: 7 });
        TIMING.with_borrow_mut(|timing| timing.local = Some(Fade::AwaitingPixels));
        for first in [true, false] {
            let mut turn = Progress::default();
            advance_deferred(true, 0.05, || Ok(Holder::Textured), &mut turn).unwrap();
            assert_eq!(turn.tooltip, first);
        }
        reset();
    }

    #[test]
    fn pending_hover_preserves_prior_fade_until_resolved_or_dismissed() {
        use std::time::Duration;
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut timing = Timing::new(11);
        timing.note_pending(42, true, 0.30, start);
        // Subsequent pending polls while the holder is temporarily hidden must
        // not overwrite the captured 0.30s fade progress with zero.
        timing.dismiss_keeping_pending(at(6));
        timing.note_pending(42, false, 0.0, at(6));
        let restored = timing.take_pending_for(42, at(14)).unwrap();
        assert!((restored - 0.314).abs() < 1e-4, "expected 0.314, got {restored}");
        assert!(timing.take_pending_for(42, at(20)).is_none());

        // An actual empty/dismissed hover clears the pending fade credit.
        timing.note_pending(99, true, 0.25, at(30));
        timing.dismiss(at(40));
        assert!(timing.take_pending_for(99, at(45)).is_none());
    }

    #[test]
    fn pending_composition_preserves_fade_across_a_hidden_frame() {
        use super::super::TOOLTIPS_WINDOW;
        use eu4_harmony_core_native::test_image::Image;

        extern "C" fn hide(owner: usize) {
            let holder = unsafe { *((owner + TOOLTIPS_WINDOW) as *const usize) };
            unsafe { *((holder + GuiElement::VISIBLE) as *mut u8) = 0 };
        }

        let _scope = Scope;
        reset();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(HIDE.rva(), hide as *const ());
        let m = image.memory();
        let node = Object::new(TextTexture::FORMATTING + 1).u64(0, m.at(TextTexture::CLASS) as u64);
        let holder = Object::new(super::super::WINDOW_GUI + 8)
            .u64(0, m.at(readiness::HOLDER) as u64)
            .u8(GuiElement::VISIBLE, 0)
            .points_to(super::super::WINDOW_GUI, node);
        let owner = Object::new(ELAPSED + 4).u64(0, m.at(readiness::OWNER) as u64).u64(TOOLTIPS_WINDOW, holder.at() as u64).u32(ELAPSED, 0f32.to_bits());
        let hit = 0x44usize;
        let text = b"\xa3adm\xa3";
        STAGE.set(Stage::Supplied { hit, cached_owner: None, from_snapshot: true });
        assert!(!commit_selected_text(m, owner.at(), text));
        assert!(STAGE.get() == Stage::Pending { hit });
        dismiss_keeping_pending(m, owner.at()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(12));
        holder.set(GuiElement::VISIBLE, &[1]);
        restore_pending_fade(m, owner.at(), hit);
        let restored = f32::from_bits(m.u32(owner.at() + ELAPSED).unwrap());
        assert!(restored >= 0.010, "expected restored fade >= 10ms, got {restored}");
        reset();
    }

    #[test]
    fn off_main_rejection_and_owner_invalidation_sync_to_main_published_tooltip() {
        struct SimThreadScope;
        impl Drop for SimThreadScope {
            fn drop(&mut self) {
                eu4_harmony_core_base::set_sim_thread(0);
            }
        }

        let _lock = crate::drawing::panels::test_publication_lock();
        let _scope = Scope;
        reset();

        STAGE.set(Stage::Supplied { hit: 7, cached_owner: None, from_snapshot: true });
        assert!(tooltip_supplied());
        std::thread::spawn(|| {
            let _sim = SimThreadScope;
            eu4_harmony_core_base::set_sim_thread(eu4_harmony_core_base::thread_id());
            reject_nested_tooltip();
        })
        .join()
        .unwrap();
        assert!(!tooltip_supplied());
        assert!(STAGE.get() == Stage::Rejected);

        let m = Memory { base: 0 };
        let idler = Object::new(IDLER_TOOLTIPS + 8).u64(IDLER_TOOLTIPS, 7);
        assert_eq!(full_delta(&m, idler.at(), 0.5), 0.5);
        TIMING.with_borrow_mut(|timing| timing.display(Instant::now()));
        STAGE.set(Stage::Supplied { hit: 7, cached_owner: None, from_snapshot: true });
        std::thread::spawn(|| {
            let _sim = SimThreadScope;
            eu4_harmony_core_base::set_sim_thread(eu4_harmony_core_base::thread_id());
            owner_invalidated(7);
        })
        .join()
        .unwrap();
        assert!(!tooltip_supplied());
        assert!(STAGE.get() == Stage::Cancelled);
        assert_eq!(full_delta(&m, idler.at(), 0.5), 0.5);
        reset();
    }
}
