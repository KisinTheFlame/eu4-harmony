//! Icon flashing is local. The simulation owns the dates and outstanding
//! actions, including expired ones until the decline reaches the session.
use super::*;
use crate::drawing::publication::OrderedCommand;
use eu4_harmony_core_native::objects::{MessageIcon, World};

use eu4_harmony_core_world::domain::dialogs::{Decision, Rule};
const ALLIANCE: usize = 0x1067e30;
const MARRIAGE: usize = 0x1068330;
const RESTRICTED: usize = 0x1069390;
const ACTION: usize = 0x1069f30;
const OBJECT: usize = 0x1077110;
const PEACE: usize = 0x106f680;
const GET_SESSION: usize = 0x1066a70;
const RESTORE: usize = 0x1066ab3;
const GET_DATE: usize = 0x1066b3d;
const CHECKED: usize = 0x1066b57;

pub(super) fn rule(m: &Memory, dialog: GuiDialog) -> Result<Rule> {
    let at = dialog.vslot(m, GuiDialog::VALID)?;
    Ok([
        (ALLIANCE, Rule::Alliance),
        (MARRIAGE, Rule::Marriage),
        (RESTRICTED, Rule::Restricted),
        (ACTION, Rule::Action),
        (OBJECT, Rule::Object),
        (PEACE, Rule::Peace),
    ]
    .into_iter()
    .find_map(|(rva, rule)| (at == m.at(rva)).then_some(rule))
    .unwrap_or(Rule::Ordinary))
}

fn open(m: &Memory, at: usize) -> bool {
    GuiDialog::from_addr(at).is_some_and(|dialog| dialog.done(m) == Ok(false))
}

macro_rules! validity {
    ($name:ident) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original}
            ctx.rax=usize::from(open(&eu4_harmony_core_native::hooked_memory(),ctx.rcx));
            Replace::Return
        }}
    };
}
validity!(CHECK_ALLIANCE);
validity!(CHECK_MARRIAGE);
validity!(CHECK_RESTRICTED);
validity!(CHECK_ACTION);
validity!(CHECK_OBJECT);
validity!(CHECK_PEACE);

mid_hook! {VALID(ctx)->Native=GET_DATE,Done=CHECKED=>{
    let m=&eu4_harmony_core_native::hooked_memory();
    if !active(){
        ctx.rax=World::current(m).ok().flatten().map_or(0,|w|w.addr());
        return Exit::Native
    }
    ctx.rax=usize::from(open(m,ctx.rbx));
    Exit::Done
}}

fn published(lease: &PublicationLease<'_>, key: OfferId) -> Option<Decision> {
    let ResolvedDemand::Dialogs(data) = OFFERS.read(&(), lease)? else { return None };
    let Snapshot::Offers(rows) = data.as_ref() else { return None };
    rows.iter().find(|row| row.key == key).map(|row| row.decision)
}

// Shortcuts and dialog-owned signals can bypass the displayed buttons.
fn reply(m: &Memory, at: usize, accept: bool) -> Result<()> {
    let Some(dialog) = GuiDialog::from_addr(at) else { return Ok(()) };
    let Some(key) = super::offer(m, dialog)? else { return Ok(()) };
    let Some(root) = panels::with_active_lease(|lease| (published(lease, key) == Some(Decision::Open)).then(|| lease.root())).flatten() else { return Ok(()) };
    let command = DomainCommand::Dialogs(Command::Answer { offer: key, accept, automatic: false });
    panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(key.to), command }]).map_err(|e| format!("offer reply refused: {e:?}"))?;
    dialog.set_done(m, true)?;
    panels::pass::invalidate_projection();
    Ok(())
}

mid_hook! {ACCEPT(ctx)->Native=GET_SESSION,Done=RESTORE=>{
    let m=&eu4_harmony_core_native::hooked_memory();
    if !active(){
        ctx.rcx=m.ptr(ctx.rcx+0x10).unwrap_or_default();
        ctx.rax=m.ptr(ctx.rcx).unwrap_or_default();
        return Exit::Native
    }
    // Only the dialog copy has been marked. The common epilogue restores it.
    if let Err(e)=reply(m,ctx.rdi,true){log_once!("drawing: cannot accept offer: {e}");}
    Exit::Done
}}

