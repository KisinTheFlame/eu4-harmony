//! Resolve GUI modes locally and movement through the pinned publication.
//! The native cursor update also follows live units and cannot run here.
use super::{
    meshes::picking,
    panels::{self, builders::MapBuilder, page_demand::PageDemands, PublicationLease},
    publication::{DemandKey, DemandScope, PureOperation, ResolvedDemand},
};
use eu4_harmony_core_base::{log_once, Result};
use eu4_harmony_core_domain::{
    builders::Query,
    dialogs::{self, MapTarget, Snapshot},
    MapUnitId, MapUnitKind,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{
        gui::{globals, hints, MouseInput},
        GuiElement, InGameIdler,
    },
    points::Point,
};

const HINTS_PICK_ACTIVE: usize = 0x230;
// Checked and redirected by the cursor repair at the mouse vtable.
const SET_CURSOR: usize = 0x20;
static CURSOR_DEMAND: PageDemands<()> = PageDemands::new();

pub(super) fn points() -> [Point; 4] {
    [
        Point::keep(0x116e938, "40 38 b0 a8 5b 00 00 74 0a be 1b 00 00 00", "observer country pick cursor")
            .uses(&[panels::builders::OBSERVER_SELECT_COUNTRY, 0x1b]),
        Point::keep(0x116e975, "80 b8 30 02 00 00 00 74 0a be 0a 00 00 00", "hints pick mode cursor").uses(&[HINTS_PICK_ACTIVE, 0x0a]),
        Point::keep(0x116e750, "48 83 ec 28 80 79 18 00 74 5b f3 0f 10 51 10", "marquee drag cursor check").uses(&[InGameIdler::SELECTION_ACTIVE, 0x10]),
        Point::keep(0x116e75f, "0f 57 c0 f3 0f 2a 41 1c f3 0f 10 59 14 0f 57 c9 f3 0f 2a 49 20", "marquee drag coordinates").uses(&[0x1c, 0x14, 0x20]),
    ]
}

pub(super) fn reset() {
    CURSOR_DEMAND.reset();
}

#[cfg(feature = "dev")]
pub(super) fn is_settled() -> bool {
    super::WORLD_EXECUTOR.acquire().is_none_or(|lease| !CURSOR_DEMAND.awaiting_publication(&(), &lease))
}

pub(super) fn sync_on_main(m: &Memory, idler: usize) {
    if !super::on_main() || !panels::uses_ordered_inputs() || idler == 0 {
        return;
    }
    if let Err(error) = index(m, idler).and_then(|idx| apply(m, idx)) {
        CURSOR_DEMAND.remove(&());
        log_once!("drawing: cursor update failed: {error}");
    }
}

fn apply(m: &Memory, idx: u8) -> Result<()> {
    let input = m.ptr(m.at(globals::INPUT))?;
    if input != 0 {
        let mouse = m.ptr(input + MouseInput::MOUSE_OBJECT)?;
        if mouse != 0 {
            m.call(m.vslot(mouse, SET_CURSOR)?, &[mouse, usize::from(idx)])?;
        }
    }
    Ok(())
}

fn local(idx: u8) -> u8 {
    CURSOR_DEMAND.remove(&());
    idx
}

fn index(m: &Memory, idler: usize) -> Result<u8> {
    if m.u8(idler + panels::builders::OBSERVER_SELECT_COUNTRY)? != 0 {
        return Ok(local(27));
    }
    if let Some(manager) = hints::manager(m).ok().filter(|&h| h != 0) {
        if m.u8(manager + HINTS_PICK_ACTIVE)? != 0 {
            return Ok(local(10));
        }
    }
    let selection = m.ptr(idler + InGameIdler::SELECTION)?;
    let marquee = selection != 0 && m.u8(selection + InGameIdler::SELECTION_ACTIVE)? != 0;
    if marquee {
        let dx = m.f32(selection + 0x10)? - m.i32(selection + 0x1c)? as f32;
        let dy = m.f32(selection + 0x14)? - m.i32(selection + 0x20)? as f32;
        if dx * dx + dy * dy >= 1.0 {
            return Ok(local(3));
        }
    }
    let read = |lease: &PublicationLease<'_>| published(m, idler, marquee, lease);
    if let Some(result) = panels::with_active_lease(read) {
        return result;
    }
    // Leave the loading cursor even before the first publication.
    let Some(lease) = super::WORLD_EXECUTOR.acquire() else { return Ok(local(0)) };
    read(&lease)
}

