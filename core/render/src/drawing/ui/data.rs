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
        Country, CountryManager, CountryTable, Province, World,
    },
    points::Point,
};

const TAGS: usize = i16::MAX as usize + 1;

pub(super) fn points() -> Vec<Point> {
    vec![Point::keep(0xef3f0d, "48 8b 8a 80 23 00 00 48 8b 82 88 23 00 00", "opinion vector bounds").uses(&[Country::OPINION_CACHE, Country::OPINION_CACHE_END])]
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

pub(super) fn special_countries(m: &Memory) -> Result<[i32; 3]> {
    let [first, second, third] = SPECIAL_COUNTRIES;
    Ok([m.i32(m.at(first))?, m.i32(m.at(second))?, m.i32(m.at(third))?])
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
