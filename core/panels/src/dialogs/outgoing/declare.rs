//! The native dispatcher has already identified a declaration at this
//! branch. Read the selected diplomacy page, never its action argument.
use super::super::open_popup_dialogs;
use super::*;
use controls::enabled;
use eu4_harmony_core_domain::{
    Tag,
    {
        dialogs::declare::{DeclareWarDraft, Evaluation, Goal, Participant},
        foreign::Outgoing,
        ConfirmPrompt,
    },
};
use eu4_harmony_core_native::objects::gui::diplomacy_page;
use std::rc::{Rc, Weak};

const ALLOCATE: usize = 0xf0adbd;
const RETURN: usize = 0xf0bd97;
mid_hook! { DECLARE(ctx)->Native=ALLOCATE,Managed=RETURN=>{
    if !active(){ctx.rcx=0x378;return Exit::Native}
    let m=&hooked_memory();
    if let Err(e)=route(m,ctx.rdi){log_once!("drawing: cannot open declaration: {e}");}
    Exit::Managed
}}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0xf0adb8, "b9 78 03 00 00", "Open a declaration from the diplomacy page", &DECLARE),
        Point::keep(ALLOCATE, "e8 12 85 b2 00", "Native declaration allocation"),
        Point::keep(RETURN, "4c 8d 9c 24 f0 01 00 00", "Return from diplomacy dispatch"),
        Point::keep(0xf0add9, "e8 12 94 fd ff", "Native declaration constructor"),
    ]
}
fn route(m: &Memory, page: usize) -> Result<()> {
    let Some(root) = panels::ordered_root() else { return Ok(()) };
    let Some(sender) = root.viewer.acting_country() else { return Ok(()) };
    let target = Tag(m.u64(page + diplomacy_page::TARGET)?);
    let outgoing = Outgoing::Declare { sender, target, title: GameText::empty() };
    if open(m, IdlerId::from_addr(panels::gui_idler_addr()), root, &outgoing)? == ApplyOutcome::Rebuild {
        panels::pass::invalidate_projection();
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Edit {
    Cancel,
    Send,
    Colonial,
    Select(Goal),
    Call(Tag),
    Promise(Tag),
    Enemy(Tag),
    Diplomacy(Tag),
}
fn toggle(tags: &mut Vec<Tag>, tag: Tag) {
    if let Some(i) = tags.iter().position(|t| *t == tag) {
        tags.remove(i);
    } else {
        tags.push(tag)
    }
}
fn change(d: &mut DeclareWarDraft, edit: &Edit) {
    match edit {
        Edit::Select(goal) => d.goal = goal.clone(),
        Edit::Call(tag) => toggle(&mut d.called, *tag),
        Edit::Promise(tag) => toggle(&mut d.promised, *tag),
        Edit::Enemy(tag) => toggle(&mut d.co_belligerents, *tag),
        Edit::Colonial => {
            d.colonial_war = !d.colonial_war;
            d.called.clear();
            d.promised.clear();
        }
        Edit::Diplomacy(..) | Edit::Send | Edit::Cancel => {}
    }
}

type DeclarationView<'a, 'm> = Scope<'a, 'm, Edit>;

struct Declaration {
    dialog: GuiDialog,
    host: HostWindowId,
    root: PublicationRoot,
    draft: DeclareWarDraft,
    prompt: Option<ConfirmPrompt>,
    confirmation: Weak<()>,
    canvas: HostReconciler<Edit>,
}
thread_local! {static PAGE:RefCell<Option<Declaration>>=const{RefCell::new(None)};}
static DEMAND: PageDemands<()> = PageDemands::new();

pub(super) fn reset() {
    if let Some(mut page) = PAGE.take() {
        page.canvas.discard();
    }
    DEMAND.reset();
}
pub(super) fn start(dialog: GuiDialog, window: GuiWindow, root: PublicationRoot, sender: Tag, target: Tag) {
    reset();
    PAGE.set(Some(Declaration {
        dialog,
        host: HostWindowId::from_addr(window.addr()),
        root,
        draft: DeclareWarDraft::new(sender, target),
        prompt: None,
        confirmation: Weak::new(),
        canvas: HostReconciler::default(),
    }));
}

impl Declaration {
    fn live(&self, m: &Memory, idler: usize) -> Result<bool> {
        let Some(idler) = InGameIdler::from_addr(idler) else { return Ok(false) };
        Ok(active()
            && panels::ordered_root().is_some_and(|r| r.same_context(&self.root))
            && open_popup_dialogs(m, idler)?.contains(&self.dialog)
            && !self.dialog.done(m)?
            && self.dialog.window(m)?.is_some_and(|w| w.addr() == self.host.addr())
            && panel::identity(m, self.dialog)? == Some(None))
    }
}

// The native confirmation owns all strong references. Canceling drops
// the last one, and a reopened declaration cannot accept an old callback.
pub fn reserve() -> Option<Rc<()>> {
    PAGE.with_borrow_mut(|slot| {
        let p = slot.as_mut()?;
        if p.confirmation.upgrade().is_some() {
            return None;
        }
        let token = Rc::new(());
        p.confirmation = Rc::downgrade(&token);
        Some(token)
    })
}
pub fn pending(root: PublicationRoot, draft: &DeclareWarDraft, cost: Option<&ConfirmPrompt>, token: &Rc<()>) -> bool {
    PAGE.with_borrow(|slot| {
        slot.as_ref().is_some_and(|p| {
            p.confirmation.ptr_eq(&Rc::downgrade(token))
                && p.root.same_context(&root)
                && &p.draft == draft
                && p.prompt.as_ref() == cost
                && p.live(&hooked_memory(), panels::gui_idler_addr()) == Ok(true)
        })
    })
}
fn close(m: &Memory, idler: usize) {
    PAGE.with_borrow(|slot| {
        if let Some(p) = slot.as_ref().filter(|p| p.live(m, idler) == Ok(true)) {
            let _ = p.dialog.set_done(m, true);
        }
    });
    panels::pass::invalidate_projection();
}

fn choose(m: &Memory, idler: IdlerId, edit: &Edit) -> Result<ApplyOutcome> {
    let idler = idler.addr();
    let selected = PAGE.with_borrow(|slot| {
        let p = slot.as_ref()?;
        (p.confirmation.upgrade().is_none() && p.canvas.has_intent(edit) && p.live(m, idler) == Ok(true))
            .then(|| (p.dialog, p.root, p.draft.clone(), p.prompt.clone()))
    });
    let Some((dialog, root, draft, prompt)) = selected else { return Ok(ApplyOutcome::Handled) };
    match edit {
        Edit::Cancel => dialog.set_done(m, true)?,
        Edit::Diplomacy(tag) => {
            if tag.normal() {
                panels::open_diplomacy(m, idler, *tag)?;
            }
            return Ok(ApplyOutcome::Rebuild);
        }
        Edit::Send => {
            let actor = draft.sender;
            let command = DomainCommand::Dialogs(Command::Declare(Box::new((draft, prompt.clone()))));
            if let Some(text) = prompt {
                panels::map_prompts::confirm_domain(m, idler, root, actor, command, text, Some(close))?;
                return Ok(ApplyOutcome::Rebuild);
            }
            panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: Some(actor), command }]).map_err(|e| format!("declaration refused: {e:?}"))?;
            dialog.set_done(m, true)?;
        }
        _ => PAGE.with_borrow_mut(|slot| {
            if let Some(p) = slot {
                change(&mut p.draft, edit);
                p.prompt = None;
                p.canvas.retain_bindings(|key| *key == Edit::Cancel);
                tooltips::retire_host(p.host);
            }
        }),
    }
    DEMAND.reset();
    Ok(ApplyOutcome::Rebuild)
}

