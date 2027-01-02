use super::{localized, text, Choice, GameText, Tip};
use crate::domain::internal::ChoiceExt;
use crate::{
    commands::{write, Block},
    domain::{governance::modifier_texture, provinces::region_name, CheckedCall},
    economy::{
        localized as format_text,
        Value::{Integer, Text},
    },
    Country, GResult,
};
use crate::{modifiers, Ctx};
pub use eu4_harmony_core_domain::internal::leaders::{Personality, Row};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Leader as NativeLeader, Person, Unit};
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_remote::leaders::LeaderKind;

const AGE: GameFunction<1> = GameFunction::at(0x862160);
const KIND: GameFunction<2> = GameFunction::at(0x8664e0);
pub(in crate::domain) const FRAME: GameFunction<1> = GameFunction::at(0x868dd0);
const PERSONALITY: GameFunction<1> = GameFunction::at(0x866900);
const PERSONALITY_TEXT: GameFunction<2> = GameFunction::at(0x869db0);
static ACTIVATION_DATE: CheckedCall<3> = CheckedCall::direct(0xfac514, "e8 17 93 73 ff", "Long date of a leader's activation");
static ROYAL_LEADER: CheckedCall<1> = CheckedCall::direct(0xfabf7a, "e8 01 00 aa ff", "A ruler's or heir's leader");

