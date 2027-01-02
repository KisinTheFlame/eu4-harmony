//! Confirm a diplomatic action by value. Keep the promised land selection
//! on the window until the simulation checks this exact choice.
use super::*;
use crate::publication::OrderedCommand;
use eu4_harmony_core_native::objects::SendDiplomacyWindow;

use eu4_harmony_core_domain::{
    dialogs::outgoing::{Action, Adjustment, Controls, Detail, Form, Input, Picker, Selection, Steps, Verdict},
    economy::GameText,
};
use panels::{actions::ApplyOutcome, tooltips};

mod choices;
mod controls;
pub mod declare;
mod forms;
mod panel;
pub use panel::{modal_open, open};

use eu4_harmony_core_domain::{ProvinceId, Tag};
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
        return Ok(Some(crate::host().read_action(m, a)?).filter(|a| matches!(a.detail, Detail::Claim(_))));
    }
    let call = accept == m.at(CALL);
    if !call && accept != m.at(SEND) && !choices::special(m, accept) && !countries::war_choice(m, accept) {
        return Ok(None);
    }
    let Some(view) = SendDiplomacyWindow::from_addr(dialog.addr()) else { return Ok(None) };
    let Some(action) = view.action(m)? else { return Ok(None) };
    crate::host().read_action(m, action).map(Some)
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
        if let Ok(key)=crate::host().read_action(m,action){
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
        let idler = IdlerId::from_addr(panels::gui_idler_addr());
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
        Point::keep(0xedf2e6, "48 8b 08 4c 8b 81 d0 02 00 00 48 8d 55 38 48 8b c8 41 ff d0 0f bf 38", "Read diplo_chance_reasons icon width")
            .uses(&[panels::widgets::ICON_SIZE]),
        Point::keep(0xedf311, "48 8b 08 4c 8b 81 98 00 00 00 48 8d 55 30 48 8b c8 41 ff d0", "Read diplo_chance_reasons position")
            .uses(&[eu4_harmony_core_native::objects::GuiElement::PLACED]),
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
    Diplomacy(Tag),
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
    canvas: HostReconciler<Choice>,
}

type Pages = BTreeMap<HostWindowId, Page>;
thread_local! {static PAGES:RefCell<Pages>=const{RefCell::new(BTreeMap::new())};}
static DEMAND: PageDemands<HostWindowId> = PageDemands::new();

pub(super) fn reset_modal() {
    panel::reset();
}

pub(super) fn reset() {
    declare::reset();
    for mut page in PAGES.take().into_values() {
        page.canvas.discard();
    }
    DEMAND.reset();
}

pub fn pick_province(m: &Memory, idler: usize, lease: &PublicationLease<'_>, id: ProvinceId) -> Result<bool> {
    let choice = Choice::Claim(id);
    let Some(live) = InGameIdler::from_addr(idler) else { return Ok(false) };
    for dialog in super::open_popup_dialogs(m, live)?.into_iter().rev() {
        let Some(window) = dialog.window(m)? else { continue };
        let host = HostWindowId::from_addr(window.addr());
        if PAGES.with_borrow(|pages| {
            pages.get(&host).is_some_and(|p| {
                p.dialog == dialog && p.root.same_context(&lease.root()) && matches!(p.draft.detail, Detail::Claim(_)) && p.canvas.has_intent(&choice)
            })
        }) {
            return Ok(choose(m, IdlerId::from_addr(idler), host, choice)? == ApplyOutcome::Rebuild);
        }
    }
    Ok(false)
}

fn choose(m: &Memory, idler: IdlerId, host: HostWindowId, choice: Choice) -> Result<ApplyOutcome> {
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
            (p.dialog, p.root, p.original.clone(), draft, p.allowed, p.canvas.has_intent(&choice))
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
        Choice::Diplomacy(tag) => {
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
        _ => PAGES.with_borrow_mut(|pages| {
            if let Some(page) = pages.get_mut(&host) {
                if bound || matches!(choice, Choice::Less | Choice::More) {
                    page.edit(choice);
                }
            }
        }),
    }
    DEMAND.remove(&host);
    tooltips::retire_host(host);
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(ApplyOutcome::Rebuild)
}

