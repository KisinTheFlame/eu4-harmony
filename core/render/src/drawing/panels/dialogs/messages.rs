//! Only dismiss a plain notification locally. A bound decision may own an
//! unrelated command, even if its visible labels are identical.
use super::*;
use crate::drawing::{
    alerts, interaction,
    publication::{IntentSerial, OrderedCommand},
};
use eu4_harmony_core_native::{game_string, objects::camera::functions::LOOK_AT_POSITION, points::GameFunction};
use eu4_harmony_core_world::{
    domain::{
        dialogs::goto::{Navigation, Request},
        ProvinceId,
    },
    Tag,
};
use panels::{
    actions::ApplyOutcome,
    local_actions::{self, PublishedLocalAction},
};
use std::collections::VecDeque;

pub(super) const POPUP_DELETE: usize = 0x8c22a0;
const PLAIN_DIALOG_DELETE: usize = 0x10a05b0;
const STARTUP_WINDOW: usize = 0x10;
const TOGGLE_CHECKED: usize = 0x100;
pub(in crate::drawing) const AGREE_METHOD: usize = 0x8cc310;
const DECLINE_METHOD: usize = 0x838b20;
const AGREE_ACTION: usize = 0x170;
const DECLINE_ACTION: usize = 0x1b0;
const MESSAGE_ACTION: usize = 0x300;
const LOCATION: usize = 0x48;
const SENDER: usize = 0x28;
const OTHER: usize = 0x30;

const SETTINGS: usize = 8;
const KEY: usize = 0x38;
const DETAIL: usize = 0x60;
const MESSAGE_HANDLER: usize = 0x1b8;
const EMBEDDED_MESSAGE: usize = 0x1c0;
const OPEN_MESSAGE_SETTINGS: GameFunction<2> = GameFunction::at(0x1243500);
const MAX_PENDING: usize = 16;
static TRAVEL: PageDemands<IntentSerial> = PageDemands::new();
thread_local! {
    static PENDING:RefCell<VecDeque<(PublicationRoot,IntentSerial)>>=const{RefCell::new(VecDeque::new())};
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(POPUP_DELETE, "48 89 5c 24 08 57 48 83 ec 20 8b da", "message dialog destructor"),
        Point::keep(PLAIN_DIALOG_DELETE, "48 89 5c 24 08 57 48 83 ec 20 8b da 48 8b f9 e8", "base callback dialog destructor"),
        Point::keep(AGREE_METHOD, "40 53 48 83 ec 20 48 8b d9 48 8b 89 70 01 00 00", "message agreement action").uses(&[AGREE_ACTION]),
        Point::keep(DECLINE_METHOD, "40 53 48 83 ec 20 48 8b d9 48 8b 89 b0 01 00 00", "message decline action").uses(&[DECLINE_ACTION]),
        Point::keep(0x8cc349, "48 8b 89 00 03 00 00", "message navigation action").uses(&[MESSAGE_ACTION]),
        Point::keep(0x83027c, "49 8b 56 48", "message province").uses(&[LOCATION]),
        Point::keep(0x8301e5, "49 8b 56 28 45 33 c0 49 8b 4e 30", "message country tags").uses(&[SENDER, OTHER]),
        Point::keep(0x830195, "49 8b 5e 08 48 83 c3 38", "Go to settings key").uses(&[SETTINGS, KEY]),
        Point::keep(0x830293, "49 8d 7e 60", "Go to page key").uses(&[DETAIL]),
        Point::keep(0x8cc390, "48 8d 91 c0 01 00 00 48 8b 89 b8 01 00 00 e9 5d 71 97 00", "open settings from a message popup")
            .uses(&[MESSAGE_HANDLER, EMBEDDED_MESSAGE]),
        Point::keep(OPEN_MESSAGE_SETTINGS, "48 89 5c 24 08 48 89 6c 24 10 56 57 41 54 41 56 41 57 48 83 ec 50", "open message settings dialog"),
        Point::replace_hook(0x830150, "48 89 5c 24 18 56 57 41 56 48 83 ec 20 4c 8b f2 48 8b f1", "Go to from a message", &GOTO),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GoTo {
    Stop { actor: Tag, target: Tag },
    Travel(Request),
    None,
}

impl GoTo {
    // The caller closes the window only on a false return.
    fn keep_open(self) -> bool {
        !matches!(self, Self::Stop { .. })
    }

    fn apply(self, root: PublicationRoot) -> Result<()> {
        match self {
            Self::Stop { actor, target } if Some(actor) == root.viewer.acting_country() => {
                let command = DomainCommand::Dialogs(Command::StopImproving { target });
                panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(actor), command }])
                    .map_err(|e| format!("stop improving relations refused: {e:?}"))?;
            }
            Self::Travel(request) => {
                if PENDING.with_borrow(VecDeque::len) >= MAX_PENDING {
                    return Err("too many pending destinations".into());
                }
                let serial = panels::next_intent_serial();
                TRAVEL
                    .request(serial, root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(Query::GoTo(request))))
                    .map_err(|e| format!("destination unavailable: {e:?}"))?;
                PENDING.with_borrow_mut(|pending| pending.push_back((root, serial)));
            }
            _ => {}
        }
        Ok(())
    }
}

