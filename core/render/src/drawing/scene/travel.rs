use super::*;
use capture::Source;
// Only trip equality crosses the publication boundary. The GUI cannot
// recover an envoy pointer from its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct EnvoyIdentity(Address);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct EnvoyTripKey {
    envoy: EnvoyIdentity,
    capital: ProvinceId,
    start: ProvinceId,
    end: ProvinceId,
    owner: Tag,
}
#[derive(Debug, PartialEq, Clone)]
pub(super) struct Spline {
    pub points: Arc<[[f32; 3]]>,
    pub first_step_points: u32,
}
#[derive(Debug, PartialEq)]
pub(super) struct PublishedEnvoy {
    pub key: EnvoyTripKey,
    pub owner: Tag,
    pub capital: ProvinceId,
    pub target: ProvinceId,
    pub models: Models,
    pub spline: Spline,
    pub progress: i32,
}
#[derive(Debug, PartialEq)]
pub(in crate::drawing) struct PublishedTradeRoute {
    pub visible: bool,
    pub mode: u32,
    pub constants: u64,
}
pub(super) fn models(m: &Memory, cache: &mut HashMap<usize, Models>, gfx: usize, envoy: bool) -> Result<Models> {
    if let Some(&models) = cache.get(&gfx) {
        return Ok(models);
    }
    let models = Models {
        land: Address::new(GameFunction::at(if envoy { points::LAND_ENVOY } else { points::LAND_CARAVAN }).call(m, [0, gfx])?),
        naval: Address::new(GameFunction::at(if envoy { points::NAVAL_ENVOY } else { points::NAVAL_CARAVAN }).call(m, [0, gfx])?),
    };
    cache.insert(gfx, models);
    Ok(models)
}
// Only the two path vectors are populated by 0x1092660. Entity creation
// belongs to the subsequent native call and is deliberately omitted.
fn spline(src: &Source, start: usize, end: usize) -> Result<Spline> {
    let m = src.m;
    let mut tracker = [0usize; 16];
    tracker[6] = src.map;
    let at = tracker.as_mut_ptr() as usize;
    let read = || -> Result<Spline> {
        GameFunction::at(points::ENVOY_PATH).call(m, [at, start, end])?;
        let points = span(m, at + 0x60, 12)?.map(|p| position(m, p)).collect::<Result<Vec<_>>>()?;
        Ok(Spline { points: points.into(), first_step_points: m.u32(at + 0x78)? })
    };
    let result = read();
    let path = game_heap::free_vector(m, tracker[3..6].try_into().unwrap());
    let points = game_heap::free_vector(m, tracker[12..15].try_into().unwrap());
    path?;
    points?;
    result
}
pub(super) fn envoys(src: &Source, publication: &Publication, cache: &mut Cache) -> Result<Vec<PublishedEnvoy>> {
    let m = src.m;
    let mut values = Vec::new();
    let mut designs = HashMap::new();
    let mut trips = HashMap::new();
    let province = |p: usize| {
        let delta = p.checked_sub(src.provinces)?;
        (delta.is_multiple_of(Province::SIZE) && delta / Province::SIZE < src.count).then(|| ProvinceId::new((delta / Province::SIZE) as u32)).flatten()
    };
    for &owner in publication.countries().active_order() {
        let c = src.country(owner);
        if c == 0 {
            continue;
        }
        let Some(capital) = province(m.ptr(c + 0x14b0)?) else { continue };
        let buckets = m.ptr(c + 0x1480)?;
        if buckets == 0 {
            continue;
        }
        for i in 0..4 {
            let bucket = m.ptr(buckets + i * 8)?;
            if bucket == 0 {
                continue;
            }
            for e in containers::pointers(m, bucket + 0x20, containers::MOST)? {
                if e == 0 || m.u8(e + 0x40)? != 0 {
                    continue;
                }
                let action = m.ptr(e + 0x10)?;
                if action == 0 || method(m, action, 0xc0)? as u8 == 0 {
                    continue;
                }
                if method(m, action, 0x70)? as u8 == 1 && m.ptr(action + 0xa0)? != 0 && Tag(m.u64(action + 0x40)?).index() != src.viewer.index() {
                    continue;
                }
                let to = method(m, action, 0xb0)?;
                let from = method(m, action, 0xa8)?;
                let (Some(start), Some(end)) = (province(from), province(to)) else { continue };
                let target = if start == capital { end } else { start };
                let key = EnvoyTripKey { envoy: EnvoyIdentity(Address::new(e).unwrap()), capital, start, end, owner };
                let path = match cache.trips.remove(&key) {
                    Some(old) => old,
                    None => spline(src, from, to)?,
                };
                if trips.len() >= containers::MOST {
                    return Err("too many envoy trips".into());
                }
                trips.insert(key, path.clone());
                let mut progress = 0i32;
                m.call(m.vslot(action, 0xb8)?, &[action, std::ptr::from_mut(&mut progress) as usize])?;
                values.push(PublishedEnvoy { key, owner, capital, target, progress, spline: path, models: models(m, &mut designs, m.ptr(c + 0x1890)?, true)? });
            }
        }
    }
    cache.trips = trips;
    Ok(values)
}

