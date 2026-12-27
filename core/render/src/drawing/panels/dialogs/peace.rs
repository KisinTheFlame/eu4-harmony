use super::*;
use crate::drawing::publication::HoverContent;
use crate::drawing::publication::OrderedCommand;
use eu4_harmony_core_native::objects::{campaign::Tag, GuiListBox, GuiManager};
use eu4_harmony_core_native::points::GameFunction;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::checkbox, map_rva, war_peace as formatting, GuiElement},
};
use eu4_harmony_core_world::domain::dialogs::peace::{Draft, Evaluation, Gold, OptionRow, Term};
use eu4_harmony_core_world::economy::GameText;
use formatting::{DEMAND_TAB, TARGET};
use panels::widgets::{Button, FrameTarget};
use panels::{
    actions::ApplyOutcome,
    lists::ManagedList,
    local_actions::{self, PublishedLocalAction},
    tooltips,
};
use std::ffi::CStr;
const WIDTH: GameFunction<2> = GameFunction::at(0x152b1d0);
const DIRTY: usize = 0x9a0;

pub(in crate::drawing::panels) const VIEW: usize = 0x12a8;
pub(in crate::drawing::panels) const ROOT: usize = 0x38;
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
    if !panels::uses_ordered_inputs()||eu4_harmony_core_world::domain::dialogs::formatting::formatting(ctx.rcx,ctx.r8){return Replace::Original}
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
    WidgetPass::new(m, &active).window(m.ptr(view + ROOT)?, false)?;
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
    if let Some(command) = PAGE.with_borrow(|p| p.as_ref()?.edits.get(&DisplayedObjectId::from_addr(at)).map(|v| v.0.clone())) {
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
    Toggle(Term),
    Gold { increase: bool, amounts: Gold },
    Sort(usize),
    Cancel,
    Send(Draft),
}
struct Selection {
    sort: Sort,
    suggesting: bool,
    tabs: [Draft; 2],
    demand: bool,
    category: i32,
}
impl Selection {
    fn new(target: Tag, demand: bool) -> Self {
        Self { sort: Sort { column: 1, ascending: true }, tabs: [Draft::new(target, false), Draft::new(target, true)], demand, category: 0, suggesting: false }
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
            Edit::Toggle(term) => draft.toggle(term.clone()),
            Edit::Gold { increase, amounts } => amounts.apply(draft, *increase, right, shift),
            Edit::Sort(column) => self.sort.change(*column),
            Edit::Diplomacy(_) | Edit::Send(_) | Edit::Cancel => {}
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
                edit(m, window, &action, false)?;
            }
        }
    }
    Ok(true)
}

struct Sort {
    column: usize,
    ascending: bool,
}
impl Sort {
    fn change(&mut self, column: usize) {
        if self.column == column {
            self.ascending = !self.ascending;
        }
        self.column = column;
    }
    fn compare(&self, a: &OptionRow, b: &OptionRow) -> std::cmp::Ordering {
        let cmp = match self.column {
            0 => a.receiver.cmp(&b.receiver),
            1 => (a.term.kind != 27).cmp(&(b.term.kind != 27)).then_with(|| a.name.cmp(&b.name)),
            2 => a.score.cmp(&b.score),
            3 => a.prestige.cmp(&b.prestige),
            4 => a.overex.cmp(&b.overex),
            5 => a.dip.cmp(&b.dip),
            _ => a.giver.cmp(&b.giver),
        };
        let cmp = if self.ascending { cmp } else { cmp.reverse() };
        cmp.then_with(|| a.term.cmp(&b.term))
    }
}

