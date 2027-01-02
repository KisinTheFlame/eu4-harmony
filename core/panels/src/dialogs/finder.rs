//! The native editor owns selection, clipboard and composition. Only the
//! in-game search and destination methods are replaced. Setup shares this class.
use super::*;
use eu4_harmony_core_domain::{
    dialogs::finder::{MatchKind, MAX_INPUT},
    economy::GameText,
    input::GuiPos,
    ProvinceId,
};
use eu4_harmony_core_native::{
    game_string,
    objects::{GuiEditBox, GuiListBox, GuiManager},
};
use panels::{actions::ApplyOutcome, reconciler::Visibility::RowScripted};
use std::cell::Cell;

const FINDER: usize = 0x1428;
const ROOT: usize = 0x30;
const EXACT_MATCH_ONLY: usize = 0x1fc23d9;
const COUNTRY_TITLE_SHIFT: i32 = 0x16;
static SEARCH: PageDemands<()> = PageDemands::new();
thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
    static OWNER_EDITED: Cell<(usize, bool)> = const { Cell::new((0, false)) };
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x80ddfd, "4c 8b 89 28 14 00 00 49 8b 41 30", "in-game finder and window").uses(&[FINDER, ROOT]),
        Point::keep(0x1143c6a, "0f b6 1d 68 e7 e7 00", "finder exact-match toggle global").uses(&[EXACT_MATCH_ONLY]),
        Point::replace_hook(0x1144190, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56", "finder text changed", &CHANGE),
        Point::replace_hook(0x1143370, "40 53 48 83 ec 20 48 8b d9 48 8d 15 38 cb c1 00", "finder confirmation", &GO),
        Point::replace_hook(0x11433c0, "48 8b 0d b1 ca 1f 01 80 b9 66 1e 00 00 07", "finder home capital", &HOME),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edit {
    Change,
    Exact,
    First,
    Home,
    Cancel,
    Row(ProvinceId),
}

struct Page {
    canvas: HostReconciler<Edit>,
    list: GuiListBox,
    exact: bool,
    input: GameText,
    first: Option<ProvinceId>,
    home: Option<ProvinceId>,
}

pub(super) fn reset() {
    SEARCH.reset();
    PAGE.take();
}

fn find_edit(m: &Memory, root: usize) -> Result<Option<GuiEditBox>> {
    Ok(GuiEditBox::from_addr(functions::FIND_EDIT_BOX.call(m, [root, c"goto_edit".as_ptr() as usize])?))
}

fn input(m: &Memory, root: usize) -> Result<GameText> {
    let edit = find_edit(m, root)?.ok_or("missing finder edit box")?;
    if edit.editor().text().len(m)? > MAX_INPUT {
        return Ok(GameText::empty());
    }
    GameText::from_vec(edit.editor().text().read(m)?).map_err(|_| "finder input too long".into())
}

fn close_box(m: &Memory, root: usize, clear_text: bool) -> Result<()> {
    let w = WidgetPass::new(m, &active);
    if let Some(edit) = find_edit(m, root)? {
        if clear_text {
            let editor = edit.editor().addr();
            game_string::with_string(m, b"", |s| w.set(editor, panels::provinces::SET_EDITOR_TEXT, &[editor, s]))?;
            panels::provinces::DRAW_NAME.target().call(m, [edit.addr()])?;
        }
        if edit.focused(m)? {
            w.set(edit.addr(), GuiEditBox::BLUR, &[edit.addr()])?;
        }
    }
    w.window(root, false)?;
    let list = w.listbox(root, b"provinces")?;
    if list != 0 && clear_text {
        w.set(list, GuiListBox::CLEAR, &[list])?;
    }
    reset();
    Ok(())
}

fn destination(action: Edit, same_text: bool, first: Option<ProvinceId>, home: Option<ProvinceId>) -> Option<ProvinceId> {
    match action {
        Edit::Home => home,
        Edit::First if same_text => first,
        Edit::Row(province) if same_text => Some(province),
        _ => None,
    }
}

fn title_position(base: GuiPos, kind: MatchKind) -> GuiPos {
    let [x, y] = base.xy();
    GuiPos::new(if kind == MatchKind::Country { x.saturating_sub(COUNTRY_TITLE_SHIFT) } else { x }, y)
}

fn apply(m: &Memory, idler: usize, root: usize, edit: Edit) -> Result<ApplyOutcome> {
    if !active() || root == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    if edit == Edit::Cancel {
        close_box(m, root, false)?;
        panels::pass::invalidate_projection();
        crate::host().bump_gui_reuse_epoch();
        return Ok(ApplyOutcome::Rebuild);
    }
    let owner = m.ptr(idler + FINDER).unwrap_or(0);
    if matches!(edit, Edit::Exact | Edit::Change) && owner != 0 {
        OWNER_EDITED.set((owner, true));
    }
    let current = input(m, root)?;
    let target = PAGE.with_borrow_mut(|page| {
        let p = page.as_mut().filter(|p| p.canvas.owner().is_some_and(|(host, _)| host.addr() == root))?;
        if edit == Edit::Exact {
            p.exact = !p.exact;
            if m.base != 0 {
                let _ = m.write(m.at(EXACT_MATCH_ONLY), &[u8::from(p.exact)]);
            }
        }
        if matches!(edit, Edit::Exact | Edit::Change) {
            p.first = None;
            p.canvas.clear_bindings();
        }
        destination(edit, p.input == current, p.first, p.home)
    });
    if let Some(province) = target {
        if owner != 0 {
            OWNER_EDITED.set((owner, true));
        }
        crate::host().goto_province(m, idler, province)?;
        close_box(m, root, true)?;
    }
    panels::pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(ApplyOutcome::Rebuild)
}

macro_rules! handle {
    ($name:ident,$edit:expr) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original;}
            let idler=panels::gui_idler_addr();
            let m=eu4_harmony_core_native::hooked_memory();
            if idler == 0 || m.ptr(idler + FINDER) != Ok(ctx.rcx) {ctx.rax=0;return Replace::Return;}
            if let Ok(root)=m.ptr(ctx.rcx + ROOT){
                let _=apply(&m,idler,root,$edit);
            }
            ctx.rax=0;
            Replace::Return
        }}
    };
}
handle!(CHANGE, Edit::Change);
handle!(GO, Edit::First);
handle!(HOME, Edit::Home);

