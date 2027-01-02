//! Values read by the unit holder after placement. All native queries run
//! during simulation capture, including those concerning other units here.
use super::*;
use domain::CheckedCall;
use eu4_harmony_core_native::{
    objects::{army_rva, campaign::globals},
    points::Point,
};

static MAXIMUM: CheckedCall<4> = CheckedCall::direct(0x133226b, "e8 a0 aa a1 ff", "Company morale ceiling");
static AVERAGE: CheckedCall<2> = CheckedCall::direct(0x13338e8, "e8 f3 85 a1 ff", "Representative regiment strength");
static MOVE_COST: CheckedCall<3> = CheckedCall::direct(0x13323b8, "e8 d3 cf a1 ff", "Cost to the next province");
static MOVE_DONE: CheckedCall<2> = CheckedCall::direct(0x133239c, "e8 0f cf a1 ff", "Attached unit movement progress");
static REBEL_SUPPORT: CheckedCall<2> = CheckedCall::direct(0x1333211, "e8 4a 2d 76 ff", "Viewer supports this rebel faction");
static SETTING: CheckedCall<1> = CheckedCall::direct(0x13332f2, "e8 79 c9 d9 fe", "Condottieri enabled");
static BLOCKADE_COST: CheckedCall<3> = CheckedCall::direct(0x13328dd, "e8 9e a7 6e ff", "Required blockade power");
static BLOCKADE_POWER: CheckedCall<4> = CheckedCall::direct(0x13328b6, "e8 45 f4 5d ff", "Stationary fleet blockade power");
static LEADER_SCORE: CheckedCall<2> = CheckedCall::direct(0x1332728, "e8 03 01 53 ff", "Rank the leaders traveling together");
const LOW: usize = 0x1333d9a;
const CONDOTTIERI: usize = 0x13332eb;

pub(in crate::drawing::scene) fn points() -> Vec<Point> {
    vec![
        MAXIMUM.point(),
        AVERAGE.point(),
        MOVE_COST.point(),
        MOVE_DONE.point(),
        REBEL_SUPPORT.point(),
        SETTING.point(),
        BLOCKADE_COST.point(),
        BLOCKADE_POWER.point(),
        LEADER_SCORE.point(),
        Point::keep(0x1332632, "41 80 7c 24 08 00 0f 85 17 01 00 00", "Selected units keep their own leader").uses(&[Unit::SELECTED]),
        Point::keep(0x1332680, "41 39 b4 24 10 01 00 00 7e 1c 49 8b 84 24 00 01 00 00 48 63 10", "First destination of the representative"),
        Point::keep(
            0x13326cf,
            "4c 3b f0 75 66 48 8b 03 4c 8b b0 d8 00 00 00 4d 85 f6 74 57 49 8b 06 49 8b ce ff 50 50 84 c0 74 4a",
            "Match destinations and reject the null leader",
        )
        .uses(&[Leader::REAL]),
        Point::keep(
            0x13326fc,
            "41 3a c5 75 39 48 8b 03 48 8b 88 d0 00 00 00 48 c1 e9 20 49 8b 84 24 d0 00 00 00 48 c1 e8 20 66 3b c8 75 1a",
            "Match unit type and owner for leader stars",
        ),
        Point::keep(0x1334356, "0f b7 55 d0 66 ff c2 48 8b c8 41 ff d0", "Land siege frames are one-based"),
        Point::keep(LOW, "44 3b 2d b7 9c 00 01", "Absolute army morale threshold"),
        Point::keep(CONDOTTIERI, "48 8d 0d 4a cc 00 01", "Condottieri switch for unit relations"),
        Point::keep(0x13322b5, "8b 81 74 98 00 00 eb 06 8b 81 7c 98 00 00", "Regular army and navy morale ceilings"),
        Point::keep(0x1332463, "8b 81 0c 0e 00 00", "Army maintenance for yellow morale"),
        Point::keep(0x133247e, "8b 81 10 0e 00 00", "Fleet maintenance for yellow morale"),
        Point::keep(0x1333afb, "80 b8 67 1e 00 00 00", "Player tag validity for maintenance visibility"),
        Point::keep(0x1333201, "49 8b 8c 24 88 01 00 00", "Unit rebel faction"),
        Point::keep(0x133321a, "49 8b 84 24 e0 00 00 00", "Rebel unit patron"),
        Point::keep(0x1333361, "ff 90 38 01 00 00", "Military tag for rented armies").uses(&[Unit::MILITARY_TAG]),
        Point::keep(0x1334105, "48 8b 48 30 48 8b 89 70 04 00 00", "Besieged province and controller"),
        Point::keep(0x1332877, "66 83 7c c8 1c 00", "Fleet cooperation for blockades"),
    ]
}

