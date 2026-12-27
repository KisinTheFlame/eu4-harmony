//! GUI state holds window identities only within the displayed context.
use super::{
    self as panels, page_demand::PageDemands, widgets::WidgetPass, DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot,
    PublishedReceiver, ResolvedDemand,
};
use crate::drawing::gui_queue::offers::{self as hosted, HostedDialog};
use crate::drawing::publication::{DemandKey, DemandScope, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooked_memory,
    layout::NativeObject,
    memory::Memory,
    mid_hook,
    objects::{campaign::classes::EVENT_WINDOW, gui::functions, DiplomacyDialog, EventWindow, GuiDialog, GuiWindow, InGameIdler},
    points::Point,
};
use eu4_harmony_core_world::domain::dialogs::offers::OfferIdExt;
use eu4_harmony_core_world::domain::dialogs::SuccessionWarKey;
use eu4_harmony_core_world::domain::dialogs::{Command, OfferId, Query, Snapshot};
use std::{cell::RefCell, collections::BTreeMap};
pub(in crate::drawing) mod customize;
mod finder;
mod incoming;
pub(in crate::drawing) mod input;
pub(in crate::drawing) mod loans;
pub(in crate::drawing) mod messages;
pub(super) mod outgoing;
pub(super) mod peace;
pub(super) mod rename;
pub(super) mod war;

const DIALOG_UPDATE_SLOT: usize = 0x18;
const MESSAGE_POPUP_UPDATE: usize = 0x8ca5d0;
pub(super) const STARTUP_POPUP_VTABLE: usize = 0x1d802f0;
pub(super) const STARTUP_CLOSED: usize = 0x18;
const STARTUP_DIRTY_SETTINGS: usize = 0x19;
const NEW_AGE_CLOSED: usize = 0x18;
const ALERT_POPUP_VTABLE: usize = 0x1d6b8c0;
const ALERT_POPUP_CLOSED: usize = 0x90;

mid_hook! {
    DIALOG_PAUSE_UNREGISTER(ctx) -> Native = 0x10a0614, Skip = 0x10a062b => {
        if panels::uses_ordered_inputs() && panels::on_gui_thread() && panels::world_executor().active_normal_lease_id().is_none() {
            panels::defer_native_pause_removal(HostWindowId::from_addr(ctx.rbx));
            return Exit::Skip;
        }
        let m = hooked_memory();
        let method = m.ptr(ctx.rax + 0x100).unwrap_or_default();
        ctx.rax = if method != 0 { m.call(method, &[ctx.rcx]).unwrap_or_default() } else { 0 };
        Exit::Native
    }
}

pub(super) fn points() -> Vec<Point> {
    let mut points = peace::points();
    points.extend(finder::points());
    points.extend(incoming::points());
    points.extend([
        Point::keep(0x6ea603, "41 80 bc 24 84 03 00 00 00", "open dialogs list iterating flag").uses(&[0x384]),
        Point::keep(0x6ea664, "49 8b 8c 24 18 03 00 00", "third dialog list head").uses(&[0x318]),
        Point::keep(0x6ea684, "41 80 bc 24 2c 03 00 00 00", "third dialog list iterating flag").uses(&[0x32c]),
        Point::mid_hook(0x10a060e, "ff 90 00 01 00 00", "defer native pause removal when destroying a dialog on the GUI thread", &DIALOG_PAUSE_UNREGISTER),
        Point::keep(0x10a062b, "48 8b 4b 08 48 85 c9 74 09", "destroy dialog window after pause removal"),
        Point::keep(0x10ba047, "48 8d 05 aa f0 c9 00 48 89 01", "event window vtable").uses(&[EVENT_WINDOW]),
        Point::keep(0x13b9e2e, "48 8d 05 bb 64 9c 00 48 89 41 28", "startup screen popup vtable").uses(&[STARTUP_POPUP_VTABLE]),
        Point::method(STARTUP_POPUP_VTABLE, DIALOG_UPDATE_SLOT, 0x13b9f80, "startup screen popup open check"),
        Point::keep(0x124310f, "48 8d 05 aa 87 b2 00 48 89 01", "modal alert popup vtable").uses(&[ALERT_POPUP_VTABLE]),
        Point::keep(MESSAGE_POPUP_UPDATE, "40 53 48 83 ec 20 48 8b d9 48 8b 89 b8 01 00 00", "message popup open check"),
    ]);
    points.extend(loans::points());
    points.extend(input::points());
    points.extend(messages::points());
    points.extend(outgoing::points());
    points.extend(rename::points());
    points.extend(war::points());
    points
}

