use super::*;
mod treaty;
use crate::publication::OrderedCommand;
use eu4_harmony_core_domain::dialogs::peace::{Draft, Evaluation, Gold, OptionRow, Term};
use eu4_harmony_core_native::objects::campaign::Tag;
use eu4_harmony_core_native::objects::{map_rva, war_peace as formatting};
use eu4_harmony_core_native::points::GameFunction;
use formatting::{DEMAND_TAB, TARGET};
use panels::{actions::ApplyOutcome, tooltips};
use std::ffi::CStr;
const WIDTH: GameFunction<2> = GameFunction::at(0x152b1d0);
const DIRTY: usize = 0x9a0;

pub(crate) const VIEW: usize = 0x12a8;
pub(crate) const ROOT: usize = 0x38;
const OPEN: usize = 0x40;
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

replace_hook! {PEACE_HOVER(ctx)=>{
    if !panels::uses_ordered_inputs()||crate::host().formatting(ctx.rcx,ctx.r8){return Replace::Original}
    ctx.rax=tooltips::owner_hover(ctx.rcx,ROOT,ctx.rdx,ctx.r8,None);
    Replace::Return
}}
fn show(m: &Memory, view: usize, target: Tag) -> Result<()> {
    let root = m.ptr(view + ROOT)?;
    if root == 0 {
        return Ok(());
    }
    reset();
    m.write(view + OPEN, &[1])?;
    m.write(view + TARGET, &target.0.to_le_bytes())?;
    m.write(view + DEMAND_TAB, &[1])?;
    m.write(view + DIRTY, &[1])?;
    WidgetPass::new(m, &active).window(root, true)?;
    reserve_pause(m, view)?;
    invalidate();
    Ok(())
}
fn close(m: &Memory, view: usize) -> Result<()> {
    let open = m.u8(view + OPEN)? != 0;
    m.write(view + OPEN, &[0])?;
    let root = m.ptr(view + ROOT)?;
    WidgetPass::new(m, &active).window(root, false)?;
    panels::defer_native_pause_removal(HostWindowId::from_addr(view));
    reset();
    invalidate();
    let idler = panels::gui_idler_addr();
    if open && idler != 0 && m.i32(idler + 0x2c)? == 0x27 {
        map_rva::REFRESH.call(m, [idler, m.u32(idler + 0x30)? as usize, 0, 0])?;
    }
    Ok(())
}
macro_rules! intercept {
    ($name:ident,$f:expr) => {
        replace_hook! {$name(ctx)=>{
            if !panels::uses_ordered_inputs(){return Replace::Original}
            if panels::on_gui_thread(){
                let m=hooked_memory();
                if let Err(e)=($f)(&m,ctx.rcx,ctx.rdx){log_once!("drawing: peace input failed: {e}");}
            }
            ctx.rax=0;
            Replace::Return
        }}
    };
}
intercept!(SHOW, |m, view, target: usize| show(m, view, Tag(target as u64)));
intercept!(BEGIN, |m, view, target: usize| show(m, view, Tag(target as u64)));
intercept!(HIDE, |m, view, _| close(m, view));
intercept!(CANCEL, |m, view, _| close(m, view));
intercept!(CLEAR, |m, view, _| native_edit(m, view, None, Some(c"reset_button"), false));
intercept!(DEMAND_CHOICE, |m, view, _| native_edit(m, view, None, Some(c"suggest_peace_button"), false));
intercept!(OFFER_CHOICE, |m, view, _| native_edit(m, view, None, Some(c"surrender_button"), false));
intercept!(USE_DEMAND, |m, view, _| tab(m, view, true));
intercept!(USE_OFFER, |m, view, _| tab(m, view, false));
fn tab(m: &Memory, view: usize, demand: bool) -> Result<()> {
    edit(m, HostWindowId::from_addr(m.ptr(view + ROOT)?), &Edit::Tab(demand), false)?;
    Ok(())
}
intercept!(SEND, |m, view, _| native_edit(m, view, None, Some(c"send"), false));
intercept!(SORT, |m, view, b| native_edit(m, view, Some(b), None, false));
intercept!(CATEGORY, |m, view, b| native_edit(m, view, Some(b), None, false));
intercept!(TAB, |m, view, b| native_edit(m, view, Some(b), None, false));
intercept!(ADD, |m, view, _| native_edit(m, view, None, Some(c"inccash"), false));
intercept!(ADD_MORE, |m, view, _| native_edit(m, view, None, Some(c"inccash"), true));
intercept!(REMOVE, |m, view, _| native_edit(m, view, None, Some(c"deccash"), false));
intercept!(REMOVE_MORE, |m, view, _| native_edit(m, view, None, Some(c"deccash"), true));
fn native_edit(m: &Memory, view: usize, b: Option<usize>, name: Option<&CStr>, right: bool) -> Result<()> {
    let host = HostWindowId::from_addr(m.ptr(view + ROOT)?);
    let at = if let Some(name) = name { WidgetPass::new(m, &active).button(host.addr(), name)?.map(|b| b.0) } else { b };
    let Some(at) = at else { return Ok(()) };
    if let Some(command) = PAGE.with_borrow(|p| p.as_ref()?.canvas.intent(DisplayedObjectId::from_addr(at)).cloned()) {
        edit(m, host, &command, right)?;
    }
    Ok(())
}

