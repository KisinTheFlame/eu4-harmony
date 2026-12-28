use super::*;
use crate::conditions::{self, Scope};
use crate::economy::{
    localized as loc,
    Value::{Integer, Text},
};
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
pub(super) const FREE: GameFunction<3> = GameFunction::at(0x959d30);
const COST: GameFunction<4> = GameFunction::at(0x95a000);
const POWER: GameFunction<2> = GameFunction::at(0xa49170);
const POWER_ICON: GameFunction<2> = GameFunction::at(0xa49280);
pub(in crate::domain) const MONTHLY: GameFunction<3> = GameFunction::at(0x14be9f0);
const USED: GameFunction<10> = GameFunction::at(0xfd0430);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1062e9d, "48 8b 99 e8 00 00 00 48 8b d3 48 8b 89 e0 00 00 00 e8 1d 3a 19 ff 48 3b c3", "Ignored decision keys").uses(&[IGNORED, END]),
        Point::keep(0x1063777, "c7 47 44 56 2f 00 00 48 c7 47 48 ff ff 00 00 48 8d 0d 9b 0d bf 00 48 89 0f 48 89 47 50", "Toggle a decision notification"),
        Point::keep(0xfcb238, "8b 82 fc 20 00 00 89 86 70 01 00 00 89 86 74 01 00 00", "Seed the decision page scope").uses(&[SEED]),
        Point::keep(MAXIMUM, "48 89 5c 24 20 55 56 57 41 56 41 57", "Maximum policies by category"),
        Point::keep(FREE, "48 89 5c 24 20 55 56 57 41 56 41 57", "Free policies by category"),
        Point::keep(COST, "48 89 5c 24 08 48 89 74 24 10 57 48 81 ec c0 00", "Monthly policy cost"),
        Point::keep(POWER, "40 53 48 83 ec 20 48 c7 01 00 00 00 00 48 8b d9", "Policy power category key"),
        Point::keep(POWER_ICON, "48 89 5c 24 10 48 89 7c 24 18 48 89 4c 24 08 55", "Policy power icon"),
        Point::keep(MONTHLY, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24", "Colored monthly policy cost"),
        Point::keep(USED, "48 89 5c 24 10 48 89 6c 24 18 48 89 4c 24 08 57", "Used policy slots and monthly maintenance"),
    ]
}
struct National {
    binding: decisions::Binding,
    rows: Box<[decisions::Row]>,
}

#[derive(Default)]
struct ListIdentity {
    names: std::hash::DefaultHasher,
    counts: [usize; 4],
}

impl ListIdentity {
    fn record(&mut self, name: &[u8], major: bool, allowed: bool) {
        use std::hash::Hash;
        name.hash(&mut self.names);
        self.counts[2 * usize::from(major) + usize::from(allowed)] += 1;
    }

    fn finish(mut self) -> u64 {
        use std::hash::{Hash, Hasher};
        self.counts.hash(&mut self.names);
        self.names.finish()
    }
}

fn national(m: &Memory, ctx: &Ctx, previous: Option<decisions::Binding>) -> GResult<National> {
    let db = m.ptr(m.at(DECISIONS))?;
    if db == 0 {
        return Ok(National { binding: Default::default(), rows: Box::default() });
    }
    let seed = DecisionSeed(m.i32(ctx.country.addr() + SEED)?);
    let mut scope = Scope::seeded(m, ctx.player, 0, seed)?;
    let mut visible = Vec::new();
    let mut identity = ListIdentity::default();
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
        identity.record(name.as_bytes(), m.u8(d + decisions::MAJOR)? != 0, enabled);
        visible.push((i, d, name, key, enabled));
    }
    // Finish the page's potential/allow walk before running any descriptions.
    let binding = decisions::Binding::refresh(previous, identity.finish(), seed);
    let seed = binding.seed();
    let mut rows = Vec::with_capacity(visible.len());
    let mut highlights = highlights::Highlights::default();
    for (i, d, name, key, enabled) in visible {
        let mut row = decisions::row(m, d, &key, ctx, seed, &mut highlights)?;
        row.id = i as u64;
        row.muted = ignored.contains(&key);
        row.select.command = enabled.then_some(Command::Decision { name, seed });
        let written = crate::commands::write(&command, crate::commands::Block::new().tag("country", ctx.player.letters()).quoted(&field, &key));
        row.notice = Choice::new(localized(m, if row.muted { "IGNORE_DECISION_ON" } else { "IGNORE_DECISION_OFF" })?, GameText::empty(), Some(written))?;
        rows.push(row);
    }
    rows.sort_by(|a, b| {
        (a.muted, a.select.command.is_none(), !a.major, a.title.as_bytes()).cmp(&(b.muted, b.select.command.is_none(), !b.major, b.title.as_bytes()))
    });
    Ok(National { binding, rows: rows.into_boxed_slice() })
}