fn active() -> bool {
    panels::uses_ordered_inputs() && panels::on_gui_thread()
}

struct Answer {
    root: PublicationRoot,
    host: HostWindowId,
    command: Command,
    _receiver: PublishedReceiver,
}

type Answers = BTreeMap<DisplayedObjectId, Answer>;
thread_local! {
    static ANSWERS:RefCell<Answers>=const{RefCell::new(BTreeMap::new())};
}
static SUCCESSION_WARS: PageDemands<()> = PageDemands::new();
static OFFERS: PageDemands<()> = PageDemands::new();

pub(super) fn reset() {
    customize::reset();
    outgoing::reset_modal();
    reset_native_dialogs();
}

fn reset_native_dialogs() {
    loans::reset();
    finder::reset();
    input::reset();
    messages::reset();
    outgoing::reset();
    rename::reset();
    peace::reset();
    war::reset();
    war::strip::reset();
    SUCCESSION_WARS.reset();
    OFFERS.reset();
    ANSWERS.take();
}

pub(in crate::drawing) fn open_popup_dialogs(m: &Memory, idler: InGameIdler) -> Result<Vec<GuiDialog>> {
    let mut result = idler.open_dialogs().read(m, 1024)?;
    result.extend(idler.popups().read(m, 1024)?.into_iter().filter_map(|w| GuiDialog::from_addr(w.addr())));
    let mut seen = std::collections::BTreeSet::new();
    result.retain(|d| seen.insert(d.addr()));
    Ok(result)
}

fn unlink(m: &Memory, header: usize, dialog: GuiDialog) -> Result<()> {
    use eu4_harmony_core_native::{containers, game_heap, objects::list};
    for node in containers::nodes(m, header, 1024)?.into_iter().filter(|n| n.item == dialog.addr()) {
        if m.u8(header + list::CHANGING)? != 0 {
            m.write(node.at + list::REMOVED, &[1])?;
            continue;
        }
        let previous = m.ptr(node.at + list::PREVIOUS)?;
        let next = m.ptr(node.at + list::NEXT)?;
        let count = m.i32(header + list::COUNT)?;
        if count <= 0 {
            return Err("invalid dialog list count".into());
        }
        m.write(if previous == 0 { header + list::HEAD } else { previous + list::NEXT }, &next.to_le_bytes())?;
        m.write(if next == 0 { header + list::TAIL } else { next + list::PREVIOUS }, &previous.to_le_bytes())?;
        game_heap::delete(m, node.at, list::NODE_SIZE)?;
        m.write(header + list::COUNT, &(count - 1).to_le_bytes())?;
    }
    Ok(())
}

fn is_unmanaged_world_diplomacy_dialog(m: &Memory, d: GuiDialog) -> bool {
    hosted::hosted_dialog(d.addr()).is_none()
        && DiplomacyDialog::from_addr(d.addr()).is_some_and(|dip| {
            dip.mark_context(m) == Ok(d.addr()) && dip.mark_function(m) == Ok(m.at(functions::DIPLOMACY_POPUP)) && dip.action(m).ok().flatten().is_some()
        })
}