fn top_hit(m: &Memory) -> Option<usize> {
    super::HOOKS.get().and_then(|h| (h.hit_list_top_owner)(m).ok().flatten())
}

fn published(m: &Memory, idler: usize, marquee: bool, lease: &PublicationLease<'_>) -> Result<u8> {
    let p = lease.publication();
    let selected = if marquee { None } else { super::interaction::gui_selected_units(p).first().copied() };
    let Some(unit) = selected else {
        CURSOR_DEMAND.remove(&());
        return builder(m, idler, lease);
    };
    if top_hit(m).is_some() {
        return Ok(local(4));
    }
    let Some(pos) = crate::input::game_cursor(m) else { return Ok(local(4)) };
    let hits = picking::hits(m, idler, pos, pos, false, p)?;
    let stack = hits.and_then(|set| p.map_units().iter().find(|u| set.contains(&u.id)));
    let target = if let Some(u) = stack {
        MapTarget::Stack { province: u.province, unit: u.id.id, fleet: u.id.kind == MapUnitKind::Navy }
    } else if let Some(id) = picking::province(m, idler, pos)? {
        MapTarget::Province(id)
    } else {
        return Ok(local(4));
    };
    Ok(unit_index(lease, unit, target))
}

fn unit_index(lease: &PublicationLease<'_>, unit: MapUnitId, target: MapTarget) -> u8 {
    let key = DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(dialogs::Query::UnitCursor { unit, target }));
    if CURSOR_DEMAND.request((), lease.root(), key).is_err() {
        return local(4);
    }
    if let Some(ResolvedDemand::Dialogs(snapshot)) = CURSOR_DEMAND.read(&(), lease) {
        if let Snapshot::UnitCursor(idx) = snapshot.as_ref() {
            return *idx;
        }
    }
    4
}

fn builder(m: &Memory, idler: usize, lease: &PublicationLease<'_>) -> Result<u8> {
    let MapBuilder::Open(Some(rows)) = panels::builders::map_rows(m, idler, Some(lease))? else { return Ok(0) };
    if let Some(hit) = top_hit(m) {
        let name = m.call(m.vslot(hit, GuiElement::NAME)?, &[hit])?;
        if name == 0 || game_string::read(m, name)? != b"mapicon_macrointerface" {
            return Ok(0);
        }
    }
    let Some(pos) = crate::input::game_cursor(m) else { return Ok(0) };
    let Some(id) = picking::province(m, idler, pos)? else { return Ok(0) };
    let Some(prov) = lease.provinces().get(id) else { return Ok(0) };
    let row = rows.rows.iter().find(|row| row.province == id);
    let allowed = row.and_then(|r| r.choices.first()).is_some_and(|c| c.order.is_some());
    Ok(builder_index(rows.query, prov.owner != prov.controller, allowed, row.is_some_and(|r| r.queued_recruitment)))
}

