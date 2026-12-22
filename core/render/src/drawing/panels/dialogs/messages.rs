//! Only dismiss a plain notification locally. A bound decision may own an
//! unrelated command, even if its visible labels are identical.
use super::*;
use eu4_harmony_core_native::objects::{camera::functions::LOOK_AT_PROVINCE, Map};
use eu4_harmony_core_world::{
    domain::{ProvinceId, ProvinceVisibility},
    Tag, MAX_PROVINCES,
};
use panels::{
    actions::ApplyOutcome,
    local_actions::{self, PublishedLocalAction},
};

const POPUP_DELETE: usize = 0x8c22a0;
const AGREE_METHOD: usize = 0x8cc310;
const DECLINE_METHOD: usize = 0x838b20;
const AGREE_ACTION: usize = 0x170;
const DECLINE_ACTION: usize = 0x1b0;
const MESSAGE_ACTION: usize = 0x300;
const LOCATION: usize = 0x48;
const SENDER: usize = 0x28;
const OTHER: usize = 0x30;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(POPUP_DELETE, "48 89 5c 24 08 57 48 83 ec 20 8b da", "message dialog destructor"),
        Point::keep(AGREE_METHOD, "40 53 48 83 ec 20 48 8b d9 48 8b 89 70 01 00 00", "message agreement action").uses(&[AGREE_ACTION]),
        Point::keep(DECLINE_METHOD, "40 53 48 83 ec 20 48 8b d9 48 8b 89 b0 01 00 00", "message decline action").uses(&[DECLINE_ACTION]),
        Point::keep(0x8cc349, "48 8b 89 00 03 00 00", "message navigation action").uses(&[MESSAGE_ACTION]),
        Point::keep(0x83027c, "49 8b 56 48", "message province").uses(&[LOCATION]),
        Point::keep(0x8301e5, "49 8b 56 28 45 33 c0 49 8b 4e 30", "message country tags").uses(&[SENDER, OTHER]),
        Point::replace_hook(0x830150, "48 89 5c 24 18 56 57 41 56 48 83 ec 20 4c 8b f2 48 8b f1", "message camera action", &GOTO),
    ]
}

fn destination(m: &Memory, message: usize, lease: &PublicationLease<'_>) -> Result<Option<ProvinceId>> {
    let location = m.ptr(message + LOCATION)?;
    if location != 0 {
        return rename::province(m, location);
    }
    for offset in [SENDER, OTHER] {
        let tag = Tag(m.u64(message + offset)?);
        if let Some(country) = lease.countries().find_by_tag(tag) {
            return Ok(country.capital);
        }
    }
    Ok(None)
}

fn goto(m: &Memory, idler: usize, message: usize) -> Result<()> {
    if message == 0 || idler == 0 || idler != panels::gui_idler_addr() {
        return Ok(());
    }
    let Some(id) = panels::with_active_lease(|lease| -> Result<Option<ProvinceId>> {
        Ok(destination(m, message, lease)?.filter(|&id| lease.provinces().get(id).is_some_and(|p| p.visibility != ProvinceVisibility::TerraIncognita)))
    })
    .transpose()?
    .flatten() else {
        return Ok(());
    };
    if let Some(map) = Map::current(m)? {
        if let Some(p) = map.provinces().get(m, id.get() as usize, MAX_PROVINCES + 1)? {
            LOOK_AT_PROVINCE.call(m, [idler, p.addr()])?;
        }
    }
    Ok(())
}

replace_hook! {GOTO(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original;}
    if panels::on_gui_thread(){
        if let Err(e)=goto(&eu4_harmony_core_native::hooked_memory(),ctx.rcx,ctx.rdx){log_once!("drawing: message destination unavailable: {e}");}
    }
    ctx.rax=1;
    Replace::Return
}}

struct Binding {
    root: PublicationRoot,
    dialog: GuiDialog,
    host: HostWindowId,
    decline: bool,
    _action: PublishedLocalAction,
}
type Buttons = BTreeMap<DisplayedObjectId, Binding>;
thread_local! {static BUTTONS:RefCell<Buttons>=const{RefCell::new(BTreeMap::new())};}
pub(super) fn reset() {
    BUTTONS.take();
}

fn plain(decline: bool, decision: usize, travel: usize) -> bool {
    decision == 0 && (!decline || travel == 0)
}

fn can_dismiss(m: &Memory, dialog: GuiDialog, decline: bool) -> Result<bool> {
    if dialog.done(m)? || dialog.vslot(m, 0)? != m.at(POPUP_DELETE) {
        return Ok(false);
    }
    let (method_offset, method, action) =
        if decline { (GuiDialog::DECLINE, DECLINE_METHOD, DECLINE_ACTION) } else { (GuiDialog::ACCEPT, AGREE_METHOD, AGREE_ACTION) };
    Ok(dialog.vslot(m, method_offset)? == m.at(method) && plain(decline, m.ptr(dialog.addr() + action)?, m.ptr(dialog.addr() + MESSAGE_ACTION)?))
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let root = lease.root();
    let mut old = BUTTONS.take();
    let mut next = Buttons::new();
    let w = WidgetPass::new(m, valid);
    for dialog in idler.open_dialogs().read(m, 1024)? {
        if dialog.vslot(m, 0)? != m.at(POPUP_DELETE) {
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
            let binding = if let Some(existing) = old.remove(&id).filter(|b| {
                b.host == host && b.dialog == dialog && b.decline == decline && root.same_context(&b.root) && panels::actions::published(id).is_some()
            }) {
                existing
            } else {
                let action = local_actions::register(host, id, move |m, current| {
                    if active()
                        && current.addr() == idler.addr()
                        && idler.open_dialogs().read(m, 1024)?.contains(&dialog)
                        && dialog.window(m)? == Some(window)
                        && can_dismiss(m, dialog, decline)?
                    {
                        dialog.set_done(m, true)?;
                        panels::pass::invalidate_projection();
                        return Ok(ApplyOutcome::Rebuild);
                    }
                    Ok(ApplyOutcome::Handled)
                })
                .ok_or("message receiver capacity")?;
                Binding { root, dialog, host, decline, _action: action }
            };
            next.insert(id, binding);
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
    fn navigation_and_decision_buttons_are_never_plain_dismissals() {
        assert!(plain(false, 0, 1));
        assert!(plain(true, 0, 0));
        assert!(!plain(true, 0, 1));
        for decline in [false, true] {
            assert!(!plain(decline, 1, 0));
        }
    }
}
