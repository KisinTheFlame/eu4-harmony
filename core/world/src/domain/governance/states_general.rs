//! States General comes from the reform stack, independently of the
//! government's ordinary powers and interactions.
use super::*;
use crate::{
    domain::{development, REFORMS},
    economy::{localized, Value},
    Country,
};
use eu4_harmony_core_native::{containers, points::GameFunction};
use std::ffi::CStr;

const ELIGIBLE: GameFunction<1> = GameFunction::at(0x3d84e0);
const SIDES: GameFunction<1> = GameFunction::at(0x7b3870);
const KEY: usize = 0x10;
const MODIFIER: usize = 0x30;
const BALANCE: usize = 0x2278;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(ELIGIBLE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 20", "States General DLC and reform check"),
        Point::keep(SIDES, "40 53 48 83 ec 60 48 8b 99 d8 01 00 00 48 85 db", "Resolve the States General reform attribute"),
        Point::keep(0x3d8596, "83 78 14 00", "States General side count").uses(&[containers::ARRAY_COUNT]),
        Point::keep(0xf3d8b0, "48 8b 48 08 48 8b 59 08", "States General second side").uses(&[containers::ARRAY_DATA]),
        Point::keep(0x7ae45d, "48 83 c2 10", "States General side key").uses(&[KEY]),
        Point::keep(0xf3d7b5, "48 8b 43 30 48 8d 4b 30 ff 50 40", "States General modifier and localized name").uses(&[MODIFIER]),
        Point::keep(0xf3d813, "ff 50 50", "States General modifier breakdown").uses(&[crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT]),
        Point::keep(0xf3e0b3, "8b 98 78 22 00 00", "States General balance").uses(&[BALANCE]),
        Point::keep(0xf3dd8b, "c7 45 97 47 46 58 5f", "States General sprite prefix"),
    ]
}

values! {
    StatesGeneralSide {
        sprite: GameText,
        tip: Tip,
    }
}
values! {
    StatesGeneral {
        statists: StatesGeneralSide,
        monarchists: StatesGeneralSide,
        value: GameText,
        tip: GameText,
    }
    balance: i32,
}

struct Side {
    key: Vec<u8>,
    name: GameText,
    effects: GameText,
}

impl Side {
    fn read(m: &Memory, at: usize) -> GResult<Self> {
        Ok(Self {
            key: game_string::read(m, at + KEY)?,
            name: development::modifier_name(m, at + MODIFIER)?,
            effects: development::modifier_lines(m, at + MODIFIER, false)?,
        })
    }

    fn publish(&self, m: &Memory, title: &CStr, explanation: &CStr) -> GResult<StatesGeneralSide> {
        let sprite = text([b"GFX_".as_slice(), &self.key].concat())?;
        let heading = localized(m, title, [(c"NAME", Value::Text(self.name.as_bytes()))])?;
        let main = text(government::effect_text(heading.into_bytes(), self.effects.as_bytes()))?;
        let key = CString::new([self.key.as_slice(), b"_MECHANIC_TOOLTIP"].concat()).map_err(|_| "invalid States General side key".to_string())?;
        let name = game_string::localized(m, key.as_ptr() as usize)?;
        let delayed = localized(m, explanation, [(c"NAME", Value::Text(&name))])?;
        Ok(StatesGeneralSide { sprite, tip: Tip::new(main, delayed) })
    }
}

fn value(balance: i32) -> GResult<GameText> {
    // The sign precedes truncation, so a small negative balance displays -0.
    let sign = if balance < 0 { "-" } else { "" };
    let number = format!("{sign}{}", balance.unsigned_abs() / 10);
    text([b"\xa7Y".as_slice(), number.as_bytes(), b"\xa7!"].concat())
}

fn active_tip(balance: i32, statists: &Side, monarchists: &Side) -> GResult<GameText> {
    let side = if balance > 0 { monarchists } else { statists };
    text([b"\xa7Y".as_slice(), side.name.as_bytes(), b"\xa7!\n", side.effects.as_bytes()].concat())
}