fn participant(row: &mut DeclarationView, v: &Evaluation, p: &Participant, ally: bool) -> Result<()> {
    row.button(
        ButtonNode::new(c"country_flag", enabled(Edit::Diplomacy(p.tag), p.tag.normal()), TipSpec::Empty)
            .country_button(p.tag)
            .show(Visibility::RowScripted(true)),
    )?;
    row.field(LabelNode::new(c"name", Some(p.name.as_bytes()), TipSpec::Empty).row())?;
    let call = if ally { Edit::Call(p.tag) } else { Edit::Enemy(p.tag) };
    row.button(ButtonNode::new(c"call_checkbox", enabled(call, p.can_call), &p.call_tip).show(Visibility::RowScripted(true)).frame(p.call_frame))?;
    let mut promise = ButtonNode::local(c"promise_land_checkbox", Edit::Promise(p.tag), &p.land_tip).show(Visibility::RowScripted(p.land));
    if p.land {
        promise = promise.frame(1 + i32::from(v.draft.promised.contains(&p.tag)));
    }
    row.button(promise)?;
    row.field(LabelNode::new(c"favors_cost", Some(v.cost.as_bytes()), &p.cost_tip).row().show(Visibility::Scripted(p.favors)))?;
    row.image(IconNode::new(c"ai_accept", p.acceptance.map(|_| &p.acceptance_tip)).frame(p.acceptance).show(Visibility::RowScripted(p.acceptance.is_some())))?;
    if !ally {
        row.image(IconNode::new(c"ai_coalition", p.coalition.as_ref()).show(Visibility::RowScripted(p.coalition.is_some())))?;
    }
    Ok(())
}