replace_hook! {DECLINE(ctx)=>{
    if !active(){return Replace::Original}
    if let Err(e)=reply(&eu4_harmony_core_native::hooked_memory(),ctx.rcx,false){log_once!("drawing: cannot decline offer: {e}");}
    ctx.rax=0;
    Replace::Return
}}

replace_hook! {REFUSE(ctx)=>{
    if !active(){return Replace::Original}
    if let Err(e)=reply(&eu4_harmony_core_native::hooked_memory(),ctx.rcx,false){log_once!("drawing: cannot refuse the offer: {e}");}
    ctx.rax=0;
    Replace::Return
}}

const FLASH_ENABLED: usize = 0x141;
const FLASH_FROM: usize = 0x44;
const FLASH_END: usize = 0x48;
const DATE_LOAD: usize = 0x1080614;
const CHECK_FLASH: usize = 0x108061a;
const FLASH: usize = 0x1080632;
const KEEP: usize = 0x1080725;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x1066b80, "48 89 5c 24 18 55 56 57 48 83 ec 30 48 8b f9", "direct offer refusal", &REFUSE),
        Point::replace_hook(ALLIANCE, "48 83 ec 28 4c 8b 91 38 02 00 00 4c 8b d9", "alliance check", &CHECK_ALLIANCE),
        Point::replace_hook(MARRIAGE, "48 83 ec 28 4c 8b 91 38 02 00 00 4c 8b d9", "marriage check", &CHECK_MARRIAGE),
        Point::replace_hook(RESTRICTED, "40 53 48 83 ec 20 48 8b 81 38 02 00 00 48 8b d9", "recipient check", &CHECK_RESTRICTED),
        Point::replace_hook(ACTION, "40 53 48 83 ec 20 48 8b d9 45 33 c0 48 8b 89 38 02 00 00", "action check", &CHECK_ACTION),
        Point::replace_hook(OBJECT, "40 53 48 83 ec 20 48 8b 99 38 02 00 00 4c 8b d9", "offer object check", &CHECK_OBJECT),
        Point::replace_hook(PEACE, "48 89 5c 24 18 55 56 57 48 83 ec 30 48 8b e9", "peace offer check", &CHECK_PEACE),
        Point::mid_hook(0x1066b36, "48 8b 05 3b 93 2d 01", "published expiration", &VALID),
        Point::keep(GET_DATE, "8b 90 d0 1d 00 00", "native expiration").uses(&[World::DATE]),
        Point::keep(CHECKED, "48 83 c4 20 5b c3", "finish the answer check"),
        Point::mid_hook(0x1066a69, "48 8b 49 10 48 8b 01", "answer through the published offer", &ACCEPT),
        Point::keep(GET_SESSION, "ff 90 80 00 00 00", "native answer session"),
        Point::keep(RESTORE, "89 6e 34 48 8b 5c 24 60", "restore the state on the dialog copy"),
        Point::replace_hook(0x1066ad0, "40 53 48 83 ec 20 48 8b 01 48 8b d9 ff 90 98 00 00 00", "decline through the published offer", &DECLINE),
        Point::keep(0x1080606, "80 b9 41 01 00 00 00", "enable offer icon flashing").uses(&[FLASH_ENABLED]),
        Point::mid_hook(0x108060d, "48 8b 05 64 f8 2b 01", "offer icon published date", &DATE),
        Point::keep(DATE_LOAD, "8b 80 d0 1d 00 00", "icon native date").uses(&[World::DATE]),
        Point::keep(CHECK_FLASH, "0f 84 0d 01 00 00", "other messages use the displayed date"),
        Point::keep(0x1080620, "3b 41 44 0f 8e 04 01 00 00 3b 41 48", "offer icon flashing interval").uses(&[FLASH_FROM, FLASH_END]),
        Point::keep(FLASH, "f2 0f 58 89 48 01 00 00", "advance offer icon animation"),
        Point::keep(KEEP, "b0 01 48 83 c4 30 5b c3", "keep offer icon"),
        Point::replace_hook(0x10a08d0, "40 53 48 83 ec 20 f3 0f 10 89 10 01 00 00", "published offer lifetime", &UPDATE),
    ]
}

fn flashing(m: &Memory, icon: MessageIcon, today: i32) -> Result<bool> {
    Ok(m.u8(icon.addr() + FLASH_ENABLED)? != 0 && today > m.i32(icon.addr() + FLASH_FROM)? && today < m.i32(icon.addr() + FLASH_END)?)
}

