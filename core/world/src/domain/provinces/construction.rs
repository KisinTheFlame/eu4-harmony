use super::*;
use eu4_harmony_core_native::objects::{Building, Construction, UnitType};
mod plots;
pub(super) use plots::buildings;
pub use plots::{Plot, PlotKind};

const QUEUE_KIND: usize = 0x70;
const COMPLETION: usize = 0xb8;
const PROGRESS_TIP: usize = 0x18;
pub(super) fn points() -> Vec<Point> {
    let mut result = plots::points();
    result.extend([
        Point::keep(0x137fc4c, "48 8d 4b 10 48 8b 01 4d 8b 45 20 48 8d 55 30 ff 50 18", "Construction progress tooltip")
            .uses(&[Construction::DESCRIPTION, PROGRESS_TIP]),
        Point::keep(0x137fdea, "4c 8b 42 40", "Unit name in the construction queue").uses(&[UnitType::DISPLAY_NAME]),
        Point::keep(0x1370189, "ff 50 70", "Queued unit kind").uses(&[QUEUE_KIND]),
        Point::keep(0x137073e, "4c 8b 81 b8 00 00 00", "construction progress").uses(&[COMPLETION]),
        Point::keep(0x270d84, "ba a6 28 00 00", "recruitment unit type key"),
        Point::keep(0x270daf, "ba ed 29 00 00", "recruitment index key"),
        Point::keep(0x270df9, "ba e1 00 00 00", "recruitment kind key"),
        Point::keep(0x1378534, "c6 40 68 0c", "cancel first recruitment"),
    ]);
    result
}

fn progress_tip(m: &Memory, c: Construction, p: Province) -> GResult<Tip> {
    let description = c.addr() + Construction::DESCRIPTION;
    tooltip(m, |out| m.call(m.vslot(description, PROGRESS_TIP)?, &[description, out, p.addr()]))
}
pub(in crate::domain) fn progress(m: &Memory, c: Construction) -> GResult<u8> {
    Ok(percent(completion(m, c)?))
}
pub(super) fn completion(m: &Memory, c: Construction) -> GResult<i32> {
    let mut result = 0i32;
    let returned = m.call(m.vslot(c.addr(), COMPLETION)?, &[c.addr(), &raw mut result as usize])?;
    if returned == 0 {
        return Err("missing construction progress".to_string().into());
    }
    Ok(m.i32(returned)?)
}
fn percent(progress: i32) -> u8 {
    ((progress.clamp(0, 1000) + 5) / 10) as u8
}
use crate::domain::builders::Tab;
pub struct MapConstruction {
    pub index: usize,
    pub tab: Tab,
    pub frame: i32,
    pub percent: u8,
    pub cancel: Option<Command>,
}

