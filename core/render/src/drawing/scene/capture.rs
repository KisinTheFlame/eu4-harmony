use super::*;
pub(super) struct Source<'a> {
    pub m: &'a Memory,
    pub ctx: &'a game::World,
    pub map: usize,
    pub data: usize,
    pub viewer: Tag,
    pub provinces: usize,
    pub count: usize,
    pub western: usize,
}
impl Source<'_> {
    pub fn country(&self, tag: Tag) -> usize {
        game::country(self.m, self.ctx, tag).map_or(0, |c| c.addr())
    }
    pub fn discovered(&self, p: usize) -> Result<bool> {
        let m = self.m;
        let i = self.viewer.index();
        Ok(m.u8(p + 0x959)? & 16 == 0
            || !self.viewer.valid()
            || self.viewer.kind() == 7
            || i < 0
            || m.u32(m.ptr(p + 0x5e0)? + 4 * (i as usize / 32))? & (1 << (i % 32)) != 0)
    }
    pub fn lookup(&self, name: usize) -> Result<Option<Address>> {
        Ok(Address::new(crate::drawing::ambient::LOOKUP.call(self.m, [self.m.ptr(self.m.at(meshes::MANAGER))?, name])?))
    }
    pub fn named(&self, name: &str) -> Result<Option<Address>> {
        game_string::with_string(self.m, name.as_bytes(), |s| self.lookup(s))
    }
    pub fn resolve(&self, make: impl FnOnce(usize) -> Result<usize>) -> Result<Option<Address>> {
        game_string::with_output(self.m, |ptr| {
            make(ptr)?;
            self.lookup(ptr)
        })
    }
    pub fn cultural(&self, p: usize, name: &str) -> Result<Option<Address>> {
        game_string::with_string(self.m, name.as_bytes(), |s| self.resolve(|out| GameFunction::at(points::CULTURAL_NAME).call(self.m, [out, s, p])))
    }
    fn papal(&self) -> Result<Option<ProvinceId>> {
        let m = self.m;
        let religions = functions::RELIGION_TABLE.call(m, [])?;
        let buckets = m.u32(religions + 4)?;
        if buckets == 0 {
            return Ok(None);
        }
        let hash = b"catholic".iter().fold(0u32, |v, &c| v.wrapping_add(c as u32).wrapping_mul(61));
        let mut node = m.ptr(m.ptr(religions + 8)? + 8 * (hash % buckets) as usize)?;
        for _ in 0..containers::MOST {
            if node == 0 {
                break;
            }
            let religion = m.ptr(node)?;
            if game_string::read(m, religion + 0x90)? == b"catholic" {
                let papacy = m.ptr(religion + 0x578)?;
                if papacy == 0 {
                    break;
                }
                let world = self.ctx.world.addr();
                let holder = m.ptr(papacy + 0x60)?;
                let record = if holder != 0 && m.call(m.vslot(holder, 0x40)?, &[holder])? as u8 != 0 {
                    let index = m.u32(holder + 0x70)?.checked_sub(1).ok_or("invalid papal record")?;
                    m.ptr(m.ptr(world + 0x25a8)? + 0x30)? + index as usize * 0x50
                } else {
                    m.ptr(m.at(points::EMPTY_RECORD))?
                };
                let days = |date| -> Result<i64> {
                    Ok(GameFunction::at(functions::DATE_YEAR_FN).call(m, [date])? as i32 as i64 * 365
                        + GameFunction::at(functions::DATE_DAY_OF_YEAR_FN).call(m, [date])? as i32 as i64)
                };
                if days(world + 0x1dd0)? - days(m.ptr(record + 0x40)? + 0xf0)? < 30 {
                    let c = self.country(Tag(m.u64(papacy + 0x58)?));
                    if c != 0 {
                        return Ok(ProvinceId::new(m.u32(c + 0x14b8)?));
                    }
                }
                break;
            }
            node = m.ptr(node + 8)?;
        }
        Ok(None)
    }
}
pub(in crate::drawing) fn capture(m: &Memory, ctx: &game::World, publication: &Publication, places: &mut PlacePass) -> Result<Arc<PublishedScene>> {
    let world = ctx.world.addr();
    let idler = m.ptr(world + 0x1e00)?;
    let map = m.ptr(m.ptr(idler + 0x330)? + 0x360)?;
    let count = m.u32(map + MARKER_COUNT)? as usize;
    let provinces = game::province_array(m, ctx.world).map_err(|e| format!("{e:?}"))?;
    if count > containers::MOST || count > provinces.count {
        return Err("invalid scene province count".into());
    }
    let root = publication.root();
    let mut cache = CACHE.lock().unwrap();
    if cache.lifetime != Some(root.into()) {
        let marker_resets = if cache.resets_incarnation == Some(root.incarnation) { std::mem::take(&mut cache.marker_resets) } else { Default::default() };
        *cache = Cache { lifetime: Some(root.into()), resets_incarnation: Some(root.incarnation), marker_resets, ..Default::default() };
    }
    cache.cities.resize_with(count, || None);
    let western =
        game_string::with_string(m, b"westerngfx", |s| GameFunction::at(points::FIND_CULTURE).call(m, [GameFunction::at(points::CULTURES).call(m, [])?, s]))?;
    let src = Source { m, ctx, map, data: m.ptr(map + 0x30)?, viewer: root.viewer.seen_as(), provinces: provinces.first, count, western };
    let mut scene = PublishedScene {
        icons: Default::default(),
        in_game_world: m.u8(world + 0x7484)? != 0,
        rnw_generating: m.u8(world + 0x7485)? != 0,
        map_mode: m.i32(idler + 0x2c)?,
        speed: publication.time().speed,
        trade_nodes_enabled: m.u8(m.at(points::TRADE_NODES))? != 0,
        papal_smoke_province: src.papal()?,
        flag: src.named("flag")?,
        provinces: Vec::with_capacity(count),
        envoys: vec![],
        routes: vec![],
    };
    scene.provinces.resize_with(count, Default::default);
    if scene.rnw_generating {
        return Ok(Arc::new(scene));
    }
    let revision = super::super::canals::current_revision();
    let mut caravans = HashMap::new();
    let markers = m.ptr(map + MARKERS)?;
    scene.icons.geometry.resize(count, Default::default());
    for i in 1..count {
        let id = ProvinceId::new(i as u32).unwrap();
        let p = src.provinces + i * Province::SIZE;
        if m.u32(p + 0x20)? != i as u32 {
            continue;
        }
        let marker = markers + i * MARKER_SIZE;
        let shape = m.ptr(p + 0x28)?;
        if shape == 0 {
            continue;
        }
        scene.icons.geometry[i] = crate::drawing::icons::province::Province::from_shape(m, shape, marker)?;
        let terrain = m.u8(shape + 0x228)?;
        let discovered = src.discovered(p)?;
        let fog_flag = m.u8(p + 0x959)? & 32 != 0;
        let fog = fog_flag && terrain & 4 != 0;
        let land = terrain & 8 != 0;
        let tag = Tag(m.u64(p + 0x468)?);
        let c = src.country(tag);
        let owner = (c != 0).then_some(tag);
        let gfx = if c != 0 { m.ptr(c + 0x1890)? } else { 0 };
        let seen = scene.in_game_world && discovered;
        let visible = seen && !fog;
        let mut value = PublishedProvinceScene {
            discovered,
            fog_flag,
            under_fog: fog,
            land,
            owner,
            flag_owner: owner.filter(|_| seen),
            port_blockade: visible && scene.map_mode != 0x25 && m.u8(p + 0x958)? & 64 != 0,
            capital_indicator: seen && c != 0 && m.u32(c + 0x14b8)? == id.get(),
            caravan: travel::models(m, &mut caravans, gfx, false)?,
            ..Default::default()
        };
        let bits = m.u32(marker)?;
        if bits & 2 != 0 && scene.map_mode != 4 && (!scene.in_game_world || discovered) && c != 0 {
            let cot = m.ptr(p + 0x960)?;
            let kind = if cot == 0 { 0 } else { m.ptr(cot + 8)? };
            if gfx != 0 {
                value.port_desc = src.resolve(|out| GameFunction::at(points::PORT_NAME).call(m, [out, p]))?;
                if m.i32(shape + 0x1a0)? != 0 {
                    let suffix = if kind == 0 { "_port".into() } else { format!("_trade_node_port_0{}", m.i32(kind + 0x14)?) };
                    value.tradepost_desc = src.cultural(p, &suffix)?;
                    if value.tradepost_desc.is_none() {
                        value.tradepost_desc = src.named(&format!("westerngfx{suffix}"))?;
                    }
                }
            }
            let siege = m.ptr(p + 0x388)?;
            let horde = m.ptr(c + 0x9a78)?;
            let mut raw = m.i32(p + 0x42c)?;
            value.smoke = Smoke {
                white: scene.papal_smoke_province == Some(id),
                siege: if siege == 0 || fog && !scene.in_game_world {
                    0
                } else if m.i32(siege + 0x60)? > 0 {
                    5
                } else {
                    let n = GameFunction::at(points::SIEGE_STRENGTH).call(m, [siege])? as i32;
                    ((m.i32(p + 0x404)?.checked_div(n).unwrap_or(-1) as f32 / 1000. * 4.) as i32).clamp(1, 4) as u8
                },
                devastation: if horde == 0 || m.i32(horde + 0x18)? != 0 {
                    Address::new(GameFunction::at(points::DEVASTATION_SMOKE).call(m, [std::ptr::from_mut(&mut raw) as usize])?)
                } else {
                    None
                },
            };
            if land && m.i32(shape + 0x15c)? != 0 && m.i32(shape + 0x160)? != 0 {
                let city = city::City { src: &src, p, marker, id };
                let signature = city.signature(tag, c, kind, fog, scene.in_game_world)?;
                value.city_entities = city::cached(&mut cache.cities[i], signature, revision, |sig| city.build(sig))?;
            }
        }
        if seen {
            let node = m.ptr(p + 0xe8)?;
            if node != 0 && land && bits & (1 << 27) != 0 {
                let power = m.i32(node + 0xe4)? as i64;
                if power > 0 {
                    value.coin_count = ((m.i32(p + 0x890)? as i64 * 1000 / power) * 5 / 1000).clamp(0, 175) as u8;
                }
            }
            let valid = |n| -> Result<bool> { Ok(n != 0 && m.call(m.vslot(n, 0x40)?, &[n])? as u8 != 0) };
            if scene.trade_nodes_enabled && valid(node)? {
                let active = m.ptr(node + 0xa8)?;
                if valid(active)? && m.u32(active + 0xdc)? == id.get() {
                    value.trade_node_desc = src.named(if land { "tradenode_terrain" } else { "tradenode" })?;
                }
            }
        }
        if scene.map_mode != 0x25 {
            value.units = units::select(&src, p, visible, places, &mut scene.icons)?;
        }
        scene.provinces[i] = value;
    }
    scene.routes = travel::routes(&src, scene.map_mode, &mut cache.routes)?;
    map_icons::capture(&src, &mut scene)?;
    scene.envoys = travel::envoys(&src, publication, &mut cache)?;
    // 0x10a7b20 drains the graphical map's pending province IDs before
    // placement. The world owner consumes the vector, the GUI owns the pools.
    let pending = map + points::PENDING_MARKERS;
    let start = m.ptr(pending)?;
    let count = containers::span(start, m.ptr(pending + 8)?, 4, containers::MOST)?;
    if count != 0 {
        let ids = (0..count).map(|i| m.u32(start + 4 * i)).collect::<Result<Vec<_>>>()?;
        m.write(pending + 8, &start.to_le_bytes())?;
        let resets = Arc::make_mut(&mut cache.marker_resets);
        for id in ids {
            resets.push(ProvinceId::new(id).filter(|id| (id.get() as usize) < src.count));
        }
    }
    scene.icons.resets = cache.marker_resets.clone();
    Ok(Arc::new(scene))
}

