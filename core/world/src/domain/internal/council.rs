use super::*;
use crate::conditions::{self, Scope};
use eu4_harmony_core_native::{
    containers,
    objects::{
        campaign::globals::DECISIONS,
        world::decision::{ALLOW, KEY, MOST, ORDER, POTENTIAL},
    },
    points::GameFunction,
};

const IGNORED: usize = 0xe0;
const END: usize = 0xe8;
const SEED: usize = 0x20fc;
const MAXIMUM: GameFunction<3> = GameFunction::at(0x959a80);
const FREE: GameFunction<3> = GameFunction::at(0x959d30);
const COST: GameFunction<4> = GameFunction::at(0x95a000);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1062e9d, "48 8b 99 e8 00 00 00 48 8b d3 48 8b 89 e0 00 00 00 e8 1d 3a 19 ff 48 3b c3", "Ignored decision keys").uses(&[IGNORED, END]),
        Point::keep(0x1063777, "c7 47 44 56 2f 00 00 48 c7 47 48 ff ff 00 00 48 8d 0d 9b 0d bf 00 48 89 0f 48 89 47 50", "Toggle a decision notification"),
        Point::keep(0xfcb238, "8b 82 fc 20 00 00 89 86 70 01 00 00 89 86 74 01 00 00", "Seed the decision page scope").uses(&[SEED]),
        Point::keep(MAXIMUM, "48 89 5c 24 20 55 56 57 41 56 41 57", "Maximum policies by category"),
        Point::keep(FREE, "48 89 5c 24 20 55 56 57 41 56 41 57", "Free policies by category"),
        Point::keep(COST, "48 89 5c 24 08 48 89 74 24 10 57 48 81 ec c0 00", "Monthly policy cost"),
    ]
}
fn national(m: &Memory, ctx: &Ctx, notices: &mut Vec<Choice>) -> GResult<Box<[Entry]>> {
    let db = m.ptr(m.at(DECISIONS))?;
    if db == 0 {
        return Ok(Box::default());
    }
    let seed = DecisionSeed(m.i32(ctx.country.addr() + SEED)?);
    let mut scope = Scope::seeded(m, ctx.player, 0, seed)?;
    let mut rows = Vec::new();
    let begin = m.ptr(ctx.country.addr() + IGNORED)?;
    let end = m.ptr(ctx.country.addr() + END)?;
    let mut ignored = std::collections::BTreeSet::new();
    for i in 0..containers::span(begin, end, game_string::OBJECT, MOST)? {
        ignored.insert(game_string::key(m, begin + i * game_string::OBJECT)?);
    }
    let command = crate::commands::type_name(m, 0x2f56).ok_or_else(|| "unknown decision notification command".to_owned())?;
    let field = crate::commands::type_name(m, 0x2f55).ok_or_else(|| "unknown notification field".to_owned())?;
    for (i, d) in containers::pointers(m, db + ORDER, MOST)?.into_iter().enumerate() {
        if !scope.holds(d + POTENTIAL)? {
            continue;
        }
        let name = ScriptedControlName::from_game_text(game_string::read(m, d + KEY)?);
        name.validate()?;
        let key = game_string::key(m, d + KEY)?;
        let enabled = scope.holds(d + ALLOW)?;
        let major = m.u8(d + decisions::MAJOR)? != 0;
        let choice = Choice {
            title: localized(m, &format!("{key}_title"))?,
            detail: localized(m, &format!("{key}_desc"))?,
            command: enabled.then_some(Command::Decision { name, seed }),
        };
        let muted = ignored.contains(&key);
        let written = crate::commands::write(&command, crate::commands::Block::new().tag("country", ctx.player.letters()).quoted(&field, &key));
        let notice = Choice::new(localized(m, if muted { "IGNORE_DECISION_ON" } else { "IGNORE_DECISION_OFF" })?, GameText::empty(), Some(written))?;
        let score = 100 * i32::from(enabled) + 10 * i32::from(major) - 200 * i32::from(muted);
        rows.push((score, Entry { id: i as u64, choice, frame: 1 + i32::from(major), values: Box::new([number(1 + i32::from(!muted))?]) }, notice));
    }
    rows.sort_by_key(|(score, _, _)| std::cmp::Reverse(*score));
    Ok(rows
        .into_iter()
        .map(|(_, row, notice)| {
            notices.push(notice);
            row
        })
        .collect())
}
pub(super) fn capture(m: &Memory, ctx: &Ctx) -> GResult<Decisions> {
    let mut notices = Vec::new();
    let decisions = national(m, ctx, &mut notices)?;
    let mut categories = [Category::default(), Category::default(), Category::default()];
    let mut slots: [Vec<Entry>; 3] = Default::default();
    let mut candidates: [Vec<Entry>; 3] = Default::default();
    let active = policies::active(m, ctx.country)?;
    let base = ctx.country.addr() + policies::ACTIVE;
    let db = policies::database(m)?;
    for (i, p) in containers::pointers(m, db + policies::POLICIES, containers::MOST)?.into_iter().enumerate() {
        let current = active.contains(&p);
        if !current && !conditions::holds(m, p + policies::POTENTIAL, ctx.player, 0)? {
            continue;
        }
        let category = m.u32(p + policies::CATEGORY)? as usize;
        if category >= 3 {
            continue;
        }
        let key = game_string::key(m, p + policies::KEY)?;
        let (allowed, why) = if current { (1, vec![]) } else { game_string::written(m, |out| policies::CHECK.call(m, [base, p, out]))? };
        let action = if current { "disable_unlockable" } else { "enable_unlockable" };
        let title = localized(m, &key)?;
        let detail = if why.is_empty() { localized(m, &format!("desc_{key}"))? } else { text(why)? };
        let choice = Choice::new(title, detail, (allowed as u8 != 0).then(|| policies::written(action, ctx.player, &key)))?;
        let list = if current { &mut slots } else { &mut candidates };
        list[category].push(Entry { id: i as u64, choice, frame: 1, values: Box::default() });
    }
    for (i, c) in categories.iter_mut().enumerate() {
        let max = MAXIMUM.call(m, [base, i, 0])? as i32;
        let free = FREE.call(m, [base, i, 0])? as i32;
        c.maximum = containers::bounded(max.max(0), 4096)?;
        c.free = free.clamp(0, max.max(0)) as usize;
        c.capacity = number(format!("{free}/{max}"))?;
        c.cost = number(COST.call(m, [base, i, 0, 0])? as i32)?;
        c.active = std::mem::take(&mut slots[i]).into_boxed_slice();
        c.available = std::mem::take(&mut candidates[i]).into_boxed_slice();
    }
    Ok(Decisions { policies: categories, decisions, notices: notices.into_boxed_slice() })
}
