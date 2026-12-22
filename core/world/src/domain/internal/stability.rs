use crate::{
    commands::{write, Block},
    Country, Tag,
};
use eu4_harmony_core_native::points::{GameFunction, Point};
/// The most a country's stability, in thousandths, can be.
pub const MOST: i32 = 3000;
/// The spending that reduces war exhaustion, paid in diplomatic points.
pub const REDUCE_WAR_EXHAUSTION: i32 = 22;
/// `(country, text)`: whether the country may reduce war exhaustion now,
/// the spend_power check's own for the kind, writing the button's reasons
/// when not; `can_reduce_war_exhaustion` failing writes none.
pub const MAY_REDUCE_WAR_EXHAUSTION: GameFunction<2> = GameFunction::at(0x38d270);
/// `(country, text)`: whether the country may change its native policy at
/// all now, writing the view's reasons when not (no colonists, stability
/// at −3); the command's check also refuses the policy it has.
pub const MAY_SET_NATIVE_POLICY: GameFunction<2> = GameFunction::at(0x3ed100);
/// The country's native policy, an i32: the place in [`NATIVE_POLICIES`].
pub const NATIVE_POLICY: usize = 0x286c;
/// The native policies by number, as the game's tokens name them; the
/// command refuses 4 and above. 0, none, is not one of the view's buttons.
pub const NATIVE_POLICIES: [&str; 4] = ["native_policy_none", "native_policy_coexist", "native_policy_trade", "native_policy_hostile"];

pub fn points() -> Vec<Point> {
    vec![
        // The spend_power command's check refuses stability at its most.
        Point::keep(
            0x94f6b1usize,
            "48 8b 05 18 e2 9e 01 48 8b 88 18 01 00 00 4a 8b 04 31 81 b8 d8 0b 00 00 b8 0b 00 00 0f 8c 30 03 00 00 32 c0",
            "stability at its most",
        )
        .uses(&[Country::STABILITY, MOST as usize]),
        Point::keep(
            MAY_REDUCE_WAR_EXHAUSTION,
            "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8d ac 24 40 ff ff ff 48 81 ec c0 01 00 00",
            "may reduce war exhaustion",
        ),
        // The spend_power check's case for the kind asks it, and the view's
        // button builds its spending from this constant: the kind,
        // diplomatic points, no values.
        Point::keep(0x94f6dausize, "33 d2 48 8b cf e8 8c db a3 ff", "war exhaustion's spend check"),
        Point::keep(0x1dc27b0usize, "16 00 00 00 01 00 00 00 00 00 00 00 ff ff ff ff", "war exhaustion's spending"),
        Point::keep(MAY_SET_NATIVE_POLICY, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60 48 8b da 48 8b f1", "may set the native policy"),
        // The native policy command's check: the policy below 4 and not the
        // country's own; the view's button posts it with the policy's number.
        Point::keep(0x447201usize, "8b 4f 58 83 f9 04 7d 5e 39 8b 6c 28 00 00 74 56", "native policy command check").uses(&[NATIVE_POLICY]),
        Point::keep(0xf841bcusize, "c7 43 44 ed 32 00 00", "native policy button's command"),
        Point::keep(0x446f9eusize, "ba 00 29 00 00", "native policy command's policy"),
    ]
}

/// The native policy command: the country and the policy's number.
pub fn native_policy_written(tag: Tag, policy: usize) -> String {
    write("set_native_policy", Block::new().tag("country", tag.letters()).word("policy", policy))
}