fn rows(view: &mut DeclarationView, v: &Evaluation) -> Result<()> {
    // If a script offers the same goal twice, the last banner owns the
    // choice. Country links, in contrast, are independent per shield.
    let last: BTreeMap<_, _> = v.goals.iter().enumerate().filter_map(|(i, item)| item.goal.as_ref().map(|goal| (goal, i))).collect();
    let specs = v
        .goals
        .iter()
        .enumerate()
        .map(|(i, item)| RowSpec::new(i, if item.goal.is_some() { b"DeclareWarDialog_wargoalentry" } else { b"DeclareWarDialog_wargoalcbentry" }));
    view.rows(ListSpec::list(b"war_goals"), specs, |row, i| {
        let item = &v.goals[i];
        row.field(LabelNode::new(c"name", Some(item.name.as_bytes()), &item.tip).row())?;
        if let Some(goal) = &item.goal {
            let click = if last[goal] == i { Click::Action { enabled: true, intent: Edit::Select(goal.clone()) } } else { Click::Decorative { enabled: true } };
            row.button(ButtonNode::new(c"banner", click, &item.tip).frame(1 + i32::from(v.draft.goal == *goal)))?;
        } else {
            row.image(IconNode::new(c"icon", &item.tip).sprite(item.sprite.as_bytes()).show(Visibility::Scripted(!item.sprite.is_empty())))?;
        }
        Ok(())
    })?;
    for (ally, name, template, values) in [
        (true, b"allies".as_slice(), b"DeclareWarDialog_allyentry".as_slice(), &v.allies),
        (false, b"enemies".as_slice(), b"DeclareWarDialog_enemyentry".as_slice(), &v.enemies),
    ] {
        view.list(name, template, values.iter().map(|p| p.tag.0 as usize), |row, i| participant(row, v, &values[i], ally))?;
    }
    Ok(())
}

pub(super) fn hide_chance<I>(view: &mut Scope<I>) -> Result<()> {
    view.field(LabelNode::new(c"chance_string", Some(b""), TipSpec::Empty).show(Visibility::Element(false)))?;
    for key in [c"chance_string_bg", c"diplo_chance_reasons", c"diplo_chance_threshold", c"diplo_chance_frame"] {
        view.image(IconNode::new(key, TipSpec::Empty).show(Visibility::Scripted(false)))?;
    }
    Ok(())
}

