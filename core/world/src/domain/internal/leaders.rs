use crate::{
    commands::{write, Block},
    Country, GResult,
};
use crate::{modifiers, Ctx};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Leader as NativeLeader, Unit};
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_remote::leaders::LeaderKind;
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
