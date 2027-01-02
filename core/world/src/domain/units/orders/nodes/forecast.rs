//! The node tooltip compares the fleet's contribution with its maintenance.
//! The mission and maintenance are shared by all rows for this fleet.
use super::*;
use crate::domain::mechanics::SIGNED_BALANCE;

static BONUS: CheckedCall<4> = CheckedCall::direct(0x141b216, "e8 25 7c f6 fe", "Country trade power modifier at a node");
static POWER: CheckedCall<5> = CheckedCall::direct(0x141b24e, "e8 9d 54 4f ff", "Fleet trade power at a node");
static INCOME: CheckedCall<5> = CheckedCall::direct(0x141b2cc, "e8 8f af 73 ff", "Trade income before and after a fleet arrives");
static COST: CheckedCall<2> = CheckedCall::direct(0x141b399, "e8 92 8a 2e 00", "Format fleet maintenance");

pub(super) fn points() -> Vec<Point> {
    vec![
        BONUS.point(),
        POWER.point(),
        INCOME.point(),
        COST.point(),
        Point::keep(0x141b193, "83 b8 88 02 00 00 03", "Skip the income forecast for pirate hunting"),
        Point::keep(0x141b1b9, "48 8b 88 f8 01 00 00 48 8b 01 ff 50 50", "Current fleet mission for the trade forecast")
            .uses(&[Unit::TASK, Unit::MISSION_KIND_SLOT]),
        Point::keep(0x141bdcc, "00 01 01 01 00 00 00 00 00 00 00 00 00 00 00 00 00", "Fleet missions excluded from the forecast"),
        Point::keep(0x141b2f3, "ff 90 b8 00 00 00", "Fleet maintenance for the trade forecast").uses(&[Unit::MAINTENANCE]),
    ]
}

#[repr(C)]
#[derive(Default)]
struct Income {
    current: i32,
    projected: i32,
}

pub(super) struct FleetCost {
    amount: i32,
    label: Vec<u8>,
}

fn power_with_bonus(power: i32, bonus: i32) -> i32 {
    (i64::from(power) * i64::from(bonus.wrapping_add(1000)) / 1000) as i32
}

// The three unsigned-magnitude fields truncate the last decimal digit.
// The game separately rounds maintenance and formats the signed balances.
fn decimal(value: i32) -> String {
    let n = value.unsigned_abs();
    format!("{}{}.{:02}", if value < 0 { "-" } else { "" }, n / 1000, n % 1000 / 10)
}

pub(super) fn append(target: &mut GameText, line: &GameText) -> GResult<()> {
    let mut bytes = target.as_bytes().to_vec();
    if !bytes.is_empty() && !bytes.ends_with(b"\n") && !line.as_bytes().starts_with(b"\n") {
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(line.as_bytes());
    *target = text(bytes)?;
    Ok(())
}

impl FleetCost {
    pub(super) fn read(m: &Memory, fleet: &Fleet) -> GResult<Option<Self>> {
        let task = fleet.unit.task(m)?;
        if fleet.mode == Mission::Pirates || task == 0 || matches!(m.call(m.vslot(task, Unit::MISSION_KIND_SLOT)?, &[task])? as i32, 1..=3) {
            return Ok(None);
        }
        let unit = fleet.unit.addr();
        let mut amount = 0i32;
        m.call(m.vslot(unit, Unit::MAINTENANCE)?, &[unit, &raw mut amount as usize])?;
        let label = game_string::written(m, |out| COST.target().call(m, [out, &raw const amount as usize]))?.1;
        Ok(Some(Self { amount, label }))
    }

    pub(super) fn describe(&self, m: &Memory, fleet: &Fleet, node: TradeNode, name: &GameText, steering: bool) -> GResult<GameText> {
        let mut bonus = 0i32;
        let mut power = 0i32;
        let mut ships = 0i32;
        BONUS.target().call(m, [fleet.ctx.country.addr(), &raw mut bonus as usize, node.addr(), 0])?;
        POWER.target().call(m, [fleet.unit.addr(), &raw mut power as usize, &raw mut ships as usize, 0, node.addr()])?;
        let added = power_with_bonus(power, bonus);
        let mut income = Income::default();
        INCOME.target().call(m, [node.addr(), &raw mut income as usize, fleet.ctx.player.0 as usize, &raw const added as usize, usize::from(steering)])?;
        let change = income.projected.wrapping_sub(income.current);
        let net = change.wrapping_sub(self.amount);
        let direction = |value: i32| localized(m, if value < 0 { c"DIR_LOSS" } else { c"DIR_PROF" }, []);
        let signed = |value: i32| game_string::written(m, |out| SIGNED_BALANCE.call(m, [out, &raw const value as usize, 2, 1, 0]));
        localized(
            m,
            c"POWER_INC_TO_HERE",
            [
                (c"POW", Value::Text(decimal(added).as_bytes())),
                (c"NODE", Value::Text(name.as_bytes())),
                (c"CURRENTINCOME", Value::Text(decimal(income.current).as_bytes())),
                (c"INCOME", Value::Text(decimal(income.projected).as_bytes())),
                (c"INCOMEDIFFERENCE", Value::Text(&signed(change)?.1)),
                (c"INCOMEDIR", Value::Text(direction(change)?.as_bytes())),
                (c"MAIN", Value::Text(&self.label)),
                (c"PROFIT", Value::Text(&signed(net)?.1)),
                (c"DIR", Value::Text(direction(net)?.as_bytes())),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_power_uses_wide_fixed_point_products_and_truncates_for_display() {
        assert_eq!(power_with_bonus(3_000_001, 500), 4_500_001);
        assert_eq!(power_with_bonus(8_999, -1000), 0);
        assert_eq!(decimal(1_999), "1.99");
        assert_eq!(decimal(-11), "-0.01");
        assert_eq!(decimal(i32::MIN), "-2147483.64");
    }
}
