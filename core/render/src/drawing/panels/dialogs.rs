//! GUI state holds window identities only within the displayed context.
use super::{
    self as panels, page_demand::PageDemands, widgets::WidgetPass, DisplayedObjectId, DomainCommand, HostWindowId, PublicationLease, PublicationRoot,
    PublishedReceiver, ResolvedDemand,
};
use crate::drawing::publication::{DemandKey, DemandScope, PureOperation};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    layout::NativeObject,
    memory::Memory,
    objects::{gui::functions, DiplomacyDialog, GuiDialog, GuiWindow, InGameIdler},
    points::Point,
};
use eu4_harmony_core_world::domain::dialogs::{Command, OfferId, Query, Snapshot};
use std::{cell::RefCell, collections::BTreeMap};
mod finder;
mod incoming;
pub(in crate::drawing) mod input;
pub(in crate::drawing) mod loans;
pub(in crate::drawing) mod messages;
pub(super) mod outgoing;
pub(super) mod peace;
pub(super) mod rename;
mod war;

pub(super) fn points() -> Vec<Point> {
    let mut points = peace::points();
    points.extend(finder::points());
    points.extend(incoming::points());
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
static OFFERS: PageDemands<()> = PageDemands::new();

pub(super) fn reset() {
    loans::reset();
    finder::reset();
    input::reset();
    messages::reset();
    outgoing::reset();
    rename::reset();
    peace::reset();
    war::reset();
    war::strip::reset();
    OFFERS.reset();
    ANSWERS.take();
}

// Only the base agree method sends an answer. Other subclasses hold
// different data at the action offset or start a fresh action instead.
fn offer(m: &Memory, dialog: GuiDialog) -> Result<Option<OfferId>> {
    if dialog.done(m)? || dialog.vslot(m, GuiDialog::ACCEPT)? != m.at(functions::ACTION_DIALOG_ACCEPT) {
        return Ok(None);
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
    dialogs.extend(idler.open_dialogs().read(m, 1024)?.into_iter().map(|d| (d, None)));
    let mut old = ANSWERS.take();
    let mut next = Answers::new();
    let root = lease.root();
    let mut checks = Vec::new();
    for &(dialog, _) in &dialogs {
        if let Some(key) = offer(m, dialog)? {
            checks.push(key.check)
        }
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
        let Some(key) = offer(m, dialog)? else { continue };
        let ready = incoming::ready(m, dialog, icon, key, lease)?;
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
            let command = Command::Answer { offer: key, accept, automatic: false };
            pass.enabled(button, ready)?;
            if !ready {
                continue;
            }
            let binding = if let Some(existing) =
                old.remove(&id).filter(|b| b.host == host && b.command == command && root.same_context(&b.root) && panels::actions::published(id).is_some())
            {
                existing
            } else {
                let receiver = PublishedReceiver::publish(host, id, Some(key.to), DomainCommand::Dialogs(command.clone())).ok_or("offer receiver capacity")?;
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
    if let Err(e) = input::drain(m, idler, valid)
        .and_then(|()| messages::project(m, idler, lease, valid))
        .and_then(|()| loans::project(m, idler, lease, valid))
        .and_then(|()| project_offers(m, idler, lease, valid))
        .and_then(|()| outgoing::project(m, idler, lease, valid))
        .and_then(|()| peace::project(m, idler, lease, valid))
        .and_then(|()| war::project(m, idler, lease, valid))
        .and_then(|()| finder::project(m, idler, lease, valid))
    {
        reset();
        log_once!("drawing: dialog projection failed: {e}");
        return false;
    }
    valid()
}
