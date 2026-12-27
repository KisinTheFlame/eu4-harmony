//! A named `active_imperial_incident` compares the requested definition with
//! the first field of the current imperial incident. The Empire has no such
//! object between incidents. The separate `any` branch already handles that.
use eu4_harmony_core_native::points::Point;

const EVALUATE: usize = 0xd25840;
const COMPARE: usize = 0xd25865;
const RETURN: usize = 0xd2586b;

pub(super) const REPAIR: super::Repair = super::Repair { points, ..super::Repair::NONE };

/// A non-null incident must point to a live imperial incident whose first
/// field is the definition pointer, as read by the original comparison.
unsafe fn matches_definition(incident: usize, requested: usize) -> bool {
    incident != 0 && unsafe { *(incident as *const usize) == requested }
}

mid_hook! {
    // Replace `cmp [rax], rdx; sete al`. Only AL is live at the return.
    COMPARE_INCIDENT(ctx) -> Done = RETURN => {
        ctx.rax = usize::from(unsafe { matches_definition(ctx.rax, ctx.rdx) });
        Exit::Done
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            EVALUATE,
            "48 8b 91 88 00 00 00 48 8b 05 2a a6 61 01 48 85 d2 75 0b 48 39 90 18 1b 00 00 0f 95 c0 c3 48 8b 80 18 1b 00 00",
            "active_imperial_incident loads the requested definition and current incident",
        ),
        Point::mid_hook(COMPARE, "48 39 10 0f 94 c0", "active_imperial_incident compares a named incident", &COMPARE_INCIDENT),
        Point::keep(RETURN, "c3", "active_imperial_incident returns the comparison"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_incident_matches() {
        let definition = 0x1234usize;
        let incident = &raw const definition as usize;
        unsafe {
            assert!(!matches_definition(0, 0));
            assert!(!matches_definition(0, definition));
            assert!(matches_definition(incident, definition));
            assert!(!matches_definition(incident, 0x5678));
        }
    }
}