mid_hook! {
    DATE(ctx)->Native=DATE_LOAD,Other=CHECK_FLASH,Flash=FLASH,Keep=KEEP=>{
        if !panels::uses_ordered_inputs(){
            ctx.rax=World::current(&eu4_harmony_core_native::hooked_memory()).ok().flatten().map_or(0,|w|w.addr());
            return Exit::Native;
        }
        let Some(today)=panels::with_active_lease(|lease|lease.publication().time().date.raw()) else{return Exit::Keep;};
        let m=&eu4_harmony_core_native::hooked_memory();
        let Some(icon)=MessageIcon::from_addr(ctx.rcx) else{return Exit::Keep};
        let Some(dialog)=icon.dialog(m).ok().flatten() else{return Exit::Keep};
        if dialog.vslot(m,GuiDialog::ACCEPT)!=Ok(m.at(functions::ACTION_DIALOG_ACCEPT)){
            ctx.rax=today as u32 as usize;
            return Exit::Other;
        }
        if dialog.done(m)!=Ok(false){
            let _=icon.set_done(m,true);
            return Exit::Keep;
        }
        if flashing(m,icon,today)==Ok(true){
            return Exit::Flash;
        }
        Exit::Keep
    }
}

replace_hook! {UPDATE(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original;}
    let m=&eu4_harmony_core_native::hooked_memory();
    let Some(dialog)=GuiDialog::from_addr(ctx.rcx) else{return Replace::Original;};
    if dialog.vslot(m,GuiDialog::ACCEPT)!=Ok(m.at(functions::ACTION_DIALOG_ACCEPT)){return Replace::Original;}
    ctx.rax=usize::from(dialog.done(m)==Ok(false));
    Replace::Return
}}

#[derive(PartialEq, Eq, Debug)]
enum State {
    Pending,
    Ready,
    Automatic(bool),
    Close,
}
fn state(expired: Option<Decision>, resolved: bool, flashing: bool) -> State {
    match expired {
        Some(Decision::Open) => State::Ready,
        Some(Decision::Expired) if flashing => State::Pending,
        Some(Decision::Expired) => State::Automatic(false),
        Some(Decision::Automatic(accept)) => State::Automatic(accept),
        Some(Decision::Close) => State::Close,
        None if resolved => State::Close,
        None => State::Pending,
    }
}

pub(super) fn ready(m: &Memory, dialog: GuiDialog, icon: Option<MessageIcon>, key: OfferId, lease: &PublicationLease<'_>) -> Result<bool> {
    let rows = match OFFERS.read(&(), lease) {
        Some(ResolvedDemand::Dialogs(data)) => match data.as_ref() {
            Snapshot::Offers(rows) => Some(rows),
            _ => None,
        },
        _ => None,
    };
    let expired = rows.and_then(|rows| rows.iter().find(|r| r.key == key)).map(|r| r.decision);
    let today = lease.publication().time().date.raw();
    let flashing = icon.map(|i| flashing(m, i, today)).transpose()?.unwrap_or(false);
    let decision = state(expired, rows.is_some() && today >= key.made, flashing);
    if let State::Automatic(accept) = decision {
        let command = DomainCommand::Dialogs(Command::Answer { offer: key, accept, automatic: true });
        panels::map_prompts::submit(lease.root(), [OrderedCommand::Domain { actor: Some(key.to), command }])
            .map_err(|e| format!("automatic reply refused: {e:?}"))?;
    }
    if matches!(decision, State::Automatic(_) | State::Close) {
        dialog.set_done(m, true)?;
        if let Some(icon) = icon {
            icon.set_done(m, true)?;
        }
    }
    Ok(decision == State::Ready)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wait_for_the_offer_list_and_keep_flashing_until_checked() {
        assert_eq!(state(None, false, false), State::Pending);
        assert_eq!(state(None, true, false), State::Close);
        assert_eq!(state(Some(Decision::Open), true, true), State::Ready);
        assert_eq!(state(Some(Decision::Expired), true, true), State::Pending);
        assert_eq!(state(Some(Decision::Expired), true, false), State::Automatic(false));
        assert_eq!(state(Some(Decision::Automatic(true)), true, true), State::Automatic(true));
        assert_eq!(state(Some(Decision::Close), true, true), State::Close);
    }
}
