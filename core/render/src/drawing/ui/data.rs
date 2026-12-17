//! Borrow the native indexes for one page refresh. Keep active country
//! order separate from tag lookup. Both may contain the same country at
//! different positions. None of these views belongs in a row or cache.
use super::{Refresh, Tag};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{
        campaign::{functions::COUNTRY_NAME, globals::SPECIAL_COUNTRIES},
        Country, CountryManager, CountryTable, InGameIdler, Province, World,
    },
    points::Point,
};

pub(in crate::drawing) const RELATIONS_DIRTY: usize = 0x2884;
const TAGS: usize = i16::MAX as usize + 1;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xecd789, "4c 8b 35 b8 b4 58 01", "the court's empty advisor").uses(&[NO_ADVISOR]),
        Point::keep(0xecd7eb, "49 8b 8c 01 e0 14 00 00 48 8b 81 a0 02 00 00 44 3b 90 fc 00 00 00", "look up the seated advisor for a kind of power").uses(&[
            SEATS,
            ADVISOR_TYPE,
            POWER,
        ]),
        Point::keep(0x1aa9ef, "48 89 41 10 c6 41 18 00 48 8d 05 f2 7d a9 01 48 89 01", "advisor ID and concrete class").uses(&[ADVISOR_ID, ADVISOR]),
        Point::keep(0x213f7c, "48 8d 05 c5 47 a3 01", "empty advisor class").uses(&[EMPTY_ADVISOR]),
        Point::keep(0xef3f0d, "48 8b 8a 80 23 00 00 48 8b 82 88 23 00 00", "opinion vector bounds").uses(&[Country::OPINION_CACHE, Country::OPINION_CACHE_END]),
    ]
}

pub(super) struct Provinces<'a> {
    refresh: &'a Refresh,
    base: usize,
    len: usize,
}

impl<'a> Provinces<'a> {
    pub(super) fn new(refresh: &'a Refresh, m: &Memory) -> Result<Self> {
        Self::read(refresh, m, refresh.world(m)?)
    }

    fn read(refresh: &'a Refresh, m: &Memory, world: World) -> Result<Self> {
        let base = world.provinces(m)?;
        let end = m.ptr(world.addr() + World::PROVINCES + 8)?;
        let len = containers::span(base, end, Province::SIZE, containers::MOST)?;
        Ok(Self { refresh, base, len })
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn get(&self, id: i32) -> Result<Province> {
        self.refresh.check_read()?;
        province_at(self.base, self.len, id)
    }
}

fn province_at(base: usize, len: usize, id: i32) -> Result<Province> {
    let index = usize::try_from(id).ok().filter(|&i| i < len).ok_or("invalid province ID")?;
    Province::at_index(base, index).ok_or_else(|| "missing province".into())
}

fn country_at(m: &Memory, manager: CountryManager, tag: Tag) -> Result<Country> {
    manager.array().get(m, tag.index() as usize, TAGS)?.ok_or_else(|| "missing country".into())
}

pub(super) struct Countries<'a> {
    world: World,
    manager: CountryManager,
    refresh: &'a Refresh,
    m: &'a Memory,
}

impl<'a> Countries<'a> {
    pub(super) fn new(refresh: &'a Refresh, m: &'a Memory) -> Result<Self> {
        let world = refresh.world(m)?;
        let manager = CountryManager::current(m)?.ok_or("missing country manager")?;
        Ok(Self { world, manager, refresh, m })
    }

    pub(super) fn get(&self, tag: Tag) -> Result<Country> {
        self.refresh.check_read()?;
        country_at(self.m, self.manager, tag)
    }

    pub(super) fn world(&self) -> Result<World> {
        self.refresh.check_read()?;
        Ok(self.world)
    }

    pub(super) fn viewer(&self) -> Result<Tag> {
        let world = self.world()?;
        let player = world.player(self.m)?;
        if player.kind() == World::OBSERVE {
            let viewed = world.in_view(self.m)?;
            if viewed.valid() {
                return Ok(viewed);
            }
        }
        Ok(player)
    }

