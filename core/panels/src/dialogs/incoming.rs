//! Icon flashing is local. The simulation owns the dates and outstanding
//! actions, including expired ones until the decline reaches the session.
use super::*;
use crate::publication::OrderedCommand;
use eu4_harmony_core_native::objects::{MessageIcon, World};

use eu4_harmony_core_domain::dialogs::{Decision, Offer, Rule};
use eu4_harmony_core_native::{game_string, hooked_memory, points::GameFunction};
const ALLIANCE: usize = 0x1067e30;
const MARRIAGE: usize = 0x1068330;
const RESTRICTED: usize = 0x1069390;
const ACTION: usize = 0x1069f30;
const OBJECT: usize = 0x1077110;
const PEACE: usize = 0x106f680;
const SUCCESSION_ACCEPT: usize = 0x106fc70;
pub(super) const DIALOG_UPDATE: usize = 0x10a08d0;
const BASE_UPDATE: GameFunction<1> = GameFunction::at(0x1066900);

pub(super) fn rule(m: &Memory, dialog: GuiDialog) -> Result<Rule> {
    if m.ptr(dialog.addr())? == m.at(crate::layout::TRIBUTE) {
        return Ok(Rule::Tribute);
    }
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

/// Shortcuts use the same decision as the controls. Disabled answers
/// must have no published receiver, including during a pending demand.
pub(super) fn answers(view: &mut Scope<Command>, choice: HostedDialog, ready: bool, blocked: bool) -> Result<()> {
    for (name, accept) in [(c"AgreeButton", true), (c"DeclineButton", false)] {
        let intent = match choice {
            HostedDialog::Action(offer) => Command::Answer { offer, accept, automatic: false },
            HostedDialog::SuccessionWar(key) => Command::SuccessionWar { key, accept },
        };
        let click = if ready && (accept || !blocked) { Click::Action { enabled: true, intent } } else { Click::Decorative { enabled: false } };
        view.button(ButtonNode::new(name, click, TipSpec::Empty))?;
    }
    Ok(())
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

validity!(VALID);
validity!(SUCCESSION_VALID);

pub(super) fn published<'a>(lease: &'a PublicationLease<'_>, key: OfferId) -> Option<&'a Offer> {
    let ResolvedDemand::Dialogs(data) = OFFERS.read(&(), lease)? else { return None };
    let Snapshot::Offers(rows) = data.as_ref() else { return None };
    rows.iter().find(|row| row.key == key)
}

// Shortcuts and dialog-owned signals can bypass the displayed buttons.
fn reply(m: &Memory, at: usize, accept: bool) -> Result<()> {
    let Some(dialog) = GuiDialog::from_addr(at) else { return Ok(()) };
    let Some(key) = super::offer(m, dialog)? else { return Ok(()) };
    let Some(root) =
        panels::with_active_lease(|lease| (published(lease, key).is_some_and(|row| row.decision == Decision::Open)).then(|| lease.root())).flatten()
    else {
        return Ok(());
    };
    let command = DomainCommand::Dialogs(Command::Answer { offer: key, accept, automatic: false });
    panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(key.to), command }]).map_err(|e| format!("offer reply refused: {e:?}"))?;
    dialog.set_done(m, true)?;
    crate::host().retire_offer(key);
    panels::pass::invalidate_projection();
    Ok(())
}

fn blocked(at: usize, tribute: bool) -> bool {
    let Some(key) = crate::host().hosted_offer(at) else { return false };
    panels::with_active_lease(|lease| {
        published(lease, key).is_some_and(|row| if tribute { row.tribute_truce_blocks_decline } else { row.forced_peace_blocks_decline })
    })
    .unwrap_or(false)
}
macro_rules! answer {
    ($name:ident,$accept:expr) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original}
            if let Err(e)=reply(&hooked_memory(),ctx.rcx,$accept || blocked(ctx.rcx,false)){log_once!("drawing: cannot answer offer: {e}");}
            ctx.rax=0;
            Replace::Return
        }}
    };
}
answer!(ACCEPT, true);
answer!(DECLINE, false);
answer!(REFUSE, false);
answer!(PEACE_REFUSE, false);
replace_hook! {PEACE_AUTO(ctx)=>{
    if !active(){return Replace::Original}
    ctx.rax=usize::from(blocked(ctx.rcx,false));
    Replace::Return
}}
replace_hook! {TRIBUTE_UPDATE(ctx)=>{
    if !active(){return Replace::Original}
    ctx.rax=BASE_UPDATE.call(&hooked_memory(),[ctx.rcx]).unwrap_or_default();
    Replace::Return
}}
fn tooltip(m: &Memory, at: usize, out: usize, element: Option<usize>) -> Result<()> {
    m.write(out, &[0; 0x4c])?;
    for offset in [0, 0x20] {
        m.write(out + offset + game_string::CAPACITY, &game_string::INLINE.to_le_bytes())?;
    }
    m.write(out + 0x40, &0x1000001u32.to_le_bytes())?;
    if !blocked(at, element.is_some()) {
        return Ok(());
    }
    let name = if let Some(elem) = element {
        let window = m.ptr(at + GuiDialog::WINDOW)?;
        if elem == 0 || window == 0 || m.call(m.vslot(window, GuiWindow::FIND_BUTTON)?, &[window, c"DeclineButton".as_ptr() as usize])? != elem {
            return Ok(());
        }
        c"TRIBUTE_CANT_REFUSE_WHEN_TRUCE"
    } else {
        c"PEACEBETTER_NODECLINE"
    };
    let text = game_string::localized(m, name.as_ptr() as usize)?;
    game_string::append_checked(m, out, &text)?;
    Ok(())
}
macro_rules! reason {
    ($name:ident,$tribute:literal) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original}
            if let Err(e)=tooltip(&hooked_memory(),ctx.rcx,ctx.rdx,$tribute.then_some(ctx.r8)){log_once!("drawing: offer tooltip unavailable: {e}");}
            ctx.rax=ctx.rdx;
            Replace::Return
        }}
    };
}
reason!(TRIBUTE_REASON, true);
reason!(PEACE_REASON, false);