/// `(country, kind)`: whether the country may recruit a leader of the kind
/// now, the check of the recruit command; no reasons.
pub const CAN_RECRUIT: GameFunction<2> = GameFunction::at(0x307370);
/// `(tag by value, spending, 0, text or null)`: what a spending costs in
/// whole monarch points; a leader's spending is 3 plus its kind.
pub const POWER_COST: GameFunction<4> = GameFunction::at(0x951980);
pub const LEADER_SPENDING: usize = 3;
/// `(leader, text)`: whether the leader may leave the unit it leads, with
/// the tooltip's reasons; `(leader, unit, text)`: whether the unit may take
/// it.
pub const MAY_LEAVE: GameFunction<2> = GameFunction::at(0x862a70);
pub const MAY_TAKE: GameFunction<3> = GameFunction::at(0x862fa0);
/// The yes-or-no modifiers an explorer and a conquistador need, and the
/// one that forbids colonies.
pub const MAY_EXPLORE: usize = 0xe3;
pub const NO_COLONIES: usize = 0;
/// The most leaders read.
pub const MOST: usize = 10_000;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(AGE, "40 53 48 83 ec 30 48 8b d9 e8 f2 44 00 00", "Leader age"),
        Point::keep(KIND, "40 53 48 83 ec 20 8b 41 40 48 8b da 85 c0", "Leader type name").uses(&[NativeLeader::KIND]),
        Point::keep(FRAME, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 e8 7e d8 ff ff", "Leader type frame including royal generals"),
        Point::keep(PERSONALITY, "40 57 48 83 ec 20 80 3d 13 96 ad 01 00 48 8b f9", "Active leader personality"),
        Point::keep(PERSONALITY_TEXT, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Leader personality name and modifiers"),
        ACTIVATION_DATE.point(),
        ROYAL_LEADER.point(),
        Point::keep(0xfac4f9usize, "8b 88 80 00 00 00", "Leader activation day").uses(&[NativeLeader::ACTIVATION]),
        Point::keep(0xfabd91usize, "0f b6 48 54", "Leader gender frame").uses(&[NativeLeader::FEMALE]),
        Point::keep(0xfac630usize, "ff 50 40", "Name of the unit led").uses(&[Unit::DISPLAY_NAME]),
        Point::keep(CAN_RECRUIT, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20 8b da 48 8b f9 83 fa 04 74 4b", "may recruit a leader"),
        // The recruit check asks the two modifiers.
        Point::keep(0x30739cusize, "48 8d b1 c0 28 00 00 48 8b ce e8 a5 63 63 00 48 8d 48 08 ba e3 00 00 00 e8 a7 07 5e 00", "a leader's modifiers").uses(&[
            Country::MODIFIERS,
            modifiers::VALUES,
            MAY_EXPLORE,
        ]),
        Point::keep(POWER_COST, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55 41 54 41 55 41 56 41 57", "monarch point cost"),
        Point::keep(MAY_LEAVE, "48 89 5c 24 10 48 89 7c 24 20 55 48 8b ec 48 83 ec 60 48 8b da 48 8b f9", "leader may leave its unit"),
        Point::keep(MAY_TAKE, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 60 49 8b f8 48 8b da 48 8b f1", "unit may take a leader"),
        // CCountry::AddLeader walks the list.
        Point::keep(0x306c51usize, "49 8b 87 68 14 00 00", "country leaders").uses(&[Country::LEADERS]),
        Point::keep(0x861cd1usize, "4c 8d 46 10", "leader id").uses(&[NativeLeader::ID]),
        Point::keep(0x8618b6usize, "48 8d 56 20", "leader name").uses(&[NativeLeader::NAME]),
        Point::keep(0x86c40ausize, "89 4e 40", "leader kind").uses(&[NativeLeader::KIND]),
        Point::keep(0x86c8d4usize, "44 8b 76 4c 8b 7e 50 44 8b 66 48 8b 46 44", "leader skills").uses(&[
            NativeLeader::FIRE,
            NativeLeader::SHOCK,
            NativeLeader::MANEUVER,
            NativeLeader::SIEGE,
        ]),
        Point::keep(0x86e6e6usize, "48 83 7f 58 00", "leader's unit").uses(&[NativeLeader::UNIT]),
        Point::keep(0xd406efusize, "48 89 be d8 00 00 00", "unit's leader").uses(&[Unit::LEADER]),
    ]
}

/// The game's number for a kind.
pub fn index(kind: LeaderKind) -> usize {
    KINDS.iter().position(|k| *k == kind).unwrap_or(0)
}

/// The recruit command: the kind by its number, and no name, so that the
/// game picks the name and the sex, as it does for the name it offers.
pub fn create_text(country: [u8; 3], kind: LeaderKind) -> String {
    write("create_leader", Block::new().tag("country", country).word("leader", index(kind)))
}

pub fn dismiss_text(country: [u8; 3], leader: u64) -> String {
    write("dismiss_leader", Block::new().tag("country", country).id("leader", leader))
}

/// The player's leaders, in the country's order.
pub fn handles(m: &Memory, ctx: &Ctx) -> GResult<Vec<NativeLeader>> {
    let list = ctx.country.leaders();
    let count = list.count(m)?;
    if !(0..MOST as i32).contains(&count) {
        return Err(format!("{count} leaders").into());
    }
    Ok(list.read(m, count as usize)?)
}
pub const KINDS: [LeaderKind; 4] = [LeaderKind::General, LeaderKind::Admiral, LeaderKind::Conquistador, LeaderKind::Explorer];

pub(in crate::domain) fn headers(m: &Memory) -> GResult<[Tip; 4]> {
    let header = |main, delayed| -> GResult<Tip> { Ok(Tip::new(localized(m, main)?, localized(m, delayed)?)) };
    Ok([header("FIRE", "FIREDESCR")?, header("SHOCK", "SHOCKDESCR")?, header("MANEUVER", "MANEUVERDESCR")?, header("SIEGE", "SIEGEDESCR")?])
}

pub(in crate::domain) fn personality(m: &Memory, leader: NativeLeader) -> GResult<Option<Personality>> {
    let at = leader.addr();
    let personality = match PERSONALITY.call(m, [at])? {
        0 => None,
        set => {
            // The full icon getter also builds an image in the GUI scene.
            let texture = modifier_texture(m, set, 0)?;
            let tip = Tip::from(text(game_string::written(m, |out| PERSONALITY_TEXT.call(m, [set, out]))?.1)?);
            Some(Personality { texture, tip })
        }
    };
    Ok(personality)
}

pub(super) struct Royals {
    ruler: Option<NativeLeader>,
    heir: Option<NativeLeader>,
}

impl Royals {
    pub(super) fn read(m: &Memory, country: Country) -> GResult<Self> {
        let find = |person: Option<Person>| -> GResult<Option<NativeLeader>> {
            let Some(person) = person else { return Ok(None) };
            Ok(NativeLeader::from_addr(ROYAL_LEADER.target().call(m, [person.addr()])?))
        };
        Ok(Self { ruler: find(country.ruler(m)?)?, heir: find(country.heir(m)?)? })
    }
}

fn detach_text(unit: u64) -> String {
    write("assign_leader", Block::new().id("leader", 0).id("unit", unit))
}

struct Assignment {
    label: GameText,
    description: GameText,
    detach: Choice,
}

fn assignment(m: &Memory, leader: NativeLeader, leader_name: &[u8], unit: Option<Unit>, royal: bool) -> GResult<Assignment> {
    let Some(unit) = unit else {
        return Ok(Assignment {
            label: text(b"---".to_vec())?,
            description: localized(m, "NOT_CURRENTLY_ASSIGNED")?,
            detach: Choice::new(localized(m, "CV_MILITARY_DETACH_LEADER_NOATTACHED")?, GameText::empty(), None)?,
        });
    };
    let label = text(game_string::read(m, m.call(m.vslot(unit.addr(), Unit::DISPLAY_NAME)?, &[unit.addr()])?)?)?;
    let geometry = unit.location(m)?.map(|p| p.geometry(m)).transpose()?.flatten();
    let location = geometry.map(|g| g.name().read(m)).transpose()?.unwrap_or_default();
    let region = geometry.map(|g| region_name(m, g)).transpose()?.flatten().unwrap_or_default();
    let description = format_text(m, c"CURRENTLY_ASSIGNED_TO", [(c"NAME", Text(label.as_bytes())), (c"WHERE", Text(&region))])?;
    let main = format_text(m, c"CV_MILITARY_DETACH", [(c"ARMY", Text(label.as_bytes())), (c"LOCATION", Text(&location))])?;
    let order = if royal { None } else { Some(detach_text(unit.id(m)?)) };
    let mut detach = Choice::new(main, GameText::empty(), order)?;
    if !royal {
        let (_, desc) = game_string::written(m, |out| crate::domain::units::LEADER_SUMMARY_TIP.call(m, [leader.addr(), out]))?;
        let title = format_text(m, c"CV_MILITARY_DETACH_LEADER_DIALOG_TITLE", [(c"NAME", Text(leader_name))])?;
        let body = format_text(
            m,
            c"CV_MILITARY_DETACH_LEADER_DIALOG_DESC",
            [(c"NAME", Text(leader_name)), (c"ARMY", Text(label.as_bytes())), (c"LOCATION", Text(&location)), (c"DESC", Text(&desc))],
        )?;
        detach = detach.confirmed(title, body);
    }
    Ok(Assignment { label, description, detach })
}

pub(super) fn row(m: &Memory, country: [u8; 3], leader: NativeLeader, royals: &Royals) -> GResult<Row> {
    let at = leader.addr();
    let id = (u64::from(leader.number(m)?) << 32) | u64::from(leader.id(m)?);
    let unit = leader.unit(m)?;
    let ruler = Some(leader) == royals.ruler;
    let heir = Some(leader) == royals.heir;
    let name = text(leader.name().read(m)?)?;
    let assignment = assignment(m, leader, name.as_bytes(), unit, ruler || heir)?;
    let refusal = if ruler {
        Some("CV_MILITARY_DISMISS_LEADER_NOTKING")
    } else if heir {
        Some("CV_MILITARY_DISMISS_LEADER_NOTHEIR")
    } else {
        unit.map(|_| "CV_MILITARY_DISMISS_LEADER_NOTCOMM")
    };
    let mut dismiss = Choice::new(localized(m, refusal.unwrap_or("DISMISS"))?, GameText::empty(), refusal.is_none().then(|| dismiss_text(country, id)))?;
    if refusal.is_none() {
        let (_, desc) = game_string::written(m, |out| crate::domain::units::LEADER_SUMMARY_TIP.call(m, [at, out]))?;
        let title = format_text(m, c"CV_MILITARY_DISMISS_LEADER_DIALOG_TITLE", [(c"NAME", Text(name.as_bytes()))])?;
        let body = format_text(m, c"CV_MILITARY_DISMISS_LEADER_DIALOG_DESC", [(c"NAME", Text(name.as_bytes())), (c"DESC", Text(&desc))])?;
        dismiss = dismiss.confirmed(title, body);
    }
    let key = std::ffi::CString::new(name.as_bytes()).map_err(|e| e.to_string())?;
    let main = text(game_string::localized(m, key.as_ptr() as usize)?)?;
    let activation = leader.activation(m)?;
    let (_, date) = game_string::written(m, |out| ACTIVATION_DATE.target().call(m, [&raw const activation as usize, out, 0]))?;
    let age = AGE.call(m, [at])? as i32;
    let hired = format_text(m, c"LEADER_ACTIVATION", [(c"DATE", Text(&date)), (c"AGE", Integer(age))])?;
    // The activation template supplies the separator before the assignment.
    let delayed = text([hired.as_bytes(), assignment.description.as_bytes()].concat())?;
    let kind = Tip::from(text(game_string::written(m, |out| KIND.call(m, [at, out]))?.1)?);
    let personality = personality(m, leader)?;
    let location = unit.and_then(|u| u.location(m).ok().flatten()).and_then(|p| p.id(m).ok()).and_then(|id| crate::domain::ProvinceId::new(id as u32));
    Ok(Row {
        id,
        location,
        name,
        assignment: assignment.label,
        overview: Tip { main, delayed },
        kind,
        frame: FRAME.call(m, [at])? as i32,
        female: leader.female(m)?,
        pips: [leader.fire(m)?, leader.shock(m)?, leader.maneuver(m)?, leader.siege(m)?],
        personality,
        dismiss,
        detach: assignment.detach,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn detach_leaves_the_leader_empty_and_keeps_the_unit_identity() {
        assert_eq!(super::detach_text(7 << 32 | 54), "assign_leader={ leader={ id=0 type=0 } unit={ id=7 type=54 } }");
    }
}
