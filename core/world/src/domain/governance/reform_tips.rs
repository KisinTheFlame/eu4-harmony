//! A reform row depends on the reform occupying this particular tier. The
//! country's stack can also contain reforms that do not occupy a tier.
use super::{government::REFORM_SPRITE, reforms as r, *};
use crate::{
    conditions::Scope,
    domain::{development, CheckedCall},
    economy::{localized, Value},
    modifiers,
};
use eu4_harmony_core_native::{
    containers,
    objects::{ModifierType, StructVec},
    points::GameFunction,
};

const NAME: GameFunction<2> = GameFunction::at(0x7a42e0);
const DESCRIPTION: GameFunction<2> = GameFunction::at(0x7a43c0);
const BENEFITS: GameFunction<3> = GameFunction::at(0x7a5520);
const OFFERED: GameFunction<2> = GameFunction::at(0x7a5880);
const AVAILABLE: GameFunction<2> = GameFunction::at(0x7a5ae0);
const ATTRIBUTE: GameFunction<2> = GameFunction::at(0x7a9080);
const CONFLICT: GameFunction<5> = GameFunction::at(0x798140);
static DEFAULT_GOVERNMENT: CheckedCall<0> = CheckedCall::direct(0x105b04f, "e8 6c c3 74 ff", "government containing the vacant reform");
static DATE: CheckedCall<3> = CheckedCall::direct(0x1057e5d, "e8 ce d9 68 ff", "format the next reform date");
pub(super) static MODIFIER_VALUE: CheckedCall<3> = CheckedCall::direct(0x1059eb8, "e8 b3 59 89 ff", "format a reform modifier by position");
const NEXT_UPGRADE: usize = 0x9a6c;
const NEXT_DATE: usize = 0x9a70;
const REFORM_MODIFIERS: usize = 0x60;
const MODIFIER_IDS: usize = 0xc8;
const VACANT: usize = 0x328;
const NON_TIER: usize = 0x58;
const LOCKED: usize = 0x5b;
const POTENTIAL_CONDITIONS: usize = 0x1b0;
const POTENTIAL_COUNT: usize = 0x1c4;
const TRIGGER_COUNT: usize = 0x23c;
const RANK_LIMIT: usize = 0x319d;
const DEFAULT_RANK_LIMIT: usize = 0x233e35c;
const MAX_PER_TIER: usize = 0x233fc34;

pub(in crate::domain) fn benefits(m: &Memory, actor: Tag, reform: usize) -> GResult<Vec<u8>> {
    let mut scope = Scope::new(m, actor, 0)?;
    Ok(game_string::written(m, |out| BENEFITS.call(m, [reform, out, scope.address()]))?.1)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(NAME, "48 89 5c 24 08 57 48 83 ec 20 48 8d 59 10 4c 8b", "localized reform name"),
        Point::keep(DESCRIPTION, "48 89 5c 24 08 48 89 7c 24 18 4c 89 74 24 20 48", "reform description"),
        Point::keep(BENEFITS, "48 89 5c 24 18 48 89 74 24 20 48 89 54 24 10 55", "reform benefits in country scope"),
        Point::keep(OFFERED, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "reform potential for the country"),
        Point::keep(AVAILABLE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 4c", "reform potential and trigger"),
        Point::keep(ATTRIBUTE, "48 89 5c 24 18 89 54 24 10 55 56 57 41 54 41 55", "reform attribute lookup"),
        Point::keep(CONFLICT, "48 89 5c 24 10 4c 89 44 24 18 55 56 57 41 54 41", "conflicting reform key"),
        DEFAULT_GOVERNMENT.point(),
        DATE.point(),
        MODIFIER_VALUE.point(),
        Point::keep(0x1057db6, "41 8b 87 6c 9a 00 00", "next reform availability").uses(&[NEXT_UPGRADE]),
        Point::keep(0x1057e4e, "49 8d 8f 70 9a 00 00", "next reform date").uses(&[NEXT_DATE]),
        Point::keep(0x1059647, "48 83 c0 60", "selected reform modifier set").uses(&[REFORM_MODIFIERS]),
        Point::keep(0x8ef654, "48 8b 89 c8 00 00 00 48 8b 86 d0 00 00 00", "modifier index vector in display order").uses(&[MODIFIER_IDS, MODIFIER_IDS + 8]),
        Point::keep(0x105b054, "48 05 28 03 00 00", "vacant reform in the default government").uses(&[VACANT]),
        Point::keep(0x7b2d99, "80 7a 58 00", "reform outside the tier sequence").uses(&[NON_TIER]),
        Point::keep(0x105b87c, "80 78 5b 00", "reform prevents a later change").uses(&[LOCKED]),
        Point::keep(0x105c376, "83 b9 c4 01 00 00 00", "reform potential condition count on change confirmation").uses(&[POTENTIAL_COUNT]),
        Point::keep(0x105c38a, "48 81 c1 b0 01 00 00", "reform potential conditions on change confirmation").uses(&[POTENTIAL_CONDITIONS]),
        Point::keep(0x105b4fd, "83 b9 3c 02 00 00 00", "reform trigger count").uses(&[TRIGGER_COUNT]),
        Point::keep(0x105b392, "ba 9d 31 00 00", "reform rank limit attribute").uses(&[RANK_LIMIT]),
        Point::keep(0x105b3ae, "8b 0d a8 2f 2e 01", "default government rank limit").uses(&[DEFAULT_RANK_LIMIT]),
        Point::keep(0x105831e, "8b 0d 10 79 2e 01", "maximum visible reforms in a tier").uses(&[MAX_PER_TIER]),
    ]
}

