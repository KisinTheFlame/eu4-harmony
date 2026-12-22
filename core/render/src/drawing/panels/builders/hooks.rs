use super::*;
use eu4_harmony_core_native::{hooked_memory, mid_hook, replace_hook};
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x81bec8, "49 89 86 00 11 00 00", "Install construction window").uses(&[MACRO]),
        Point::keep(0x828a4f, "49 8b 8e 00 11 00 00 48 8b 41 30 80 b8 f5 00 00 00 00", "Visible construction window").uses(&[MACRO, 0x30, GuiWindow::OPEN]),
        Point::keep(0x11ca0e2, "48 8b 43 08 8b 53 38", "Active construction tool").uses(&[TAB]),
        Point::keep(0x80a338, "48 89 86 78 16 00 00", "Install ledger").uses(&[InGameIdler::OVERLAY]),
        Point::replace_hook(0x11c4390, "48 89 6c 24 18 57 48 83 ec 20", "Open construction tool", &OPEN),
        Point::replace_hook(0x11c48f0, "40 57 48 83 ec 20 48 8b f9", "Refresh the secondary construction window", &SECONDARY),
        Point::replace_hook(0x11c5180, "48 89 5c 24 08 48 89 74 24 10", "Rebuild construction choices", &REBUILD),
        Point::replace_hook(0x11c4ad0, "48 89 5c 24 10 48 89 74 24 18", "Update construction window", &UPDATE),
        Point::keep(0x13289c8, "41 8b 55 20", "Map icon province number").uses(&[0x20]),
        Point::mid_hook(0x13289cc, "b9 0b 00 00 00", "Remember the province for a construction icon", &MAP_PROVINCE),
        Point::replace_hook(0x11c9050, "48 89 5c 24 08 48 89 74 24 18", "Construction icon text and availability", &MAP_TEXT),
        Point::replace_hook(0x11c8190, "48 89 54 24 10 48 89 4c 24 08", "Construction map icon help", &MAP_HELP),
        Point::replace_hook(0x11c5460, "48 89 5c 24 10 48 89 74 24 18", "Construction help", &HELP),
        Point::replace_hook(0x118b950, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Ledger cell help", &LEDGER_HELP),
        Point::replace_hook(0x118c190, "48 89 5c 24 10 48 89 74 24 18", "Ledger page refresh", &REFRESH),
        Point::mid_hook(0x828a63, "4c 8b c2 48 8b d7", "Pick a construction destination", &PICK),
        Point::keep(0x828a69, "e8 82 ec 99 00", "Apply the construction tool"),
    ]
}
fn show(m: &Memory, owner: usize, index: u32) -> Result<()> {
    if owner == 0 || index as usize >= Tab::ALL.len() {
        return Ok(());
    }
    let root = m.ptr(owner + Kind::Builder.root())?;
    if root != 0 {
        m.write(owner + TAB, &index.to_le_bytes())?;
        let valid = || panels::uses_ordered_inputs() && m.ptr(owner + Kind::Builder.root()) == Ok(root);
        WidgetPass::new(m, &valid).window(root, true)?;
        invalidate();
    }
    Ok(())
}
replace_hook! {OPEN(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if !panels::on_gui_thread(){return Replace::Return}
    let _=show(&hooked_memory(),ctx.rcx,ctx.rdx as u32);
    Replace::Return
}}
replace_hook! {SECONDARY(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){invalidate();}
    Replace::Return
}}
replace_hook! {REBUILD(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    if panels::on_gui_thread(){invalidate();}
    Replace::Return
}}
replace_hook! {UPDATE(_ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    Replace::Return
}}
replace_hook! {REFRESH(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    let m=hooked_memory();
    if panels::on_gui_thread()&&ctx.rcx!=0&&m.u8(ctx.rcx+ledger::DIRTY)==Ok(1){
        let _=m.write(ctx.rcx+ledger::DIRTY,&[0]);
        invalidate()
    }
    Replace::Return
}}
// This method receives a single constructed string, unlike the aggregate
// used by the ordinary window help method.
fn help(m: &Memory, owner: usize, hit: usize, out: usize) -> Result<bool> {
    let key = DisplayedObjectId::from_addr(hit);
    if let Some(tip) = tooltips::lookup(key) {
        game_string::append_checked(m, out, &tip.main)?;
        return Ok(true);
    }
    let mut aggregate = [0usize; 10];
    let info = aggregate.as_mut_ptr() as usize;
    tooltips::owner_hover(owner, Kind::Builder.root(), info, hit, None);
    let main = game_string::read(m, info);
    let delayed = game_string::destroy_checked(m, info + game_string::OBJECT);
    game_string::destroy_checked(m, info)?;
    delayed?;
    let main = main?;
    if main.is_empty() {
        return Ok(false);
    }
    game_string::append_checked(m, out, &main)?;
    Ok(true)
}
replace_hook! {HELP(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=0;
    if panels::on_gui_thread()&&ctx.r8!=0&&ctx.rdx!=0{
        ctx.rax=usize::from(help(&hooked_memory(),ctx.rcx,ctx.rdx,ctx.r8)==Ok(true));
    }
    Replace::Return
}}
fn ledger_help(m: &Memory, owner: usize, hit: usize, out: usize) -> Result<bool> {
    use crate::drawing::publication::{ScriptedHostScope, ScriptedProvince};
    if owner == 0 || hit == 0 || out == 0 || !panels::on_gui_thread() {
        return Ok(false);
    }
    let key = DisplayedObjectId::from_addr(hit);
    if let Some(tip) = tooltips::lookup(key) {
        game_string::append_checked(m, out, &tip.main)?;
        game_string::append_checked(m, out + game_string::OBJECT, &tip.delayed)?;
        return Ok(true);
    }
    let Some(root) = panels::ordered_root() else { return Ok(false) };
    let viewer = root.viewer.seen_as();
    let window = m.ptr(owner + Kind::Ledger.root())?;
    if window == 0 || !viewer.valid() {
        return Ok(false);
    }
    crate::drawing::tooltip::host_window_hover(m, HostWindowId::from_addr(window), out, key, ScriptedHostScope::new(viewer, viewer, ScriptedProvince::NONE))
}
replace_hook! {LEDGER_HELP(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=usize::from(ledger_help(&hooked_memory(),ctx.rcx,ctx.rdx,ctx.r8)==Ok(true));
    Replace::Return
}}
// The map manager already has the province number in edx at the
// visibility test. Never dereference the province argument of MAP_TEXT.
thread_local! {static MAP_ID:std::cell::Cell<u32>=const{std::cell::Cell::new(0)};}
pub(super) fn reset() {
    MAP_ID.set(0);
}
mid_hook! {MAP_PROVINCE(ctx)->Resume=0x13289d1=>{
    if !panels::uses_ordered_inputs(){ctx.rcx=11;return Exit::Resume}
    ctx.rcx=11;
    if panels::on_gui_thread(){MAP_ID.set(ctx.rdx as u32);}
    Exit::Resume
}}
fn map_text(m: &Memory, owner: usize, left: usize, right: usize) -> Result<bool> {
    if !panels::on_gui_thread() || left == 0 || right == 0 {
        return Ok(false);
    }
    let id = MAP_ID.take();
    let values = panels::with_active_lease(|lease| {
        HOSTS.with_borrow(|hosts| {
            let host = hosts.get(&Kind::Builder)?;
            if host.owner != owner || !host.context.same_context(&lease.root()) {
                return None;
            }
            let ResolvedDemand::Builders(snapshot) = DEMANDS.read(&Kind::Builder, lease)? else { return None };
            let Snapshot::Provinces(rows) = snapshot.as_ref() else { return None };
            let row = rows.get(*host.province_rows.get(&id)?)?;
            if row.province.get() != id {
                return None;
            }
            let c = row.choices.first()?;
            let pair = match host.query.and_then(construction::tab)? {
                Tab::Cores => (
                    format!("{}% ", construction::amount(c.gain)).into_bytes(),
                    format!("{} ", c.cost).into_bytes(),
                    b"icon_overextension_text".as_slice(),
                    b"adm".as_slice(),
                ),
                Tab::Missionaries => (c.label.as_bytes().to_vec(), c.modifier.as_bytes().to_vec(), b"time".as_slice(), b"change_religion_icon_text".as_slice()),
                Tab::Culture => (c.label.as_bytes().to_vec(), c.cost.to_string().into_bytes(), b"time".as_slice(), b"dip".as_slice()),
                _ => return None,
            };
            Some((pair, c.order.is_some()))
        })
    })
    .flatten();
    let Some(((a, b, l, r), allowed)) = values else { return Ok(false) };
    for (out, value, icon) in [(left, a, l), (right, b, r)] {
        game_string::append_checked(m, out, &[value.as_slice(), &[0xa3], icon].concat())?;
    }
    Ok(allowed)
}
replace_hook! {MAP_TEXT(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=usize::from(map_text(&hooked_memory(),ctx.rcx,ctx.r8,ctx.r9)==Ok(true));
    Replace::Return
}}
fn destination(m: &Memory, idler: usize, owner: usize) -> Result<Option<DisplayedObjectId>> {
    if !panels::on_gui_thread() || idler == 0 {
        return Ok(None);
    }
    let Some(pos) = crate::input::game_cursor(m) else { return Ok(None) };
    let Some(id) = crate::drawing::meshes::picking::province(m, idler, pos)? else { return Ok(None) };
    let target = panels::with_active_lease(|lease| {
        HOSTS.with_borrow(|hosts| {
            let host = hosts.get(&Kind::Builder)?;
            if host.owner != owner
                || !host.context.same_context(&lease.root())
                || !matches!(DEMANDS.read(&Kind::Builder, lease), Some(ResolvedDemand::Builders(_)))
            {
                return None;
            }
            host.targets.get(&id.get()).copied()
        })
    })
    .flatten();
    Ok(target)
}
// The map manager passes uninitialized return buffer for two strings
// and the display flags. Construct both even when no province is selected.
fn map_help(m: &Memory, owner: usize, out: usize) -> Result<()> {
    for at in [out, out + game_string::OBJECT] {
        for (i, n) in game_string::empty().into_iter().enumerate() {
            m.write(at + 8 * i, &n.to_ne_bytes())?;
        }
    }
    m.write(out + 0x40, &0x01000001u32.to_ne_bytes())?;
    m.write(out + 0x44, &[0; 8])?;
    if panels::on_gui_thread() {
        if let Some(tip) = destination(m, panels::gui_idler_addr(), owner)?.and_then(tooltips::lookup) {
            game_string::append_checked(m, out, &tip.main)?;
            game_string::append_checked(m, out + game_string::OBJECT, &tip.delayed)?;
        }
    }
    Ok(())
}
replace_hook! {MAP_HELP(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=ctx.rdx;
    if ctx.rdx!=0{let _=map_help(&hooked_memory(),ctx.rcx,ctx.rdx);}
    Replace::Return
}}
fn pick(m: &Memory, idler: usize, owner: usize) -> Result<bool> {
    if !HOSTS.with_borrow(|hosts| {
        matches!(hosts.get(&Kind::Builder).and_then(|h| h.query), Some(Query::Recruit(_) | Query::Building(_) | Query::Hire(_) | Query::Train(_)))
    }) {
        return Ok(false);
    }
    let Some(button) = destination(m, idler, owner)? else { return Ok(false) };
    if let Some(action) = panels::actions::published(button) {
        action.submit_receiver(m, button, None, idler);
        return Ok(true);
    }
    Ok(false)
}
mid_hook! {PICK(ctx)->Native=0x828a69,Local=0x828a6e=>{
    if !panels::uses_ordered_inputs(){
        ctx.r8=ctx.rdx;
        ctx.rdx=ctx.rdi;
        return Exit::Native
    }
    let m=hooked_memory();
    if ctx.rdx!=0&&pick(&m,ctx.r14,ctx.rcx)==Ok(true){let _=m.write(ctx.rdx,&[1]);}
    Exit::Local
}}
