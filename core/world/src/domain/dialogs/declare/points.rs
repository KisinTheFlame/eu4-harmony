use super::*;
pub(super) static CALLS: CheckedCall<1> = CheckedCall::direct(0xee72f5, "e8 76 01 31 ff", "War goal allows calling allies");
pub(super) static LAND: CheckedCall<1> = CheckedCall::direct(0xee1e5e, "e8 1d e5 ff ff", "Offer land to a participant");
pub(super) static FAVORS: CheckedCall<0> = CheckedCall::direct(0xee4e85, "e8 86 02 a9 ff", "Favors enabled for war calls");
pub(super) static KNOWN: CheckedCall<2> = CheckedCall::direct(0xee48cd, "e8 ee 46 49 ff", "War participants known to the player");
pub(super) static AT_WAR: CheckedCall<2> = CheckedCall::direct(0xee515f, "e8 5c 4e 1b ff", "War between participants");
pub(super) static BLOCKED: CheckedCall<2> = CheckedCall::direct(0xee51ac, "e8 0f 09 3e ff", "Conflicting diplomatic commitment");
pub(super) static SUBJECT: CheckedCall<1> = CheckedCall::direct(0xee5074, "e8 77 29 4f ff", "Subject participation rules");
pub(super) static TRUCE_CHECK: CheckedCall<1> = CheckedCall::direct(0xee4bbf, "e8 6c 4d b8 ff", "Ally truce with defender");
pub(super) static FREE_CITY: CheckedCall<1> = CheckedCall::direct(0xee4ffd, "e8 8e 57 52 ff", "Imperial defense exception");
pub(super) static COUNT: CheckedCall<7> = CheckedCall::direct(0xee592a, "e8 91 fc ff ff", "Count forces and eligible subjects");
pub(super) static COMPACT: CheckedCall<3> = CheckedCall::direct(0xee5da2, "e8 c9 33 c0 ff", "Format force totals");
pub(super) static EXPANSION: CheckedCall<5> = CheckedCall::direct(0xee74a2, "e8 29 4a 62 ff", "Aggressive expansion from declaring war");
pub(super) static EXHAUSTION: CheckedCall<3> = CheckedCall::direct(0xee77df, "e8 7c f6 61 ff", "War exhaustion in declaration confirmation");
pub(super) static DLC: CheckedCall<1> = CheckedCall::direct(0xee255f, "e8 0c d7 1e ff", "Colonial war availability");
pub(super) static SUBJECT_WAR: CheckedCall<1> = CheckedCall::direct(0xee6b71, "e8 ea 76 8c ff", "Overlord permits colonial wars");
pub(super) const DIALOG_TIP: GameFunction<3> = GameFunction::at(0xee78d0);
pub(super) const ROW_TIP: GameFunction<3> = GameFunction::at(0xee2170);
pub(super) const GOAL_TIP: GameFunction<3> = GameFunction::at(0xee3a60);
pub(super) const CB_TIP: GameFunction<3> = GameFunction::at(0xee4040);
pub(super) const CB_SLOT: usize = 0x108;
pub(super) const CB_INDEX: usize = 0x10;
pub(super) const ROW_OWNER: usize = 0x50;
pub(super) const ROW_GOAL: usize = 0x58;
pub(super) const DESCRIPTION: usize = 0x70;
pub(super) const AE_MODIFIER: usize = 0x190;
pub(super) const AE_BASE: usize = 0x50;
pub(super) const FAVORS_COST: usize = 0x233dbb8;
pub(super) const ROW_WINDOW: usize = 0x40;
pub(super) const DISABLED: usize = 0x278;
pub(super) const FRAME: usize = 0xb0;
pub(super) const REL_BLOCK: usize = 0x1c;
pub(super) const TRUCE: usize = 0x45;
pub(super) use super::peace::EMPEROR;
pub(super) const HRE_FLAGS: usize = 0x958;
pub(super) const IMPERIAL_WAR: usize = 0x1ad0;
pub(super) const ACTIVE_GOAL: usize = 0x78;
pub(super) const AUTO_JOIN: usize = 0x121;
pub(super) const OPTIONAL: usize = 0x122;
pub(super) const COALITION: usize = 0x18f8;
pub(super) use crate::flags::WORLD_OPTIONS as SETTINGS;
pub(super) const FOG: usize = 0x28;
pub(super) const LEDGER: usize = 0x5c;
pub(super) const ALLIES: usize = 0x310;
pub(super) const ENEMIES: usize = 0x328;
pub(in crate::domain::dialogs) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xee77c5, "e8 36 fa 61 ff", "Check the declaration penalty").uses(const { &[STABILITY_HIT_CHECK.rva()] }),
        CALLS.point(),
        LAND.point(),
        FAVORS.point(),
        KNOWN.point(),
        AT_WAR.point(),
        BLOCKED.point(),
        SUBJECT.point(),
        TRUCE_CHECK.point(),
        FREE_CITY.point(),
        COUNT.point(),
        COMPACT.point(),
        EXPANSION.point(),
        EXHAUSTION.point(),
        DLC.point(),
        SUBJECT_WAR.point(),
        Point::keep(DIALOG_TIP, "48 89 5c 24 08 55 56 57 41 54 41 55 41 56 41 57", "Declaration dialog tip"),
        Point::keep(ROW_TIP, "48 89 54 24 10 55 53 56 57 41 54 41 55 41 56 41 57", "Declaration row tip"),
        Point::keep(GOAL_TIP, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20", "Declaration goal tip"),
        Point::keep(CB_TIP, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20", "Declaration cb tip"),
        Point::keep(0xee6dbd, "ff 90 08 01 00 00", "Declaration cb slot").uses(&[CB_SLOT]),
        Point::keep(0xee6dc3, "8b 48 10", "Declaration cb index").uses(&[CB_INDEX]),
        Point::keep(0xee3bed, "48 8b 45 50", "Declaration row owner").uses(&[ROW_OWNER]),
        Point::keep(0xee3bdb, "48 8b 4d 58", "Declaration row goal").uses(&[ROW_GOAL]),
        Point::keep(0xee65e7, "ff 50 70", "Declaration description").uses(&[DESCRIPTION]),
        Point::keep(0xee758e, "48 8b b8 90 01 00 00", "Declaration ae modifier").uses(&[AE_MODIFIER]),
        Point::keep(0xee75ab, "69 4f 50 e8 03 00 00", "Declaration ae base").uses(&[AE_BASE]),
        Point::keep(0xee01f8, "8b 0d ba d9 45 01", "Declaration favors cost").uses(&[FAVORS_COST]),
        Point::keep(0xee1de6, "48 8b 49 40", "Declaration row window").uses(&[ROW_WINDOW]),
        Point::keep(0xee2887, "ff 92 78 02 00 00", "Declaration disabled").uses(&[DISABLED]),
        Point::keep(0xee27ce, "ff 90 b0 00 00 00", "Declaration frame").uses(&[FRAME]),
        Point::keep(0xee4ba5, "66 83 7b 1c 00", "Declaration rel block").uses(&[REL_BLOCK]),
        Point::keep(0xee4bb0, "0f b6 43 45", "Declaration truce").uses(&[TRUCE]),
        Point::keep(0xee4f9b, "49 8b 87 e0 15 00 00", "Declaration emperor").uses(&[EMPEROR]),
        Point::keep(0xee4fd0, "f6 80 58 09 00 00 20", "Declaration hre flags").uses(&[HRE_FLAGS]),
        Point::keep(0xee5013, "41 80 bf d0 1a 00 00 00", "Declaration imperial war").uses(&[IMPERIAL_WAR]),
        Point::keep(0xee5020, "ff 50 78", "Declaration active goal").uses(&[ACTIVE_GOAL]),
        Point::keep(0xee5079, "40 38 b0 21 01 00 00", "Declaration auto join").uses(&[AUTO_JOIN]),
        Point::keep(0xee5086, "80 b8 22 01 00 00 00", "Declaration optional").uses(&[OPTIONAL]),
        Point::keep(0xee1ed4, "48 8b 80 f8 18 00 00", "Declaration coalition").uses(&[COALITION]),
        Point::keep(0xee48ac, "48 8b 88 50 21 00 00", "Declaration settings").uses(&[SETTINGS]),
        Point::keep(0xee48b3, "83 79 28 00", "Declaration fog").uses(&[FOG]),
        Point::keep(0xee48b9, "83 79 5c 00", "Declaration ledger").uses(&[LEDGER]),
        Point::keep(0xee82a9, "4d 8d a6 10 03 00 00", "Declaration allies").uses(&[ALLIES]),
        Point::keep(0xee87d6, "4d 8d a6 28 03 00 00", "Declaration enemies").uses(&[ENEMIES]),
    ]
}
