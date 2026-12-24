//! Split the native template click into simulation orders. Its original entry
//! point also controls the window and reads the session through the idler.
use super::*;
use crate::domain::builders::{self, Composition};
use eu4_harmony_core_native::{containers, game_heap, objects::UnitType};
static DIFFERENCE: CheckedCall<3> = CheckedCall::direct(0xd7760c, "e8 4f f9 ff ff", "Separate excess subunits and the outstanding template");
static CHECK: CheckedCall<5> = CheckedCall::direct(0xd76e31, "e8 1a e0 ff ff", "Check the outstanding template at the current province");
static SITES: CheckedCall<4> = CheckedCall::direct(0xd7792d, "e8 ae 11 00 00", "Find sites for the outstanding template");
pub(super) fn points() -> Vec<Point> {
    vec![
        DIFFERENCE.point(),
        CHECK.point(),
        SITES.point(),
        Point::keep(0xd76e45, "4c 8b 41 60", "Check whether the template exceeds force limit").uses(&[0x60]),
        Point::keep(0xd778af, "ff 50 50", "Expand the template into unit types").uses(&[0x50]),
        Point::keep(0xd7713a, "b9 48 00 00 00", "Size of the outstanding template").uses(&[0x48]),
        Point::keep(0xd779a5, "8b 51 10", "Unit type of each reinforcement").uses(&[0x10]),
        Point::keep(
            0xd77ca7,
            "c7 43 50 02 00 00 00 89 73 54 44 89 43 58 48 89 53 5c 48 89 7b 68 48 89 4b 70 8b 45 77 89 43 78",
            "Conform at the chosen recruitment site",
        )
        .uses(&[0x50, 0x54, 0x58, 0x5c, 0x68, 0x70]),
        Point::keep(0xd77e6a, "48 c7 40 50 02 00 00 00 89 50 58 48 c7 40 5c 00 00 00 00 4c 89 70 68 48 89 48 70 89 58 78", "Build an independent template")
            .uses(&[0x50, 0x58, 0x5c, 0x68, 0x70]),
    ]
}

fn difference<T>(m: &Memory, u: Unit, plan: Composition, visit: impl FnOnce(usize, &[u64]) -> GResult<T>) -> GResult<T> {
    let mut native = recruit::Template {
        class: m.at(if plan.fleet { builders::NAVY_CLASS } else { builders::ARMY_CLASS }),
        marker: 0x165,
        name: game_string::empty(),
        size: plan.provinces.into(),
        flag: plan.option.into(),
        counts: plan.counts.map(u32::from),
    };
    let mut removed = [0usize; 3];
    let delta = DIFFERENCE.target().call(m, [u.addr(), &raw mut native as usize, removed.as_mut_ptr() as usize])?;
    let result = (|| {
        let mut ids = vec![];
        for i in 0..containers::span(removed[0], removed[1], 8, MAX_ROWS)? {
            ids.push(m.u64(m.ptr(removed[0] + 8 * i)? + Regiment::ID)?);
        }
        visit(delta, &ids)
    })();
    game_heap::free_vector(m, removed)?;
    if delta != 0 {
        let name = game_string::destroy_checked(m, delta + 0x10);
        game_heap::delete(m, delta, 0x48)?;
        name?;
    }
    result
}

fn check(m: &Memory, u: Unit, delta: usize, removed: &[u64]) -> GResult<(bool, GameText)> {
    if delta == 0 {
        return Ok((
            !removed.is_empty(),
            if removed.is_empty() { text(tooltips::localized(m, c"CONFORM_TO_TEMPLATE_ALREADY_MATCHES")?)? } else { GameText::empty() },
        ));
    }
    let actor = u.owner(m)?.0 as usize;
    let location = u.location(m)?.ok_or_else(|| "missing unit location".to_owned())?.addr();
    let (allowed, mut lines) = game_string::written(m, |out| CHECK.target().call(m, [delta, actor, location, 1, out]))?;
    if m.call(m.vslot(delta, 0x60)?, &[delta, actor])? as u8 != 0 {
        lines.extend(tooltips::localized(m, c"MACRO_WILL_EXCEED_FORCE_LIMIT_WARNING")?);
    }
    Ok((allowed as u8 != 0, text(lines)?))
}

pub(in crate::domain::units) fn choices(m: &Memory, c: Country, u: Unit, id: MapUnitId, out: &mut Vec<Choice>) -> GResult<()> {
    for (index, item) in builders::local_templates(m, c)?.into_iter().enumerate() {
        let plan = item.plan;
        if plan.fleet != (id.kind == MapUnitKind::Navy) {
            continue;
        }
        let action = Action::Template { index, plan };
        let (enabled, delayed) = difference(m, u, plan, |delta, removed| check(m, u, delta, removed))?;
        let command =
            enabled.then(|| Command { created: None, action, areas: Box::default(), targets: Box::new([id]), previous: 0, written: item.name.clone() });
        out.push(Choice { action, help: item.name, delayed, active: false, enabled, command, confirm: None });
    }
    Ok(())
}

