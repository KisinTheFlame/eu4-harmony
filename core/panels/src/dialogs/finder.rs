//! The native editor owns selection, clipboard and composition. Only the
//! in-game search and destination methods are replaced. Setup shares this class.
use super::*;
use eu4_harmony_core_domain::{
    dialogs::finder::{Destination, MAX_INPUT},
    economy::GameText,
};
use eu4_harmony_core_native::objects::{camera::functions::LOOK_AT_POSITION, GuiEditBox, GuiListBox, GuiManager};
use panels::actions::ApplyOutcome;

const FINDER: usize = 0x1428;
const ROOT: usize = 0x30;
static SEARCH: PageDemands<()> = PageDemands::new();
thread_local! {static PAGE:RefCell<Option<Page>>=const{RefCell::new(None)};}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x80ddfd, "4c 8b 89 28 14 00 00 49 8b 41 30", "in-game finder and window").uses(&[FINDER, ROOT]),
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
    Row(Destination),
}

struct Page {
    canvas: HostReconciler<Edit>,
    list: GuiListBox,
    exact: bool,
    input: GameText,
    first: Option<Destination>,
    home: Option<Destination>,
}

pub(super) fn reset() {
    SEARCH.reset();
    PAGE.take();
}

fn input(m: &Memory, root: usize) -> Result<GameText> {
    let edit = GuiEditBox::from_addr(functions::FIND_EDIT_BOX.call(m, [root, c"goto_edit".as_ptr() as usize])?).ok_or("missing finder edit box")?;
    if edit.editor().text().len(m)? > MAX_INPUT {
        return Ok(GameText::empty());
    }
    GameText::from_vec(edit.editor().text().read(m)?).map_err(|_| "finder input too long".into())
}

fn destination(action: Edit, same_text: bool, first: Option<Destination>, home: Option<Destination>) -> Option<Destination> {
    match action {
        Edit::Home => home,
        Edit::First if same_text => first,
        Edit::Row(pos) if same_text => Some(pos),
        _ => None,
    }
}

fn apply(m: &Memory, idler: usize, root: usize, edit: Edit) -> Result<ApplyOutcome> {
    if !active() || root == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    let current = input(m, root)?;
    let pos = PAGE.with_borrow_mut(|page| {
        let p = page.as_mut().filter(|p| p.canvas.owner().is_some_and(|(host, _)| host.addr() == root))?;
        if edit == Edit::Exact {
            p.exact = !p.exact;
        }
        if matches!(edit, Edit::Exact | Edit::Change) {
            p.first = None;
            p.canvas.clear_bindings();
        }
        destination(edit, p.input == current, p.first, p.home)
    });
    if let Some(pos) = pos {
        LOOK_AT_POSITION.call(m, [idler, pos.x as usize, pos.y as usize])?;
        WidgetPass::new(m, &active).window(root, false)?;
        reset();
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
        reset();
        return Ok(());
    }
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
    let mut page = PAGE
        .take()
        .filter(|p| p.list == list && p.canvas.owner().is_some_and(|(h, c)| h == host && c.same_context(&context)))
        .unwrap_or_else(|| Page { canvas: HostReconciler::default(), list, exact: false, input: GameText::empty(), first: None, home: None });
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
    page.home = results.and_then(|found| found.home);
    page.first = entries.first().map(|r| r.position);
    let mut view = page.canvas.begin_pass(&w, IdlerId::from_addr(at))?;
    for (name, action, enabled) in
        [(c"goto", Edit::First, page.first.is_some()), (c"button_home", Edit::Home, page.home.is_some()), (c"exact_checkbox", Edit::Exact, true)]
    {
        let mut node = ButtonNode::new(name, Click::Action { enabled, intent: action }, TipSpec::Empty);
        if action == Edit::Exact {
            node = node.frame(1 + i32::from(page.exact));
        }
        view.button(node)?;
    }
    view.list(b"provinces", b"province_finder_entry", 0..entries.len(), |row, i| {
        let entry = &entries[i];
        row.field(LabelNode::new(c"title", Some(entry.name.as_bytes()), TipSpec::Empty).row())?;
        row.icon(c"area_icon", None, TipSpec::Empty)?;
        row.button(ButtonNode::new(c"button", Click::Bound(Edit::Row(entry.position)), TipSpec::Empty))?;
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
    fn enter_and_row_click_reject_a_previous_edit() {
        let pos = Destination { x: 142, y: 67 };
        assert_eq!(destination(Edit::First, true, Some(pos), None), Some(pos));
        assert_eq!(destination(Edit::First, false, Some(pos), None), None);
        assert_eq!(destination(Edit::Row(pos), false, None, None), None);
        assert_eq!(destination(Edit::Change, true, Some(pos), None), None);
    }
}
