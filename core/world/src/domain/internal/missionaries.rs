use crate::{
    commands::{write, Block},
    Tag,
};
use eu4_harmony_core_native::objects::Province as NativeProvince;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// Whether the country may send a missionary to the province:
/// `(country, province) -> bool`.
pub const MAY_SEND: GameFunction<2> = GameFunction::at(0x3546b0);
/// Why not, as the province view's tooltip says: `(country, out, province)`,
/// writing nothing when every rule holds.
pub const WHY_NOT: GameFunction<3> = GameFunction::at(0x354a00);
/// The yearly upkeep of a missionary the country sends there, before its
/// multiplier: `(country, out i32*, province) -> out`.
pub const UPKEEP: GameFunction<3> = GameFunction::at(0x34c730);
/// The province's missionary construction, or null: `(province)`.
pub const CONSTRUCTION: GameFunction<1> = GameFunction::at(0xa1a360);
/// The missionary construction's country.
pub const SENDER: usize = 0x80;
/// The country's multiplier of the upkeep, thousandths.
pub const UPKEEP_FACTOR: usize = 0xedc;
/// How many of the country's missionaries the game sends by itself.
pub const AUTOMATIC: usize = 0x14a0;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(MAY_SEND, "4c 8b dc 49 89 5b 08 49 89 6b 10 49 89 73 18 49 89 7b 20", "may send a missionary"),
        Point::keep(WHY_NOT, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55 41 54 41 55 41 56 41 57 48 8d 6c 24 c9 48 81 ec", "why no missionary"),
        Point::keep(UPKEEP, "40 53 56 57 41 56 48 83 ec 28 49 8b f0 4c 8b f2 48 8b d9", "missionary upkeep"),
        // The province's constructions, walked for the missionary's.
        Point::keep(0xa1a320usize, "40 53 48 83 ec 20 48 8b 99 d8 04 00 00 48 85 db 74 16 48 8b 0b 48 8b 5b 10 48 8b 01 ff 50 70 3c 05", "has a missionary"),
        Point::keep(CONSTRUCTION, "48 89 5c 24 08 57 48 83 ec 20 48 8b 99 d8 04 00 00 48 85 db 74 23 66 66 0f 1f 84 00 00 00 00 00 48 8b 3b 48 8b 5b 10 48 8b cf 48 8b 07 ff 50 70 3c 05", "missionary construction"),
        // The missionary command's check compares the construction's country
        // with the sender's.
        Point::keep(0xaab0c5usize, "48 8b 88 80 00 00 00", "missionary's country").uses(&[SENDER]),
        // The send missionary tooltip's upkeep a month.
        Point::keep(0x1206e80usize, "48 63 8e dc 0e 00 00", "missionary upkeep factor").uses(&[UPKEEP_FACTOR]),
        Point::keep(0x13797e3usize, "49 8b 45 20 48 63 88 94 08 00 00", "missionary progress").uses(&[NativeProvince::MISSIONARY_PROGRESS]),
        // The automatic missionaries command's execute.
        Point::keep(0x2bf79busize, "41 8b 91 a0 14 00 00", "automatic missionaries").uses(&[AUTOMATIC]),
    ]
}

/// The command the province view's button posts: sending the player's
/// missionary to the province, or recalling it.
pub fn written(owner: Tag, player: Tag, province: u32, recall: bool) -> String {
    let send = Block::new().tag("country", owner.letters()).tag("owned_by", player.letters()).word("location", province);
    write("send_missionary", if recall { send.word("cancel", "yes") } else { send })
}
