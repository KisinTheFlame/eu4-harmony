//! Confirm a diplomatic action by value. Keep the promised land selection
//! on the window until the simulation checks this exact choice.
use super::*;
use crate::drawing::publication::{HoverContent, OrderedCommand};
use eu4_harmony_core_native::objects::{GuiListBox, GuiManager, SendDiplomacyWindow};
use eu4_harmony_core_world::domain::dialogs::outgoing::ActionExt;
use eu4_harmony_core_world::{
    domain::dialogs::outgoing::{Action, Adjustment, Controls, Detail, Form, Input, Picker, Selection, Steps, Verdict},
    economy::GameText,
};
use panels::lists::ManagedList;
use panels::{
    actions::ApplyOutcome,
    local_actions::{self, PublishedLocalAction},
    tooltips,
};

mod choices;
pub(in crate::drawing) mod declare;
mod forms;
mod panel;
pub(in crate::drawing) use panel::{modal_open, open};

use eu4_harmony_core_world::domain::ProvinceId;
const DECREASE: usize = 0xeebd51;
const DECREASED: usize = 0xeebd89;
const SEND: usize = 0xedfa40;
const CALL: usize = 0xeebc10;

pub(super) fn is_managed_dialog(m: &Memory, dialog: GuiDialog) -> bool {
    if super::is_non_dialog_popup(m, dialog).unwrap_or(true) {
        return false;
    }
    matches!(panel::identity(m, dialog), Ok(Some(_)))
        || dialog
            .vslot(m, GuiDialog::ACCEPT)
            .is_ok_and(|a| claims::accepts(m, a) || a == m.at(CALL) || a == m.at(SEND) || choices::special(m, a) || countries::war_choice(m, a))
}

#[cfg(test)]
pub(super) fn has_identity(m: &Memory, dialog: GuiDialog) -> Result<bool> {
    Ok(identity(m, dialog)?.is_some())
}

fn identity(m: &Memory, dialog: GuiDialog) -> Result<Option<Action>> {
    if super::is_non_dialog_popup(m, dialog)? {
        return Ok(None);
    }
    if let Some(action) = panel::identity(m, dialog)? {
        return Ok(action);
    }
    let accept = dialog.vslot(m, GuiDialog::ACCEPT)?;
    if claims::accepts(m, accept) {
        let Some(view) = DiplomacyDialog::from_addr(dialog.addr()) else { return Ok(None) };
        let Some(a) = view.action(m)? else { return Ok(None) };
        return Ok(Some(Action::read(m, a)?).filter(|a| matches!(a.detail, Detail::Claim(_))));
    }
    let call = accept == m.at(CALL);
    if !call && accept != m.at(SEND) && !choices::special(m, accept) && !countries::war_choice(m, accept) {
        return Ok(None);
    }
    let Some(view) = SendDiplomacyWindow::from_addr(dialog.addr()) else { return Ok(None) };
    let Some(action) = view.action(m)? else { return Ok(None) };
    Action::read(m, action).map(Some)
}

const SHIELDS: usize = 0xedf047;
const CONSTRUCTED: usize = 0xedf21e;

// The copy is already owned by the dialog. Its final class is installed
// by the caller, so use the action token here, including for calls to arms.
mid_hook! { OPEN(ctx)->Native=SHIELDS,Projected=CONSTRUCTED=>{
    let m=&eu4_harmony_core_native::hooked_memory();
    ctx.rdx=m.ptr(ctx.rsi+SendDiplomacyWindow::ACTION).unwrap_or_default();
    if !active(){return Exit::Native}
    if let Some(action)=eu4_harmony_core_native::objects::DiplomaticAction::from_addr(ctx.rdx){
        if let Ok(key)=Action::read(m,action){
            if matches!(key.detail,Detail::Form(_)){return Exit::Native;}
            panels::pass::invalidate_projection();
            return Exit::Projected
        }
    }
    Exit::Native
}}

