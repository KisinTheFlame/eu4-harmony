//! The relations list asks for several lists in one call. Read the same
//! membership tests without constructing the native GUI's temporary lists.
use super::{countries::localized, text, GameText};
use crate::{domain::RelationFlags, Country, GResult, Tag};
use eu4_harmony_core_native::{containers, memory::Memory, points::Point};
use std::collections::{hash_map::Entry, HashMap, HashSet};

const OVER_LIMIT: usize = 0x7004;
const FREE_SLOTS: usize = 0x7008;
pub(in crate::domain) const LEAGUE: usize = 0x1948;
const MEMBERS: usize = 0x20;
const MEMBERS_END: usize = 0x28;
const COALITION_TARGET: usize = 0x18f8;
const MARRIAGES: usize = 0x68;
const MARRIAGE_COUNT: usize = 0x74;
const GUARANTEES: usize = 0x1a0;
const GUARANTEE_COUNT: usize = 0x1ac;
const ENTRY_SIZE: usize = 0x10;
const AGREEMENT: usize = 8;
const GUARANTOR: usize = 0x10;
const GUARANTEED: usize = 0x18;
const TRUCE_FLAGS: usize = 0x45;
const THRONE_FLAGS: usize = 0x46;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x93e729, "41 89 96 08 70 00 00", "available diplomatic relations").uses(&[FREE_SLOTS]),
        Point::keep(0x93e73f, "41 89 96 04 70 00 00", "diplomatic relations over the limit").uses(&[OVER_LIMIT]),
        Point::keep(0x36aa2a, "4d 8b a5 48 19 00 00 49 8b 44 24 28 49 2b 44 24 20", "trade league membership range").uses(&[LEAGUE, MEMBERS, MEMBERS_END]),
        Point::keep(0x36aade, "49 8b 9d f8 18 00 00", "coalition target tag").uses(&[COALITION_TARGET]),
        Point::keep(0x36af20, "48 8b 51 68 4c 63 41 74", "royal marriage entries").uses(&[MARRIAGES, MARRIAGE_COUNT]),
        Point::keep(0x36af38, "48 83 c2 10", "diplomatic agreement entry size").uses(&[ENTRY_SIZE]),
        Point::keep(0x36b102, "48 8b 82 a0 01 00 00 4c 63 82 ac 01 00 00", "guarantee entries").uses(&[GUARANTEES, GUARANTEE_COUNT]),
        Point::keep(0x36b12f, "48 8b 40 08 48 85 c0 74 51 48 8b 40 10", "guarantor tag").uses(&[AGREEMENT, GUARANTOR]),
        Point::keep(0x36b1cc, "48 8b 40 18", "guaranteed tag").uses(&[GUARANTEED]),
        Point::keep(0x36b349, "43 0f b6 44 e5 45 24 01", "truce bit").uses(&[TRUCE_FLAGS]),
        Point::keep(0x36baef, "43 0f b6 44 e5 46 24 01", "throne claim bit").uses(&[THRONE_FLAGS]),
    ]
}
#[derive(Default)]
pub(super) struct Links {
    league: HashSet<Tag>,
    marriages: HashSet<i32>,
    guarantees: HashSet<i32>,
    coalition: HashSet<Tag>,
    labels: HashMap<&'static str, GameText>,
}
fn entries(m: &Memory, base: usize, offset: usize, count: usize) -> GResult<impl Iterator<Item = usize>> {
    let first = m.ptr(base + offset)?;
    let n = m.i32(base + count)? as usize;
    if n > 32768 || (n != 0 && first == 0) {
        return Err("invalid diplomatic agreements".to_string().into());
    }
    Ok((0..n).map(move |i| first + i * ENTRY_SIZE))
}
impl Links {
    pub(super) fn read(m: &Memory, c: Country) -> GResult<Self> {
        let mut links = Self::default();
        let league = m.ptr(c.addr() + LEAGUE)?;
        if league != 0 {
            let first = m.ptr(league + MEMBERS)?;
            for i in 0..containers::span(first, m.ptr(league + MEMBERS_END)?, 8, 32768)? {
                links.league.insert(Tag(m.u64(first + 8 * i)?));
            }
        }
        let target = Tag(m.u64(c.addr() + COALITION_TARGET)?);
        if target.valid() {
            links.coalition.insert(target);
        }
        links.coalition.extend(c.coalition().read(m, 32768)?);
        let base = c.diplomacy().addr();
        for e in entries(m, base, MARRIAGES, MARRIAGE_COUNT)? {
            links.marriages.insert(m.i32(e)?);
        }
        for e in entries(m, base, GUARANTEES, GUARANTEE_COUNT)? {
            let agreement = m.ptr(e + AGREEMENT)?;
            if agreement == 0 {
                continue;
            }
            let other = m.i32(e)?;
            let from = Tag(m.u64(agreement + GUARANTOR)?);
            let to = Tag(m.u64(agreement + GUARANTEED)?);
            if i32::from(from.index()) == other || i32::from(to.index()) == other {
                links.guarantees.insert(other);
            }
        }
        Ok(links)
    }
    pub(super) fn summary(&mut self, m: &Memory, c: Country, tag: Tag, flags: RelationFlags) -> GResult<GameText> {
        let index = i32::from(tag.index());
        let mut truce = false;
        let mut throne = false;
        if let Some(record) = c.relations().get(m, index as usize, 32768)? {
            truce = m.u8(record.addr() + TRUCE_FLAGS)? & 1 != 0;
            throne = m.u8(record.addr() + THRONE_FLAGS)? & 1 != 0;
        }
        let mut relationships = Vec::new();
        for (present, key) in [
            (flags.bits() & RelationFlags::AT_WAR != 0, "LEDGER_WAR"),
            (truce, "LEDGER_TRUCE"),
            (flags.bits() & RelationFlags::ALLY != 0, "LEDGER_ALLIES"),
            (self.marriages.contains(&index), "RMTITLE"),
            (self.guarantees.contains(&index), "LEDGER_GUARANTEE"),
            (flags.bits() & RelationFlags::SUBJECT != 0, "HEADER_SUBJECTS"),
            (flags.bits() & RelationFlags::OVERLORD != 0, "DEFAULT_OVERLORD"),
            (flags.bits() & RelationFlags::RIVAL != 0, "RIVALS"),
            (throne, "cb_claim_throne"),
            (self.coalition.contains(&tag), "MAPMODE_COALITION"),
            (self.league.contains(&tag), "in_same_trade_league"),
        ] {
            if !present {
                continue;
            }
            let label = match self.labels.entry(key) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => e.insert(localized(m, key.as_bytes().to_vec())?),
            };
            if !relationships.is_empty() {
                relationships.push(b'\n');
            }
            relationships.extend_from_slice(label.as_bytes());
        }
        text(relationships)
    }
}