pub fn map_constructions(m: &Memory, p: Province, actor: Tag) -> GResult<Vec<MapConstruction>> {
    let mut items = Vec::new();
    let owner = p.owner(m)?;
    let controller = p.controller(m)?;
    let id = p.id(m)? as u32;
    let Some(province) = ProvinceId::new(id) else { return Ok(items) };
    let Some(query) = Query::selected(View::Province, p.addr()) else { return Ok(items) };
    for (index, c) in p.constructions().read(m, 4096)?.into_iter().enumerate() {
        let start = c.start(m)?;
        let own = c.country(m)? == actor;
        let (tab, frame, action, written) = match c.kind(m)? {
            0x28c8 => {
                let Some(kind) = UnitType::from_addr(c.makes(m)?) else { continue };
                let frame = kind.kind(m)? + 1;
                let key = kind.name().key(m)?;
                let cancel = if own && controller == actor && !items.iter().any(|i: &MapConstruction| matches!(i.tab, Tab::Land | Tab::Navy)) {
                    recruitment(m, actor, id, &key, 0)
                } else {
                    None
                };
                (if frame <= 3 { Tab::Land } else { Tab::Navy }, frame, Action::CancelUnit(start), cancel)
            }
            0x28c7 => {
                let Some(kind) = Building::from_addr(c.makes(m)?) else { continue };
                let action = Action::Cancel(kind.index(m)?, start);
                (Tab::Buildings, kind.index(m)? + 1, action, if c.builder(m)? == actor { details::building_order(action, actor, id) } else { None })
            }
            0x2dfd | 0x2dfe => {
                let core = c.kind(m)? == 0x2dfd;
                let verb = if core { "cancel_build_core" } else { "cancel_change_culture" };
                let cancel = (own && owner == actor).then(|| write(verb, Block::new().tag("country", actor.letters()).word("province", id)));
                if core {
                    (Tab::Cores, 1, Action::StopCore(start), cancel)
                } else {
                    (Tab::Culture, 1, Action::StopConversion(start), cancel)
                }
            }
            0x28c9 => (
                Tab::Missionaries,
                1,
                Action::Missionary,
                (c.makes(m)? as u64 == actor.0).then(|| crate::domain::internal::missionaries::written(owner, actor, id, true)),
            ),
            _ => continue,
        };
        let cancel = written.map(text).transpose()?.map(|s| Command { actor, owner, controller, province, query, action, combat: 0, order: Order::Cancel(s) });
        items.push(MapConstruction { index, tab, frame, percent: progress(m, c)?, cancel });
    }
    Ok(items)
}
pub(super) fn recruitment(m: &Memory, actor: Tag, province: u32, key: &str, index: usize) -> Option<String> {
    let token = |n| crate::commands::type_name(m, n);
    let fields = Block::new()
        .tag("country", actor.letters())
        .word("province", province)
        .quoted(&token(0x28a6)?, key)
        .word(&token(0x29ed)?, index)
        .word(&token(0xe1)?, 12);
    Some(write("cancel_unit", fields))
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let builds = p.constructions().read(m, 4096)?;
    let (mut land, mut navy) = (0, 0);
    let mut queues = [Vec::new(), Vec::new()];
    for c in &builds {
        let kind = m.call(m.vslot(c.addr(), QUEUE_KIND)?, &[c.addr()])? as u8;
        if !matches!(kind, 2 | 3) {
            continue;
        }
        if page.overview.army || page.overview.navy {
            recruit::queued(m, *c, page)?;
        }
        if c.country(m)? == page.controller {
            if kind == 2 {
                land += 1;
            } else {
                navy += 1;
            }
        }
        if page.overview.queue {
            let unit = c.makes(m)?;
            if unit == 0 {
                continue;
            }
            let (_, name) = game_string::written(m, |out| m.call(m.vslot(unit, UnitType::DISPLAY_NAME)?, &[unit, out]))?;
            for (queue, highlighted) in queues.iter_mut().zip([kind == 2, kind == 3]) {
                queue.extend(if highlighted { b"\xa7G" } else { b"\xa7g" });
                queue.extend(&name);
                queue.extend(b"\xa7!\n");
            }
        }
    }
    if page.overview.queue {
        for ((field, key), body) in
            [(Field::LandQueue, c"NO_ARMY_CONSTRUCTIONS_QUEUE"), (Field::NavalQueue, c"NO_NAVY_CONSTRUCTIONS_QUEUE")].into_iter().zip(queues)
        {
            page.explain(field, if body.is_empty() { game_string::localized(m, key.as_ptr() as usize)? } else { body })?;
        }
    }
    recruit::capture(m, ctx, p, page)?;
    page.put(Field::LandQueue, land.to_string())?;
    page.put(Field::NavalQueue, navy.to_string())?;
    if !page.overview.progress {
        return Ok(());
    }
    let overlord = crate::country(m, ctx, page.controller)?.overlord(m)?;
    for c in builds {
        let builder = c.country(m)?;
        if builder != page.controller && builder != overlord {
            continue;
        }
        let start = c.start(m)?;
        let id = page.province.get();
        let actor = page.actor;
        let own = c.country(m)? == actor;
        let (action, icon, order) = match c.kind(m)? {
            0x28c8 if page.recruitment.is_none() => {
                let Some(kind) = UnitType::from_addr(c.makes(m)?) else { continue };
                let key = kind.name().key(m)?;
                let action = Action::CancelUnit(start);
                let percent = progress(m, c)?;
                let cancel_tip = details::name(m, "CANCEL_UNIT_PRODUCTION")?;
                page.choice(action, cancel_tip.as_bytes(), if own { recruitment(m, page.actor, page.province.get(), &key, 0) } else { None })?;
                page.recruitment = Some(ProgressBar { action, percent, icon: kind.kind(m)?.saturating_add(1), tip: progress_tip(m, c, p)?, cancel_tip });
                continue;
            }
            0x2dfd | 0x2dfe => {
                let core = c.kind(m)? == 0x2dfd;
                let (action, frame, verb) =
                    if core { (Action::StopCore(start), 2, "cancel_build_core") } else { (Action::StopConversion(start), 1, "cancel_change_culture") };
                (action, frame, own.then(|| write(verb, Block::new().tag("country", actor.letters()).word("province", id))))
            }
            0x28c7 => {
                let Some(b) = Building::from_addr(c.makes(m)?) else { continue };
                let action = Action::Cancel(b.index(m)?, start);
                (action, 4, if c.builder(m)? == actor { details::building_order(action, actor, id) } else { None })
            }
            0x28c9 => (Action::Missionary, 3, None),
            _ => continue,
        };
        if page.construction.is_some() {
            continue;
        }
        let completed = completion(m, c)?;
        let percent = percent(completed);
        let cancel_tip = details::name(
            m,
            match action {
                Action::StopCore(_) => "CANCEL_CORE_PROGRESS",
                Action::StopConversion(_) => "CANCEL_CULTURE_CONVERT",
                Action::Cancel(..) => "CANCEL_BUILDING",
                _ => "CANCEL_MISSIONARY",
            },
        )?;
        if !page.choices.iter().any(|c| c.action == action) {
            let confirm = if order.is_some() && matches!(action, Action::Cancel(..)) {
                let Some(b) = Building::from_addr(c.makes(m)?) else { continue };
                Some(prompts::cancel(m, p, page, b, completed)?)
            } else {
                None
            };
            page.offer(action, cancel_tip.clone().into(), order, confirm)?;
        }
        page.construction = Some(ProgressBar { action, percent, icon, tip: progress_tip(m, c, p)?, cancel_tip });
    }
    Ok(())
}
