//! Single-player outliner data. The GUI owns visibility, category order and scroll.
//! The producer never retains a list node, construction pointer or GUI address.
use super::{alerts::AlertSlotId, bar::text, GameText, MapUnitId, MapUnitKind, ProvinceId, Tag};
use crate::{
    commands::movement,
    envoys::{self, Kind},
    Country, GResult, Province, World,
};
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{province::Building, ProvinceGeometry, RebelFaction},
    points::{GameFunction, Point},
};
use std::collections::HashSet;

const MAX_ROWS: usize = 8192;
const MAX_BYTES: usize = 2 << 20;
const MAX_ITEMS: usize = 65536;
const CATEGORY_NAME: GameFunction<2> = GameFunction::at(0x12adbc0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OutlinerCategory {
    Provinces = 1,
    Sieges,
    EnemySieges,
    Combats,
    ArmyRecruitments,
    NavyRecruitments,
    ColonistsEnroute,
    BuildingConstructions,
    MissionaryConstructions,
    CultureConstructions,
    CoreConstructions,
    DiplomacyConstructions,
    MerchantConstructions,
    NavalCombat,
    Armies,
    Navies,
    Colonies,
    DisabledAlerts = 0x13,
    AnnexIntegrate,
    RebelFactions,
    SubjectsRebelFactions,
    Estates,
    CentralizeState,
    GreatProjects,
}
use OutlinerCategory::*;
pub const CATEGORIES: [OutlinerCategory; 24] = [
    Provinces,
    Sieges,
    EnemySieges,
    Combats,
    ArmyRecruitments,
    NavyRecruitments,
    ColonistsEnroute,
    BuildingConstructions,
    MissionaryConstructions,
    CultureConstructions,
    CoreConstructions,
    DiplomacyConstructions,
    MerchantConstructions,
    NavalCombat,
    Armies,
    Navies,
    Colonies,
    DisabledAlerts,
    AnnexIntegrate,
    RebelFactions,
    SubjectsRebelFactions,
    Estates,
    CentralizeState,
    GreatProjects,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Province(ProvinceId),
    Unit(MapUnitId),
    Country(Tag),
    Alert(AlertSlotId),
    Construction { province: ProvinceId, kind: u32, start: i32, owner: Tag, building: Option<u32> },
    Envoy { province: ProvinceId, id: u32 },
    Faction { country: Tag, id: u64 },
    Estate(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutlinerRowKey {
    pub category: OutlinerCategory,
    pub target: Target,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Province(ProvinceId),
    Unit(MapUnitId),
    Diplomacy(Tag),
    Page(u8),
    Enable(AlertSlotId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    RecallMissionary,
    CancelBuilding,
    RecallMerchant,
    RecallColonist,
    CancelCulture,
    CancelCore,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: OutlinerRowKey,
    pub label: GameText,
    pub info: GameText,
    pub progress: Option<u16>,
    pub frame: u8,
    pub tooltip: GameText,
    pub left: Open,
    pub right: Option<Order>,
}
impl Row {
    fn bytes(&self) -> usize {
        size_of::<Self>() + self.label.byte_len() + self.info.byte_len() + self.tooltip.byte_len()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bucket {
    pub title: GameText,
    pub rows: Box<[Row]>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedOutliner {
    buckets: [Bucket; 24],
}
impl PublishedOutliner {
    #[cfg(feature = "testing")]
    pub fn for_test(row: Row) -> Self {
        let mut out = Self::default();
        let bucket = index(row.key.category);
        out.buckets[bucket].rows = Box::new([row]);
        out
    }

    pub fn get(&self, category: OutlinerCategory) -> &Bucket {
        &self.buckets[index(category)]
    }
    pub fn variable_bytes(&self) -> usize {
        self.buckets.iter().map(|b| b.title.byte_len() + b.rows.iter().map(Row::bytes).sum::<usize>()).sum()
    }
}
fn index(category: OutlinerCategory) -> usize {
    category as usize - 1 - usize::from(category as u8 > 0x12)
}

#[derive(Default)]
struct Capture {
    out: PublishedOutliner,
    rows: [Vec<Row>; 24],
    keys: HashSet<OutlinerRowKey>,
    bytes: usize,
}
impl Capture {
    fn push(&mut self, category: OutlinerCategory, target: Target, label: GameText, info: GameText, progress: Option<u16>, left: Open) -> GResult<()> {
        let key = OutlinerRowKey { category, target };
        if !self.keys.insert(key) {
            return Ok(());
        }
        let mut hint = self.out.get(category).title.as_bytes().to_vec();
        for field in [&label, &info] {
            if !field.as_bytes().is_empty() {
                hint.push(b'\n');
                hint.extend_from_slice(field.as_bytes());
            }
        }
        let row = Row { key, label, info, progress, frame: category as u8, tooltip: text(hint)?, left, right: key.order() };
        self.bytes += row.bytes();
        if self.keys.len() > MAX_ROWS || self.bytes > MAX_BYTES {
            return Err("outliner publication exceeds its limit".to_string().into());
        }
        self.rows[index(category)].push(row);
        Ok(())
    }

    fn place(&mut self, m: &Memory, p: Province, category: OutlinerCategory) -> GResult<()> {
        let Some(id) = province_id(m, p)? else { return Ok(()) };
        let (info, progress) = match category {
            Colonies => {
                let size = p.colony_size(m)? / 1000;
                (number(size)?, Some(size.clamp(0, 1000) as u16))
            }
            _ => (GameText::empty(), None),
        };
        self.push(category, Target::Province(id), name(m, p)?, info, progress, Open::Province(id))
    }

    fn constructions(&mut self, m: &Memory, p: Province, actor: Tag, controlled: bool) -> GResult<()> {
        let Some(province) = province_id(m, p)? else { return Ok(()) };
        let owned = p.owner(m)? == actor;
        let mut military = false;
        for c in p.constructions().read(m, 4096)? {
            let kind = c.kind(m)?;
            let category = if kind == 0x28c9 {
                if Tag(c.makes(m)? as u64) != actor {
                    continue;
                }
                MissionaryConstructions
            } else {
                match kind {
                    0x28c8 if controlled && !military && c.country(m)? == actor => {
                        military = true;
                        let definition = c.makes(m)?;
                        if definition == 0 {
                            continue;
                        }
                        if m.u32(definition + 0x10)? <= 2 {
                            ArmyRecruitments
                        } else {
                            NavyRecruitments
                        }
                    }
                    0x28c7 if controlled && c.builder(m)? == actor => BuildingConstructions,
                    0x2dfe if owned => CultureConstructions,
                    0x2dfd if owned => CoreConstructions,
                    0x3be8 if owned => CentralizeState,
                    0x2fa2 if owned && c.builder(m)? == actor => GreatProjects,
                    _ => continue,
                }
            };
            let building = if category == BuildingConstructions {
                let definition = c.makes(m)?;
                if definition == 0 {
                    continue;
                }
                Some(m.u32(definition + Building::INDEX)?)
            } else {
                None
            };
            let target = Target::Construction { province, kind, start: c.start(m)?, owner: p.owner(m)?, building };
            let progress = c.progress(m)?.clamp(0, 1000) as u16;
            self.push(category, target, name(m, p)?, percent(i32::from(progress) * 100)?, Some(progress), Open::Province(province))?;
        }
        Ok(())
    }

    fn factions(&mut self, m: &Memory, c: Country, category: OutlinerCategory) -> GResult<()> {
        let country = c.tag(m)?;
        for f in c.rebel_factions().read(m, MAX_ITEMS)? {
            let value = f.progress(m)?;
            if value <= 0 {
                continue;
            }
            self.push(
                category,
                Target::Faction { country, id: f.id(m)? },
                text(game_string::read(m, f.addr() + RebelFaction::NAME)?)?,
                percent(value)?,
                Some((value / 100).clamp(0, 1000) as u16),
                Open::Page(1),
            )?;
        }
        Ok(())
    }

    fn annexations(&mut self, m: &Memory, c: Country) -> GResult<()> {
        for entry in containers::entries(m, c.addr() + 0x1510, 0x48, MAX_ITEMS)? {
            let relation = m.ptr(entry)?;
            let tag = Tag(m.ptr(entry + 0x10)? as u64);
            if relation == 0 || !tag.normal() {
                continue;
            }
            let data = m.ptr(relation + 0x200)?;
            for n in 0..containers::bounded(m.i32(relation + 0x20c)?, MAX_ITEMS)? {
                let record = data + n * 16;
                if m.i32(record)? != i32::from(tag.index()) {
                    continue;
                }
                let job = m.ptr(record + 8)?;
                if job != 0 && m.call(m.vslot(job, 0x48)?, &[job])? as u32 == 0x2dd5 {
                    self.push(AnnexIntegrate, Target::Country(tag), text(tag.letters().to_vec())?, GameText::empty(), None, Open::Diplomacy(tag))?;
                }
                break;
            }
        }
        Ok(())
    }
}

fn number(value: impl ToString) -> GResult<GameText> {
    text(value.to_string().into_bytes())
}
fn percent(milli: i32) -> GResult<GameText> {
    number(format!("{}%", milli / 1000))
}
fn province_id(m: &Memory, p: Province) -> GResult<Option<ProvinceId>> {
    Ok(ProvinceId::new(p.id(m)? as u32))
}
fn name(m: &Memory, p: Province) -> GResult<GameText> {
    match p.geometry(m)? {
        Some(g) => text(game_string::read(m, g.addr() + ProvinceGeometry::NAME)?),
        None => number(p.id(m)?),
    }
}
fn owned(m: &Memory, c: Country, map: crate::ProvinceArray) -> GResult<Vec<Province>> {
    let data = c.owned(m)?;
    let n = containers::bounded(c.owned_count(m)?, MAX_ITEMS)?;
    let mut rows = Vec::with_capacity(n);
    for i in 0..n {
        if let Some(p) = map.get(m.u32(data + i * 4)? as usize) {
            rows.push(p);
        }
    }
    Ok(rows)
}

fn assignments(m: &Memory, c: Country, cap: &mut Capture) -> GResult<()> {
    let traveling = containers::items(m, c.addr() + 0x110, MAX_ITEMS)?;
    for (kind, category) in [(Kind::Diplomat, DiplomacyConstructions), (Kind::Merchant, MerchantConstructions), (Kind::Colonist, ColonistsEnroute)] {
        for envoy in envoys::published_entries(m, c, kind)? {
            if m.call(m.vslot(envoy, 0x40)?, &[envoy])? as u8 == 0 {
                continue;
            }
            let mission = m.ptr(envoy + 0x10)?;
            if mission == 0 || (category == ColonistsEnroute && !traveling.contains(&mission)) {
                continue;
            }
            let Some(p) = Province::from_addr(m.ptr(mission + 0x38)?) else {
                continue;
            };
            let Some(province) = province_id(m, p)? else {
                continue;
            };
            let target = Target::Envoy { province, id: m.u32(envoy + 0x44)? };
            let left = if category == DiplomacyConstructions && p.owner(m)?.normal() { Open::Diplomacy(p.owner(m)?) } else { Open::Province(province) };
            cap.push(category, target, name(m, p)?, GameText::empty(), None, left)?;
        }
    }
    Ok(())
}

pub fn evaluate(m: &Memory, ctx: &World, actor: Tag, disabled: &[(AlertSlotId, GameText)]) -> GResult<PublishedOutliner> {
    let c = crate::country(m, ctx, actor)?;
    let map = crate::province_array(m, ctx.world)?;
    let mut cap = Capture::default();
    for b in CATEGORIES {
        let (_, bytes) = game_string::written(m, |out| CATEGORY_NAME.call(m, [out, b as usize]))?;
        cap.bytes += bytes.len();
        cap.out.buckets[index(b)].title = text(bytes)?;
    }
    let mut seen = HashSet::new();
    for node in containers::nodes(m, c.addr() + 0x1348, MAX_ITEMS)? {
        let Some(p) = map.get(node.item as u32 as usize) else {
            continue;
        };
        cap.place(m, p, Provinces)?;
        if p.active_siege(m)? != 0 {
            cap.place(m, p, EnemySieges)?;
        }
        if !p.is_city(m)? && p.colony_size(m)? > 0 {
            cap.place(m, p, Colonies)?;
        }
        seen.insert(p.addr());
        cap.constructions(m, p, actor, true)?;
    }
    for p in owned(m, c, map)? {
        if seen.insert(p.addr()) {
            cap.constructions(m, p, actor, false)?;
        }
    }
    for unit in c.units().read(m, MAX_ITEMS)? {
        let Some(id) = movement::identity(m, unit)? else {
            continue;
        };
        let army = id.kind == MapUnitKind::Army;
        let count = unit.regiments().len(m, MAX_ITEMS)?;
        cap.push(
            if army { Armies } else { Navies },
            Target::Unit(id),
            text(game_string::read(m, unit.addr() + 0x148)?)?,
            number(count)?,
            None,
            Open::Unit(id),
        )?;
        if unit.battle(m)?.is_some() {
            if let Some(p) = unit.location(m)? {
                cap.place(m, p, if army { Combats } else { NavalCombat })?;
            }
        }
        let siege = unit.siege(m)?;
        if siege != 0 {
            if let Some(p) = Province::from_addr(m.ptr(siege + 0x30)?) {
                cap.place(m, p, Sieges)?;
            }
        }
    }
    assignments(m, c, &mut cap)?;
    cap.annexations(m, c)?;
    cap.factions(m, c, RebelFactions)?;
    for tag in c.subjects().read(m, MAX_ITEMS)? {
        if !tag.normal() {
            continue;
        }
        let subject = crate::country(m, ctx, tag)?;
        cap.factions(m, subject, SubjectsRebelFactions)?;
        for p in owned(m, subject, map)? {
            if seen.insert(p.addr()) {
                cap.constructions(m, p, actor, false)?;
            }
        }
    }
    for (ordinal, estate) in c.estates().read(m, 4096)?.into_iter().enumerate() {
        let def = estate.estate(m)?;
        if def == 0 {
            continue;
        }
        let key = game_string::text_address(m, def + 0x10)?;
        let loyalty = estate.loyalty(m)?;
        cap.push(
            Estates,
            Target::Estate(ordinal as u32),
            text(game_string::localized(m, key)?)?,
            percent(loyalty)?,
            Some((loyalty / 100).clamp(0, 1000) as u16),
            Open::Page(13),
        )?;
    }
    for (slot, label) in disabled {
        cap.push(DisabledAlerts, Target::Alert(*slot), label.clone(), GameText::empty(), None, Open::Enable(*slot))?;
    }
    for ((bucket, mut rows), category) in cap.out.buckets.iter_mut().zip(cap.rows).zip(CATEGORIES) {
        sort_rows(category, &mut rows);
        bucket.rows = rows.into_boxed_slice();
    }
    Ok(cap.out)
}

// 0x1299820 orders recruitment by increasing progress and units by
// decreasing strength. Other categories compare the display name.
fn sort_rows(category: OutlinerCategory, rows: &mut [Row]) {
    match category {
        ArmyRecruitments | NavyRecruitments => rows.sort_by_key(|r| r.progress),
        Armies | Navies => {
            rows.sort_by_key(|r| std::cmp::Reverse(std::str::from_utf8(r.info.as_bytes()).ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or_default()))
        }
        _ => rows.sort_by(|a, b| a.label.as_bytes().iter().map(u8::to_ascii_lowercase).cmp(b.label.as_bytes().iter().map(u8::to_ascii_lowercase))),
    }
}

impl OutlinerRowKey {
    fn order(self) -> Option<Order> {
        match (self.category, self.target) {
            (BuildingConstructions, Target::Construction { kind: 0x28c7, building: Some(_), .. }) => Some(Order::CancelBuilding),
            (MissionaryConstructions, Target::Construction { kind: 0x28c9, .. }) => Some(Order::RecallMissionary),
            (CoreConstructions, Target::Construction { kind: 0x2dfd, .. }) => Some(Order::CancelCore),
            (CultureConstructions, Target::Construction { kind: 0x2dfe, .. }) => Some(Order::CancelCulture),
            (ColonistsEnroute, Target::Envoy { .. }) => Some(Order::RecallColonist),
            (MerchantConstructions, Target::Envoy { .. }) => Some(Order::RecallMerchant),
            _ => None,
        }
    }
}

/// Recheck the actual construction or envoy on the simulation thread before
/// creating a command. Neither a row number nor a GUI pointer is an order.
pub fn written(m: &Memory, ctx: &World, actor: Tag, key: OutlinerRowKey, order: Order) -> GResult<Option<String>> {
    if key.order() != Some(order) {
        return Ok(None);
    }
    let country = crate::country(m, ctx, actor)?;
    let map = crate::province_array(m, ctx.world)?;
    let letters = actor.letters();
    if !letters.iter().all(u8::is_ascii_alphanumeric) {
        return Ok(None);
    }
    let tag = String::from_utf8_lossy(&letters);
    match key.target {
        Target::Construction { province, kind, start, owner, building } => {
            let Some(p) = map.get(province.get() as usize) else { return Ok(None) };
            if p.owner(m)? != owner || !owner.normal() || province_id(m, p)? != Some(province) {
                return Ok(None);
            }
            let location = province.get();
            for job in p.constructions().read(m, 4096)? {
                if job.kind(m)? != kind || job.start(m)? != start {
                    continue;
                }
                match order {
                    Order::CancelCore | Order::CancelCulture if owner == actor && job.country(m)? == actor => {
                        let verb = if order == Order::CancelCore { "cancel_build_core" } else { "cancel_change_culture" };
                        return Ok(Some(format!(r#"{verb}={{ country="{tag}" province={location} }}"#)));
                    }
                    Order::CancelBuilding if job.builder(m)? == actor => {
                        let definition = job.makes(m)?;
                        if definition == 0 {
                            continue;
                        }
                        let index = m.u32(definition + Building::INDEX)?;
                        if index != 0 && building == Some(index) {
                            return Ok(Some(format!(r#"cancel_building={{ country="{tag}" province={location} building={index} }}"#)));
                        }
                    }
                    Order::RecallMissionary if Tag(job.makes(m)? as u64) == actor => {
                        let letters = owner.letters();
                        if !letters.iter().all(u8::is_ascii_alphanumeric) {
                            continue;
                        }
                        let owner = String::from_utf8_lossy(&letters);
                        return Ok(Some(format!(r#"send_missionary={{ country="{owner}" owned_by="{tag}" location={location} cancel=yes }}"#)));
                    }
                    _ => {}
                }
            }
        }
        Target::Envoy { province, id } => {
            let merchant = order == Order::RecallMerchant;
            for envoy in envoys::published_entries(m, country, if merchant { Kind::Merchant } else { Kind::Colonist })? {
                if m.u32(envoy + 0x44)? != id || m.call(m.vslot(envoy, 0x40)?, &[envoy])? as u8 == 0 {
                    continue;
                }
                let job = m.ptr(envoy + 0x10)?;
                if job == 0 || (!merchant && !containers::items(m, country.addr() + 0x110, MAX_ITEMS)?.contains(&job)) {
                    continue;
                }
                let Some(p) = Province::from_addr(m.ptr(job + 0x38)?) else {
                    continue;
                };
                if province_id(m, p)? != Some(province) {
                    continue;
                }
                if merchant {
                    let node = m.ptr(job + 0x80)?;
                    if node == 0 || m.i32(job + 0x98)? == 2 {
                        continue;
                    }
                    let definition = m.ptr(node + 0xa8)?;
                    if definition == 0 || m.u32(definition + 0xdc)? != province.get() {
                        continue;
                    }
                    return Ok(Some(format!("cancel_merchant={{ node={} country=\"{tag}\" }}", province.get())));
                }
                return Ok(Some(format!("cancel_colonist={{ country=\"{tag}\" location={} }}", province.get())));
            }
        }
        _ => {}
    }
    Ok(None)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1299820, "48 89 4c 24 08 57 41 55 41 56 41 57", "Outliner row comparison"),
        Point::keep(0x12950b6, "48 8b 9b 10 01 00 00", "Traveling colonist assignments").uses(&[0x110]),
        Point::keep(0x12950d3, "4c 8b 40 38", "Colonist destination").uses(&[0x38]),
        Point::keep(0x128c583, "81 78 08 c9 28 00 00 0f 85 7c 00 00 00 48 8b 80 80 00 00 00", "Missionary sponsor").uses(&[0x28c9, 0x80]),
        Point::keep(0x12958a3, "81 78 08 c7 28 00 00 0f 85 8f 00 00 00 48 8b 80 88 00 00 00", "Building sponsor").uses(&[0x28c7, 0x88]),
        Point::keep(0x1293463, "81 7a 08 c8 28 00 00 0f 85 af 00 00 00 48 8b 42 40", "Military sponsor").uses(&[0x28c8, 0x40]),
        Point::keep(0x1296913, "81 78 08 fe 2d 00 00", "Culture conversion").uses(&[0x2dfe]),
        Point::keep(0x12970f3, "81 78 08 fd 2d 00 00", "Core construction").uses(&[0x2dfd]),
        Point::keep(0x12978d3, "81 78 08 e8 3b 00 00", "Centralize state").uses(&[0x3be8]),
        Point::keep(0x12980c3, "81 78 08 a2 2f 00 00 0f 85 8f 00 00 00 48 8b 80 88 00 00 00", "Great project sponsor").uses(&[0x2fa2, 0x88]),
        Point::keep(0x12adbc0, "40 53 48 83 ec 20 0f be c2 48 8b d9 ff c8 83 f8", "Localized outliner category name"),
        Point::keep(0x1293410, "49 8b b6 48 13 00 00", "Controlled province list").uses(&[0x1348]),
        Point::keep(0x1293494, "48 8b 8a 80 00 00 00 8b 51 10", "Recruitment unit type").uses(&[0x80, 0x10]),
        Point::keep(0x12916b3, "4d 8b 52 30", "Siege target province").uses(&[0x30]),
        Point::keep(0x128d201, "49 8b 95 10 15 00 00 49 8b 85 18 15 00 00", "Diplomatic relations").uses(&[0x1510, 0x1518]),
        Point::keep(0x128d240, "41 8b c7 48 8d 04 c0 48 8b 0c c2 48 8b 44 c2 10", "Relation and partner tag").uses(&[0x10]),
        Point::keep(0x128d255, "48 8b 91 00 02 00 00 4c 63 81 0c 02 00 00", "Diplomatic action array").uses(&[0x200, 0x20c]),
        Point::keep(0x128d2db, "ff 50 48 8b 7d 34 3d d5 2d 00 00", "Identify annexation").uses(&[0x48, 0x2dd5]),
        Point::keep(0xe0abad, "48 8d 90 48 01 00 00", "Unit display name").uses(&[0x148]),
        Point::keep(0x128c490, "48 89 5c 24 08 48 89 6c 24", "Missionary province enumeration"),
        Point::keep(0x128c350, "48 89 5c 24 18 48 89 6c 24", "Combat enumeration"),
        Point::keep(0x1290e20, "4c 89 4c 24 20 4c 89 44", "Controlled provinces"),
        Point::keep(0x12915b0, "4c 89 4c 24 20 4c 89 44", "Sieges"),
        Point::keep(0x1291d70, "4c 89 4c 24 20 4c 89 44", "Enemy sieges"),
        Point::keep(0x1292570, "4c 89 4c 24 20 4c 89 44", "Land combat"),
        Point::keep(0x1292c50, "4c 89 4c 24 20 4c 89 44", "Naval combat"),
        Point::keep(0x1293330, "48 8b c4 4c 89 48 20 4c", "Army recruitment"),
        Point::keep(0x1293d90, "48 8b c4 4c 89 48 20 4c", "Ship construction"),
        Point::keep(0x12947f0, "4c 89 4c 24 20 4c 89 44", "Colonies"),
        Point::keep(0x1294fb0, "4c 89 4c 24 20 4c 89 44", "Colonists"),
        Point::keep(0x1295780, "4c 89 4c 24 20 4c 89 44", "Buildings"),
        Point::keep(0x1296110, "4c 89 4c 24 20 4c 89 44", "Missionaries"),
        Point::keep(0x12967f0, "4c 89 4c 24 20 4c 89 44", "Culture"),
        Point::keep(0x1296fd0, "4c 89 4c 24 20 4c 89 44", "Cores"),
        Point::keep(0x12977b0, "4c 89 4c 24 20 4c 89 44", "Centralization"),
        Point::keep(0x1297f90, "4c 89 4c 24 20 4c 89 44", "Great projects"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_player_buckets_preserve_the_native_gap() {
        let ids = CATEGORIES.map(|c| c as u8);
        assert_eq!(ids.to_vec(), (1..=0x19).filter(|&id| id != 0x12).collect::<Vec<_>>());
        for (i, c) in CATEGORIES.into_iter().enumerate() {
            assert_eq!(index(c), i);
        }
    }

    #[test]
    fn cancellation_is_scoped_to_the_construction_not_just_the_province() {
        let province = ProvinceId::new(183).unwrap();
        let job = |kind, start| OutlinerRowKey {
            category: CoreConstructions,
            target: Target::Construction { province, kind, start, owner: Tag::default(), building: None },
        };
        assert_eq!(job(0x2dfd, 10).order(), Some(Order::CancelCore));
        assert_eq!(job(0x2dfe, 10).order(), None);
        assert_ne!(job(0x2dfd, 10), job(0x2dfd, 11));
    }

    #[test]
    fn duplicate_siege_sources_share_a_row_and_text_is_charged_once() {
        let mut capture = Capture::default();
        let province = ProvinceId::new(183).unwrap();
        for _ in 0..2 {
            capture.push(Sieges, Target::Province(province), text(b"Paris".to_vec()).unwrap(), number(3).unwrap(), None, Open::Province(province)).unwrap();
        }
        assert_eq!(capture.rows[index(Sieges)].len(), 1);
        assert_eq!(capture.bytes, size_of::<Row>() + 5 + 1 + 8);
        capture.out.buckets[index(Sieges)].rows = std::mem::take(&mut capture.rows[index(Sieges)]).into_boxed_slice();
        assert_eq!(capture.out.variable_bytes(), capture.bytes);
        capture.bytes = MAX_BYTES;
        assert!(capture.push(EnemySieges, Target::Province(province), GameText::empty(), GameText::empty(), None, Open::Province(province)).is_err());
    }

    #[test]
    fn names_and_recruitments_use_different_sort_keys() {
        let mut capture = Capture::default();
        for (i, label) in ["B", "a"].into_iter().enumerate() {
            let id = ProvinceId::new(1 + i as u32).unwrap();
            capture.push(ArmyRecruitments, Target::Province(id), number(label).unwrap(), GameText::empty(), Some(i as u16), Open::Province(id)).unwrap();
        }
        let rows = &mut capture.rows[index(ArmyRecruitments)];
        sort_rows(Provinces, rows);
        assert_eq!(rows[0].label.as_bytes(), b"a");
        sort_rows(ArmyRecruitments, rows);
        assert_eq!(rows[0].label.as_bytes(), b"B");
    }
}
