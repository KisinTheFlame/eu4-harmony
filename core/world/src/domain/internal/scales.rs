//! The religion page's gauges. Only the country reads and text belong here.
//! The interface places the marker against the two live icon anchors.
use super::*;
use crate::{
    domain::{
        development::{institutions::scaled_sources, modifier_lines, modifier_name},
        dialogs::hover::topbar::describe,
        CheckedCall,
    },
    economy::{localized as fill, Value::Text},
    modifiers,
};
use eu4_harmony_core_native::{
    containers,
    objects::{
        campaign::functions::{RELIGION_TABLE, STATIC_MODIFIERS},
        Country, CountryModifiers, ModifierSet, Religion as Faith, ReligionDatabase,
    },
};

pub(in crate::domain) const ESTATES: usize = 0x233ff30;
const METROPOLITANS: usize = 0x233ff28;
const CONSECRATION: usize = 0x233da70;
const PIETY_LOW: usize = 0x9d0;
const PIETY_HIGH: usize = 0x9e0;
const AUTHORITY: usize = 0x9c0;
const LOCAL_AUTHORITY: usize = 0x9b0;
const HARMONY_LOW: usize = 0xd50;
const HARMONY_HIGH: usize = 0xd40;
const KARMA_MIDDLE: usize = 0xc50;
const KARMA_HIGH: usize = 0xc70;
const KARMA_LOW: usize = 0xc60;
const UPPER: usize = 0x233dbd4;
const LOWER: usize = 0x233dbd8;
const EXCESS: usize = 0x233db88;
const DEFICIT: usize = 0x233dbd0;
const YEARLY_KARMA: usize = 0x181;
pub(super) const GROUP_NAME: usize = 0x38;
pub(super) const HARMONIZED_MODIFIER: usize = 0x580;
pub(super) const HARMONIZED_GROUP_MODIFIER: usize = 0x70;
static DLC: CheckedCall<1> = CheckedCall::direct(0xff3d20, "e8 4b bf 0d ff", "Religion tooltip DLC switches");
static MONTHLY_PIETY: CheckedCall<3> = CheckedCall::direct(0xff3c31, "e8 ea 11 3f ff", "Monthly piety change");
static POSITIVE: CheckedCall<1> = CheckedCall::direct(0xff3b91, "e8 fa 54 fe ff", "Current legalism effects");
static NEGATIVE: CheckedCall<1> = CheckedCall::direct(0xff3bd7, "e8 d4 54 fe ff", "Current mysticism effects");
static YEARLY_AUTHORITY: CheckedCall<3> = CheckedCall::direct(0xff2d14, "e8 77 c3 41 ff", "Yearly patriarch authority");
static CONSECRATE: CheckedCall<5> = CheckedCall::direct(0xff2c9a, "e8 f1 91 4c 00", "Consecration authority gain");
static HAS_KARMA: CheckedCall<1> = CheckedCall::direct(0xfea7b1, "e8 9a 3e a9 ff", "Faith uses karma");
static KARMA_EFFECTS: CheckedCall<2> = CheckedCall::direct(0xfea8b1, "e8 aa 0b 40 ff", "Karma modifiers");
static MONTHLY_KARMA: CheckedCall<3> = CheckedCall::direct(0xff326a, "e8 a1 82 3f ff", "Monthly karma");
static THRESHOLD: CheckedCall<3> = CheckedCall::direct(0xff34e8, "e8 f3 a2 4c 00", "Karma threshold");
static CURRENT: CheckedCall<1> = CheckedCall::direct(0xff3829, "e8 d2 57 fe ff", "Current karma effects");
static NEGATIVE_KARMA: CheckedCall<1> = CheckedCall::direct(0xff38e6, "e8 55 57 fe ff", "Negative karma effects");
static POSITIVE_KARMA: CheckedCall<1> = CheckedCall::direct(0xff39db, "e8 40 56 fe ff", "Positive karma effects");
static YEARLY_HARMONY: CheckedCall<4> = CheckedCall::direct(0xe3f446, "e8 f5 c8 5a ff", "Yearly harmony");