pub(super) fn open(m: &Memory, idler: usize, target: Tag) -> Result<bool> {
    if !active() || idler == 0 {
        return Ok(false);
    }
    let view = m.ptr(idler + VIEW)?;
    if view == 0 || m.ptr(view + ROOT)? == 0 {
        return Ok(false);
    }
    show(m, view, target)?;
    Ok(m.u8(view + OPEN)? != 0 && m.u64(view + TARGET)? == target.0)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1307b70, "48 8b 99 90 02 00 00", "peace send label").uses(&[0x290]),
        Point::replace_hook(0x1306a10, "40 53 48 83 ec 20 48 8b d9 b8 08 02 00 00", "clear treaty", &CLEAR),
        Point::replace_hook(0x13110f0, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "suggest concessions", &OFFER_CHOICE),
        Point::replace_hook(0x130f750, "40 53 55 56 57 41 54 41 55 41 56 41 57 48 81 ec 48 02 00 00", "suggest demands", &DEMAND_CHOICE),
        Point::replace_hook(0x1307aa0, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 40", "use demand treaty", &USE_DEMAND),
        Point::replace_hook(0x1307d90, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 40", "use offer treaty", &USE_OFFER),
        Point::keep(WIDTH, "48 8b 81 18 01 00 00 89 91 10", "peace entry text width"),
        Point::keep(0x130a57f, "83 79 2c 27 75 0e 8b 51 30", "map mode before negotiating").uses(&[0x2c, 0x30]),
        Point::replace_hook(0x130a4a0, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 c6 41 40 01", "open peace view", &SHOW),
        Point::replace_hook(0x130a510, "48 89 5c 24 10 57 48 83 ec 20 48 8b 41 58", "close peace view", &HIDE),
        Point::replace_hook(0x130f360, "40 53 48 83 ec 20 48 8b 99 78 09 00 00", "cancel peace offer", &CANCEL),
        Point::replace_hook(0x130f1b0, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 30", "send peace offer", &SEND),
        Point::replace_hook(0x1311910, "48 85 d2 0f 84 a5 01 00 00 48 89 5c 24 08", "sort peace terms", &SORT),
        Point::replace_hook(0x13113d0, "40 53 48 83 ec 20 48 8b d9 48 3b 91 e0 05 00 00", "choose peace category", &CATEGORY),
        Point::replace_hook(0x1308c20, "48 89 5c 24 08 48 89 7c 24 10 55 48 8b ec", "switch peace tab", &TAB),
        Point::replace_hook(0x130f3a0, "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 20", "add gold", &ADD),
        Point::replace_hook(0x130f4d0, "40 56 48 83 ec 20 48 8b 05 13 a0 03 01", "add more gold", &ADD_MORE),
        Point::replace_hook(0x130f5b0, "40 55 56 57 48 83 ec 20 48 8b 05 31 9f 03 01", "remove gold", &REMOVE),
        Point::replace_hook(0x130f6c0, "40 53 48 83 ec 20 48 8b 05 23 9e 03 01", "remove more gold", &REMOVE_MORE),
        Point::replace_hook(formatting::PEACE_HOVER, "48 8b c4 48 89 50 10 48 89 48 08 55 53 56 57", "peace tooltip", &PEACE_HOVER),
        Point::keep(0x130a4ed, "c6 87 a0 09 00 00 01", "peace refresh flag").uses(&[DIRTY]),
        Point::keep(0x130a4cb, "80 3d 7d 5a 03 01 00", "window pause setting").uses(&[eu4_harmony_core_native::objects::gui::globals::OTHER_CAMERA]),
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
    Diplomacy(Tag),
    Tab(bool),
    Category(i32),
    Clear,
    Toggle(Term, Option<eu4_harmony_core_domain::ProvinceId>),
    Gold { increase: bool, amounts: Gold },
    Sort(usize),
    Cancel,
    Send(Draft),
}
struct Selection {
    sort: TableSort<usize>,
    suggesting: bool,
    tabs: [Draft; 2],
    demand: bool,
    category: i32,
}
impl Selection {
    fn new(target: Tag, demand: bool) -> Self {
        Self { sort: TableSort::new(1, false), tabs: [Draft::new(target, false), Draft::new(target, true)], demand, category: 0, suggesting: false }
    }
    fn current(&self) -> &Draft {
        &self.tabs[usize::from(self.demand)]
    }
    fn apply(&mut self, edit: &Edit, right: bool, shift: bool) {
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
            Edit::Toggle(term, _) => draft.toggle(term.clone()),
            Edit::Gold { increase, amounts } => amounts.apply(draft, *increase, right, shift),
            Edit::Sort(column) => {
                let descending = self.sort.descending;
                self.sort.toggle(*column, |_| descending);
            }
            Edit::Diplomacy(_) | Edit::Send(_) | Edit::Cancel => {}
        }
    }
}

struct Page {
    selection: Selection,
    canvas: HostReconciler<Edit>,
}
impl Page {
    fn matches(&self, window: HostWindowId, root: PublicationRoot) -> bool {
        self.canvas.owner().is_some_and(|(host, context)| host == window && root.same_context(&context))
    }
}
thread_local! {static PAGE:RefCell<Option<Page>>=const{RefCell::new(None)};}
static DEMAND: PageDemands<()> = PageDemands::new();

pub(super) fn reset() {
    if let Some(mut page) = PAGE.take() {
        page.canvas.discard();
    }
    DEMAND.reset();
}

pub fn pick_province(m: &Memory, idler: usize, lease: &PublicationLease<'_>, id: eu4_harmony_core_domain::ProvinceId) -> Result<bool> {
    use crate::publication::ProvinceVisibility;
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
                let p = p.as_ref().filter(|p| p.matches(window, lease.root()) && p.selection.current().target() == target)?;
                let row = eval.terms.iter().find(|e| e.term.kind == 3 && e.term.province_id() == Some(id))?;
                // Map clicks (`0x1308f80`) toggle province terms directly without jumping the camera (`0x1313e70`).
                (row.enabled || p.selection.current().selected(&row.term)).then(|| Edit::Toggle(row.term.clone(), None))
            });
            if let Some(action) = action {
                edit(m, window, &action, false)?;
            }
        }
    }
    Ok(true)
}

