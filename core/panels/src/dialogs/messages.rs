//! Only dismiss a plain notification locally. A bound decision may own an
//! unrelated command, even if its visible labels are identical.
use super::*;
use crate::publication::{IntentSerial, OrderedCommand};
use eu4_harmony_core_domain::{
    Tag,
    {
        dialogs::goto::{Navigation, Request},
        ProvinceId,
    },
};
use eu4_harmony_core_native::{
    game_string,
    objects::{
        camera::functions::LOOK_AT_POSITION,
        gui::{checkbox, classes},
    },
    points::GameFunction,
};
use panels::{
    actions::ApplyOutcome,
    widgets::{Button, FrameTarget},
};
use std::collections::VecDeque;

pub(super) const POPUP_DELETE: usize = 0x8c22a0;
const PLAIN_DIALOG_DELETE: usize = 0x10a05b0;
const STARTUP_WINDOW: usize = 0x10;
pub const AGREE_METHOD: usize = 0x8cc310;
const DECLINE_METHOD: usize = 0x838b20;
const AGREE_ACTION: usize = 0x170;
const DECLINE_ACTION: usize = 0x1b0;
const MESSAGE_ACTION: usize = 0x300;
pub const LOCATION: usize = 0x48;
pub const SENDER: usize = 0x28;
pub const OTHER: usize = 0x30;

pub const SETTINGS: usize = 8;
pub const KEY: usize = 0x38;
pub const DETAIL: usize = 0x60;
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
pub enum GoTo {
    Stop { actor: Tag, target: Tag },
    Travel(Request),
    None,
}