pub(super) fn project(m: &Memory, idler: InGameIdler, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let at = idler.addr();
    let owner = m.ptr(at + FINDER)?;
    if owner == 0 {
        OWNER_EDITED.set((0, false));
        reset();
        return Ok(());
    }
    let edited = if OWNER_EDITED.get().0 == owner {
        OWNER_EDITED.get().1
    } else {
        OWNER_EDITED.set((owner, false));
        false
    };
    let root = m.ptr(owner + ROOT)?;
    if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 || m.u8(root + GuiWindow::OPEN)? == 0 {
        reset();
        return Ok(());
    }
    let current = || valid() && m.ptr(at + FINDER) == Ok(owner) && m.ptr(owner + ROOT) == Ok(root) && m.u8(root + GuiWindow::OPEN) == Ok(1);
    let w = WidgetPass::new(m, &current);
    let host = HostWindowId::from_addr(root);
    let (Some(list), Some(_)) = (GuiListBox::from_addr(w.listbox(root, b"provinces")?), GuiManager::current(m)?) else {
        reset();
        return Ok(());
    };
    let context = lease.root();
    let default_exact = if m.base != 0 { m.u8(m.at(EXACT_MATCH_ONLY)).unwrap_or(1) != 0 } else { true };
    let mut page = PAGE
        .take()
        .filter(|p| p.list == list && p.canvas.owner().is_some_and(|(h, c)| h == host && c.same_context(&context)))
        .unwrap_or_else(|| Page { canvas: HostReconciler::default(), list, exact: default_exact, input: GameText::empty(), first: None, home: None });
    page.canvas.attach(m, host, context);
    let next = input(m, root)?;
    if page.input != next {
        page.canvas.clear_bindings();
    }
    page.input = next;
    let query = Query::Find { input: page.input.clone(), exact: page.exact };
    SEARCH.request((), context, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(query))).map_err(|e| format!("finder demand: {e:?}"))?;
    let results = match SEARCH.read(&(), lease) {
        Some(ResolvedDemand::Dialogs(value)) => match value.as_ref() {
            Snapshot::Find(found) => Some(found),
            _ => None,
        },
        _ => None,
    };
    let entries = results.map_or(&[][..], |found| found.entries.as_ref());
    let goto_enabled = !edited || results.is_some_and(|found| found.has_exact_match);
    page.home = results.and_then(|found| found.home);
    page.first = entries.first().map(|r| r.province);
    let mut view = page.canvas.begin_pass(&w, IdlerId::from_addr(at))?;
    for (name, action, enabled) in [
        (c"goto", Edit::First, goto_enabled),
        (c"button_home", Edit::Home, page.home.is_some()),
        (c"exact_checkbox", Edit::Exact, true),
        (c"cancel", Edit::Cancel, true),
    ] {
        let mut node = ButtonNode::new(name, Click::Action { enabled, intent: action }, TipSpec::Empty);
        if action == Edit::Exact {
            node = node.frame(1 + i32::from(page.exact));
        }
        view.button(node)?;
    }
    view.list(b"provinces", b"province_finder_entry", 0..entries.len(), |row, i| {
        let entry = &entries[i];
        let base_pos = row
            .widgets()
            .row_label(row.window().addr(), c"title")?
            .and_then(|label| row.widgets().original_position(label).ok().flatten())
            .unwrap_or(GuiPos::new(34, 7));
        let mut title = LabelNode::new(c"title", Some(entry.name.as_bytes()), TipSpec::Empty).row();
        title.position = Some(title_position(base_pos, entry.kind));
        row.field(title)?;
        row.image(IconNode::new(c"area_icon", TipSpec::Empty).show(RowScripted(entry.kind == MatchKind::Area)))?;
        row.checkbox(CheckboxNode::new(c"button", false, Click::Action { enabled: true, intent: Edit::Row(entry.province) }, TipSpec::Empty))?;
        Ok(())
    })?;
    page.canvas.commit_bindings(|button, edit| button.local(move |m, _| apply(m, at, root, edit)))?;
    w.check()?;
    PAGE.set(Some(page));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enter_row_click_and_country_title_offset_follow_goto_box_rules() {
        let prov = ProvinceId::new(183).unwrap();
        assert_eq!(destination(Edit::First, true, Some(prov), None), Some(prov));
        assert_eq!(destination(Edit::First, false, Some(prov), None), None);
        assert_eq!(destination(Edit::Row(prov), true, None, None), Some(prov));
        assert_eq!(destination(Edit::Row(prov), false, None, None), None);
        assert_eq!(destination(Edit::Change, true, Some(prov), None), None);
        assert_eq!(destination(Edit::Cancel, true, Some(prov), Some(prov)), None);
        let base = GuiPos::new(34, 7);
        assert_eq!(title_position(base, MatchKind::Province), GuiPos::new(34, 7));
        assert_eq!(title_position(base, MatchKind::Area), GuiPos::new(34, 7));
        assert_eq!(title_position(base, MatchKind::Country), GuiPos::new(12, 7));
    }
}