pub(super) fn next_upgrade(m: &Memory, country: usize) -> GResult<GameText> {
    match m.i32(country + NEXT_UPGRADE)? {
        -1 => local(m, "NO_MORE_UPGRADES"),
        0 => local(m, "ALREADY_REACHED_TOOLTIP"),
        _ => {
            let (_, date) = game_string::written(m, |out| DATE.target().call(m, [country + NEXT_DATE, out, 0]))?;
            loc(m, c"NEXT_UPGRADE_AVAILABLE", &[(c"NEXT", &date)])
        }
    }
}

pub(super) fn next_upgrade_tip(m: &Memory, country: usize) -> GResult<Tip> {
    let text = match m.i32(country + NEXT_UPGRADE)? {
        -1 => local(m, "NO_MORE_UPGRADES_TOOLTIP")?,
        0 => local(m, "ALREADY_REACHED_TOOLTIP")?,
        _ => {
            let (_, date) = game_string::written(m, |out| DATE.target().call(m, [country + NEXT_DATE, out, 0]))?;
            loc(m, c"NEXT_UPGRADE_AVAILABLE_TOOLTIP", &[(c"NEXT", &date)])?
        }
    };
    Ok(Tip::from(text))
}

// The icon vector and the parallel type indices preserve script order,
// which can differ from the order of the modifier set's active pairs.
fn selected_modifiers(m: &Memory, c: &Ctx, reform: usize) -> GResult<Box<[ReformModifier]>> {
    let set = reform + REFORM_MODIFIERS;
    let indices = containers::entries(m, set + MODIFIER_IDS, size_of::<u32>(), 256)?;
    let count = development::texture_count(m, set)?;
    let types = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "missing modifier types".to_string())?;
    let mut result = Vec::new();
    for (position, index) in indices.into_iter().take(count).enumerate() {
        let id = m.u32(index)? as usize;
        let def = types.get(m, id, 4096)?.ok_or_else(|| "invalid reform modifier".to_string())?;
        if stats::HIDDEN.call(m, [def.addr(), c.player.0 as usize])? as u8 != 0 || modifiers::value(m, set, id as i32)? == 0 {
            continue;
        }
        let texture = development::texture(m, set, position)?;
        let (_, value) = game_string::written(m, |out| MODIFIER_VALUE.target().call(m, [set, out, position]))?;
        result.push(ReformModifier { texture, value: text(value)? });
        if result.len() == 6 {
            break;
        }
    }
    Ok(result.into_boxed_slice())
}

fn name(m: &Memory, at: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| NAME.call(m, [at, out]))?.1)
}

fn rounded_cost(cost: i32) -> i32 {
    cost.wrapping_add(cost.signum() * 500) / 1000
}

struct Level {
    current: usize,
    locked: bool,
    vacant: bool,
    enact_cost: i32,
    change_cost: i32,
    progress: i32,
    kind: usize,
    stack: usize,
}

fn append(delayed: &mut Vec<u8>, line: &GameText) {
    delayed.push(b'\n');
    delayed.extend_from_slice(line.as_bytes());
}

impl Level {
    fn changing(&self) -> bool {
        self.current != 0 && !self.vacant
    }