impl GoTo {
    // The caller closes the window only on a false return.
    pub fn keep_open(self) -> bool {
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

pub fn classify(key: &[u8], detail: &[u8], sender: Tag, other: Tag, province: Option<ProvinceId>) -> GoTo {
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

fn goto(m: &Memory, idler: usize, message: usize) -> Result<bool> {
    if message == 0 || idler == 0 || idler != panels::gui_idler_addr() {
        return Ok(true);
    }
    panels::clear_map_views(m, idler)?;
    crate::host().dismiss(m, idler)?;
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
        let result = if crate::host().recording_effects() {
            crate::host().simulation_goto(&m, ctx.rdx)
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

pub fn navigate(m: &Memory, idler: usize, root: PublicationRoot, action: Navigation) -> Result<()> {
    match action {
        Navigation::Camera { select, position } => {
            if let Some(province) = select {
                crate::host().select_map_province(root, province);
            }
            LOOK_AT_POSITION.call(m, [idler, position.x as usize, position.y as usize])?;
        }
        Navigation::Window(window) => panels::mechanics::toggle(m, idler, window)?,
        Navigation::Open { trade, page } => {
            if let Some(id) = trade {
                crate::host().open_trade(m, idler, id).map_err(|e| format!("trade node unavailable: {e:?}"))?;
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
    crate::host().bump_gui_reuse_epoch();
    Ok(())
}

// Follow each published destination in request order.
pub(crate) fn replay(m: &Memory, idler: usize) {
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
    CloseStartup,
    ToggleStartup,
    Dismiss { decline: bool },
    Travel,
    Shield,
    Settings,
}

const ICON_ROW_WINDOW: usize = 0x40;

fn owns_live_icon_button(m: &Memory, hit: usize) -> bool {
    if hit == 0 {
        return false;
    }
    let Some(idler) = InGameIdler::from_addr(panels::gui_idler_addr()) else { return false };
    let Ok(icons) = idler.message_windows().read(m, 1024) else { return false };
    for icon in icons {
        if icon.closing(m).unwrap_or(true) {
            continue;
        }
        let Ok(row_win) = m.ptr(icon.addr() + ICON_ROW_WINDOW) else { continue };
        if row_win == 0 || m.u8(row_win + GuiWindow::DEAD) != Ok(0) {
            continue;
        }
        if panels::find_button_direct(m, row_win, c"background") == Ok(hit) {
            return true;
        }
    }
    false
}

pub(crate) fn owns_icon_button(hit: usize) -> bool {
    hit != 0 && eu4_harmony_core_native::memory::memory().is_some_and(|m| owns_live_icon_button(m, hit))
}

type Displays = BTreeMap<DisplayedObjectId, HostReconciler<Role>>;
thread_local! {
    static DISPLAYS: RefCell<Displays> = const { RefCell::new(BTreeMap::new()) };
}
pub(super) fn reset() {
    TRAVEL.reset();
    PENDING.take();
    DISPLAYS.take();
}

fn plain(decline: bool, decision: usize, travel: usize) -> bool {
    decision == 0 && (!decline || travel == 0)
}

pub fn dismissible(decline: bool, decision: usize, travel: usize, window: HostWindowId) -> bool {
    plain(decline, decision, travel) && (!decline || !crate::host().window_has_action(window))
}
fn is_plain_callback_dialog(m: &Memory, dialog: GuiDialog) -> Result<bool> {
    let vt = m.ptr(dialog.addr())?;
    Ok(dialog.vslot(m, 0)? == m.at(PLAIN_DIALOG_DELETE)
        && dialog.vslot(m, super::DIALOG_UPDATE_SLOT)? == m.at(super::incoming::DIALOG_UPDATE)
        && !super::is_unmanaged_world_diplomacy_dialog(m, dialog)
        && crate::host().hosted_dialog(dialog.addr()).is_none()
        && !super::outgoing::is_managed_dialog(m, dialog)
        && !super::customize::is_managed_dialog(dialog)
        && !panels::map_prompts::is_managed_dialog(m, dialog)
        && vt != m.at(super::loans::BANK)
        && vt != m.at(super::loans::COUNTRY))
}

fn is_country_or_notice_dialog(m: &Memory, dialog: GuiDialog) -> Result<bool> {
    let vt = m.ptr(dialog.addr())?;
    Ok((vt == m.at(crate::layout::TABLE) || vt == m.at(crate::layout::NOTICE_TABLE))
        && dialog.vslot(m, super::DIALOG_UPDATE_SLOT)? == m.at(super::incoming::DIALOG_UPDATE)
        && !panels::map_prompts::is_managed_dialog(m, dialog))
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

pub(super) fn can_travel(m: &Memory, dialog: GuiDialog) -> Result<bool> {
    if super::is_non_dialog_popup(m, dialog)? || dialog.done(m)? || dialog.vslot(m, 0)? != m.at(POPUP_DELETE) {
        return Ok(false);
    }
    let host = HostWindowId::from_addr(dialog.addr());
    Ok(crate::host().window_has_action(host) || m.ptr(dialog.addr() + MESSAGE_ACTION)? != 0)
}

impl Role {
    fn apply(self, m: &Memory, dialog: GuiDialog, window: GuiWindow, sender: DisplayedObjectId) -> Result<ApplyOutcome> {
        match self {
            Self::CloseStartup | Self::ToggleStartup => {
                if m.ptr(dialog.addr())? != m.at(super::STARTUP_POPUP_VTABLE) || m.ptr(dialog.addr() + STARTUP_WINDOW)? != window.addr() {
                    return Ok(ApplyOutcome::Handled);
                }
                if self == Self::CloseStartup {
                    m.write(dialog.addr() + super::STARTUP_CLOSED, &[1])?;
                } else {
                    if m.ptr(sender.addr())? != m.at(classes::TOGGLE) {
                        return Ok(ApplyOutcome::Handled);
                    }
                    let checked = m.u32(sender.addr() + checkbox::FRAME)? == 0;
                    m.write(sender.addr() + checkbox::FRAME, &u32::from(checked).to_le_bytes())?;
                    WidgetPass::new(m, &active).frame(FrameTarget::Button(Button(sender.addr())), 1 + i32::from(checked))?;
                }
                m.write(dialog.addr() + super::STARTUP_DIRTY_SETTINGS, &[0])?;
            }
            _ if dialog.window(m)? != Some(window) => return Ok(ApplyOutcome::Handled),
            Self::Dismiss { decline } => {
                if !can_dismiss(m, dialog, decline)? {
                    return Ok(ApplyOutcome::Handled);
                }
                if !decline && m.ptr(dialog.addr())? == m.at(crate::layout::TABLE) {
                    crate::host().accept_country_message(m, dialog.addr())?;
                } else {
                    dialog.set_done(m, true)?;
                }
            }
            Self::Travel => {
                if !can_travel(m, dialog)? {
                    return Ok(ApplyOutcome::Handled);
                }
                let host = HostWindowId::from_addr(dialog.addr());
                if !crate::host().trigger_window_action(host)
                    && m.ptr(dialog.addr() + MESSAGE_ACTION)? != 0
                    && !goto(m, panels::gui_idler_addr(), dialog.addr() + EMBEDDED_MESSAGE)?
                {
                    dialog.set_done(m, true)?;
                }
            }
            Self::Shield => {
                crate::host().follow_shield(m, sender.addr())?;
                return Ok(ApplyOutcome::Rebuild);
            }
            Self::Settings => {
                if dialog.vslot(m, 0)? != m.at(POPUP_DELETE) || dialog.done(m)? {
                    return Ok(ApplyOutcome::Handled);
                }
                let handler = m.ptr(dialog.addr() + MESSAGE_HANDLER)?;
                if handler == 0 {
                    return Ok(ApplyOutcome::Handled);
                }
                OPEN_MESSAGE_SETTINGS.call(m, [handler, dialog.addr() + EMBEDDED_MESSAGE])?;
            }
        }
        panels::pass::invalidate_projection();
        Ok(ApplyOutcome::Rebuild)
    }
}

impl Scope<'_, '_, Role> {
    fn startup_controls(&mut self) -> Result<()> {
        self.button(ButtonNode::new(c"close_button", Click::Bound(Role::CloseStartup), TipSpec::Empty))?;
        // Read the native toggle without rewriting its check mark during projection.
        let name = c"checkbox_dont_show_again";
        let w = self.widgets();
        let window = self.window().addr();
        let at = game_string::with_string(w.m, name.to_bytes(), |key| w.call(window, GuiWindow::FIND_CHECKBOX, &[window, key]))?;
        if at != 0 && w.m.ptr(at)? == w.m.at(classes::TOGGLE) {
            self.button_at(Button(at), ButtonNode::new(name, Click::Bound(Role::ToggleStartup), TipSpec::Empty), |_, _| Ok(()))?;
        }
        Ok(())
    }

    fn message_controls(&mut self, dialog: GuiDialog) -> Result<()> {
        for (name, decline) in [(c"CenterOK", false), (c"AgreeButton", false), (c"DeclineButton", true)] {
            if can_dismiss(self.memory(), dialog, decline)? {
                self.button(ButtonNode::new(name, Click::Bound(Role::Dismiss { decline }), TipSpec::Empty))?;
            } else if decline && can_travel(self.memory(), dialog)? {
                self.button(ButtonNode::new(name, Click::Bound(Role::Travel), TipSpec::Empty))?;
            }
        }
        for name in [c"LeftShield", c"RightShield"] {
            let mut node = ButtonNode::new(name, Click::Bound(Role::Shield), TipSpec::Empty);
            node.lookup = Lookup::ButtonOrShield;
            self.button(node)?;
        }
        if dialog.vslot(self.memory(), 0)? == self.memory().at(POPUP_DELETE) {
            self.button(ButtonNode::new(c"Settings", Click::Bound(Role::Settings), TipSpec::Empty))?;
        }
        Ok(())
    }
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let root = lease.root();
    let mut old = DISPLAYS.take();
    let mut next = Displays::new();
    let w = WidgetPass::new(m, valid);
    for dialog in super::open_popup_dialogs(m, idler)? {
        let startup = m.ptr(dialog.addr())? == m.at(super::STARTUP_POPUP_VTABLE);
        let window = if startup {
            if m.u8(dialog.addr() + super::STARTUP_CLOSED)? != 0 {
                continue;
            }
            GuiWindow::from_addr(m.ptr(dialog.addr() + STARTUP_WINDOW)?)
        } else {
            if dialog.vslot(m, 0)? != m.at(POPUP_DELETE) && !is_plain_callback_dialog(m, dialog)? && !is_country_or_notice_dialog(m, dialog)? {
                continue;
            }
            dialog.window(m)?
        };
        let Some(window) = window else { continue };
        if window.dead(m)? {
            continue;
        }
        let host = HostWindowId::from_addr(window.addr());
        let id = DisplayedObjectId::from_addr(dialog.addr());
        let mut canvas = old.remove(&id).filter(|c| c.owner().is_some_and(|(h, r)| h == host && r.same_context(&root))).unwrap_or_default();
        canvas.attach(m, host, root);
        let mut view = canvas.begin_pass(&w, IdlerId::from_addr(idler.addr()))?;
        if startup {
            view.startup_controls()?;
        } else {
            view.message_controls(dialog)?;
        }
        w.check()?;
        canvas.commit_bindings(|button, role| {
            let sender = button.id;
            button.local(move |m, current| {
                if !active() || current.addr() != idler.addr() || !super::open_popup_dialogs(m, idler)?.contains(&dialog) {
                    return Ok(ApplyOutcome::Handled);
                }
                role.apply(m, dialog, window, sender)
            })
        })?;
        next.insert(id, canvas);
    }
    w.check()?;
    DISPLAYS.set(next);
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

    #[test]
    fn managed_customization_and_map_confirmation_dialogs_are_never_plain_dismissals() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let vt = Object::new(0x80)
            .u64(0, m.at(PLAIN_DIALOG_DELETE) as u64)
            .u64(super::DIALOG_UPDATE_SLOT, m.at(super::incoming::DIALOG_UPDATE) as u64)
            .u64(GuiDialog::ACCEPT, m.at(AGREE_METHOD) as u64)
            .u64(GuiDialog::DECLINE, m.at(DECLINE_METHOD) as u64);
        let raw = Object::new(panels::map_prompts::SIZE).u64(0, vt.at() as u64);
        let dialog = GuiDialog::from_addr(raw.at()).unwrap();
        assert_eq!(can_dismiss(m, dialog, false), Ok(true));
        assert_eq!(can_dismiss(m, dialog, true), Ok(true));

        let storage = raw.at() + 0x138;
        raw.set(0x138 + 0x38, &storage.to_le_bytes());
        panels::map_prompts::track_agree(storage);
        assert_eq!(can_dismiss(m, dialog, false), Ok(false));
        assert_eq!(can_dismiss(m, dialog, true), Ok(false));
        panels::map_prompts::forget_agree(storage);
        raw.set(0x138 + 0x38, &0usize.to_le_bytes());
        assert_eq!(can_dismiss(m, dialog, true), Ok(true));

        super::customize::store_test_dialog(dialog);
        assert_eq!(can_dismiss(m, dialog, false), Ok(false));
        assert_eq!(can_dismiss(m, dialog, true), Ok(false));
        super::customize::reset();
        assert_eq!(can_dismiss(m, dialog, false), Ok(true));

        let popup_vt = Object::new(0x80)
            .u64(0, m.at(POPUP_DELETE) as u64)
            .u64(GuiDialog::ACCEPT, m.at(AGREE_METHOD) as u64)
            .u64(GuiDialog::DECLINE, m.at(DECLINE_METHOD) as u64);
        let popup_raw = Object::new(MESSAGE_ACTION + 8).u64(0, popup_vt.at() as u64);
        let popup = GuiDialog::from_addr(popup_raw.at()).unwrap();
        assert_eq!(can_dismiss(m, popup, true), Ok(true));
        assert_eq!(can_travel(m, popup), Ok(false));
        popup_raw.set(MESSAGE_ACTION, &1usize.to_le_bytes());
        assert_eq!(can_dismiss(m, popup, true), Ok(false));
        assert_eq!(can_travel(m, popup), Ok(true));
    }
}
