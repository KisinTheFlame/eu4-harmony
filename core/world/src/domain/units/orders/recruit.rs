//! The panel recruits one unit template at the chosen construction site.
//! Borrow the template only while the native writer serializes the order.
use super::*;
use crate::domain::builders::{ARMY_CLASS as ARMY, NAVY_CLASS as NAVY};
use eu4_harmony_core_native::game_heap;
const BUILD: usize = 0x1c4dea8;
static SITE: CheckedCall<4> = CheckedCall::direct(0x1454eff, "e8 0c 30 92 ff", "Find the reinforcement site, cost and refusal");
static LIMIT: CheckedCall<3> = CheckedCall::direct(0x1455169, "e8 f2 54 ef fe", "Reinforcement force limit breakdown");
pub(crate) fn points() -> Vec<Point> {
    vec![
        SITE.point(),
        LIMIT.point(),
        Point::keep(0x1454f17, "ff 50 40", "Reinforcement unit name").uses(&[0x40]),
        Point::keep(0x14560a1, "41 ff 50 68", "Valid unit type").uses(&[0x68]),
        Point::keep(0x1456164, "ff 90 30 01 00 00", "Unit accepts reinforcements").uses(&[0x130]),
        Point::keep(0x1456c28, "48 89 7c 24 50 48 89 5c 24 58 48 89 4d 87 89 75 8f 66 c7 45 93 00 01", "Construction site search options"),
        Point::keep(0x1456dfd, "48 8d 05 c4 78 7f 00 48 89 06 89 7e 38 8b 44 24 30 89 46 3c 8b 44 24 34 89 46 40", "Regiment template counts").uses(&[ARMY]),
        Point::keep(
            0x1456fbb,
            "48 8d 05 5e 76 7f 00 48 89 06 8b 44 24 3c 89 46 38 8b 44 24 40 89 46 3c 8b 44 24 44 89 46 40 8b 44 24 48 89 46 44",
            "Ship template counts",
        )
        .uses(&[NAVY]),
        Point::keep(0x1456ed9, "4c 8d 15 c8 6f 7f 00 4c 89 13 44 89 43 58 44 89 4b 78", "Recruitment order, destination and mission").uses(&[BUILD]),
        Point::keep(
            0x14570ba,
            "48 89 43 70 48 89 73 68 48 89 4b 5c 89 53 54 c7 43 50 01 00 00 00 48 c7 43 48 ff ff 00 00 c7 43 44 9b 30 00 00",
            "Recruit a template into the selected unit",
        )
        .uses(&[0x309b]),
        Point::keep(0x14570fe, "ff 50 40", "Check reinforcement order").uses(&[0x40]),
    ]
}
#[repr(C)]
pub(super) struct Search {
    pub(super) country: usize,
    pub(super) model: usize,
    pub(super) location: usize,
    pub(super) flags: [u8; 8],
}
#[repr(C)]
pub(super) struct Template {
    pub(super) class: usize,
    pub(super) marker: u64,
    pub(super) name: [usize; 4],
    pub(super) size: u32,
    pub(super) flag: u32,
    pub(super) counts: [u32; 4],
}
#[repr(C)]
struct Build {
    class: usize,
    marker: u64,
    flags: u64,
    name: [usize; 4],
    stamp: i32,
    zero: [u8; 8],
    token: u32,
    sender: u64,
    count: u32,
    province: i32,
    destination: i32,
    unit: [u32; 2],
    padding: u32,
    template: usize,
    country: u64,
    mission: i32,
    reserved: u32,
}
pub(super) fn conform_order(m: &Memory, u: Unit, template: usize, province: i32, destination_id: u64, mission: i32) -> Result<String, String> {
    let destination = u.location(m)?.ok_or("missing template destination")?.id(m)?;
    let mut order = Build {
        class: m.at(BUILD),
        marker: 0x165,
        flags: 0,
        name: game_string::empty(),
        stamp: -1,
        zero: [0; 8],
        token: 0x309b,
        sender: 0xffff,
        count: 2,
        province,
        destination,
        unit: [destination_id as u32, (destination_id >> 32) as u32],
        padding: 0,
        template,
        country: u.owner(m)?.0,
        mission,
        reserved: 0,
    };
    crate::commands::text(m, &raw mut order as usize).map_err(|e| e.message)
}
pub(super) fn counts(kind: usize) -> [u32; 4] {
    let mut a = [0; 4];
    a[if kind >= 3 { kind - 3 } else { kind }] = 1;
    a
}
pub(crate) fn choices(m: &Memory, c: Country, u: Unit, id: MapUnitId, out: &mut Vec<Choice>) -> GResult<()> {
    if u.company(m)? != 0 || movement::SETTING.call(m, [m.at(crate::domain::internal::scales::ESTATES)])? as u8 == 0 {
        return Ok(());
    }
    let Some(location) = u.location(m)? else { return Ok(()) };
    let owner = u.owner(m)?;
    let naval = id.kind == MapUnitKind::Navy;
    let limit = game_string::written(m, |out| LIMIT.target().call(m, [c.addr(), out, usize::from(!naval)]))?.1;
    out.push(Choice {
        action: Action::RecruitmentBusy,
        enabled: false,
        active: false,
        command: None,
        help: text(tooltips::localized(m, c"BUILD_TO_ARMY_BUSY")?)?,
        delayed: text(limit.clone())?,
        confirm: None,
    });
    for kind in if naval { 3..7 } else { 0..3 } {
        let Some(model) = c.unit_types().get(m, kind)? else { continue };
        if m.call(m.vslot(model.addr(), 0x68)?, &[model.addr()])? as u8 == 0 {
            continue;
        }
        let action = Action::Reinforce(kind);
        let search = Search { country: c.addr(), model: model.addr(), location: location.addr(), flags: [0, 0, 0, 0, 0, 1, 0, 0] };
        let mut sites = [0usize; 3];
        let mut cost = 0i32;
        let result = game_string::written(m, |t| {
            if m.call(m.vslot(u.addr(), 0x130)?, &[u.addr(), model.addr(), t])? as u8 == 0 {
                return Ok(0usize);
            }
            SITE.target().call(m, [std::ptr::from_ref(&search) as usize, sites.as_mut_ptr() as usize, std::ptr::from_mut(&mut cost) as usize, t])
        });
        game_heap::free_vector(m, sites)?;
        let (site, reason) = result?;
        let mut help = reason;
        let mut delayed = Vec::new();
        let mut command = None;
        if let Some(p) = Province::from_addr(site) {
            use crate::economy::{localized, Value::Text};
            let name = display::render(m, model.addr(), 0x40)?;
            help = localized(m, c"BUILD_TO_ARMY", [(c"NAME", Text(name.as_bytes()))])?.into_bytes();
            delayed.extend(tooltips::localized(m, if naval { c"BUILD_TO_ARMY_DESC_NAVY" } else { c"BUILD_TO_ARMY_DESC" })?);
            delayed.extend(b"\n\n");
            delayed.extend(tooltips::localized(m, if naval { c"BUILD_TO_ARMY_SHIFT_NAVY" } else { c"BUILD_TO_ARMY_SHIFT" })?);
            delayed.extend(b"\n\n");
            let price = display::fixed(m, cost, 0)?;
            delayed.extend(localized(m, c"UNIT_BUILD_COST", [(c"VAL", Text(price.as_bytes()))])?.as_bytes());
            let task = u.task(m)?;
            let mission = if naval && task != 0 { m.call(m.vslot(task, 0x50)?, &[task])? as i32 } else { 0 };
            let destination = location.id(m)?;
            let province = p.id(m)?;
            let written = game_string::with_string(m, b"unit_view_template", |name| {
                let template = Template {
                    class: if naval { m.at(NAVY) } else { m.at(ARMY) },
                    marker: 0x165,
                    name: [m.ptr(name)?, m.ptr(name + 8)?, m.ptr(name + 16)?, m.ptr(name + 24)?],
                    size: 1,
                    flag: 0,
                    counts: counts(kind),
                };
                let mut order = Build {
                    class: m.at(BUILD),
                    marker: 0x165,
                    flags: 0,
                    name: game_string::empty(),
                    stamp: -1,
                    zero: [0; 8],
                    token: 0x309b,
                    sender: 0xffff,
                    count: 1,
                    province,
                    destination,
                    unit: [id.id as u32, (id.id >> 32) as u32],
                    padding: 0,
                    template: std::ptr::from_ref(&template) as usize,
                    country: owner.0,
                    mission,
                    reserved: 0,
                };
                let raw = std::ptr::from_mut(&mut order) as usize;
                crate::commands::text(m, raw).map_err(|e| e.message)
            })?;
            if let Ok(check) = NativeCommand::from_written(m, &written) {
                check.destroy_locally()?;
                command = Some(Command {
                    created: None,
                    transfer: Box::default(),
                    areas: Box::default(),
                    action,
                    targets: Box::new([id]),
                    previous: cost as u64,
                    written: text(written.into_bytes())?,
                });
            }
        }
        delayed.push(b'\n');
        delayed.extend(&limit);
        out.push(Choice { action, enabled: command.is_some(), active: false, command, help: text(help)?, delayed: text(delayed)?, confirm: None });
    }
    Ok(())
}
#[test]
fn template_layout_and_categories() {
    assert_eq!(std::mem::offset_of!(Build, template), 0x68);
    assert_eq!(size_of::<Build>(), 0x80);
    assert_eq!(size_of::<Template>(), 0x48);
    for kind in 0..7 {
        let c = counts(kind);
        assert_eq!(c.iter().sum::<u32>(), 1);
        assert_eq!(c[if kind < 3 { kind } else { kind - 3 }], 1);
    }
}