    fn proposal(&self, m: &Memory, reform: &GameText, benefits: &[u8]) -> GResult<GameText> {
        if self.vacant {
            return loc(m, c"VACANT_REFORM_DESC", &[(c"BENEFITS", benefits)]);
        }
        // The two lookup sites pass different numeric kinds for COST.
        let (key, cost) =
            if self.changing() { (c"CHANGE_REFORM_DESC", Value::Fixed(self.change_cost)) } else { (c"ENACT_REFORM_DESC", Value::Integer(self.enact_cost)) };
        localized(m, key, [(c"REFORM", Value::Text(reform.as_bytes())), (c"COST", cost), (c"BENEFITS", Value::Text(benefits))])
    }

    fn restrictions(&self, m: &Memory, at: usize, delayed: &mut Vec<u8>) -> GResult<()> {
        // The native predicate just tests whether this same lookup returned a key.
        let (_, other) = game_string::written(m, |out| CONFLICT.call(m, [self.kind, out, at + r::REFORM_KEY, self.stack, 0]))?;
        if !other.is_empty() {
            let key = CString::new(other).map_err(|_| "invalid conflicting reform key".to_string())?;
            let other = game_string::localized(m, key.as_ptr() as usize)?;
            append(delayed, &loc(m, c"REFORM_MUTUALLY_EXCLUSIVE", &[(c"OTHER", &other)])?);
        }
        if self.changing() {
            if self.progress < self.change_cost {
                append(delayed, &localized(m, c"CHANGE_REFORM_CANT_AFFORD", [(c"COST", Value::Fixed(self.change_cost))])?);
            }
        } else if self.progress / 1000 < self.enact_cost {
            append(delayed, &local(m, "ENACT_REFORM_NOT_ENOUGH_PROGRESS")?);
        }
        Ok(())
    }

    fn tooltip(&self, m: &Memory, c: &Ctx, at: usize, reform: &GameText, available: bool, enabled: bool) -> GResult<Tip> {
        let main = loc(m, c"YELLOW_TEXT", &[(c"NAME", reform.as_bytes())])?;
        // The description already ends in a newline when the game found one.
        let (_, mut delayed) = game_string::written(m, |out| DESCRIPTION.call(m, [at, out]))?;
        let selected = self.current == at;
        if self.locked && !selected {
            let current = name(m, self.current)?;
            append(&mut delayed, &loc(m, c"CANNOT_CHANGE_LEVEL_LOCKED", &[(c"REFORM", current.as_bytes())])?);
            return Ok(Tip::new(main, text(delayed)?));
        }
        let mut scope = Scope::new(m, c.player, 0)?;
        let (_, mut benefits) = game_string::written(m, |out| BENEFITS.call(m, [at, out, scope.address()]))?;
        benefits.insert(0, b'\n');
        if !selected {
            append(&mut delayed, &self.proposal(m, reform, &benefits)?);
            let limit = ATTRIBUTE.call(m, [at, RANK_LIMIT])?;
            let mut rank = if limit == 0 { 0 } else { m.i32(limit)? };
            if rank == 0 {
                rank = m.i32(m.at(DEFAULT_RANK_LIMIT))?;
            }
            if rank < m.i32(c.country.addr() + r::RANK)? {
                let rank = local(m, &format!("RANK_{rank}"))?;
                append(&mut delayed, &loc(m, c"FORCED_RANK_CHANGE_ON_ENACT", &[(c"RANK", rank.as_bytes())])?);
            }
        }
        if m.i32(at + TRIGGER_COUNT)? != 0 {
            let lines = scope.formatted_lines(at + r::TRIGGER)?;
            if !lines.is_empty() {
                let key = if available { "REFORM_AVAILABLE_TOOLTIP" } else { "REFORM_NOT_AVAILABLE_TOOLTIP" };
                append(&mut delayed, &local(m, key)?);
                delayed.extend(lines);
            }
        }
        if selected {
            delayed.extend(benefits);
            append(&mut delayed, &local(m, "CURRENT_REFORM")?);
            if self.locked {
                delayed.extend_from_slice(b"\n\xa7Y");
                delayed.extend_from_slice(local(m, "LOCKED_REFORM")?.as_bytes());
                delayed.extend_from_slice(b"\xa7!");
            }
        } else {
            if !enabled {
                self.restrictions(m, at, &mut delayed)?;
            }
            if m.u8(at + LOCKED)? != 0 {
                append(&mut delayed, &local(m, "REFORM_WONT_BE_ABLE_TO_SWITCH_OUT")?);
            }
        }
        Ok(Tip::new(main, text(delayed)?))
    }

