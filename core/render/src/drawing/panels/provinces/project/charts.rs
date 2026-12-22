//! The chart copies each input slice into its own display vector. No country
//! or node reference is supplied to the setter.
use super::*;
use eu4_harmony_core_world::domain::provinces::{TradeColor, TradeShares};

const SPRITE: usize = 0x360;
const PIE: usize = 0x1d979c0;
static SET_CHART: CheckedCall<2> = CheckedCall::direct(0x13d7c49, "e8 62 6b 1b 00", "copy trade chart sectors");

pub(super) fn points() -> Vec<Point> {
    vec![
        SET_CHART.point(),
        Point::keep(0x13d781d, "ff 92 60 03 00 00", "trade chart sprite").uses(&[SPRITE]),
        Point::keep(0x158dbf0, "48 8d 05 c9 9d 80 00 48 89 07", "pie chart class").uses(&[PIE]),
    ]
}

#[repr(C, align(8))]
struct Sector {
    weight: i32,
    reserved: [u32; 3],
    kind: u32,
    padding: u32,
    rgba: [u32; 4],
    flags: u8,
    tail: [u8; 7],
}
const _: () = assert!(size_of::<Sector>() == 48);
impl Sector {
    fn new(weight: i32, color: &TradeColor) -> Self {
        Self {
            weight,
            reserved: [0; 3],
            kind: color.kind,
            padding: 0,
            rgba: [color.red, color.green, color.blue, color.alpha],
            flags: color.flags,
            tail: [0; 7],
        }
    }
}
fn retention(shares: TradeShares) -> Vec<Sector> {
    let total = i64::from(shares.retain) + i64::from(shares.pull);
    if total < 1000 {
        return vec![];
    }
    let percent = |n: i32| ((i64::from(n) * 1000 / total + 5) / 10) as i32;
    let green = TradeColor { kind: 357, red: 0.23f32.to_bits(), green: 0.65f32.to_bits(), blue: 0.23f32.to_bits(), alpha: 1f32.to_bits(), flags: 0 };
    let red = TradeColor { red: green.green, green: green.red, ..green.clone() };
    vec![Sector::new(percent(shares.retain), &green), Sector::new(percent(shares.pull), &red)]
}
#[repr(C, align(8))]
struct Sectors {
    begin: usize,
    end: usize,
    capacity: usize,
}
impl Pass<'_> {
    fn chart(&mut self, root: usize, icon: &CStr, field: Field, items: &[Sector]) -> Result<()> {
        let Some(target) = self.w.icon(root, icon)? else { return Ok(()) };
        let m = self.w.m;
        if m.ptr(target.0)? != m.at(classes::ICON) {
            return Ok(());
        }
        let sprite = self.w.call(target.0, SPRITE, &[target.0])?;
        if sprite == 0 || m.ptr(sprite)? != m.at(PIE) {
            return Ok(());
        }
        let begin = items.as_ptr() as usize;
        let end = begin + size_of_val(items);
        let sectors = Sectors { begin, end, capacity: end };
        self.w.check()?;
        SET_CHART.target().call(m, [sprite, &raw const sectors as usize])?;
        self.w.check()?;
        self.icon_tip(root, icon, field)
    }
    pub(super) fn siege_timer(&mut self, root: usize) -> Result<()> {
        self.chart(root, c"siege_tick_pie", Timer, &timer(self.page.siege_percent))
    }
    pub(super) fn charts(&mut self, root: usize) -> Result<()> {
        self.chart(root, c"retention_power", Retention, &retention(self.page.shares))?;
        let countries = self.page.countries.iter().filter(|r| r.power > 0).filter_map(|r| Some(Sector::new(r.power, r.color.as_ref()?))).collect::<Vec<_>>();
        self.chart(root, c"income_sharing_power", Distribution, &countries)
    }
}

fn timer(elapsed: u8) -> [Sector; 4] {
    let remaining = 100 - i32::from(elapsed.min(100));
    let first = (remaining - 75).max(0);
    let rest = remaining - first;
    let gray = TradeColor { kind: 357, red: 0.5f32.to_bits(), green: 0.5f32.to_bits(), blue: 0.5f32.to_bits(), alpha: 1f32.to_bits(), flags: 0 };
    let green = TradeColor { red: 0, green: 1f32.to_bits(), blue: 0, ..gray.clone() };
    [Sector::new(first, &gray), Sector::new(25 - first, &green), Sector::new(rest, &gray), Sector::new(75 - rest, &green)]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn siege_timer_rotates_at_the_quarter_boundary() {
        assert_eq!(timer(0).map(|s| s.weight), [25, 0, 75, 0]);
        assert_eq!(timer(25).map(|s| s.weight), [0, 25, 75, 0]);
        assert_eq!(timer(100).map(|s| s.weight), [0, 25, 0, 75]);
    }
    #[test]
    fn empty_and_asymmetric_trade_charts() {
        assert!(retention(TradeShares::default()).is_empty());
        let sectors = retention(TradeShares { retain: 1000, pull: 2000 });
        assert_eq!([sectors[0].weight, sectors[1].weight], [33, 67]);
        assert_eq!(sectors[0].rgba[1], sectors[1].rgba[0]);
        assert_eq!(std::mem::offset_of!(Sector, flags), 40);
    }
}