pub(super) fn is_non_dialog_popup(m: &Memory, d: GuiDialog) -> Result<bool> {
    let vt = m.ptr(d.addr())?;
    Ok(vt == m.at(EVENT_WINDOW)
        || vt == m.at(STARTUP_POPUP_VTABLE)
        || vt == m.at(panels::mechanics::AGE_CLASS)
        || vt == m.at(crate::drawing::gui_queue::age::POPUP_VTABLE)
        || vt == m.at(ALERT_POPUP_VTABLE))
}

fn popup_is_done(m: &Memory, d: GuiDialog) -> bool {
    let Ok(vt) = m.ptr(d.addr()) else { return false };
    if vt == m.at(EVENT_WINDOW) {
        return EventWindow::from_addr(d.addr()).is_some_and(|w| w.open(m) == Ok(false));
    }
    if vt == m.at(STARTUP_POPUP_VTABLE) {
        return m.u8(d.addr() + STARTUP_CLOSED) == Ok(1) && m.u8(d.addr() + STARTUP_DIRTY_SETTINGS) == Ok(0);
    }
    if vt == m.at(panels::mechanics::AGE_CLASS) {
        return m.u8(d.addr() + panels::mechanics::DISMISS) == Ok(1);
    }
    if vt == m.at(crate::drawing::gui_queue::age::POPUP_VTABLE) {
        return m.u8(d.addr() + NEW_AGE_CLOSED) == Ok(1);
    }
    if vt == m.at(ALERT_POPUP_VTABLE) {
        return m.u8(d.addr() + ALERT_POPUP_CLOSED) == Ok(1);
    }
    let is_dialog = hosted::hosted_dialog(d.addr()).is_some()
        || d.vslot(m, 0) == Ok(m.at(messages::POPUP_DELETE))
        || vt == m.at(loans::BANK)
        || vt == m.at(loans::COUNTRY)
        || outgoing::is_managed_dialog(m, d)
        || (!is_unmanaged_world_diplomacy_dialog(m, d)
            && d.vslot(m, DIALOG_UPDATE_SLOT).is_ok_and(|u| u == m.at(incoming::DIALOG_UPDATE) || u == m.at(MESSAGE_POPUP_UPDATE)));
    is_dialog && d.done(m) == Ok(true)
}

pub(in crate::drawing) fn reap_done_popups(m: &Memory, idler: InGameIdler) -> Result<bool> {
    let mut changed = false;
    for d in open_popup_dialogs(m, idler)? {
        if popup_is_done(m, d) {
            let delete = d.vslot(m, 0)?;
            for header in [idler.popups().addr(), idler.open_dialogs().addr(), idler.addr() + 0x318] {
                unlink(m, header, d)?;
            }
            m.call(delete, &[d.addr(), 1])?;
            changed = true;
        }
    }
    if changed {
        panels::pass::invalidate_projection();
    }
    Ok(changed)
}
fn succession(lease: &PublicationLease<'_>, key: SuccessionWarKey) -> Option<bool> {
    let ResolvedDemand::Dialogs(data) = SUCCESSION_WARS.read(&(), lease)? else { return None };
    let Snapshot::SuccessionWars(rows) = data.as_ref() else { return None };
    rows.iter().find(|row| row.key == key).map(|row| row.valid)
}

// Only the base agree method sends an answer. Other subclasses hold
// different data at the action offset or start a fresh action instead.
fn offer(m: &Memory, dialog: GuiDialog) -> Result<Option<OfferId>> {
    if is_non_dialog_popup(m, dialog)? || dialog.vslot(m, GuiDialog::ACCEPT)? != m.at(functions::ACTION_DIALOG_ACCEPT) || dialog.done(m)? {
        return Ok(None);
    }
    if let Some(key) = hosted::hosted_offer(dialog.addr()) {
        return Ok(Some(key));
    }
    let Some(dip) = DiplomacyDialog::from_addr(dialog.addr()) else { return Ok(None) };
    if dip.mark_context(m)? != dialog.addr() || dip.mark_function(m)? != m.at(functions::DIPLOMACY_POPUP) {
        return Ok(None);
    }
    let rule = incoming::rule(m, dialog)?;
    dip.action(m)?.map(|a| OfferId::read(m, a, rule)).transpose()
}