    pub(super) fn provinces(&self) -> Result<Provinces<'a>> {
        Provinces::read(self.refresh, self.m, self.world()?)
    }

    pub(super) fn active(&self) -> Result<Slots<'a>> {
        let m = self.m;
        let world = self.world()?;
        let table = CountryTable::from_addr(world.countries(m)?).ok_or("missing active countries")?;
        let len = containers::bounded(world.countries_count(m)?, TAGS)?;
        Ok(Slots { refresh: self.refresh, m, table, len })
    }
}

pub(super) struct Slots<'a> {
    refresh: &'a Refresh,
    m: &'a Memory,
    table: CountryTable,
    len: usize,
}

impl Slots<'_> {
    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn get(&self, index: usize) -> Result<Country> {
        self.refresh.check_read()?;
        if index >= self.len {
            return Err("invalid country index".into());
        }
        self.table.get(self.m, index)?.ok_or_else(|| "missing country".into())
    }
}

// Only country tags cross the sampling scope. A closed diplomacy page
// also needs its current idler and a short-lived country identity to
// restore the dirty byte after native callbacks.
fn single_player(m: &Memory, idler: Option<usize>) -> Result<Option<Player>> {
    let refresh = Refresh::scheduled().ok_or("player read outside UI sampling")?;
    let world = refresh.world(m)?;
    if world.clearing(m)? || world.multiplayer(m)? != 0 || (idler.is_some() && world.map_manager(m)?.map(|map| map.addr()) != idler) {
        return Ok(None);
    }
    let tag = world.player(m)?;
    if !tag.normal() {
        return Ok(None);
    }
    let country = Countries::new(&refresh, m)?.get(tag)?;
    Ok((country.tag(m)? == tag).then_some(Player { country, tag }))
}

fn active_player(m: &Memory, idler: usize) -> Result<Option<Player>> {
    let Some(player) = single_player(m, Some(idler))? else { return Ok(None) };
    Ok((player.country.owned_count(m)? > 0).then_some(player))
}

const ADVISOR: usize = 0x1c427f0;
const EMPTY_ADVISOR: usize = 0x1c48748;
const ADVISOR_ID: usize = 0x10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::drawing) enum Seat {
    Empty,
    Occupied(u64),
}

const NO_ADVISOR: usize = 0x2458c48;
const SEATS: usize = Country::ADVISOR_SEATS;
const ADVISOR_TYPE: usize = 0x2a0;
const POWER: usize = 0xfc;

// As in the court refresh at 0xecd760, look up the current occupant
// by power. Never follow a stale person pointer retained by a widget.
pub(in crate::drawing) fn advisor(m: &Memory, power: i32, displayed: usize) -> Result<Option<Seat>> {
    let Some(player) = single_player(m, None)? else { return Ok(None) };
    let empty = m.ptr(m.at(NO_ADVISOR))?;
    for slot in 0..3 {
        let person = m.ptr(player.country.addr() + SEATS + slot * 8)?;
        if person == empty {
            continue;
        }
        if person == 0 || m.ptr(person)? != m.at(ADVISOR) {
            return Ok(None);
        }
        let kind = m.ptr(person + ADVISOR_TYPE)?;
        if kind == 0 {
            return Ok(None);
        }
        if m.i32(kind + POWER)? == power {
            let id = m.u64(person + ADVISOR_ID)?;
            return Ok((person == displayed && id as u32 == 51).then_some(Seat::Occupied(id)));
        }
    }
    Ok((empty != 0 && displayed == empty && m.ptr(empty)? == m.at(EMPTY_ADVISOR)).then_some(Seat::Empty))
}