fn classify(key: &[u8], detail: &[u8], sender: Tag, other: Tag, province: Option<ProvinceId>) -> GoTo {
    if key == b"STOPIMPROVERELATIONSMAXOPINIONUS" {
        return GoTo::Stop { actor: other, target: sender };
    }
    let page = match detail {
        b"land_tech" | b"naval_tech" => Some(11),
        b"production_tech" | b"trade_tech" => Some(0),
        b"government_tech" => Some(1),
        _ => match key {
            b"STABDROP" => Some(10),
            b"EMPEROR" => return GoTo::Travel(Request::Empire),
            b"CURIACONTROLLER" | b"CURIACONTROLLEROTHER" | b"CARDINALDEATH" | b"NEWACTIVECARDINAL" | b"FUTURECARDINALDEAD" | b"FUTURECARDINALLOYALTYSTOP" => {
                return GoTo::Travel(Request::Papacy)
            }
            _ if detail == b"view_court" => Some(2),
            _ if detail == b"view_government" => Some(3),
            b"LEADERDIED" | b"LEADER_ARRIVED" => Some(11),
            b"BUILDING_DONE" => return province.map_or(GoTo::None, |id| GoTo::Travel(Request::Building(id))),
            _ => None,
        },
    };
    // Merchant arrival opens the node before testing the page key.
    if let (b"MERCHANT_ARRIVED", Some(province)) = (key, province) {
        return GoTo::Travel(Request::Merchant { province, page });
    }
    page.map_or(GoTo::None, |index| GoTo::Travel(Request::Country(index)))
}

use crate::drawing::{
    gui_queue::effects,
    publication::{MessageGuiEffect as Effect, SelectionTarget},
    sim_loop,
};
use eu4_harmony_core_world::{self as game, domain::dialogs::goto as destination};