    fn confirm_prompt(&self, m: &Memory, c: &Ctx, at: usize, reform: &GameText) -> GResult<crate::domain::ConfirmPrompt> {
        let mut scope = Scope::new(m, c.player, 0)?;
        let (_, mut benefits) = game_string::written(m, |out| BENEFITS.call(m, [at, out, scope.address()]))?;
        benefits.insert(0, b'\n');
        let mut body = if self.vacant {
            loc(m, c"VACANT_REFORM_CONFIRM_DESC", &[(c"REFORM", reform.as_bytes()), (c"BENEFITS", &benefits)])?.into_bytes()
        } else if self.changing() {
            let potential = if m.i32(at + POTENTIAL_COUNT)? != 0 {
                let lines = scope.formatted_lines(at + POTENTIAL_CONDITIONS)?;
                loc(m, c"CHANGE_REFORM_POTENTIAL", &[(c"CONDITIONS", &lines)])?
            } else {
                GameText::empty()
            };
            localized(
                m,
                c"CHANGE_REFORM_CONFIRM_DESC",
                [
                    (c"REFORM", Value::Text(reform.as_bytes())),
                    (c"COST", Value::Fixed(self.change_cost)),
                    (c"BENEFITS", Value::Text(&benefits)),
                    (c"POTENTIAL", Value::Text(potential.as_bytes())),
                ],
            )?
            .into_bytes()
        } else {
            localized(
                m,
                c"ENACT_REFORM_CONFIRM_DESC",
                [(c"REFORM", Value::Text(reform.as_bytes())), (c"COST", Value::Integer(self.enact_cost)), (c"BENEFITS", Value::Text(&benefits))],
            )?
            .into_bytes()
        };
        if m.u8(at + LOCKED)? != 0 {
            append(&mut body, &local(m, "REFORM_WONT_BE_ABLE_TO_SWITCH_OUT")?);
        }
        let limit = ATTRIBUTE.call(m, [at, RANK_LIMIT])?;
        let mut rank = if limit == 0 { 0 } else { m.i32(limit)? };
        if rank == 0 {
            rank = m.i32(m.at(DEFAULT_RANK_LIMIT))?;
        }
        if rank < m.i32(c.country.addr() + r::RANK)? {
            let rank = local(m, &format!("RANK_{rank}"))?;
            append(&mut body, &loc(m, c"FORCED_RANK_CHANGE_ON_ENACT", &[(c"RANK", rank.as_bytes())])?);
        }
        Ok(crate::domain::ConfirmPrompt::country_message(local(m, "REFORM_CONFIRM_TITLE")?, text(body)?))
    }

    fn row(&self, m: &Memory, c: &Ctx, at: usize, index: usize) -> GResult<Reform> {
        let addr = at + r::REFORM_KEY;
        let key = game_string::key(m, addr)?;
        let name = name(m, at)?;
        let selected = self.current == at;
        let available = AVAILABLE.call(m, [at, c.player.0 as usize])? as u8 != 0;
        let can = if self.changing() { r::CAN_CHANGE.call(m, [c.country.addr(), addr, 0])? } else { r::CAN_SELECT.call(m, [c.country.addr(), addr])? };
        let enabled = !selected && !self.locked && available && can as u8 != 0;
        let cmd = if self.changing() { r::written_change(c.player, &key, index) } else { r::written_select(c.player, &key) };
        let tip = self.tooltip(m, c, at, &name, available, enabled)?;
        let sprite = text(game_string::written(m, |out| REFORM_SPRITE.target().call(m, [at, out]))?.1)?;
        let mut act = action(enabled, tip, cmd)?;
        if enabled {
            act.confirm = Some(self.confirm_prompt(m, c, at, &name)?);
        }
        Ok(Reform { name, sprite, selected, action: act })
    }
}