#[test]
fn capture_owns_fog_discovery_and_blockade_across_changes_to_the_province() {
    use crate::drawing::publication::PublicationSeq;
    use eu4_harmony_core_base::called_by_game;
    use eu4_harmony_core_native::{
        objects::campaign::globals,
        test_image::{Image, Object},
    };
    use game::{player::Player, CountryTable, NativeWorld};
    #[called_by_game]
    extern "C" fn empty() -> usize {
        0
    }
    #[called_by_game]
    extern "C" fn religions() -> usize {
        static TABLE: [u64; 2] = [0; 2];
        TABLE.as_ptr() as usize
    }
    #[called_by_game]
    extern "C" fn valid_node(_: usize) -> usize {
        1
    }
    #[called_by_game]
    extern "C" fn lookup_entity(_: usize, _: usize) -> usize {
        0x5000
    }
    let _lock = panels::test_publication_lock();
    let image = Image::new();
    let active_node = Object::new(0x100).points_to(0, Object::new(0x48).u64(0x40, valid_node as *const () as usize as u64)).u32(0xdc, 2);
    let trade_node =
        Object::new(0x100).points_to(0, Object::new(0x48).u64(0x40, valid_node as *const () as usize as u64)).u64(0xa8, active_node.at() as u64).i32(0xe4, 100);
    let land_shape = Object::new(0x230).i32(0x15c, 10).i32(0x160, 10).u8(0x228, 12);
    let sea_shape = Object::new(0x230).u8(0x228, 4);
    let provinces = Object::new(3 * Province::SIZE)
        .u32(Province::SIZE + 0x20, 1)
        .u64(Province::SIZE + 0x28, land_shape.at() as u64)
        .u64(Province::SIZE + 0xe8, trade_node.at() as u64)
        .i32(Province::SIZE + 0x890, 40)
        .u8(Province::SIZE + 0x958, 64)
        .u32(2 * Province::SIZE + 0x20, 2)
        .u64(2 * Province::SIZE + 0x28, sea_shape.at() as u64)
        .u64(2 * Province::SIZE + 0xe8, trade_node.at() as u64);
    let map = Object::new(0x710).u64(0x6f0, provinces.at() as u64).u64(0x6f8, (provinces.at() + 3 * Province::SIZE) as u64);
    let markers = Object::new(MARKER_SIZE * 3).u32(MARKER_SIZE, 1 << 27);
    let graphics = Object::new(0x500).u64(0x30, map.at() as u64).u32(MARKER_COUNT, 3).u64(MARKERS, markers.at() as u64);
    let idler = Object::new(0x338).points_to(0x330, Object::new(0x368).u64(0x360, graphics.at() as u64));
    let world = Object::new(0x7500).u8(0x7484, 1).u64(0x1ca8, provinces.at() as u64).u64(0x1e00, idler.at() as u64);
    let ctx = game::World {
        world: NativeWorld::from_addr(world.at()).unwrap(),
        countries: CountryTable::from_addr(world.at()).unwrap(),
        date: 0,
        player: Player::Observes { own: Tag(0), in_view: None },
    };
    image
        .u64(globals::MAP, map.at() as u64)
        .u64(meshes::MANAGER, 0)
        .i32(points::TRADE_NODES, 1)
        .function(functions::RELIGION_TABLE.rva(), religions as *const ())
        .function(crate::drawing::ambient::LOOKUP.rva(), lookup_entity as *const ());
    for rva in [points::CULTURES, points::FIND_CULTURE, points::LAND_CARAVAN, points::NAVAL_CARAVAN] {
        image.function(rva, empty as *const ());
    }
    let publication = Publication::new_placeholder(test_root(), PublicationSeq::new(1));
    let read = || capture(image.memory(), &ctx, &publication, &mut PlacePass::default()).unwrap();
    let pending = [1u32];
    let start = pending.as_ptr() as usize;
    graphics.set(points::PENDING_MARKERS, &start.to_le_bytes());
    graphics.set(points::PENDING_MARKERS + 8, &(start + 4).to_le_bytes());
    let a = read();
    assert_eq!(a.icons.resets.since(ProvinceId::new(1).unwrap(), 0), Some(1));
    assert_eq!(image.memory().ptr(graphics.at() + points::PENDING_MARKERS + 8).unwrap(), start);
    provinces.set(Province::SIZE + 0x959, &[32]);
    provinces.set(2 * Province::SIZE + 0x959, &[32]);
    let b = read();
    assert!(Arc::ptr_eq(&a.icons.resets, &b.icons.resets));
    assert!(a.provinces[1].port_blockade && a.provinces[1].discovered);
    assert_eq!(a.provinces[1].coin_count, 2);
    assert_eq!(a.provinces[2].trade_node_desc, Address::new(0x5000));
    assert!(!a.provinces[1].under_fog && !a.provinces[2].under_fog);
    assert!(b.provinces[1].under_fog && !b.provinces[1].port_blockade);
    assert_eq!(b.provinces[1].coin_count, 2);
    assert!(b.provinces[2].under_fog);
    assert_eq!(b.provinces[2].trade_node_desc, Address::new(0x5000));
    super::reset();
}