// The slot recalculation stores the two halves of the signed balance.
// Reading them avoids evaluating every agreement's tooltip a second time.
pub(super) fn slots(m: &Memory, c: Country, limit: i32) -> GResult<GameText> {
    let cache = c.modifiers().addr();
    let used = i64::from(limit) + i64::from(m.i32(cache + OVER_LIMIT)?) - i64::from(m.i32(cache + FREE_SLOTS)?);
    text(format!("{used}/{limit}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    #[test]
    fn slot_balance_covers_available_and_excess_relations() {
        let image = Image::new();
        for (over, free, expected) in [(0, 2, "2/4"), (0, 0, "4/4"), (3, 0, "7/4")] {
            let c = Object::new(Country::MODIFIERS + FREE_SLOTS + 4).i32(Country::MODIFIERS + FREE_SLOTS, free).i32(Country::MODIFIERS + OVER_LIMIT, over);
            assert_eq!(slots(image.memory(), Country::from_addr(c.at()).unwrap(), 4).unwrap().as_bytes(), expected.as_bytes());
        }
    }
    #[test]
    fn agreements_match_a_party_and_keep_independent_memberships() {
        let image = Image::new();
        let a = Tag(0x0100_0001_0041_5246);
        let b = Tag(0x0100_0002_0042_4148);
        let parties = Object::new(0x20).u64(GUARANTOR, a.0).u64(GUARANTEED, b.0);
        let guarantees = Object::new(2 * ENTRY_SIZE).i32(0, 2).points_to(AGREEMENT, parties).i32(ENTRY_SIZE, 3);
        let country = Object::new(LEAGUE + 8)
            .points_to(LEAGUE, Object::new(0x38).vector(MEMBERS, &[a.0, b.0]))
            .points_to(Country::DIPLOMACY + GUARANTEES, guarantees)
            .i32(Country::DIPLOMACY + GUARANTEE_COUNT, 2)
            .points_to(Country::DIPLOMACY + MARRIAGES, Object::new(ENTRY_SIZE).i32(0, 2))
            .i32(Country::DIPLOMACY + MARRIAGE_COUNT, 1);
        let c = Country::from_addr(country.at()).unwrap();
        let links = Links::read(image.memory(), c).unwrap();
        assert_eq!(links.guarantees, HashSet::from([2]));
        assert_eq!(links.marriages, HashSet::from([2]));
        assert!(links.league.contains(&b));
        country.set(Country::DIPLOMACY + MARRIAGE_COUNT, &(-1i32).to_le_bytes());
        assert!(Links::read(image.memory(), c).is_err());
    }
}
