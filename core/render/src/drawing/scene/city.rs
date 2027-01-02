use super::*;
use capture::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(super) enum CityEntityList {
    Construction,
    Siege,
    Reformation,
    Building,
    House,
}
#[derive(Debug, PartialEq)]
pub(super) struct CityEntitySpec {
    pub list: CityEntityList,
    pub desc: Address,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub apply_owner_flag: bool,
    pub play_idle: bool,
}
#[derive(Default, PartialEq, Eq)]
pub(super) struct CitySignature {
    owner: Tag,
    city_size: i32,
    tiers: [u8; 3],
    inland: Option<Address>,
    has_siege: bool,
    reformation: Option<Address>,
    buildings: Vec<Option<Address>>,
    constructions: Vec<Option<Address>>,
    house_gfx_chain: [usize; 8],
}
pub(super) struct CachedCity {
    signature: CitySignature,
    revision: u64,
    entities: Arc<[CityEntitySpec]>,
}
pub(super) fn cached(
    slot: &mut Option<CachedCity>,
    signature: CitySignature,
    revision: u64,
    build: impl FnOnce(&CitySignature) -> Result<Vec<CityEntitySpec>>,
) -> Result<Arc<[CityEntitySpec]>> {
    if let Some(old) = slot {
        if old.signature == signature && old.revision == revision {
            return Ok(old.entities.clone());
        }
    }
    let entities: Arc<[_]> = build(&signature)?.into();
    *slot = Some(CachedCity { signature, revision, entities: entities.clone() });
    Ok(entities)
}
pub(super) struct City<'a> {
    pub src: &'a Source<'a>,
    pub p: usize,
    pub marker: usize,
    pub id: ProvinceId,
}