fn choose(m: &Memory, at: usize, accept: bool) -> Result<()> {
    let Some(HostedDialog::SuccessionWar(key)) = crate::host().hosted_dialog(at) else { return Ok(()) };
    if !open(m, at) {
        return Ok(());
    }
    let Some(root) = panels::with_active_lease(|l| (succession(l, key) == Some(true)).then(|| l.root())).flatten() else { return Ok(()) };
    let command = DomainCommand::Dialogs(Command::SuccessionWar { key, accept });
    panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(key.actor), command }]).map_err(|e| format!("succession choice refused: {e:?}"))?;
    GuiDialog::from_addr(at).ok_or("missing succession dialog")?.set_done(m, true)?;
    panels::pass::invalidate_projection();
    Ok(())
}
macro_rules! succession_choice {
    ($name:ident,$accept:literal) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original}
            if let Err(e)=choose(&hooked_memory(),ctx.rcx,$accept){log_once!("drawing: cannot answer succession choice: {e}");}
            ctx.rax=0;
            Replace::Return
        }}
    };
}
succession_choice!(CONTEST, true);
succession_choice!(YIELD_WAR, false);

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
        Point::replace_hook(functions::ACTION_DIALOG_ACCEPT, "48 89 5c 24 18 55 56 57 48 83 ec 30 48 8b f9", "accept through published offer", &ACCEPT),
        Point::replace_hook(0x1066b10, "40 53 48 83 ec 20 48 8b 81 38 02 00 00 48 8b d9", "published offer validity", &VALID),
        Point::keep(BASE_UPDATE, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9", "update diplomacy popup toggle"),
        Point::replace_hook(0x1078120, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9", "update tribute offer", &TRIBUTE_UPDATE),
        Point::replace_hook(0x1078240, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 57", "tribute refusal reason", &TRIBUTE_REASON),
        Point::replace_hook(0x106f7e0, "48 89 5c 24 08 48 89 54 24 10 57 48 83 ec 50", "peace refusal reason", &PEACE_REASON),
        Point::replace_hook(0x106f580, "48 83 ec 28 4c 8b 81 38 02 00 00 49 8b 40 20", "forced peace choice", &PEACE_AUTO),
        Point::replace_hook(0x106f5d0, "48 89 5c 24 18 55 56 57 48 83 ec 30 48 8b e9", "forced peace answer", &PEACE_REFUSE),
        Point::replace_hook(SUCCESSION_ACCEPT, "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 20", "contest succession", &CONTEST),
        Point::replace_hook(0x106fdf0, "40 53 48 83 ec 20 48 8b 91 38 02 00 00 48 8b d9", "decline succession war", &YIELD_WAR),
        Point::replace_hook(
            eu4_harmony_core_native::objects::gui::SUCCESSION_VALID,
            "40 53 48 83 ec 20 48 8b 81 38 02 00 00 48 8b d9",
            "published succession validity",
            &SUCCESSION_VALID,
        ),
        Point::replace_hook(0x1066ad0, "40 53 48 83 ec 20 48 8b 01 48 8b d9 ff 90 98 00 00 00", "decline through the published offer", &DECLINE),
        Point::keep(0x1080606, "80 b9 41 01 00 00 00", "enable offer icon flashing").uses(&[FLASH_ENABLED]),
        Point::mid_hook(0x108060d, "48 8b 05 64 f8 2b 01", "offer icon published date", &DATE),
        Point::keep(DATE_LOAD, "8b 80 d0 1d 00 00", "icon native date").uses(&[World::DATE]),
        Point::keep(CHECK_FLASH, "0f 84 0d 01 00 00", "other messages use the displayed date"),
        Point::keep(0x1080620, "3b 41 44 0f 8e 04 01 00 00 3b 41 48", "offer icon flashing interval").uses(&[FLASH_FROM, FLASH_END]),
        Point::keep(FLASH, "f2 0f 58 89 48 01 00 00", "advance offer icon animation"),
        Point::keep(KEEP, "b0 01 48 83 c4 30 5b c3", "keep offer icon"),
        Point::replace_hook(DIALOG_UPDATE, "40 53 48 83 ec 20 f3 0f 10 89 10 01 00 00", "published offer lifetime", &UPDATE),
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
    let accept=dialog.vslot(m,GuiDialog::ACCEPT);
    if accept!=Ok(m.at(functions::ACTION_DIALOG_ACCEPT))&&accept!=Ok(m.at(SUCCESSION_ACCEPT)){return Replace::Original;}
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
        crate::host().retire_offer(key);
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