// Both instructions reference settings also used by the country and unit panels.
fn setting(m: &Memory, site: usize) -> Result<usize> {
    let end = m.at(site) + 7;
    Ok(end.wrapping_add_signed(m.i32(end - 4)? as isize))
}

pub(super) fn full_strength(m: &Memory, u: usize) -> Result<bool> {
    let mut average = 0i32;
    AVERAGE.target().call(m, [u, &raw mut average as usize])?;
    Ok(average == 1000)
}

// An unselected representative borrows the highest positive score among
// units of the same kind and owner with the same first destination.
pub(super) fn leader_stars(m: &Memory, province: Province, unit: Unit) -> Result<Option<i32>> {
    let destination = |u: Unit| -> Result<Option<i32>> {
        if u.path().count(m)? <= 0 {
            return Ok(None);
        }
        Ok(Some(m.i32(u.path().head(m)?)?))
    };
    let to = destination(unit)?;
    let navy = method(m, unit.addr(), 0x88)? as u8;
    let owner = unit.owner(m)?.index();
    let mut best = None;
    let mut score = 0;
    for other in province.units().read(m, containers::MOST)? {
        let Some(leader) = other.leader(m)? else { continue };
        if other.owner(m)?.index() != owner
            || destination(other)? != to
            || method(m, other.addr(), 0x88)? as u8 != navy
            || method(m, leader.addr(), Leader::REAL)? as u8 == 0
        {
            continue;
        }
        let mut value = 0i32;
        LEADER_SCORE.target().call(m, [leader.addr(), &raw mut value as usize])?;
        if value > score {
            score = value;
            best = Some(leader);
        }
    }
    stars(m, best)
}

fn morale_frame(now: i32, maximum: i32) -> i32 {
    let ratio = (i64::from(now) * 1000).checked_div(i64::from(maximum.max(now))).unwrap_or(-1);
    ((ratio + 5) / 10).clamp(0, 100) as i32
}

fn past_halfway(m: &Memory, unit: Unit) -> Result<bool> {
    if unit.path().count(m)? == 0 {
        return Ok(false);
    }
    let mut done = 0i32;
    if let Some(parent) = unit.attached_to(m)? {
        MOVE_DONE.target().call(m, [parent.addr(), &raw mut done as usize])?;
    } else {
        done = m.i32(unit.addr() + 0x130)?;
    }
    let mut cost = 0i32;
    MOVE_COST.target().call(m, [unit.addr(), &raw mut cost as usize, 0])?;
    Ok(done > cost / 2)
}

pub(super) fn morale(src: &Source, unit: Unit, army: bool, icon: &mut MapIcon) -> Result<()> {
    let m = src.m;
    let owner = unit.owner(m)?;
    let country = src.country(owner);
    let mut now = 0i32;
    let mut maximum = 0i32;
    army_rva::MORALE.call(m, [unit.addr(), &raw mut now as usize, 1])?;
    let company = unit.company(m)? != 0;
    if company || country == 0 {
        MAXIMUM.target().call(m, [unit.addr(), &raw mut maximum as usize, 1, 0])?;
    } else {
        maximum = m.i32(country + if army { 0x9874 } else { 0x987c })?;
    }
    let yellow = !company
        && country != 0
        && m.i32(country + if army { 0xe0c } else { 0xe10 })? < 1000
        && (owner.index() == src.viewer.index() || !src.ctx.player.own().valid());
    let frame = morale_frame(now, maximum);
    icon.fields.push(Field::BarFrame(c"unit_panel_moral_bar", (!yellow).then_some(frame)));
    icon.fields.push(Field::BarFrame(c"unit_panel_moral_bar_yellow", yellow.then_some(frame)));
    icon.show(c"unit_low_morale_icon", past_halfway(m, unit)? || army && now < m.i32(setting(m, LOW)?)?);
    Ok(())
}

fn supports(src: &Source, unit: Unit) -> Result<bool> {
    let faction = src.m.ptr(unit.addr() + 0x188)?;
    Ok(faction != 0 && REBEL_SUPPORT.target().call(src.m, [faction, src.viewer.0 as usize])? as u8 != 0)
}

