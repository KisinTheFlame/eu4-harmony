//! Evaluate provinces_to_highlight on the simulation thread. The native walk
//! needs a script scope and an array of flags, not the rest of the idler.
use super::{localized, text, GameText};
use crate::{conditions::Scope, domain::ProvinceId, GResult, Tag};
use eu4_harmony_core_native::{
    containers::{self, ARRAY_COUNT, ARRAY_DATA},
    memory::Memory,
    points::{GameFunction, Point},
};

pub(in crate::domain) const MARK: GameFunction<3> = GameFunction::at(0xe1ade0);
const HIGHLIGHT: u8 = 4;

#[repr(C)]
struct Flags {
    unused: usize,
    data: *mut u8,
    capacity: i32,
    count: i32,
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(MARK, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Mark provinces matching the highlight conditions"),
        Point::keep(0xe1ae15, "be 01 00 00 00 41 39 77 14", "Walk province flags from one to the array length").uses(&[std::mem::offset_of!(Flags, count)]),
        Point::keep(0xe1ae87, "49 8b 5d 08 49 63 45 14", "Read the highlight trigger's children").uses(&[ARRAY_DATA, ARRAY_COUNT]),
        Point::keep(0xe1aebb, "49 8b 47 08 80 0c 28 04", "Set the highlight bit in the supplied array")
            .uses(&[std::mem::offset_of!(Flags, data), HIGHLIGHT as usize]),
    ]
}

/// Reuse a private flag array for one page. The native routine ORs the
/// highlight bit into its output, so clear it before evaluating each row.
#[derive(Default)]
pub(super) struct Highlights {
    flags: Vec<u8>,
    published: usize,
}

/// An active estate agenda retains its own script targets. Evaluate in a
/// private copy so that trigger evaluation cannot advance its live cursors.
pub(in crate::domain) fn scoped(m: &Memory, ctx: &crate::Ctx, from: usize, trigger: usize) -> GResult<Box<[ProvinceId]>> {
    Highlights::default().evaluate(m, ctx, trigger, || Scope::copy(m, from))
}

impl Highlights {
    pub(super) fn capture(&mut self, m: &Memory, ctx: &crate::Ctx, target: Tag, trigger: usize) -> GResult<Box<[ProvinceId]>> {
        self.evaluate(m, ctx, trigger, || Scope::new(m, target, 0))
    }

    fn evaluate<'m>(&mut self, m: &'m Memory, ctx: &crate::Ctx, trigger: usize, scope: impl FnOnce() -> GResult<Box<Scope<'m>>>) -> GResult<Box<[ProvinceId]>> {
        if containers::bounded(m.i32(trigger + ARRAY_COUNT)?, containers::MOST)? == 0 {
            return Ok(Box::default());
        }
        if self.flags.is_empty() {
            self.flags.resize(crate::province_array(m, ctx.world)?.count, 0);
        }
        let mut scope = scope()?;
        self.mark(m, scope.address(), trigger)
    }

    fn mark(&mut self, m: &Memory, scope: usize, trigger: usize) -> GResult<Box<[ProvinceId]>> {
        self.flags.fill(0);
        let count = self.flags.len() as i32;
        let mut flags = Flags { unused: 0, data: self.flags.as_mut_ptr(), capacity: count, count };
        MARK.call(m, [&raw mut flags as usize, scope, trigger])?;
        let ids: Box<[_]> = self.flags.iter().enumerate().filter(|(_, bit)| **bit & HIGHLIGHT != 0).filter_map(|(i, _)| ProvinceId::new(i as u32)).collect();
        self.published += std::mem::size_of_val(&*ids);
        if self.published > 4 << 20 {
            return Err("province highlights exceed page capacity".to_owned().into());
        }
        Ok(ids)
    }
}

pub(super) fn conditions(m: &Memory, lines: GameText, targets: &[ProvinceId]) -> GResult<super::Tip> {
    if targets.is_empty() {
        return Ok(lines.into());
    }
    let hint = localized(m, "CLICK_TO_CENTER_HIGHLIGHTED")?;
    Ok(text([lines.as_bytes(), b"\n\n", hint.as_bytes()].concat())?.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Image;

    #[test]
    fn only_matching_provinces_add_the_localized_center_hint() {
        use eu4_harmony_core_native::game_string;
        extern "C" fn localize(out: usize, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            if unsafe { std::ffi::CStr::from_ptr(key) } == c"CLICK_TO_CENTER_HIGHLIGHTED" {
                unsafe { game_string::set_inline(out as *mut u8, b"hint") };
            }
            out
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(game_string::LOCALIZE_AT.rva(), localize as *const ()).function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let lines = text(b"conditions".to_vec()).unwrap();
        assert_eq!(conditions(image.memory(), lines.clone(), &[]).unwrap().main, lines);
        let tip = conditions(image.memory(), lines, &[ProvinceId::new(1).unwrap()]).unwrap();
        assert_eq!(tip.main.as_bytes(), b"conditions\n\nhint");
    }

    #[test]
    fn each_row_receives_only_its_own_matches_in_map_order() {
        extern "C" fn mark(flags: *mut Flags, scope: usize, trigger: usize) -> usize {
            let out = unsafe { &mut *flags };
            if out.count == 6 && scope == 7 {
                let flags = unsafe { std::slice::from_raw_parts_mut(out.data, out.count as usize) };
                flags[0] |= HIGHLIGHT;
                flags[2] |= 2;
                if trigger == 1 {
                    flags[5] |= HIGHLIGHT;
                    flags[2] |= HIGHLIGHT;
                }
            }
            0
        }
        let image = Image::new();
        image.function(MARK.rva(), mark as *const ());
        let mut scan = Highlights { flags: vec![0; 6], published: 0 };
        let targets = scan.mark(image.memory(), 7, 1).unwrap();
        assert_eq!(*targets, [2, 5].map(|id| ProvinceId::new(id).unwrap()));
        assert!(scan.mark(image.memory(), 7, 2).unwrap().is_empty());
        assert_eq!(scan.published, 2 * size_of::<ProvinceId>());
    }
}