pub(in crate::drawing) fn displayed_war_taxes(m: &Memory, frame: i32) -> Result<Option<Tag>> {
    let Some(player) = single_player(m, None)? else { return Ok(None) };
    Ok((frame == 1 + i32::from(player.country.war_taxes(m)?)).then_some(player.tag))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Player {
    country: Country,
    tag: Tag,
}

pub(in crate::drawing) fn player(m: &Memory, idler: usize) -> Result<Option<Tag>> {
    Ok(active_player(m, idler)?.map(|player| player.tag))
}

pub(super) fn special_countries(m: &Memory) -> Result<[i32; 3]> {
    let [first, second, third] = SPECIAL_COUNTRIES;
    Ok([m.i32(m.at(first))?, m.i32(m.at(second))?, m.i32(m.at(third))?])
}

// Preserve only the identity and the pre-update value. No caller may
// dereference a borrowed country after a native callback.
pub(in crate::drawing) struct DiplomacyTarget {
    player: Player,
    idler: InGameIdler,
    pub(in crate::drawing) mode: i32,
    dirty: u8,
}

pub(in crate::drawing) fn diplomacy_target(m: &Memory, idler: usize) -> Result<DiplomacyTarget> {
    let player = active_player(m, idler)?.ok_or("missing diplomacy player")?;
    if special_countries(m)?.contains(&i32::from(player.tag.index())) {
        return Err("special diplomacy target".into());
    }
    let idler = InGameIdler::from_addr(idler).ok_or("missing diplomacy map manager")?;
    let dirty = m.u8(player.country.addr() + RELATIONS_DIRTY)?;
    Ok(DiplomacyTarget { player, idler, mode: idler.mode(m)?, dirty })
}

impl DiplomacyTarget {
    pub(in crate::drawing) fn tag(&self) -> Tag {
        self.player.tag
    }

    pub(in crate::drawing) fn same_player(&self, other: &Self) -> bool {
        self.player == other.player && self.idler == other.idler
    }

    pub(in crate::drawing) fn check_restoration(&self, m: &Memory) -> Result<()> {
        super::refresh::restoration(m, self.idler.addr())
    }

    // Restore only on the newly resolved country. Trade can leave a 2
    // for the UI, but a fresh diplomatic mutation writes 1 and must win.
    pub(in crate::drawing) fn restore(&self, m: &Memory) -> Result<()> {
        self.check_restoration(m)?;
        if self.dirty != 0 {
            let manager = CountryManager::current(m)?.ok_or("missing country manager")?;
            let country = country_at(m, manager, self.player.tag)?;
            if country != self.player.country || country.tag(m)? != self.player.tag {
                return Err("diplomacy player retired during refresh".into());
            }
            if m.u8(country.addr() + RELATIONS_DIRTY)? == 0 {
                m.write(country.addr() + RELATIONS_DIRTY, &[self.dirty])?;
            }
        }
        Ok(())
    }
}

// Read a fixed target's vector header once for a whole column. The game
// treats a tag beyond the materialized values as neutral.
pub(super) struct Opinions<'a> {
    refresh: &'a Refresh,
    m: &'a Memory,
    base: usize,
    len: usize,
}

impl<'a> Opinions<'a> {
    pub(super) fn new(refresh: &'a Refresh, m: &'a Memory, country: Country) -> Result<Self> {
        refresh.check_read()?;
        let base = country.opinion_cache(m)?;
        let len = containers::span(base, country.opinion_cache_end(m)?, 2, TAGS)?;
        Ok(Self { refresh, m, base, len })
    }

    pub(super) fn get(&self, other: Tag) -> Result<i16> {
        self.refresh.check_read()?;
        let index = other.index() as usize;
        if index < self.len {
            Ok(self.m.u16(self.base + index * 2)? as i16)
        } else {
            Ok(0)
        }
    }
}

pub(super) fn opinion(refresh: &Refresh, m: &Memory, country: Country, other: Tag) -> Result<i16> {
    Opinions::new(refresh, m, country)?.get(other)
}

pub(super) fn raw_name(refresh: &Refresh, m: &Memory, country: Country) -> Result<Vec<u8>> {
    refresh.check()?;
    let name = COUNTRY_NAME.call(m, [country.addr() + Country::TAG, 0, 0, 0])?;
    refresh.check()?;
    let bytes = game_string::read(m, name)?;
    if bytes.len() > 4096 || bytes.contains(&0) {
        return Err("unsupported country name".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn province_ids_must_be_inside_the_current_world_before_any_virtual_call() {
        let base = 0x1000;
        assert!(province_at(base, 2, -1).is_err());
        assert_eq!(province_at(base, 2, 1).unwrap().addr(), base + Province::SIZE);
        assert!(province_at(base, 2, 2).is_err());
        assert!(province_at(base, 0, 0).is_err());
    }
}
