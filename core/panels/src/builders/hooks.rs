use super::*;
use crate::{
    layout::PROVINCE_SELECTABLE,
    layout::{MARKERS, MARKER_COUNT, MARKER_SIZE},
    publication::{ProvinceId, PublishedProvinces},
};
use eu4_harmony_core_native::objects::Application;
use eu4_harmony_core_native::{hooked_memory, mid_hook, objects::World, replace_hook};

pub(super) const LAYOUT_CONTENT_LIST: usize = 0x11c48f0;
const CONSTRUCTION_MARKER: usize = 0x800;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x81bec8, "49 89 86 00 11 00 00", "Install construction window").uses(&[MACRO]),
        Point::keep(0x828a4f, "49 8b 8e 00 11 00 00 48 8b 41 30 80 b8 f5 00 00 00 00", "Visible construction window").uses(&[MACRO, 0x30, GuiWindow::OPEN]),
        Point::keep(0x11ca0e2, "48 8b 43 08 8b 53 38", "Active construction tool").uses(&[TAB]),
        Point::keep(0x80a338, "48 89 86 78 16 00 00", "Install ledger").uses(&[InGameIdler::OVERLAY]),
        Point::keep(0x831720, "c6 81 a8 5b 00 00 01 c3", "Arm observer country-selection click").uses(&[OBSERVER_SELECT_COUNTRY]),
        Point::replace_hook(0x11c4390, "48 89 6c 24 18 57 48 83 ec 20", "Open construction tool", &OPEN),
        Point::replace_hook(LAYOUT_CONTENT_LIST, "40 57 48 83 ec 20 48 8b f9", "Refresh the secondary construction window", &SECONDARY),
        Point::replace_hook(0x11c5180, "48 89 5c 24 08 48 89 74 24 10", "Rebuild construction choices", &REBUILD),
        Point::replace_hook(0x11c4ad0, "48 89 5c 24 10 48 89 74 24 18", "Update construction window", &UPDATE),
        Point::mid_hook(0x123689c, "48 8b 05 d5 95 10 01", "Skip the mercenary map mode reset on ordered input", &MERCENARY_MAP)
            .uses(&[eu4_harmony_core_native::objects::campaign::globals::WORLD]),
        Point::keep(0x12368a3, "48 8b 88 00 1e 00 00", "Load the map manager before resetting the mercenary map mode").uses(&[World::MAP_MANAGER]),
        Point::keep(0x12368c3, "48 8b 5c 24 50 48 8b 74 24 58 48 83 c4 40 5f", "Restore registers after hiding the mercenary list"),
        Point::keep(0x12368d2, "c3", "Return after hiding the mercenary list"),
        Point::keep(0x13289c8, "41 8b 55 20", "Map icon province number").uses(&[0x20]),
        Point::mid_hook(0x13289cc, "b9 0b 00 00 00", "Remember the province for a construction icon", &MAP_PROVINCE),
        Point::replace_hook(0x11c9050, "48 89 5c 24 08 48 89 74 24 18", "Construction icon text and availability", &MAP_TEXT),
        Point::replace_hook(0x11c8190, "48 89 54 24 10 48 89 4c 24 08", "Construction map icon help", &MAP_HELP),
        Point::replace_hook(0x11c5460, "48 89 5c 24 10 48 89 74 24 18", "Construction help", &HELP),
        Point::replace_hook(0x118b950, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Ledger cell help", &LEDGER_HELP),
        Point::replace_hook(0x118c190, "48 89 5c 24 10 48 89 74 24 18", "Ledger page refresh", &REFRESH),
        Point::mid_hook(0x828a63, "4c 8b c2 48 8b d7", "Pick a construction destination", &PICK),
        Point::keep(0x828a69, "e8 82 ec 99 00", "Apply the construction tool"),
        Point::keep(0x10a4b0c, "49 8b 46 70 48 05 00 08 00 00 48 03 c6", "Pick the province construction marker").uses(&[MARKERS, CONSTRUCTION_MARKER]),
    ]
}
pub fn show(m: &Memory, owner: usize, index: u32) -> Result<()> {
    if owner == 0 || index as usize >= Tab::ALL.len() {
        return Ok(());
    }
    let root = m.ptr(owner + Kind::Builder.root())?;
    if root != 0 {
        m.write(owner + TAB, &index.to_le_bytes())?;
        let valid = || panels::uses_ordered_inputs() && m.ptr(owner + Kind::Builder.root()) == Ok(root);
        WidgetPass::new(m, &valid).slide_show(root)?;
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
// The GUI derives temporary construction highlights. Take the native
// no-change branch through the full epilogue after the list has closed.
mid_hook! {MERCENARY_MAP(ctx)->Native=0x12368a3,Done=0x12368c3=>{
    if panels::uses_ordered_inputs(){return Exit::Done}
    let m=hooked_memory();
    ctx.rax=m.ptr(m.at(eu4_harmony_core_native::objects::campaign::globals::WORLD)).unwrap_or_default();
    Exit::Native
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
    use crate::publication::{ScriptedHostScope, ScriptedProvince};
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
    crate::host().host_window_hover(m, HostWindowId::from_addr(window), out, key, ScriptedHostScope::new(viewer, viewer, ScriptedProvince::NONE))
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
            let display = hosts.get(&Kind::Builder)?;
            let host = &display.host;
            if host.owner != owner || !host.context.same_context(&lease.root()) {
                return None;
            }
            let ResolvedDemand::Builders(snapshot) = DEMANDS.read(&Kind::Builder, lease)? else { return None };
            let rows = snapshot.rows()?;
            let row = rows.get(*host.province_rows.get(&id)?)?;
            if row.province.get() != id {
                return None;
            }
            let c = row.choices.first()?;
            let allowed = c.order.is_some();
            let color: &[u8] = if allowed { b"\xa7G" } else { b"\xa7R" };
            let pair = match host.query.and_then(construction::tab)? {
                Tab::Cores => (
                    [format!("{}% ", c.gain / 1000).as_bytes(), b"\xa3icon_overextension_text"].concat(),
                    [color, c.cost.to_string().as_bytes(), b"\xa3adm"].concat(),
                ),
                Tab::Missionaries => {
                    let left = if c.gain < 1 { b"---\xa3time".to_vec() } else { [format!("{}", c.gain / 1000).as_bytes(), b"\xa3time"].concat() };
                    (left, [format!("{}% ", c.improvement_value / 1000).as_bytes(), b"\xa3change_religion_icon_text"].concat())
                }
                Tab::Culture => ([c.label.as_bytes(), b"\xa3time"].concat(), [color, c.cost.to_string().as_bytes(), b"\xa7!\xa3dip"].concat()),
                _ => return None,
            };
            Some((pair, allowed))
        })
    })
    .flatten();
    let Some(((a, b), allowed)) = values else { return Ok(false) };
    for (out, value) in [(left, a), (right, b)] {
        game_string::append_checked(m, out, &value)?;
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
    let Some(pos) = crate::host().game_cursor(m) else { return Ok(None) };
    let Some(id) = crate::host().province(m, idler, pos)? else { return Ok(None) };
    let target = panels::with_active_lease(|lease| {
        HOSTS.with_borrow(|hosts| {
            let display = hosts.get(&Kind::Builder)?;
            let host = &display.host;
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
// Resolve both selectable kinds by address arithmetic. Neither the event
// reference nor the province at the published origin is dereferenced.
fn marker_id(selectable: usize, base: usize, count: usize) -> Option<ProvinceId> {
    let offset = selectable.checked_sub(base)?.checked_sub(CONSTRUCTION_MARKER)?;
    let index = offset / MARKER_SIZE;
    if base == 0 || !offset.is_multiple_of(MARKER_SIZE) || index >= count {
        return None;
    }
    ProvinceId::new(u32::try_from(index).ok()?)
}

fn event_province(m: &Memory, provinces: &PublishedProvinces, selectable: usize) -> Result<Option<ProvinceId>> {
    let Some(reference) = selectable.checked_sub(PROVINCE_SELECTABLE) else { return Ok(None) };
    if let Some(id) = provinces.identify(reference) {
        return Ok(Some(id));
    }
    let Some(app) = Application::current(m)? else { return Ok(None) };
    let Some(map) = app.map(m)? else { return Ok(None) };
    Ok(marker_id(selectable, m.ptr(map.addr() + MARKERS)?, m.u32(map.addr() + MARKER_COUNT)? as usize).filter(|&id| provinces.get(id).is_some()))
}

// The native selectable and staged terrain click converge on the same
// published row. A confirmation keeps the chosen order through resorting.
pub fn pick_province(m: &Memory, idler: usize, lease: &PublicationLease<'_>, id: ProvinceId) -> Result<bool> {
    pick_destination(m, idler, lease, id, false)
}

// A released flagship marker must never start a different recruitment order.
pub(crate) fn pick_flagship(m: &Memory, idler: usize, lease: &PublicationLease<'_>, id: ProvinceId) -> Result<bool> {
    pick_destination(m, idler, lease, id, true)
}

fn pick_destination(m: &Memory, idler: usize, lease: &PublicationLease<'_>, id: ProvinceId, flagship_only: bool) -> Result<bool> {
    let target = HOSTS.with_borrow(|hosts| {
        let display = hosts.get(&Kind::Builder)?;
        let host = &display.host;
        let query = host.query.filter(|&q| construction::map_tool(q))?;
        if (flagship_only && query != Query::Flagship)
            || !host.context.same_context(&lease.root())
            || m.ptr(idler + MACRO) != Ok(host.owner)
            || m.ptr(host.owner + Kind::Builder.root()) != Ok(host.root.addr())
            || m.u8(host.root.addr() + GuiWindow::OPEN) != Ok(1)
            || m.i32(host.root.addr() + GuiWindow::SLIDE_STATE) == Ok(GuiWindow::SLIDE_CLOSING)
            || m.u32(host.owner + TAB) != Ok(construction::tab(query)? as u32)
        {
            return None;
        }
        let ResolvedDemand::Builders(snapshot) = DEMANDS.read(&Kind::Builder, lease)? else { return None };
        let rows = snapshot.rows()?;
        let row = rows.get(*host.province_rows.get(&id.get())?).filter(|row| row.province == id)?;
        let choice = row.choices.first()?;
        // Recruitment and company selection keep their menu rows instead of
        // per-province panel buttons. Use the order in the destination row.
        if matches!(query, Query::Flagship | Query::Hire(_) | Query::Recruit(_) | Query::SpecialLand { .. } | Query::SpecialNavy { .. } | Query::Train(_)) {
            return Some((query, None, choice));
        }
        let button = *host.targets.get(&id.get())?;
        if let Some(order) = choice.order.as_ref() {
            let (Intent::Order(actor, displayed) | Intent::Prompt(actor, displayed, _)) = display.canvas.intent(button)? else { return None };
            if displayed != order || Some(*actor) != lease.root().viewer.acting_country() {
                return None;
            }
        }
        Some((query, Some(button), choice))
    });
    let Some((query, button, choice)) = target else { return Ok(false) };
    let Some(order) = choice.order.as_ref() else { return Ok(true) };
    let Some(actor) = lease.root().viewer.acting_country() else { return Ok(true) };
    if query == Query::Flagship {
        flagship::open(m, idler, lease.root(), id)?;
    } else if let Some(prompt) = &choice.confirm {
        panels::map_prompts::confirm_domain(m, idler, lease.root(), actor, DomainCommand::Builders(order.clone()), (**prompt).clone(), None)?;
    } else if let Some(button) = button {
        if let Some(action) = panels::actions::published(button) {
            action.submit_receiver(m, button, None, idler);
        }
    } else {
        let command = crate::publication::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Builders(order.clone()) };
        panels::map_prompts::submit(lease.root(), [command]).map_err(|e| format!("recruitment admission {e:?}"))?;
        if matches!(query, Query::Hire(_)) {
            HOSTS.with_borrow_mut(|hosts| {
                if let Some(display) = hosts.get_mut(&Kind::Builder) {
                    display.host.select(Some(Query::Companies));
                }
            });
            invalidate();
        }
    }
    Ok(true)
}

fn pick(m: &Memory, idler: usize, owner: usize, selectable: usize) -> Result<bool> {
    if !panels::on_gui_thread() || idler == 0 || owner == 0 || m.ptr(idler + MACRO)? != owner {
        return Ok(false);
    }
    panels::with_active_lease(|lease| {
        let Some(id) = event_province(m, lease.provinces(), selectable)? else { return Ok(false) };
        pick_province(m, idler, lease, id)
    })
    .unwrap_or(Ok(false))
}
mid_hook! {PICK(ctx)->Native=0x828a69,Local=0x828a6e=>{
    if !panels::uses_ordered_inputs(){
        ctx.r8=ctx.rdx;
        ctx.rdx=ctx.rdi;
        return Exit::Native
    }
    let m=hooked_memory();
    if ctx.rdx!=0&&pick(&m,ctx.r14,ctx.rcx,ctx.rdi)==Ok(true){let _=m.write(ctx.rdx,&[1]);}
    Exit::Local
}}

#[cfg(test)]
#[test]
fn event_matches_the_published_province_or_its_marker_without_reading_the_cursor() {
    use crate::publication::{ContentKey, ProvinceStateFlags, ProvinceSummary, ProvinceVisibility, Revision, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::{application::globals::APP, Province},
        test_image::{Image, Object},
    };
    let _guard = panels::test_publication_lock();
    let bus = panels::panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
    let first = 0x10000;
    let id = ProvinceId::new(3).unwrap();
    bus.publish_initial(Revision::new(1), |builder| {
        builder.fill_provinces([ProvinceSummary {
            displayable_siege: None,
            id,
            owner: None,
            controller: None,
            base_tax_milli: 0,
            base_production_milli: 0,
            base_manpower_milli: 0,
            culture: ContentKey::new("english").unwrap(),
            state_flags: ProvinceStateFlags::from_bits(0),
            visibility: ProvinceVisibility::Visible,
        }])?;
        builder.bind_provinces(first, 5);
        Ok(())
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    let image = Image::new();
    let base = 0x20000;
    let map = Object::new(0x100).u64(MARKERS, base as u64).u32(MARKER_COUNT, 5);
    let app = Object::new(0x400).u64(Application::MAP, map.at() as u64);
    image.u64(APP, app.at() as u64);
    let resolve = |selectable| event_province(image.memory(), lease.provinces(), selectable).unwrap();
    let event = first + 3 * Province::SIZE + PROVINCE_SELECTABLE;
    assert_eq!(resolve(event), Some(id));
    assert_eq!(resolve(event + 1), None);
    assert_eq!(resolve(event - Province::SIZE), None);
    let marker = base + 3 * MARKER_SIZE + CONSTRUCTION_MARKER;
    assert_eq!(resolve(marker), Some(id));
    assert_eq!(resolve(marker + 1), None);
    assert_eq!(resolve(marker - MARKER_SIZE), None);
    assert_eq!(resolve(0), None);
}
