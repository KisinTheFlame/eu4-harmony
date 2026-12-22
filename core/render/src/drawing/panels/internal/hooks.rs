//! The mission and religion open methods read the viewer again after Update.
//! Keep the root show operation, including the alternate reopen slot.
use super::*;
use eu4_harmony_core_native::hooked_memory;

use eu4_harmony_core_native::points::GameFunction;
const INIT_HOVER: GameFunction<1> = GameFunction::at(0x8daa0);

// The published hover route supplies the text. A direct native fallback must
// still construct both strings in the caller's result buffer, even on a miss.
macro_rules! hover {
    ($name:ident) => {
        replace_hook! {
            $name(ctx) => {
                if !panels::uses_ordered_inputs() { return Replace::Original }
                ctx.rax = INIT_HOVER.call(&hooked_memory(), [ctx.rdx]).unwrap_or(ctx.rdx);
                Replace::Return
            }
        }
    };
}
hover!(RELIGION_HOVER);
hover!(DECISIONS_HOVER);
hover!(STABILITY_HOVER);
hover!(MILITARY_HOVER);

// Mission hover inlines the same constructor. Return its initialized local
// before it tries the mission-only tooltip interface at entry + 0x18.
mid_hook! {
    MISSIONS_HOVER(ctx) -> Native = 0xfc5024, Finish = 0xfc5343 => {
        if !panels::uses_ordered_inputs() {
            ctx.rax = hooked_memory().ptr(ctx.rcx + super::grid::GRID).unwrap_or(0);
            return Exit::Native;
        }
        Exit::Finish
    }
}

const SHOW: usize = 0x40;
const REOPEN: usize = 0x280;
const HIDE: usize = 0x48;
const DISMISS: usize = 0x290;

fn root_operation(page: usize, slot: usize) {
    if !panels::on_gui_thread() {
        return;
    }
    let m = hooked_memory();
    if let Ok(root) = m.ptr(page + panels::ROOT) {
        if root != 0 {
            panels::pass::invalidate_projection();
            let args = [root, 1];
            let len = if slot == DISMISS { 2 } else { 1 };
            let _ = WidgetPass::new(&m, &|| panels::uses_ordered_inputs()).set(root, slot, &args[..len]);
        }
    }
}

macro_rules! intercept {
    ($name:ident, $run:expr) => {
        replace_hook! {
            $name(ctx) => {
                if !panels::uses_ordered_inputs(){return Replace::Original}
                if panels::on_gui_thread(){ $run(ctx.rcx); }
                Replace::Return
            }
        }
    };
}

fn refresh(page: usize) {
    // The next outer pass also handles a new window at the same revision.
    let m = hooked_memory();
    if let Ok(root) = m.ptr(page + panels::ROOT) {
        if root != 0 && m.u8(root + GuiWindow::OPEN) == Ok(1) && !ACTIVE.with_borrow(|s| s.as_ref().is_some_and(|s| s.host.addr() == root)) {
            panels::pass::invalidate_projection();
        }
    }
}