fn access(src: &Source, from: Tag, to: Tag) -> Result<bool> {
    let country = src.country(from);
    Ok(country != 0 && functions::COUNTRY_ACCESS.call(src.m, [country, to.0 as usize, 0, 0, 0])? as u8 != 0)
}

fn hostile(src: &Source, from: Tag, to: Tag) -> Result<bool> {
    if from.index() == to.index() {
        return Ok(false);
    }
    let c = src.country(from);
    if c != 0 && GameFunction::at(points::RELATIONSHIP).call(src.m, [c + 0x14f8, to.0 as usize])? as u8 != 0 {
        return Ok(true);
    }
    for at in globals::SPECIAL_COUNTRIES {
        let index = src.m.i32(src.m.at(at))?;
        if index == i32::from(from.index()) || index == i32::from(to.index()) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn relation_frame(src: &Source, unit: Unit, army: bool) -> Result<i32> {
    let m = src.m;
    let owner = unit.owner(m)?;
    let viewer = src.viewer;
    if owner.index() == viewer.index() {
        return Ok(1);
    }
    if let Some(hired) = employer(m, unit.addr(), army)? {
        if hired.index() == viewer.index() || access(src, viewer, hired)? {
            return Ok(2);
        }
        if hostile(src, viewer, hired)? {
            return Ok(4);
        }
    } else {
        if i32::from(owner.index()) == m.i32(m.at(globals::SPECIAL_COUNTRIES[0]))? {
            return Ok(if supports(src, unit)? || Tag(m.u64(unit.addr() + 0xe0)?).index() == viewer.index() { 2 } else { 4 });
        }
        if hostile(src, viewer, owner)? {
            return Ok(4);
        }
        if access(src, viewer, owner)? {
            return Ok(2);
        }
    }
    let c = src.country(viewer);
    if army && c != 0 && SETTING.target().call(m, [setting(m, CONDOTTIERI)?])? as u8 != 0 {
        let mut tag = 0u64;
        m.call(m.vslot(unit.addr(), Unit::MILITARY_TAG)?, &[unit.addr(), &raw mut tag as usize])?;
        for ally in span(m, c + 0x1a30, 8)? {
            if hostile(src, Tag(m.u64(ally)?), Tag(tag))? {
                return Ok(5);
            }
        }
    }
    Ok(3)
}

#[derive(Default)]
struct Groups([usize; 4]);
impl Groups {
    fn add(&mut self, frame: i32) {
        if let Some(count) = self.0.get_mut((frame - 1) as usize) {
            *count += 1;
        }
    }

    fn fill(mut self, icon: &mut MapIcon, army: bool, count: usize) {
        let names = [c"unitgroup_icon_1", c"unitgroup_icon_2", c"unitgroup_icon_3", c"unitgroup_icon_4", c"unitgroup_icon_5", c"unitgroup_icon_6"];
        let last = if army { 5 } else { 4 };
        for (i, name) in names.into_iter().filter(|&n| army || n != c"unitgroup_icon_5").enumerate() {
            let frame = if count < 2 || i >= count {
                None
            } else if i == last {
                Some(6)
            } else {
                self.0.iter().position(|&n| n > 0).map(|bucket| {
                    self.0[bucket] -= 1;
                    bucket as i32 + 1
                })
            };
            if frame == Some(1) {
                // Own units always come first. The GUI can change their
                // selection while the simulation publication stays frozen.
                icon.fields.push(Field::OwnGroup(name, i));
            } else {
                icon.sprite(name, frame);
            }
        }
    }
}

pub(super) fn stack(src: &Source, p: Province, unit: Unit, slot: u8, army: bool, icon: &mut MapIcon) -> Result<()> {
    let m = src.m;
    let relation = relation_frame(src, unit, army)?;
    icon.sprite(c"unit_panel_relation", Some(relation));
    // Native counts every matching slot in the province, including units
    // without an actionable identity. The final shield is an overflow mark.
    let mut groups = Groups::default();
    let mut count = 0;
    if p.units().count(m)? > 1 {
        for other in p.units().read(m, containers::MOST)? {
            if place::SLOT.call(m, [other.addr()])? as u32 == u32::from(slot) {
                let frame = if other == unit { relation } else { relation_frame(src, other, army)? };
                if frame == 1 {
                    if let Some(id) = game::commands::movement::identity(m, other).map_err(|e| format!("{e:?}"))? {
                        icon.units.push(id);
                    }
                }
                groups.add(frame);
                count += 1;
            }
        }
    }
    groups.fill(icon, army, count);
    Ok(())
}

fn siege_visible(src: &Source, unit: Unit, province: Province) -> Result<bool> {
    let m = src.m;
    let viewer = src.viewer;
    let controller = province.controller(m)?;
    let owner = unit.owner(m)?;
    let c = src.country(controller);
    Ok(viewer.kind() == 7
        || controller.index() == viewer.index()
        || c != 0 && m.u8(c + 0x18f7)? != 0
        || access(src, controller, viewer)?
        || owner.index() == viewer.index()
        || employer(m, unit.addr(), true)?.is_some_and(|tag| tag.index() == viewer.index())
        || access(src, owner, viewer)?
        || access(src, province.owner(m)?, viewer)?
        || supports(src, unit)?)
}

fn blockade_percent(power: i64, cost: i32) -> Option<i32> {
    let ratio = power.checked_div(i64::from(cost))?;
    (ratio > 0).then(|| (ratio / 10).clamp(1, 100) as i32)
}

fn blockade(src: &Source, unit: Unit, navy: usize) -> Result<Option<i32>> {
    let m = src.m;
    let Some(p) = unit.location(m)? else { return Ok(None) };
    let cost = BLOCKADE_COST.target().call(m, [p.addr(), navy, 1])? as i32;
    if cost <= 0 {
        return Ok(None);
    }
    let owner = unit.owner(m)?;
    let country = game::country(m, src.ctx, owner).ok();
    let mut total = 0i64;
    for fleet in p.units().read(m, containers::MOST)? {
        if method(m, fleet.addr(), 0x88)? as u8 == 0 || fleet.path().count(m)? != 0 {
            continue;
        }
        let other = fleet.owner(m)?.index();
        if other != owner.index() {
            let Some(c) = country else { continue };
            let Some(relation) = c.relations().get(m, other as usize, 32768)? else { continue };
            if m.u16(relation.addr() + 0x1c)? == 0 {
                continue;
            }
        }
        let mut power = 0i32;
        BLOCKADE_POWER.target().call(m, [method(m, fleet.addr(), 0x78)?, &raw mut power as usize, 0, 0])?;
        total += i64::from(power);
    }
    Ok(blockade_percent(total, cost))
}

enum Progress {
    Hidden,
    Siege { chance: i32, phase: i32, breach: bool, shortage: bool },
    Blockade(i32),
}

impl Progress {
    fn fill(self, icon: &mut MapIcon) {
        let visible = !matches!(self, Self::Hidden);
        let breach = matches!(self, Self::Siege { breach: true, .. });
        icon.show(c"seige_panel_extension", visible);
        // A visible siege image handles its own reveal, including the
        // native test of the previous visibility before replacing a sprite.
        if !visible || breach {
            icon.show(c"seige_icon", false);
        }
        icon.show(c"breach_icon", breach);
        icon.show(c"too_few_men", matches!(self, Self::Siege { shortage: true, .. }));
        let (text, bar) = match self {
            Self::Hidden => (None, None),
            Self::Siege { phase, chance, .. } => {
                if !breach {
                    icon.fields.push(Field::Image(c"seige_icon", b"GFX_combat_siege_end_garrison".to_vec()));
                }
                (Some(chance), Some(phase.clamp(0, 100) + 1))
            }
            Self::Blockade(percent) => {
                icon.fields.push(Field::Image(c"seige_icon", b"GFX_combat_blockade".to_vec()));
                (Some(percent), Some(percent))
            }
        };
        if matches!(self, Self::Blockade(_)) {
            icon.bar(c"siege_progress_bar", bar);
        } else {
            icon.fields.push(Field::BarFrame(c"siege_progress_bar", bar));
        }
        icon.fields.push(Field::SiegeProgress(text));
    }
}

pub(super) fn siege(src: &Source, unit: Unit, navy: usize, icon: &mut MapIcon) -> Result<()> {
    let m = src.m;
    let mut progress = Progress::Hidden;
    if unit.path().count(m)? == 0 {
        if let Some(siege) = unit.siege(m)? {
            let at = siege.addr();
            if let Some(p) = Province::from_addr(m.ptr(at + 0x30)?) {
                if siege_visible(src, unit, p)? {
                    let mut chance = 0i32;
                    GameFunction::at(points::SIEGE_CHANCE).call(m, [at, &raw mut chance as usize, m.i32(at + 0x5c)? as usize])?;
                    let period = GameFunction::at(points::SIEGE_PERIOD).call(m, [at, 0])? as i32;
                    progress = Progress::Siege {
                        chance: chance / 1000,
                        phase: m.i32(at + 0x38)?.saturating_mul(100) / period.max(1),
                        breach: m.i32(at + 0x60)? > 0,
                        shortage: p.owner(m)?.valid() && GameFunction::at(points::SIEGE_SHORTAGE).call(m, [at])? as u8 != 0,
                    };
                }
            }
        }
        if navy != 0 && matches!(progress, Progress::Hidden) {
            if let Some(percent) = blockade(src, unit, navy)? {
                progress = Progress::Blockade(percent);
            }
        }
    }
    progress.fill(icon);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon() -> MapIcon {
        MapIcon::new(0, ProvinceId::new(1).unwrap(), MapPoint([0.; 3]))
    }

    #[test]
    fn morale_rounds_after_fixed_point_division() {
        assert_eq!(morale_frame(0, 0), 0);
        assert_eq!(morale_frame(199, 200), 100);
        assert_eq!(morale_frame(904, 1000), 90);
        assert_eq!(morale_frame(905, 1000), 91);
        assert_eq!(morale_frame(1050, 1000), 100);
    }

    #[test]
    fn shields_hide_singletons_and_use_relation_order_with_a_shorter_naval_strip() {
        let frames = |army, members: &[i32]| {
            let mut groups = Groups::default();
            for &frame in members {
                groups.add(frame);
            }
            let mut out = icon();
            groups.fill(&mut out, army, members.len());
            out.fields
                .into_iter()
                .map(|field| {
                    let sprite = field.sprite_frame(1).unwrap();
                    (sprite.name, sprite.frame)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(frames(true, &[1]).len(), 6);
        assert!(frames(true, &[1]).iter().all(|(_, f)| f.is_none()));
        assert_eq!(frames(false, &[3, 3])[..2], [(c"unitgroup_icon_1", Some(3)), (c"unitgroup_icon_2", Some(3))]);
        let navy = frames(false, &[3, 1, 3, 4, 2]);
        assert_eq!(navy[4], (c"unitgroup_icon_6", Some(6)));
        let army = frames(true, &[4, 3, 2, 1, 1, 3, 4]);
        assert_eq!(army.iter().filter_map(|v| v.1).collect::<Vec<_>>(), [5, 1, 2, 3, 3, 6]);
    }

    #[test]
    fn siege_and_blockade_fill_distinct_controls_and_hide_without_replacing_text() {
        let mut out = icon();
        Progress::Siege { chance: -28, phase: 29, breach: false, shortage: false }.fill(&mut out);
        assert!(out.fields.contains(&Field::SiegeProgress(Some(-28))));
        assert!(out.fields.contains(&Field::BarFrame(c"siege_progress_bar", Some(30))));
        assert!(out.fields.contains(&Field::Image(c"seige_icon", b"GFX_combat_siege_end_garrison".to_vec())));
        out.fields.clear();
        Progress::Siege { chance: 0, phase: 100, breach: true, shortage: true }.fill(&mut out);
        assert!(out.fields.contains(&Field::BarFrame(c"siege_progress_bar", Some(101))));
        assert!(out.fields.contains(&Field::Sprite(c"seige_icon", None)));
        assert!(out.fields.contains(&Field::Sprite(c"breach_icon", Some(0))));
        assert!(out.fields.contains(&Field::Sprite(c"too_few_men", Some(0))));
        out.fields.clear();
        Progress::Hidden.fill(&mut out);
        assert!(out.fields.contains(&Field::SiegeProgress(None)));
        assert!(out.fields.iter().all(|f| matches!(f, Field::Sprite(_, None) | Field::BarFrame(_, None) | Field::SiegeProgress(None))));
        assert_eq!(blockade_percent(500, 0), None);
        assert_eq!(blockade_percent(0, 10), None);
        assert_eq!(blockade_percent(10, 10), Some(1));
        assert_eq!(blockade_percent(2799, 10), Some(27));
        assert_eq!(blockade_percent(12000, 10), Some(100));
        out.fields.clear();
        Progress::Blockade(100).fill(&mut out);
        assert!(out.fields.contains(&Field::Image(c"seige_icon", b"GFX_combat_blockade".to_vec())));
        assert!(!out.fields.iter().any(|f| matches!(f, Field::Sprite(name, _) if *name == c"seige_icon")));
        assert!(out.fields.contains(&Field::SiegeProgress(Some(100))));
        assert!(out.fields.contains(&Field::Progress(c"siege_progress_bar", Some(100))));
    }
}
