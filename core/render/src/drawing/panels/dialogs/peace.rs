use super::*;
use crate::drawing::publication::HoverContent;
use eu4_harmony_core_native::objects::{campaign::Tag, GuiListBox, GuiManager};
use eu4_harmony_core_native::points::GameFunction;
use eu4_harmony_core_world::{
    domain::dialogs::peace::{Draft, Evaluation, Term},
    economy::GameText,
};
use panels::{
    actions::ApplyOutcome,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    tooltips,
};
use std::ffi::CStr;
const SHOW: GameFunction<2> = GameFunction::at(0x130a4a0);

const VIEW: usize = 0x12a8;
const ROOT: usize = 0x38;
const OPEN: usize = 0x40;
const TARGET: usize = 0x2c;
const DEMAND_TAB: usize = 0x660;
const CATEGORIES: [&CStr; 7] = [c"secede_provinces", c"give_up_cores", c"return_cores", c"cancel_vassals", c"annul_treaties", c"release_nations", c"treaties"];

macro_rules! projected {
    ($name:ident) => {
        replace_hook! {$name(ctx) => {
            if !panels::uses_ordered_inputs() {
                return Replace::Original;
            }
            ctx.rax=0;
            Replace::Return
        }}
    };
}
projected!(BUILD_ROWS);
projected!(REFRESH);
projected!(UPDATE);
projected!(UPDATE_ROW);

// The caller has already opened the window and registered its pause.
// Leave both native treaties untouched. The page owns the editable drafts.
replace_hook! {BEGIN(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original;}
    if panels::on_gui_thread(){
        let m=eu4_harmony_core_native::hooked_memory();
        let result=m.write(ctx.rcx+TARGET,&ctx.rdx.to_le_bytes()).and_then(|()|m.write(ctx.rcx+DEMAND_TAB,&[1]));
        if let Err(e)=result{log_once!("drawing: cannot bind peace target: {e}");}
        reset();
        panels::pass::invalidate_projection();
        panels::staged::bump_gui_reuse_epoch();
    }
    ctx.rax=0;
    Replace::Return
}}