fn recruit_into<'m>(m: &'m Memory, c: Country, u: Unit, id: MapUnitId, delta: usize, orders: &mut Vec<NativeCommand<'m>>) -> GResult<()> {
    let mut models = [0usize; 3];
    let mut sites = [0usize; 3];
    let result = (|| -> GResult<()> {
        let actor = u.owner(m)?;
        let location = u.location(m)?.ok_or_else(|| "missing unit location".to_owned())?;
        m.call(m.vslot(delta, 0x50)?, &[delta, models.as_mut_ptr() as usize, actor.0 as usize])?;
        let mut cost = 0i32;
        let mut search = recruit::Search {
            country: c.addr(),
            model: 0,
            location: location.addr(),
            flags: [0, 0, 0, 0, if m.u8(delta + 0x34)? == 0 { 0 } else { 2 }, 1, 0, 0],
        };
        SITES.target().call(m, [&raw mut search as usize, delta, sites.as_mut_ptr() as usize, &raw mut cost as usize])?;
        let count = containers::span(sites[0], sites[1], 8, MAX_ROWS)?;
        if count == 0 {
            return Ok(());
        }
        let mission = if id.kind == MapUnitKind::Navy { movement::task_kind(m, u)?.unwrap_or_default() } else { 0 };
        for i in 0..containers::span(models[0], models[1], 8, MAX_ROWS)? {
            let model = UnitType::from_addr(m.ptr(models[0] + i * 8)?).ok_or_else(|| "missing template unit type".to_owned())?;
            let p = Province::from_addr(m.ptr(sites[0] + (i % count) * 8)?).ok_or_else(|| "missing recruitment site".to_owned())?;
            let kind = usize::try_from(model.kind(m)?).map_err(|e| e.to_string())?;
            if kind >= 7 {
                return Err("invalid template unit type".to_owned().into());
            }
            let name = if kind < 3 { b"conform_army" } else { b"conform_navy" };
            let written = game_string::with_string(m, name, |s| {
                let item = recruit::Template {
                    class: m.at(if kind < 3 { builders::ARMY_CLASS } else { builders::NAVY_CLASS }),
                    marker: 0x165,
                    name: [m.ptr(s)?, m.ptr(s + 8)?, m.ptr(s + 16)?, m.ptr(s + 24)?],
                    size: 1,
                    flag: 0,
                    counts: recruit::counts(kind),
                };
                recruit::conform_order(m, u, &raw const item as usize, p.id(m)?, id.id, mission)
            })?;
            orders.push(NativeCommand::from_written(m, &written).map_err(|e| format!("invalid template order {e:?}"))?);
        }
        Ok(())
    })();
    let release = game_heap::free_vector(m, models);
    game_heap::free_vector(m, sites)?;
    release?;
    result
}

impl Command {
    pub fn is_template(&self) -> bool {
        matches!(self.action, Action::Template { .. })
    }
    pub fn template_orders<'m>(&self, m: &'m Memory, ctx: &World, actor: Tag) -> Option<Vec<NativeCommand<'m>>> {
        let Action::Template { index, plan } = self.action else { return None };
        let [id] = *self.targets else { return None };
        if ctx.player.acting() != Some(actor) || plan.fleet != (id.kind == MapUnitKind::Navy) {
            return None;
        }
        let c = crate::country(m, ctx, actor).ok()?;
        let items = builders::local_templates(m, c).ok()?;
        let item = items.get(index)?;
        if item.plan != plan || item.name != self.written {
            return None;
        }
        let u = c.units().read(m, movement::MAX_UNITS).ok()?.into_iter().find(|u| movement::identity(m, *u).ok().flatten() == Some(id))?;
        if u.owner(m).ok()? != actor || u.retreating().get(m, 1).ok()? || !tooltips::conform(m, ctx, c, u, id.kind).ok()?.enabled {
            return None;
        }
        difference(m, u, plan, |delta, removed| {
            let mut orders = vec![];
            if !check(m, u, delta, removed)?.0 {
                return Ok(orders);
            }
            let count = u.regiments().len(m, MAX_ROWS)?;
            if !removed.is_empty() && removed.len() != count {
                let new = formation::create(m, u, id.kind)?;
                let order = crate::commands::type_name(m, 0x29d1).ok_or_else(|| "missing transfer order".to_owned())?;
                let field = crate::commands::type_name(m, 0x29d5).ok_or_else(|| "missing transfer list".to_owned())?;
                let list = removed.iter().map(|v| format!("{{ id={} type={} }}", (v >> 32) as i32, *v as i32)).collect::<Vec<_>>().join(" ");
                let dest = new.id.id;
                let transfer = format!("{order}={{ unit={{ id={} type={} }} {field}={{ {list} }} }}", (dest >> 32) as i32, dest as i32);
                orders.push(new.command);
                orders.push(NativeCommand::from_written(m, &transfer).map_err(|e| format!("invalid transfer {e:?}"))?);
            }
            if delta != 0 {
                if removed.len() == count {
                    let written = recruit::conform_order(m, u, delta, 0, 0, 0)?;
                    orders.push(NativeCommand::from_written(m, &written).map_err(|e| format!("invalid template order {e:?}"))?);
                } else {
                    recruit_into(m, c, u, id, delta, &mut orders)?;
                }
            }
            Ok(orders)
        })
        .ok()
    }
}
