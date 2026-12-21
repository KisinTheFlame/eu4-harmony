//! Only the game thread sees countries, province lists or vtables.
use super::super::data::Provinces;
use super::arrays::Bindings;
use super::rows::{Core, Id, Input, Owned};
use super::Refresh;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers::{self, MOST};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{list, Country, Province, World};
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::collections::HashMap;

const EFFECTIVE: GameFunction<1> = GameFunction::at(0x2fc810);
const OTHER: GameFunction<2> = GameFunction::at(0x2fc470);
const ASSIMILATED: GameFunction<2> = GameFunction::at(0x2fc600);
const CORE_HEAD: usize = 0x1378;
const PROMOTED: usize = 0x1230;
const GROUP: usize = 0x88;
const MEMBERS: usize = 0x10;

pub(super) fn points() -> Vec<Point> {
    vec![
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

pub(super) struct Snapshot<'r> {
    pub(super) input: Input,
    pub(super) bindings: Bindings<'r>,
}

struct Object {
    id: Id,
    group: Option<usize>,
}

#[derive(Default)]
struct Objects {
    entries: HashMap<usize, Object>,
    values: Vec<usize>,
}

impl Objects {
    fn object(&mut self, addr: usize) -> &mut Object {
        self.entries.entry(addr).or_insert_with(|| {
            let index = self.values.len();
            self.values.push(addr);
            Object { id: Id(index as u32), group: None }
        })
    }

    fn id(&mut self, addr: usize) -> Id {
        self.object(addr).id
    }

    // Many provinces share a culture. Read its group at most once during
    // this collection, and never for an unowned core alone.
    fn culture(&mut self, m: &Memory, addr: usize, need_group: bool) -> Result<&Object> {
        let object = self.object(addr);
        if need_group && object.group.is_none() {
            object.group = Some(m.ptr(addr + GROUP)?);
        }
        Ok(object)
    }
}

fn valid(refresh: &Refresh, m: &Memory, object: usize) -> Result<bool> {
    let answer = m.call(m.vslot(object, Province::VALID)?, &[object])?;
    refresh.check()?;
    Ok(answer as u8 != 0)
}

fn pointers(m: &Memory, head: usize) -> Result<Vec<usize>> {
    containers::chain(m, m.ptr(head)?, list::NEXT, MOST)?.into_iter().map(|node| m.ptr(node)).collect()
}

pub(super) fn read<'r>(refresh: &'r Refresh, m: &Memory, mode: Mode, country: Country) -> Result<Snapshot<'r>> {
    let provinces = Provinces::new(refresh, m)?;
    let mut objects = Objects::default();
    let input = match mode {
        Mode::Ordinary => {
            let owner = country.tag(m)?.index();
            let primary = objects.id(country.primary_culture(m)?.map_or(0, |c| c.addr()));
            let group = EFFECTIVE.call(m, [country.addr()])?;
            refresh.check()?;
            let members = if valid(refresh, m, group)? { Some(pointers(m, group + MEMBERS)?.into_iter().map(|p| objects.id(p)).collect()) } else { None };
            let promoted = pointers(m, country.addr() + PROMOTED)?.into_iter().map(|p| objects.id(p)).collect();
            let mut cores = vec![];
            let mut node = m.ptr(country.addr() + CORE_HEAD)?;
            while node != 0 {
                if cores.len() >= provinces.len() {
                    return Err("too many government cores".into());
                }
                let p = provinces.get(m.i32(node)?)?;
                let owned = p.owner(m)?.index() == owner;
                let culture = objects.culture(m, p.culture(m)?.map_or(0, |c| c.addr()), owned)?;
                cores.push(Core { owned, culture: culture.id, in_group: owned && culture.group == Some(group) });
                node = m.ptr(node + list::NEXT)?;
            }
            Input::Ordinary { primary, members, promoted, cores }
        }
        Mode::Assimilation => {
            let first = country.owned(m)?;
            let owned_count = containers::bounded(country.owned_count(m)?, provinces.len())?;
            let mut owned = Vec::with_capacity(owned_count);
            for i in 0..owned_count {
                let p = provinces.get(m.i32(first + i * size_of::<i32>())?)?;
                let colonial = valid(refresh, m, p.colonial_region(m)?)?;
                let culture = objects.culture(m, if colonial { 0 } else { p.culture(m)?.map_or(0, |c| c.addr()) }, !colonial)?;
                let group = culture.group.unwrap_or_default();
                owned.push(Owned { colonial, culture: culture.id, group: objects.id(group) });
            }
            Input::Assimilation(owned)
        }
    };
    Ok(Snapshot { input, bindings: Bindings::new(refresh, objects.values) })
}

/// Ask the original province collector and independently walk native
/// pointers for the inlined second list. Compare every row, in order.
#[cfg(feature = "dev")]
pub(super) fn verify(refresh: &Refresh, m: &Memory, mode: Mode, country: Country, table: usize, pair: &super::arrays::Pair<'_>) -> Result<()> {
    refresh.check()?;
    let build = match mode {
        Mode::Ordinary => OTHER,
        Mode::Assimilation => ASSIMILATED,
    };
    let cultures = super::arrays::reference(m, table, country.addr(), build)?;
    refresh.check()?;
    let mut related = vec![];
    match mode {
        Mode::Ordinary => {
            let group = EFFECTIVE.call(m, [country.addr()])?;
            refresh.check()?;
            if valid(refresh, m, group)? {
                related = pointers(m, group + MEMBERS)?;
            } else {
                related.push(country.primary_culture(m)?.map_or(0, |c| c.addr()));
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
    fn one_group_lookup_per_culture_and_capture() {
        let m = Memory { base: 0 };
        let mut group = 42usize;
        let culture = std::ptr::addr_of_mut!(group) as usize - GROUP;
        let mut objects = Objects::default();
        let unowned = objects.culture(&m, culture, false).unwrap();
        assert_eq!(unowned.group, None);
        let id = unowned.id;
        assert_eq!(objects.culture(&m, culture, true).unwrap().group, Some(42));
        group = 55;
        assert_eq!(objects.id(culture), id);
        assert_eq!(objects.culture(&m, culture, true).unwrap().group, Some(42));
        assert_eq!(Objects::default().culture(&m, culture, true).unwrap().group, Some(group));
    }
}
