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
const GURU_MODIFIERS: usize = 0xe8;
const TEACHING_NAME: usize = 0x18;
const TEACHING_DESCRIBE: usize = 0x58;
pub(super) const ALL: usize = ReligionDatabase::ALL;
const ALLOWED: GameFunction<2> = GameFunction::at(0x2c5c80);
pub(super) const AVAILABLE: GameFunction<1> = GameFunction::at(0xa7b6d0);

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x105e3fa, "4c 8b 6a 48", "Current guru in the state of the religion").uses(&[CURRENT_GURU]),
        Point::keep(0x105ff48, "48 8d 57 18 48 83 7a 18 10 72 03 48 8b 12", "Guru localisation key").uses(&[GURU_KEY]),
        Point::keep(0x105ff95, "48 8d 8f e8 00 00 00", "Guru modifier set").uses(&[GURU_MODIFIERS]),
        Point::keep(0x105d7db, "ff 50 58", "Describe a guru teaching modifier").uses(&[TEACHING_DESCRIBE]),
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
    Anglican,
    Jewish,
    Ancestor,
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
    pub ancestors: Option<Box<ancestors::Ancestors>>,
    pub kind: Rite,
    pub title: GameText,
    pub items: Box<[Entry]>,
    pub button: Tip,
    pub current: Tip,
    pub current_name: GameText,
    pub current_effect: GameText,
    pub current_frame: Option<i32>,
    pub row_tips: Box<[Tip]>,
    pub icon_tips: Box<[Tip]>,
    pub enabled: bool,
    pub fervor: Option<Box<FervorValues>>,
    pub holy_sites: Box<[HolySite]>,
    pub conversion_modifiers: Box<[Box<[Entry]>]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HolySite {
    pub destination: Option<crate::domain::ProvinceId>,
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
            ancestors: None,
            title: GameText::empty(),
            items: items.into_boxed_slice(),
            button: Tip::default(),
            current: Tip::default(),
            current_name: GameText::empty(),
            current_effect: GameText::empty(),
            current_frame: None,
            row_tips: Box::default(),
            icon_tips: Box::default(),
            enabled: true,
            fervor: None,
            holy_sites: Box::default(),
            conversion_modifiers: Box::default(),
        }
    }

    pub(super) fn bytes(&self) -> usize {
        entries(&self.items)
            + self.ancestors.as_deref().map_or(0, ancestors::Ancestors::bytes)
            + self.title.byte_len()
            + self.button.bytes()
            + self.current.bytes()
            + self.current_name.byte_len()
            + self.current_effect.byte_len()
            + std::mem::size_of_val(&*self.row_tips)
            + self.row_tips.iter().map(Tip::bytes).sum::<usize>()
            + std::mem::size_of_val(&*self.icon_tips)
            + self.icon_tips.iter().map(Tip::bytes).sum::<usize>()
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
    let mut sikh_options = Vec::new();
    let gurus = containers::array(m, faith.addr() + d::RELIGION_GURUS, containers::MOST)?;
    if !gurus.is_empty() && faith.index(m)? > 0 {
        let states = ctx.world.religion_states(m)?.ok_or_else(|| "missing religion states".to_owned())?;
        let state = states.get(m, faith.index(m)? as usize - 1)?.ok_or_else(|| "missing guru state".to_owned())?;
        let current = m.ptr(state.addr() + CURRENT_GURU)?;
        let next = gurus.iter().position(|&g| g == current).map_or(0, |i| i + 1);
        let no_tag = eu4_harmony_core_native::objects::RouteOptions::NO_TAG;
        let mut guru_items = Vec::with_capacity(2);
        let mut guru_tips = Vec::with_capacity(2);
        for (idx, at) in [current, gurus.get(next).copied().unwrap_or_default()].into_iter().enumerate() {
            let (title, detail, tip) = if at == 0 {
                (localized(m, "NO_GURU_TITLE")?, GameText::empty(), Tip::default())
            } else {
                let title = localized(m, &game_string::key(m, at + GURU_KEY)?)?;
                let effects = crate::domain::dialogs::hover::topbar::describe(m, at + GURU_MODIFIERS, Tag(no_tag))?;
                let detail = text(effects)?;
                let (head_key, desc_key) = if idx == 0 { ("CURRENT_GURU", c"CURRENT_GURU_DESC") } else { ("NEXT_GURU", c"NEXT_GURU_DESC") };
                let desc = text(game_string::localized_with(m, desc_key.as_ptr() as usize, &[(c"NAME", title.as_bytes()), (c"EFFECTS", detail.as_bytes())])?)?;
                (title, detail, Tip::new(localized(m, head_key)?, desc))
            };
            let choice = Choice::new(title, detail, None)?;
            guru_items.push(Entry { id: idx as u64, frame: 1, choice, values: Box::default() });
            guru_tips.push(tip);
        }
        sikh_options.push(Options { row_tips: guru_tips.into_boxed_slice(), ..Options::new(Guru, guru_items) });

        let teaching_effect = |item: eu4_harmony_core_native::objects::GuruTeaching| -> GResult<Vec<u8>> {
            let scale = 1000i32;
            Ok(game_string::written(m, |out| {
                m.call(m.vslot(item.addr(), TEACHING_DESCRIBE)?, &[item.addr(), out, 0, 0, 0, no_tag as usize, 0, std::ptr::from_ref(&scale) as usize])
            })?
            .1)
        };
        let taken = d::teachings_taken(m, c)?;
        let current_teachings: Vec<_> = if current != 0 {
            containers::array(m, current + d::GURU_TEACHINGS, containers::MOST)?
                .into_iter()
                .filter_map(eu4_harmony_core_native::objects::GuruTeaching::from_addr)
                .collect()
        } else {
            Vec::new()
        };
        let already_picked = current_teachings.iter().any(|item| taken.contains(item));
        let can_pick = current != 0 && !already_picked && taken.len() < 6;
        let pick_head = localized(m, "PICK_TEACHING")?;
        let mut add_desc = game_string::unformatted(m, "PICK_TEACHING_DESC")?;
        if current != 0 && already_picked {
            add_desc.extend(b"\n\xa7R- ");
            add_desc.extend(game_string::unformatted(m, "CANNOT_PICK_TEACHING_NEW_GURU")?);
            add_desc.extend(b"\xa7!\n");
        }
        let add_tip = Tip::new(pick_head.clone(), text(add_desc)?);
        let mut teaching_items = Vec::new();
        let mut teaching_tips = Vec::new();
        for &item in &taken {
            let title = text(game_string::read(m, item.addr() + TEACHING_NAME)?)?;
            let mut detail = teaching_effect(item)?;
            detail.extend(game_string::unformatted(m, "UNSET_TEACHING")?);
            let choice = Choice::new(title, text(detail)?, None)?;
            teaching_items.push(Entry { id: teaching_items.len() as u64, frame: 2, choice, values: Box::default() });
            teaching_tips.push(Tip::default());
        }
        if can_pick {
            let none_choice = Choice::new(localized(m, "NO_TEACHING")?, GameText::empty(), None)?;
            teaching_items.push(Entry { id: teaching_items.len() as u64, frame: 1, choice: none_choice, values: Box::default() });
            teaching_tips.push(Tip::new(localized(m, "PICK_NO_TEACHING")?, GameText::empty()));
            for item in current_teachings {
                if taken.contains(&item) {
                    continue;
                }
                let key = item.key().key(m)?;
                let raw_name = game_string::read(m, item.addr() + TEACHING_NAME)?;
                let title = text([b"\xa7Y".as_slice(), &raw_name, b"\xa7!"].concat())?;
                let detail = text(teaching_effect(item)?)?;
                let (power_kind, power_key) = match item.power(m)? {
                    1 => (eu4_harmony_remote::choices::PowerKind::Dip, "DIP"),
                    2 => (eu4_harmony_remote::choices::PowerKind::Mil, "MIL"),
                    _ => (eu4_harmony_remote::choices::PowerKind::Adm, "ADM"),
                };
                let power_name = game_string::unformatted(m, power_key)?;
                let points = d::TEACHING_COST.call(m, [item.addr(), c.addr()])? as i32;
                let points_str = points.to_string();
                let have = crate::power::points_of(m, c.addr(), power_kind)?;
                let affordable = have >= points;
                let mut delayed =
                    game_string::localized_with(m, c"PICK_TEACHING_COST".as_ptr() as usize, &[(c"COST", points_str.as_bytes()), (c"POWER", &power_name)])?;
                if !affordable {
                    delayed.extend(b"\n\xa7R- ");
                    delayed.extend(game_string::localized_with(
                        m,
                        c"CANNOT_AFFORD_GURU_COST".as_ptr() as usize,
                        &[(c"POW", points_str.as_bytes()), (c"TYPE", &power_name)],
                    )?);
                    delayed.extend(b"\xa7!\n");
                }
                let order = write("select_teaching", Block::new().block("members", Block::new().tag("dummy", t.letters()).quoted("dummy", &key)));
                let choice = Choice::new(title, detail, affordable.then_some(order))?;
                teaching_items.push(Entry { id: teaching_items.len() as u64, frame: 1, choice, values: Box::default() });
                teaching_tips.push(Tip::new(pick_head.clone(), text(delayed)?));
            }
        }
        sikh_options.push(Options { row_tips: teaching_tips.into_boxed_slice(), button: add_tip, enabled: can_pick, ..Options::new(Teaching, teaching_items) });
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
    if let Some(ancestors) = ancestors::capture(m, ctx, faith)? {
        let mut group = Options::new(Ancestor, Vec::new());
        group.ancestors = Some(ancestors);
        options.push(group);
    }
    options.extend(sikh_options);
    options.extend(result.into_iter().map(|(kind, items)| Options::new(kind, items)));
    Ok(options.into_boxed_slice())
}