fn project_offers(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let mut dialogs = Vec::new();
    if let Some(holder) = idler.message_icon_holder(m)? {
        for icon in holder.icons().read(m, 1024)? {
            if !icon.done(m)? {
                if let Some(dialog) = icon.dialog(m)? {
                    dialogs.push((dialog, Some(icon)));
                }
            }
        }
    }
    for d in open_popup_dialogs(m, idler)? {
        if !dialogs.iter().any(|(existing, _)| existing.addr() == d.addr()) {
            dialogs.push((d, None))
        }
    }
    let mut wars = Vec::new();
    let mut old = ANSWERS.take();
    let mut next = Answers::new();
    let root = lease.root();
    let mut checks = Vec::new();
    for &(dialog, _) in &dialogs {
        if let Some(HostedDialog::SuccessionWar(k)) = hosted::hosted_dialog(dialog.addr()) {
            if !dialog.done(m)? {
                wars.push(k)
            }
        } else if let Some(key) = offer(m, dialog)? {
            checks.push(key.check)
        }
    }
    if wars.is_empty() {
        SUCCESSION_WARS.remove(&());
    } else {
        wars.sort_unstable();
        wars.dedup();
        SUCCESSION_WARS
            .request((), root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::SuccessionWars(wars.into_boxed_slice()))))
            .map_err(|e| format!("succession war demand: {e:?}"))?;
    }
    checks.sort_unstable();
    checks.dedup();
    if checks.is_empty() {
        OFFERS.remove(&());
    } else {
        OFFERS
            .request((), root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::Offers(checks.into_boxed_slice()))))
            .map_err(|e| format!("offer demand: {e:?}"))?;
    }
    for (dialog, icon) in dialogs {
        if !valid() {
            break;
        }
        let choice = match hosted::hosted_dialog(dialog.addr()) {
            Some(HostedDialog::SuccessionWar(key)) => HostedDialog::SuccessionWar(key),
            _ => {
                let Some(key) = offer(m, dialog)? else { continue };
                HostedDialog::Action(key)
            }
        };
        let (actor, ready, blocked) = match choice {
            HostedDialog::Action(key) => {
                let ready = incoming::ready(m, dialog, icon, key, lease)?;
                let blocked = incoming::published(lease, key).is_some_and(|row| row.tribute_truce_blocks_decline || row.forced_peace_blocks_decline);
                (key.to, ready, blocked)
            }
            HostedDialog::SuccessionWar(k) => {
                let valid = succession(lease, k);
                if valid == Some(false) {
                    dialog.set_done(m, true)?;
                    continue;
                }
                (k.actor, valid == Some(true), false)
            }
        };
        let Some(window) = dialog.window(m)? else { continue };
        if window.dead(m)? || dialog.done(m)? {
            continue;
        }
        let host = HostWindowId::from_addr(window.addr());
        let current = || valid() && dialog.window(m) == Ok(Some(window)) && m.u8(window.addr() + GuiWindow::DEAD) == Ok(0);
        let pass = WidgetPass::new(m, &current);
        for (name, accept) in [(c"AgreeButton", true), (c"DeclineButton", false)] {
            let Some(button) = pass.button(window.addr(), name)? else { continue };
            let id = DisplayedObjectId::from_addr(button.0);
            let command = match choice {
                HostedDialog::Action(offer) => Command::Answer { offer, accept, automatic: false },
                HostedDialog::SuccessionWar(key) => Command::SuccessionWar { key, accept },
            };
            let enabled = ready && (accept || !blocked);
            pass.enabled(button, enabled)?;
            if !enabled {
                continue;
            }
            let binding = if let Some(existing) =
                old.remove(&id).filter(|b| b.host == host && b.command == command && root.same_context(&b.root) && panels::actions::published(id).is_some())
            {
                existing
            } else {
                let receiver = PublishedReceiver::publish(host, id, Some(actor), DomainCommand::Dialogs(command.clone())).ok_or("offer receiver capacity")?;
                Answer { root, host, command, _receiver: receiver }
            };
            next.insert(id, binding);
        }
        pass.check()?;
    }
    if valid() {
        ANSWERS.set(next);
    }
    Ok(())
}