pub(super) fn capture(m: &Memory, country: Country) -> GResult<Option<StatesGeneral>> {
    if ELIGIBLE.call(m, [country.addr()])? as u8 == 0 {
        return Ok(None);
    }
    let stack = REFORMS.target().call(m, [country.addr()])?;
    let sides = SIDES.call(m, [stack])?;
    // The native gate only tests for a nonempty array. A mod may supply
    // an incomplete pair. Keep the rest of the government page available.
    if sides == 0 || m.i32(sides + containers::ARRAY_COUNT)? < 2 {
        return Ok(None);
    }
    let data = m.ptr(sides + containers::ARRAY_DATA)?;
    if data == 0 {
        return Ok(None);
    }
    let first = m.ptr(data)?;
    let second = m.ptr(data + size_of::<usize>())?;
    if first == 0 || second == 0 {
        return Ok(None);
    }
    let statists = Side::read(m, first)?;
    let monarchists = Side::read(m, second)?;
    let balance = m.i32(country.addr() + BALANCE)?;
    Ok(Some(StatesGeneral {
        statists: statists.publish(m, c"STATISTS_IRO", c"STATISTS_DRO")?,
        monarchists: monarchists.publish(m, c"MONARCHISTS_IRO", c"MONARCHISTS_DRO")?,
        value: value(balance)?,
        tip: active_tip(balance, &statists, &monarchists)?,
        balance,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn only_eligible_complete_pairs_publish_both_localized_tooltips() {
        extern "C" fn eligible(country: &usize) -> usize {
            *country
        }
        extern "C" fn reforms(country: &[usize; 2]) -> usize {
            country[1]
        }
        extern "C" fn sides(stack: &usize) -> usize {
            *stack
        }
        extern "C" fn name(at: usize) -> usize {
            at + 8
        }
        extern "C" fn effects(at: usize, out: *mut u8, a: usize, b: usize, c: usize, tag: usize, d: usize) {
            if [a, b, c, d] == [0; 4] && tag == eu4_harmony_core_native::objects::RouteOptions::NO_TAG as usize {
                let first = unsafe { game_string::text(name(at) as *const u8) } == b"A";
                unsafe { game_string::set_inline(out, if first { b"+1" } else { b"+2" }) };
            }
        }
        extern "C" fn unused(_: usize) {}
        extern "C" fn lookup(out: *mut u8, key: *const std::ffi::c_char, args: usize, count: usize) {
            let value = if count == 1 && unsafe { CStr::from_ptr(*(args as *const *const std::ffi::c_char)) } == c"NAME" {
                unsafe { game_string::text((args + game_string::VALUE_TEXT) as *const u8) }
            } else {
                b""
            };
            let result: &[u8] = match (unsafe { CStr::from_ptr(key) }.to_bytes(), value) {
                (b"left_MECHANIC_TOOLTIP", b"") => b"L",
                (b"right_MECHANIC_TOOLTIP", b"") => b"R",
                (b"STATISTS_IRO", b"A") => b"first\n",
                (b"MONARCHISTS_IRO", b"B") => b"second",
                (b"STATISTS_DRO", b"L") => b"left detail",
                (b"MONARCHISTS_DRO", b"R") => b"right detail",
                _ => b"",
            };
            unsafe { game_string::set_inline(out, result) };
        }
        let image = Image::new();
        image
            .function(ELIGIBLE.rva(), eligible as *const ())
            .function(REFORMS.target().rva(), reforms as *const ())
            .function(SIDES.rva(), sides as *const ())
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ());
        let side = |key, title| {
            let table = Object::new(0x58).u64(0x40, name as *const () as u64).u64(0x50, effects as *const () as u64);
            Object::new(MODIFIER + 8 + game_string::OBJECT).string(KEY, key).points_to(MODIFIER, table).string(MODIFIER + 8, title)
        };
        let pair = Object::new(16).points_to(0, side("left", "A")).points_to(8, side("right", "B"));
        let header = Object::new(24).points_to(containers::ARRAY_DATA, pair).i32(containers::ARRAY_COUNT, 2);
        let stack = Object::new(8).u64(0, header.at() as u64);
        let source = Object::new(BALANCE + 4).i32(BALANCE, 5).points_to(8, stack);
        let country = Country::from_addr(source.at()).unwrap();
        let m = image.memory();
        assert_eq!(capture(m, country).unwrap(), None);
        source.set(0, &[1]);
        let row = capture(m, country).unwrap().unwrap();
        assert_eq!(row.statists.sprite.as_bytes(), b"GFX_left");
        assert_eq!(row.monarchists.sprite.as_bytes(), b"GFX_right");
        assert_eq!(row.statists.tip.main.as_bytes(), b"first\n+1");
        assert_eq!(row.statists.tip.delayed.as_bytes(), b"left detail");
        assert_eq!(row.monarchists.tip.main.as_bytes(), b"second\n+2");
        assert_eq!(row.monarchists.tip.delayed.as_bytes(), b"right detail");
        assert_eq!(row.tip.as_bytes(), b"\xa7YB\xa7!\n+2");
        assert_eq!(row.value.as_bytes(), b"\xa7Y0\xa7!");
        header.set(containers::ARRAY_COUNT, &1i32.to_le_bytes());
        assert_eq!(capture(m, country).unwrap(), None);
    }

    #[test]
    fn displayed_balance_truncates_after_choosing_the_sign() {
        for (raw, expected) in [(-1000, "-100"), (-999, "-99"), (-9, "-0"), (0, "0"), (9, "0"), (529, "52"), (1000, "100")] {
            assert_eq!(value(raw).unwrap().as_bytes(), [b"\xa7Y".as_slice(), expected.as_bytes(), b"\xa7!"].concat());
        }
    }

    #[test]
    fn only_a_strictly_positive_balance_gives_power_to_the_second_side() {
        let side = |name: &str, effects: &str| Side { key: Vec::new(), name: text(name).unwrap(), effects: text(effects).unwrap() };
        let first = side("A", "+1");
        let second = side("B", "+2");
        for raw in [-1, 0, 1] {
            let expected = if raw > 0 { b"\xa7YB\xa7!\n+2" } else { b"\xa7YA\xa7!\n+1" };
            assert_eq!(active_tip(raw, &first, &second).unwrap().as_bytes(), expected);
        }
    }
}