fn simulation_goto(m: &Memory, message: usize) -> Result<bool> {
    if message == 0 {
        return Ok(true);
    }
    effects::close_map(m);
    effects::record(Effect::DismissPanelDialog);
    let settings = m.ptr(message + SETTINGS)?;
    if settings == 0 {
        return Ok(true);
    }
    let ctx = game::world_context_any(m).map_err(|e| e.message)?;
    let key = game_string::read(m, settings + KEY)?;
    let detail = game_string::read(m, message + DETAIL)?;
    let sender = Tag(m.u64(message + SENDER)?);
    let other = Tag(m.u64(message + OTHER)?);
    let location = m.ptr(message + LOCATION)?;
    let province = if location != 0 {
        game::Province::from_addr(location)
    } else if key == b"BUILDING_DONE" {
        game::country(m, &ctx, if sender.valid() { sender } else { other }).ok().and_then(|c| c.capital(m).ok().flatten())
    } else {
        None
    }
    .and_then(|p| p.id(m).ok())
    .and_then(|i| u32::try_from(i).ok())
    .and_then(ProvinceId::new);
    let action = classify(&key, &detail, sender, other, province);
    match action {
        GoTo::Stop { actor, target } if ctx.player.acting() == Some(actor) => {
            if let Some(cmd) = destination::stop(m, &ctx, actor, target) {
                let session = game::command_session(m, &ctx).map_err(|e| e.message)?;
                if let game::commands::CommandSubmission::Posted(ticket) = game::commands::post_session_command(m, session, cmd).map_err(|e| e.message)? {
                    effects::posted(ticket);
                }
            }
        }
        GoTo::Travel(req) => match destination::read(m, &ctx, req).map_err(|e| e.message)? {
            Navigation::Camera { select, position } => {
                if let Some(id) = select {
                    if let Some(prov) = game::province_array(m, ctx.world).map_err(|e| e.message)?.get(id.get() as usize) {
                        sim_loop::selection::add_active(m, prov.addr() + interaction::PROVINCE_SELECTABLE)?;
                        sim_loop::queue_selection(SelectionTarget::Province(id));
                    }
                }
                effects::record(Effect::LookAt { x: position.x.into(), y: position.y.into() });
            }
            Navigation::Window(window) => {
                effects::record(Effect::ToggleMechanic(window));
            }
            nav => {
                effects::record(Effect::Navigate(nav));
            }
        },
        _ => {}
    }
    Ok(action.keep_open())
}
fn goto(m: &Memory, idler: usize, message: usize) -> Result<bool> {
    if message == 0 || idler == 0 || idler != panels::gui_idler_addr() {
        return Ok(true);
    }
    panels::clear_map_views(m, idler)?;
    effects::dismiss(m, idler)?;
    let settings = m.ptr(message + SETTINGS)?;
    if settings == 0 {
        return Ok(true);
    }
    let key = game_string::read(m, settings + KEY)?;
    let detail = game_string::read(m, message + DETAIL)?;
    let sender = Tag(m.u64(message + SENDER)?);
    let other = Tag(m.u64(message + OTHER)?);
    let location = m.ptr(message + LOCATION)?;
    let province = panels::with_interface_session(
        |p| {
            if location != 0 {
                p.provinces().identify(location)
            } else if key == b"BUILDING_DONE" {
                p.countries().find_by_tag(if sender.valid() { sender } else { other })?.capital
            } else {
                None
            }
        },
        || None,
    )
    .flatten();
    let action = classify(&key, &detail, sender, other, province);
    if let Some(root) = panels::pass::ordered_root() {
        if let Err(e) = action.apply(root) {
            log_once!("drawing: cannot follow message: {e}");
        }
    }
    Ok(action.keep_open())
}

replace_hook! {
    GOTO(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        let m = eu4_harmony_core_native::hooked_memory();
        let result = if effects::active() {
            simulation_goto(&m, ctx.rdx)
        } else if panels::on_gui_thread() {
            goto(&m, ctx.rcx, ctx.rdx)
        } else {
            Ok(true)
        };
        ctx.rax = usize::from(result.unwrap_or_else(|e| {
            log_once!("drawing: message destination unavailable: {e}");
            true
        }));
        Replace::Return
    }
}

pub(in crate::drawing) fn navigate(m: &Memory, idler: usize, root: PublicationRoot, action: Navigation) -> Result<()> {
    match action {
        Navigation::Camera { select, position } => {
            if let Some(province) = select {
                interaction::select_map_province(root, province);
            }
            LOOK_AT_POSITION.call(m, [idler, position.x as usize, position.y as usize])?;
        }
        Navigation::Window(window) => panels::mechanics::toggle(m, idler, window)?,
        Navigation::Open { trade, page } => {
            if let Some(id) = trade {
                alerts::open_trade(m, idler, id).map_err(|e| format!("trade node unavailable: {e:?}"))?;
            }
            if let Some(index) = page {
                if let Some(page) = panels::CountryPageIndex::try_from_usize(index as usize) {
                    panels::open_country_page(m, idler, page)?;
                }
            }
        }
        Navigation::None => return Ok(()),
    }
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(())
}

