//! The construction categories use the first job of their kind in a
//! province. The displayed building/project name is not the sort key.
use super::*;
use eu4_harmony_core_native::objects::{Construction, UnitType};

static BUILDING_NAME: CheckedCall<3> = CheckedCall::direct(0x12ab576, "e8 15 4d f3 fe", "Building name in the destination province");
static COLONIST: CheckedCall<1> = CheckedCall::direct(0x12aaa85, "e8 a6 0f 77 ff", "Colonist assignment at the province");
static DEVELOPMENT: CheckedCall<2> = CheckedCall::direct(0x12aaed2, "e8 79 6f fb fe", "Colonist development chance");
static CHANCE: CheckedCall<4> = CheckedCall::direct(0x12aaee8, "e8 33 17 21 00", "Colored development chance");
static COST: CheckedCall<2> = CheckedCall::direct(0x12b8b1c, "e8 df 88 7b ff", "Diplomatic annexation cost");
pub(super) fn points() -> Vec<Point> {
    vec![
        COST.point(),
        Point::keep(0x12b8b0f, "41 6b 75 40 64 49 8b 55 18 49 8b 4d 10", "Annexation progress and parties").uses(&[0x40, 0x18, 0x10]),
        Point::keep(0xa6a663, "3d cd 2d 00 00 75 e3", "Annexation action").uses(&[0x2dcd]),
        BUILDING_NAME.point(),
        COLONIST.point(),
        DEVELOPMENT.point(),
        CHANCE.point(),
        Point::keep(0x12aaa9e, "ff 92 c0 00 00 00", "Colonist traveling").uses(&[0xc0]),
        Point::keep(0x12aaf3b, "ff 90 c8 00 00 00", "Settler chance").uses(&[0xc8]),
        Point::keep(0x12afd93, "ff 90 b8 00 00 00", "Construction completion fraction").uses(&[0xb8]),
        Point::keep(0x12a7d5d, "ff 50 70", "Construction class").uses(&[0x70]),
        Point::keep(0x12aca23, "49 8b 97 80 00 00 00 48 83 c2 30", "Great project display name").uses(&[Construction::MAKES, 0x30]),
        Point::keep(0x12aaead, "44 8b 76 08 41 81 fe c6 28 00 00 74 51 41 81 fe 15 39 00 00", "Settlement and expulsion jobs").uses(&[0x28c6, 0x3915]),
        Point::keep(0x12aa93a, "81 fb c6 28 00 00 74 1f 81 fb a2 38 00 00", "Cancelable colonist and settlement growth jobs").uses(&[0x28c6, 0x38a2]),
    ]
}

pub(super) struct Fields {
    pub label: GameText,
    pub info: GameText,
    pub frame: u8,
}

pub(super) fn days(end: i32, date: i32) -> i32 {
    end.div_euclid(24).saturating_sub(date.div_euclid(24))
}

pub(super) fn fields(m: &Memory, p: Province, job: Construction, category: OutlinerCategory, name: &GameText, date: i32) -> GResult<Fields> {
    let at = job.addr();
    let blocked = p.owner(m)?.index() != p.controller(m)?.index() && category == GreatProjects
        || (p.active_siege(m)? != 0 && !matches!(m.call(m.vslot(at, 0x70)?, &[at])? as u8, 0 | 1 | 11));
    let mut label = name.clone();
    let mut frame = 0;
    let mut bytes = vec![0xa7, if blocked { b'R' } else { b'W' }];
    let remaining = days(job.end(m)?, date);
    match category {
        ArmyRecruitments | NavyRecruitments => {
            frame = (m.u32(job.makes(m)? + UnitType::KIND)? + 1) as u8;
            let mut queued = 0;
            for item in p.constructions().read(m, 4096)? {
                if item.kind(m)? == 0x28c8
                    && item.country(m)?.index() == job.country(m)?.index()
                    && item.makes(m)? != 0
                    && (m.u32(item.makes(m)? + UnitType::KIND)? <= 2) == (category == ArmyRecruitments)
                {
                    queued += 1;
                }
            }
            bytes.extend(format!("{remaining}d").bytes());
            if queued > 1 {
                bytes.extend(format!(" (+{})", queued - 1).bytes());
            }
            return Ok(Fields { label, info: text(bytes)?, frame });
        }
        BuildingConstructions | GreatProjects => {
            let def = job.makes(m)?;
            if def != 0 {
                label = if category == GreatProjects {
                    text(game_string::read(m, def + 0x30)?)?
                } else {
                    text(game_string::written(m, |out| BUILDING_NAME.target().call(m, [def, out, p.addr()]))?.1)?
                };
            }
            bytes.extend(format!("{remaining}d").bytes());
        }
        CentralizeState => {
            bytes.clear();
            bytes.extend(format!("{remaining}d").bytes());
        }
        MissionaryConstructions => bytes.extend(format!("{:.1}%", p.missionary_progress(m)? as f32 / 1000.).bytes()),
        CoreConstructions | CultureConstructions => {
            let mut progress = 0i32;
            m.call(m.vslot(at, 0xb8)?, &[at, &raw mut progress as usize])?;
            bytes.extend(format!("{:.1}%", progress as f32 / 1000. * 100.).bytes());
        }
        _ => unreachable!(),
    }
    bytes.extend_from_slice(b"\xa7!");
    Ok(Fields { label, info: text(bytes)?, frame })
}