fn category(m: &Memory, base: usize, i: usize, active: Vec<Entry>, available: Vec<Entry>) -> GResult<Category> {
    let (max, maximum_sources) = game_string::written(m, |out| MAXIMUM.call(m, [base, i, out]))?;
    let (free, free_sources) = game_string::written(m, |out| FREE.call(m, [base, i, out]))?;
    let max = max as i32;
    let free = free as i32;
    let used = active.len() as i32;
    let cost = COST.call(m, [base, i, 0, 0])? as i32;
    let name = CString::new(game_string::written(m, |out| POWER.call(m, [out, i]))?.1).map_err(|e| e.to_string())?;
    let power = game_string::localized(m, name.as_ptr() as usize)?;
    let icon = game_string::written(m, |out| POWER_ICON.call(m, [out, i]))?.1;
    let color = if used < free { c"GREEN_TEXT" } else { c"YELLOW_TEXT" };
    let capacity = loc(m, color, [(c"NAME", Integer(max))])?;
    let colored = loc(m, color, [(c"NAME", Integer(used))])?;
    let count = text([colored.as_bytes(), b" / ", max.to_string().as_bytes()].concat())?;
    let cost_tip = Tip::new(
        trim(
            m,
            loc(
                m,
                c"ACTIVE_POLICY_COST",
                [
                    (c"TYPE", Text(&power)),
                    (c"COST", Integer(cost)),
                    (c"TYPE_ICON", Text(&icon)),
                    (c"VALUE", Integer(free)),
                    (c"MODIFIERS", Text(&free_sources)),
                ],
            )?
            .as_bytes(),
        )?,
        localized(m, "FREE_POLICIES_DESC")?,
    );
    let capacity_tip = Tip::new(
        trim(m, loc(m, c"POSSIBLE_POLICIES_TITLE", [(c"AMOUNT", Integer(max)), (c"TYPE", Text(&power)), (c"MODIFIERS", Text(&maximum_sources))])?.as_bytes())?,
        localized(m, "POSSIBLE_POLICIES_DESC")?,
    );
    // The helper borrows the power name, moves the icon and reads the two
    // numbers by address. The intervening template arguments are unused.
    let (_, delayed) = game_string::with_string(m, &power, |ability| {
        game_string::with_string(m, &icon, |symbol| {
            game_string::written(m, |out| USED.call(m, [out, 0, 0, (&raw const free) as usize, 0, ability, 0, (&raw const cost) as usize, 0, symbol]))
        })
    })?;
    let count_tip =
        Tip::new(loc(m, c"USED_POLICIES_TOOLTIP", [(c"USED", Text(colored.as_bytes())), (c"ABILITY", Text(&power)), (c"MAX", Integer(max))])?, text(delayed)?);
    Ok(Category {
        maximum: containers::bounded(max.max(0), 4096)?,
        free: free.clamp(0, max.max(0)) as usize,
        cost: text(game_string::written(m, |out| MONTHLY.call(m, [out, cost.wrapping_neg() as usize, 1]))?.1)?,
        capacity,
        count,
        cost_tip,
        capacity_tip,
        count_tip,
        active: active.into_boxed_slice(),
        available: available.into_boxed_slice(),
    })
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, previous: Option<decisions::Binding>) -> GResult<Decisions> {
    let National { binding, rows: decisions } = national(m, ctx, previous)?;
    let mut categories = Box::new(std::array::from_fn(|_| Category::default()));
    let mut slots: [Vec<Entry>; 3] = Default::default();
    let mut candidates: [Vec<Entry>; 3] = Default::default();
    let active = policies::active(m, ctx.country)?;
    let base = ctx.country.addr() + policies::ACTIVE;
    let db = policies::database(m)?;
    for (i, p) in containers::pointers(m, db + policies::POLICIES, containers::MOST)?.into_iter().enumerate() {
        let current = active.iter().position(|&a| a == p);
        if current.is_none() && !conditions::holds(m, p + policies::POTENTIAL, ctx.player, 0)? {
            continue;
        }
        let category = m.u32(p + policies::CATEGORY)? as usize;
        if category >= 3 {
            continue;
        }
        if let Some(order) = current {
            slots[category].push(policies::slot(m, ctx, p, i as u64, order)?);
        } else {
            candidates[category].push(policies::candidate(m, ctx, p, i as u64)?);
        }
    }
    for (i, c) in categories.iter_mut().enumerate() {
        slots[i].sort_by_key(|row| row.frame);
        // The picker inserts an available row at the front and a disabled one at the end.
        candidates[i].sort_by_key(|row| (row.choice.command.is_none(), if row.choice.command.is_some() { !row.id } else { row.id }));
        *c = category(m, base, i, std::mem::take(&mut slots[i]), std::mem::take(&mut candidates[i]))?;
    }
    Ok(Decisions {
        binding,
        policies: categories,
        modifiers: policies::totals::capture(m, ctx.player, &active)?,
        decisions,
        vacant: policies::vacant(m, false)?,
        vacant_free: policies::vacant(m, true)?,
        no_policy: localized(m, "NO_POLICY_AVAILABLE")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_rows_retain_the_seed_only_for_the_same_open_list() {
        let bind = |previous, key: &[u8], major, allowed, seed| {
            let mut list = ListIdentity::default();
            list.record(key, major, allowed);
            decisions::Binding::refresh(previous, list.finish(), DecisionSeed(seed))
        };
        let old = Some(bind(None, b"a", false, true, -5));
        assert_eq!(bind(old, b"a", false, true, 7).seed(), DecisionSeed(-5));
        for fresh in [bind(None, b"a", false, true, 7), bind(old, b"b", false, true, 7), bind(old, b"a", true, true, 7), bind(old, b"a", false, false, 7)] {
            assert_eq!(fresh.seed(), DecisionSeed(7));
        }
    }
}