fn native_choice(at: usize, choice: Choice) -> bool {
    let m = &eu4_harmony_core_native::hooked_memory();
    let Some(dialog) = GuiDialog::from_addr(at) else { return false };
    if !matches!(identity(m, dialog), Ok(Some(_))) {
        return false;
    }
    if choice == Choice::Cancel {
        let _ = dialog.set_done(m, true);
        panels::pass::invalidate_projection();
    } else if let Ok(Some(window)) = dialog.window(m) {
        let idler = panels::IdlerId::from_addr(panels::gui_idler_addr());
        if let Err(e) = choose(m, idler, HostWindowId::from_addr(window.addr()), choice) {
            log_once!("drawing: cannot confirm diplomacy: {e}");
        }
    }
    true
}

macro_rules! select {
    ($name:ident,$choice:ident) => {
        replace_hook! {$name(ctx)=>{
            if !active() || !native_choice(ctx.rcx,Choice::$choice){return Replace::Original;}
            ctx.rax=0;
            Replace::Return
        }}
    };
}
mod claims;
mod countries;
select!(AGREE, Send);
select!(DECLINE, Cancel);
select!(LAND, Land);
select!(INCREASE, More);

mid_hook! {LESS(ctx)->Native=DECREASE,Done=DECREASED=>{
    if active() && native_choice(ctx.rcx,Choice::Less){return Exit::Done}
    ctx.r9=eu4_harmony_core_native::hooked_memory().ptr(ctx.rcx+SendDiplomacyWindow::ACTION).unwrap_or_default();
    Exit::Native
}}

replace_hook! {EXCHANGE(ctx)=>{
    if !active(){return Replace::Original}
    panels::pass::invalidate_projection();
    ctx.rax=0;
    Replace::Return
}}
replace_hook! {VALID_EXCHANGE(ctx)=>{
    if !active(){return Replace::Original}
    ctx.rax=usize::from(live(ctx.rcx)==Some(true));
    Replace::Return
}}

replace_hook! {CHANCE(ctx)=>{
    if !active() || live(ctx.rcx).is_none(){return Replace::Original}
    panels::pass::invalidate_projection();
    ctx.rax=0;
    Replace::Return
}}

fn live(at: usize) -> Option<bool> {
    let m = &eu4_harmony_core_native::hooked_memory();
    let dialog = GuiDialog::from_addr(at)?;
    identity(m, dialog).ok()??;
    Some(!dialog.done(m).ok()?)
}

replace_hook! {VALID(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original;}
    let Some(open)=live(ctx.rcx) else{return Replace::Original;};
    ctx.rax=usize::from(open);
    Replace::Return
}}
replace_hook! {UPDATE_CALL(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original;}
    let Some(open)=live(ctx.rcx) else{return Replace::Original;};
    ctx.rax=usize::from(open);
    Replace::Return
}}