fn integration_percent(invested: i32, cost: i32) -> i32 {
    let value = invested.wrapping_mul(100);
    match (value, cost) {
        (0, 0) => 100000,
        (_, 0) => value,
        _ => value.wrapping_div(cost),
    }
}

impl Capture {
    pub(super) fn integration(&mut self, m: &Memory, actor: Tag, job: usize, kind: u32) -> GResult<()> {
        let from = Tag(m.ptr(job + 0x10)? as u64);
        let to = Tag(m.ptr(job + 0x18)? as u64);
        if !from.normal() || !to.normal() || (from.index() != actor.index() && to.index() != actor.index()) {
            return Ok(());
        }
        let outgoing = from.index() == actor.index();
        let other = if outgoing { to } else { from };
        let key = match (kind == 0x2dd5, outgoing) {
            (true, true) => c"OUT_IS_INTEGRATING",
            (true, false) => c"OUT_BEING_INTEGRATING",
            (false, true) => c"OUT_IS_ANNEXING",
            (false, false) => c"OUT_BEING_ANNEXED",
        };
        let letters = other.letters();
        let flag = [b'@', letters[0], letters[1], letters[2]];
        let label = text(game_string::localized_with(m, key.as_ptr() as usize, &[(c"COUNTRY", &flag)])?)?;
        let cost = COST.target().call(m, [from.0 as usize, to.0 as usize])? as i32;
        let percent = integration_percent(m.i32(job + 0x40)?, cost);
        let info = number(format!("{}{}.{}%", if percent < 0 { "-" } else { "" }, percent.unsigned_abs() / 1000, percent.unsigned_abs() / 100 % 10))?;
        self.push(AnnexIntegrate, Target::Country(other), label, info, Some((percent / 100).clamp(0, 1000) as u16), Open::Diplomacy(other))
    }

    pub(super) fn colonists(&mut self, m: &Memory, ctx: &World, c: Country) -> GResult<()> {
        let actor = c.tag(m)?;
        let pool = pool::published_entries(m, c, Kind::Colonist)?;
        for assignment in containers::items(m, c.addr() + 0x110, MAX_ITEMS)? {
            let Some(p) = Province::from_addr(m.ptr(assignment + Construction::PROVINCE)?) else { continue };
            let Some(province) = province_id(m, p)? else { continue };
            let Some(job) = Construction::from_addr(COLONIST.target().call(m, [p.addr()])?) else { continue };
            let at = job.addr();
            let mut envoy_id = None;
            for &envoy in &pool {
                if envoy != 0 && m.ptr(envoy + 0x10)? == assignment {
                    envoy_id = Some(m.u32(envoy + 0x44)?);
                    break;
                }
            }
            let kind = job.kind(m)?;
            let target = Target::Colonist { province, id: envoy_id, kind };
            let row_key = OutlinerRowKey { category: ColonistsEnroute, target };
            let traveling = m.call(m.vslot(at, 0xc0)?, &[at])? as u8 != 0;
            let info = if traveling {
                number(format!("{}d", days(job.end(m)?, ctx.date)))?
            } else if matches!(kind, 0x28c6 | 0x3915) {
                let mut chance = 0i32;
                m.call(m.vslot(at, 0xc8)?, &[at, &raw mut chance as usize, 0])?;
                number(format!("{}%", chance * 100 / 1000))?
            } else {
                let mut chance = 0i32;
                DEVELOPMENT.target().call(m, [&raw mut chance as usize, p.addr()])?;
                text(game_string::written(m, |out| CHANCE.target().call(m, [out, &raw const chance as usize, 1, 1]))?.1)?
            };
            self.push(ColonistsEnroute, target, name(m, p)?, info, None, Open::Province(province))?;
            if kind == 0x3915 && !traveling {
                self.decorate(row_key, name(m, p)?, 1);
            }
            if matches!(kind, 0x28c6 | 0x38a2) {
                let confirm = super::cancel_confirmation(m, ctx, p, actor, kind)?;
                self.set_confirmation(row_key, confirm)?;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integration_preserves_milli_percent_until_display() {
        assert_eq!(integration_percent(12345, 60), 20575);
        assert_eq!(integration_percent(0, 0), 100000);
        assert_eq!(integration_percent(500, 0), 50000);
    }
}