fn draw(view: &mut DeclarationView, v: &Evaluation) -> Result<()> {
    for (key, value) in [(c"Title", &v.title), (c"Description", &v.description), (c"allies_title", &v.allies_title)] {
        view.label(key, value)?;
    }
    for (key, tag, name) in [(c"LeftShield", v.draft.sender, &v.left), (c"RightShield", v.draft.target, &v.right)] {
        view.button(ButtonNode::new(key, enabled(Edit::Diplomacy(tag), tag.normal()), name).shield(Some(tag), true).keep_receiver())?;
    }
    hide_chance(view)?;
    let pass = view.widgets();
    if let Some(window) = GuiWindow::from_addr(pass.child_window(view.window().addr(), b"aggressive_expansion")?) {
        pass.window(window.addr(), v.expansion.is_some())?;
        if let Some(value) = &v.expansion {
            let mut expansion = view.at_window(window);
            expansion.label_tip(c"aggressive_expansion_desc", value, &v.expansion_tip)?;
            expansion.image(IconNode::new(c"aggressive_expansion_icon", &v.expansion_tip))?;
        }
    }
    view.button(
        ButtonNode::new(c"colonial_war_button", enabled(Edit::Colonial, v.colonial_enabled), &v.colonial_tip)
            .show(Visibility::Scripted(v.colonial))
            .frame(1 + i32::from(v.draft.colonial_war))
            .keep_receiver(),
    )?;
    view.field(LabelNode::new(c"colonial_war_text", None, &v.colonial_tip).show(Visibility::Scripted(v.colonial)))?;
    view.button(
        ButtonNode::new(c"no_wargoal_banner", enabled(Edit::Select(Goal::NoCasusBelli), v.no_cb), TipSpec::Empty)
            .frame(1 + i32::from(v.draft.goal == Goal::NoCasusBelli)),
    )?;
    view.paint(IconNode::new(c"no_wargoal_icon", TipSpec::Empty), |pass, icon| {
        pass.set(icon.0, eu4_harmony_core_native::objects::GuiElement::ENABLE, &[icon.0, usize::from(v.no_cb)])
    })?;
    for force in &v.forces {
        view.label_tip(force.label, &force.value, &force.tip)?;
        view.image(IconNode::new(force.icon, &force.tip))?;
    }
    view.image(IconNode::new(c"incomplete_enemy_forces_info_icon", &v.fog).show(Visibility::Scripted(v.incomplete)))?;
    rows(view, v)
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let Some(mut page) = PAGE.take() else { return Ok(()) };
    let host = page.host;
    let dialog = page.dialog;
    let current =
        || valid() && dialog.window(m).ok().flatten().is_some_and(|w| w.addr() == host.addr() && w.dead(m) == Ok(false)) && dialog.done(m) == Ok(false);
    let pass = WidgetPass::new(m, &current);
    let result = (|| {
        if !current() || !page.root.same_context(&lease.root()) {
            return Ok(());
        }
        let query = Query::Declare(page.draft.clone());
        DEMAND
            .request((), lease.root(), DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query)))
            .map_err(|e| format!("declaration demand: {e:?}"))?;
        let view = match DEMAND.read(&(), lease) {
            Some(ResolvedDemand::Dialogs(data)) => match data.as_ref() {
                Snapshot::Declare(v) => Some(v.as_ref()),
                Snapshot::DeclarationExpired => {
                    dialog.set_done(m, true)?;
                    return Ok(());
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(v) = view {
            if page.draft != v.draft || page.prompt != v.confirm_prompt {
                page.canvas.retain_bindings(|edit| *edit != Edit::Send);
            }
            page.draft = v.draft.clone();
            page.prompt = v.confirm_prompt.clone();
        }
        let available = page.confirmation.upgrade().is_none();
        page.canvas.attach(m, host, lease.root());
        let mut scope = page.canvas.begin_pass(&pass, IdlerId::from_addr(idler.addr()))?;
        scope.local(c"DeclineButton", Edit::Cancel, TipSpec::Empty)?;
        let send = enabled(Edit::Send, available && view.is_some_and(|v| v.allowed));
        controls::caption(&mut scope, ButtonNode::new(c"AgreeButton", send, view.map(|v| &v.agree)), c"CONFIRM")?;
        if let Some(v) = view {
            draw(&mut scope, v)?;
        }
        pass.check()?;
        page.canvas.commit_controls(Some(lease.sequence()), |button, edit| button.local(move |m, idler| choose(m, idler, &edit)))
    })();
    if result.is_err() {
        page.canvas.discard();
    }
    if current() && page.root.same_context(&lease.root()) {
        PAGE.set(Some(page));
    } else {
        page.canvas.retire(m, false);
        DEMAND.reset();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toggles_keep_separate_choices_and_colonial_war_resets_calls() {
        let mut draft = DeclareWarDraft::new(Tag(1), Tag(2));
        change(&mut draft, &Edit::Promise(Tag(3)));
        assert!(draft.called.is_empty());
        change(&mut draft, &Edit::Call(Tag(3)));
        change(&mut draft, &Edit::Enemy(Tag(4)));
        change(&mut draft, &Edit::Select(Goal::NoCasusBelli));
        assert_eq!(draft.called, [Tag(3)]);
        assert_eq!(draft.promised, [Tag(3)]);
        change(&mut draft, &Edit::Colonial);
        assert!(draft.colonial_war && draft.called.is_empty() && draft.promised.is_empty());
        assert_eq!(draft.co_belligerents, [Tag(4)]);
        change(&mut draft, &Edit::Enemy(Tag(4)));
        assert!(draft.co_belligerents.is_empty());
        assert_eq!(draft.goal, Goal::NoCasusBelli);
    }
}
