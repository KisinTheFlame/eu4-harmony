//! Single-player outliner data. The GUI owns visibility, category order and scroll.
//! The producer never retains a list node, construction pointer or GUI address.
pub use eu4_harmony_core_domain::outliner::{Bucket, Open, Order, OutlinerCategory, OutlinerRowKey, PublishedOutliner, Row, Target, CATEGORIES};
mod envoys;
mod forces;
mod projects;
use super::{
    alerts::{AlertSlotId, TradeNodeId},
    bar::text,
    foreign::merchants,
    CheckedCall, ConfirmPrompt, GameText, MapUnitId, MapUnitKind, ProvinceId, Tag,
};
use crate::{
    commands::movement,
    envoys::{self as pool, Kind},
    Country, GResult, Province, World,
};
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{province::Building, ProvinceGeometry},
    points::{GameFunction, Point},
};
use std::collections::{HashMap, HashSet};

const MAX_ROWS: usize = 8192;
const MAX_BYTES: usize = 2 << 20;
const MAX_ITEMS: usize = 65536;
const CATEGORY_NAME: GameFunction<2> = GameFunction::at(0x12adbc0);

use OutlinerCategory::*;

use eu4_harmony_core_domain::outliner::index;

// Occupation can split these lists, including in a subject country.
// Each job is considered by only one pass.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProvinceList {
    Controlled,
    Owned,
}