pub(super) fn points() -> Vec<Point> {
    vec![
        DLC.point(),
        MONTHLY_PIETY.point(),
        POSITIVE.point(),
        NEGATIVE.point(),
        YEARLY_AUTHORITY.point(),
        CONSECRATE.point(),
        HAS_KARMA.point(),
        KARMA_EFFECTS.point(),
        MONTHLY_KARMA.point(),
        THRESHOLD.point(),
        CURRENT.point(),
        NEGATIVE_KARMA.point(),
        POSITIVE_KARMA.point(),
        YEARLY_HARMONY.point(),
        Point::keep(0xfea38a, "80 b9 13 01 00 00 00", "Faith uses patriarch authority").uses(&[Faith::USES_AUTHORITY]),
        Point::keep(0xfea69a, "41 8b 85 9c 0f 00 00", "Current piety").uses(&[Country::PIETY]),
        Point::keep(0xfea7d8, "49 63 85 d0 0f 00 00", "Current karma").uses(&[Country::KARMA]),
        Point::keep(0xe3f836, "49 63 9f 38 10 00 00", "Current harmony").uses(&[Country::HARMONY]),
        Point::keep(0xe3f901, "41 6b 97 58 10 00 00 64", "Progress toward harmonization").uses(&[Country::HARMONIZATION_PROGRESS]),
        Point::keep(0xe3fbaf, "4c 8b bd 68 10 00 00 4c 8b b5 60 10 00 00", "Harmonized faiths").uses(&[Country::HARMONIZED_FAITHS]),
        Point::keep(0xe3fbc7, "48 8b 85 80 10 00 00 48 2b 85 78 10 00 00", "Harmonized groups").uses(&[Country::HARMONIZED_GROUPS]),
        Point::keep(0xe3fc84, "48 8b 40 10", "Religion groups").uses(&[ReligionDatabase::GROUPS]),
        Point::keep(0xe3ebd4, "49 83 c1 38", "Religion group display name").uses(&[GROUP_NAME]),
        Point::keep(0xe3d547, "48 8b 88 80 05 00 00", "Harmonized religion modifier").uses(&[HARMONIZED_MODIFIER]),
        Point::keep(0xe3d963, "48 8b 48 70", "Harmonized religion group modifier").uses(&[HARMONIZED_GROUP_MODIFIER]),
        Point::keep(0xe3f9bc, "49 8b 00 48 8b 10", "First religion represents a foreign group"),
        Point::keep(0xe3f67a, "48 8d 88 c8 23 00 00", "Current harmony effects").uses(&[CountryModifiers::HARMONY_EFFECT]),
        Point::keep(0xff3d19, "48 8d 0d 10 c2 34 01", "Estate piety description").uses(&[ESTATES]),
        Point::keep(0xff2c5d, "48 8d 0d c4 d2 34 01", "Consecration description").uses(&[METROPOLITANS]),
        Point::keep(0xff2c71, "48 8d 15 f8 ad 34 01", "Authority from consecration").uses(&[CONSECRATION]),
        Point::keep(0xfefc16, "48 8d 88 d0 09 00 00", "Low piety").uses(&[PIETY_LOW]),
        Point::keep(0xfefd8e, "48 8d 88 e0 09 00 00", "High piety").uses(&[PIETY_HIGH]),
        Point::keep(0xff2bcf, "48 8d 88 c0 09 00 00", "Authority effects").uses(&[AUTHORITY]),
        Point::keep(0xff2e98, "48 8d 88 b0 09 00 00", "Provincial authority effects").uses(&[LOCAL_AUTHORITY]),
        Point::keep(0xff331a, "41 b8 81 01 00 00", "Yearly karma modifier").uses(&[YEARLY_KARMA]),
        Point::keep(0xff3479, "48 8d 88 50 0c 00 00", "Balanced karma").uses(&[KARMA_MIDDLE]),
        Point::keep(0xff35d3, "48 8d 88 70 0c 00 00", "Excess karma").uses(&[KARMA_HIGH]),
        Point::keep(0xff36fd, "48 8d 88 60 0c 00 00", "Insufficient karma").uses(&[KARMA_LOW]),
        Point::keep(0xff34cd, "48 8d 15 00 a7 34 01", "Upper balanced limit").uses(&[UPPER]),
        Point::keep(0xff34f0, "48 8d 15 e1 a6 34 01", "Lower balanced limit").uses(&[LOWER]),
        Point::keep(0xff3634, "48 8d 15 4d a5 34 01", "Excess karma threshold").uses(&[EXCESS]),
        Point::keep(0xff375e, "48 8d 15 6b a4 34 01", "Low karma threshold").uses(&[DEFICIT]),
        Point::keep(0xe3ecf6, "48 8b 98 50 0d 00 00", "Low harmony").uses(&[HARMONY_LOW]),
        Point::keep(0xe3ee9a, "48 8b 98 40 0d 00 00", "High harmony").uses(&[HARMONY_HIGH]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Piety,
    Authority,
    Karma,
    Harmony,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Harmonization {
    pub yearly: GameText,
    pub frame: i32,
    pub progress: i32,
    pub rows: Box<[Entry]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gauge {
    pub kind: Kind,
    pub position: i32,
    pub value: GameText,
    pub low: Tip,
    pub high: Tip,
    pub current: Tip,
    pub effects: GameText,
    pub harmony: Harmonization,
}
impl Gauge {
    fn new(kind: Kind, position: i32, value: GameText, current: Tip) -> Self {
        Self { kind, position, value, current, low: Tip::default(), high: Tip::default(), effects: GameText::empty(), harmony: Default::default() }
    }
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.value.byte_len()
            + self.low.bytes()
            + self.high.bytes()
            + self.current.bytes()
            + self.effects.byte_len()
            + self.harmony.yearly.byte_len()
            + entries(&self.harmony.rows)
    }
}

fn endpoint(m: &Memory, set: usize, description: &GameText) -> GResult<Tip> {
    let mut main = faith_stats::heading(modifier_name(m, set)?.as_bytes());
    main.extend(modifier_lines(m, set, false)?.into_bytes());
    Ok(Tip::new(text(main)?, description.clone()))
}

fn piety(m: &Memory, c: Country, db: usize) -> GResult<Gauge> {
    let value = c.piety(m)?;
    let mut description = localized(m, "PIETY_DESCRIPTION")?.into_bytes();
    if DLC.target().call(m, [m.at(ESTATES)])? as u8 != 0 {
        description.push(b' ');
        description.extend(localized(m, "PIETY_DESCRIPTION_ESTATES")?.into_bytes());
    }
    let description = text(description)?;
    let mut main = faith_stats::heading(localized(m, "CURRENT_PIETY")?.as_bytes());
    let effect = if value > 0 { &POSITIVE } else { &NEGATIVE };
    main.extend(modifier_lines(m, effect.target().call(m, [c.addr()])?, false)?.into_bytes());
    let mut delta = 0i32;
    let (_, lines) = game_string::written(m, |out| MONTHLY_PIETY.target().call(m, [c.addr(), &raw mut delta as usize, out]))?;
    if !lines.is_empty() {
        let change = forces::stats::decimal(m, delta.wrapping_mul(100), 2)?;
        main.push(b'\n');
        main.extend(fill(m, c"AND_MONTHLY_THE_FOLLOWING", [(c"DESC", Text(&lines)), (c"VAL", Text(&change))])?.into_bytes());
    }
    let mut gauge = Gauge::new(Kind::Piety, (value + 1000) / 2, whole(value * 100)?, Tip::new(text(main)?, description.clone()));
    gauge.low = endpoint(m, m.ptr(db + PIETY_LOW)?, &description)?;
    gauge.high = endpoint(m, m.ptr(db + PIETY_HIGH)?, &description)?;
    Ok(gauge)
}

fn authority(m: &Memory, c: Country, db: usize) -> GResult<Gauge> {
    let value = c.patriarch_authority(m)?;
    let global = m.ptr(db + AUTHORITY)?;
    let local = m.ptr(db + LOCAL_AUTHORITY)?;
    let mut main = faith_stats::heading(modifier_name(m, global)?.as_bytes());
    let mut delayed = localized(m, "PATRIARCH_DESCRIPTION")?.into_bytes();
    if DLC.target().call(m, [m.at(METROPOLITANS)])? as u8 != 0 {
        let gain = game_string::written(m, |out| CONSECRATE.target().call(m, [out, m.at(CONSECRATION), 2, 1, 1]))?.1;
        delayed.push(b'\n');
        delayed.extend(fill(m, c"CONSECRATE_FOR_PA", [(c"VAL", Text(&gain))])?.into_bytes());
    }
    let mut delta = 0i32;
    let (_, lines) = game_string::written(m, |out| YEARLY_AUTHORITY.target().call(m, [c.addr(), &raw mut delta as usize, out]))?;
    if delta != 0 {
        delayed.extend(b"\n\n");
        delayed.extend(localized(m, "YEARLY_PATRIARCH_AUTHORITY")?.into_bytes());
        delayed.push(b'\n');
        delayed.extend(lines);
    }
    let low = localized(m, "NO_PATRIARCH_AUTHORITY")?;
    if value > 0 {
        main.extend(faith_stats::scaled(m, global, value, None)?);
        main.push(b'\n');
        main.extend(localized(m, "PATRIARCH_AUTHORITY_IN_PROVINCES")?.into_bytes());
        main.push(b'\n');
        main.extend(faith_stats::scaled(m, local, value, None)?);
    } else {
        main.extend(low.as_bytes());
    }
    let mut high = localized(m, "FULL_PATRIARCH_AUTHORITY")?.into_bytes();
    high.push(b'\n');
    let effects = modifier_lines(m, global, false)?;
    if !effects.is_empty() {
        high.extend(effects.into_bytes());
        high.push(b'\n');
    }
    high.extend(modifier_lines(m, local, false)?.into_bytes());
    let mut label = forces::stats::decimal(m, value * 100, 0)?;
    label.push(b'%');
    let mut gauge = Gauge::new(Kind::Authority, value, text(label)?, Tip::new(text(main)?, text(delayed)?));
    gauge.low = low.into();
    gauge.high = text(high)?.into();
    Ok(gauge)
}

// The gauge prints the sign before discarding the fractional part.
fn whole(milli: i32) -> GResult<GameText> {
    number(format!("{}{}", if milli < 0 { "-" } else { "" }, milli.unsigned_abs() / 1000))
}

fn karma(m: &Memory, c: Country, db: usize) -> GResult<Gauge> {
    let mut main = localized(m, "KARMA_DESC")?.into_bytes();
    main.push(b'\n');
    let mut monthly = 0i32;
    let (_, lines) = game_string::written(m, |out| MONTHLY_KARMA.target().call(m, [c.addr(), &raw mut monthly as usize, out]))?;
    let values = modifiers::values(m, c.addr())?;
    let yearly = modifiers::value(m, values, YEARLY_KARMA as i32)?;
    let sources = if yearly != 0 { scaled_sources(m, values, YEARLY_KARMA, false)? } else { GameText::empty() };
    for (key, delta, reasons) in [(c"AND_MONTHLY_THE_FOLLOWING", monthly, lines.as_slice()), (c"AND_YEARLY_THE_FOLLOWING", yearly, sources.as_bytes())] {
        if !reasons.is_empty() {
            main.push(b'\n');
            let value = balance(m, delta, 2)?;
            main.extend(fill(m, key, [(c"DESC", Text(reasons)), (c"VAL", Text(value.as_bytes()))])?.into_bytes());
        }
    }
    let mut delayed = localized(m, "KARMA_DESC2")?.into_bytes();
    delayed.push(b'\n');
    let threshold = |at| game_string::written(m, |out| THRESHOLD.target().call(m, [out, m.at(at), 0])).map(|(_, s)| s);
    for (offset, title) in [
        (KARMA_MIDDLE, fill(m, c"KARMA_JUST_RIGHT_DESC", [(c"LOW", Text(&threshold(LOWER)?)), (c"HIGH", Text(&threshold(UPPER)?))])?),
        (KARMA_HIGH, fill(m, c"KARMA_TOO_HIGH_DESC", [(c"HIGH", Text(&threshold(EXCESS)?))])?),
        (KARMA_LOW, fill(m, c"KARMA_TOO_LOW_DESC", [(c"LOW", Text(&threshold(DEFICIT)?))])?),
    ] {
        let set = m.ptr(db + offset)?;
        let lines = game_string::written(m, |out| faith_stats::DESCRIBE.target().call(m, [set, out, 0, 2, 0, faith_stats::NO_COUNTRY.0 as usize, 0]))?.1;
        if !lines.is_empty() {
            delayed.push(b'\n');
            delayed.extend(title.into_bytes());
            delayed.extend(b":\n");
            delayed.extend(lines);
        }
    }
    for (source, key) in [(&CURRENT, "KARMA_EFFECT"), (&NEGATIVE_KARMA, "NEGATIVE_KARMA_EFFECT"), (&POSITIVE_KARMA, "POSITIVE_KARMA_EFFECT")] {
        let lines = modifier_lines(m, source.target().call(m, [c.addr()])?, false)?;
        if !lines.is_empty() {
            delayed.extend(localized(m, key)?.into_bytes());
            delayed.push(b'\n');
            delayed.extend(lines.into_bytes());
        }
    }
    let value = c.karma(m)? / 100;
    trim_trailing_newlines(&mut main);
    let mut gauge = Gauge::new(Kind::Karma, (value + 1000) / 2, whole(value * 100)?, Tip::new(text(main)?, text(delayed)?));
    gauge.low = gauge.current.clone();
    gauge.high = gauge.current.clone();
    let mut storage = [0u64; (ModifierSet::NAME + game_string::OBJECT) / 8];
    let set = storage.as_mut_ptr() as usize;
    faith_stats::NEW_SET.target().call(m, [set])?;
    let result = (|| -> GResult<GameText> {
        KARMA_EFFECTS.target().call(m, [c.addr(), set])?;
        modifier_lines(m, set, false)
    })();
    faith_stats::DESTROY.target().call(m, [set])?;
    gauge.effects = result?;
    if gauge.effects.is_empty() {
        gauge.effects = localized(m, "NO_EFFECTS")?;
    }
    Ok(gauge)
}

pub(super) fn first_faith(m: &Memory, group: usize) -> GResult<Faith> {
    let first = m.ptr(group)?;
    Faith::from_addr(m.ptr(first)?).ok_or_else(|| "empty harmonized religion group".to_owned().into())
}

fn harmonized(m: &Memory, c: Country) -> GResult<Box<[Entry]>> {
    let db = RELIGION_TABLE.call(m, [])?;
    let mut rows = Vec::new();
    for (is_group, offset, ids) in [
        (false, ReligionDatabase::ALL, c.harmonized_faiths().read(m, containers::MOST)?),
        (true, ReligionDatabase::GROUPS, c.harmonized_groups().read(m, containers::MOST)?),
    ] {
        let table = containers::pointers(m, db + offset, containers::MOST)?;
        for index in ids {
            let at = *table.get(index as usize).ok_or_else(|| "invalid harmonized faith".to_owned())?;
            let (faith, name, key, modifier) = if is_group {
                (first_faith(m, at)?, game_string::read(m, at + GROUP_NAME)?, c"HARMONIZED_RELIGION_GROUP_DESC", m.ptr(at + HARMONIZED_GROUP_MODIFIER)?)
            } else {
                let faith = Faith::from_addr(at).ok_or_else(|| "missing harmonized faith".to_owned())?;
                (faith, faith.name().read(m)?, c"HARMONIZED_RELIGION_DESC", m.ptr(at + HARMONIZED_MODIFIER)?)
            };
            let title = fill(m, key, [(c"NAME", Text(&name))])?;
            let detail = if modifier == 0 { GameText::empty() } else { text(describe(m, modifier, faith_stats::NO_COUNTRY)?)? };
            rows.push(Entry {
                id: (u64::from(is_group) << 32) | index as u64,
                frame: faith.icon(m)?,
                choice: Choice { title, detail, command: None },
                values: Box::default(),
            });
        }
    }
    Ok(rows.into())
}

fn harmony(m: &Memory, c: Country, db: usize, faith: Faith) -> GResult<Gauge> {
    let value = c.harmony(m)?;
    let mut delta = 0i32;
    let (_, lines) = game_string::written(m, |out| YEARLY_HARMONY.target().call(m, [c.addr(), &raw mut delta as usize, out, 2]))?;
    let yearly = balance(m, delta, 2)?;
    let label = forces::stats::decimal(m, value, 2)?;
    let mut main = fill(m, c"CURRENT_HARMONY_VAL", [(c"VAL", Text(&label)), (c"CHANGE", Text(yearly.as_bytes()))])?.into_bytes();
    main.extend(lines);
    let mut delayed = modifier_lines(m, modifiers::of_country(m, c.addr())? + CountryModifiers::HARMONY_EFFECT, false)?.into_bytes();
    let description = localized(m, "HARMONY_DESCRIPTION")?;
    delayed.extend(b"\n\n");
    delayed.extend(description.as_bytes());
    let mut gauge = Gauge::new(Kind::Harmony, value / 100, whole(value)?, Tip::new(text(main)?, text(delayed)?));
    gauge.low = endpoint(m, m.ptr(db + HARMONY_LOW)?, &description)?;
    gauge.high = endpoint(m, m.ptr(db + HARMONY_HIGH)?, &description)?;
    let target = denominations::harmonizing(m, c)?.unwrap_or(faith);
    let icon = if target.group(m)? == faith.group(m)? { target } else { first_faith(m, target.group(m)?)? };
    gauge.harmony = Harmonization { yearly, frame: icon.icon(m)?, progress: c.harmonization_progress(m)? / 10, rows: harmonized(m, c)? };
    Ok(gauge)
}

pub(super) fn capture(m: &Memory, c: Country, faith: Faith) -> GResult<Option<Box<Gauge>>> {
    let db = STATIC_MODIFIERS.call(m, [])?;
    let gauge = if faith.uses_authority(m)? {
        authority(m, c, db)?
    } else if piety::uses_piety(m, c)? {
        piety(m, c, db)?
    } else if HAS_KARMA.target().call(m, [faith.addr()])? as u8 != 0 {
        karma(m, c, db)?
    } else if denominations::HAS_HARMONY.call(m, [faith.addr()])? as u8 != 0 {
        harmony(m, c, db, faith)?
    } else {
        return Ok(None);
    };
    Ok(Some(Box::new(gauge)))
}

fn trim_trailing_newlines(bytes: &mut Vec<u8>) {
    while bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn gauge_captions_keep_the_sign_when_truncating() {
        for (value, caption) in [(-23_999, "-23"), (-999, "-0"), (0, "0"), (23_999, "23")] {
            assert_eq!(super::whole(value).unwrap().as_bytes(), caption.as_bytes());
        }
    }

    #[test]
    fn karma_main_tooltip_strips_trailing_newlines_only() {
        let mut text = b"Karma increases from:\n- \xa7YHonoring alliances\xa7!\n".to_vec();
        super::trim_trailing_newlines(&mut text);
        assert_eq!(text, b"Karma increases from:\n- \xa7YHonoring alliances\xa7!");
    }
}