// Only the capture settings are shared by routes. Always read the current
// construction bit, independently of the previous viewer's range test.
#[derive(Default)]
pub(super) struct RouteSource {
    mode: u32,
    check_range: bool,
}
impl RouteSource {
    fn read(&self, m: &Memory, route: usize, mut in_range: impl FnMut(usize) -> Result<bool>) -> Result<PublishedTradeRoute> {
        let visible = route != 0 && m.u8(route + 0x50)? & 1 != 0;
        let mut value = PublishedTradeRoute { visible, mode: self.mode, constants: 0 };
        if route == 0 {
            return Ok(value);
        }
        value.constants = m.u64(route + 0x70)?;
        if !value.visible || !self.check_range {
            return Ok(value);
        }
        let from = m.ptr(route + 0x78)?;
        let to = m.ptr(m.ptr(route + 0x80)? + 0x30)?;
        for node in [from, to] {
            for p in containers::pointers(m, node + 0x68, containers::MOST)? {
                let shape = m.ptr(p + 0x28)?;
                if m.u8(shape + 0x228)? & 8 != 0 {
                    if m.u8(shape + 0x229)? & 32 != 0 {
                        value.visible = in_range(from)? && in_range(to)?;
                        return Ok(value);
                    }
                    break;
                }
            }
        }
        Ok(value)
    }
}

pub(super) fn routes(src: &Source, mode: i32, source: &mut RouteSource) -> Result<Vec<PublishedTradeRoute>> {
    let m = src.m;
    let routes = containers::pointers(m, src.map + 0x4b8, containers::MOST)?;
    if routes.is_empty() {
        return Ok(vec![]);
    }
    let viewer = src.country(src.viewer);
    let state = m.ptr(src.ctx.world.addr() + 0x2260)?;
    *source = RouteSource { mode: u32::from(mode != 4), check_range: state != 0 && m.i32(state + 0xb0)? >= 0 };
    routes
        .into_iter()
        .map(|route| source.read(m, route, |node| Ok(viewer != 0 && GameFunction::at(points::TRADE_RANGE).call(m, [viewer, node])? as u8 != 0)))
        .collect()
}

#[test]
fn restricted_routes_recover_after_the_viewer_gains_range() {
    use eu4_harmony_core_native::test_image::{Image, Object};
    let image = Image::new();
    let m = image.memory();
    let p = Object::new(48).points_to(0x28, Object::new(0x230).u8(0x228, 8).u8(0x229, 32));
    let from = Object::new(0x80).vector(0x68, &[p.at() as u64]);
    let to = Object::new(0x80);
    let route = Object::new(0x90).u8(0x50, 1).u64(0x70, 42).u64(0x78, from.at() as u64).points_to(0x80, Object::new(56).u64(0x30, to.at() as u64));
    let mut source = RouteSource { mode: 1, check_range: true };
    assert!(!source.read(m, route.at(), |node| Ok(node == from.at())).unwrap().visible);
    assert_eq!(source.read(m, route.at(), |_| Ok(true)).unwrap(), PublishedTradeRoute { visible: true, mode: 1, constants: 42 });
    source.check_range = false;
    assert!(source.read(m, route.at(), |_| unreachable!()).unwrap().visible);
    route.set(0x50, &[0]);
    assert!(!source.read(m, route.at(), |_| unreachable!()).unwrap().visible);
}

#[cfg(test)]
pub(super) fn trip(owner: Tag, capital: ProvinceId, desc: Address) -> PublishedEnvoy {
    PublishedEnvoy {
        key: EnvoyTripKey { envoy: EnvoyIdentity(desc), capital, start: capital, end: capital, owner },
        owner,
        capital,
        target: capital,
        models: Models { land: Some(desc), naval: None },
        spline: Spline { points: vec![[0.; 3]; 4].into(), first_step_points: 2 },
        progress: 1000,
    }
}