replace_hook! {FACTIONS(ctx)=>{
    if !active(){return Replace::Original}
    panels::pass::invalidate_projection();
    ctx.rax=0;
    Replace::Return
}}
replace_hook! {SUPPORT(ctx)=>{
    if !active(){return Replace::Original}
    ctx.rax=0;
    Replace::Return
}}
replace_hook! {SUPPORT_OPEN(ctx)=>{
    if !active(){return Replace::Original}
    ctx.rax=usize::from(live(ctx.rcx)==Some(true));
    Replace::Return
}}
pub(super) fn points() -> Vec<Point> {
    let mut points = choices::points();
    points.extend(claims::points());
    points.extend(forms::points());
    points.extend(declare::points());
    points.extend(countries::points());
    points.extend([
        Point::replace_hook(0xeeddc0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "project the recipient factions", &FACTIONS),
        Point::replace_hook(0xeef1e0, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "published faction cost", &SUPPORT),
        Point::replace_hook(0xef0280, "40 53 48 83 ec 20 48 8b 81 58 02 00 00 48 8b d9", "faction selection lifetime", &SUPPORT_OPEN),
        Point::replace_hook(0xeebc20, "40 56 48 83 ec 20 48 83 79 08 00 48 8b f1", "increase exchanged favors", &INCREASE),
        Point::mid_hook(0xeebd4a, "4c 8b 89 c0 01 00 00", "reduce exchanged favors", &LESS).uses(&[SendDiplomacyWindow::ACTION]),
        Point::keep(DECREASE, "33 c9 69 05 1f 1e 45 01 e8 03 00 00", "native favor step"),
        Point::keep(DECREASED, "c3", "finish favor choice"),
        Point::replace_hook(0xeebd90, "40 57 48 83 ec 20 48 8b f9 48 8b 49 08 48 85 c9", "trade favors for trust validity", &VALID_EXCHANGE),
        Point::replace_hook(0xeebea0, "48 89 5c 24 10 57 48 83 ec 40 48 8b f9 48 8b 59 08", "trade favors for trust text", &EXCHANGE),
        Point::replace_hook(SEND, "48 89 5c 24 18 57 48 83 ec 20 48 8b f9 48 8b 89 c0 01 00 00", "send an action from the displayed choice", &AGREE),
        Point::mid_hook(0xedf040, "48 8b 96 c0 01 00 00", "open an action confirmation", &OPEN).uses(&[SendDiplomacyWindow::ACTION]),
        Point::keep(SHIELDS, "48 8b 52 10 c6 44 24 20 01", "native diplomatic shields"),
        Point::keep(CONSTRUCTED, "48 8b 8c 24 f0 00 00 00", "release the dialog definition"),
        Point::replace_hook(0xedf290, "48 89 5c 24 18 55 56 57 41 56 41 57 48 8b ec", "published diplomatic chance", &CHANCE),
        Point::replace_hook(0xedfbf0, "40 53 48 83 ec 20 48 8b d9 48 8b 89 c8 01 00 00", "cancel diplomacy locally", &DECLINE),
        Point::replace_hook(0xeec2a0, "48 8b 91 c0 01 00 00 80 7a 53 00 0f 94 c0 88 42 53", "change the displayed land choice", &LAND),
        Point::keep(CALL, "e9 2b 3e ff ff", "call ally identity"),
        Point::replace_hook(0xedfc30, "40 53 48 83 ec 20 48 8b d9 48 8b 89 c8 01 00 00", "outgoing dialog validity", &VALID),
        Point::replace_hook(0xeec380, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "call ally window update", &UPDATE_CALL),
    ]);
    points
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Choice {
    Send,
    Cancel,
    Land,
    More,
    Less,
    Country(u64),
    Diplomacy(eu4_harmony_core_world::Tag, DisplayedObjectId),
    Claim(ProvinceId),
    Faction(u64),
    Change(choices::Change),
    Select(Selection),
    Adjust(Adjustment),
}

struct Page {
    dialog: GuiDialog,
    root: PublicationRoot,
    original: Action,
    form: forms::State,
    draft: Action,
    allowed: bool,
    steps: Option<Steps>,
    limit: i32,
    today: u32,
    insult: Option<i32>,
    insult_count: usize,
    initial_war: bool,
    wars: panels::mechanics::overlap::Overlap,
    countries: BTreeMap<usize, ManagedList<u64>>,
    claims: Option<(GuiListBox, ManagedList<ProvinceId>)>,
    factions: Option<(GuiListBox, ManagedList<u64>)>,
    buttons: BTreeMap<Choice, (DisplayedObjectId, PublishedLocalAction)>,
}

type Pages = BTreeMap<HostWindowId, Page>;
thread_local! {static PAGES:RefCell<Pages>=const{RefCell::new(BTreeMap::new())};}
static DEMAND: PageDemands<HostWindowId> = PageDemands::new();

pub(super) fn reset_modal() {
    panel::reset();
}

pub(super) fn reset() {
    declare::reset();
    for host in PAGES.take().into_keys() {
        tooltips::retire_host(host);
    }
    DEMAND.reset();
}

pub(in crate::drawing) fn pick_province(m: &Memory, idler: usize, lease: &PublicationLease<'_>, id: ProvinceId) -> Result<bool> {
    let choice = Choice::Claim(id);
    let Some(live) = InGameIdler::from_addr(idler) else { return Ok(false) };
    for dialog in super::open_popup_dialogs(m, live)?.into_iter().rev() {
        let Some(window) = dialog.window(m)? else { continue };
        let host = HostWindowId::from_addr(window.addr());
        if PAGES.with_borrow(|pages| {
            pages.get(&host).is_some_and(|p| {
                p.dialog == dialog && p.root.same_context(&lease.root()) && matches!(p.draft.detail, Detail::Claim(_)) && p.buttons.contains_key(&choice)
            })
        }) {
            return Ok(choose(m, panels::IdlerId::from_addr(idler), host, choice)? == ApplyOutcome::Rebuild);
        }
    }
    Ok(false)
}

fn choose(m: &Memory, idler: panels::IdlerId, host: HostWindowId, choice: Choice) -> Result<ApplyOutcome> {
    let Some(idler) = InGameIdler::from_addr(idler.addr()) else { return Ok(ApplyOutcome::Handled) };
    if !active() {
        return Ok(ApplyOutcome::Handled);
    }
    let page = PAGES.with_borrow(|pages| {
        pages.get(&host).map(|p| {
            let mut draft = p.draft.clone();
            if let Some(input) = p.form.displayed {
                draft.detail = Detail::Form(input);
            }
            draft.confirmed_insult = p.insult;
            (p.dialog, p.root, p.original.clone(), draft, p.allowed, p.buttons.contains_key(&choice))
        })
    });
    let Some((dialog, root, original, draft, allowed, bound)) = page else { return Ok(ApplyOutcome::Handled) };
    if !super::open_popup_dialogs(m, idler)?.contains(&dialog)
        || dialog.done(m)?
        || dialog.window(m)?.map(|w| w.addr()) != Some(host.addr())
        || identity(m, dialog)? != Some(original)
    {
        return Ok(ApplyOutcome::Handled);
    }
    match choice {
        Choice::Diplomacy(tag, _) => {
            if !bound {
                return Ok(ApplyOutcome::Handled);
            }
            panels::open_diplomacy(m, idler.addr(), tag)?;
            return Ok(ApplyOutcome::Rebuild);
        }
        Choice::Send => {
            if !allowed {
                return Ok(ApplyOutcome::Handled);
            }
            let name = if draft.federation() == Some(true) {
                let at = functions::FIND_EDIT_BOX.call(m, [host.addr(), c"name_edit".as_ptr() as usize])?;
                let editor = eu4_harmony_core_native::objects::GuiEditBox::from_addr(at).ok_or("missing federation editor")?;
                let text = editor.editor().text();
                if text.len(m)? > 256 {
                    return Ok(ApplyOutcome::Handled);
                }
                Some(GameText::from_vec(text.read(m)?).map_err(|_| "federation name too long")?)
            } else {
                None
            };
            if let Detail::Form(input) = draft.detail {
                if forms::changed(m, host, input)? {
                    panels::pass::invalidate_projection();
                    return Ok(ApplyOutcome::Rebuild);
                }
            }
            let actor = draft.sender();
            let command = DomainCommand::Dialogs(Command::Confirm(Box::new((draft, name))));
            panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(actor), command }])
                .map_err(|e| format!("diplomacy confirmation refused: {e:?}"))?;
            dialog.set_done(m, true)?;
        }
        Choice::Cancel => dialog.set_done(m, true)?,
        Choice::Select(_) | Choice::Adjust(_) => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if let Detail::Form(input) = page.draft.detail {
                    if page.buttons.contains_key(&choice) {
                        let input = page.form.displayed.unwrap_or(input);
                        let next = match choice {
                            Choice::Select(value) => input.select(value),
                            Choice::Adjust(change) => page.form.controls.adjust(input, change, crate::input::modifiers_held().shift),
                            _ => unreachable!(),
                        };
                        page.draft.detail = Detail::Form(next);
                        page.form.displayed = None;
                        page.allowed = false;
                        page.buttons.remove(&Choice::Send);
                    }
                }
            }
        }),
        Choice::Change(change) => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if !bound {
                    return;
                }
                let next = change.apply(page.draft.detail, page.today, page.limit, crate::input::modifiers_held().shift, page.insult_count);
                if next != page.draft.detail {
                    page.draft.detail = next;
                    page.allowed = false;
                    page.buttons.remove(&Choice::Send);
                }
            }
        }),
        Choice::Country(tag) => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if let Detail::Country(picker, current) = page.draft.detail {
                    if page.buttons.contains_key(&choice) {
                        page.draft.detail = countries::select(picker, current, tag);
                        page.allowed = false;
                        page.buttons.remove(&Choice::Send);
                    }
                }
            }
        }),
        Choice::Claim(id) => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if page.buttons.contains_key(&choice) && matches!(page.draft.detail, Detail::Claim(_)) {
                    page.draft.detail = Detail::Claim(Some(id));
                    page.allowed = false;
                    page.buttons.remove(&Choice::Send);
                }
            }
        }),
        Choice::Faction(id) => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if page.buttons.contains_key(&choice) && page.draft.selects_faction() {
                    page.draft.faction = Some(id);
                    page.allowed = false;
                    page.buttons.remove(&Choice::Send);
                }
            }
        }),
        Choice::More | Choice::Less => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if let Some(next) = page.steps.zip(page.draft.exchange).and_then(|(steps, choice_now)| steps.change(choice_now, choice == Choice::More)) {
                    page.draft.exchange = Some(next);
                    page.allowed = false;
                    page.buttons.remove(&Choice::Send);
                }
            }
        }),
        Choice::Land => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if !page.buttons.contains_key(&Choice::Land) {
                    return;
                }
                page.draft.land = !page.draft.land;
                page.allowed = false;
                page.buttons.remove(&Choice::Send);
            }
        }),
    }
    DEMAND.remove(&host);
    tooltips::retire_host(host);
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(ApplyOutcome::Rebuild)
}