intercept!(RELIGION_REFRESH, refresh);
intercept!(RELIGION_UPDATE, refresh);
intercept!(MISSIONS_REFRESH, refresh);
intercept!(MISSIONS_UPDATE, refresh);
intercept!(DECISIONS_REFRESH, refresh);
intercept!(DECISIONS_UPDATE, refresh);
intercept!(STABILITY_REFRESH, refresh);
intercept!(STABILITY_UPDATE, refresh);
intercept!(MILITARY_REFRESH, refresh);
intercept!(MILITARY_UPDATE, refresh);
intercept!(OPEN_RELIGION, |page| root_operation(page, SHOW));
intercept!(REOPEN_RELIGION, |page| root_operation(page, REOPEN));
intercept!(OPEN_MISSIONS, |page| root_operation(page, SHOW));
intercept!(REOPEN_MISSIONS, |page| root_operation(page, REOPEN));
intercept!(OPEN_STABILITY, |page| root_operation(page, SHOW));
intercept!(REOPEN_STABILITY, |page| root_operation(page, REOPEN));
// Religion close otherwise rebuilds the missionary candidates. Mission
// close would clear map flags that the projected grid never installed.
intercept!(CLOSE_RELIGION, |page| root_operation(page, HIDE));
intercept!(DISMISS_RELIGION, |page| root_operation(page, DISMISS));
intercept!(CLOSE_MISSIONS, |page| root_operation(page, HIDE));
intercept!(DISASTERS, refresh);
intercept!(RESET_TREE, |_| panels::pass::invalidate_projection());
intercept!(REBUILD_TREE, refresh);
intercept!(COUNTRIES, refresh);
intercept!(CONNECTORS, refresh);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0xfee080, "40 53 48 83 ec 20 48 8b d9", "Close religion without rebuilding missionary candidates", &CLOSE_RELIGION),
        Point::replace_hook(0xfee130, "40 53 48 83 ec 20 48 8b d9", "Dismiss religion without rebuilding missionary candidates", &DISMISS_RELIGION),
        Point::replace_hook(0xfc54c0, "40 53 48 83 ec 20 48 8b d9", "Close the published mission tree", &CLOSE_MISSIONS),
        Point::keep(0xfc54c9, "48 8b 89 a0 00 00 00 48 8b 01 ff 50 48", "Hide the mission page root").uses(&[HIDE]),
        Point::keep(0xfee1b5, "48 8b 8b a0 00 00 00 b2 01 48 8b 01 48 83 c4 20 5b 48 ff a0 90 02 00 00", "Dismiss the religion page root").uses(&[DISMISS]),
        Point::keep(INIT_HOVER, "33 c0 48 c7 41 18 0f 00 00 00 48 89 01 48 89 41 10", "Initialize an empty tooltip result"),
        Point::mid_hook(0xfc501d, "48 8b 81 90 01 00 00", "Use published mission hover content", &MISSIONS_HOVER).uses(&[super::grid::GRID]),
        Point::keep(0xfc5024, "4c 8b b8 98 01 00 00", "Read the end of the native mission grid"),
        Point::keep(0xfc5343, "0f 28 45 e7 0f 11 03 0f 28 4d f7 0f 11 4b 10", "Return the initialized mission tooltip"),
        Point::replace_hook(0xfee1d0, "48 89 5c 24 18 48 89 54 24 10 55 56 57", "Use published religion hover content", &RELIGION_HOVER),
        Point::replace_hook(0xfce800, "48 89 5c 24 10 55 56 57 41 54 41 55", "Use published decisions hover content", &DECISIONS_HOVER),
        Point::replace_hook(0xf8a4d0, "48 89 5c 24 18 48 89 54 24 10 55 56 57", "Use published stability hover content", &STABILITY_HOVER),
        Point::replace_hook(0xfb4d30, "48 8b c4 48 89 58 18 48 89 50 10 55", "Use published military hover content", &MILITARY_HOVER),
        Point::replace_hook(0xf86bd0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41", "Build disaster rows from the stability publication", &DISASTERS),
        Point::keep(0xfe43f0, "48 8d 05 79 84 d6 00 48 89 07", "Religion page class").uses(&[PAGES[0].class]),
        Point::keep(0xfc26e0, "48 8d 05 a1 6f d8 00 48 89 07", "Missions page class").uses(&[PAGES[1].class]),
        Point::keep(0xfca804, "48 8d 05 fd f6 d7 00 48 89 07", "Decisions page class").uses(&[PAGES[2].class]),
        Point::keep(0xf84354, "48 8d 05 75 11 dc 00 48 89 07", "Stability page class").uses(&[PAGES[3].class]),
        Point::keep(0xfae300, "48 8d 05 71 94 d9 00 48 89 07", "Military page class").uses(&[PAGES[4].class]),
        Point::replace_hook(0xfec140, "48 89 4c 24 08 55 53 56 57 41 54 41", "Published religion refresh", &RELIGION_REFRESH),
        Point::method(PAGES[0].class, 0x48, 0xfec140, "Country page refresh"),
        Point::replace_hook(0xfe8190, "48 8b c4 55 53 56 57 41 54 41 55 41", "Published religion update", &RELIGION_UPDATE),
        Point::method(PAGES[0].class, 0x50, 0xfe8190, "Country page update"),
        Point::replace_hook(0xfc4690, "48 89 5c 24 08 48 89 74 24 10 57 48", "Published missions refresh", &MISSIONS_REFRESH),
        Point::method(PAGES[1].class, 0x48, 0xfc4690, "Country page refresh"),
        Point::replace_hook(0xfc4650, "40 53 48 83 ec 20 48 8b 01 48 8b d9", "Published missions update", &MISSIONS_UPDATE),
        Point::method(PAGES[1].class, 0x50, 0xfc4650, "Country page update"),
        Point::replace_hook(0xfcb190, "48 8b c4 48 89 48 08 55 53 56 57 41", "Published decisions refresh", &DECISIONS_REFRESH),
        Point::method(PAGES[2].class, 0x48, 0xfcb190, "Country page refresh"),
        Point::replace_hook(0xfcadf0, "48 89 5c 24 10 48 89 6c 24 18 48 89", "Published decisions update", &DECISIONS_UPDATE),
        Point::method(PAGES[2].class, 0x50, 0xfcadf0, "Country page update"),
        Point::replace_hook(0xf87e80, "40 55 53 56 57 41 54 41 55 41 56 41", "Published stability refresh", &STABILITY_REFRESH),
        Point::method(PAGES[3].class, 0x48, 0xf87e80, "Country page refresh"),
        Point::replace_hook(0xf871a0, "48 89 5c 24 10 48 89 74 24 18 48 89", "Published stability update", &STABILITY_UPDATE),
        Point::method(PAGES[3].class, 0x50, 0xf871a0, "Country page update"),
        Point::replace_hook(0xfb2d90, "40 55 53 56 57 41 54 41 55 41 56 41", "Published military refresh", &MILITARY_REFRESH),
        Point::method(PAGES[4].class, 0x48, 0xfb2d90, "Country page refresh"),
        Point::replace_hook(0xfafb40, "40 55 53 56 57 41 54 41 55 41 56 41", "Published military update", &MILITARY_UPDATE),
        Point::method(PAGES[4].class, 0x50, 0xfafb40, "Country page update"),
        Point::replace_hook(0xfedc00, "40 53 48 83 ec 50 48 8b d9", "Published open religion", &OPEN_RELIGION),
        Point::replace_hook(0xfeddc0, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 50", "Published reopen religion", &REOPEN_RELIGION),
        Point::replace_hook(
            0xfc5450,
            "40 53 48 83 ec 20 48 8b 01 48 8b d9 ff 50 48 48 8b 03 48 8b cb ff 50 50 48 8b 8b a0 00 00 00 48 8b 01 ff 50 40",
            "Published open missions",
            &OPEN_MISSIONS,
        )
        .uses(&[SHOW]),
        Point::replace_hook(
            0xfc53d0,
            "40 53 48 83 ec 20 48 8b d9 48 8b 89 a0 00 00 00 48 85 c9 74 09 48 8b 01 ff 90 80 02 00 00",
            "Published reopen missions",
            &REOPEN_MISSIONS,
        )
        .uses(&[REOPEN]),
        Point::replace_hook(0xf8fc00, "40 53 48 83 ec 20 48 8b 01 48 8b d9", "Published open stability", &OPEN_STABILITY),
        Point::replace_hook(0xf8fc40, "40 53 48 83 ec 20 48 8b d9 48 8b 89 a0 00 00 00", "Published reopen stability", &REOPEN_STABILITY),
        Point::replace_hook(0xfc31f0, "40 53 48 83 ec 20 48 8b 05 7b cc 37 01 48 8b d9", "Published reset tree", &RESET_TREE),
        Point::replace_hook(0xfc3c90, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41", "Published rebuild tree", &REBUILD_TREE),
        Point::replace_hook(0xfc47c0, "88 54 24 10 48 89 4c 24 08 55 53 56 57 41 54 41", "Published countries", &COUNTRIES),
        Point::replace_hook(0xfc32b0, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41", "Published connectors", &CONNECTORS),
    ]
}