pub(super) fn reproject(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> bool {
    if !active() || !valid() {
        return valid();
    }
    let Some(idler) = InGameIdler::from_addr(idler) else { return valid() };
    // A partially constructed idler has no dialog owners yet.
    if m.ptr(idler.addr()).unwrap_or_default() == 0 {
        return valid();
    }
    if let Err(e) = input::drain(m, idler, valid) {
        input::reset();
        if valid() && !lease.is_revoked() {
            panels::projection::log_domain_failure("dialog input", Some(lease.root()), e);
        }
        return false;
    }
    // Customization owns the unsaved editors and the flag to restore on cancel.
    // A failed refresh of another popup cannot reconstruct either from the world.
    if let Err(e) = customize::project(m, idler, lease, valid) {
        if valid() && !lease.is_revoked() {
            panels::projection::log_domain_failure("country customization", Some(lease.root()), e);
        }
        return false;
    }
    if let Err(e) = messages::project(m, idler, lease, valid)
        .and_then(|()| loans::project(m, idler, lease, valid))
        .and_then(|()| project_offers(m, idler, lease, valid))
        .and_then(|()| outgoing::project(m, idler, lease, valid))
        .and_then(|()| peace::project(m, idler, lease, valid))
        .and_then(|()| war::project(m, idler, lease, valid))
        .and_then(|()| finder::project(m, idler, lease, valid))
    {
        reset_native_dialogs();
        if valid() && !lease.is_revoked() {
            panels::projection::log_domain_failure("dialogs", Some(lease.root()), e);
        }
        return false;
    }
    valid()
}

fn reserve_pause(m: &Memory, owner: usize) -> Result<()> {
    if m.u8(m.at(eu4_harmony_core_native::objects::gui::globals::OTHER_CAMERA))? != 0 {
        panels::actions::reserve_window_pause_hold(HostWindowId::from_addr(owner));
    }
    Ok(())
}
fn invalidate() {
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
}

fn sprite(w: &WidgetPass, root: usize, name: &std::ffi::CStr, key: &[u8]) -> Result<()> {
    if let Some(icon) = w.icon(root, name)? {
        if !key.is_empty() {
            eu4_harmony_core_native::game_string::with_string(w.m, key, |s| w.set(icon.0, 0x2b0, &[icon.0, s]))?;
        }
        w.scripted(icon.0, !key.is_empty())?;
    }
    Ok(())
}

type Tips = BTreeMap<DisplayedObjectId, crate::drawing::publication::HoverContent>;
fn tip(tips: &mut Tips, at: usize, value: &eu4_harmony_core_world::domain::Tip) {
    use super::tooltips::TipSet;
    tips.tip(at, value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::objects::list;

    #[test]
    fn popups_follow_open_dialogs_once_and_iterating_lists_defer_removal() {
        let m = Memory { base: 0 };
        let mut storage = [0usize; 0x400 / 8];
        let idler = InGameIdler::from_addr(storage.as_mut_ptr() as usize).unwrap();
        let mut first = [0usize; list::NODE_SIZE / 8];
        let mut duplicate = first;
        let mut second = first;
        first[list::ITEM / 8] = 0x11000;
        duplicate[list::ITEM / 8] = 0x11000;
        second[list::ITEM / 8] = 0x12000;
        duplicate[list::NEXT / 8] = second.as_mut_ptr() as usize;
        let popups = idler.popups().addr();
        m.write(idler.open_dialogs().addr() + list::HEAD, &(first.as_mut_ptr() as usize).to_le_bytes()).unwrap();
        m.write(popups + list::HEAD, &(duplicate.as_mut_ptr() as usize).to_le_bytes()).unwrap();
        m.write(popups + list::CHANGING, &[1]).unwrap();
        let dialogs = open_popup_dialogs(&m, idler).unwrap();
        assert_eq!(dialogs.iter().map(|d| d.addr()).collect::<Vec<_>>(), [0x11000, 0x12000]);
        unlink(&m, popups, dialogs[1]).unwrap();
        assert_eq!(second[list::REMOVED / 8], 1);
        assert_eq!(open_popup_dialogs(&m, idler).unwrap(), [dialogs[0]]);
    }

    #[test]
    fn popup_is_done_recognizes_startup_event_age_and_generic_dialogs_without_unmanaged_diplomacy() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let image = Image::new();
        let m = image.memory();
        let startup = Object::new(0x40).u64(0, m.at(STARTUP_POPUP_VTABLE) as u64);
        let startup_d = GuiDialog::from_addr(startup.at()).unwrap();
        assert!(!popup_is_done(m, startup_d));
        startup.set(STARTUP_CLOSED, &[1]);
        assert!(popup_is_done(m, startup_d));
        startup.set(STARTUP_DIRTY_SETTINGS, &[1]);
        assert!(!popup_is_done(m, startup_d));

        let event = Object::new(0x140).u64(0, m.at(EVENT_WINDOW) as u64).u8(EventWindow::OPEN, 1);
        let event_d = GuiDialog::from_addr(event.at()).unwrap();
        assert!(!popup_is_done(m, event_d));
        event.set(EventWindow::OPEN, &[0]);
        assert!(popup_is_done(m, event_d));

        let dialog_vt = Object::new(0x40).u64(DIALOG_UPDATE_SLOT, m.at(incoming::DIALOG_UPDATE) as u64);
        let notice = Object::new(0x250).u64(0, dialog_vt.at() as u64).u8(GuiDialog::DONE, 1);
        let notice_d = GuiDialog::from_addr(notice.at()).unwrap();
        assert!(popup_is_done(m, notice_d));

        let unmanaged_dip = Object::new(0x250)
            .u64(0, dialog_vt.at() as u64)
            .u8(GuiDialog::DONE, 1)
            .u64(DiplomacyDialog::MARK_FUNCTION, m.at(functions::DIPLOMACY_POPUP) as u64)
            .u64(DiplomacyDialog::ACTION, 0x9000);
        unmanaged_dip.set(DiplomacyDialog::MARK_CONTEXT, &unmanaged_dip.at().to_le_bytes());
        assert!(!popup_is_done(m, GuiDialog::from_addr(unmanaged_dip.at()).unwrap()));
    }

    #[test]
    fn compact_popups_shorter_than_gui_dialog_done_never_read_dialog_fields() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let image = Image::new();
        let m = image.memory();
        for vtable in [EVENT_WINDOW, STARTUP_POPUP_VTABLE, panels::mechanics::AGE_CLASS, crate::drawing::gui_queue::age::POPUP_VTABLE, ALERT_POPUP_VTABLE] {
            let compact = Object::new(0x20).u64(0, m.at(vtable) as u64);
            let popup = GuiDialog::from_addr(compact.at()).unwrap();
            assert_eq!(is_non_dialog_popup(m, popup), Ok(true));
            assert_eq!(offer(m, popup), Ok(None));
            assert!(!outgoing::is_managed_dialog(m, popup));
            assert_eq!(outgoing::has_identity(m, popup), Ok(false));
            assert_eq!(messages::can_dismiss(m, popup, false), Ok(false));
            assert_eq!(messages::can_dismiss(m, popup, true), Ok(false));
        }
    }
}
