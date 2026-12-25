//! In ordered mode only a published button can act on a press. Suppress
//! native handlers even while a page is opening or being retired.
use super::{replace_hook, Point};
use crate::drawing::animations::APP_SERVICES;
use eu4_harmony_core_native::objects::application;

pub(super) const PAGE_WAR_TAXES_INVERSE: usize = 0x5f4;

macro_rules! handlers {
    ($(($handler:ident,$rva:literal,$bytes:literal,$name:literal)),+ $(,)?)=>{
        $(replace_hook! {
            $handler(_ctx) => {
                if !super::super::ordered_mode() {
                    return Replace::Original;
                }
                Replace::Return
            }
        })+
        fn replacements() -> Vec<Point> {
            vec![$(Point::replace_hook($rva, $bytes, $name, &$handler)),+]
        }
    };
}

pub(super) fn points() -> Vec<Point> {
    let mut points = replacements();
    points.extend([
        Point::keep(0xec06ab, "48 8d 15 1e 6e e7 00 41 ff d0 48 8b 08 4c 8b 81 a8 00 00 00 8d 53 01 48 8b c8 41 ff d0", "display frame one plus war taxes"),
        Point::keep(0xec158b, "48 8b 05 be a9 56 01", "war taxes sound application pointer").uses(&[application::globals::APP]),
        Point::keep(0xec15a7, "48 8b 88 48 03 00 00 48 8b 09 e8 1a 1d 7e 00 48 8b c8 e8 b2 1a 70 ff", "war taxes active voice check before playback")
            .uses(&[APP_SERVICES]),
        Point::keep(0xec06d0, "84 c0 0f 94 c0 41 88 87 f4 05 00 00", "Keep inverse war taxes byte on economy page").uses(&[PAGE_WAR_TAXES_INVERSE]),
    ]);
    points
}

handlers! {
    (WAR_TAXES, 0xec1560, "40 55 53 41 56 48 8b ec 48 83 ec 70 0f b6 05 cd 61 e0 00", "Toggle war taxes"),
    (DEBASE, 0xec0d30, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20", "Open the currency window"),
    (TAKE, 0xec0dd0, "48 89 5c 24 10 57 48 83 ec 20 48 8b d9 48 8b b9 b0 00 00 00", "Open the bank loan window"),
    (ALL, 0xec0e20, "48 89 5c 24 10 57 48 83 ec 20 48 8b d9 48 8b b9 b0 00 00 00", "Open the repay all window"),
    (LOANS, 0xec0ea0, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56", "Populate the loan list"),
    (BANKRUPTCY, 0xec1880, "48 89 5c 24 10 57 48 83 ec 20 48 8b d9 48 8b b9 b0 00 00 00", "Open the bankruptcy window"),
    (INFLATION, 0xec18d0, "48 89 5c 24 10 57 48 83 ec 60 48 8b f9 48 8b 15 94 e5 47 01", "Reduce inflation from the economy page"),
    (INSTITUTIONS, 0x1018150, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Toggle the institutions window"),
    (ORIGIN, 0x1016280, "48 89 5c 24 08 57 48 83 ec 20 48 8b 81 b0 00 00 00", "Look up the institution origin"),
    (EMBRACE, 0x1016310, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20", "Open the institution window"),
    (SELECT, 0x1018c80, "40 53 48 83 ec 20 48 8b 91 40 01 00 00 48 8b d9", "Select an institution from a native row"),
}
