//! Read only at the entrance to the game's own opinion refresh. Only
//! owned values and country tags escape this module.
use super::{Candidate, Details, Filter, Filters, Input};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{
        campaign::{
            functions::{COUNTRY_ACCESS, COUNTRY_NAME},
            globals::SPECIAL_COUNTRIES,
            Tag,
        },
        Country, CountryManager, Province, World,
    },
    points::Point,
};

const NEIGHBORS: usize = 0x1af0;
const NEIGHBOR_BITS: usize = 0x1b08;
const ADDITIONAL: usize = 0x2218;
const ADDITIONAL_END: usize = 0x2220;
const PLAYERS: usize = 0xa50;
const PLAYER_TAG: usize = 0x24;
const NEXT_PLAYER: usize = 0x60;
const ACCESS_LIST: usize = 0x80;
const ACCESS_COUNT: usize = 0x8c;
const ACCESS_STRIDE: usize = 0x10;
const MOST: usize = i16::MAX as usize + 1;
const MAX_TEXT: usize = 4096;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1292f5, "48 3b 99 08 1b 00 00", "diplomacy neighbor bits").uses(&[NEIGHBOR_BITS]),
        Point::keep(0x129323, "48 8b 87 f0 1a 00 00 8b 0c 98 0f a3 d1", "diplomacy neighbors").uses(&[NEIGHBORS]),
        Point::keep(0xefc58a, "4d 8b 96 18 22 00 00 4d 8b 8e 20 22 00 00", "additional hostile tags").uses(&[ADDITIONAL, ADDITIONAL_END]),
        Point::keep(0xefc441, "48 8b 89 50 0a 00 00", "diplomacy player list").uses(&[PLAYERS]),
        Point::keep(0xefc460, "48 8b 41 24 48 8b 49 60", "diplomacy player tag and next player").uses(&[PLAYER_TAG, NEXT_PLAYER]),
        Point::keep(0xefc4c4, "48 8b 8a 80 00 00 00 4c 63 82 8c 00 00 00 49 c1 e0 04", "access records").uses(&[ACCESS_LIST, ACCESS_COUNT]),
        Point::keep(0xefc4ea, "48 83 c1 10", "access record stride").uses(&[ACCESS_STRIDE]),
        Point::keep(0xef3f0d, "48 8b 8a 80 23 00 00 48 8b 82 88 23 00 00", "opinion vector bounds").uses(&[Country::OPINION_CACHE, Country::OPINION_CACHE_END]),
        Point::keep(0xefc519, "49 8b 96 48 15 00 00 4d 63 86 54 15 00 00", "hostile records").uses(&[Country::HOSTILE, Country::HOSTILE_COUNT]),
        Point::keep(0xefc4af, "49 8b 86 10 15 00 00 48 8b 14 c8 48 8b 44 c8 10", "opinion relation").uses(&[Country::RELATIONS, Country::RELATION_OTHER]),
    ]
}

fn count(n: i32) -> Result<usize> {
    if n as usize > MOST {
        return Err("opinion table bounds".into());
    }
    Ok(n as usize)
}

impl Filters {
    fn capture(m: &Memory, world: World, target: Country) -> Result<Self> {
        let mut filters = Self::default();
        let bits = m.ptr(target.addr() + NEIGHBOR_BITS)?;
        if bits > MOST {
            return Err("neighbor bitset bounds".into());
        }
        filters.neighbor_bits = bits;
        let neighbors = m.ptr(target.addr() + NEIGHBORS)?;
        for i in 0..bits.div_ceil(32) {
            filters.neighbors.push(m.u32(neighbors + 4 * i)?);
        }
        let hostile = target.hostile(m)?;
        for i in 0..count(target.hostile_count(m)?)? {
            filters.hostile.push(m.i32(hostile + Country::HOSTILE_SIZE * i)?);
        }
        for (index, addr) in filters.special.iter_mut().zip(SPECIAL_COUNTRIES) {
            *index = m.i32(m.at(addr))?;
        }
        let begin = m.ptr(target.addr() + ADDITIONAL)?;
        let end = m.ptr(target.addr() + ADDITIONAL_END)?;
        for i in 0..containers::span(begin, end, 8, MOST)? {
            filters.additional.push(Tag(m.u64(begin + 8 * i)?).index());
        }
        let mut player = m.ptr(world.addr() + PLAYERS)?;
        while player != 0 {
            if filters.human.len() >= MOST {
                return Err("diplomacy player list bounds".into());
            }
            filters.human.push(Tag(m.u64(player + PLAYER_TAG)?).index());
            player = m.ptr(player + NEXT_PLAYER)?;
        }
        Ok(filters)
    }
}

