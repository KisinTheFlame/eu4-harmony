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
pub(super) mod details;
const CURRENT_GURU: usize = 0x48;
const GURU_KEY: usize = 0x18;
pub(super) const ALL: usize = ReligionDatabase::ALL;
const ALLOWED: GameFunction<2> = GameFunction::at(0x2c5c80);
pub(super) const AVAILABLE: GameFunction<1> = GameFunction::at(0xa7b6d0);

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x105e3fa, "4c 8b 6a 48", "Current guru in the state of the religion").uses(&[CURRENT_GURU]),
        Point::keep(0x105ff48, "48 8d 57 18 48 83 7a 18 10 72 03 48 8b 12", "Guru localisation key").uses(&[GURU_KEY]),
        Point::keep(0xfeb9b0, "e8 ab e1 0a ff 48 83 c0 28 48 8b 18", "Religions offered for conversion").uses(&[ALL]),
        Point::keep(ALLOWED, "48 8b 41 10 48 85 c0 74 18", "Religion permits conversion to another faith"),
        Point::keep(AVAILABLE, "48 83 ec 28 4c 8b d1 48 81 c1 08 01 00 00", "Conversion target is active"),
    ];
    points.extend(details::points());
    points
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
    pub button: Tip,
    pub current: Tip,
    pub current_id: Option<u64>,
    pub row_tips: Box<[Tip]>,
    pub enabled: bool,
    pub fervor: Option<Box<FervorValues>>,
    pub holy_sites: Box<[HolySite]>,
    pub conversion_modifiers: Box<[Box<[Entry]>]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HolySite {
    pub name: GameText,
    pub tip: Tip,
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FervorValues {
    pub change: GameText,
    pub value: GameText,
    pub change_tip: Tip,
    pub value_tip: Tip,
}

impl Options {
    fn new(kind: Rite, items: Vec<Entry>) -> Self {
        Self {
            kind,
            items: items.into_boxed_slice(),
            button: Tip::default(),
            current: Tip::default(),
            current_id: None,
            row_tips: Box::default(),
            enabled: true,
            fervor: None,
            holy_sites: Box::default(),
            conversion_modifiers: Box::default(),
        }
    }

    pub(super) fn bytes(&self) -> usize {
        entries(&self.items)
            + self.button.bytes()
            + self.current.bytes()
            + std::mem::size_of_val(&*self.row_tips)
            + self.row_tips.iter().map(Tip::bytes).sum::<usize>()
            + std::mem::size_of_val(&*self.holy_sites)
            + self.holy_sites.iter().map(|s| s.name.byte_len() + s.tip.bytes()).sum::<usize>()
            + std::mem::size_of_val(&*self.conversion_modifiers)
            + self.conversion_modifiers.iter().map(|rows| entries(rows)).sum::<usize>()
            + self
                .fervor
                .as_ref()
                .map_or(0, |v| std::mem::size_of::<FervorValues>() + v.change.byte_len() + v.value.byte_len() + v.change_tip.bytes() + v.value_tip.bytes())
    }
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
    let mut options = details::capture(m, ctx, faith)?;
    options.extend(result.into_iter().map(|(kind, items)| Options::new(kind, items)));
    if let Some(group) = options.iter_mut().find(|group| group.kind == Scholar) {
        group.current = super::faith_stats::school(m, c)?;
        group.button = Tip::new(localized(m, "INVITE_SCHOLAR_INSTANT_TOOLTIP")?, localized(m, "INVITE_SCHOLAR_DELAYED_TOOLTIP")?);
    }
    Ok(options.into_boxed_slice())
}
