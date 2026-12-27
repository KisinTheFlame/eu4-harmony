//! Pure reads shared by the subject rows and the two page modes.
use super::*;
use crate::domain::{
    development::{institutions::scaled_sources, number},
    dialogs::hover::topbar::with_tooltip_aggregate,
};
use eu4_harmony_core_native::objects::gui::functions::EMPTY_TOOLTIP;
pub(in crate::domain::foreign) const FORMAT_FIXED: GameFunction<4> = GameFunction::at(0x1703850);
use super::super::countries::OPINION_LINES;
const FORMAT_OPINION: GameFunction<3> = GameFunction::at(0x14be7e0);
const FORMAT_LIBERTY: GameFunction<2> = GameFunction::at(0xaf32c0);
const ARMY_STRENGTH: GameFunction<2> = GameFunction::at(0xd721c0);
const ENTRY_INCOME: GameFunction<3> = GameFunction::at(0xf60370);
const ENTRY_EFFICIENCY: GameFunction<2> = GameFunction::at(0xf60fd0);
const TRADE_POWER: GameFunction<3> = GameFunction::at(0xf5cd50);
const ISOLATION: GameFunction<1> = GameFunction::at(0xa7ee60);
const BENEFITS: GameFunction<2> = GameFunction::at(0xb216f0);
const BENEFIT_DETAILS: GameFunction<3> = GameFunction::at(0xb21850);
const COLONY_TIP: GameFunction<2> = GameFunction::at(0xf55ad0);
const VASSAL_TIP: GameFunction<2> = GameFunction::at(0xf56030);
const FOCUS_TIP: GameFunction<2> = GameFunction::at(0xf4ec20);
const TRIBUTE_TIP: GameFunction<3> = GameFunction::at(0xf611d0);
const TREASURE: GameFunction<1> = GameFunction::at(0x3e1c80);
const REACHABLE: GameFunction<1> = GameFunction::at(0x3e1d30);
const TRIBUTE_STATUS: GameFunction<2> = GameFunction::at(0xb1bac0);
static BASE_TRIBUTE: CheckedCall<3> = CheckedCall::direct(0xf516a7, "e8 d4 8a bc ff", "yearly tribute base");
const VIEWER: usize = 0xc0;
const ENTRY: usize = 0x1d438f0;
const ENTRY_TAG: usize = 0x68;
const ENTRY_KIND: usize = 0x98;
const SORT_BY_CITIES: usize = 0x145;
const FLEET_SCALE: usize = 0x233dd14;
pub(in crate::domain) const EL_DORADO: usize = 0x233ff64;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf631f7, "80 b8 45 01 00 00 00", "Subject type uses cities for bonus sorting").uses(&[SORT_BY_CITIES]),
        Point::keep(0xf6321e, "8b 80 c8 1f 00 00", "Subject bonus sort value").uses(&[Country::CITIES]),
        Point::keep(FORMAT_FIXED, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48", "format a fixed amount"),
        Point::keep(FORMAT_OPINION, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 48", "subject opinion"),
        Point::keep(FORMAT_LIBERTY, "48 89 5c 24 08 55 48 8d 6c 24 a9 48 81 ec c0 00", "colored liberty desire"),
        Point::keep(ARMY_STRENGTH, "48 89 5c 24 18 48 89 6c 24 20 57 48 83 ec 20 48", "army strength"),
        Point::keep(ENTRY_INCOME, "4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08 55", "subject payment and tooltip"),
        Point::keep(ENTRY_EFFICIENCY, "40 53 48 83 ec 20 48 8b da 4c 8b 41 68 4c 8b 15", "subject efficiency sort value"),
        Point::keep(TRADE_POWER, "4c 89 44 24 18 48 89 4c 24 08 55 53 56 57 41 54", "trade power transferred to the viewer"),
        Point::keep(ISOLATION, "40 57 48 83 ec 20 80 3d bf 10 8c 01 00 48 8b f9", "religion uses isolationism"),
        Point::keep(BENEFITS, "48 89 5c 24 08 48 89 54 24 10 57 48 83 ec 70 48", "subject benefits"),
        Point::keep(BENEFIT_DETAILS, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48", "subject benefit details"),
        Point::keep(COLONY_TIP, "48 89 5c 24 20 4c 89 44 24 18 48 89 54 24 10 55", "colony income breakdown"),
        Point::keep(VASSAL_TIP, "48 89 5c 24 20 4c 89 44 24 18 48 89 54 24 10 55", "vassal income breakdown"),
        Point::keep(FOCUS_TIP, "48 8b c4 48 89 58 18 48 89 70 20 48 89 50 10 57", "current military focus"),
        Point::keep(TRIBUTE_TIP, "48 89 5c 24 10 48 89 7c 24 18 48 89 4c 24 08 55", "current tribute"),
        Point::keep(TREASURE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "treasure fleet threshold applies"),
        Point::keep(REACHABLE, "48 8b 81 f0 18 00 00 4c 8b 05 3a e1 f5 01 48 c1", "treasure fleet can reach the overlord"),
        Point::keep(TRIBUTE_STATUS, "48 89 5c 24 18 48 89 54 24 10 55 56 57 48 8d ac", "tribute status"),
        BASE_TRIBUTE.point(),
        Point::keep(0xf55afe, "48 8b 81 c0 00 00 00", "colony income viewer").uses(&[VIEWER]),
        Point::keep(0xf5605e, "48 8b 81 c0 00 00 00", "vassal income viewer").uses(&[VIEWER]),
        Point::keep(0xf5d94d, "48 8d 05 9c 5f de 00", "subject entry class").uses(&[ENTRY]),
        Point::keep(0xf603a5, "48 8d 41 68", "subject entry tag").uses(&[ENTRY_TAG]),
        Point::keep(0xf6040a, "48 8b 89 98 00 00 00", "subject entry type").uses(&[ENTRY_KIND]),
        Point::keep(0xf5df3a, "e8 81 53 b9 ff", "format subject liberty desire"),
        Point::keep(0xf5d306, "e8 d5 14 56 00", "format subject opinion"),
        Point::keep(0xf5d3e6, "e8 75 64 42 ff", "subject opinion breakdown"),
        Point::keep(0xf5dd1e, "41 80 be 5a 01 00 00 00", "subject military focus icon").uses(&[SubjectType::MILITARY_FOCUS]),
        Point::keep(0xf5e5ca, "80 b8 55 01 00 00 00", "isolationism icon").uses(&[SubjectType::ISOLATIONISM]),
        Point::keep(0xf5e5fd, "41 8b 96 d4 0f 00 00", "isolationism frame").uses(&[Country::ISOLATIONISM]),
        Point::keep(0xf5e181, "48 8b 82 48 04 00 00 48 3b 82 40 04 00 00", "subject penalties").uses(&[SubjectType::END_PENALTY, SubjectType::FIRST_PENALTY]),
        Point::keep(0xf5e191, "48 8b 82 30 04 00 00 48 3b 82 28 04 00 00", "subject benefits").uses(&[SubjectType::END_BENEFIT, SubjectType::FIRST_BENEFIT]),
        Point::keep(0xf5e7d6, "8b 90 68 01 00 00", "subject benefit threshold").uses(&[SubjectType::BENEFIT_THRESHOLD]),
        Point::keep(0xf5e7dc, "41 39 96 c8 1f 00 00", "subject city count").uses(&[Country::CITIES]),
        Point::keep(0xf5e411, "41 69 86 80 19 00 00 e8 03 00 00", "treasure fleet size").uses(&[Country::GOLD_PROVINCES]),
        Point::keep(0xf5e41f, "48 63 05 ee f8 3d 01", "treasure fleet threshold").uses(&[FLEET_SCALE]),
        Point::keep(0xf5e452, "41 83 be 1c 21 00 00 00", "colonial gold").uses(&[Country::GOLD_INCOME]),
        Point::keep(0xf5e504, "6b 80 18 21 00 00 55", "treasure fleet progress").uses(&[Country::TREASURE]),
        Point::keep(0xf5e393, "80 3d ca 1b 3e 01 00", "treasure fleets from El Dorado").uses(&[EL_DORADO]),
        Point::method(ENTRY, 0x90, ENTRY_EFFICIENCY.rva(), "subject efficiency"),
        Point::method(ENTRY, 0x98, ENTRY_INCOME.rva(), "subject income"),
    ]
}

pub(super) fn aggregate(m: &Memory, f: impl FnOnce(usize) -> eu4_harmony_core_base::Result<usize>) -> GResult<Tip> {
    let (main, delayed) = with_tooltip_aggregate(m, |out| {
        EMPTY_TOOLTIP.call(m, [out])?;
        f(out).map(|_| ())
    })?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

// The native decimal buffer writes the absolute remainder plus 1000,
// replaces its leading digit with a period and cuts off the third digit.
pub(super) fn decimal(raw: i32, integer: bool, currency: bool) -> GResult<GameText> {
    let magnitude = raw.unsigned_abs();
    let mut label = if raw < 0 { vec![b'-'] } else { Vec::new() };
    label.extend((magnitude / 1000).to_string().bytes());
    if !integer {
        label.extend(format!(".{:02}", magnitude % 1000 / 10).bytes())
    }
    if currency {
        label.push(0xa4)
    }
    text(label)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub colony_income_raw: i32,
    pub vassal_income_raw: i32,
    pub colony: Metric,
    pub vassal: Metric,
    pub total: Metric,
    pub colony_efficiency_raw: i32,
    pub vassal_efficiency_raw: i32,
    pub colony_efficiency: Metric,
    pub vassal_efficiency: Metric,
    pub release: Tip,
    pub focus: GameText,
    pub show_overlord: GameText,
    pub show_subjects: GameText,
}
impl Info {
    pub(super) fn bytes(&self) -> usize {
        self.colony.bytes()
            + self.vassal.bytes()
            + self.total.bytes()
            + self.colony_efficiency.bytes()
            + self.vassal_efficiency.bytes()
            + self.release.bytes()
            + len(&self.focus)
            + len(&self.show_overlord)
            + len(&self.show_subjects)
    }
}
#[derive(Default)]
pub(super) struct Totals {
    colonies: i32,
    vassals: i32,
}

fn efficiency(m: &Memory, values: usize, index: usize, key: &CStr) -> GResult<(i32, Metric)> {
    let mut raw = 0i32;
    modifiers::VALUE.call(m, [values, &raw mut raw as usize, index])?;
    let scaled = raw.wrapping_mul(100);
    let mut buffer = [0u8; 64];
    FORMAT_FIXED.call(m, [buffer.as_mut_ptr() as usize, &raw const scaled as usize, 1, 0])?;
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    let mut label = Vec::with_capacity(end + 1);
    label.extend_from_slice(&buffer[..end]);
    label.push(b'%');
    let mut tip = game_string::localized(m, key.as_ptr() as usize)?;
    tip.extend_from_slice(scaled_sources(m, values, index, false)?.as_bytes());
    if tip.last() == Some(&b'\n') {
        tip.pop();
    }
    Ok((raw, Metric { label: text(label)?, tip: text(tip)?.into() }))
}
impl Totals {
    pub(super) fn add(&mut self, m: &Memory, c: Country, kind: SubjectType) -> GResult<()> {
        if kind.tax(m)? > 0 {
            let mut tax = 0i32;
            INCOME.target().call(m, [c.addr(), &raw mut tax as usize])?;
            if m.u8(c.addr() + SPECIAL)? != 0 && m.u8(c.addr() + FLAGS)? & 0x10 != 0 {
                tax = (i64::from(tax) * (1000 + i64::from(m.i32(m.at(BONUS))?)) / 1000) as i32;
            }
            self.vassals = self.vassals.wrapping_add(tax);
        }
        if kind.tariffs(m)? {
            let rate = c.tariff_rate(m)?;
            let mut amount = 0i32;
            TARIFF_INCOME.target().call(m, [c.addr(), &raw mut amount as usize, 1, &raw const rate as usize])?;
            self.colonies = self.colonies.wrapping_add(amount);
        }
        Ok(())
    }
    pub(super) fn info(self, m: &Memory, ctx: &Ctx, may: bool, why: &[u8]) -> GResult<Info> {
        let values = modifiers::values(m, ctx.country.addr())?;
        // Both income helpers take only the viewer tag from the page.
        let mut scope = [0u64; 0x100 / 8];
        scope[VIEWER / 8] = ctx.player.0;
        let breakdown = |function: GameFunction<2>| game_string::written(m, |out| function.call(m, [scope.as_ptr() as usize, out]));
        let (colony, colonies) = breakdown(COLONY_TIP)?;
        let (vassal, vassals) = breakdown(VASSAL_TIP)?;
        let colony = colony as u8 != 0;
        let vassal = vassal as u8 != 0;
        let total = match (colony, vassal) {
            (false, false) => local(m, c"SUBJECT_NO_COLONIES_OR_VASSALS")?,
            (true, true) => text([colonies.as_slice(), b"\n", &vassals].concat())?,
            (true, false) => text(&colonies)?,
            (false, true) => text(&vassals)?,
        };
        let (colony_efficiency_raw, colony_efficiency) = efficiency(m, values, 0x84, c"COLON_EFF_EXPL")?;
        let (vassal_efficiency_raw, vassal_efficiency) = efficiency(m, values, 0xa7, c"VASSAL_EFF_EXPL")?;
        let why = why.strip_suffix(b"\n").unwrap_or(why);
        Ok(Info {
            colony_income_raw: self.colonies,
            vassal_income_raw: self.vassals,
            colony: Metric {
                label: decimal(self.colonies, false, true)?,
                tip: if colony { text(colonies)? } else { local(m, c"SUBJECT_NO_COLONIES")? }.into(),
            },
            vassal: Metric { label: decimal(self.vassals, false, true)?, tip: if vassal { text(vassals)? } else { local(m, c"SUBJECT_NO_VASSALS")? }.into() },
            total: Metric { label: decimal(self.colonies.wrapping_add(self.vassals), false, true)?, tip: total.into() },
            colony_efficiency_raw,
            vassal_efficiency_raw,
            colony_efficiency,
            vassal_efficiency,
            release: Tip::new(local(m, c"SUBJECT_SHOW_RELEASE_COLONY")?, if may { local(m, c"SUBJECT_SHOW_RELEASE_COLONY_DESC")? } else { text(why)? }),
            focus: local(m, c"SUBJECT_MILITARY_FOCUS")?,
            show_overlord: local(m, c"SHOW_OVERLORD")?,
            show_subjects: local(m, c"SHOW_SUBJECTS")?,
        })
    }
}

struct Liberty {
    value: i32,
    breakdown: GameText,
}
fn liberty_for(m: &Memory, c: Country, indent: usize, invert_colors: usize) -> GResult<Liberty> {
    let mut raw = 0i32;
    let values = modifiers::values(m, c.addr())?;
    let breakdown = written(m, |out| LIBERTY_DESIRE.call(m, [c.addr(), &raw mut raw as usize, values, out, indent, invert_colors]))?;
    Ok(Liberty { value: clamp_i32(raw, MIN_LIBERTY_DESIRE.read(m)?, MAX_LIBERTY_DESIRE.read(m)?), breakdown })
}
fn liberty(m: &Memory, c: Country) -> GResult<Liberty> {
    liberty_for(m, c, 0, 0)
}
pub(super) fn overlord(m: &Memory, ctx: &Ctx, lord: Tag) -> GResult<OverlordInfo> {
    let lord_name = name(m, country(m, ctx, lord)?)?;
    let ongoing = active(m, lord, ctx.player, ctx.country)?;
    let key = if ongoing.is_empty() { c"NO_INTERACTIONS" } else { c"ONGOING_INTERACTIONS" };
    let interactions = localized(m, key, &[(c"COUNTRY", lord_name.as_bytes())])?;
    let tribute = if can_send_tribute(m, ctx.player, ctx.country)? {
        let code = ctx.country.tribute_type(m)?;
        let mut tribute = SubjectTribute::new(m, ctx.player, tribute_from_code(code).unwrap_or(eu4_harmony_remote::subjects::TributeType::None));
        tribute.tribute_type = code;
        BASE_TRIBUTE.target().call(m, [&raw mut tribute.base as usize, ctx.country.addr(), code as usize])?;
        let ptr = &raw mut tribute as usize;
        let status = written(m, |out| TRIBUTE_STATUS.call(m, [ptr, out]))?;
        let main = localized(m, c"TRIBUTE_INTERACTION", &[(c"OVERLORD", lord_name.as_bytes())])?;
        Some(text([main.as_bytes(), b"\n", status.as_bytes()].concat())?)
    } else {
        None
    };
    let Liberty { value, breakdown } = liberty_for(m, ctx.country, 2, 1)?;
    let tenths = (value.unsigned_abs() % 1000) / 100;
    let whole = value / 1000;
    let label = if value < 100_000 { format!("{}{}.{tenths}%", if value < 0 && whole == 0 { "-" } else { "" }, whole) } else { format!("{whole}%") };
    let label = yellow(&text(label)?, b"")?;
    let adj = game_string::read(m, crate::domain::mechanics::POSSESSIVE.call(m, [ctx.country.addr() + Country::TAG])?)?;
    let header = localized(m, c"LIBERTY_DESIRE", &[(c"COUNTRY", &adj), (c"VAL", label.as_bytes())])?;
    let mut delayed = header.as_bytes().to_vec();
    let trimmed = breakdown.as_bytes().strip_suffix(b"\n").unwrap_or_else(|| breakdown.as_bytes());
    if !trimmed.is_empty() {
        delayed.push(b'\n');
        delayed.extend_from_slice(trimmed);
    }
    Ok(OverlordInfo {
        title: local(m, c"HEADER_OVERLORD")?,
        liberty: Metric { label, tip: Tip::new(yellow(&local(m, c"LIBERTY_DESIRE_PLAIN")?, b"")?, text(delayed)?) },
        tribute,
        interactions,
        ongoing,
    })
}

pub(super) struct Army {
    count: i32,
    label: GameText,
}
pub(super) fn army(m: &Memory, c: Country) -> GResult<Army> {
    let count = ARMY_STRENGTH.call(m, [c.addr() + Country::UNITS, Tag::NONE.0 as usize])? as i32;
    Ok(Army { count, label: number(m, count.wrapping_mul(1000))? })
}

fn fleet(m: &Memory, c: Country) -> GResult<Option<i32>> {
    if (!dlc(m, EL_DORADO)? && !dlc(m, crate::domain::provinces::GOLDEN)?)
        || (c.gold_income(m)? <= 0 && c.gold_provinces(m)? <= 0)
        || TREASURE.call(m, [c.addr()])? as u8 == 0
    {
        return Ok(None);
    }
    let threshold = (i64::from(c.gold_provinces(m)?) * i64::from(m.i32(m.at(FLEET_SCALE))?)).max(100_000);
    Ok(Some(if REACHABLE.call(m, [c.addr()])? as u8 != 0 { (i64::from(c.treasure(m)?) * 85 / threshold) as i32 } else { 0 }))
}
fn tariffs(m: &Memory, ctx: &Ctx, tag: Tag) -> GResult<Metric> {
    let mut raw = 0i32;
    let delayed = written(m, |out| EFFICIENCY.target().call(m, [ctx.country.addr(), &raw mut raw as usize, tag.0 as usize, out]))?;
    let value = number(m, raw.wrapping_mul(100))?;
    let main = localized(m, c"SUBJECT_COLONY_TARIFF_EFFICIENCY", &[(c"VAL", value.as_bytes())])?;
    Ok(Metric { label: text(format!("{}%", raw.clamp(0, 1000) / 10))?, tip: Tip::new(main, delayed) })
}
pub(super) fn entry(m: &Memory, ctx: &Ctx, c: Country, tag: Tag, kind: SubjectType, can_focus: bool, lord: &Army) -> GResult<Subject> {
    let name = name(m, c)?;
    let key = kind.key().read(m)?;
    let kind_text = |suffix: &[u8], args: &[(&CStr, &[u8])]| {
        let key = CString::new([key.as_slice(), suffix].concat()).map_err(|e| e.to_string())?;
        localized(m, &key, args)
    };
    let tip = Tip::new(kind_text(b"_is_our", &[(c"NAME", name.as_bytes())])?, kind_text(b"_long_desc", &[])?);
    let relation = crate::domain::opinion(m, c, ctx.player)?;
    let opinion = Metric {
        label: written(m, |out| FORMAT_OPINION.call(m, [out, relation as i32 as usize, 1]))?,
        tip: written(m, |out| OPINION_LINES.target().call(m, [c.addr(), ctx.player.0 as usize, out, 1]))?.into(),
    };
    let Liberty { value, breakdown } = liberty(m, c)?;
    let label = written(m, |out| FORMAT_LIBERTY.call(m, [out, &raw const value as usize]))?;
    let main = localized(m, c"LIBERTY_DESIRE", &[(c"COUNTRY", name.as_bytes()), (c"VAL", &[label.as_bytes(), b"\n"].concat())])?;
    let high = m.i32(m.at(HIGH_LIBERTY_DESIRE))? / 1000;
    let limits = localized(m, c"LIBERTY_DESIRE_CURRENT_LIMITS", &[(c"VAL", high.to_string().as_bytes())])?;
    let desire = Metric { label, tip: Tip::new(main, text([breakdown.as_bytes(), b"\n", limits.as_bytes()].concat())?) };
    let troops = army(m, c)?;
    let army_tip = localized(m, c"SUBJECT_ARMY_SIZE", &[(c"NUM", troops.label.as_bytes()), (c"LORD_NUM", lord.label.as_bytes())])?;

    // These three readers use the entry tag and type. Income also dispatches
    // to the efficiency method. No window or live list entry is involved.
    let mut entry = [0u64; 0xa0 / 8];
    entry[0] = m.at(ENTRY) as u64;
    entry[ENTRY_TAG / 8] = tag.0;
    entry[ENTRY_KIND / 8] = kind.addr() as u64;
    let at = entry.as_ptr() as usize;
    let mut income = 0i32;
    let income_tip = aggregate(m, |out| ENTRY_INCOME.call(m, [at, &raw mut income as usize, out]))?;
    let mut efficiency_sort = 0i32;
    ENTRY_EFFICIENCY.call(m, [at, &raw mut efficiency_sort as usize])?;
    let mut trade_power = 0i32;
    TRADE_POWER.call(m, [at, &raw mut trade_power as usize, 0])?;
    let tribute = can_send_tribute(m, tag, c)?;
    let show_mil_focus = can_focus && kind.military_focus(m)?;
    let focus = c.military_focus(m)?;
    let bonus = if kind.first_benefit(m)? != kind.end_benefit(m)? || kind.first_penalty(m)? != kind.end_penalty(m)? {
        Some(Tip::new(written(m, |out| BENEFITS.call(m, [kind.addr(), out]))?, written(m, |out| BENEFIT_DETAILS.call(m, [kind.addr(), out, tag.0 as usize]))?))
    } else {
        None
    };
    let owned = c.owned_count(m)?;
    let isolationism_frame = match c.state_religion(m)? {
        Some(religion) if kind.isolationism(m)? && ISOLATION.call(m, [religion.addr()])? as u8 != 0 => Some(c.isolationism(m)?),
        _ => None,
    };
    Ok(Subject {
        tag,
        customize: picker::customize(m, kind, ctx.player, tag)?,
        name,
        kind: kind_text(b"_title", &[])?,
        sprite: text(kind.subject_sprite().read(m)?)?,
        provinces: text(owned.to_string())?,
        owned: owned as usize,
        tip,
        relation,
        opinion,
        liberty: value,
        desire,
        troops: troops.count,
        army: Metric { label: troops.label, tip: Tip::new(army_tip, local(m, c"SUBJECT_ARMY_SIZE_DESC")?) },
        income,
        payment: Metric { label: if income < 0 { GameText::empty() } else { decimal(income, tribute, true)? }, tip: income_tip },
        efficiency_sort,
        tariff: kind.tariffs(m)?.then(|| tariffs(m, ctx, tag)).transpose()?,
        focus,
        show_mil_focus,
        accepts_focus: kind.focus_all(m)?,
        focus_tip: if show_mil_focus { aggregate(m, |out| FOCUS_TIP.call(m, [out, tag.0 as usize]))? } else { Tip::default() },
        isolationism_frame,
        tribute_frame: if tribute { Some(i32::from(c.tribute_type(m)?) + 1) } else { None },
        tribute_tip: if tribute { aggregate(m, |out| TRIBUTE_TIP.call(m, [at, out, tag.0 as usize]))? } else { Tip::default() },
        treasure_fleet: if kind.tariffs(m)? { fleet(m, c)? } else { None },
        bonus,
        bonus_active: c.cities(m)? >= kind.benefit_threshold(m)?,
        bonus_sort: if m.u8(kind.addr() + SORT_BY_CITIES)? != 0 { c.cities(m)? } else { 0 },
        trade_power,
        ongoing: active(m, ctx.player, tag, c)?,
        release: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amounts_truncate_only_after_adding_raw_payments() {
        let raw = [925, 533, 544, 474, 625];
        for (value, expected) in raw.into_iter().zip(["0.92", "0.53", "0.54", "0.47", "0.62"]) {
            assert_eq!(decimal(value, false, true).unwrap().as_bytes(), [expected.as_bytes(), b"\xa4"].concat());
        }
        assert_eq!(decimal(raw.into_iter().sum(), false, true).unwrap().as_bytes(), b"3.10\xa4");
        assert_eq!(decimal(0, false, true).unwrap().as_bytes(), b"0.00\xa4");
        assert_eq!(decimal(-1599, false, false).unwrap().as_bytes(), b"-1.59");
        assert_eq!(decimal(12000, true, true).unwrap().as_bytes(), b"12\xa4");
    }
}