// Follow each published destination in request order.
pub(in crate::drawing::panels) fn replay(m: &Memory, idler: usize) {
    panels::with_active_lease(|lease| {
        while let Some((root, serial)) = PENDING.with_borrow(|q| q.front().copied()) {
            let action = if !root.same_context(&lease.root()) {
                Navigation::None
            } else {
                match TRAVEL.read(&serial, lease) {
                    Some(ResolvedDemand::Dialogs(value)) => match value.as_ref() {
                        Snapshot::GoTo(action) => *action,
                        _ => Navigation::None,
                    },
                    None if TRAVEL.awaiting_publication(&serial, lease) => break,
                    _ => Navigation::None,
                }
            };
            PENDING.with_borrow_mut(VecDeque::pop_front);
            TRAVEL.remove(&serial);
            if let Err(e) = navigate(m, idler, lease.root(), action) {
                log_once!("drawing: failed to follow message: {e}");
            }
            if lease.is_revoked() {
                break;
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Accept,
    Decline,
    Shield,
    Settings,
}

struct Binding {
    root: PublicationRoot,
    dialog: GuiDialog,
    host: HostWindowId,
    role: Role,
    _action: PublishedLocalAction,
}
type Buttons = BTreeMap<DisplayedObjectId, Binding>;
thread_local! {static BUTTONS:RefCell<Buttons>=const{RefCell::new(BTreeMap::new())};}
pub(super) fn reset() {
    TRAVEL.reset();
    PENDING.take();
    BUTTONS.take();
}

fn plain(decline: bool, decision: usize, travel: usize) -> bool {
    decision == 0 && (!decline || travel == 0)
}

pub(in crate::drawing) fn dismissible(decline: bool, decision: usize, travel: usize, window: HostWindowId) -> bool {
    plain(decline, decision, travel) && (!decline || !crate::drawing::gui_queue::messages::window_has_action(window))
}
fn is_plain_callback_dialog(m: &Memory, dialog: GuiDialog) -> Result<bool> {
    let vt = m.ptr(dialog.addr())?;
    Ok(dialog.vslot(m, 0)? == m.at(PLAIN_DIALOG_DELETE)
        && dialog.vslot(m, super::DIALOG_UPDATE_SLOT)? == m.at(super::incoming::DIALOG_UPDATE)
        && !super::is_unmanaged_world_diplomacy_dialog(m, dialog)
        && super::hosted::hosted_dialog(dialog.addr()).is_none()
        && !super::outgoing::is_managed_dialog(m, dialog)
        && vt != m.at(super::loans::BANK)
        && vt != m.at(super::loans::COUNTRY))
}

fn is_country_or_notice_dialog(m: &Memory, dialog: GuiDialog) -> Result<bool> {
    let vt = m.ptr(dialog.addr())?;
    Ok((vt == m.at(crate::drawing::gui_queue::TABLE) || vt == m.at(crate::drawing::gui_queue::NOTICE_TABLE))
        && dialog.vslot(m, super::DIALOG_UPDATE_SLOT)? == m.at(super::incoming::DIALOG_UPDATE))
}

pub(super) fn can_dismiss(m: &Memory, dialog: GuiDialog, decline: bool) -> Result<bool> {
    if super::is_non_dialog_popup(m, dialog)? || dialog.done(m)? {
        return Ok(false);
    }
    let is_message = dialog.vslot(m, 0)? == m.at(POPUP_DELETE);
    let is_plain = !is_message && (is_plain_callback_dialog(m, dialog)? || is_country_or_notice_dialog(m, dialog)?);
    if !is_message && !is_plain {
        return Ok(false);
    }
    let (method_offset, method, action) =
        if decline { (GuiDialog::DECLINE, DECLINE_METHOD, DECLINE_ACTION) } else { (GuiDialog::ACCEPT, AGREE_METHOD, AGREE_ACTION) };
    let travel = if is_message { m.ptr(dialog.addr() + MESSAGE_ACTION)? } else { 0 };
    Ok(dialog.vslot(m, method_offset)? == m.at(method) && dismissible(decline, m.ptr(dialog.addr() + action)?, travel, HostWindowId::from_addr(dialog.addr())))
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let root = lease.root();
    let mut old = BUTTONS.take();
    let mut next = Buttons::new();
    let w = WidgetPass::new(m, valid);
    for dialog in super::open_popup_dialogs(m, idler)? {
        if m.ptr(dialog.addr())? == m.at(super::STARTUP_POPUP_VTABLE) {
            if m.u8(dialog.addr() + super::STARTUP_CLOSED)? != 0 {
                continue;
            }
            let Some(window) = GuiWindow::from_addr(m.ptr(dialog.addr() + STARTUP_WINDOW)?) else { continue };
            if window.dead(m)? {
                continue;
            }
            let host = HostWindowId::from_addr(window.addr());
            if let Some(button) = w.button(host.addr(), c"close_button")? {
                let id = DisplayedObjectId::from_addr(button.0);
                let binding = if let Some(existing) = old.remove(&id).filter(|b| {
                    b.host == host && b.dialog == dialog && b.role == Role::Accept && root.same_context(&b.root) && panels::actions::published(id).is_some()
                }) {
                    existing
                } else {
                    let action = local_actions::register(host, id, move |m, current| {
                        if active()
                            && current.addr() == idler.addr()
                            && super::open_popup_dialogs(m, idler)?.contains(&dialog)
                            && m.ptr(dialog.addr())? == m.at(super::STARTUP_POPUP_VTABLE)
                            && m.ptr(dialog.addr() + STARTUP_WINDOW)? == window.addr()
                        {
                            m.write(dialog.addr() + super::STARTUP_CLOSED, &[1])?;
                            m.write(dialog.addr() + super::STARTUP_DIRTY_SETTINGS, &[0])?;
                            panels::pass::invalidate_projection();
                            return Ok(ApplyOutcome::Rebuild);
                        }
                        Ok(ApplyOutcome::Handled)
                    })
                    .ok_or("startup close capacity")?;
                    Binding { root, dialog, host, role: Role::Accept, _action: action }
                };
                next.insert(id, binding);
            }
            let checkbox = game_string::with_string(m, b"checkbox_dont_show_again", |key| w.call(host.addr(), GuiWindow::FIND_CHECKBOX, &[host.addr(), key]))?;
            if checkbox != 0 && m.ptr(checkbox)? == m.at(eu4_harmony_core_native::objects::gui::classes::TOGGLE) {
                let id = DisplayedObjectId::from_addr(checkbox);
                let binding = if let Some(existing) = old.remove(&id).filter(|b| {
                    b.host == host && b.dialog == dialog && b.role == Role::Decline && root.same_context(&b.root) && panels::actions::published(id).is_some()
                }) {
                    existing
                } else {
                    let action = local_actions::register(host, id, move |m, current| {
                        if active()
                            && current.addr() == idler.addr()
                            && super::open_popup_dialogs(m, idler)?.contains(&dialog)
                            && m.ptr(dialog.addr())? == m.at(super::STARTUP_POPUP_VTABLE)
                            && m.ptr(dialog.addr() + STARTUP_WINDOW)? == window.addr()
                            && m.ptr(checkbox)? == m.at(eu4_harmony_core_native::objects::gui::classes::TOGGLE)
                        {
                            let checked = m.u32(checkbox + TOGGLE_CHECKED)? == 0;
                            m.write(checkbox + TOGGLE_CHECKED, &u32::from(checked).to_le_bytes())?;
                            let pass = WidgetPass::new(m, &active);
                            pass.frame(panels::widgets::FrameTarget::Button(panels::widgets::Button(checkbox)), 1 + i32::from(checked))?;
                            m.write(dialog.addr() + super::STARTUP_DIRTY_SETTINGS, &[0])?;
                            panels::pass::invalidate_projection();
                            return Ok(ApplyOutcome::Rebuild);
                        }
                        Ok(ApplyOutcome::Handled)
                    })
                    .ok_or("startup checkbox capacity")?;
                    Binding { root, dialog, host, role: Role::Decline, _action: action }
                };
                next.insert(id, binding);
            }
            continue;
        }
        if dialog.vslot(m, 0)? != m.at(POPUP_DELETE) && !is_plain_callback_dialog(m, dialog)? && !is_country_or_notice_dialog(m, dialog)? {
            continue;
        }
        let Some(window) = dialog.window(m)? else { continue };
        if window.dead(m)? {
            continue;
        }
        let host = HostWindowId::from_addr(window.addr());
        for (name, decline) in [(c"CenterOK", false), (c"AgreeButton", false), (c"DeclineButton", true)] {
            if !can_dismiss(m, dialog, decline)? {
                continue;
            }
            let Some(button) = w.button(host.addr(), name)? else { continue };
            let id = DisplayedObjectId::from_addr(button.0);
            let role = if decline { Role::Decline } else { Role::Accept };
            let binding = if let Some(existing) = old
                .remove(&id)
                .filter(|b| b.host == host && b.dialog == dialog && b.role == role && root.same_context(&b.root) && panels::actions::published(id).is_some())
            {
                existing
            } else {
                let action = local_actions::register(host, id, move |m, current| {
                    if active()
                        && current.addr() == idler.addr()
                        && super::open_popup_dialogs(m, idler)?.contains(&dialog)
                        && dialog.window(m)? == Some(window)
                        && can_dismiss(m, dialog, decline)?
                    {
                        if !decline && m.ptr(dialog.addr())? == m.at(crate::drawing::gui_queue::TABLE) {
                            crate::drawing::gui_queue::stored::accept_country_message(m, dialog.addr())?;
                        } else {
                            dialog.set_done(m, true)?;
                        }
                        panels::pass::invalidate_projection();
                        return Ok(ApplyOutcome::Rebuild);
                    }
                    Ok(ApplyOutcome::Handled)
                })
                .ok_or("message receiver capacity")?;
                Binding { root, dialog, host, role, _action: action }
            };
            next.insert(id, binding);
        }
        for name in [c"LeftShield", c"RightShield"] {
            let Some(button) = w.button_or_shield(host.addr(), name)? else { continue };
            let id = DisplayedObjectId::from_addr(button.0);
            let binding = if let Some(existing) = old.remove(&id).filter(|b| {
                b.host == host && b.dialog == dialog && b.role == Role::Shield && root.same_context(&b.root) && panels::actions::published(id).is_some()
            }) {
                existing
            } else {
                let btn_addr = button.0;
                let action = local_actions::register(host, id, move |m, current| {
                    if active() && current.addr() == idler.addr() && super::open_popup_dialogs(m, idler)?.contains(&dialog) && dialog.window(m)? == Some(window)
                    {
                        crate::drawing::gui_queue::shields::follow(m, btn_addr)?;
                        return Ok(ApplyOutcome::Rebuild);
                    }
                    Ok(ApplyOutcome::Handled)
                })
                .ok_or("message shield capacity")?;
                Binding { root, dialog, host, role: Role::Shield, _action: action }
            };
            next.insert(id, binding);
        }
        if dialog.vslot(m, 0)? == m.at(POPUP_DELETE) {
            if let Some(button) = w.button(host.addr(), c"Settings")? {
                let id = DisplayedObjectId::from_addr(button.0);
                let binding = if let Some(existing) = old.remove(&id).filter(|b| {
                    b.host == host && b.dialog == dialog && b.role == Role::Settings && root.same_context(&b.root) && panels::actions::published(id).is_some()
                }) {
                    existing
                } else {
                    let action = local_actions::register(host, id, move |m, current| {
                        if active()
                            && current.addr() == idler.addr()
                            && super::open_popup_dialogs(m, idler)?.contains(&dialog)
                            && dialog.window(m)? == Some(window)
                            && dialog.vslot(m, 0)? == m.at(POPUP_DELETE)
                            && !dialog.done(m)?
                        {
                            let handler = m.ptr(dialog.addr() + MESSAGE_HANDLER)?;
                            if handler != 0 {
                                OPEN_MESSAGE_SETTINGS.call(m, [handler, dialog.addr() + EMBEDDED_MESSAGE])?;
                                panels::pass::invalidate_projection();
                                return Ok(ApplyOutcome::Rebuild);
                            }
                        }
                        Ok(ApplyOutcome::Handled)
                    })
                    .ok_or("message settings capacity")?;
                    Binding { root, dialog, host, role: Role::Settings, _action: action }
                };
                next.insert(id, binding);
            }
        }
    }
    w.check()?;
    BUTTONS.set(next);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_stopping_relations_closes_the_window_and_uses_the_other_tag_as_actor() {
        let id = ProvinceId::new(183).unwrap();
        let read = |key: &[u8], detail: &[u8]| classify(key, detail, Tag(1), Tag(2), Some(id));
        let stop = read(b"STOPIMPROVERELATIONSMAXOPINIONUS", b"trade_tech");
        assert_eq!(stop, GoTo::Stop { actor: Tag(2), target: Tag(1) });
        assert!(!stop.keep_open());
        for (action, expected) in [
            (read(b"MERCHANT_ARRIVED", b""), Request::Merchant { province: id, page: None }),
            (read(b"MERCHANT_ARRIVED", b"trade_tech"), Request::Merchant { province: id, page: Some(0) }),
            (read(b"BUILDING_DONE", b""), Request::Building(id)),
            (read(b"STABDROP", b"land_tech"), Request::Country(11)),
            (read(b"STABDROP", b""), Request::Country(10)),
            (read(b"EMPEROR", b""), Request::Empire),
            (read(b"CARDINALDEATH", b""), Request::Papacy),
        ] {
            assert_eq!(action, GoTo::Travel(expected));
            assert!(action.keep_open());
        }
        assert_eq!(read(b"OTHER", b""), GoTo::None);
        assert!(GoTo::None.keep_open());
        assert_eq!(classify(b"BUILDING_DONE", b"", Tag(1), Tag(2), None), GoTo::None);
    }

    #[test]
    fn navigation_and_decision_buttons_are_never_plain_dismissals() {
        assert!(plain(false, 0, 1));
        assert!(plain(true, 0, 0));
        assert!(!plain(true, 0, 1));
        for decline in [false, true] {
            assert!(!plain(decline, 1, 0));
        }
    }
}