fn constructions(m: &Memory, p: usize) -> Result<Vec<usize>> {
    // The game's small vector has eight inline pointers after its header.
    let mut storage = [0usize; 11];
    let at = storage.as_mut_ptr() as usize;
    GameFunction::at(points::INIT_CONSTRUCTIONS).call(m, [at])?;
    let collect = || -> Result<Vec<usize>> {
        GameFunction::at(points::CONSTRUCTIONS).call(m, [p, at])?;
        let count = m.u32(at + 0x14)? as usize;
        if count > containers::MOST || count > m.u32(at + 0x10)? as usize {
            return Err("invalid construction count".into());
        }
        let base = m.ptr(at + 8)?;
        let mut values = (0..count).map(|i| m.ptr(base + i * 8)).collect::<Result<Vec<_>>>()?;
        values.sort_unstable();
        Ok(values)
    };
    let result = collect();
    GameFunction::at(points::DROP_CONSTRUCTIONS).call(m, [at])?;
    result
}
impl City<'_> {
    pub fn signature(&self, owner: Tag, c: usize, kind: usize, under_fog: bool, in_game_world: bool) -> Result<CitySignature> {
        let Self { src, p, .. } = *self;
        let m = src.m;
        let mut tmp = 0i32;
        let out = std::ptr::from_mut(&mut tmp) as usize;
        GameFunction::at(points::DEVELOPMENT).call(m, [p, out, 0, 1, 0])?;
        let scale = (float(m, m.at(points::CITY_SCALE))? * 1000. + 0.5).floor() as i64;
        let city_size = ((tmp as i64 / 2) * scale / 1000) as i32;
        let mut tiers = [0; 3];
        for (tier, rva) in tiers.iter_mut().zip([points::TAX, points::PRODUCTION, points::MANPOWER]) {
            GameFunction::at(rva).call(m, [p, out, 1, 0])?;
            *tier = (tmp / 5000).clamp(0, 4) as u8;
        }
        let inland = if kind != 0 && m.i32(kind + 0x10)? == 0 { src.cultural(p, &format!("_trade_node_inland_0{}", m.i32(kind + 0x14)?))? } else { None };
        let center = m.ptr(p + 0x840)?;
        let reformation = if m.u8(p + 0x959)? & 1 != 0 && (center == 0 || m.u8(m.ptr(center + 0x10)? + 0x28)? == 0) {
            src.resolve(|out| GameFunction::at(points::REFORMATION_NAME).call(m, [out, m.ptr(p + 0x448)?]))?
        } else {
            None
        };
        let mut buildings = vec![];
        for entry in span(m, p + 0x3b0, 16)?.rev() {
            let b = m.ptr(entry)?;
            if b != 0 && m.i32(b + 0x14)? != 0 && ((m.u8(b + 0x6b)? != 0 && m.u8(p + 0x2dd8)? == 0) || m.u8(b + 0x778)? != 0) {
                buildings.push(src.resolve(|out| GameFunction::at(points::BUILDING_NAME).call(m, [out, b, p]))?);
            }
        }
        let constructions = if under_fog {
            vec![]
        } else {
            constructions(m, p)?
                .into_iter()
                .map(|b| src.resolve(|out| GameFunction::at(points::CONSTRUCTION_NAME).call(m, [out, b, p])))
                .collect::<Result<_>>()?
        };
        let read = |base, offset| if base == 0 { Ok(0) } else { m.ptr(base + offset) };
        let local = m.ptr(p + 0x440)?;
        let primary = m.ptr(c + 0x1228)?;
        let group = read(primary, 0x88)?;
        let house_gfx_chain = [
            read(local, 0x3d0)?,
            read(local, 0x3d8)?,
            m.ptr(c + 0x1890)?,
            read(primary, 0x3d0)?,
            read(primary, 0x3d8)?,
            read(group, 0x28)?,
            read(group, 0x30)?,
            src.western,
        ];
        let has_siege = (!under_fog || in_game_world) && m.ptr(p + 0x388)? != 0;
        Ok(CitySignature { owner, city_size, tiers, inland, has_siege, reformation, buildings, constructions, house_gfx_chain })
    }
    pub fn build(&self, s: &CitySignature) -> Result<Vec<CityEntitySpec>> {
        let m = self.src.m;
        let map = self.src.data;
        let center = position(m, self.marker + 0x2f4)?;
        let yaw = city_yaw(m, self.marker, self.id)?;
        let mut seed = self.id.get();
        let mut houses = s.city_size / 1000;
        use CityEntityList::*;
        let mut other = Vec::new();
        for &desc in s.buildings.iter().rev() {
            other.push((Building, desc));
        }
        for (tier, name) in s.tiers.into_iter().zip(["tax", "production", "manpower"]) {
            if tier > 0 {
                other.push((Building, self.src.named(&format!("{name}_building_0{tier}"))?));
            }
        }
        if s.inland.is_some() {
            other.push((Building, s.inland));
        }
        for &desc in s.constructions.iter().rev() {
            other.push((Construction, desc));
        }
        if s.reformation.is_some() {
            other.push((Reformation, s.reformation));
        }
        if s.has_siege {
            other.push((Siege, self.src.named("siege")?));
        }
        let mut other = other.into_iter();
        let mut result = vec![];
        let mut search = Search::new();
        while houses > 0 || other.len() > 0 {
            let Some(cell) = search.next(houses <= 0) else { break };
            let Some([mut x, mut z]) = placement(m, map, self.id, center, yaw, cell)? else { continue };
            let (list, desc, angle) = if houses > 0 {
                let point = [x, z];
                let args =
                    [point.as_ptr() as usize, center.as_ptr() as usize, std::ptr::from_mut(&mut seed) as usize, std::ptr::from_mut(&mut houses) as usize];
                let mut house = None;
                for &gfx in &s.house_gfx_chain {
                    if gfx != 0 {
                        house = Address::new(GameFunction::at(points::HOUSE).call(m, [args.as_ptr() as usize, gfx])?);
                        if house.is_some() {
                            break;
                        }
                    }
                }
                if house.is_none() {
                    continue;
                }
                (House, house, -(yaw + (random(&mut seed) % 4) as f32 * std::f32::consts::FRAC_PI_2))
            } else {
                let (list, desc) = other.next().unwrap();
                let angle = if list == Building {
                    (random(&mut seed) % 360) as f32 * std::f32::consts::PI / 180. - yaw
                } else {
                    let dx = x - center[0];
                    let dz = z - center[2];
                    let length = dx.hypot(dz);
                    let shift = if list == Construction { 0.5 } else { 1.25 };
                    if length > 0. {
                        x += shift * dx / length;
                        z += shift * dz / length;
                    }
                    if list == Construction {
                        0.
                    } else {
                        dz.atan2(dx) - std::f32::consts::FRAC_PI_2
                    }
                };
                (list, desc, angle)
            };
            if let Some(desc) = desc {
                let y = height(m, map, x, z);
                if !y.is_finite() {
                    return Err("invalid city height".into());
                }
                result.push(CityEntitySpec {
                    list,
                    desc,
                    pos: [x, y, z],
                    yaw: angle,
                    apply_owner_flag: list == Construction,
                    play_idle: matches!(list, Construction | Siege | Reformation),
                });
            }
        }
        Ok(result)
    }
}
fn random(seed: &mut u32) -> u32 {
    let mut step = || {
        *seed = seed.wrapping_mul(214013).wrapping_add(2531011);
        (*seed >> 16) & 32767
    };
    step() + (step() << 15)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell {
    x: i32,
    z: i32,
}
struct Search {
    seen: [bool; 2601],
    queue: Vec<Cell>,
    head: usize,
    last: usize,
}
impl Search {
    fn new() -> Self {
        let mut value = Self { seen: [false; 2601], queue: Vec::new(), head: 0, last: usize::MAX };
        value.seen[1300] = true;
        value.expand(Cell { x: 0, z: 0 });
        value
    }
    fn expand(&mut self, c: Cell) {
        for (x, z) in [(c.x, c.z + 1), (c.x, c.z - 1), (c.x + 1, c.z), (c.x - 1, c.z)] {
            if x.abs() > 25 || z.abs() > 25 {
                continue;
            }
            let i = ((z + 25) * 51 + x + 25) as usize;
            if !std::mem::replace(&mut self.seen[i], true) {
                self.queue.push(Cell { x, z });
            }
        }
    }
    fn next(&mut self, outer: bool) -> Option<Cell> {
        if self.head >= self.queue.len() {
            return None;
        }
        if outer {
            self.last = self.last.checked_sub(4).unwrap_or(self.queue.len() - 1).clamp(self.head, self.queue.len() - 1);
            self.queue.swap(self.head, self.last);
        }
        let c = self.queue[self.head];
        self.head += 1;
        self.expand(c);
        Some(c)
    }
}
fn placement(m: &Memory, map: usize, id: ProvinceId, center: [f32; 3], yaw: f32, c: Cell) -> Result<Option<[f32; 2]>> {
    let (sin, cos) = yaw.sin_cos();
    let x = cos * c.x as f32 + center[0] - sin * c.z as f32;
    let z = sin * c.x as f32 + center[2] + cos * c.z as f32;
    for j in [0., 1.] {
        for i in [0., 1.] {
            let px = (i * cos + x - j * sin - cos * 0.5 + sin * 0.5) as i32;
            let pz = (z + sin * i + j * cos - sin * 0.5 - cos * 0.5) as i32;
            if pixel(m, map, px, pz)? != Some(id) {
                return Ok(None);
            }
            for offset in [0x2f8, 0x300] {
                let grid = m.ptr(map + offset)?;
                let index = px as usize * m.u32(grid + 0x10)? as usize + pz as usize * m.u32(grid + 0x1c)? as usize;
                if m.u8(m.ptr(grid + 0x28)? + index)? < 100 {
                    return Ok(None);
                }
            }
        }
    }
    Ok(Some([x, z]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn city_footprints_follow_both_masks_and_cache_by_signature_and_canal_revision() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let image = Image::new();
        let m = image.memory();
        let pixels = Object::new(128);
        pixels.set(0, &[1u16.to_le_bytes(); 64].concat());
        let mask = || {
            let bytes = Object::new(64);
            bytes.set(0, &[100; 64]);
            Object::new(48).i32(0x10, 1).i32(0x1c, 8).points_to(0x28, bytes)
        };
        let map = Object::new(0x308).i32(0x28, 8).i32(0x2c, 8).points_to(0x10, pixels).points_to(0x2f8, mask()).points_to(0x300, mask());
        let mut search = Search::new();
        let mut outer = Search::new();
        assert_eq!(outer.next(true), Some(Cell { x: -1, z: 0 }));
        assert_eq!(outer.next(true), Some(Cell { x: -2, z: 0 }));
        let first = search.next(false).unwrap();
        let sample = || placement(m, map.at(), ProvinceId::new(1).unwrap(), [3., 0., 3.], 0., first).unwrap();
        assert_eq!(sample(), Some([3., 4.]));
        let mut seen = HashSet::from([(first.x, first.z)]);
        while let Some(cell) = search.next(false) {
            assert!(seen.insert((cell.x, cell.z)));
        }
        assert_eq!(seen.len(), 2600);
        for offset in [0x2f8, 0x300] {
            let cell = m.ptr(m.ptr(map.at() + offset).unwrap() + 0x28).unwrap() + 26;
            m.write(cell, &[99]).unwrap();
            assert_eq!(sample(), None);
            m.write(cell, &[100]).unwrap();
        }
        let mut slot = None;
        let mut get = |size, revision| {
            cached(&mut slot, CitySignature { city_size: size, ..Default::default() }, revision, |_| {
                Ok(vec![CityEntitySpec {
                    list: CityEntityList::House,
                    desc: Address::new(1).unwrap(),
                    pos: [3., 19., 4.],
                    yaw: 0.,
                    apply_owner_flag: false,
                    play_idle: false,
                }])
            })
            .unwrap()
        };
        let a = get(1, 1);
        assert!(Arc::ptr_eq(&a, &get(1, 1)));
        let b = get(2, 1);
        assert!(!Arc::ptr_eq(&a, &b));
        assert!(!Arc::ptr_eq(&b, &get(2, 2)));
    }

    #[test]
    fn city_signature_suppresses_only_constructions_under_fog_of_war() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        use game::{player::Player, CountryTable, NativeWorld};
        extern "C" fn dev(_: usize, out: *mut i32) -> usize {
            unsafe { *out = 10_000 };
            0
        }
        extern "C" fn noop_fn() -> usize {
            0
        }
        extern "C" fn fill_constructions(_: usize, vec_at: usize) -> usize {
            static ITEM: usize = 0x7000;
            unsafe {
                *((vec_at + 8) as *mut usize) = std::ptr::from_ref(&ITEM) as usize;
                *((vec_at + 0x10) as *mut u32) = 1;
                *((vec_at + 0x14) as *mut u32) = 1;
            }
            0
        }
        extern "C" fn lookup_fn(_: usize, _: usize) -> usize {
            0x9000
        }
        let image = Image::new();
        let m = image.memory();
        image
            .u64(meshes::MANAGER, 0)
            .i32(points::CITY_SCALE, 1f32.to_bits() as i32)
            .function(points::DEVELOPMENT, dev as *const ())
            .function(points::TAX, dev as *const ())
            .function(points::PRODUCTION, dev as *const ())
            .function(points::MANPOWER, dev as *const ())
            .function(points::INIT_CONSTRUCTIONS, noop_fn as *const ())
            .function(points::CONSTRUCTIONS, fill_constructions as *const ())
            .function(points::DROP_CONSTRUCTIONS, noop_fn as *const ())
            .function(points::CONSTRUCTION_NAME, noop_fn as *const ())
            .function(game_string::DESTROY_AT.rva(), noop_fn as *const ())
            .function(crate::drawing::ambient::LOOKUP.rva(), lookup_fn as *const ());
        let prov = Object::new(Province::SIZE).u64(0x388, 0x1234);
        let country = Object::new(0x1900).u64(0x1890, 0x4444);
        let world_obj = Object::new(8);
        let ctx = game::World {
            world: NativeWorld::from_addr(world_obj.at()).unwrap(),
            countries: CountryTable::from_addr(world_obj.at()).unwrap(),
            date: 0,
            player: Player::Observes { own: Tag(0), in_view: None },
        };
        let src = Source { m, ctx: &ctx, map: 0, data: 0, viewer: Tag(0), provinces: prov.at(), count: 1, western: 0x1111 };
        let city = City { src: &src, p: prov.at(), marker: 0, id: ProvinceId::new(1).unwrap() };
        let clear_sig = city.signature(Tag(1), country.at(), 0, false, true).unwrap();
        let fog_sig = city.signature(Tag(1), country.at(), 0, true, true).unwrap();
        assert_eq!(clear_sig.city_size, 5_000);
        assert_eq!(clear_sig.tiers, [2, 2, 2]);
        assert!(clear_sig.has_siege);
        assert_eq!(clear_sig.constructions, vec![Address::new(0x9000)]);
        assert_eq!(fog_sig.city_size, 5_000);
        assert_eq!(fog_sig.tiers, [2, 2, 2]);
        assert!(fog_sig.has_siege);
        assert!(fog_sig.constructions.is_empty());
    }
}