pub(in crate::drawing::panels) struct RightPress {
    host: HostWindowId,
    root: PublicationRoot,
    draft: Draft,
    command: Edit,
    lifetime: u64,
    shift: bool,
}
pub(in crate::drawing::panels) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    PAGE.with_borrow(|p| {
        let p = p.as_ref()?;
        let (command @ Edit::Gold { .. }, _) = p.edits.get(&button)? else { return None };
        Some(RightPress {
            host: p.window,
            root: p.root,
            draft: p.selection.current().clone(),
            command: command.clone(),
            lifetime: panels::actions::published(button)?.lifetime().get(),
            shift: crate::input::modifiers_held().shift,
        })
    })
}
impl RightPress {
    pub(in crate::drawing::panels) fn release(self, m: &Memory, _idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(now) = right_press(button, true) else { return Ok(()) };
        if self.host == now.host && self.root.same_context(&now.root) && self.command == now.command && self.draft == now.draft && self.lifetime == now.lifetime
        {
            apply(m, self.host, &self.command, true, self.shift)?;
        }
        Ok(())
    }
}
fn edit(m: &Memory, host: HostWindowId, command: &Edit, right: bool) -> Result<ApplyOutcome> {
    apply(m, host, command, right, crate::input::modifiers_held().shift)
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
        let Some(p) = page.as_mut().filter(|p| p.window == host && p.root.same_context(&root)) else { return Ok(false) };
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
        p.opening_target = p.selection.current().target();
        m.write(view + TARGET, &p.opening_target.0.to_le_bytes())?;
        m.write(view + DEMAND_TAB, &[u8::from(p.selection.demand)])?;
        Ok(false)
    })?;
    if finish {
        close(m, view)?;
    } else {
        invalidate();
    }
    Ok(ApplyOutcome::Rebuild)
}

const ICONS: [&CStr; 7] = [
    c"peace_icon_cede",
    c"peace_icon_revokecores",
    c"peace_icon_returncores",
    c"peace_icon_cancelvassal",
    c"peace_icon_annultreaty",
    c"peace_icon_releasenation",
    c"peace_icon_treaties",
];
const GLOW: [&CStr; 7] = [
    c"peace_icon_cede_glow",
    c"peace_icon_revokecores_glow",
    c"peace_icon_returncores_glow",
    c"peace_icon_cancelvassal_glow",
    c"peace_icon_annultreaty_glow",
    c"peace_icon_releasenation_glow",
    c"peace_icon_treaties_glow",
];
const SORTS: [&CStr; 7] = [c"sort_receiver", c"sort_text", c"sort_cost", c"sort_prestige", c"sort_overex", c"sort_dip_cost", c"sort_giver"];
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
fn check(w: &WidgetPass, window: usize, key: &CStr, selected: bool, frame: i32, enabled: bool) -> Result<Option<Button>> {
    let at = game_string::with_string(w.m, key.to_bytes(), |s| w.call(window, GuiWindow::FIND_CHECKBOX, &[window, s]))?;
    if at == 0 {
        return Ok(None);
    }
    w.m.write(at + checkbox::FRAME, &u32::from(selected).to_le_bytes())?;
    w.set(at, GuiElement::FRAME, &[at, frame as usize])?;
    w.enabled(Button(at), enabled)?;
    Ok(Some(Button(at)))
}