// 0x833360 pairs each regular recruitment cursor with its queued variant.
fn builder_index(query: Query, occupied: bool, allowed: bool, queued: bool) -> u8 {
    match query {
        Query::Building(_) | Query::BuildingWithSubjects(_) | Query::Manufactory | Query::ManufactoryWithSubjects => match (occupied, allowed) {
            (true, _) => 5,
            (false, true) => 25,
            (false, false) => 26,
        },
        Query::Flagship | Query::Hire(_) if !allowed => 5,
        Query::Hire(_) => 20,
        Query::Recruit(category) | Query::SpecialLand { category, .. } | Query::SpecialNavy { category, .. } => {
            if !allowed {
                return 5;
            }
            let Some(&normal) = [20, 22, 24, 18, 16, 14, 12].get(usize::from(category)) else { return 5 };
            normal - u8::from(queued && matches!(query, Query::Recruit(_)))
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_domain::builders::CompanyId;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn only_regular_recruitment_uses_the_queued_cursor() {
        for (category, normal) in (0..=6).zip([20, 22, 24, 18, 16, 14, 12]) {
            let recruit = Query::Recruit(category);
            assert_eq!(builder_index(recruit, false, true, false), normal);
            assert_eq!(builder_index(recruit, false, true, true), normal - 1);
            assert_eq!(builder_index(recruit, false, false, true), 5);
            for query in [Query::SpecialLand { kind: 1, category }, Query::SpecialNavy { kind: 2, category }] {
                assert_eq!(builder_index(query, false, true, true), normal);
                assert_eq!(builder_index(query, false, false, false), 5);
            }
        }
        assert_eq!(builder_index(Query::Recruit(7), false, true, true), 5);
    }

    #[test]
    fn occupation_overrides_a_build_order() {
        for query in [Query::Building(1), Query::BuildingWithSubjects(1), Query::Manufactory, Query::ManufactoryWithSubjects] {
            assert_eq!(builder_index(query, true, true, false), 5);
            assert_eq!(builder_index(query, false, true, false), 25);
            assert_eq!(builder_index(query, false, false, false), 26);
        }
        for (query, allowed) in [(Query::Flagship, 0), (Query::Hire(CompanyId(1)), 20)] {
            assert_eq!(builder_index(query, false, true, false), allowed);
            assert_eq!(builder_index(query, false, false, false), 5);
        }
        assert_eq!(builder_index(Query::Estates, false, true, false), 0);
    }

    #[test]
    fn changing_targets_does_not_reuse_a_published_attack_cursor() {
        use crate::drawing::publication::{SimulationCompletion, SimulationWork};
        use eu4_harmony_core_domain::{ProvinceId, Tag};

        let _lock = panels::test_publication_lock();
        let bus = panels::world_executor();
        bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        bus.publish_initial(panels::Revision::new(1), |_| Ok(())).unwrap();
        let unit = MapUnitId { kind: MapUnitKind::Army, id: 1 };
        let province = |id| MapTarget::Province(ProvinceId::new(id).unwrap());
        let read = |id| unit_index(&bus.acquire().unwrap(), unit, province(id));
        assert_eq!(read(1), 4);
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected cursor query") };
        let key = task.queries.pop().unwrap();
        assert_eq!(key, DemandKey::new(DemandScope::Viewer, PureOperation::Dialogs(dialogs::Query::UnitCursor { unit, target: province(1) })));
        task.build.builder().insert_demand(key, ResolvedDemand::Dialogs(Box::new(Snapshot::UnitCursor(7)))).unwrap();
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        assert_eq!(read(1), 7);
        assert_eq!(read(2), 4);
        reset();
        assert!(CURSOR_DEMAND.read(&(), &bus.acquire().unwrap()).is_none());
    }

    #[test]
    fn gui_modes_take_priority_and_the_mouse_leaves_busy_before_publication() {
        extern "C" fn set_cursor(mouse: usize, idx: usize) {
            let m = Memory { base: 0 };
            m.write(mouse + MouseInput::CURRENT_CURSOR, &(idx as i32).to_le_bytes()).unwrap();
        }
        let _lock = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let mouse =
            Object::new(0x100).i32(MouseInput::CURRENT_CURSOR, 1).points_to(0, Object::new(SET_CURSOR + 8).u64(SET_CURSOR, set_cursor as *const () as u64));
        let input = Object::new(16).u64(MouseInput::MOUSE_OBJECT, mouse.at() as u64);
        let manager = Object::new(HINTS_PICK_ACTIVE + 1).u8(HINTS_PICK_ACTIVE, 1);
        image.u64(globals::INPUT, input.at() as u64).i32(hints::MANAGER_LOAD + 3, 0).u64(hints::MANAGER_LOAD + 7, manager.at() as u64);
        let selection = Object::new(0x28).u8(InGameIdler::SELECTION_ACTIVE, 1).u32(0x14, 3.0f32.to_bits()).i32(0x20, 4);
        let idler = Object::new(panels::builders::OBSERVER_SELECT_COUNTRY + 1)
            .u8(panels::builders::OBSERVER_SELECT_COUNTRY, 1)
            .u64(InGameIdler::SELECTION, selection.at() as u64);
        assert_eq!(index(m, idler.at()), Ok(27));
        idler.set(panels::builders::OBSERVER_SELECT_COUNTRY, &[0]);
        assert_eq!(index(m, idler.at()), Ok(10));
        manager.set(HINTS_PICK_ACTIVE, &[0]);
        assert_eq!(index(m, idler.at()), Ok(3));
        selection.set(0x14, &3.5f32.to_le_bytes());
        let normal = index(m, idler.at()).unwrap();
        assert_eq!(normal, 0);
        apply(m, normal).unwrap();
        assert_eq!(m.i32(mouse.at() + MouseInput::CURRENT_CURSOR), Ok(0));
        apply(m, 27).unwrap();
        assert_eq!(m.i32(mouse.at() + MouseInput::CURRENT_CURSOR), Ok(27));
    }
}