fn compare(sort: TableSort<usize>, a: &OptionRow, b: &OptionRow) -> std::cmp::Ordering {
    sort.compare(a, b, |column, a, b| match column {
        0 => a.receiver.cmp(&b.receiver),
        1 => (a.term.kind != 27).cmp(&(b.term.kind != 27)).then_with(|| a.name.cmp(&b.name)),
        2 => a.score.cmp(&b.score),
        3 => a.prestige.cmp(&b.prestige),
        4 => a.overex.cmp(&b.overex),
        5 => a.dip.cmp(&b.dip),
        _ => a.giver.cmp(&b.giver),
    })
    .then_with(|| a.term.cmp(&b.term))
}

pub(crate) struct RightPress {
    host: HostWindowId,
    root: PublicationRoot,
    draft: Draft,
    command: Edit,
    lifetime: u64,
    shift: bool,
}
pub(crate) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    PAGE.with_borrow(|p| {
        let p = p.as_ref()?;
        let command @ Edit::Gold { .. } = p.canvas.intent(button)? else { return None };
        let (host, root) = p.canvas.owner()?;
        Some(RightPress {
            host,
            root,
            draft: p.selection.current().clone(),
            command: command.clone(),
            lifetime: panels::actions::published(button)?.lifetime().get(),
            shift: crate::host().modifiers_held().shift,
        })
    })
}
impl RightPress {
    pub(crate) fn release(self, m: &Memory, _idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(now) = right_press(button, true) else { return Ok(()) };
        if self.host == now.host && self.root.same_context(&now.root) && self.command == now.command && self.draft == now.draft && self.lifetime == now.lifetime
        {
            apply(m, self.host, &self.command, true, self.shift)?;
        }
        Ok(())
    }
}
fn edit(m: &Memory, host: HostWindowId, command: &Edit, right: bool) -> Result<ApplyOutcome> {
    apply(m, host, command, right, crate::host().modifiers_held().shift)
}
fn apply(m: &Memory, host: HostWindowId, command: &Edit, right: bool, shift: bool) -> Result<ApplyOutcome> {
    let idler = panels::gui_idler_addr();
    if !active() || idler == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    let view = m.ptr(idler + VIEW)?;
    if view == 0 || m.ptr(view + ROOT)? != host.addr() || m.u8(view + OPEN)? == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    let Some(root) = panels::ordered_root() else { return Ok(ApplyOutcome::Handled) };
    let finish = PAGE.with_borrow_mut(|page| -> Result<bool> {
        let Some(p) = page.as_mut().filter(|p| p.matches(host, root)) else { return Ok(false) };
        let draft = p.selection.current();
        if draft.target().0 != m.u64(view + TARGET)? || draft.demand != (m.u8(view + DEMAND_TAB)? != 0) {
            return Ok(false);
        }
        match command {
            Edit::Cancel => return Ok(true),
            Edit::Diplomacy(tag) => {
                if tag.normal() {
                    panels::open_diplomacy(m, idler, *tag)?;
                }
                return Ok(false);
            }
            Edit::Send(sent) => {
                if draft != sent {
                    return Ok(false);
                }
                let command = DomainCommand::Dialogs(Command::Send(Box::new(sent.clone())));
                panels::map_prompts::submit(root, [OrderedCommand::Domain { actor: root.viewer.acting_country(), command }])
                    .map_err(|e| format!("peace offer refused: {e:?}"))?;
                return Ok(true);
            }
            _ => {}
        }
        p.selection.apply(command, right, shift);
        m.write(view + TARGET, &p.selection.current().target().0.to_le_bytes())?;
        m.write(view + DEMAND_TAB, &[u8::from(p.selection.demand)])?;
        if let Edit::Toggle(_, Some(focus)) = command {
            crate::topbar::focus_province(m, idler, *focus)?;
        }
        Ok(false)
    })?;
    if finish {
        close(m, view)?;
    } else {
        invalidate();
    }
    Ok(ApplyOutcome::Rebuild)
}

