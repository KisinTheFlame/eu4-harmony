//! Tooltip preparation and GUI cursor-following under the simulation-thread
//! model. The in-game frame normally updates tooltips after its drawing
//! (`0x6eb6e0` → `0x1414ef0`). For staged frames, the OS main thread runs
//! [`update`] during exclusive world access and skips the post-draw
//! `0x6eb6e0` call. GUI frames can select published content
//! ([`display_tooltip`]) and follow the live cursor ([`follow_cursor`]). For inline frames,
//! `0x815946` runs `0x6eb6e0` natively after `0xe1ac80` clears temporary map
//! highlights so hovered highlights stay visible.
mod coordinator;
mod demands;
mod published;
mod readiness;
mod retained;
mod routing;
use super::{drawing_on, on_main, IDLER_MAP, OTHER_CAMERA};
use crate::input::{GameCursor, GuiPos};
#[cfg(test)]
pub(super) use coordinator::displayed_revision;
#[cfg(feature = "dev")]
pub fn tooltip_demands_settled() -> bool {
    coordinator::hover_is_settled() && demands::is_settled() && published::is_settled()
}
pub use coordinator::{hover_settled, note_gui_displayed_revision, receive_resolved_hover};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{GuiElement, GuiScene};

use eu4_harmony_core_native::points::Point;
#[cfg(test)]
pub(super) use published::assert_projected_hover;
pub(super) use published::dismiss_map;
pub use published::{dismiss_tooltip_now, reject_nested_tooltip, tooltip_supplied, TooltipRequest};
pub use retained::{finish_tooltip, retain_tooltip, tooltip_button_destroyed, Retained};
pub(in crate::drawing) use routing::host_window_hover;
pub use routing::{
    append_shortcut_before_commit, mounts_button_shortcut_method, read_element_shortcut_key, read_element_shortcut_line, resolve_hover_route, snapshot_hover,
    SnapshotHover,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::panels::{self, DisplayedObjectId, HostWindowId};
use super::publication::{ProvinceId, PublicationSeq, WorldIncarnation};
use eu4_harmony_core_native::{objects::GuiButton, points::GameFunction};
#[cfg(test)]
use eu4_harmony_core_world::Tag;
use std::{cell::RefCell, collections::BTreeMap};

const MARKS: usize = 0xb8;
const PROVINCE_FLAGS: usize = 0xc0;
const FLAG_COUNT: usize = MARKS + 0x14;
const COUNTRY_BITS: usize = 0xe8;
const WORDS: usize = 0xf0;
const WORD_COUNT: usize = MARKS + 0x44;
const LIMIT: usize = 0x300;
pub(in crate::drawing) const ALTERNATE: usize = 0x30d;
const KEEP_TEMPORARY: usize = MARKS + 0x256;
const FLASH_PROVINCE: usize = 0x28;
const GROW: GameFunction<2> = GameFunction::at(0xa2ec80);

pub(in crate::drawing) use eu4_harmony_core_panels::ShieldHighlight;

// Core and claim rows share one province window. Their published text and
// these bindings expire together, including when a row address is reused.
struct ShieldRows {
    sequence: PublicationSeq,
    host: HostWindowId,
    entries: BTreeMap<DisplayedObjectId, ShieldHighlight>,
}

thread_local! {
    static ROWS: RefCell<Option<ShieldRows>> = const { RefCell::new(None) };
    static APPLIED: RefCell<Option<Applied>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct PendingMainInvalidation {
    reset_all: bool,
    elements: Vec<DisplayedObjectId>,
    windows: Vec<HostWindowId>,
}

const MAX_PENDING_MAIN_INVALIDATIONS: usize = 64;
static HAS_PENDING_MAIN_INVALIDATION: AtomicBool = AtomicBool::new(false);
static PENDING_MAIN_INVALIDATION: Mutex<PendingMainInvalidation> =
    Mutex::new(PendingMainInvalidation { reset_all: false, elements: Vec::new(), windows: Vec::new() });

fn queue_main_invalidation(update: impl FnOnce(&mut PendingMainInvalidation)) {
    let mut pending = PENDING_MAIN_INVALIDATION.lock().unwrap_or_else(|e| e.into_inner());
    update(&mut pending);
    HAS_PENDING_MAIN_INVALIDATION.store(true, Ordering::Release);
}

fn drain_pending_main_invalidation() {
    if !HAS_PENDING_MAIN_INVALIDATION.swap(false, Ordering::AcqRel) {
        return;
    }
    let pending = std::mem::take(&mut *PENDING_MAIN_INVALIDATION.lock().unwrap_or_else(|e| e.into_inner()));
    if pending.reset_all {
        clear_highlight();
        ROWS.take();
        return;
    }
    for host in pending.windows {
        if ROWS.with_borrow(|rows| rows.as_ref().is_some_and(|r| r.host == host)) {
            ROWS.take();
            clear_highlight();
        }
    }
    for hit in pending.elements {
        if hit.is_null() || APPLIED.with_borrow(|a| a.as_ref().is_some_and(|a| a.hit == hit)) {
            clear_highlight();
        }
        ROWS.with_borrow_mut(|rows| {
            if let Some(rows) = rows {
                rows.entries.remove(&hit);
            }
        });
    }
}

pub(in crate::drawing) fn bind_shields(sequence: PublicationSeq, host: HostWindowId, entries: BTreeMap<DisplayedObjectId, ShieldHighlight>) {
    drain_pending_main_invalidation();
    clear_highlight();
    ROWS.replace(Some(ShieldRows { sequence, host, entries }));
}

// Keep only the bits this hover added. The post-draw clear at `clear_temporary_marks`
// (`0xe1ac80`) wipes `idler + 0xb8` after each GUI draw, so `sync_before_draw`
// re-asserts the active hover's marks while its target remains hovered.
struct Applied {
    memory: Memory,
    idler: usize,
    incarnation: Option<WorldIncarnation>,
    hit: DisplayedObjectId,
    country: Option<usize>,
    cores: Vec<ProvinceId>,
}

fn country_bit(m: &Memory, idler: usize, index: usize, set: bool) -> eu4_harmony_core_base::Result<bool> {
    // The classifier at 0x12ddbb2 uses an exclusive limit. Include the
    // indexed bit even when it starts a new word.
    if set && index >= m.u32(idler + LIMIT)? as usize {
        GROW.call(m, [idler + COUNTRY_BITS, index + 1])?;
    }
    let word = index >> 5;
    if word >= m.u32(idler + WORD_COUNT)? as usize {
        return Ok(false);
    }
    let words = m.ptr(idler + WORDS)?;
    if words == 0 {
        return Ok(false);
    }
    let at = words + word * 4;
    let old = m.u32(at)?;
    let mask = 1u32 << (index & 31);
    let new = if set { old | mask } else { old & !mask };
    if new != old {
        m.write(at, &new.to_le_bytes())?;
    }
    Ok(new != old)
}

fn flag_bit(m: &Memory, idler: usize, id: ProvinceId, bit: u8, set: bool) -> eu4_harmony_core_base::Result<bool> {
    let flags = m.ptr(idler + PROVINCE_FLAGS)?;
    if flags == 0 || id.get() >= m.u32(idler + FLAG_COUNT)? {
        return Ok(false);
    }
    let at = flags + id.get() as usize;
    let old = m.u8(at)?;
    let new = if set { old | bit } else { old & !bit };
    if new != old {
        m.write(at, &[new])?;
    }
    Ok(new != old)
}

fn core_bit(m: &Memory, idler: usize, id: ProvinceId, set: bool) -> eu4_harmony_core_base::Result<bool> {
    flag_bit(m, idler, id, 4, set)
}

fn clear_province_flag_bits(m: &Memory, idler: usize, mask: u8) -> eu4_harmony_core_base::Result<bool> {
    let flag_count = m.u32(idler + FLAG_COUNT)? as usize;
    if flag_count > usize::from(u16::MAX) + 1 {
        return Err("invalid province highlight flag count".into());
    }
    let flags = m.ptr(idler + PROVINCE_FLAGS)?;
    if flags == 0 || flag_count == 0 {
        return Ok(false);
    }
    let mut changed = false;
    let mut batch = [0u8; 256];
    for start in (0..flag_count).step_by(batch.len()) {
        let len = batch.len().min(flag_count - start);
        m.read_into(flags + start, &mut batch[..len])?;
        let mut dirty = false;
        for byte in &mut batch[..len] {
            if *byte & mask != 0 {
                *byte &= !mask;
                dirty = true;
            }
        }
        if dirty {
            m.write(flags + start, &batch[..len])?;
            changed = true;
        }
    }
    Ok(changed)
}

impl Applied {
    fn current_incarnation() -> Option<WorldIncarnation> {
        super::WORLD_EXECUTOR.active_context().map(|ctx| ctx.incarnation)
    }

    fn apply(m: &Memory, idler: usize, hit: DisplayedObjectId, shield: ShieldHighlight, owned: u32, cores: &[ProvinceId]) -> Self {
        let mut applied = Self { memory: *m, idler, incarnation: Self::current_incarnation(), hit, country: None, cores: Vec::new() };
        if owned != 0 || shield.tag.kind() == 7 {
            applied.country = usize::try_from(shield.tag.index()).ok().filter(|&i| country_bit(m, idler, i, true) == Ok(true));
        }
        if shield.show_cores && m.u8(idler + KEEP_TEMPORARY) == Ok(0) {
            applied.cores.extend(cores.iter().copied().filter(|&id| core_bit(m, idler, id, true) == Ok(true)));
        }
        applied
    }

    fn apply_provinces(m: &Memory, idler: usize, hit: DisplayedObjectId, provinces: &[ProvinceId]) -> Option<Self> {
        if provinces.is_empty() || m.u8(idler + KEEP_TEMPORARY) != Ok(0) {
            return None;
        }
        let mut applied = Self { memory: *m, idler, incarnation: Self::current_incarnation(), hit, country: None, cores: Vec::new() };
        applied.cores.extend(provinces.iter().copied().filter(|&id| core_bit(m, idler, id, true) == Ok(true)));
        Some(applied)
    }

    fn write(&self) {
        if self.incarnation != Self::current_incarnation() {
            return;
        }
        let m = &self.memory;
        if let Some(index) = self.country {
            let _ = country_bit(m, self.idler, index, true);
        }
        if m.u8(self.idler + KEEP_TEMPORARY) == Ok(0) {
            for &id in &self.cores {
                let _ = core_bit(m, self.idler, id, true);
            }
        }
    }

    fn clear(self) {
        if self.incarnation != Self::current_incarnation() {
            return;
        }
        let m = &self.memory;
        if let Some(index) = self.country {
            let _ = country_bit(m, self.idler, index, false);
        }
        if m.u8(self.idler + KEEP_TEMPORARY) == Ok(0) {
            for id in self.cores {
                let _ = core_bit(m, self.idler, id, false);
            }
        }
    }
}

fn drop_hover_cores_before_overwrite() {
    if let Some(mut applied) = APPLIED.take() {
        applied.cores.clear();
        if applied.country.is_some() && applied.idler == panels::gui_idler_addr() {
            applied.clear();
        }
    }
}

/// Locks temporary province highlights (`[idler + 0xc0]` bit `0x04` and
/// `[idler + 0x30e] = 1`) and centers the camera on the first target province,
/// matching `0xfc2530` (missions), `0x1063860` (decisions), and `0xf28560` (agendas).
pub(in crate::drawing) fn lock_province_highlights(m: &Memory, idler: usize, provinces: &[ProvinceId]) -> eu4_harmony_core_base::Result<()> {
    let Some(&first) = provinces.first() else { return Ok(()) };
    if idler == 0 || !panels::on_gui_thread() {
        return Ok(());
    }
    drop_hover_cores_before_overwrite();
    m.write(idler + KEEP_TEMPORARY, &[0])?;
    clear_province_flag_bits(m, idler, 2 | 4)?;
    for &id in provinces {
        let _ = core_bit(m, idler, id, true);
    }
    m.write(idler + KEEP_TEMPORARY, &[1])?;
    if m.base != 0 {
        super::meshes::picking::center(m, idler, first)?;
    }
    super::staged::bump_gui_reuse_epoch();
    Ok(())
}

/// Clears locked province highlights (`[idler + 0x30e] = 0` and bits `0x02 | 0x04`),
/// optionally respecting tutorial highlight mode (`[idler + 0x30d] == 0`) as in `0x9f3050`.
pub(in crate::drawing) fn clear_province_highlights(m: &Memory, idler: usize, respect_tutorial: bool) -> eu4_harmony_core_base::Result<()> {
    if idler == 0 || !panels::on_gui_thread() {
        return Ok(());
    }
    if respect_tutorial && m.u8(idler + ALTERNATE)? == 0 {
        return Ok(());
    }
    drop_hover_cores_before_overwrite();
    let had_keep = m.u8(idler + KEEP_TEMPORARY)? != 0;
    if had_keep {
        m.write(idler + KEEP_TEMPORARY, &[0])?;
    }
    let cleared = clear_province_flag_bits(m, idler, 2 | 4)?;
    if had_keep || cleared {
        super::staged::bump_gui_reuse_epoch();
    }
    Ok(())
}

/// World-free GUI equivalent of `0x6ebc90` (`CGotoBox` / event province jump):
/// centers the camera on `id`, flashes `id` on `graphical_map + 0x28`, and marks
/// `id` with bit `0x02` when tutorial highlight mode (`[idler + 0x30d] == 0`) is inactive.
pub(in crate::drawing) fn goto_province(m: &Memory, idler: usize, id: ProvinceId) -> eu4_harmony_core_base::Result<()> {
    if idler == 0 || !panels::on_gui_thread() {
        return Ok(());
    }
    if m.base != 0 {
        super::meshes::picking::center(m, idler, id)?;
    }
    let app = m.ptr(idler + eu4_harmony_core_native::objects::InGameIdler::APPLICATION)?;
    if app != 0 {
        let graphical_map = m.ptr(app + eu4_harmony_core_native::objects::Application::MAP)?;
        if graphical_map != 0 {
            m.write(graphical_map + FLASH_PROVINCE, &(id.get() as i32).to_le_bytes())?;
        }
    }
    if m.u8(idler + ALTERNATE)? != 0 {
        drop_hover_cores_before_overwrite();
        m.write(idler + KEEP_TEMPORARY, &[0])?;
        clear_province_flag_bits(m, idler, 2 | 4)?;
        m.write(idler + ALTERNATE, &[1])?;
        let _ = flag_bit(m, idler, id, 2, true);
    }
    super::staged::bump_gui_reuse_epoch();
    Ok(())
}

pub(super) fn sync_before_draw(m: &Memory, idler: usize) {
    if idler == 0 || !panels::on_gui_thread() {
        return;
    }
    drain_pending_main_invalidation();
    let keep = APPLIED.with_borrow(|applied| {
        let Some(applied) = applied.as_ref() else { return true };
        if applied.idler != idler || applied.hit.is_null() || applied.incarnation != Applied::current_incarnation() {
            return false;
        }
        let Ok(owner) = m.ptr(idler + IDLER_TOOLTIPS) else { return false };
        if owner == 0 {
            return false;
        }
        let active = m.ptr(owner + published::TARGET).ok() == Some(applied.hit.addr()) || published::has_pending_hit(owner, applied.hit.addr());
        if active {
            applied.write();
        }
        active
    });
    if !keep {
        clear_highlight();
    }
}

fn clear_highlight() -> bool {
    if let Some(applied) = APPLIED.take() {
        if applied.idler == panels::gui_idler_addr() {
            applied.clear();
        }
        return true;
    }
    false
}

fn highlight(m: &Memory, hit: DisplayedObjectId) {
    let idler = panels::gui_idler_addr();
    if idler == 0 || hit.is_null() || !panels::on_gui_thread() {
        return;
    }
    drain_pending_main_invalidation();
    if let Some(provinces) = panels::tooltips::lookup_provinces(hit) {
        if let Some(applied) = Applied::apply_provinces(m, idler, hit, &provinces) {
            APPLIED.replace(Some(applied));
        }
        return;
    }
    panels::with_active_lease(|lease| {
        let row = ROWS.with_borrow(|rows| rows.as_ref().filter(|r| r.sequence == lease.sequence())?.entries.get(&hit).copied());
        let shield = match row {
            Some(row) => row,
            None => {
                if mounts_button_shortcut_method(m, hit) != Ok(true)
                    || eu4_harmony_core_native::game_string::read(m, hit.addr() + GuiElement::TOOLTIP_TAG).ok()?.as_slice() != b"DefaultShieldTooltip"
                {
                    return None;
                }
                let index = i16::try_from(m.i32(hit.addr() + GuiButton::INDEX).ok()?).ok()?;
                if index <= 0 {
                    return None;
                }
                ShieldHighlight { tag: lease.countries().by_index(index)?.tag, show_cores: false }
            }
        };
        let summary = lease.countries().find_by_tag(shield.tag)?;
        let applied = Applied::apply(m, idler, hit, shield, summary.owned_provinces, lease.countries().unowned_cores(shield.tag));
        APPLIED.replace(Some(applied));
        Some(())
    });
}

/// The exact hit can be the map even after the hit list selected a
/// shield. A map hit bypasses the button provider entirely.
pub fn display_tooltip(
    m: &Memory,
    idler: usize,
    can_hit: bool,
    request: Option<TooltipRequest>,
    retained: Option<&Retained>,
    was_local: impl FnOnce(usize) -> bool,
    progress: &mut super::interaction::Progress,
) -> eu4_harmony_core_base::Result<bool> {
    if panels::on_gui_thread() {
        drain_pending_main_invalidation();
    }
    if !can_hit || request.is_none() {
        clear_highlight();
    }
    let result = published::display_tooltip(m, idler, can_hit, request, retained, was_local, progress);
    if let Some(hit) = APPLIED.with_borrow(|a| a.as_ref().map(|a| a.hit)) {
        let exact = m.ptr(idler + IDLER_TOOLTIPS).ok().filter(|&p| p != 0).and_then(|p| m.ptr(p + published::TARGET).ok());
        if result.is_err() || exact != Some(hit.addr()) {
            clear_highlight();
        }
    }
    result
}

pub fn leave_hover() -> bool {
    let cleared = if panels::on_gui_thread() {
        demands::clear();
        drain_pending_main_invalidation();
        clear_highlight()
    } else {
        queue_main_invalidation(|pending| {
            if !pending.reset_all {
                if pending.elements.len() < MAX_PENDING_MAIN_INVALIDATIONS {
                    pending.elements.push(DisplayedObjectId::NONE);
                } else {
                    pending.reset_all = true;
                }
            }
        });
        false
    };
    coordinator::leave_hover() || cleared
}

pub fn invalidate_hover_element(hit: DisplayedObjectId) {
    if panels::on_gui_thread() {
        drain_pending_main_invalidation();
        if hit.is_null() || APPLIED.with_borrow(|a| a.as_ref().is_some_and(|a| a.hit == hit)) {
            clear_highlight();
        }
        ROWS.with_borrow_mut(|rows| {
            if let Some(rows) = rows {
                rows.entries.remove(&hit);
            }
        });
    } else {
        queue_main_invalidation(|pending| {
            if !pending.reset_all {
                if pending.elements.len() < MAX_PENDING_MAIN_INVALIDATIONS {
                    pending.elements.push(hit);
                } else {
                    pending.reset_all = true;
                }
            }
        });
    }
    coordinator::invalidate_hover_element(hit);
}

pub fn invalidate_hover_window(host: HostWindowId) {
    if panels::on_gui_thread() {
        drain_pending_main_invalidation();
        if ROWS.with_borrow(|rows| rows.as_ref().is_some_and(|r| r.host == host)) {
            ROWS.take();
            clear_highlight();
        }
    } else {
        queue_main_invalidation(|pending| {
            if !pending.reset_all {
                if pending.windows.len() < MAX_PENDING_MAIN_INVALIDATIONS {
                    pending.windows.push(host);
                } else {
                    pending.reset_all = true;
                }
            }
        });
    }
    coordinator::invalidate_hover_window(host);
}

const INVALIDATE: usize = 0x1414e50;
const DELETE_OWNER: usize = 0x1414b60;
const DELETE_HOLDER: usize = 0x15a1240;
const SET_TEMPORARY_HIGHLIGHT: usize = 0xe1acc0;

replace_hook! {
    TEMPORARY_HIGHLIGHT_HOOK(ctx) => {
        if !super::panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        // Simulation-thread hover evaluations must never mutate or reallocate
        // the GUI-owned `idler + 0xb8` temporary mark buffers across threads.
        if !on_main() {
            return Replace::Return;
        }
        let m = eu4_harmony_core_native::hooked_memory();
        let idler = panels::gui_idler_addr();
        let tag = eu4_harmony_core_world::Tag(ctx.rcx as u64);
        let show_cores = (ctx.rdx as u8) != 0;
        if idler != 0 {
            panels::with_active_lease(|lease| {
                if let Some(summary) = lease.countries().find_by_tag(tag) {
                    let _ = Applied::apply(
                        &m,
                        idler,
                        DisplayedObjectId::NONE,
                        ShieldHighlight { tag, show_cores },
                        summary.owned_provinces,
                        lease.countries().unowned_cores(tag),
                    );
                }
            });
        }
        Replace::Return
    }
}
fn observe_owner(call: &mut eu4_harmony_core_native::hooks::Call) {
    owner_invalidated(call.arg(0));
}
fn observe_holder(_: &mut eu4_harmony_core_native::hooks::Call) {
    owner_invalidated(0);
}

pub use eu4_harmony_core_panels::TooltipContent;

pub(super) fn points() -> Vec<Point> {
    let mut all = vec![
        Point::replace_hook(
            SET_TEMPORARY_HIGHLIGHT,
            "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 57",
            "temporary country and core highlights",
            &TEMPORARY_HIGHLIGHT_HOOK,
        ),
        Point::keep(GROW, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "grow the country highlight bitset"),
        Point::keep(0xe1ad18, "39 96 00 03 00 00 73 0c 48 8d 8e e8 00 00 00 e8 54 3f c1 ff 48 8b 86 f0 00 00 00", "country highlight storage")
            .uses(const { &[LIMIT, COUNTRY_BITS, GROW.rva(), WORDS] }),
        Point::keep(0xe1adac, "48 8b 8e c0 00 00 00 42 80 0c 09 04", "temporary core highlight").uses(&[PROVINCE_FLAGS, 4]),
        Point::keep(0xe1ac9a, "49 63 43 44 33 d2 49 8b 4b 38", "country highlight word count").uses(&[WORD_COUNT - MARKS, WORDS - MARKS]),
        Point::keep(0xe1b037, "4c 63 41 14", "province mark count").uses(&[FLAG_COUNT - MARKS]),
        Point::keep(0x9f3073, "41 80 bb 0d 03 00 00 00", "preserve tutorial highlights on province selection").uses(&[ALTERNATE]),
        Point::keep(0x9f3082, "41 c6 83 0e 03 00 00 00", "clear locked temporary highlights on province selection").uses(&[KEEP_TEMPORARY]),
        Point::keep(0xfc54e9, "41 c6 83 0e 03 00 00 00", "clear locked temporary highlights when hiding missions").uses(&[KEEP_TEMPORARY]),
        Point::keep(0x6ebcb9, "4c 8b 80 60 03 00 00 41 89 78 28", "flash jumped province on graphical map")
            .uses(&[eu4_harmony_core_native::objects::Application::MAP, FLASH_PROVINCE]),
        Point::observe(INVALIDATE, "48 89 5c 24 08 57 48 83 ec 20 48 8b 79 08", "native tooltip holder invalidation", 1, Some(observe_owner), None),
        Point::observe(DELETE_OWNER, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "native tooltip owner deletion", 2, Some(observe_owner), None),
        Point::observe(DELETE_HOLDER, "48 89 5c 24 08 57 48 83 ec 20 8b da 48 8b f9", "native tooltip holder deletion", 2, Some(observe_holder), None),
        // mov rax, [r13 + 0x11c0]; cmp byte ptr [rax + 0x530], 0; je;
        // movss xmm1, [r13 + 0x310]: the tooltips' update's condition and time,
        // after the drawing.
        Point::keep(
            0x81592d,
            "49 8b 85 c0 11 00 00 80 b8 30 05 00 00 00 74 11 f3 41 0f 10 8d 10 03 00 00",
            "the tooltips updated after the drawing, the condition",
        )
        .uses(&[IDLER_MAP, MAP_TOOLTIPS_ON, IDLER_TOOLTIPS_TIME]),
        // mov rcx, r13; call 0x6eb6e0 (UPDATE): skipped only when this frame
        // was staged and already ran `tooltip::update`; inline frames
        // still run `0x6eb6e0` here (after `0xe1ac80`) so tooltip-driven
        // temporary map highlights stay visible.
        Point::mid_hook(UPDATE_AFTER_DRAWING, "49 8b cd e8 92 5d ed ff", "the tooltips updated after the drawing", &UPDATE_AFTER_DRAWING_HOOK),
        Point::keep(UPDATE_AFTER_DONE, "41 c6 45 70 01", "after the tooltips updated after the drawing"),
        // mov rcx, [rcx + 0x3b0]; test rcx, rcx: the idler's tooltips.
        Point::keep(UPDATE, "48 8b 89 b0 03 00 00 48 85 c9 0f 85 00 98 d2 00 c3", "the tooltips' update").uses(&[IDLER_TOOLTIPS]),
        Point::mid_hook(PLACED, "4c 8b 5e 08 48 8b 85 a0 00 00 00", "the tooltip's place worked out", &PLACED_HOOK),
        // mov [rbp + 0xa0], rax; lea r8, [r11 + 0x16c]; lea r9, [rbp + 0xa0];
        // mov edx, [r11 + 0x168]; lea rcx, [rbp + 0xa8]; call ORIENTED;
        // mov rdx, [rax]; mov [r11 + 0x154], rdx; mov rcx, [r11 + 0xd0];
        // mov rax, [rcx]; mov r8, [rax + 0x168]: the place turned into the
        // window's by its orientation, kept, and set.
        Point::keep(
            PLACED_GOES_ON,
            "48 89 85 a0 00 00 00 4d 8d 83 6c 01 00 00 4c 8d 8d a0 00 00 00 41 8b 93 68 01 00 00 48 8d 8d a8 00 00 00 e8 db 82 11 00 48 8b 10 49 89 93 54 01 00 00 49 8b 8b d0 00 00 00 48 8b 01 4c 8b 80 68 01 00 00",
            "the tooltip's place set",
        )
        .uses(&[WINDOW_ANCHOR, WINDOW_ORIENTATION, WINDOW_PLACE, WINDOW_GUI, GUI_SET_PLACE]),
        Point::keep(ORIENTED, "33 c0 48 89 01 83 fa 08", "a place turned by an orientation"),
        // mov rcx, [rsi + 0x20]; mov rax, [rcx]; call [rax + 0x78]; ...;
        // mulss xmm1, [rax + 0x4dc]; ...; mulss xmm0, [rax + 0x4d8]: the cursor
        // in GUI units.
        Point::keep(
            0x1415781,
            "48 8b 4e 20 48 8b 01 ff 50 78 66 41 0f 6e 4c 24 04 0f 5b c9 f3 0f 59 88 dc 04 00 00 66 41 0f 6e 04 24 0f 5b c0 f3 0f 59 80 d8 04 00 00",
            "the tooltip's cursor in GUI units",
        )
        .uses(&[TOOLTIPS_MANAGER, MANAGER_GRAPHICS, GuiScene::CURSOR_SCALE_X, GuiScene::CURSOR_SCALE_Y]),
        // mov rcx, [rsi + 0x20]; mov rax, [rcx]; call [rax + 0x78];
        // mov rcx, [rax + 0x490]: the screen's size in GUI units.
        Point::keep(0x1415744, "48 8b 4e 20 48 8b 01 ff 50 78 48 8b 88 90 04 00 00", "the tooltip's screen").uses(&[GuiScene::SIZE]),
        // mov rax, [rsi + 8]; mov rcx, [rax + 0xd0]; mov rax, [rcx];
        // lea rdx, [rbp + 0xa8]; call [rax + 0x180]: the tooltip's size.
        Point::keep(0x14157cb, "48 8b 46 08 48 8b 88 d0 00 00 00 48 8b 01 48 8d 95 a8 00 00 00 ff 90 80 01 00 00", "the tooltip's size")
            .uses(&[TOOLTIPS_WINDOW, GUI_SIZE]),
        // `0x15a16d0` attaches the tooltip's scene node to the second GUI scene
        // root (`graphics + 0x2b0`), which `0x14dd540` always walks fresh even
        // when `GUI_WALK_GATE_HOOK` reuses the first scene's draw list.
        Point::keep(0x15a16f7, "48 8d 93 b0 02 00 00", "the tooltip node attached to the second GUI scene").uses(&[SECOND_SCENE_ROOT]),
        Point::keep(0x156246a, "48 89 bb 10 01 00 00", "a GUI scene node's parent link").uses(&[NODE_PARENT]),
    ];
    all.extend(published::points());
    all.extend(readiness::points());
    all.extend(routing::points());
    all.extend(demands::points());
    all
}

/// The tooltips' update (`0x6eb6e0`: the idler's tooltips at its `+0x3b0`,
/// `0x1414ef0`), given the idler and a time (`+0x310`, written each frame at
/// `0x813e75`): the tooltip of the element under the cursor is built again
/// when its text changed, the text drawn into a texture of its own in a
/// scene of the renderer's (`0x1415bf0` → `0x1550e90` → `0x1596660`). The
/// in-game frame calls it after its drawing, while the graphical map's
/// `+0x530` is set (`0x81592d`–`0x815949`), so a tooltip built again began a
/// scene after the frame was prepared, and held the drawing thread back to
/// the next update; at speed 5 the text under the cursor changes every day.
/// That call after the drawing is taken out: when staging for the drawing
/// thread, `drawing::prepare_scene` first rebuilds `scene+0x298` (`DRAW_LIST`), which
/// tooltip hit-testing (`0x14debe0` / `0x14de440` → `0x14dda50`) reads; when
/// falling back to main-thread drawing, `draw_here` (`0x14dd010`) rebuilds it
/// before `update` runs. Its only caller in the game is `0x815949`.
const UPDATE: usize = 0x6eb6e0;
/// The idler's tooltips, which the update reads first (`0x6eb6e0`).
const IDLER_TOOLTIPS: usize = eu4_harmony_core_native::objects::InGameIdler::TOOLTIPS;
const UPDATE_AFTER_DRAWING: usize = 0x815946;
const UPDATE_AFTER_DONE: usize = 0x81594e;
/// Set by `staged::stage_or_fallback` when a staged frame already ran `tooltip::update`
/// before staging, telling `UPDATE_AFTER_DRAWING_HOOK` to skip the post-draw
/// `0x6eb6e0` call on that frame while letting inline frames run it
/// after `0xe1ac80` in vanilla order.
static SKIP_AFTER_DRAW: AtomicBool = AtomicBool::new(false);

pub(super) fn mark_updated_before_draw(skip: bool) {
    SKIP_AFTER_DRAW.store(skip, Ordering::Release);
}

mid_hook! {
    UPDATE_AFTER_DRAWING_HOOK(ctx) -> Done = UPDATE_AFTER_DONE => {
        if !SKIP_AFTER_DRAW.swap(false, Ordering::AcqRel) {
            let m = eu4_harmony_core_native::hooked_memory();
            let update: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(UPDATE)) };
            ctx.rcx = ctx.r13;
            let native = eu4_harmony_core_native::speed_up::game_path(&super::SPEED_UP);
            let _pass = (!native).then(|| super::panels::GuiPassGuard::enter(&m, Some(ctx.r13)));
            let _flags = update_flags(ctx.r13);
            let dt = if native { ctx.xmm_f32(1) } else { published::full_delta(&m, ctx.r13, ctx.xmm_f32(1)) };
            unsafe { update(ctx.r13, dt) };
        }
        Exit::Done
    }
}
const IDLER_TOOLTIPS_TIME: usize = 0x310;
const MAP_TOOLTIPS_ON: usize = 0x530;
/// In the tooltip's build and placing (`0x1415390`, `rsi` the tooltips,
/// `r12` the cursor in pixels of the frame): `mov r11, [rsi + 8]; mov rax,
/// [rbp + 0xa0]`, with the tooltip's place in GUI units at `[rbp + 0xa0]`
/// (the cursor in GUI units, moved by the tooltip offset, kept on the screen
/// by `0x14164a0`), before it is turned into the window's place.
const PLACED: usize = 0x14159d2;
const PLACED_GOES_ON: usize = 0x14159dd;
/// The tooltips' window holder, and in it the window's orientation, the
/// anchor its place is turned by, the window's place kept, and the GUI object
/// with the slots that set its place and give its size.
const TOOLTIPS_WINDOW: usize = eu4_harmony_core_native::objects::gui::TooltipOwner::HOLDER;
const WINDOW_ORIENTATION: usize = 0x168;
const WINDOW_ANCHOR: usize = 0x16c;
const WINDOW_PLACE: usize = 0x154;
const WINDOW_GUI: usize = 0xd0;
const GUI_SET_PLACE: usize = 0x168;
const GUI_SIZE: usize = 0x180;
/// A place turned by an orientation (`0x152dce0`: out, the orientation, the
/// anchor, the place): the place plus what of the anchor the orientation
/// takes. It writes only its out.
const ORIENTED: usize = 0x152dce0;
/// The tooltips' GUI manager, its slot that gives the graphics object, and in
/// that the factors from pixels to GUI units (two f32) and the screen's size
/// in GUI units (two i32).
const TOOLTIPS_MANAGER: usize = 0x20;
const MANAGER_GRAPHICS: usize = 0x78;
/// Second GUI scene root embedded in `graphics` (`0x14dd540`, walked every frame).
const SECOND_SCENE_ROOT: usize = 0x2b0;
/// Parent scene-node pointer (`CSceneNode + 0x110`, written by `0x1562420`).
const NODE_PARENT: usize = 0x110;