fn draw(page: &mut Page, pass: &WidgetPass, lease: &PublicationLease<'_>, result: Option<&Evaluation>) -> Result<()> {
    let host = page.window;
    let root = host.addr();
    let draft = page.selection.current();
    let mut desired = BTreeMap::new();
    let mut tips = BTreeMap::new();
    let empty = Evaluation::default();
    let ready = result.is_some();
    let r = result.unwrap_or(&empty);
    let who = lease.root().viewer.acting_country();
    let idler = panels::gui_idler_addr();
    let hover = |tips: &mut Tips, at: usize, name: &CStr| {
        if let Some((_, t)) = r.tips.iter().find(|(k, _)| *k == name) {
            tip(tips, at, t);
        }
    };
    for (key, demand) in [(c"demand_tab", true), (c"offer_tab", false)] {
        let selected = demand == draft.demand;
        if let Some(b) = check(pass, root, key, selected, if selected { 1 } else { 2 }, true)? {
            desired.insert(DisplayedObjectId::from_addr(b.0), Edit::Tab(demand));
        }
    }
    for (key, tag) in [(c"player_shield", who), (c"opponent_shield", Some(draft.target()))] {
        if let (Some(b), Some(tag)) = (pass.button(root, key)?, tag) {
            pass.country_shield(idler, b, tag, true)?;
            pass.set(b.0, GuiElement::INDEX, &[b.0, tag.index() as i32 as usize])?;
            if tag.normal() {
                desired.insert(DisplayedObjectId::from_addr(b.0), Edit::Diplomacy(tag));
            }
            hover(&mut tips, b.0, key);
        }
    }
    for (i, &key) in CATEGORIES.iter().enumerate() {
        let state = category(i as i32, page.selection.category, draft, &r.terms);
        for (name, frame) in [(key, state.frame), (ICONS[i], state.icon)] {
            if let Some(b) = pass.button(root, name)? {
                pass.enabled(b, state.enabled)?;
                pass.button_frame(b, frame)?;
                if state.enabled {
                    desired.insert(DisplayedObjectId::from_addr(b.0), Edit::Category(i as i32));
                }
                hover(&mut tips, b.0, key);
            }
        }
        if let Some(icon) = pass.icon(root, GLOW[i])? {
            pass.scripted(icon.0, state.glow)?;
        }
    }
    for (key, command, enabled) in [
        (c"reset_button", Edit::Clear, true),
        (c"send", Edit::Send(draft.clone()), r.send),
        (c"cancel", Edit::Cancel, true),
        (c"suggest_peace_button", Edit::Suggest, ready && (!draft.demand || r.suggest)),
        (c"surrender_button", Edit::Suggest, ready && (draft.demand || r.suggest)),
        (c"inccash", Edit::Gold { increase: true, amounts: r.gold }, r.gold.can_add),
        (c"deccash", Edit::Gold { increase: false, amounts: r.gold }, ready && draft.cash > 0),
    ]
    .into_iter()
    .chain(SORTS.into_iter().enumerate().map(|(i, key)| (key, Edit::Sort(i), true)))
    {
        if let Some(b) = pass.button(root, key)? {
            let visible = match key {
                _ if key == c"suggest_peace_button" => draft.demand,
                _ if key == c"surrender_button" => !draft.demand,
                _ => true,
            };
            if command == Edit::Suggest {
                pass.scripted(b.0, visible)?;
            }
            pass.enabled(b, enabled)?;
            if visible && enabled {
                desired.insert(DisplayedObjectId::from_addr(b.0), command);
            }
            hover(&mut tips, b.0, key);
            if key == c"send" && ready {
                game_string::with_string(pass.m, r.send_label.as_bytes(), |s| pass.set(b.0, 0x290, &[b.0, s, 0]))?;
            }
            if key == c"send" && !r.refusal.as_bytes().is_empty() {
                tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(r.refusal.clone(), GameText::empty()));
            }
        }
    }
    for (name, show) in [
        (c"peace_view_demand_bg", draft.demand),
        (c"peace_view_offer_bg", !draft.demand),
        (c"player_shield_AL", r.actor_leader),
        (c"opponent_shield_AL", r.target_leader),
        (c"war_wargoal_icon", r.has_goal),
        (c"coalition_icon", r.coalition),
        (c"terms_accepted", r.accepts() && !r.better),
        (c"terms_declined", ready && !r.accepts()),
        (c"better_offer_icon", r.better),
    ] {
        if let Some(icon) = pass.icon(root, name)? {
            pass.scripted(icon.0, show)?;
            hover(&mut tips, icon.0, name);
            if show && [c"terms_accepted", c"terms_declined", c"better_offer_icon"].contains(&name) {
                tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(r.reasons.clone(), GameText::empty()));
            }
        }
    }
    sprite(pass, root, c"war_cb_icon", r.cb.as_bytes())?;
    for (name, key) in [
        (c"prestige_icon", c"prestige_value"),
        (c"dip_icon", c"dip_value"),
        (c"overex_icon", c"overex_value"),
        (c"adm_icon", c"adm_value"),
        (c"aggressiveexp_icon", c"aggressiveexp_value"),
        (c"icon_gold", c"cash"),
        (c"war_cb_icon", c"war_cb_icon"),
    ] {
        if let Some(icon) = pass.icon(root, name)? {
            hover(&mut tips, icon.0, key);
        }
    }
    for (key, value) in &r.labels {
        if let Some(label) = pass.row_label(root, key)? {
            pass.text(label, value.as_bytes())?;
            hover(&mut tips, label.0, key);
        }
    }
    for (key, value) in [
        (c"war_name", r.war_name.as_bytes()),
        (c"cash", cash(draft.cash).as_bytes()),
        (c"warscore", format!("{}%", r.war_score).as_bytes()),
        (c"offer_score", r.cost.to_string().as_bytes()),
    ] {
        if let Some(label) = pass.row_label(root, key)? {
            pass.text(label, value)?;
            hover(&mut tips, label.0, key);
        }
    }
    if let Some(label) = pass.row_label(root, c"warscore_label")? {
        hover(&mut tips, label.0, c"warscore");
    }
    if let Some(manager) = GuiManager::current(pass.m)? {
        let list = pass.listbox(root, b"peace_list")?;
        let allies = pass.listbox(root, b"affected_allies")?;
        let enemies = pass.listbox(root, b"affected_enemies")?;
        let other = pass.listbox(root, b"belligerents_box")?;
        page.rows.retain(|at, _| [list, allies, enemies, other].contains(at));
        for (at, template, enemy) in [
            (allies, b"affected_allies_shield_item".as_slice(), Some(false)),
            (enemies, b"affected_enemies_shield_item", Some(true)),
            (other, b"BelligerentShieldItem", None),
        ] {
            let Some(listbox) = GuiListBox::from_addr(at) else { continue };
            let keys = r.affected.iter().enumerate().filter_map(|(i, a)| (Some(a.enemy) == enemy).then_some(i)).collect::<Vec<_>>();
            for row in page.rows.entry(at).or_insert_with(|| ManagedList::new(listbox)).update(pass, manager, template, &keys)? {
                let a = &r.affected[row.key];
                let window = row.root.addr();
                if let Some(b) = pass.button(window, c"ShieldButton")? {
                    pass.country_shield(idler, b, a.tag, true)?;
                    pass.set(b.0, GuiElement::INDEX, &[b.0, 0])?;
                    pass.enabled(b, a.enabled)?;
                    if a.separate {
                        desired.insert(DisplayedObjectId::from_addr(b.0), Edit::Target(a.tag));
                    }
                    tip(&mut tips, b.0, &a.shield);
                }
                if let Some(icon) = pass.icon(window, if a.enemy { c"no_peace" } else { c"Opinion_icon" })? {
                    if !a.enemy {
                        pass.frame(FrameTarget::Icon(icon), a.opinion.unwrap_or(2))?;
                    }
                    pass.row_scripted(window, icon.0, if a.enemy { !a.separate } else { a.opinion.is_some() })?;
                    tip(&mut tips, icon.0, &a.icon);
                }
            }
        }
        if let Some(listbox) = GuiListBox::from_addr(list) {
            let mut keys = r.terms.iter().enumerate().filter_map(|(i, row)| (row.category == page.selection.category).then_some(i)).collect::<Vec<_>>();
            keys.sort_by(|&a, &b| page.selection.sort.compare(&r.terms[a], &r.terms[b]));
            for row in page.rows.entry(list).or_insert_with(|| ManagedList::new(listbox)).update(pass, manager, b"peace_entry", &keys)? {
                let entry = &r.terms[row.key];
                let window = row.root.addr();
                let selected = draft.selected(&entry.term);
                let frame = if !selected {
                    1
                } else if draft.demand {
                    2
                } else {
                    5
                };
                if let Some(b) = check(pass, window, c"select", selected, frame, entry.enabled || selected)? {
                    if entry.enabled || selected {
                        desired.insert(DisplayedObjectId::from_addr(b.0), Edit::Toggle(entry.term.clone()));
                    }
                    tip(&mut tips, b.0, &entry.tip);
                }
                let overex =
                    format!("{}{}.{}%", if entry.overex < 0 { "-" } else { "" }, entry.overex.unsigned_abs() / 1000, entry.overex.unsigned_abs() / 100 % 10);
                for (key, value) in [
                    (c"text", entry.name.as_bytes()),
                    (c"score", format!("{}%", entry.score).as_bytes()),
                    (c"dip_cost", entry.dip.to_string().as_bytes()),
                    (c"overex", overex.as_bytes()),
                    (c"prestige", (entry.prestige / 1000).to_string().as_bytes()),
                ] {
                    if let Some(label) = pass.row_label(window, key)? {
                        pass.text(label, value)?;
                        if key == c"text" && (entry.first.is_some() || entry.second.is_some()) {
                            WIDTH.call(pass.m, [label.0, 0x7a])?;
                        }
                        tip(&mut tips, label.0, &entry.tip);
                    }
                }
                for (key, tag, tooltip) in [(c"country_flag", entry.first, &entry.tip), (c"country_flag_2", entry.second, &entry.second_tip)] {
                    if let Some(b) = pass.button(window, key)? {
                        if let Some(tag) = tag {
                            pass.country_shield(idler, b, tag, true)?;
                            pass.set(b.0, GuiElement::INDEX, &[b.0, tag.index() as i32 as usize])?;
                            if tag.normal() {
                                desired.insert(DisplayedObjectId::from_addr(b.0), Edit::Diplomacy(tag));
                            }
                            tip(&mut tips, b.0, tooltip);
                        }
                        pass.row_scripted(window, b.0, tag.is_some())?;
                    }
                }
                for key in [c"core_button", c"perma_claim_button", c"claim_button"] {
                    if let Some(b) = pass.button(window, key)? {
                        let show = entry.mark == Some(key);
                        if let Some(tag) = who.filter(|_| show) {
                            pass.country_shield(idler, b, tag, true)?;
                            tip(&mut tips, b.0, &entry.mark_tip);
                        }
                        pass.row_scripted(window, b.0, show)?;
                    }
                }
                for (key, show, tooltip) in [
                    (c"desire_icon", true, &entry.tip),
                    (c"wargoal_icon", entry.mark == Some(c"wargoal_icon"), &entry.mark_tip),
                    (c"unlawful_territory", entry.unlawful, &entry.unlawful_tip),
                ] {
                    if let Some(icon) = pass.icon(window, key)? {
                        if key == c"desire_icon" {
                            pass.frame(FrameTarget::Icon(icon), entry.desire)?;
                        }
                        pass.row_scripted(window, icon.0, show)?;
                        if show {
                            tip(&mut tips, icon.0, tooltip);
                        }
                    }
                }
            }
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
        let receiver = local_actions::register(host, button, move |m, _| edit(m, host, &next, false)).ok_or("peace receiver capacity")?;
        page.edits.insert(button, (action, receiver));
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
            }
        }
    };
    if page.selection.suggesting {
        let target = page.selection.current().target();
        let demand = page.selection.demand;
        let query = Query::Suggest { target: target.0, demand };
        DEMAND.request((), root, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query))).map_err(|e| format!("peace suggestion: {e:?}"))?;
        if let Some(ResolvedDemand::Dialogs(data)) = DEMAND.read(&(), lease) {
            if matches!(data.as_ref(),Snapshot::Peace(result) if !result.valid) {
                tooltips::retire_host(window);
                return close(m, owner);
            }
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
    if result.is_some_and(|r| !r.valid) {
        tooltips::retire_host(window);
        return close(m, owner);
    }
    page.root = root;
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
        let mut sort = Selection::new(Tag(7), true).sort;
        assert_eq!(sort.column, 1);
        assert!(sort.ascending);
        for column in 0..7 {
            sort.change(column);
            assert!(sort.compare(&a, &b).is_lt());
            sort.change(column);
            assert!(sort.compare(&a, &b).is_gt());
            sort.change(column);
            assert!(sort.ascending);
        }
        sort.change(1);
        b.term.kind = 27;
        assert!(sort.compare(&b, &a).is_lt());
        sort.change(3);
        assert!(sort.compare(&a, &b).is_lt());
    }
}