struct Category {
    enabled: bool,
    frame: i32,
    icon: i32,
    glow: bool,
}
fn category(i: i32, active: i32, draft: &Draft, rows: &[OptionRow]) -> Category {
    let mut entries = rows.iter().filter(|r| r.category == i).peekable();
    Category {
        enabled: i == 6 || entries.peek().is_some(),
        frame: 1 + i32::from(i == active),
        icon: 1 + i32::from(draft.demand),
        glow: entries.any(|row| draft.selected(&row.term)),
    }
}
fn cash(value: i32) -> String {
    format!("{}.{:03}", value / 1000, value % 1000).trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn draw(page: &mut Page, pass: &WidgetPass, idler: IdlerId, lease: &PublicationLease<'_>, result: Option<&Evaluation>) -> Result<()> {
    let mut view = page.canvas.begin_pass(pass, idler)?;
    let host = HostWindowId::from_addr(view.window().addr());
    treaty::draw(&mut view, &page.selection, result, lease.root().viewer.acting_country())?;
    pass.check()?;
    page.canvas.commit_controls(Some(lease.sequence()), |button, action| button.local(move |m, _| edit(m, host, &action, false)))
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
        Some(mut page) if page.canvas.owner().is_some_and(|(host, _)| host == window) => {
            if !page.matches(window, root) || page.selection.current().target() != target {
                page.canvas.discard();
                page.selection = Selection::new(target, m.u8(owner + DEMAND_TAB)? != 0);
            }
            page
        }
        old => {
            if let Some(mut previous) = old {
                previous.canvas.discard();
            }
            Page { selection: Selection::new(target, m.u8(owner + DEMAND_TAB)? != 0), canvas: HostReconciler::default() }
        }
    };
    page.canvas.attach(m, window, root);
    let projected = refresh(&mut page, &pass, IdlerId::from_addr(idler.addr()), lease);
    match projected {
        Ok(true) if current() => PAGE.set(Some(page)),
        Ok(false) if current() => {
            page.canvas.discard();
            close(m, owner)?;
        }
        _ => page.canvas.discard(),
    }
    projected.map(drop)
}