pub(super) fn open(m: &Memory, idler: usize, target: Tag) -> Result<bool> {
    if !active() || idler == 0 {
        return Ok(false);
    }
    let view = m.ptr(idler + VIEW)?;
    if view == 0 || m.ptr(view + ROOT)? == 0 {
        return Ok(false);
    }
    SHOW.call(m, [view, target.0 as usize])?;
    Ok(m.u8(view + OPEN)? != 0 && m.u64(view + TARGET)? == target.0)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(SHOW, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 c6 41 40 01 48 8b 49 38", "show the peace window and register its pause"),
        Point::replace_hook(0x13067b0, "48 8b c4 48 89 58 08 48 89 68 10 44 88 40 18", "start local peace drafts", &BEGIN),
        Point::keep(0x81f1b9, "48 8b 8e a8 12 00 00 48 85 c9 0f 84 a6 00 00 00 80 79 40 00", "peace view and open flag").uses(&[VIEW, OPEN]),
        Point::keep(0x130a6de, "4d 8b 7d 38", "peace root window").uses(&[ROOT]),
        Point::keep(0x130f1df, "44 0f b6 8e 60 06 00 00", "peace demand tab").uses(&[DEMAND_TAB]),
        Point::keep(0x130f228, "4c 8b 46 2c", "peace negotiation target").uses(&[TARGET]),
        Point::replace_hook(0x1306a60, "48 89 5c 24 18 89 54 24 10 55 56 57 41 54 41 55", "build peace choices", &BUILD_ROWS),
        Point::replace_hook(0x1309120, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 40", "refresh selected peace terms", &REFRESH),
        Point::replace_hook(0x130a5c0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56", "peace frame update", &UPDATE),
        Point::replace_hook(0x1312e50, "48 89 5c 24 18 48 89 7c 24 20 55 48 8b ec", "peace row update", &UPDATE_ROW),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Edit {
    Suggest,
    Target(Tag),
    Tab(bool),
    Category(i32),
    Clear,
    Toggle(Term),
    Gold { increase: bool, step: i32, large_step: i32, max: i32 },
}
struct Selection {
    suggesting: bool,
    tabs: [Draft; 2],
    demand: bool,
    category: i32,
}
impl Selection {
    fn new(target: Tag, demand: bool) -> Self {
        Self { tabs: [Draft::new(target, false), Draft::new(target, true)], demand, category: 0, suggesting: false }
    }
    fn current(&self) -> &Draft {
        &self.tabs[usize::from(self.demand)]
    }
    fn apply(&mut self, edit: &Edit, held: crate::input::HeldModifiers) {
        self.suggesting = matches!(edit, Edit::Suggest);
        let draft = &mut self.tabs[usize::from(self.demand)];
        match edit {
            Edit::Suggest => {}
            Edit::Target(target) => {
                if draft.target() != *target {
                    *self = Self::new(*target, self.demand);
                }
            }
            Edit::Tab(demand) => self.demand = *demand,
            Edit::Category(category) => self.category = *category,
            Edit::Clear => *draft = Draft::new(draft.target(), self.demand),
            Edit::Toggle(term) => draft.toggle(term.clone()),
            Edit::Gold { increase, step, large_step, max } => {
                let delta = if held.ctrl {
                    *max
                } else if held.shift {
                    *large_step
                } else {
                    *step
                };
                draft.adjust(if *increase { delta } else { delta.saturating_neg() }, *max);
            }
        }
    }
}

struct Page {
    root: PublicationRoot,
    opening_target: Tag,
    window: HostWindowId,
    selection: Selection,
    rows: BTreeMap<usize, ManagedList<usize>>,
    edits: BTreeMap<DisplayedObjectId, (Edit, PublishedLocalAction)>,
    send: Option<Answer>,
}
thread_local! {static PAGE:RefCell<Option<Page>>=const{RefCell::new(None)};}
static DEMAND: PageDemands<()> = PageDemands::new();

pub(super) fn reset() {
    if let Some(old) = PAGE.take() {
        tooltips::retire_host(old.window);
    }
    DEMAND.reset();
}

pub(in crate::drawing) fn pick_province(
    m: &Memory,
    idler: usize,
    lease: &PublicationLease<'_>,
    id: eu4_harmony_core_world::domain::ProvinceId,
) -> Result<bool> {
    use crate::drawing::publication::ProvinceVisibility;
    let view = m.ptr(idler + VIEW)?;
    if view == 0 || m.u8(view + OPEN)? == 0 || lease.publication().provinces().get(id).is_none_or(|p| p.visibility == ProvinceVisibility::TerraIncognita) {
        return Ok(false);
    }
    // The peace window owns discovered clicks even while its next evaluation is pending.
    let window = HostWindowId::from_addr(m.ptr(view + ROOT)?);
    let target = Tag(m.u64(view + TARGET)?);
    if let Some(ResolvedDemand::Dialogs(data)) = DEMAND.read(&(), lease) {
        if let Snapshot::Peace(eval) = data.as_ref() {
            let action = PAGE.with_borrow(|p| {
                let p = p.as_ref().filter(|p| p.root.same_context(&lease.root()) && p.window == window && p.opening_target == target)?;
                let row = eval.terms.iter().find(|e| e.term.kind == 3 && e.term.province_id() == Some(id))?;
                (row.enabled || p.selection.current().selected(&row.term)).then(|| Edit::Toggle(row.term.clone()))
            });
            if let Some(action) = action {
                edit(window, &action)?;
            }
        }
    }
    Ok(true)
}

fn edit(host: HostWindowId, action: &Edit) -> Result<ApplyOutcome> {
    if !active() {
        return Ok(ApplyOutcome::Handled);
    }
    PAGE.with_borrow_mut(|page| {
        let Some(p) = page.as_mut().filter(|p| p.window == host) else { return };
        p.selection.apply(action, crate::input::modifiers_held());
        p.send = None;
    });
    panels::pass::invalidate_projection();
    panels::staged::bump_gui_reuse_epoch();
    Ok(ApplyOutcome::Rebuild)
}

fn draw(page: &mut Page, pass: &WidgetPass, lease: &PublicationLease<'_>, result: Option<&Evaluation>) -> Result<()> {
    let host = page.window;
    let root = host.addr();
    let draft = page.selection.current();
    let mut desired = BTreeMap::new();
    let mut tips = BTreeMap::new();
    let mut button = |name: &CStr, action: Edit, enabled: bool| -> Result<()> {
        if let Some(b) = pass.button(root, name)? {
            pass.enabled(b, enabled)?;
            desired.insert(DisplayedObjectId::from_addr(b.0), action);
        }
        Ok(())
    };
    button(c"demand_tab", Edit::Tab(true), true)?;
    button(c"offer_tab", Edit::Tab(false), true)?;
    button(c"reset_button", Edit::Clear, true)?;
    for (name, demand) in [(c"suggest_peace_button", true), (c"surrender_button", false)] {
        if let Some(b) = pass.button(root, name)? {
            pass.visible(b.0, demand == draft.demand)?;
            button(name, Edit::Suggest, demand == draft.demand && result.is_some())?;
        }
    }
    for (i, name) in CATEGORIES.into_iter().enumerate() {
        button(name, Edit::Category(i as i32), true)?;
    }
    for (name, increase) in [(c"inccash", true), (c"deccash", false)] {
        let (step, large_step, max) = result.map_or((0, 0, 0), |r| (r.step, r.large_step, r.max_cash));
        button(name, Edit::Gold { increase, step, large_step, max }, step > 0 && if increase { draft.cash < max } else { draft.cash > 0 })?;
    }
    for (name, show) in [(c"peace_view_demand_bg", draft.demand), (c"peace_view_offer_bg", !draft.demand)] {
        if let Some(icon) = pass.icon(root, name)? {
            pass.visible(icon.0, show)?;
        }
    }
    for (name, value) in [(c"cash", format!("{:.1}", draft.cash as f64 / 1000.)), (c"offer_score", result.map_or_else(String::new, |r| r.cost.to_string()))] {
        if let Some(label) = pass.label(root, name)? {
            pass.text(label, value.as_bytes())?;
        }
    }
    for (name, accepted) in [(c"terms_accepted", true), (c"terms_declined", false)] {
        if let Some(icon) = pass.icon(root, name)? {
            pass.visible(icon.0, result.is_some_and(|r| r.accepts() == accepted))?;
            if let Some(r) = result {
                tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(r.reasons.clone(), GameText::empty()));
            }
        }
    }

    for (name, text) in [
        (c"prestige_value", result.map(|r| format!("{:+.1}", f64::from(r.prestige) / 1000.))),
        (c"dip_value", result.map(|r| r.dip.to_string())),
        (c"aggressiveexp_value", result.map(|r| format!("{:.1}", f64::from(r.expansion) / 1000.))),
        (c"overex_value", result.map(|r| format!("{:.1}%", f64::from(r.overextension) / 1000.))),
    ] {
        if let Some(label) = pass.label(root, name)? {
            pass.text(label, text.as_deref().unwrap_or_default().as_bytes())?;
        }
    }
    for name in [c"coalition_icon", c"aggressiveexp_icon"] {
        if let Some(icon) = pass.icon(root, name)? {
            if name == c"coalition_icon" {
                pass.visible(icon.0, result.is_some_and(|r| r.coalition))?;
            }
            if let Some(r) = result {
                tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(r.consequences.clone(), GameText::empty()));
            }
        }
    }
    let idler = panels::gui_idler_addr();
    if let Some(label) = pass.label(root, c"war_name")? {
        pass.text(label, result.map_or(&[][..], |r| r.war_name.as_bytes()))?;
    }
    if let Some(label) = pass.label(root, c"warscore")? {
        let score = result.map_or_else(String::new, |r| format!("{}%", r.war_score));
        pass.text(label, score.as_bytes())?;
    }
    if let (Some(shield), Some(actor)) = (pass.button(root, c"player_shield")?, lease.root().viewer.acting_country()) {
        pass.country_shield(idler, shield, actor, true)?;
    }
    if let Some(shield) = pass.button(root, c"opponent_shield")? {
        pass.country_shield(idler, shield, draft.target(), true)?;
    }
    let targets = pass.listbox(root, b"belligerents_box")?;
    let list = pass.listbox(root, b"peace_list")?;
    page.rows.retain(|at, _| *at == list || *at == targets);
    if let (Some(listbox), Some(manager)) = (GuiListBox::from_addr(targets), GuiManager::current(pass.m)?) {
        let managed = page.rows.entry(targets).or_insert_with(|| ManagedList::new(listbox));
        let countries = result.map_or(&[][..], |r| r.opponents.as_ref());
        let keys = countries.iter().map(|t| t.0 as usize).collect::<Vec<_>>();
        for row in managed.update(pass, manager, b"BelligerentShieldItem", &keys)? {
            let tag = Tag(row.key as u64);
            if let Some(shield) = pass.button(row.root.addr(), c"BelligerentShieldButton")? {
                pass.country_shield(idler, shield, tag, true)?;
                desired.insert(DisplayedObjectId::from_addr(shield.0), Edit::Target(tag));
            }
            if let Some(icon) = pass.icon(row.root.addr(), c"leader")? {
                pass.visible(icon.0, countries.first() == Some(&tag))?;
            }
        }
    }
    if let (Some(listbox), Some(manager)) = (GuiListBox::from_addr(list), GuiManager::current(pass.m)?) {
        let managed = page.rows.entry(list).or_insert_with(|| ManagedList::new(listbox));
        if let Some(r) = result {
            let keys = r.terms.iter().enumerate().filter_map(|(i, row)| (row.category == page.selection.category).then_some(i)).collect::<Vec<_>>();
            let rows = managed.update(pass, manager, b"peace_entry", &keys)?;
            for row in rows {
                let entry = &r.terms[row.key];
                let window = row.root.addr();
                if let Some(label) = pass.row_label(window, c"text")? {
                    pass.text(label, entry.name.as_bytes())?;
                }
                if let Some(score) = pass.row_label(window, c"score")? {
                    pass.text(score, entry.score.to_string().as_bytes())?;
                }
                if let Some(check) = pass.button(window, c"select")? {
                    pass.button_frame(check, 1 + i32::from(draft.selected(&entry.term)))?;
                    pass.enabled(check, entry.enabled)?;
                    let id = DisplayedObjectId::from_addr(check.0);
                    desired.insert(id, Edit::Toggle(entry.term.clone()));
                    tips.insert(id, HoverContent::new(entry.name.clone(), entry.reason.clone()));
                }
            }
        } else {
            managed.update(pass, manager, b"peace_entry", &[])?;
        }
    }
    page.edits.retain(|button, (edit, _)| {
        if desired.get(button) == Some(edit) && panels::actions::published(*button).is_some() {
            desired.remove(button);
            true
        } else {
            false
        }
    });
    for (button, action) in desired {
        let next = action.clone();
        let receiver = local_actions::register(host, button, move |_, _| edit(host, &next)).ok_or("peace receiver capacity")?;
        page.edits.insert(button, (action, receiver));
    }
    let mut previous = page.send.take();
    if let Some(send) = pass.button(root, c"send")? {
        let id = DisplayedObjectId::from_addr(send.0);
        pass.enabled(send, result.is_some_and(|r| r.send))?;
        if let Some(r) = result {
            tips.insert(id, HoverContent::new(r.refusal.clone(), GameText::empty()));
            if r.send {
                let command = Command::Send(draft.clone());
                page.send = if previous.as_ref().is_some_and(|old| old.command == command && panels::actions::published(id).is_some()) {
                    previous.take()
                } else {
                    let receiver = PublishedReceiver::publish(host, id, page.root.viewer.acting_country(), DomainCommand::Dialogs(command.clone()))
                        .ok_or("peace send capacity")?;
                    Some(Answer { root: page.root, host, command, _receiver: receiver })
                };
            }
        }
    }
    if !tooltips::publish_host(host, lease.sequence(), tips) {
        return Err("peace tooltip capacity".into());
    }
    pass.check()
}

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let owner = m.ptr(idler.addr() + VIEW)?;
    if owner == 0 || m.u8(owner + OPEN)? == 0 {
        reset();
        return Ok(());
    }
    let at = m.ptr(owner + ROOT)?;
    if at == 0 || m.u8(at + GuiWindow::DEAD)? != 0 {
        reset();
        return Ok(());
    }
    let window = HostWindowId::from_addr(at);
    let target = Tag(m.u64(owner + TARGET)?);
    let current = || {
        valid()
            && m.ptr(idler.addr() + VIEW) == Ok(owner)
            && m.ptr(owner + ROOT) == Ok(at)
            && m.u64(owner + TARGET) == Ok(target.0)
            && m.u8(at + GuiWindow::DEAD) == Ok(0)
    };
    let pass = WidgetPass::new(m, &current);
    pass.check()?;
    let root = lease.root();
    let mut page = match PAGE.take() {
        Some(p) if p.root.same_context(&root) && p.window == window && p.opening_target == target => p,
        old => {
            if let Some(p) = old {
                tooltips::retire_host(p.window);
            }
            Page {
                root,
                window,
                opening_target: target,
                selection: Selection::new(target, m.u8(owner + DEMAND_TAB)? != 0),
                rows: BTreeMap::new(),
                edits: BTreeMap::new(),
                send: None,
            }
        }
    };
    if page.selection.suggesting {
        let target = page.selection.current().target();
        let demand = page.selection.demand;
        let query = Query::Suggest { target: target.0, demand };
        DEMAND.request((), root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query))).map_err(|e| format!("peace suggestion: {e:?}"))?;
        if let Some(ResolvedDemand::Dialogs(data)) = DEMAND.read(&(), lease) {
            if let Snapshot::Suggested(draft) = data.as_ref() {
                if draft.target() == target && draft.demand == demand {
                    page.selection.tabs[usize::from(demand)] = draft.clone();
                    page.selection.suggesting = false;
                }
            }
        }
        if page.selection.suggesting {
            draw(&mut page, &pass, lease, None)?;
            if current() {
                PAGE.set(Some(page));
            }
            return Ok(());
        }
    }
    let query = Query::Peace(page.selection.current().clone());
    DEMAND.request((), root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query))).map_err(|e| format!("peace demand: {e:?}"))?;
    let result = match DEMAND.read(&(), lease) {
        Some(ResolvedDemand::Dialogs(data)) => match data.as_ref() {
            Snapshot::Peace(r) => Some(r.as_ref()),
            _ => None,
        },
        _ => None,
    };
    let drawn = draw(&mut page, &pass, lease, result);
    if drawn.is_ok() && current() {
        PAGE.set(Some(page));
    } else {
        tooltips::retire_host(window);
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_tabs_and_clear_do_not_retarget_a_draft() {
        let mut selection = Selection::new(Tag(9), true);
        let adjust = Edit::Gold { increase: true, step: 100, large_step: 500, max: 2000 };
        let mut held = crate::input::HeldModifiers { shift: true, ..Default::default() };
        selection.apply(&adjust, held);
        assert_eq!(selection.current().cash, 500);
        selection.apply(&Edit::Tab(false), held);
        selection.apply(&Edit::Suggest, held);
        assert!(selection.suggesting);
        assert_eq!(selection.current().cash, 0);
        held.ctrl = true;
        selection.apply(&adjust, held);
        assert_eq!(selection.current().cash, 2000);
        selection.apply(&Edit::Clear, held);
        assert_eq!(selection.current().cash, 0);
        selection.apply(&Edit::Tab(true), held);
        assert_eq!(selection.current().cash, 500);
        selection.apply(&Edit::Target(Tag(10)), held);
        assert_eq!(selection.current().target(), Tag(10));
        assert_eq!(selection.current().cash, 0);
        selection.apply(&Edit::Suggest, held);
        assert!(selection.suggesting);
        selection.apply(&Edit::Clear, held);
        assert!(!selection.suggesting);
    }
}