type Bindings = BTreeMap<Choice, (DisplayedObjectId, PublishedLocalAction)>;

fn bind(page: &mut Page, buttons: &mut Bindings, host: HostWindowId, button: panels::widgets::Button, choice: Choice) -> Result<()> {
    let id = DisplayedObjectId::from_addr(button.0);
    let action = if let Some((_, binding)) = page.buttons.remove(&choice).filter(|(old, _)| *old == id && panels::actions::published(id).is_some()) {
        binding
    } else {
        local_actions::register(host, id, move |m, idler| choose(m, idler, host, choice)).ok_or("diplomatic choice capacity")?
    };
    buttons.insert(choice, (id, action));
    Ok(())
}

fn draw(idler: usize, page: &mut Page, host: HostWindowId, pass: &WidgetPass, lease: &PublicationLease<'_>) -> Result<()> {
    forms::read_slider(pass.m, page, host)?;
    let query = Query::Action(page.draft.clone());
    DEMAND.request(host, lease.root(), DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query))).map_err(|e| format!("diplomacy demand: {e:?}"))?;
    let verdict = match DEMAND.read(&host, lease) {
        Some(ResolvedDemand::Dialogs(data)) => match data.as_ref() {
            Snapshot::Action(v) => Some(v.as_ref()),
            _ => None,
        },
        _ => None,
    };
    page.steps = verdict.and_then(|v| v.steps);
    if let Some(v) = verdict {
        if let Some(next) = countries::initial(page.draft.detail, &mut page.initial_war, &v.candidates) {
            page.draft.detail = next;
            // The initial verdict has no selection. Register the exact pick
            // now and wait for its own verdict before enabling agreement.
            let query = Query::Action(page.draft.clone());
            DEMAND
                .request(host, lease.root(), DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query)))
                .map_err(|e| format!("intervention demand: {e:?}"))?;
        }
    }
    page.insult = verdict.and_then(|v| v.insult_id);
    page.insult_count = verdict.and_then(|v| v.scornful.as_ref()).map_or(0, |s| s.count);
    page.limit = verdict.map_or(0, |v| v.max_gift);
    page.today = lease.publication().time().date.raw() as u32;
    let mut buttons = Bindings::new();
    let mut tips = BTreeMap::new();
    choices::draw(idler, page, host, pass, verdict, &mut buttons, &mut tips)?;
    if page.draft.federation() == Some(false) {
        if let (Some(label), Some(v)) = (pass.label(host.addr(), c"name_text")?, verdict) {
            pass.text(label, v.wording.as_bytes())?;
        }
    }
    if let Some(exchange) = page.draft.exchange {
        if let Some(label) = pass.label(host.addr(), c"favors_string")? {
            pass.text(label, (exchange.favors / 1000).to_string().as_bytes())?;
        }
    }
    page.allowed = verdict.is_some_and(|v| v.allowed);
    for (name, tag, shield_tip) in [
        (c"LeftShield", page.draft.sender(), verdict.map(|v| &v.sender_name)),
        (c"RightShield", eu4_harmony_core_world::Tag(page.draft.to), verdict.map(|v| &v.recipient_name)),
    ] {
        if let Some(button) = pass.button_or_shield(host.addr(), name)? {
            pass.country_shield(idler, button, tag, true)?;
            let id = DisplayedObjectId::from_addr(button.0);
            if let Some(tip) = shield_tip.filter(|s| !s.is_empty()) {
                tips.insert(id, HoverContent::new(tip.clone(), GameText::empty()));
            }
            if matches!(page.draft.detail, Detail::Insult(_) | Detail::Country(Picker::Enforce | Picker::Intervene, _)) {
                bind(page, &mut buttons, host, button, Choice::Diplomacy(tag, id))?;
            }
        }
    }
    if let Some(v) = verdict {
        let (title, body) =
            if matches!(page.draft.detail, Detail::Form(Input { form: Form::Subsidies, .. })) { (c"Header", c"desc") } else { (c"Title", c"Description") };
        for (name, text) in [(title, &v.title), (body, &v.description)] {
            if let Some(label) = pass.label(host.addr(), name)? {
                pass.text(label, text.as_bytes())?;
            }
        }
    }
    forms::draw(idler, page, host, pass, verdict.and_then(|v| v.parameters.as_deref()), &mut buttons)?;
    for (name, choice) in [
        (c"AgreeButton", Choice::Send),
        (c"DeclineButton", Choice::Cancel),
        (c"promise_land_checkbox", Choice::Land),
        (c"incfav", Choice::More),
        (c"decfav", Choice::Less),
        (c"inccash", Choice::Change(choices::Change::Increase)),
        (c"deccash", Choice::Change(choices::Change::Decrease)),
        (c"scornful_random", Choice::Change(choices::Change::Next)),
        (c"scornful_back", Choice::Change(choices::Change::Previous)),
    ] {
        if let Choice::Change(change) = choice {
            if !change.applies(page.draft.detail) {
                continue;
            }
        }
        if matches!(choice, Choice::More | Choice::Less) && page.draft.exchange.is_none() {
            continue;
        }
        if choice == Choice::Land && !page.draft.is_call() {
            continue;
        }
        let Some(button) = pass.button(host.addr(), name)? else { continue };
        let id = DisplayedObjectId::from_addr(button.0);
        if matches!(choice, Choice::More | Choice::Less) {
            let available = page.steps.zip(page.draft.exchange).and_then(|(steps, current)| steps.change(current, choice == Choice::More)).is_some();
            pass.enabled(button, available)?;
            if !available {
                continue;
            }
        }
        if let Choice::Change(change) = choice {
            if matches!(page.draft.detail, Detail::Insult(_)) {
                pass.scripted(button.0, page.insult.is_some())?;
                if page.insult.is_none() {
                    continue;
                }
            }
            let enabled = change.apply(page.draft.detail, page.today, page.limit, false, page.insult_count) != page.draft.detail;
            pass.enabled(button, enabled)?;
            if let Some(scorn) = verdict.and_then(|v| v.scornful.as_deref()) {
                match change {
                    choices::Change::Next if !scorn.random_tip.is_empty() => {
                        tips.insert(id, HoverContent::new(scorn.random_tip.clone(), GameText::empty()));
                    }
                    choices::Change::Previous if !scorn.back_tip.is_empty() => {
                        let delayed = if enabled { GameText::empty() } else { scorn.back_empty_tip.clone() };
                        tips.insert(id, HoverContent::new(scorn.back_tip.clone(), delayed));
                    }
                    _ => {}
                }
            }
            if !enabled {
                continue;
            }
        }
        if choice == Choice::Land {
            let available = verdict.is_some_and(|v| v.land_choice);
            pass.visible(button.0, available)?;
            for (name, visible) in [(c"promise_land_text", available), (c"favors_cost", available && page.draft.land)] {
                if let Some(text) = pass.label(host.addr(), name)? {
                    pass.visible(text.0, visible)?;
                }
            }
            if !available {
                continue;
            }
            pass.button_frame(button, if page.draft.land { 1 } else { 2 })?;
        }
        if choice == Choice::Send {
            pass.enabled(button, page.allowed)?;
            if let Some(v) = verdict.filter(|v| !v.refusal.is_empty()) {
                tips.insert(id, HoverContent::new(v.refusal.clone(), GameText::empty()));
            }
            if !page.allowed {
                continue;
            }
        }
        bind(page, &mut buttons, host, button, choice)?;
    }
    if matches!(page.draft.detail, Detail::Country(..)) {
        let pending = Verdict::default();
        countries::draw(idler, page, host, pass, verdict.unwrap_or(&pending), &mut buttons, &mut tips)?;
    }
    if let Detail::Claim(pick) = page.draft.detail {
        if let (Some(list), Some(manager), Some(v)) =
            (GuiListBox::from_addr(pass.listbox(host.addr(), b"provincelist")?), GuiManager::current(pass.m)?, verdict)
        {
            if let Some(label) = pass.label(host.addr(), c"info_text")? {
                let text = if v.refusal.as_bytes().is_empty() { &v.description } else { &v.refusal };
                pass.text(label, text.as_bytes())?;
            }
            if page.claims.as_ref().is_none_or(|(old, _)| *old != list) {
                page.claims = Some((list, ManagedList::new(list)));
            }
            let ids = v.claims.iter().map(|row| row.province).collect::<Vec<_>>();
            let entries: BTreeMap<_, _> = v.claims.iter().map(|row| (row.province, row)).collect();
            if let Some((_, rows)) = &mut page.claims {
                for row in rows.update(pass, manager, b"fabricateclaim_province_entry", &ids)? {
                    let entry = entries[&row.key];
                    let window = row.root.addr();
                    if let Some(label) = pass.row_label(window, c"info_text")? {
                        pass.text(label, entry.name.as_bytes())?;
                    }
                    if let Some(label) = pass.row_label(window, c"development_text")? {
                        pass.text(label, entry.development.to_string().as_bytes())?;
                    }
                    if let Some(button) = pass.button(window, c"sell_prov_button")? {
                        let id = DisplayedObjectId::from_addr(button.0);
                        let choice = Choice::Claim(entry.province);
                        pass.button_frame(button, 1 + i32::from(pick == Some(entry.province)))?;
                        let action = if let Some((_, binding)) =
                            page.buttons.remove(&choice).filter(|(old, _)| *old == id && panels::actions::published(id).is_some())
                        {
                            binding
                        } else {
                            local_actions::register(host, id, move |m, idler| choose(m, idler, host, choice)).ok_or("claim receiver capacity")?
                        };
                        buttons.insert(choice, (id, action));
                    }
                }
            }
        }
    }
    if page.draft.selects_faction() {
        if let (Some(list), Some(manager), Some(v)) = (GuiListBox::from_addr(pass.listbox(host.addr(), b"rebels")?), GuiManager::current(pass.m)?, verdict) {
            if page.factions.as_ref().is_none_or(|(old, _)| *old != list) {
                page.factions = Some((list, ManagedList::new(list)));
            }
            let entries: BTreeMap<_, _> = v.factions.iter().map(|row| (row.id, row)).collect();
            let ids = entries.keys().copied().collect::<Vec<_>>();
            if let Some((_, rows)) = &mut page.factions {
                for row in rows.update(pass, manager, b"SupportRebelsDiplomacyDialogue_rebelentry", &ids)? {
                    let entry = entries[&row.key];
                    let window = row.root.addr();
                    if let Some(label) = pass.row_label(window, c"name")? {
                        pass.text(label, entry.name.as_bytes())?;
                    }
                    if let Some(label) = pass.row_label(window, c"revoltrisk")? {
                        pass.text(label, format!("{:.1}%", f64::from(entry.progress) / 1000.0).as_bytes())?;
                    }
                    if let Some(button) = pass.button(window, c"select")? {
                        let id = DisplayedObjectId::from_addr(button.0);
                        let choice = Choice::Faction(entry.id);
                        pass.button_frame(button, 1 + i32::from(page.draft.faction == Some(entry.id)))?;
                        let action = if let Some((_, binding)) =
                            page.buttons.remove(&choice).filter(|(old, _)| *old == id && panels::actions::published(id).is_some())
                        {
                            binding
                        } else {
                            local_actions::register(host, id, move |m, idler| choose(m, idler, host, choice)).ok_or("faction receiver capacity")?
                        };
                        buttons.insert(choice, (id, action));
                    }
                }
            }
            if let Some(label) = pass.label(host.addr(), c"no_rebels_explanation")? {
                pass.visible(label.0, ids.is_empty())?;
            }
            if let Some(label) = pass.label(host.addr(), c"rebel_money_value")? {
                let cost = page.draft.faction.and_then(|id| entries.get(&id)).map_or(0, |row| row.cost);
                pass.text(label, format!("{:.2}", f64::from(cost) / 1000.).as_bytes())?;
            }
        }
    }
    page.buttons = buttons;
    let acceptance = verdict.and_then(|v| v.score.as_ref().map(|score| (score, &v.reasons, v.bar_frame, v.show_threshold)));
    if let Some(label) = pass.label(host.addr(), c"chance_string")? {
        pass.visible(label.0, acceptance.is_some())?;
        if let Some((score, reasons, _, _)) = acceptance {
            pass.text(label, score.as_bytes())?;
            tips.insert(DisplayedObjectId::from_addr(label.0), HoverContent::new(reasons.clone(), GameText::empty()));
        }
    }
    for key in [c"chance_string_bg", c"diplo_chance_reasons", c"diplo_chance_threshold", c"diplo_chance_frame"] {
        if let Some(icon) = pass.icon(host.addr(), key)? {
            let show = match acceptance {
                Some((_, _, _, show_threshold)) => key != c"diplo_chance_threshold" || show_threshold,
                None => false,
            };
            pass.scripted(icon.0, show)?;
            if let Some((_, reasons, bar_frame, _)) = acceptance {
                if key == c"diplo_chance_reasons" {
                    pass.frame(panels::widgets::FrameTarget::Icon(icon), bar_frame)?;
                }
                if show {
                    tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(reasons.clone(), GameText::empty()));
                }
            }
        }
    }
    // Outgoing diplomacy popups have no per-button +0x228 provider and route
    // through 0xb7caf0 (popup vslot +0x40), which trims both tooltip strings via
    // 0x17043c0 at 0xb8141a before 0x1415390 appends any keyboard shortcut.
    for tip in tips.values_mut() {
        tip.main = GameText::from_bytes(crate::drawing::tooltip::trim_tooltip_whitespace(tip.main.as_bytes())).unwrap_or_default();
        tip.delayed = GameText::from_bytes(crate::drawing::tooltip::trim_tooltip_whitespace(tip.delayed.as_bytes())).unwrap_or_default();
    }
    tips.retain(|_, tip| !tip.is_empty());
    if !tooltips::publish_host(host, lease.sequence(), tips) {
        return Err("diplomatic tooltip capacity".into());
    }
    pass.check()
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let root = lease.root();
    let mut old = PAGES.take();
    let mut next = Pages::new();
    let dialogs = super::open_popup_dialogs(m, idler)?;
    panel::retain(m, &dialogs, root)?;
    declare::project(m, idler, lease, valid)?;
    for dialog in dialogs {
        let Some(original) = identity(m, dialog)? else { continue };
        if dialog.done(m)? {
            continue;
        }
        let Some(window) = dialog.window(m)? else { continue };
        if window.dead(m)? {
            continue;
        }
        let host = HostWindowId::from_addr(window.addr());
        let current = || valid() && dialog.window(m) == Ok(Some(window)) && window.dead(m) == Ok(false);
        let pass = WidgetPass::new(m, &current);
        let mut page = old.remove(&host).filter(|p| p.dialog == dialog && p.original == original && root.same_context(&p.root)).unwrap_or_else(|| Page {
            dialog,
            root,
            original: original.clone(),
            form: forms::State::default(),
            draft: original,
            allowed: false,
            steps: None,
            limit: 0,
            today: 0,
            insult: None,
            insult_count: 0,
            initial_war: true,
            wars: Default::default(),
            claims: None,
            countries: BTreeMap::new(),
            factions: None,
            buttons: BTreeMap::new(),
        });
        if let Err(error) = draw(idler.addr(), &mut page, host, &pass, lease) {
            for key in old.keys().chain(next.keys()).copied().chain([host]) {
                tooltips::retire_host(key);
            }
            return Err(error);
        }
        next.insert(host, page);
    }
    for host in old.into_keys() {
        DEMAND.remove(&host);
        tooltips::retire_host(host);
    }
    PAGES.set(next);
    Ok(())
}
