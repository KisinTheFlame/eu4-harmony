use crate::{
    commands::{write, Block},
    Country, GResult, Tag,
};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// The policies' database, made on first use by its getter: the policies at
/// `+0x10`, a `std::vector` of pointers.
pub const DATABASE: usize = 0x242bd78;
pub const POLICIES: usize = 0x10;
/// A policy: its key, its category (0 administrative, 1 diplomatic, 2
/// military), and its conditions for being offered (`potential`).
pub const KEY: usize = 0x158;
pub const CATEGORY: usize = 0x178;
pub const POTENTIAL: usize = 0x180;
/// The country's active policies: three game arrays, one for each category,
/// 0x30 bytes apart from `+0x10`, of active policies, each with its policy at
/// `+0x10`.
pub const ACTIVE: usize = 0x140;
pub const ACTIVE_LISTS: usize = 0x10;
pub const ACTIVE_STRIDE: usize = 0x30;
pub const ACTIVE_POLICY: usize = 0x10;
/// `(country + ACTIVE, policy, reasons) -> bool`: whether the country may
/// enable the policy, writing why not into the `std::string` reasons.
pub const CHECK: GameFunction<3> = GameFunction::at(0x958e10);

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0x95770ausize, "48 8b 05 67 46 ad 01 48 85 c0", "policies database").uses(&[DATABASE]),
        Point::keep(0x959867usize, "48 8b 70 10", "policies database's walk").uses(&[POLICIES]),
        Point::keep(0x959882usize, "45 3b b0 78 01 00 00", "policy category").uses(&[CATEGORY]),
        Point::keep(CHECK, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 54", "policy check"),
        // The enable command's check: the active policies of the country
        // named, the policy found by its key.
        Point::keep(0x48b340usize, "48 81 c1 40 01 00 00 48 8b d0 e8", "policy command check").uses(&[ACTIVE]),
        // The active policies' writer: three arrays from `+0x10`, and each
        // active policy's policy and key.
        Point::keep(0x4209fbusize, "4c 8d 71 10 41 bf 03 00 00 00 49 63 6e 0c", "active policies").uses(&[ACTIVE_LISTS]),
        Point::keep(0x95870fusize, "48 8b 59 10", "active policy").uses(&[ACTIVE_POLICY]),
        Point::keep(0x958721usize, "48 81 c3 58 01 00 00", "policy key").uses(&[KEY]),
    ]
}

pub fn database(m: &Memory) -> GResult<usize> {
    match m.ptr(m.at(DATABASE))? {
        0 => Err("the policies are not read yet".to_string().into()),
        database => Ok(database),
    }
}

/// The policies the player has enabled.
pub fn active(m: &Memory, country: Country) -> GResult<Vec<usize>> {
    let mut active = Vec::new();
    for list in 0..3 {
        for item in containers::array(m, country.addr() + ACTIVE + ACTIVE_LISTS + list * ACTIVE_STRIDE - containers::ARRAY_DATA, containers::MOST)? {
            active.push(m.ptr(item + ACTIVE_POLICY)?);
        }
    }
    Ok(active)
}

/// The enable and disable commands: the policy by its key and the country.
pub fn written(command: &str, country: Tag, policy: &str) -> String {
    write(command, Block::new().quoted("policy", policy).tag("country", country.letters()))
}