#[derive(Default)]
struct Capture {
    out: PublishedOutliner,
    rows: [Vec<Row>; 24],
    keys: HashSet<OutlinerRowKey>,
    names: HashMap<OutlinerRowKey, GameText>,
    sort_values: HashMap<OutlinerRowKey, i32>,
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
        let row = Row { key, label, info, progress, frame: 0, tooltip: text(hint)?, delayed: GameText::empty(), confirmation: None, left, right: key.order() };
        self.bytes += row.bytes();
        if self.keys.len() > MAX_ROWS || self.bytes > MAX_BYTES {
            return Err("outliner publication exceeds its limit".to_string().into());
        }
        self.rows[index(category)].push(row);
        Ok(())
    }

    fn decorate(&mut self, key: OutlinerRowKey, name: GameText, frame: u8) {
        if let Some(row) = self.rows[index(key.category)].last_mut().filter(|r| r.key == key) {
            row.frame = frame;
            self.names.insert(key, name);
        }
    }

    fn set_confirmation(&mut self, key: OutlinerRowKey, confirmation: Option<ConfirmPrompt>) -> GResult<()> {
        if let Some(row) = self.rows[index(key.category)].last_mut().filter(|r| r.key == key) {
            self.bytes -= row.bytes();
            row.confirmation = confirmation;
            self.bytes += row.bytes();
            if self.bytes > MAX_BYTES {
                return Err("outliner publication exceeds its limit".to_string().into());
            }
        }
        Ok(())
    }

    fn place(&mut self, m: &Memory, p: Province, category: OutlinerCategory) -> GResult<()> {
        let Some(id) = province_id(m, p)? else { return Ok(()) };
        let (info, progress) = match category {
            Sieges | EnemySieges => (forces::siege(m, p, category == EnemySieges)?, None),
            Colonies => {
                let size = p.colony_size(m)? / 1000;
                (number(size)?, Some(size.clamp(0, 1000) as u16))
            }
            _ => (GameText::empty(), None),
        };
        self.push(category, Target::Province(id), name(m, p)?, info, progress, Open::Province(id))
    }

    fn constructions(&mut self, m: &Memory, ctx: &World, p: Province, actor: Tag, list: ProvinceList) -> GResult<()> {
        let Some(province) = province_id(m, p)? else { return Ok(()) };
        let controlled = list == ProvinceList::Controlled;
        let owned = !controlled && p.owner(m)?.index() == actor.index();
        for c in p.constructions().read(m, 4096)? {
            let kind = c.kind(m)?;
            let category = if kind == 0x28c9 {
                if controlled || Tag(c.makes(m)? as u64).index() != actor.index() {
                    continue;
                }
                MissionaryConstructions
            } else {
                match kind {
                    0x28c8 if controlled && c.country(m)?.index() == actor.index() => {
                        let definition = c.makes(m)?;
                        if definition == 0 {
                            continue;
                        }
                        let naval = m.u32(definition + 0x10)? > 2;
                        if !naval {
                            ArmyRecruitments
                        } else {
                            NavyRecruitments
                        }
                    }
                    0x28c7 if controlled && c.builder(m)?.index() == actor.index() => BuildingConstructions,
                    0x2dfe if owned => CultureConstructions,
                    0x2dfd if owned => CoreConstructions,
                    0x3be8 if owned => CentralizeState,
                    0x2fa2 if !controlled && c.builder(m)?.index() == actor.index() => GreatProjects,
                    _ => continue,
                }
            };
            if self.rows[index(category)].last().is_some_and(|row| matches!(row.key.target, Target::Construction{province:at,..} if at==province)) {
                continue;
            }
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
            let row_key = OutlinerRowKey { category, target };
            let progress = c.progress(m)?.clamp(0, 1000) as u16;
            let name = name(m, p)?;
            let fields = projects::fields(m, p, c, category, &name, ctx.date)?;
            if matches!(category, ArmyRecruitments | NavyRecruitments) {
                self.sort_values.insert(row_key, projects::days(c.end(m)?, ctx.date));
            }
            self.push(category, target, fields.label, fields.info, Some(progress), Open::Province(province))?;
            self.decorate(row_key, name, fields.frame);
            let dialog_kind = match category {
                ArmyRecruitments => Some(0x2c82),
                NavyRecruitments => Some(0x2c81),
                MissionaryConstructions => Some(0x28c9),
                CultureConstructions => Some(0x2dfe),
                CoreConstructions => Some(0x2dfd),
                _ => None,
            };
            if let Some(dialog_kind) = dialog_kind {
                let confirm = cancel_confirmation(m, ctx, p, actor, dialog_kind)?;
                self.set_confirmation(row_key, confirm)?;
            }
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
                if job != 0 {
                    let kind = m.call(m.vslot(job, 0x48)?, &[job])? as u32;
                    if matches!(kind, 0x2dcd | 0x2dd5) {
                        self.integration(m, c.tag(m)?, job, kind)?;
                    }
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
fn owner_religion_name(m: &Memory, ctx: &World, p: Province) -> GResult<Vec<u8>> {
    let owner = p.owner(m)?;
    if !owner.normal() {
        return Ok(Vec::new());
    }
    let Ok(country) = crate::country(m, ctx, owner) else { return Ok(Vec::new()) };
    let Some(faith) = country.state_religion(m)? else { return Ok(Vec::new()) };
    Ok(game_string::read(m, faith.addr() + eu4_harmony_core_native::objects::Religion::NAME)?)
}
pub(super) fn cancel_confirmation(m: &Memory, ctx: &World, p: Province, actor: Tag, dialog_kind: u32) -> GResult<Option<ConfirmPrompt>> {
    use crate::economy::{localized, Value};
    let (title_key, desc_key) = match dialog_kind {
        0x2c82 => (c"CANCEL_ARMY_DIALOG_TITLE", c"CANCEL_ARMY_DIALOG_DESC"),
        0x2c81 => (c"CANCEL_NAVY_DIALOG_TITLE", c"CANCEL_NAVY_DIALOG_DESC"),
        0x28c6 => (c"CANCEL_COLONY_DIALOG_TITLE", c"CANCEL_COLONY_DIALOG_DESC"),
        0x38a2 => (c"CANCEL_SETTLEMENT_GROWTH_DIALOG_TITLE", c"CANCEL_SETTLEMENT_GROWTH_DIALOG_DESC"),
        0x28c9 => (c"CANCEL_MISSIONARY_DIALOG_TITLE", c"CANCEL_MISSIONARY_DIALOG_DESC"),
        0x2dfe => (c"CANCEL_CULTURE_DIALOG_TITLE", c"CANCEL_CULTURE_DIALOG_DESC"),
        0x2dfd => (c"CANCEL_CORE_DIALOG_TITLE", c"CANCEL_CORE_DIALOG_DESC"),
        _ => return Ok(None),
    };
    let mut count = 0i32;
    for job in p.constructions().read(m, 4096)? {
        let at = job.addr();
        let class = m.call(m.vslot(at, 0x70)?, &[at])? as u8;
        let kind_matches = match dialog_kind {
            0x2c82 => class == 2,
            0x2c81 => class == 3,
            _ => job.kind(m)? == dialog_kind,
        };
        if !kind_matches {
            continue;
        }
        let sponsor = if class == 5 { Tag(job.makes(m)? as u64) } else { job.country(m)? };
        if sponsor.index() == actor.index() {
            count += 1;
        }
    }
    if count <= 0 {
        return Ok(None);
    }
    let prov_name = name(m, p)?;
    let religion_name = owner_religion_name(m, ctx, p)?;
    let title = localized(m, title_key, [(c"PROV", Value::Text(prov_name.as_bytes())), (c"NUM", Value::Integer(count))])?;
    let body =
        localized(m, desc_key, [(c"PROV", Value::Text(prov_name.as_bytes())), (c"NUM", Value::Integer(count)), (c"RELIGION", Value::Text(&religion_name))])?;
    Ok(Some(ConfirmPrompt::new(title, body)))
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

pub fn evaluate(m: &Memory, ctx: &World, actor: Tag, disabled: &[(AlertSlotId, GameText)]) -> GResult<PublishedOutliner> {
    let c = crate::country(m, ctx, actor)?;
    let map = crate::province_array(m, ctx.world)?;
    let mut cap = Capture::default();
    for b in CATEGORIES {
        let (_, bytes) = game_string::written(m, |out| CATEGORY_NAME.call(m, [out, b as usize]))?;
        cap.bytes += bytes.len();
        cap.out.buckets[index(b)].title = text(bytes)?;
    }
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
        cap.constructions(m, ctx, p, actor, ProvinceList::Controlled)?;
    }
    for p in owned(m, c, map)? {
        cap.constructions(m, ctx, p, actor, ProvinceList::Owned)?;
    }
    let mut units = Vec::new();
    for unit in c.units().read(m, MAX_ITEMS)? {
        let Some(id) = movement::identity(m, unit)? else {
            continue;
        };
        let army = id.kind == MapUnitKind::Army;
        units.push((unit, id));
        if let Some(battle) = unit.battle(m)? {
            cap.combat(m, battle, actor, army)?;
        }
        if let Some(siege) = unit.siege(m)? {
            if let Some(p) = Province::from_addr(m.ptr(siege.addr() + 0x30)?) {
                cap.place(m, p, Sieges)?;
            }
        }
    }
    // 0x128cd30 collects units through 0x1290ce0 in descending address order
    // before pushing new rows, which 0x1299820's right-first tie break reverses
    // to ascending address order when two units share the same sort strength.
    units.sort_by_key(|(unit, _)| std::cmp::Reverse(unit.addr()));
    for (unit, id) in units {
        cap.unit(m, unit, id)?;
    }
    cap.assignments(m, ctx, c)?;
    cap.annexations(m, c)?;
    cap.factions(m, ctx, c, RebelFactions)?;
    for tag in c.subjects().read(m, MAX_ITEMS)? {
        if !tag.normal() {
            continue;
        }
        let subject = crate::country(m, ctx, tag)?;
        use eu4_harmony_core_native::objects::{campaign::functions::SUBJECT_TYPE, SubjectType};
        if let Some(kind) = SubjectType::from_addr(SUBJECT_TYPE.call(m, [subject.addr()])?) {
            if kind.show_revolts(m)? {
                cap.factions(m, ctx, subject, SubjectsRebelFactions)?;
            }
        }
        for node in containers::nodes(m, subject.addr() + 0x1348, MAX_ITEMS)? {
            if let Some(p) = map.get(node.item as u32 as usize) {
                cap.constructions(m, ctx, p, actor, ProvinceList::Controlled)?;
            }
        }
        for p in owned(m, subject, map)? {
            cap.constructions(m, ctx, p, actor, ProvinceList::Owned)?;
        }
    }
    for estate in c.estates().read(m, 4096)? {
        let def = estate.estate(m)?;
        if def == 0 {
            continue;
        }
        let handle = &raw const def as usize;
        let name = text(game_string::written(m, |out| ESTATE_NAME.target().call(m, [handle, out]))?.1)?;
        let values = text(game_string::written(m, |out| ESTATE_VALUES.target().call(m, [handle, out]))?.1)?;
        let loyalty = estate.loyalty(m)?;
        let index = super::governance::estates::estate_index(m, def)?;
        cap.push(Estates, Target::Estate(index as u32), values, name, Some((loyalty / 100).clamp(0, 1000) as u16), Open::Page(13))?;
    }
    for (slot, label) in disabled {
        cap.push(DisabledAlerts, Target::Alert(*slot), label.clone(), GameText::empty(), None, Open::Enable(*slot))?;
    }
    for ((bucket, mut rows), category) in cap.out.buckets.iter_mut().zip(cap.rows).zip(CATEGORIES) {
        sort_rows(category, &mut rows, &cap.names, &cap.sort_values);
        bucket.rows = rows.into_boxed_slice();
    }
    Ok(cap.out)
}

// 0x1299820 orders recruitment by increasing days remaining and units by
// decreasing strength. Other categories compare the display name.
fn sort_rows(category: OutlinerCategory, rows: &mut [Row], names: &HashMap<OutlinerRowKey, GameText>, sort_values: &HashMap<OutlinerRowKey, i32>) {
    fn name<'a>(row: &'a Row, names: &'a HashMap<OutlinerRowKey, GameText>) -> &'a [u8] {
        match row.key.category {
            Estates => &row.info,
            _ => names.get(&row.key).unwrap_or(&row.label),
        }
        .as_bytes()
    }
    // The native merge takes the right run first on ties.
    rows.reverse();
    match category {
        ArmyRecruitments | NavyRecruitments => rows.sort_by_key(|r| sort_values.get(&r.key).copied().unwrap_or_default()),
        Armies | Navies => rows.sort_by_key(|r| std::cmp::Reverse(sort_values.get(&r.key).copied().unwrap_or_default())),
        _ => {
            rows.sort_by(|a, b| name(a, names).iter().map(|&v| v.to_ascii_lowercase() as i8).cmp(name(b, names).iter().map(|&v| v.to_ascii_lowercase() as i8)))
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
            if province_id(m, p)? != Some(province) {
                return Ok(None);
            }
            let location = province.get();
            if matches!(order, Order::CancelArmyRecruitment | Order::CancelNavyRecruitment) {
                let expected_class = if order == Order::CancelArmyRecruitment { 2 } else { 3 };
                let has_queued = p.constructions().read(m, 4096)?.into_iter().any(|job| {
                    job.kind(m) == Ok(0x28c8)
                        && job.country(m).is_ok_and(|c| c.index() == actor.index())
                        && m.vslot(job.addr(), 0x70).and_then(|fn_addr| m.call(fn_addr, &[job.addr()])).is_ok_and(|v| v as u8 == expected_class)
                });
                if !has_queued {
                    return Ok(None);
                }
                let token = |n| crate::commands::type_name(m, n);
                let (Some(unit_key), Some(index_key), Some(type_key)) = (token(0x28a6), token(0x29ed), token(0xe1)) else { return Ok(None) };
                let fields = crate::commands::Block::new()
                    .tag("country", letters)
                    .word("province", location)
                    .quoted(&unit_key, "")
                    .word(&index_key, -1)
                    .word(&type_key, i32::from(expected_class));
                return Ok(Some(crate::commands::write("cancel_unit", fields)));
            }
            if p.owner(m)? != owner || !owner.normal() {
                return Ok(None);
            }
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
        Target::Diplomat { .. } => return envoys::recall(m, country, key.target, &tag),
        Target::Colonist { province, id, kind } => {
            if order != Order::RecallColonist || !matches!(kind, 0x28c6 | 0x38a2) {
                return Ok(None);
            }
            let Some(p) = map.get(province.get() as usize) else { return Ok(None) };
            if province_id(m, p)? != Some(province) {
                return Ok(None);
            }
            if let Some(id) = id {
                let mut matched = false;
                for envoy in pool::published_entries(m, country, Kind::Colonist)? {
                    if envoy == 0 || m.u32(envoy + merchants::ENVOY_ID)? != id || m.call(m.vslot(envoy, 0x40)?, &[envoy])? as u8 == 0 {
                        continue;
                    }
                    let job = m.ptr(envoy + 0x10)?;
                    if job != 0 && containers::items(m, country.addr() + 0x110, MAX_ITEMS)?.contains(&job) && Province::from_addr(m.ptr(job + 0x38)?) == Some(p)
                    {
                        matched = true;
                        break;
                    }
                }
                if !matched {
                    return Ok(None);
                }
            } else {
                let assigned = containers::items(m, country.addr() + 0x110, MAX_ITEMS)?
                    .into_iter()
                    .any(|job| job != 0 && m.ptr(job + 0x38).ok().and_then(Province::from_addr) == Some(p));
                if !assigned {
                    return Ok(None);
                }
            }
            let has_job =
                p.constructions().read(m, 4096)?.into_iter().any(|job| job.kind(m) == Ok(kind) && job.country(m).is_ok_and(|c| c.index() == actor.index()));
            if !has_job {
                return Ok(None);
            }
            if kind == 0x38a2 {
                let growth = crate::commands::type_name(m, 0x38a2).unwrap_or_else(|| "settlement_growth".to_owned());
                return Ok(Some(format!(r#"cancel_colonist={{ country="{tag}" location={} {growth}=yes }}"#, province.get())));
            }
            return Ok(Some(format!(r#"cancel_colonist={{ country="{tag}" location={} }}"#, province.get())));
        }
        Target::Envoy { province, id } => {
            if order != Order::RecallMerchant {
                return Ok(None);
            }
            for envoy in pool::published_entries(m, country, Kind::Merchant)? {
                if envoy == 0 || m.u32(envoy + merchants::ENVOY_ID)? != id || m.call(m.vslot(envoy, 0x40)?, &[envoy])? as u8 == 0 {
                    continue;
                }
                let job = m.ptr(envoy + 0x10)?;
                if job == 0 {
                    continue;
                }
                let Some(p) = Province::from_addr(m.ptr(job + 0x38)?) else {
                    continue;
                };
                if province_id(m, p)? != Some(province) {
                    continue;
                }
                if m.u8(envoy + pool::AWAY)? != 2 {
                    continue;
                }
                let node = m.ptr(job + merchants::MISSION_NODE)?;
                if node == 0 || m.i32(job + merchants::PHASE)? == merchants::RETURNING {
                    continue;
                }
                let Some(trade) = p.trade_node(m)? else {
                    continue;
                };
                let Some(definition) = trade.definition(m)? else {
                    continue;
                };
                if node != trade.addr() {
                    continue;
                }
                let location = m.u32(definition.addr() + merchants::LOCATION)?;
                if location == 0 {
                    continue;
                }
                return Ok(Some(format!("cancel_merchant={{ node={} country=\"{tag}\" }}", location)));
            }
        }
        _ => {}
    }
    Ok(None)
}

static ESTATE_NAME: CheckedCall<2> = CheckedCall::direct(0x12ba633, "e8 e8 c9 45 ff", "Outliner estate name for the current country");
static ESTATE_VALUES: CheckedCall<2> = CheckedCall::direct(0x12ba6d9, "e8 f2 c9 45 ff", "Outliner estate loyalty, influence and land share");

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        ESTATE_NAME.point(),
        ESTATE_VALUES.point(),
        Point::keep(0x1299820, "48 89 4c 24 08 57 41 55 41 56 41 57", "Outliner row comparison"),
        Point::keep(0x1290ce0, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 41 56", "Outliner unit pointer collection"),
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
        Point::keep(0x12a84e0, "66 0f 6e 41 60 0f 5b c0 c3", "Recruitment sort value in days").uses(&[0x60]),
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
    ];
    points.extend(envoys::points());
    points.extend(forces::points());
    points.extend(projects::points());
    points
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
    fn an_envoy_change_invalidates_the_previous_recall() {
        let province = ProvinceId::new(183).unwrap();
        let diplomat =
            |mission, automated| OutlinerRowKey { category: DiplomacyConstructions, target: Target::Diplomat { id: 12, province, mission, automated } };
        assert_eq!(diplomat(None, false).order(), None);
        assert_eq!(diplomat(None, true).order(), Some(Order::StopAutomation));
        assert_eq!(diplomat(Some(3), false).order(), Some(Order::RecallDiplomat));
        assert_ne!(diplomat(Some(3), false), diplomat(Some(4), false));
        let merchant = |target| OutlinerRowKey { category: MerchantConstructions, target };
        assert_eq!(merchant(Target::Available { province, id: 1 }).order(), None);
        assert_eq!(merchant(Target::Envoy { province, id: 1 }).order(), Some(Order::RecallMerchant));
        let colonist = |kind| OutlinerRowKey { category: ColonistsEnroute, target: Target::Colonist { province, id: Some(1), kind } };
        assert_eq!(colonist(0x28c6).order(), Some(Order::RecallColonist));
        assert_eq!(colonist(0x38a2).order(), Some(Order::RecallColonist));
        assert_eq!(colonist(0x3915).order(), None);
        let recruit =
            |category| OutlinerRowKey { category, target: Target::Construction { province, kind: 0x28c8, start: 5, owner: Tag::default(), building: None } };
        assert_eq!(recruit(ArmyRecruitments).order(), Some(Order::CancelArmyRecruitment));
        assert_eq!(recruit(NavyRecruitments).order(), Some(Order::CancelNavyRecruitment));
    }

    #[test]
    fn sort_envoys_by_their_names_even_during_a_mission() {
        let mut capture = Capture::default();
        let province = ProvinceId::new(183).unwrap();
        for (id, name, label) in [(1, &b"Firmin"[..], "A"), (2, b"\xc9tienne", "Z"), (3, b"Jean", "B")] {
            let category = DiplomacyConstructions;
            let target = Target::Diplomat { id, province, mission: Some(1), automated: false };
            capture.push(category, target, number(label).unwrap(), GameText::empty(), None, Open::Center(province)).unwrap();
            capture.decorate(OutlinerRowKey { category, target }, text(name.to_vec()).unwrap(), 0);
        }
        let rows = &mut capture.rows[index(DiplomacyConstructions)];
        sort_rows(DiplomacyConstructions, rows, &capture.names, &capture.sort_values);
        assert_eq!(rows.iter().map(|r| r.label.as_bytes()[0]).collect::<Vec<_>>(), b"ZAB");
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
        for (row, days) in capture.rows[index(ArmyRecruitments)].iter().zip([25, 40]) {
            capture.sort_values.insert(row.key, days);
        }
        let rows = &mut capture.rows[index(ArmyRecruitments)];
        sort_rows(Provinces, rows, &capture.names, &capture.sort_values);
        assert_eq!(rows[0].label.as_bytes(), b"a");
        sort_rows(ArmyRecruitments, rows, &capture.names, &capture.sort_values);
        assert_eq!(rows[0].label.as_bytes(), b"B");
    }

    #[test]
    fn equal_strength_units_collected_in_descending_address_order_finish_in_ascending_address_order() {
        let mut capture = Capture::default();
        let mut collected = [(0x1000usize, 1u32, "3rd Army", 12_000), (0x2000, 2, "4th Army", 12_000), (0x1800, 3, "1st Army", 20_000)];
        collected.sort_by_key(|(addr, ..)| std::cmp::Reverse(*addr));
        for (_, raw, label, strength) in collected {
            let unit = MapUnitId { kind: MapUnitKind::Army, id: raw as u64 };
            capture.push(Armies, Target::Unit(unit), number(label).unwrap(), GameText::empty(), None, Open::Unit(unit)).unwrap();
            capture.sort_values.insert(OutlinerRowKey { category: Armies, target: Target::Unit(unit) }, strength);
        }
        let rows = &mut capture.rows[index(Armies)];
        sort_rows(Armies, rows, &capture.names, &capture.sort_values);
        let labels: Vec<_> = rows.iter().map(|r| std::str::from_utf8(r.label.as_bytes()).unwrap()).collect();
        assert_eq!(labels, ["1st Army", "3rd Army", "4th Army"]);
    }
}