fn any_selectable(m: &Memory, c: &Ctx, options: &[usize]) -> GResult<bool> {
    for &option in options {
        let key = option + r::REFORM_KEY;
        if r::CAN_SELECT.call(m, [c.country.addr(), key])? as u8 != 0 || r::CAN_CHANGE.call(m, [c.country.addr(), key, 0])? as u8 != 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

fn vacancy(reached: bool, vacant: bool, previous_chosen: bool, selectable: bool) -> (&'static str, &'static str) {
    if !reached {
        ("REFORM_LEVEL_LOCKED", "REFORM_LEVEL_LOCKED_DESC")
    } else if vacant && selectable {
        ("REFORM_REPLACE_FOR_FREE", "REFORM_REPLACE_FOR_FREE_DESC")
    } else if previous_chosen || selectable {
        ("REFORM_UPGRADES_AVAILABLE", "REFORM_UPGRADES_AVAILABLE_DESC")
    } else {
        ("REFORM_LEVEL_LOCKED", "REFORM_LEVEL_NEEDS_PREVIOUS_DESC")
    }
}

pub(super) fn tiers(m: &Memory, c: &Ctx, gov: usize, reached: i32) -> GResult<Box<[Tier]>> {
    let mut adopted = Vec::new();
    for at in r::adopted(m, gov)? {
        if m.u8(at + NON_TIER)? == 0 {
            adopted.push(at);
        }
    }
    let vacant = DEFAULT_GOVERNMENT.target().call(m, [])? + VACANT;
    let maximum = m.i32(m.at(MAX_PER_TIER))?.max(0) as usize;
    let change_cost = m.i32(m.at(r::CHANGE_COST))?;
    let progress = m.i32(c.country.addr() + r::REFORM_PROGRESS)?;
    let kind = m.ptr(gov + r::TYPE)?;
    let mut tiers = Vec::new();
    let mut previous_chosen = true;
    for (i, (key, options)) in r::tiers(m, gov)?.into_iter().enumerate() {
        let current = adopted.get(i).copied().unwrap_or(0);
        let mut cost = 0i32;
        r::SELECT_COST.call(m, [gov, (&raw mut cost) as usize, i])?;
        let level = Level {
            current,
            locked: current != 0 && options.contains(&current) && m.u8(current + LOCKED)? != 0,
            vacant: current == vacant,
            enact_cost: rounded_cost(cost),
            change_cost,
            progress,
            kind,
            stack: gov + r::STACK,
        };
        let mut reforms = Vec::new();
        for &at in &options {
            if reforms.len() >= maximum {
                break;
            }
            if current == at || OFFERED.call(m, [at, c.player.0 as usize])? as u8 != 0 {
                reforms.push(level.row(m, c, at, i)?);
            }
        }
        let name = localized(m, c"REFORM_LEVEL_TITLE", [(c"LEVEL", Value::Integer(i as i32 + 1)), (c"NAME", Value::Text(local(m, &key)?.as_bytes()))])?;
        let (title, description, modifiers) = if level.changing() {
            let title = match reforms.iter().find(|item| item.selected) {
                Some(item) => item.name.clone(),
                None => self::name(m, current)?,
            };
            (title, GameText::empty(), Some(selected_modifiers(m, c, current)?))
        } else {
            // The tier text considers both commands, even for reforms
            // outside the limit on displayed buttons.
            let unlocked = i == 0 || (i as i32) < reached;
            let selectable = unlocked && (level.vacant || !previous_chosen) && any_selectable(m, c, &options)?;
            let (title, description) = vacancy(unlocked, level.vacant, previous_chosen, selectable);
            (local(m, title)?, local(m, description)?, None)
        };
        previous_chosen &= level.changing();
        tiers.push(Tier { name, title, description, modifiers, reforms: reforms.into_boxed_slice() });
    }
    Ok(tiers.into_boxed_slice())
}

#[cfg(test)]
mod tests {
    use super::{rounded_cost, vacancy};

    #[test]
    fn vacant_tiers_distinguish_missing_progress_from_an_unfilled_previous_tier() {
        assert_eq!(vacancy(false, false, true, false).1, "REFORM_LEVEL_LOCKED_DESC");
        assert_eq!(vacancy(true, false, false, false).1, "REFORM_LEVEL_NEEDS_PREVIOUS_DESC");
        assert_eq!(vacancy(true, true, true, true).0, "REFORM_REPLACE_FOR_FREE");
        assert_eq!(vacancy(true, false, true, false).0, "REFORM_UPGRADES_AVAILABLE");
        assert_eq!(vacancy(true, false, false, true).0, "REFORM_UPGRADES_AVAILABLE");
    }

    #[test]
    fn enactment_rounds_thousandths_away_from_zero_at_half_points() {
        for (cost, shown) in [(0, 0), (100_000, 100), (139_500, 140), (180_499, 180), (-1_500, -2)] {
            assert_eq!(rounded_cost(cost), shown);
        }
    }
}
