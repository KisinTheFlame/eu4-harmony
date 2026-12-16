//! Only the game thread sees countries, province lists or vtables.
use super::{Core, Id, Input, Owned, CULTURE};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers::{self, MOST};
use eu4_harmony_core_native::memory::{hooked_memory, Memory};
use eu4_harmony_core_native::objects::{list, Country, Province, World};
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::collections::HashMap;

const EFFECTIVE: GameFunction<1> = GameFunction::at(0x2fc810);
const MECHANIC: GameFunction<1> = GameFunction::at(0x7b30d0);
const OTHER: GameFunction<2> = GameFunction::at(0x2fc470);
const ASSIMILATED: GameFunction<2> = GameFunction::at(0x2fc600);
const RULES: usize = 0x38;
const PAGE_COUNT: usize = 0x928;
const COUNTRY_COUNT: usize = 0x1358;
const CORE_HEAD: usize = 0x1378;
const PROMOTED: usize = 0x1230;
const GROUP: usize = 0x88;
const MEMBERS: usize = 0x10;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(MECHANIC, "40 53 48 83 ec 60 48 8b 99 d0 01 00 00 48 85 db", "government assimilation rule"),
        Point::keep(0xf399aa, "48 8b 88 20 14 00 00 48 85 c9 74 1c 48 83 c1 38 e8 11 97 87 ff 83 78 14 00 74 0d", "choose the government cultures window").uses(&[Country::GOVERNMENT, RULES, containers::ARRAY_COUNT]),
        Point::keep(0xf3a352, "41 8b 86 58 13 00 00 41 39 87 28 09 00 00 0f 84 f7 04 00 00 41 89 87 28 09 00 00", "assimilation refresh gate").uses(&[COUNTRY_COUNT, PAGE_COUNT]),
        Point::keep(EFFECTIVE, "48 89 5c 24 08 57 48 83 ec 20", "country's effective culture group"),
        Point::keep(0xf39c38, "49 8b cd e8 d0 2b 3c ff 48 8b d8 48 8b 10 48 8b c8 ff 52 40", "effective culture group validity").uses(&[Province::VALID]),
        Point::keep(0xf39c62, "48 8b 5b 10", "effective culture group's first member").uses(&[MEMBERS]),
        Point::keep(OTHER, "40 53 55 41 57 48 83 ec 20 48 8b 99 78 13 00 00", "other cultures start from the country's cores").uses(&[CORE_HEAD]),
        Point::keep(0x2fc4b0, "48 63 0b 48 8b 05 be 39 04 02 48 8b 5b 10 48 69 d1 10 2e 00 00 49 8b 4f 20 48 03 90 a8 1c 00 00 48 c1 e9 20 48 8b 82 68 04 00 00 48 8b b2 40 04 00 00 48 c1 e8 20 66 3b c1 0f 85 e5 00 00 00 49 3b b7 28 12 00 00 0f 84 d8 00 00 00 49 8b 87 30 12 00 00", "core owner, primary and promoted cultures").uses(&[list::NEXT, Province::SIZE, World::PROVINCES, Country::TAG, Province::OWNER, Province::CULTURE, Country::PRIMARY_CULTURE, PROMOTED]),
        Point::keep(ASSIMILATED, "40 57 41 56 41 57 48 83 ec 20 4c 8b b1 38 13 00 00 48 8b fa 48 63 81 44 13 00 00 4d 8d 3c 86", "assimilation starts from owned provinces").uses(&[Country::OWNED, Country::OWNED_COUNT]),
        Point::keep(0x2fc643, "49 63 06 48 69 f0 10 2e 00 00 48 8b 05 24 38 04 02 48 03 b0 a8 1c 00 00 48 8b 8e a0 08 00 00 48 8b 01 ff 50 40 84 c0 0f 85 83 00 00 00 8b 57 14 33 c0 48 8b b6 40 04 00 00", "skip colonial regions before reading cultures").uses(&[Province::COLONIAL_REGION, Province::VALID]),
        Point::keep(0xf3a3f0, "48 8b 06 4c 8b b0 88 00 00 00", "culture's group").uses(&[GROUP]),
    ]
}

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Ordinary,
    Assimilation,
}

fn ordinary(m: &Memory, country: Country) -> Result<bool> {
    let government = country.government(m)?;
    if government == 0 {
        // A hidden page can skip its refresh. Do not instantiate the
        // effective group's fallback government on a speculative read.
        return Ok(false);
    }
    let rule = MECHANIC.call(m, [government + RULES])?;
    Ok(m.i32(rule + containers::ARRAY_COUNT)? == 0)
}

pub(super) fn prefetch(addr: usize) {
    if !CULTURE.cold() {
        return;
    }
    let m = hooked_memory();
    let Some(country) = Country::from_addr(addr) else { return };
    // The page may change countries or choose another child before use.
    // Never cache a country, the page, or even the local reverse map.
    if ordinary(&m, country).unwrap_or(false) {
        if let Ok(snapshot) = capture(&m, Mode::Ordinary, country) {
            CULTURE.prefetch(snapshot.input, super::super::active);
        }
    }
}

pub(super) fn assimilation(m: &Memory, page: usize, country: Country) -> Result<Option<Input>> {
    if m.i32(page + PAGE_COUNT)? == m.i32(country.addr() + COUNTRY_COUNT)? {
        return Ok(None);
    }
    Ok(Some(capture(m, Mode::Assimilation, country)?.input))
}

pub(super) struct Snapshot {
    pub(super) input: Input,
    pub(super) objects: Vec<usize>,
}

#[derive(Default)]
struct Objects {
    ids: HashMap<usize, Id>,
    values: Vec<usize>,
}

