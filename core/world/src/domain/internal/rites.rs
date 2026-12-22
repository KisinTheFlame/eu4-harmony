//! Faith-specific choices. Resolve every native pointer before publication.
use super::{denominations as d, *};
use crate::{
    commands::{write, Block},
    conditions,
};
use eu4_harmony_core_native::{
    containers,
    objects::{Religion as Faith, ReligionDatabase},
    points::GameFunction,
};
const CURRENT_GURU: usize = 0x48;
const GURU_KEY: usize = 0x18;
const ALL: usize = 0x28;
const ALLOWED: GameFunction<2> = GameFunction::at(0x2c5c80);
const AVAILABLE: GameFunction<1> = GameFunction::at(0xa7b6d0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x105e3fa, "4c 8b 6a 48", "Current guru in the state of the religion").uses(&[CURRENT_GURU]),
        Point::keep(0x105ff48, "48 8d 57 18 48 83 7a 18 10 72 03 48 8b 12", "Guru localisation key").uses(&[GURU_KEY]),
        Point::keep(0xfeb9b0, "e8 ab e1 0a ff 48 83 c0 28 48 8b 18", "Religions offered for conversion").uses(&[ALL]),
        Point::keep(ALLOWED, "48 8b 41 10 48 85 c0 74 18", "Religion permits conversion to another faith"),
        Point::keep(AVAILABLE, "48 83 ec 28 4c 8b d1 48 81 c1 08 01 00 00", "Conversion target is active"),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rite {
    Convert,
    Secondary,
    Deity,
    Cult,
    Icon,
    Aspect,
    Hussite,
    Anglican,
    Scholar,
    Harmonize,
    Fervor,
    Blessing,
    Guru,
    Teaching,
    Reform,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub kind: Rite,
    pub items: Box<[Entry]>,
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Box<[Options]>> {
    use Rite::*;
    let c = ctx.country;
    let t = ctx.player;
    let mut result = std::collections::BTreeMap::<Rite, Vec<Entry>>::new();
    let mut add = |kind: Rite, key: &str, current: bool, allowed: bool, order: String| -> GResult<()> {
        let items = result.entry(kind).or_default();
        let title = localized(m, key)?;
        let detail = localized(m, &format!("{key}_desc"))?;
        let choice = Choice::new(title, detail, allowed.then_some(order))?;
        items.push(Entry { id: items.len() as u64, frame: 1 + i32::from(current), choice, values: Box::default() });
        Ok(())
    };
    if let Some(db) = ReligionDatabase::current(m)? {
        for at in containers::pointers(m, db.addr() + ALL, containers::MOST)? {
            let Some(other) = Faith::from_addr(at) else { continue };
            if other != faith && ALLOWED.call(m, [faith.addr(), at])? as u8 != 0 && AVAILABLE.call(m, [at])? as u8 != 0 {
                add(Convert, &d::religion_key(m, other)?, false, true, d::convert_text(m, t, other, false)?)?;
            }
        }
    }
    for other in d::secondary_candidates(m, c)? {
        add(Secondary, &d::religion_key(m, other)?, false, true, d::secondary_text(m, t, other)?)?;
    }
    if d::has(m, d::HAS_DEITIES, c)? {
        let own = c.personal_deity(m)?;
        for at in d::deities(m)? {
            if own != at && !conditions::holds(m, at + d::DEITY_POTENTIAL, t, 0)? {
                continue;
            }
            let key = game_string::key(m, at + d::DEITY_KEY)?;
            let may = d::MAY_CHANGE_DEITY.call(m, [c.addr(), 0])? as u8 != 0 && conditions::holds(m, at + d::DEITY_TRIGGER, t, 0)?;
            add(Deity, &key, own == at, may && own != at, d::deity_text(t, &key))?;
        }
    }
    if d::has(m, d::HAS_CULTS, c)? {
        let own = c.cult(m)?;
        for at in d::cults(m)? {
            let key = game_string::key(m, at + d::CULT_KEY)?;
            let may = d::MAY_CHANGE_CULT.call(m, [c.addr(), 0])? as u8 != 0 && conditions::holds(m, at + d::CULT_ALLOW, t, 0)?;
            add(Cult, &key, own == at, may && own != at, d::cult_text(t, &key))?;
        }
    }
    if let Some(church) = d::church(m, c)? {
        let active = d::slots(m, church)?;
        let kind = match d::religion_key(m, faith)?.as_str() {
            "anglican" => Anglican,
            "hussite" => Hussite,
            _ => Aspect,
        };
        for a in d::religion_aspects(m, c, d::RELIGION_ASPECTS)? {
            let key = a.key().key(m)?;
            let on = active.contains(&a);
            let choice = if on { d::remove_choice(m, church)? } else { d::add_choice(m, church, a)? };
            add(kind, &key, on, choice.can, d::aspect_text(t, &key, if on { d::REMOVE } else { d::ADD }))?;
        }
    }
    let chosen = c.blessings().read(m, containers::MOST)?;
    for a in d::religion_aspects(m, c, d::RELIGION_BLESSINGS)? {
        let key = a.key().key(m)?;
        add(Blessing, &key, chosen.contains(&a), d::blessing_choice(m, c, a)?.can, d::blessing_text(t, &key))?;
    }
    if let Some(fervor) = d::fervor(m, c)? {
        let active = containers::pointers(m, fervor + d::FERVOR_ACTIVE, containers::MOST)?;
        for effect in d::fervor_effects(m)? {
            let on = active.contains(&effect);
            if !on && !conditions::holds(m, effect + d::FERVOR_POTENTIAL, t, 0)? {
                continue;
            }
            let key = game_string::key(m, effect + d::FERVOR_KEY)?;
            add(Fervor, &key, on, on || d::enable_choice(m, fervor, effect)?.can, d::fervor_text(t, &key))?;
        }
    }
    if d::has(m, d::HAS_ICONS, c)? {
        let current = c.icon(m)?;
        for (place, at) in d::religion_list(m, c, d::RELIGION_ICONS)?.into_iter().enumerate() {
            add(Icon, &game_string::key(m, at + d::ICON_KEY)?, current == at, d::icon_choice(m, c, at)?.can, d::icon_text(t, place))?;
        }
    }
    for at in d::schools(m, c)? {
        let may = d::MAY_INVITE.call(m, [at, t.0 as usize, 0])? as u8 != 0;
        add(Scholar, &game_string::key(m, at + d::SCHOOL_KEY)?, c.school(m)? == at, may, d::scholar_text(m, t, at)?)?;
    }
    if d::has(m, d::HAS_HARMONY, c)? {
        if let Some(now) = d::harmonizing(m, c)? {
            add(Harmonize, &d::religion_key(m, now)?, true, true, d::harmonize_text(t, -1))?;
        }
        for other in d::harmony_candidates(m, c)? {
            add(Harmonize, &d::religion_key(m, other)?, false, true, d::harmonize_text(t, other.index(m)?))?;
        }
    }
    let gurus = containers::array(m, faith.addr() + d::RELIGION_GURUS, containers::MOST)?;
    if !gurus.is_empty() && faith.index(m)? > 0 {
        let states = ctx.world.religion_states(m)?.ok_or_else(|| "missing religion states".to_owned())?;
        let state = states.get(m, faith.index(m)? as usize - 1)?.ok_or_else(|| "missing guru state".to_owned())?;
        let current = m.ptr(state.addr() + CURRENT_GURU)?;
        let next = gurus.iter().position(|&g| g == current).map_or(0, |i| i + 1);
        for at in [current, gurus.get(next).copied().unwrap_or_default()] {
            let key = if at == 0 { "NO_GURU_TITLE".to_owned() } else { game_string::key(m, at + GURU_KEY)? };
            add(Guru, &key, false, false, String::new())?;
        }
        let taken = d::teachings_taken(m, c)?;
        for item in &taken {
            add(Teaching, &item.key().key(m)?, true, false, String::new())?;
        }
        if current != 0 {
            for at in containers::array(m, current + d::GURU_TEACHINGS, containers::MOST)? {
                let Some(item) = eu4_harmony_core_native::objects::GuruTeaching::from_addr(at) else { continue };
                if taken.contains(&item) {
                    continue;
                }
                let key = item.key().key(m)?;
                let order = write("select_teaching", Block::new().block("members", Block::new().tag("dummy", t.letters()).quoted("dummy", &key)));
                add(Teaching, &key, false, d::teaching_choice(m, c, item)?.can, order)?;
            }
        }
    }
    let reforms = d::reforms(m, c)?;
    if !reforms.is_empty() {
        for item in &reforms {
            let power = d::reform_power(m, item.group)?;
            let may = !item.passed && crate::power::Spending::new(m, d::BUY_RELIGIOUS_REFORM, power, item.index)?.allowed(m, t)?;
            add(Reform, &item.key, item.passed, may, d::reform_text(t, item.index, power))?;
        }
        add(Reform, "REFORM_RELIGION", false, d::reform_religion_choice(m, c, &reforms)?.can, d::reform_religion_text(t))?;
    }
    Ok(result.into_iter().map(|(kind, items)| Options { kind, items: items.into_boxed_slice() }).collect())
}