// The suggestion can take another publication. Keep the editor open
// with the unavailable actions disabled until its draft has been evaluated.
fn refresh(page: &mut Page, pass: &WidgetPass, idler: IdlerId, lease: &PublicationLease<'_>) -> Result<bool> {
    let root = lease.root();
    if page.selection.suggesting {
        let target = page.selection.current().target();
        let demand = page.selection.demand;
        let query = Query::Suggest { target: target.0, demand };
        DEMAND.request((), root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query))).map_err(|e| format!("peace suggestion: {e:?}"))?;
        if let Some(ResolvedDemand::Dialogs(data)) = DEMAND.read(&(), lease) {
            if matches!(data.as_ref(),Snapshot::Peace(result) if !result.valid) {
                return Ok(false);
            }
            if let Snapshot::Suggested(draft) = data.as_ref() {
                if draft.target() == target && draft.demand == demand {
                    page.selection.tabs[usize::from(demand)] = draft.clone();
                    page.selection.suggesting = false;
                }
            }
        }
        if page.selection.suggesting {
            draw(page, pass, idler, lease, None)?;
            return Ok(true);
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
    if result.is_some_and(|r| !r.valid) {
        return Ok(false);
    }
    draw(page, pass, idler, lease, result)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_domain::economy::GameText;
    #[test]
    fn separate_tabs_and_clear_do_not_retarget_a_draft() {
        let mut selection = Selection::new(Tag(9), true);
        let adjust = Edit::Gold { increase: true, amounts: Gold { step: 100, large_step: 500, max: 2000, remaining: 2000, ..Default::default() } };
        selection.apply(&adjust, true, false);
        assert_eq!(selection.current().cash, 500);
        selection.apply(&Edit::Tab(false), false, false);
        selection.apply(&Edit::Suggest, false, false);
        assert!(selection.suggesting);
        assert_eq!(selection.current().cash, 0);
        selection.apply(&adjust, true, true);
        assert_eq!(selection.current().cash, 2000);
        selection.apply(&Edit::Clear, false, false);
        assert_eq!(selection.current().cash, 0);
        selection.apply(&Edit::Tab(true), false, false);
        assert_eq!(selection.current().cash, 500);
        selection.apply(&Edit::Target(Tag(10)), false, false);
        assert_eq!(selection.current().target(), Tag(10));
        assert_eq!(selection.current().cash, 0);
        selection.apply(&Edit::Suggest, false, false);
        assert!(selection.suggesting);
        selection.apply(&Edit::Clear, false, false);
        assert!(!selection.suggesting);
    }

    #[test]
    fn cash_trims_only_fractional_zeros() {
        for (v, expected) in [(0, "0"), (1, "0.001"), (100, "0.1"), (2400, "2.4"), (70000, "70"), (10050, "10.05")] {
            assert_eq!(cash(v), expected);
        }
    }
    #[test]
    fn active_categories_and_selected_terms_are_independent() {
        let mut draft = Draft::new(Tag(5), true);
        let mut row = OptionRow { category: 2, ..Default::default() };
        row.term.kind = 5;
        draft.toggle(row.term.clone());
        let state = category(2, 0, &draft, &[row]);
        assert!(state.enabled && state.glow);
        assert_eq!((state.frame, state.icon), (1, 2));
        draft.demand = false;
        let state = category(0, 0, &draft, &[]);
        assert!(!state.enabled && !state.glow);
        assert_eq!((state.frame, state.icon), (2, 1));
        assert!(category(6, 0, &draft, &[]).enabled);
    }
    #[test]
    fn columns_preserve_direction_and_group_colonial_regions() {
        let row = |n: i32| {
            let t = GameText::from_bytes(n.to_string().as_bytes()).unwrap();
            OptionRow { receiver: t.clone(), name: t.clone(), giver: t, score: n, prestige: n, overex: n, dip: n, ..Default::default() }
        };
        let a = row(1);
        let mut b = row(2);
        let mut selection = Selection::new(Tag(7), true);
        assert_eq!(selection.sort.by, 1);
        assert!(!selection.sort.descending);
        for column in 0..7 {
            selection.apply(&Edit::Sort(column), false, false);
            assert!(compare(selection.sort, &a, &b).is_lt());
            selection.apply(&Edit::Sort(column), false, false);
            assert!(compare(selection.sort, &a, &b).is_gt());
            selection.apply(&Edit::Sort(column), false, false);
            assert!(!selection.sort.descending);
        }
        selection.apply(&Edit::Sort(1), false, false);
        b.term.kind = 27;
        assert!(compare(selection.sort, &b, &a).is_lt());
        selection.apply(&Edit::Sort(3), false, false);
        assert!(compare(selection.sort, &a, &b).is_lt());
    }
}