impl Objects {
    fn id(&mut self, addr: usize) -> Id {
        *self.ids.entry(addr).or_insert_with(|| {
            let index = self.values.len();
            self.values.push(addr);
            Id(index as u32)
        })
    }
}

fn valid(m: &Memory, object: usize) -> Result<bool> {
    Ok(m.call(m.vslot(object, Province::VALID)?, &[object])? as u8 != 0)
}

fn pointers(m: &Memory, head: usize) -> Result<Vec<usize>> {
    containers::chain(m, m.ptr(head)?, list::NEXT, MOST)?.into_iter().map(|node| m.ptr(node)).collect()
}

fn province_at(base: usize, count: usize, id: i32) -> Result<Province> {
    let index = usize::try_from(id).ok().filter(|&i| i < count).ok_or("invalid government province ID")?;
    Province::at_index(base, index).ok_or_else(|| "missing government province".into())
}

pub(super) fn capture(m: &Memory, mode: Mode, country: Country) -> Result<Snapshot> {
    let world = World::current(m)?.ok_or("missing government world")?;
    let base = world.provinces(m)?;
    let end = m.ptr(world.addr() + World::PROVINCES + 8)?;
    let count = containers::span(base, end, Province::SIZE, MOST)?;
    let province = |addr| province_at(base, count, m.i32(addr)?);
    let mut objects = Objects::default();
    let input = match mode {
        Mode::Ordinary => {
            let owner = country.tag(m)?.index();
            let primary = objects.id(country.primary_culture(m)?);
            let group = EFFECTIVE.call(m, [country.addr()])?;
            let members = if valid(m, group)? { Some(pointers(m, group + MEMBERS)?.into_iter().map(|p| objects.id(p)).collect()) } else { None };
            let promoted = pointers(m, country.addr() + PROMOTED)?.into_iter().map(|p| objects.id(p)).collect();
            let mut cores = vec![];
            let mut node = m.ptr(country.addr() + CORE_HEAD)?;
            while node != 0 {
                if cores.len() >= count {
                    return Err("too many government cores".into());
                }
                let p = province(node)?;
                let owned = p.owner(m)?.index() == owner;
                let culture = p.culture(m)?;
                let in_group = owned && m.ptr(culture + GROUP)? == group;
                cores.push(Core { owned, culture: objects.id(culture), in_group });
                node = m.ptr(node + list::NEXT)?;
            }
            Input::Ordinary { primary, members, promoted, cores }
        }
        Mode::Assimilation => {
            let first = country.owned(m)?;
            let owned_count = containers::bounded(country.owned_count(m)?, count)?;
            let mut owned = Vec::with_capacity(owned_count);
            for i in 0..owned_count {
                let p = province(first + i * size_of::<i32>())?;
                let colonial = valid(m, p.colonial_region(m)?)?;
                let culture = if colonial { 0 } else { p.culture(m)? };
                let group = if colonial { 0 } else { m.ptr(culture + GROUP)? };
                owned.push(Owned { colonial, culture: objects.id(culture), group: objects.id(group) });
            }
            Input::Assimilation(owned)
        }
    };
    Ok(Snapshot { input, objects: objects.values })
}

/// Ask the original province collector and independently walk native
/// pointers for the inlined second list. Compare every row, in order.
#[cfg(feature = "dev")]
pub(super) fn verify(m: &Memory, mode: Mode, country: Country, table: usize, pair: &super::arrays::Pair) -> Result<()> {
    let build = match mode {
        Mode::Ordinary => OTHER,
        Mode::Assimilation => ASSIMILATED,
    };
    let cultures = super::arrays::reference(m, table, country.addr(), build)?;
    let mut related = vec![];
    match mode {
        Mode::Ordinary => {
            let group = EFFECTIVE.call(m, [country.addr()])?;
            if valid(m, group)? {
                related = pointers(m, group + MEMBERS)?;
            } else {
                related.push(country.primary_culture(m)?);
            }
            for p in pointers(m, country.addr() + PROMOTED)? {
                if !related.contains(&p) {
                    related.push(p);
                }
            }
        }
        Mode::Assimilation => {
            for &culture in &cultures {
                let group = m.ptr(culture + GROUP)?;
                if !related.contains(&group) {
                    related.push(group);
                }
            }
        }
    }
    if !pair.matches(&cultures, &related) {
        return Err("government culture rows differ from the native order".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_government_never_calls_the_rule_lookup() {
        let m = Memory { base: 0 };
        let bytes = vec![0u8; Country::GOVERNMENT + size_of::<usize>()];
        let country = Country::from_addr(bytes.as_ptr() as usize).unwrap();
        assert!(!ordinary(&m, country).unwrap());
    }

    #[test]
    fn an_unchanged_gate_skips_capture_even_after_switching_countries() {
        let m = Memory { base: 0 };
        let mut page = vec![0u8; PAGE_COUNT + 4];
        let mut a = vec![0u8; COUNTRY_COUNT + 4];
        let mut b = a.clone();
        for count in [0i32, 54, -1] {
            page[PAGE_COUNT..].copy_from_slice(&count.to_le_bytes());
            for bytes in [&mut a, &mut b] {
                bytes[COUNTRY_COUNT..].copy_from_slice(&count.to_le_bytes());
                let country = Country::from_addr(bytes.as_ptr() as usize).unwrap();
                assert!(assimilation(&m, page.as_ptr() as usize, country).unwrap().is_none());
            }
        }
    }

    #[test]
    fn province_ids_must_be_inside_the_current_world_before_any_virtual_call() {
        let base = 0x1000;
        assert!(province_at(base, 2, -1).is_err());
        assert_eq!(province_at(base, 2, 1).unwrap().addr(), base + Province::SIZE);
        assert!(province_at(base, 2, 2).is_err());
        assert!(province_at(base, 0, 0).is_err());
    }
}