/// Width and height of a tooltip or screen in GUI logical units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GuiSize([i32; 2]);

impl GuiSize {
    #[cfg(test)]
    const fn new(width: i32, height: i32) -> Self {
        Self([width, height])
    }

    const fn wh(self) -> [i32; 2] {
        self.0
    }
}

/// The tooltip as the main thread last placed it: the tooltips, the cursor in
/// the game's `0x14e5e50` coordinate space, and the place in GUI units.
#[derive(Clone, Copy)]
struct Placed {
    tooltips: usize,
    cursor: GameCursor,
    place: GuiPos,
}

/// The last placing, and the place the drawing thread last set from it.
static PLACING: Mutex<Option<(Placed, GuiPos)>> = Mutex::new(None);

/// Inline recovery still owes a native update at 0x815946. Keep the
/// elapsed display time until that call consumes the remaining delta.
pub(super) fn clear() {
    *PLACING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(super) fn revoke_shared() {
    queue_main_invalidation(|pending| {
        pending.reset_all = true;
        pending.elements.clear();
        pending.windows.clear();
    });
    retained::invalidate();
    published::revoke_shared();
    demands::clear();
    coordinator::reset();
    clear();
}

pub(super) fn reset() {
    if !panels::on_gui_thread() {
        revoke_shared();
        return;
    }
    HAS_PENDING_MAIN_INVALIDATION.store(false, Ordering::Release);
    *PENDING_MAIN_INVALIDATION.lock().unwrap_or_else(|e| e.into_inner()) = PendingMainInvalidation::default();
    clear_highlight();
    ROWS.take();
    retained::invalidate();
    published::reset();
    demands::clear();
    coordinator::reset();
    clear();
}

/// Read only by the world owner. Display turns use the sealed value.
pub(super) fn enabled(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<bool> {
    let map = m.ptr(idler + IDLER_MAP)?;
    Ok(map != 0 && m.u8(map + MAP_TOOLTIPS_ON)? != 0)
}

pub(super) fn font(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<Option<usize>> {
    let Some(holder) = readiness::holder(m, m.ptr(idler + IDLER_TOOLTIPS)?)? else { return Ok(None) };
    readiness::font(m, holder)
}

// A normal update precedes capture of the next frame's flags. Use the
// displayed values until then. Without a first snapshot, layout waits.
fn update_flags(idler: usize) -> Option<impl Drop> {
    (super::panels::uses_ordered_inputs() && !super::flags::composition_active()).then(|| super::flags::activate_latest(idler)).flatten()
}

pub(super) fn update(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<Option<Retained>> {
    drain_pending_main_invalidation();
    let _pass = super::panels::GuiPassGuard::enter(m, Some(idler));
    if !enabled(m, idler)? {
        leave_hover();
        return Ok(None);
    }
    let time = f32::from_bits(m.u32(idler + IDLER_TOOLTIPS_TIME)?);
    let _flags = update_flags(idler);
    let update: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(UPDATE)) };
    Ok(retained::capture(|| unsafe { update(idler, published::full_delta(m, idler, time)) }))
}

mid_hook! {
    PLACED_HOOK(ctx) -> Done = PLACED_GOES_ON => {
        placed(ctx.rsi, ctx.r12, ctx.frame_addr(0xa0), ctx.rdi as u8 != 0);
        ctx.r11 = unsafe { *((ctx.rsi + 8) as *const usize) };
        ctx.rax = unsafe { *(ctx.frame_addr(0xa0) as *const usize) };
        Exit::Done
    }
}

/// The game works the tooltip's place out from the cursor at `cursor`, the
/// place at `place_at`.
fn placed(tooltips: usize, cursor: usize, place_at: usize, changed: bool) {
    if !on_main() || !drawing_on() {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let pair = |at: usize| -> eu4_harmony_core_base::Result<[i32; 2]> { Ok([m.u32(at)? as i32, m.u32(at + 4)? as i32]) };
    match (pair(cursor), pair(place_at)) {
        (Ok(cursor), Ok(place)) => {
            let place = GuiPos::from_raw(place);
            let prior = PLACING.lock().unwrap_or_else(|e| e.into_inner()).replace((Placed { tooltips, cursor: GameCursor::from_raw(cursor), place }, place));
            published::placed(changed, prior.is_none_or(|(_, last)| last != place));
            retained::placed(tooltips);
        }
        _ => log!("drawing: the tooltip's place could not be read"),
    }
}

/// Clears the cached tooltip when its owner is invalidated or destroyed
/// (`0` clears unconditionally).
pub(super) fn owner_invalidated(owner: usize) {
    if panels::on_gui_thread() {
        drain_pending_main_invalidation();
        clear_highlight();
    } else {
        queue_main_invalidation(|pending| {
            pending.reset_all = true;
            pending.elements.clear();
            pending.windows.clear();
        });
    }
    retained::invalidate();
    published::owner_invalidated(owner);
    invalidate_hover_element(super::panels::DisplayedObjectId::from_addr(owner));
    let mut placing = PLACING.lock().unwrap_or_else(|e| e.into_inner());
    if owner == 0 || placing.as_ref().is_some_and(|(p, _)| p.tooltips == owner) {
        *placing = None;
    }
}

/// Before a GUI frame draws, moves the tooltip by
/// what the cursor moved since the main thread placed it, kept on the screen as
/// the game keeps it, and set as the game sets it. Returns whether the first
/// GUI scene's cached draw list (`0x14dd010`) must be rebuilt — `false` when
/// the tooltip node lives in the second GUI scene (`graphics + 0x2b0`), which
/// `0x14dd540` always walks fresh on every frame.
pub(super) fn follow_cursor(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<bool> {
    follow_cursor_with(m, idler, crate::input::game_cursor)
}

fn follow_cursor_with(m: &Memory, idler: usize, read_cursor: impl FnOnce(&Memory) -> Option<GameCursor>) -> eu4_harmony_core_base::Result<bool> {
    let mut placing = PLACING.lock().unwrap_or_else(|e| e.into_inner());
    let Some((placed, set)) = placing.as_mut() else {
        return Ok(false);
    };
    // A tooltip placed by another idler's tooltips (the main menu's, before
    // a game was loaded) is not this frame's, and they may be gone.
    if m.ptr(idler + IDLER_TOOLTIPS)? != placed.tooltips {
        *placing = None;
        return Ok(false);
    }
    // Another camera's tooltip is placed otherwise (`0x1415816`).
    if m.u8(m.at(OTHER_CAMERA))? != 0 {
        return Ok(false);
    }
    // Read from the game's own cursor source (`0x14e5e50`), not `ScreenToClient`:
    // in windowed mode `0x14e5e50` omits Windows' padded border (so its returned
    // coordinates differ from `ScreenToClient` by several pixels), and when
    // unfocused it returns `SDL_GetMouseState`. Using the same source as
    // `placed.cursor` ensures a stationary cursor produces zero delta on GUI
    // frames.
    let Some(now) = read_cursor(m) else {
        return Ok(false);
    };
    let manager = m.ptr(placed.tooltips + TOOLTIPS_MANAGER)?;
    if manager == 0 {
        return Ok(false);
    }
    let graphics_of: unsafe extern "C" fn(usize) -> usize = unsafe { std::mem::transmute(m.ptr(m.ptr(manager)? + MANAGER_GRAPHICS)?) };
    let Some(graphics) = GuiScene::from_addr(unsafe { graphics_of(manager) }) else {
        return Ok(false);
    };
    let to_gui = [graphics.cursor_scale_x(m)?, graphics.cursor_scale_y(m)?];
    let screen = GuiSize(graphics.size().read_array(m)?);
    let window = m.ptr(placed.tooltips + TOOLTIPS_WINDOW)?;
    if window == 0 || m.u8(window + GuiElement::DEAD)? != 0 {
        *placing = None;
        return Ok(false);
    }
    if m.u8(window + GuiElement::VISIBLE)? == 0 {
        return Ok(false);
    }
    let gui = m.ptr(window + WINDOW_GUI)?;
    if gui == 0 {
        return Ok(false);
    }
    let mut raw_size = [0i32; 2];
    let size_of: unsafe extern "C" fn(usize, *mut [i32; 2]) -> usize = unsafe { std::mem::transmute(m.ptr(m.ptr(gui)? + GUI_SIZE)?) };
    unsafe { size_of(gui, &mut raw_size) };
    let size = GuiSize(raw_size);
    let place = followed(placed.place, placed.cursor, now, to_gui, screen, size);
    if place == *set {
        return Ok(false);
    }
    *set = place;
    let place_xy = place.xy();
    let mut out = 0u64;
    let oriented: unsafe extern "C" fn(*mut u64, u32, usize, *const [i32; 2]) -> *const u64 = unsafe { std::mem::transmute(m.at(ORIENTED)) };
    let window_place = unsafe { *oriented(&mut out, m.u32(window + WINDOW_ORIENTATION)?, window + WINDOW_ANCHOR, &place_xy) };
    m.write(window + WINDOW_PLACE, &window_place.to_le_bytes())?;
    let pair = [window_place as u32 as i32, (window_place >> 32) as u32 as i32];
    let set_place: unsafe extern "C" fn(usize, *const [i32; 2]) -> usize = unsafe { std::mem::transmute(m.ptr(m.ptr(gui)? + GUI_SET_PLACE)?) };
    unsafe { set_place(gui, &pair) };
    let in_second_scene = m.ptr(gui + NODE_PARENT)? == graphics.addr() + SECOND_SCENE_ROOT;
    Ok(!in_second_scene)
}

/// Where a tooltip placed at `place` for the cursor at `was` goes for the
/// cursor at `now` (both in the game's `0x14e5e50` coordinate space), `to_gui`
/// the factors from game cursor pixels to GUI units: moved by what the cursor
/// moved in GUI units, as the game works them out, and kept on a screen of
/// `screen` whole, as `0x14164a0` keeps it.
fn followed(place: GuiPos, was: GameCursor, now: GameCursor, to_gui: [f32; 2], screen: GuiSize, size: GuiSize) -> GuiPos {
    let now_gui = now.to_gui(to_gui).xy();
    let was_gui = was.to_gui(to_gui).xy();
    let place = place.xy();
    let screen = screen.wh();
    let size = size.wh();
    GuiPos::from_raw(std::array::from_fn(|i| {
        let delta = now_gui[i].saturating_sub(was_gui[i]);
        if delta == 0 || size[i] >= screen[i] {
            return place[i];
        }
        let moved = place[i].saturating_add(delta);
        if moved.saturating_add(size[i]) > screen[i] {
            screen[i].saturating_sub(size[i])
        } else {
            moved.max(0)
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::{followed, GameCursor, GuiPos, GuiSize};

    #[test]
    fn shield_marks_preserve_other_bits_and_clear_on_leave_and_rebind() {
        use super::*;
        use eu4_harmony_core_native::test_image::Object;
        let _lock = panels::test_publication_lock();
        let m = &Memory { base: 0 };
        let words = Object::new(8).u32(4, 8);
        let flags = Object::new(4).u8(1, 3).u8(2, 4);
        let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8)
            .u32(LIMIT, 64)
            .u32(WORD_COUNT, 2)
            .u32(FLAG_COUNT, 4)
            .u64(WORDS, words.at() as u64)
            .u64(PROVINCE_FLAGS, flags.at() as u64);
        let hit = DisplayedObjectId::from_addr(10);
        let cores = [1, 2, 4].map(|p| ProvinceId::new(p).unwrap());
        let shield = ShieldHighlight { tag: Tag(0x0100_0021_0041_5246), show_cores: true };
        let apply = |shield, owned| Applied::apply(m, idler.at(), hit, shield, owned, &cores);
        let marks = apply(shield, 1);
        assert_eq!(m.u32(words.at() + 4), Ok(10));
        assert_eq!(m.u8(flags.at() + 1), Ok(7));
        assert_eq!(marks.cores, [cores[0]]);
        marks.clear();
        assert_eq!(m.u32(words.at() + 4), Ok(8));
        assert_eq!(m.u8(flags.at() + 1), Ok(3));
        assert_eq!(m.u8(flags.at() + 2), Ok(4));
        let landless = apply(shield, 0);
        assert_eq!(landless.country, None);
        assert_eq!(landless.cores, [cores[0]]);
        landless.clear();
        let special = apply(ShieldHighlight { tag: Tag(shield.tag.0 | (7 << 48)), show_cores: false }, 0);
        assert_eq!(special.country, Some(33));
        assert!(special.cores.is_empty());
        special.clear();
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(shield.tag)).unwrap();
        let country = crate::drawing::publication::CountrySummary {
            tag: shield.tag,
            owned_provinces: 1,
            interesting_to_viewer: false,
            known_to_viewer: true,
            great_power: false,
            capital_position: None,
            overlord: None,
            capital: None,
            prestige_milli: 0,
            treasury_milli: 0,
            adm_power: 0,
            dip_power: 0,
            mil_power: 0,
            war_taxes_raised: false,
        };
        bus.publish_initial(crate::drawing::publication::Revision::new(1), |builder| {
            builder.fill_countries([country], [shield.tag])?;
            Ok(())
        })
        .unwrap();
        let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
        let tag = b"DefaultShieldTooltip";
        use eu4_harmony_core_native::{game_string, objects::gui::classes};
        let button = Object::new(0x300)
            .u64(0, classes::BUTTON as u64)
            .u64(GuiElement::TOOLTIP_TAG, tag.as_ptr() as u64)
            .u64(GuiElement::TOOLTIP_TAG + game_string::SIZE, tag.len() as u64)
            .u64(GuiElement::TOOLTIP_TAG + game_string::CAPACITY, tag.len() as u64)
            .i32(GuiButton::INDEX, 33);
        highlight(m, DisplayedObjectId::from_addr(button.at()));
        assert_eq!(m.u32(words.at() + 4), Ok(10));
        bind_shields(PublicationSeq::new(2), HostWindowId::from_addr(4), BTreeMap::new());
        assert_eq!(m.u32(words.at() + 4), Ok(8));
        APPLIED.replace(Some(apply(shield, 1)));
        assert!(leave_hover());
        assert_eq!(m.u8(flags.at() + 1), Ok(3));
        ROWS.take();
    }

    #[test]
    fn condition_highlights_lock_on_click_and_clear_on_selection_close_or_goto() {
        use super::*;
        use eu4_harmony_core_native::{
            objects::{Application, InGameIdler},
            test_image::Object,
        };
        let _lock = panels::test_publication_lock();
        let m = &Memory { base: 0 };
        let flags = Object::new(6).u8(1, 1);
        let graphical_map = Object::new(FLASH_PROVINCE + 8);
        let app = Object::new(Application::MAP + 8).u64(Application::MAP, graphical_map.at() as u64);
        let idler = Object::new(InGameIdler::SELECTION + 8)
            .u64(InGameIdler::APPLICATION, app.at() as u64)
            .u32(FLAG_COUNT, 6)
            .u64(PROVINCE_FLAGS, flags.at() as u64)
            .u8(ALTERNATE, 1);
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(crate::drawing::publication::Revision::new(1), |_| Ok(())).unwrap();
        let seq = bus.acquire().unwrap().sequence();
        let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
        let host = HostWindowId::from_addr(21);
        let hit = DisplayedObjectId::from_addr(22);
        let p2 = ProvinceId::new(2).unwrap();
        let p4 = ProvinceId::new(4).unwrap();
        let targets: std::sync::Arc<[ProvinceId]> = std::sync::Arc::from([p2, p4]);
        assert!(panels::tooltips::publish_host_with_highlights(host, seq, BTreeMap::new(), BTreeMap::from([(hit, std::sync::Arc::clone(&targets))])));

        // Hover sets bit 0x04 while KEEP_TEMPORARY == 0 and clears it on leave.
        highlight(m, hit);
        assert_eq!(m.u8(flags.at() + 2), Ok(4));
        assert_eq!(m.u8(flags.at() + 4), Ok(4));
        assert!(leave_hover());
        assert_eq!(m.u8(flags.at() + 2), Ok(0));
        assert_eq!(m.u8(flags.at() + 4), Ok(0));

        // Clicking while hovered locks KEEP_TEMPORARY = 1; leaving hover afterwards must preserve bit 0x04.
        highlight(m, hit);
        lock_province_highlights(m, idler.at(), &targets).unwrap();
        assert_eq!(m.u8(idler.at() + KEEP_TEMPORARY), Ok(1));
        assert_eq!(m.u8(flags.at() + 1), Ok(1));
        assert_eq!(m.u8(flags.at() + 2), Ok(4));
        assert_eq!(m.u8(flags.at() + 4), Ok(4));
        let _ = leave_hover();
        assert_eq!(m.u8(flags.at() + 2), Ok(4));
        assert_eq!(m.u8(flags.at() + 4), Ok(4));

        // Tutorial highlight mode (ALTERNATE == 0) is preserved on province selection, cleared on country close.
        m.write(idler.at() + ALTERNATE, &[0]).unwrap();
        clear_province_highlights(m, idler.at(), true).unwrap();
        assert_eq!(m.u8(idler.at() + KEEP_TEMPORARY), Ok(1));
        assert_eq!(m.u8(flags.at() + 2), Ok(4));
        clear_province_highlights(m, idler.at(), false).unwrap();
        assert_eq!(m.u8(idler.at() + KEEP_TEMPORARY), Ok(0));
        assert_eq!(m.u8(flags.at() + 2), Ok(0));
        assert_eq!(m.u8(flags.at() + 4), Ok(0));

        // Normal selection (ALTERNATE == 1) clears locked highlights, and goto_province flashes and sets bit 0x02.
        m.write(idler.at() + ALTERNATE, &[1]).unwrap();
        lock_province_highlights(m, idler.at(), &targets).unwrap();
        clear_province_highlights(m, idler.at(), true).unwrap();
        assert_eq!(m.u8(idler.at() + KEEP_TEMPORARY), Ok(0));
        assert_eq!(m.u8(flags.at() + 2), Ok(0));
        lock_province_highlights(m, idler.at(), &targets).unwrap();
        let p3 = ProvinceId::new(3).unwrap();
        goto_province(m, idler.at(), p3).unwrap();
        assert_eq!(m.i32(graphical_map.at() + FLASH_PROVINCE), Ok(3));
        assert_eq!(m.u8(idler.at() + KEEP_TEMPORARY), Ok(0));
        assert_eq!(m.u8(flags.at() + 2), Ok(0));
        assert_eq!(m.u8(flags.at() + 3), Ok(2));
        panels::tooltips::reset();
    }

    #[test]
    fn a_tooltip_moves_with_the_cursor_and_stays_on_the_screen() {
        let screen = GuiSize::new(1920, 1080);
        let size = GuiSize::new(300, 100);
        let c = GameCursor::from_raw;
        let p = GuiPos::new;
        assert_eq!(followed(p(500, 400), c([1000, 800]), c([1000, 800]), [0.5, 0.5], screen, size), p(500, 400));
        assert_eq!(followed(p(500, 400), c([1000, 800]), c([1100, 760]), [0.5, 0.5], screen, size), p(550, 380));
        assert_eq!(followed(p(1600, 400), c([1000, 800]), c([1200, 800]), [1.0, 1.0], screen, size), p(1620, 400));
        assert_eq!(followed(p(10, 10), c([100, 100]), c([0, 0]), [1.0, 1.0], screen, size), p(0, 0));
    }

    #[test]
    fn stationary_cursor_preserves_place_across_ui_scales_and_oversized_bounds() {
        let c = GameCursor::from_raw;
        let p = GuiPos::new;
        let s = GuiSize::new;
        for scale in [0.5_f32, 0.75, 1.0, 1.25, 1.5, 2.0] {
            let cursor = c([804, 455]);
            assert_eq!(followed(p(500, 400), cursor, cursor, [scale, scale], s(1600, 900), s(300, 100)), p(500, 400));
        }

        // When a tooltip is at least as tall as the screen (e.g. a dense
        // province tooltip at 1600x900), 0x14164a0 pins y to `screen_h - size_h`
        // (below-cursor) or `0` (above-cursor) rather than sliding continuously.
        // Neither zero movement nor small GUI cursor movement may teleport it to
        // the opposite clamp bound.
        assert_eq!(followed(p(500, -50), c([800, 500]), c([800, 500]), [1.0, 1.0], s(1600, 900), s(300, 950)), p(500, -50));
        assert_eq!(followed(p(500, -50), c([800, 500]), c([800, 499]), [1.0, 1.0], s(1600, 900), s(300, 950)), p(500, -50));
        assert_eq!(followed(p(500, 0), c([800, 800]), c([800, 801]), [1.0, 1.0], s(1600, 900), s(300, 950)), p(500, 0));
        assert_eq!(followed(p(500, 0), c([800, 500]), c([805, 499]), [1.0, 1.0], s(1600, 900), s(300, 900)), p(505, 0));
    }

    #[test]
    fn map_tooltip_follows_cursor_motion_without_dismissing() {
        use super::*;
        use eu4_harmony_core_native::test_image::{Image, Object};
        use std::cell::Cell;

        let _lock = panels::test_publication_lock();
        thread_local! {
            static GRAPHICS_ADDR: Cell<usize> = const { Cell::new(0) };
            static LAST_SET_PLACE: Cell<[i32; 2]> = const { Cell::new([0, 0]) };
        }
        extern "C" fn graphics_of(_: usize) -> usize {
            GRAPHICS_ADDR.get()
        }
        extern "C" fn gui_size(_: usize, out: *mut [i32; 2]) -> usize {
            unsafe { *out = [240, 120] };
            0
        }
        extern "C" fn set_place(_: usize, pair: *const [i32; 2]) -> usize {
            LAST_SET_PLACE.set(unsafe { *pair });
            0
        }
        extern "C" fn oriented(out: *mut u64, _: u32, _: usize, xy: *const [i32; 2]) -> *const u64 {
            let [x, y] = unsafe { *xy };
            unsafe { *out = (x as u32 as u64) | ((y as u32 as u64) << 32) };
            out
        }

        let image = Image::new();
        image.function(ORIENTED, oriented as *const ()).u64(OTHER_CAMERA, 0);
        let m = image.memory();
        let graphics = Object::new(SECOND_SCENE_ROOT.max(GuiScene::CURSOR_SCALE_Y) + 16)
            .u32(GuiScene::CURSOR_SCALE_X, 1.0f32.to_bits())
            .u32(GuiScene::CURSOR_SCALE_Y, 1.0f32.to_bits())
            .i32(GuiScene::SIZE, 1920)
            .i32(GuiScene::SIZE + 4, 1080);
        GRAPHICS_ADDR.set(graphics.at());
        let mgr_vt = Object::new(MANAGER_GRAPHICS + 8).u64(MANAGER_GRAPHICS, graphics_of as *const () as usize as u64);
        let manager = Object::new(16).u64(0, mgr_vt.at() as u64);
        let gui_vt = Object::new(GUI_SET_PLACE.max(GUI_SIZE) + 8)
            .u64(GUI_SIZE, gui_size as *const () as usize as u64)
            .u64(GUI_SET_PLACE, set_place as *const () as usize as u64);
        let gui = Object::new(NODE_PARENT + 8).u64(0, gui_vt.at() as u64).u64(NODE_PARENT, (graphics.at() + SECOND_SCENE_ROOT) as u64);
        let window = Object::new(WINDOW_PLACE.max(WINDOW_ANCHOR).max(WINDOW_GUI) + 16).u8(GuiElement::VISIBLE, 1).u64(WINDOW_GUI, gui.at() as u64);
        let tooltips = Object::new(published::TARGET.max(TOOLTIPS_WINDOW).max(TOOLTIPS_MANAGER) + 16)
            .u64(published::TARGET, 0)
            .u64(TOOLTIPS_MANAGER, manager.at() as u64)
            .u64(TOOLTIPS_WINDOW, window.at() as u64);
        let idler = Object::new(IDLER_TOOLTIPS + 8).u64(IDLER_TOOLTIPS, tooltips.at() as u64);

        let initial_place = GuiPos::new(400, 300);
        *PLACING.lock().unwrap() = Some((Placed { tooltips: tooltips.at(), cursor: GameCursor::from_raw([400, 300]), place: initial_place }, initial_place));
        let rebuild_first_scene = follow_cursor_with(m, idler.at(), |_| Some(GameCursor::from_raw([401, 302]))).unwrap();
        assert!(!rebuild_first_scene);
        assert_eq!(LAST_SET_PLACE.get(), [401, 302]);
        assert_eq!(m.u8(window.at() + GuiElement::VISIBLE), Ok(1));
        assert_eq!(PLACING.lock().unwrap().as_ref().map(|(_, set)| *set), Some(GuiPos::new(401, 302)));
        *PLACING.lock().unwrap() = None;
    }

    #[test]
    fn off_main_hover_invalidation_and_world_incarnation_guard_protect_idler_marks() {
        use super::*;
        use eu4_harmony_core_native::{objects::InGameIdler, test_image::Object};

        let _lock = panels::test_publication_lock();
        let m = &Memory { base: 0 };
        let flags = Object::new(6);
        let tooltip_owner = Object::new(published::TARGET + 8);
        let idler = Object::new(InGameIdler::SELECTION.max(IDLER_TOOLTIPS) + 8)
            .u32(FLAG_COUNT, 6)
            .u64(PROVINCE_FLAGS, flags.at() as u64)
            .u64(IDLER_TOOLTIPS, tooltip_owner.at() as u64);
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap();
        bus.publish_initial(crate::drawing::publication::Revision::new(1), |_| Ok(())).unwrap();
        let seq = bus.acquire().unwrap().sequence();
        let _pass = panels::GuiPassGuard::enter(m, Some(idler.at()));
        let host = HostWindowId::from_addr(31);
        let hit = DisplayedObjectId::from_addr(32);
        tooltip_owner.set(published::TARGET, &hit.addr().to_le_bytes());
        let p2 = ProvinceId::new(2).unwrap();
        let targets: std::sync::Arc<[ProvinceId]> = std::sync::Arc::from([p2]);
        assert!(panels::tooltips::publish_host_with_highlights(host, seq, BTreeMap::new(), BTreeMap::from([(hit, targets)])));

        highlight(m, hit);
        assert_eq!(m.u8(flags.at() + 2), Ok(4));

        // Off-main invalidation queues the main-thread highlight clear without mutating wrong-thread TLS.
        std::thread::spawn(move || {
            assert!(!panels::on_gui_thread());
            invalidate_hover_element(hit);
        })
        .join()
        .unwrap();

        sync_before_draw(m, idler.at());
        assert_eq!(m.u8(flags.at() + 2), Ok(0));

        // Re-apply under incarnation A, then replace the world context (incarnation B)
        // and simulate new-world highlight bits at the same `idler + 0xb8` address:
        // main-thread reset must not overwrite the new world's bits.
        highlight(m, hit);
        assert_eq!(m.u8(flags.at() + 2), Ok(4));
        bus.install_world(true, panels::SessionId::FIRST.next(), panels::Viewer::Player(Tag(1))).unwrap();
        flags.set(2, &[0x04 | 0x01]);
        reset();
        assert_eq!(m.u8(flags.at() + 2), Ok(0x05));
        panels::tooltips::reset();
    }
}
