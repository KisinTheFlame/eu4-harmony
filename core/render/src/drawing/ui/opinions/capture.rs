//! Read only at the entrance to the game's own opinion refresh. Only
//! owned values and country tags escape this module.
use super::super::{
    data::{opinion, raw_name, special_countries, Countries, Opinions, Provinces},
    Refresh,
};
use super::rows::{Candidate, Details, Filter, Filters, Input, Sample};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{
        campaign::{functions::COUNTRY_ACCESS, Tag},
        Country, Province, World,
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

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1292f5, "48 3b 99 08 1b 00 00", "diplomacy neighbor bits").uses(&[NEIGHBOR_BITS]),
        Point::keep(0x129323, "48 8b 87 f0 1a 00 00 8b 0c 98 0f a3 d1", "diplomacy neighbors").uses(&[NEIGHBORS]),
        Point::keep(0xefc58a, "4d 8b 96 18 22 00 00 4d 8b 8e 20 22 00 00", "additional hostile tags").uses(&[ADDITIONAL, ADDITIONAL_END]),
        Point::keep(0xefc441, "48 8b 89 50 0a 00 00", "diplomacy player list").uses(&[PLAYERS]),
        Point::keep(0xefc460, "48 8b 41 24 48 8b 49 60", "diplomacy player tag and next player").uses(&[PLAYER_TAG, NEXT_PLAYER]),
        Point::keep(0xefc4c4, "48 8b 8a 80 00 00 00 4c 63 82 8c 00 00 00 49 c1 e0 04", "access records").uses(&[ACCESS_LIST, ACCESS_COUNT]),
        Point::keep(0xefc4ea, "48 83 c1 10", "access record stride").uses(&[ACCESS_STRIDE]),
        Point::keep(0xefc519, "49 8b 96 48 15 00 00 4d 63 86 54 15 00 00", "hostile records").uses(&[Country::HOSTILE, Country::HOSTILE_COUNT]),
        Point::keep(0xefc4af, "49 8b 86 10 15 00 00 48 8b 14 c8 48 8b 44 c8 10", "opinion relation")
            .uses(&[Country::RELATIONS, eu4_harmony_core_native::objects::CountryRelation::OTHER]),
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
        filters.special = special_countries(m)?;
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

fn visible(m: &Memory, country: Country, provinces: &Provinces<'_>, viewer: Tag) -> Result<bool> {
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
        let p = provinces.get(m.i32(owned + 4 * i)?)?.addr();
        if m.u8(p + Province::FOGGED)? & Province::UNDISCOVERED_BIT == 0
            || m.u32(m.ptr(p + Province::DISCOVERED_BY)? + (index / 32) * 4)? & (1 << (index % 32)) != 0
        {
            return Ok(true);
        }
    }
    Ok(false)
}

// This predicate follows live subject and war relations. Consult the
// game's tooltip-free path only while the access filter is selected.
fn access(refresh: &Refresh, m: &Memory, target: Country, tag: Tag) -> Result<bool> {
    let granted = COUNTRY_ACCESS.call(m, [target.addr(), tag.0 as usize, 1, 0, 0])? as u8 != 0;
    refresh.check()?;
    if granted {
        return Ok(true);
    }
    let relation = target.relations().get(m, tag.index() as usize, eu4_harmony_core_native::containers::MOST)?.ok_or("missing relation")?;
    let other = relation.other(m)?;
    let records = relation.diplomacy(m)?.ok_or("missing diplomacy")?.addr();
    let entries = m.ptr(records + ACCESS_LIST)?;
    for i in 0..count(m.i32(records + ACCESS_COUNT)?)? {
        if m.i32(entries + i * ACCESS_STRIDE)? == i32::from(other.index()) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn read(refresh: &Refresh, m: &Memory, target: Tag, mut filter: Filter) -> Result<Sample> {
    let source = Countries::new(refresh, m)?;
    let selected = source.get(target)?;
    if selected.tag(m)?.index() != target.index() {
        return Err("noncanonical diplomacy target".into());
    }
    let filters = Filters::capture(m, source.world()?, selected)?;
    let viewer = source.viewer()?;
    let provinces = source.provinces()?;
    let active = source.active()?;
    let opinions = Opinions::new(refresh, m, selected)?;
    let n = active.len();
    let mut countries = Vec::with_capacity(n);
    let mut remaining = 1 << 20;
    for i in 0..n {
        let country = active.get(i)?;
        let tag = country.tag(m)?;
        let details = if tag.index() == target.index() || !visible(m, country, &provinces, viewer)? {
            None
        } else {
            let canonical = source.get(tag)?;
            if matches!(filter, Filter::Neighbors) && tag.index() as usize >= filters.neighbor_bits {
                return Err("invalid opinion neighbor index".into());
            }
            let name = raw_name(refresh, m, country)?;
            if name.len() > remaining {
                return Err("opinion names exceed the byte budget".into());
            }
            remaining -= name.len();
            Some(Details { name, towards_target: opinion(refresh, m, canonical, target)?, from_target: opinions.get(tag)? })
        };
        if let Filter::Access(grants) = &mut filter {
            grants.push(details.is_some() && access(refresh, m, selected, tag)?);
        }
        countries.push(Candidate { tag, visible: details });
    }
    Ok(Sample { input: Input { viewer, target, countries, filters }, filter })
}
