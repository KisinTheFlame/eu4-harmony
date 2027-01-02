use super::{local, text, Action, Command, GResult, GameText, Memory};
use crate::commands::{write, Block};
use crate::economy::{
    localized,
    Value::{Integer, Text},
};
use eu4_harmony_core_native::points::{GameFunction, Point};

/// A country's national focus: 0 to 2 a kind of power, 3 none.
pub const FOCUS: usize = 0x2868;
pub const NONE: i32 = 3;
/// Whether the country may change its focus now: `(country, text)`, the
/// text, when not null, given the line saying when it may.
pub const MAY_CHANGE: GameFunction<2> = GameFunction::at(0x3db490);
const FOCUSED: usize = 0x233df2c;
const OTHER: usize = 0x233df28;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0xed6f3cusize, "48 8d 1d e9 6f 46 01", "Monthly points for the national focus").uses(&[FOCUSED]),
        Point::keep(0xed7071usize, "48 8d 05 b0 6e 46 01", "Monthly points for the other powers").uses(&[OTHER]),
        Point::keep(MAY_CHANGE, "40 55 53 56 57 41 56 48 8d 6c 24 90 48 81 ec 70 01 00 00 4c 8b f2 48 8b", "national focus may change"),
        // A focus button asks whether the focus may change, then reads the
        // focus to tell setting it from removing it.
        Point::keep(0xed663fusize, "48 8b cf e8 49 4e 50 ff 84 c0 0f 84 0a 02 00 00 8b 87 68 28 00 00", "focus button").uses(&[FOCUS]),
    ]
}

pub(super) fn buttons(m: &Memory, country: usize, current: i32) -> GResult<[Action; 3]> {
    let (may, reason) = eu4_harmony_core_native::game_string::written(m, |out| MAY_CHANGE.call(m, [country, out]))?;
    let enabled = may as u8 != 0;
    let gain = m.i32(m.at(FOCUSED))?;
    let loss = m.i32(m.at(OTHER))?;
    let button = |index: i32, key| -> GResult<Action> {
        let power = local(m, key)?;
        let selected = current == index;
        let description = if current == NONE {
            local(m, "NAT_FOCUS_NOT_SET_DESC")?
        } else {
            let (key, value) = if selected { (c"NAT_FOCUS_DESC", gain) } else { (c"NAT_FOCUS_NOT_DESC", loss) };
            localized(m, key, [(c"POWER", Text(power.as_bytes())), (c"VAL", Integer(value))])?
        };
        // The cooldown writer supplies its own separator before the description.
        let main = text([&reason[..], description.as_bytes()].concat())?;
        let delayed = if !enabled {
            GameText::empty()
        } else if selected {
            localized(m, c"NAT_FOCUS_UNSET_DESC", [(c"POWER", Text(power.as_bytes())), (c"VAL", Integer(gain))])?
        } else {
            localized(m, c"NAT_FOCUS_CHANGE_DESC", [(c"POWER", Text(power.as_bytes())), (c"VAL", Integer(gain)), (c"OTHERVAL", Integer(loss))])?
        };
        Ok(Action { enabled, tooltip: main, delayed, confirm: None, command: Command::Focus { before: current, after: if selected { NONE } else { index } } })
    };
    Ok([button(0, "ADM_POWER")?, button(1, "DIP_POWER")?, button(2, "MIL_POWER")?])
}

/// The focus command in its written form: the country by its tag and the
/// focus as a number, 3 for none, as the focus buttons make it.
pub fn written(country: [u8; 3], focus: i32) -> String {
    write("set_national_focus_command", Block::new().tag("country", country).word("power", focus))
}
