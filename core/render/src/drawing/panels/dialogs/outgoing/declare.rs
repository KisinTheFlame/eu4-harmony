//! The native dispatcher has already identified a declaration at this
//! branch. Read the selected diplomacy page, never its action argument.
use super::super::{open_popup_dialogs, tip, Tips};
use super::*;
use eu4_harmony_core_native::objects::gui::diplomacy_page;
use eu4_harmony_core_world::{
    domain::{
        dialogs::declare::{DeclareWarDraft, Evaluation, Goal, Participant},
        foreign::Outgoing,
        ConfirmPrompt,
    },
    Tag,
};
use panels::widgets::{Button, FrameTarget};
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
    if open(m, panels::IdlerId::from_addr(panels::gui_idler_addr()), root, &outgoing)? == ApplyOutcome::Rebuild {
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
    Diplomacy(Tag, DisplayedObjectId),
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

type Buttons = BTreeMap<Edit, (DisplayedObjectId, PublishedLocalAction)>;
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Row {
    Header(usize),
    Goal(usize),
    Country(Tag),
}
struct Declaration {
    dialog: GuiDialog,
    host: HostWindowId,
    root: PublicationRoot,
    draft: DeclareWarDraft,
    prompt: Option<ConfirmPrompt>,
    confirmation: Weak<()>,
    buttons: Buttons,
    lists: BTreeMap<usize, ManagedList<Row>>,
}
thread_local! {static PAGE:RefCell<Option<Declaration>>=const{RefCell::new(None)};}
static DEMAND: PageDemands<()> = PageDemands::new();

pub(super) fn reset() {
    if let Some(page) = PAGE.take() {
        tooltips::retire_host(page.host);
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
        buttons: BTreeMap::new(),
        lists: BTreeMap::new(),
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
pub(in crate::drawing) fn reserve() -> Option<Rc<()>> {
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
pub(in crate::drawing) fn pending(root: PublicationRoot, draft: &DeclareWarDraft, cost: Option<&ConfirmPrompt>, token: &Rc<()>) -> bool {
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

fn choose(m: &Memory, idler: panels::IdlerId, edit: &Edit) -> Result<ApplyOutcome> {
    let idler = idler.addr();
    let selected = PAGE.with_borrow(|slot| {
        let p = slot.as_ref()?;
        (p.confirmation.upgrade().is_none() && p.buttons.contains_key(edit) && p.live(m, idler) == Ok(true))
            .then(|| (p.dialog, p.root, p.draft.clone(), p.prompt.clone()))
    });
    let Some((dialog, root, draft, prompt)) = selected else { return Ok(ApplyOutcome::Handled) };
    match edit {
        Edit::Cancel => dialog.set_done(m, true)?,
        Edit::Diplomacy(tag, _) => {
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
                p.buttons.retain(|key, _| *key == Edit::Cancel);
                tooltips::retire_host(p.host);
            }
        }),
    }
    DEMAND.reset();
    Ok(ApplyOutcome::Rebuild)
}

struct Bindings<'a> {
    host: HostWindowId,
    old: &'a mut Buttons,
    next: Buttons,
    tips: Tips,
}
impl Bindings<'_> {
    fn bind(&mut self, pass: &WidgetPass, button: Button, edit: Edit, enabled: bool) -> Result<()> {
        pass.enabled(button, enabled)?;
        if !enabled {
            return Ok(());
        }
        let id = DisplayedObjectId::from_addr(button.0);
        let action = if let Some((_, old)) = self.old.remove(&edit).filter(|(old, _)| *old == id && panels::actions::published(id).is_some()) {
            old
        } else {
            let choice = edit.clone();
            local_actions::register(self.host, id, move |m, idler| choose(m, idler, &choice)).ok_or("declaration receiver capacity")?
        };
        self.next.insert(edit, (id, action));
        Ok(())
    }

    fn participant(&mut self, pass: &WidgetPass, idler: usize, row: usize, v: &Evaluation, p: &Participant, ally: bool) -> Result<()> {
        if let Some(flag) = pass.button(row, c"country_flag")? {
            pass.row_country_shield(idler, row, flag, p.tag, true)?;
            self.bind(pass, flag, Edit::Diplomacy(p.tag, DisplayedObjectId::from_addr(flag.0)), p.tag.normal())?;
        }
        if let Some(t) = pass.row_label(row, c"name")? {
            pass.text(t, p.name.as_bytes())?;
        }
        if let Some(b) = pass.button(row, c"call_checkbox")? {
            pass.row_scripted(row, b.0, true)?;
            pass.button_frame(b, p.call_frame)?;
            tip(&mut self.tips, b.0, &p.call_tip);
            self.bind(pass, b, if ally { Edit::Call(p.tag) } else { Edit::Enemy(p.tag) }, p.can_call)?;
        }
        if let Some(b) = pass.button(row, c"promise_land_checkbox")? {
            pass.row_scripted(row, b.0, p.land)?;
            if p.land {
                pass.button_frame(b, 1 + i32::from(v.draft.promised.contains(&p.tag)))?;
                tip(&mut self.tips, b.0, &p.land_tip);
                self.bind(pass, b, Edit::Promise(p.tag), true)?;
            }
        }
        if let Some(t) = pass.row_label(row, c"favors_cost")? {
            pass.text(t, v.cost.as_bytes())?;
            pass.scripted(t.0, p.favors)?;
            tip(&mut self.tips, t.0, &p.cost_tip);
        }
        if let Some(i) = pass.icon(row, c"ai_accept")? {
            pass.row_scripted(row, i.0, p.acceptance.is_some())?;
            if let Some(frame) = p.acceptance {
                pass.frame(FrameTarget::Icon(i), frame)?;
                tip(&mut self.tips, i.0, &p.acceptance_tip);
            }
        }
        if !ally {
            if let Some(i) = pass.icon(row, c"ai_coalition")? {
                pass.row_scripted(row, i.0, p.coalition.is_some())?;
                if let Some(t) = &p.coalition {
                    tip(&mut self.tips, i.0, t);
                }
            }
        }
        Ok(())
    }
    fn rows(&mut self, pass: &WidgetPass, idler: usize, lists: &mut BTreeMap<usize, ManagedList<Row>>, v: &Evaluation) -> Result<()> {
        let Some(manager) = GuiManager::current(pass.m)? else { return Ok(()) };
        let w = self.host.addr();
        if let Some(list) = GuiListBox::from_addr(pass.listbox(w, b"war_goals")?) {
            let keys = v.goals.iter().enumerate().map(|(i, r)| if r.goal.is_none() { Row::Header(i) } else { Row::Goal(i) }).collect::<Vec<_>>();
            let rows = lists.entry(list.addr()).or_insert_with(|| ManagedList::new(list));
            let template = |i: usize| -> &'static [u8] {
                if v.goals[i].goal.is_some() {
                    b"DeclareWarDialog_wargoalentry"
                } else {
                    b"DeclareWarDialog_wargoalcbentry"
                }
            };
            for (entry, item) in rows.update_with_template(pass, manager, &keys, template, |_, _| Ok(()))?.iter().zip(&v.goals) {
                let row = entry.root.addr();
                if let Some(t) = pass.row_label(row, c"name")? {
                    pass.text(t, item.name.as_bytes())?;
                    tip(&mut self.tips, t.0, &item.tip);
                }
                if let Some(goal) = &item.goal {
                    if let Some(b) = pass.button(row, c"banner")? {
                        pass.button_frame(b, 1 + i32::from(v.draft.goal == *goal))?;
                        tip(&mut self.tips, b.0, &item.tip);
                        self.bind(pass, b, Edit::Select(goal.clone()), true)?;
                    }
                } else {
                    super::super::sprite(pass, row, c"icon", item.sprite.as_bytes())?;
                    if let Some(i) = pass.icon(row, c"icon")? {
                        tip(&mut self.tips, i.0, &item.tip);
                    }
                }
            }
        }
        for (ally, name, template, values) in [
            (true, b"allies".as_slice(), b"DeclareWarDialog_allyentry".as_slice(), &v.allies),
            (false, b"enemies".as_slice(), b"DeclareWarDialog_enemyentry".as_slice(), &v.enemies),
        ] {
            let Some(list) = GuiListBox::from_addr(pass.listbox(w, name)?) else { continue };
            let keys = values.iter().map(|p| Row::Country(p.tag)).collect::<Vec<_>>();
            let rows = lists.entry(list.addr()).or_insert_with(|| ManagedList::new(list));
            for (entry, p) in rows.update(pass, manager, template, &keys)?.iter().zip(values) {
                self.participant(pass, idler, entry.root.addr(), v, p, ally)?;
            }
        }
        Ok(())
    }
    fn draw(&mut self, pass: &WidgetPass, idler: usize, lists: &mut BTreeMap<usize, ManagedList<Row>>, v: &Evaluation) -> Result<()> {
        let w = self.host.addr();
        for (key, value) in [(c"Title", &v.title), (c"Description", &v.description), (c"allies_title", &v.allies_title)] {
            if let Some(t) = pass.label(w, key)? {
                pass.text(t, value.as_bytes())?;
            }
        }
        for (key, tag, name) in [(c"LeftShield", v.draft.sender, &v.left), (c"RightShield", v.draft.target, &v.right)] {
            if let Some(b) = pass.button_or_shield(w, key)? {
                pass.country_shield(idler, b, tag, true)?;
                self.bind(pass, b, Edit::Diplomacy(tag, DisplayedObjectId::from_addr(b.0)), tag.normal())?;
                self.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(name.clone(), GameText::empty()));
            }
        }
        if let Some(label) = pass.label(w, c"chance_string")? {
            pass.text(label, b"")?;
            pass.visible(label.0, false)?;
        }
        for key in [c"chance_string_bg", c"diplo_chance_reasons", c"diplo_chance_threshold", c"diplo_chance_frame"] {
            if let Some(icon) = pass.icon(w, key)? {
                pass.scripted(icon.0, false)?;
            }
        }
        let child = pass.child_window(w, b"aggressive_expansion")?;
        if child != 0 {
            pass.window(child, v.expansion.is_some())?;
            if let Some(value) = &v.expansion {
                if let Some(t) = pass.label(child, c"aggressive_expansion_desc")? {
                    pass.text(t, value.as_bytes())?;
                    tip(&mut self.tips, t.0, &v.expansion_tip);
                }
                if let Some(i) = pass.icon(child, c"aggressive_expansion_icon")? {
                    tip(&mut self.tips, i.0, &v.expansion_tip);
                }
            }
        }
        if let Some(b) = pass.button(w, c"colonial_war_button")? {
            pass.scripted(b.0, v.colonial)?;
            pass.button_frame(b, 1 + i32::from(v.draft.colonial_war))?;
            self.bind(pass, b, Edit::Colonial, v.colonial_enabled)?;
            tip(&mut self.tips, b.0, &v.colonial_tip);
        }
        if let Some(t) = pass.label(w, c"colonial_war_text")? {
            pass.scripted(t.0, v.colonial)?;
            tip(&mut self.tips, t.0, &v.colonial_tip);
        }
        if let Some(b) = pass.button(w, c"no_wargoal_banner")? {
            pass.button_frame(b, 1 + i32::from(v.draft.goal == Goal::NoCasusBelli))?;
            self.bind(pass, b, Edit::Select(Goal::NoCasusBelli), v.no_cb)?;
        }
        if let Some(i) = pass.icon(w, c"no_wargoal_icon")? {
            pass.set(i.0, eu4_harmony_core_native::objects::GuiElement::ENABLE, &[i.0, usize::from(v.no_cb)])?;
        }
        for force in &v.forces {
            if let Some(t) = pass.label(w, force.label)? {
                pass.text(t, force.value.as_bytes())?;
                tip(&mut self.tips, t.0, &force.tip);
            }
            if let Some(i) = pass.icon(w, force.icon)? {
                tip(&mut self.tips, i.0, &force.tip);
            }
        }
        if let Some(i) = pass.icon(w, c"incomplete_enemy_forces_info_icon")? {
            pass.scripted(i.0, v.incomplete)?;
            tip(&mut self.tips, i.0, &v.fog);
        }
        self.rows(pass, idler, lists, v)
    }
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
                page.buttons.remove(&Edit::Send);
            }
            page.draft = v.draft.clone();
            page.prompt = v.confirm_prompt.clone();
        }
        let available = page.confirmation.upgrade().is_none();
        let mut bindings = Bindings { host, old: &mut page.buttons, next: Buttons::new(), tips: Tips::new() };
        if let Some(b) = pass.button(host.addr(), c"DeclineButton")? {
            bindings.bind(&pass, b, Edit::Cancel, true)?;
        }
        if let Some(b) = pass.button(host.addr(), c"AgreeButton")? {
            let confirm = eu4_harmony_core_native::game_string::localized(m, c"CONFIRM".as_ptr() as usize)?;
            eu4_harmony_core_native::game_string::with_string(m, &confirm, |s| pass.set(b.0, panels::foreign::CAPTION, &[b.0, s, 0]))?;
            bindings.bind(&pass, b, Edit::Send, available && view.is_some_and(|v| v.allowed))?;
            if let Some(v) = view {
                tip(&mut bindings.tips, b.0, &v.agree);
            }
        }
        if let Some(v) = view {
            bindings.draw(&pass, idler.addr(), &mut page.lists, v)?;
        }
        if !tooltips::publish_host(host, lease.sequence(), bindings.tips) {
            return Err("declaration tooltip capacity".into());
        }
        page.buttons = bindings.next;
        pass.check()
    })();
    if current() {
        PAGE.set(Some(page));
    } else {
        tooltips::retire_host(host);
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
