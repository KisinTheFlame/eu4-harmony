//! Session lifecycle state machine, session transitions (in-game load,
//! in-process return, main-menu launch, restart), and extension save-data
//! persistence hooks.

#[macro_use]
extern crate eu4_harmony_core_base;
#[macro_use]
extern crate eu4_harmony_core_native;

pub mod day;
pub mod saves;
pub mod sessions;
pub mod transition;

use eu4_harmony_core_native::points::Point;

pub fn points() -> Vec<Point> {
    let mut all = day::points();
    all.extend(sessions::points());
    all.extend(saves::points());
    all.extend(transition::points());
    all
}

#[cfg(test)]
mod tests {
    #[cfg(not(miri))]
    fn declared_for_tests() -> Vec<super::Point> {
        let mut all = super::points();
        all.extend(eu4_harmony_core_world::points());
        all.extend(eu4_harmony_core_native::objects::points());
        all
    }

    #[cfg(not(miri))]
    extern "C" fn register_test_points_provider() {
        eu4_harmony_core_native::points::set_fallback_declared(declared_for_tests);
    }

    #[cfg(not(miri))]
    #[used]
    #[unsafe(link_section = ".CRT$XCU")]
    static REGISTER_TEST_POINTS: extern "C" fn() = register_test_points_provider;
}
