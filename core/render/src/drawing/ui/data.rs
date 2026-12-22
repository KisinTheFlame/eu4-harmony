//! Borrow the native indexes for one ledger filter pass.
use super::{Refresh, Tag};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{campaign::functions::COUNTRY_NAME, Country, CountryManager, World},
    points::Point,
};

const TAGS: usize = i16::MAX as usize + 1;

pub(super) fn points() -> Vec<Point> {
    vec![Point::keep(0xef3f0d, "48 8b 8a 80 23 00 00 48 8b 82 88 23 00 00", "opinion vector bounds").uses(&[Country::OPINION_CACHE, Country::OPINION_CACHE_END])]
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
}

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
