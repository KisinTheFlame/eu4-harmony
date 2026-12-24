use super::*;
use crate::{
    commands::{type_name, write, Block},
    domain::{development::DRILLING, CheckedCall},
    economy::{self, Value},
    Country,
};
use eu4_harmony_core_native::points::GameFunction;

const TOTAL: GameFunction<1> = GameFunction::at(0x116420);
const MOTHBALLED: GameFunction<1> = GameFunction::at(0x11ed70);
const AUTOMATIC: u32 = 0x32bf;
const ACTOR: u32 = 0x2a05;
const VALUE: u32 = 0x1b7;
static HAS_DRILLING: CheckedCall<1> = CheckedCall::direct(0xfb94b9, "e8 b2 67 11 ff", "Drilling in the automatic maintenance tooltip");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(TOTAL, "8b 81 d4 1f 00 00 c3", "Number of forts"),
        Point::keep(MOTHBALLED, "48 8b 81 b8 1f 00 00 48 2b 81 b0 1f 00 00 48 c1 f8 02 c3", "Number of mothballed forts"),
        Point::keep(0xfbbbdc, "0f b6 b1 71 28 00 00", "Automatic maintenance at war").uses(&[Country::AUTOMATIC_MAINTENANCE]),
        Point::keep(0xfbbc5d, "c7 40 44 bf 32 00 00", "Automatic maintenance command").uses(&[AUTOMATIC as usize]),
        Point::keep(0x2a0c45, "ba 05 2a 00 00", "Automatic maintenance country").uses(&[ACTOR as usize]),
        Point::keep(0x2a0c66, "ba b7 01 00 00", "Automatic maintenance enabled").uses(&[VALUE as usize]),
        Point::keep(0xfb94b2, "48 8d 0d 6b 6a 38 01", "Automatic maintenance drilling setting").uses(&[DRILLING]),
        HAS_DRILLING.point(),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forts {
    pub label: GameText,
    pub active: Tip,
    pub mothball: Choice,
    pub activate: Choice,
    pub automatic: bool,
    pub toggle: Choice,
}

impl Forts {
    pub(super) fn bytes(&self) -> usize {
        self.label.byte_len() + self.active.bytes() + self.mothball.bytes() + self.activate.bytes() + self.toggle.bytes()
    }
}

struct Counts {
    total: i32,
    mothballed: i32,
}

impl Counts {
    fn label(&self) -> GResult<GameText> {
        let count = format!("{}/{}", self.total - self.mothballed, self.total);
        if self.total == 0 {
            return text(count.into_bytes());
        }
        let color = if self.mothballed == self.total {
            b'R'
        } else if self.mothballed == 0 {
            b'G'
        } else {
            b'Y'
        };
        text([&[0xa7, color][..], count.as_bytes(), b"\xa7!"].concat())
    }

    fn reason(&self, mothball: bool) -> Option<&'static str> {
        if self.total == 0 {
            Some("NO_FORTS")
        } else if mothball && self.mothballed >= self.total {
            Some("ALL_MOTHBALLED")
        } else if !mothball && self.mothballed == 0 {
            Some("ALL_ACTIVATED")
        } else {
            None
        }
    }
}

fn toggle(m: &Memory, tag: Tag, automatic: bool, drilling: bool) -> GResult<Choice> {
    let name = |token| type_name(m, token).ok_or_else(|| format!("missing automatic maintenance token {token:#x}"));
    let mut fields = Block::new().tag(&name(ACTOR)?, tag.letters());
    if !automatic {
        fields = fields.word(&name(VALUE)?, "yes");
    }
    let mut main = localized(m, "AUTOMATIC_MAINTENANCE_DESC")?.into_bytes();
    if drilling {
        main.extend(localized(m, "AUTOMATIC_MAINTENANCE_DRILL")?.into_bytes());
    }
    Choice::new(trim(m, &main)?, GameText::empty(), Some(write(&name(AUTOMATIC)?, fields)))
}

pub(super) fn drilling(m: &Memory) -> GResult<bool> {
    Ok(HAS_DRILLING.target().call(m, [m.at(DRILLING)])? as u8 != 0)
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, drilling: bool) -> GResult<Forts> {
    let country = ctx.country.addr();
    let counts = Counts { total: TOTAL.call(m, [country])? as i32, mothballed: MOTHBALLED.call(m, [country])? as i32 };
    let choice = |key, mothball| {
        let reason = counts.reason(mothball);
        let delayed = reason.map(|key| localized(m, key)).transpose()?.unwrap_or_default();
        Choice::new(localized(m, key)?, delayed, reason.is_none().then(|| forces::fort_order(ctx.player, mothball)))
    };
    let label = counts.label()?;
    let active = economy::localized(m, c"FORTS_ACTIVE", [(c"X", Value::Text(label.as_bytes()))])?.into();
    let automatic = ctx.country.automatic_maintenance(m)? != 0;
    Ok(Forts {
        label,
        active,
        mothball: choice("MOTHBALL_ALL", true)?,
        activate: choice("ACTIVATE_ALL", false)?,
        automatic,
        toggle: toggle(m, ctx.player, automatic, drilling)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fort_colors_and_disabled_reasons_follow_both_counts() {
        for (total, mothballed, label, mothball, activate) in [
            (0, 0, b"0/0".as_slice(), Some("NO_FORTS"), Some("NO_FORTS")),
            (3, 0, b"\xa7G3/3\xa7!", None, Some("ALL_ACTIVATED")),
            (3, 1, b"\xa7Y2/3\xa7!", None, None),
            (3, 3, b"\xa7R0/3\xa7!", Some("ALL_MOTHBALLED"), None),
        ] {
            let counts = Counts { total, mothballed };
            assert_eq!(counts.label().unwrap().as_bytes(), label);
            assert_eq!(counts.reason(true), mothball);
            assert_eq!(counts.reason(false), activate);
        }
    }
}