impl Page {
    fn invalidate_agreement(&mut self) {
        self.allowed = false;
        self.canvas.retain_bindings(|choice| *choice != Choice::Send);
    }

    fn edit(&mut self, choice: Choice) {
        match choice {
            Choice::Select(_) | Choice::Adjust(_) => {
                let Detail::Form(input) = self.draft.detail else { return };
                let input = self.form.displayed.unwrap_or(input);
                let next = match choice {
                    Choice::Select(value) => input.select(value),
                    Choice::Adjust(change) => self.form.controls.adjust(input, change, crate::host().modifiers_held().shift),
                    _ => unreachable!(),
                };
                self.draft.detail = Detail::Form(next);
                self.form.displayed = None;
            }
            Choice::Change(change) => {
                let next = change.apply(self.draft.detail, self.today, self.limit, crate::host().modifiers_held().shift, self.insult_count);
                if next == self.draft.detail {
                    return;
                }
                self.draft.detail = next;
            }
            Choice::Country(tag) => {
                let Detail::Country(picker, current) = self.draft.detail else { return };
                self.draft.detail = countries::select(picker, current, tag);
            }
            Choice::Claim(id) if matches!(self.draft.detail, Detail::Claim(_)) => self.draft.detail = Detail::Claim(Some(id)),
            Choice::Faction(id) if self.draft.selects_faction() => self.draft.faction = Some(id),
            Choice::More | Choice::Less => {
                let Some(next) = self.steps.zip(self.draft.exchange).and_then(|(steps, current)| steps.change(current, choice == Choice::More)) else {
                    return;
                };
                self.draft.exchange = Some(next);
            }
            Choice::Land => self.draft.land = !self.draft.land,
            _ => return,
        }
        self.invalidate_agreement();
    }
}

type View<'a, 'm> = Scope<'a, 'm, Choice>;

fn draw(idler: IdlerId, page: &mut Page, host: HostWindowId, pass: &WidgetPass, lease: &PublicationLease<'_>) -> Result<()> {
    page.canvas.attach(pass.m, host, lease.root());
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
    page.allowed = verdict.is_some_and(|v| v.allowed);
    let mut view = page.canvas.begin_pass(pass, idler)?;
    choices::draw(&mut view, page.draft.detail, verdict)?;
    controls::header(&mut view, &page.draft, verdict)?;
    forms::draw(&mut view, &mut page.draft, &mut page.form, verdict.and_then(|v| v.parameters.as_deref()))?;
    controls::buttons(&mut view, &page.draft, page.today, verdict)?;
    if let Detail::Country(picker, pick) = page.draft.detail {
        countries::draw(&mut view, picker, pick, verdict.unwrap_or(&Verdict::default()))?;
    }
    if let Some(v) = verdict {
        if let Detail::Claim(pick) = page.draft.detail {
            claims::draw(&mut view, pick, v)?;
        }
        if page.draft.selects_faction() {
            controls::factions(&mut view, page.draft.faction, v)?;
        }
    }
    controls::chance(&mut view, verdict)?;
    // Popup vslot +0x40 trims both strings at 0xb8141a before 0x1415390
    // appends the keyboard shortcut. These buttons have no +0x228 provider.
    page.canvas.trim_tips();
    pass.check()?;
    page.canvas.commit_controls(Some(lease.sequence()), |button, choice| button.local(move |m, idler| choose(m, idler, host, choice)))
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let mut old = PAGES.take();
    let mut next = Pages::new();
    let result = project_pages(m, idler, lease, valid, &mut old, &mut next);
    // A popup can be destroyed between passes. Its native rows are no
    // longer ours to touch, even when projection failed partway through.
    if result.is_ok() {
        PAGES.set(next);
    } else {
        old.append(&mut next);
    }
    for (host, mut page) in old {
        DEMAND.remove(&host);
        page.canvas.retire(m, false);
    }
    result
}

fn project_pages(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool, old: &mut Pages, next: &mut Pages) -> Result<()> {
    let root = lease.root();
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
            canvas: HostReconciler::default(),
        });
        let result = draw(IdlerId::from_addr(idler.addr()), &mut page, host, &pass, lease);
        next.insert(host, page);
        result?;
    }
    Ok(())
}