fn visible(m: &Memory, country: Country, provinces: usize, viewer: Tag) -> Result<bool> {
    let owned = country.owned(m)?;
    let n = country.owned_count(m)? as usize;
    if n > 1 << 20 {
        return Err("owned province bounds".into());
    }
    if !viewer.valid() || viewer.kind() == World::OBSERVE {
        return Ok(n > 0);
    }
    let index = count(viewer.index().into())?;
    for i in 0..n {
        let id = m.u32(owned + 4 * i)? as usize;
        let p = provinces + id * Province::SIZE;
        if m.u8(p + Province::FOGGED)? & Province::UNDISCOVERED_BIT == 0
            || m.u32(m.ptr(p + Province::DISCOVERED_BY)? + (index / 32) * 4)? & (1 << (index % 32)) != 0
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn opinion(m: &Memory, country: Country, other: Tag) -> Result<i16> {
    let begin = country.opinion_cache(m)?;
    let n = containers::span(begin, country.opinion_cache_end(m)?, 2, MOST)?;
    let index = other.index() as usize;
    if index < n {
        Ok(m.u16(begin + index * 2)? as i16)
    } else {
        Ok(0)
    }
}

// This predicate follows live subject and war relations. Consult the
// game's tooltip-free path only while the access filter is selected.
fn access(m: &Memory, target: Country, tag: Tag) -> Result<bool> {
    if COUNTRY_ACCESS.call(m, [target.addr(), tag.0 as usize, 1, 0, 0])? as u8 != 0 {
        return Ok(true);
    }
    let relation = target.relations(m)? + tag.index() as usize * Country::RELATION_SIZE;
    let other = Tag(m.u64(relation + Country::RELATION_OTHER)?);
    let records = m.ptr(relation)?;
    let entries = m.ptr(records + ACCESS_LIST)?;
    for i in 0..count(m.i32(records + ACCESS_COUNT)?)? {
        if m.i32(entries + i * ACCESS_STRIDE)? == i32::from(other.index()) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn read(m: &Memory, target: Tag, filter: &mut Filter) -> Result<Input> {
    let world = World::current(m)?.ok_or("missing world")?;
    let manager = CountryManager::current(m)?.ok_or("missing country manager")?;
    let table = manager.list(m)?.ok_or("missing country table")?;
    let limit = count(manager.count(m)?)?;
    let lookup = |tag: Tag| {
        if tag.index() as usize >= limit {
            return Err("invalid opinion tag".into());
        }
        table.get(m, tag.index() as usize)?.ok_or_else(|| String::from("missing opinion country"))
    };
    let selected = lookup(target)?;
    if selected.tag(m)?.index() != target.index() {
        return Err("noncanonical diplomacy target".into());
    }
    let filters = Filters::capture(m, world, selected)?;
    let player = world.player(m)?;
    let in_view = world.in_view(m)?;
    let viewer = if player.kind() == World::OBSERVE && in_view.valid() { in_view } else { player };
    let provinces = world.provinces(m)?;
    let active = world.countries(m)?;
    let n = count(world.countries_count(m)?)?;
    let mut countries = Vec::with_capacity(n);
    let mut remaining = 1 << 20;
    for i in 0..n {
        let country = Country::from_addr(m.ptr(active + 8 * i)?).ok_or("missing active country")?;
        let tag = country.tag(m)?;
        let details = if tag.index() == target.index() || !visible(m, country, provinces, viewer)? {
            None
        } else {
            let canonical = lookup(tag)?;
            if matches!(filter, Filter::Neighbors) && tag.index() as usize >= filters.neighbor_bits {
                return Err("invalid opinion neighbor index".into());
            }
            let name = COUNTRY_NAME.call(m, [country.addr() + Country::TAG, 0, 0, 0])?;
            let name = game_string::read(m, name)?;
            if name.len() > remaining || name.len() > MAX_TEXT || name.contains(&0) {
                return Err("unsupported diplomacy name".into());
            }
            remaining -= name.len();
            Some(Details { name, towards_target: opinion(m, canonical, target)?, from_target: opinion(m, selected, tag)? })
        };
        if let Filter::Access(grants) = filter {
            grants.push(details.is_some() && access(m, selected, tag)?);
        }
        countries.push(Candidate { tag, visible: details });
    }
    Ok(Input { viewer, target, countries, filters })
}
