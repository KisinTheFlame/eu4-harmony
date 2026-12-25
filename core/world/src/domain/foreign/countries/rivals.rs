//! The two shield strips and the rival picker. Both native row hover methods
//! also highlight countries on the map. Invoke only their text writers here.
use super::{header::PERCENTAGE, name, OpinionValue, EXTRA};
use crate::{
    commands::NativeCommand,
    country,
    domain::{
        foreign::{
            diplomacy::{CAN_DROP_RIVAL, CAN_RIVAL},
            len, rows, text, Command, GameText, Order,
        },
        internal::council::MONTHLY,
        CheckedCall, ConfirmPrompt, Tip,
    },
    power, Country, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{campaign::functions, CountryCachedData, CountryModifiers},
    points::{GameFunction, Point},
};
use eu4_harmony_remote::choices::PowerKind;
use std::ffi::CStr;

const COUNTRY_LIST: GameFunction<3> = GameFunction::at(0x423b00);
const EXCLUDED: GameFunction<3> = GameFunction::at(0x2f1ae0);
const POTENTIAL: GameFunction<4> = GameFunction::at(0x3d1c30);
const BENEFITS: GameFunction<3> = GameFunction::at(0x3c2c50);
const NAVY: GameFunction<3> = GameFunction::at(0x36e7a0);
const ARMY: GameFunction<3> = GameFunction::at(functions::COUNTRY_ARMY_STRENGTH);
static ADJECTIVE: CheckedCall<1> = CheckedCall::direct(0xedbcb1, "e8 4a d9 3a ff", "Rival country adjective");
static COMPARE: CheckedCall<6> = CheckedCall::direct(0xedbce0, "e8 6b e3 03 00", "Rival strength with percentage and adjective");
static ZERO_ARMY: CheckedCall<5> = CheckedCall::direct(0xedb196, "e8 c5 f6 5d 00", "Two countries without armies");
static REMOVE_TEXT: CheckedCall<6> = CheckedCall::direct(0xf16348, "e8 03 55 00 00", "Remove rival confirmation with name and diplomatic power cost");
const LINE_END: usize = 0x1c3299c;
const MAX_RIVALS: usize = 0x233dd34;
const AT_WAR: usize = 0x289b;
const POSSIBLE_RIVALS: usize = 0x698;
const POSSIBLE_NEXT: usize = 0x10;
const POSSIBLE_TAG: usize = 0x10;
const POTENTIAL_COUNT: usize = 0x6a8;
const CHANGE_COST: usize = 0x12;
const ADD: usize = 0x2fae;
const REMOVE: usize = 0x2faf;
const REPLACE: usize = 0x3005;
const ADD_CLASS: usize = 0x1c55138;
const REMOVE_CLASS: usize = 0x1c54a68;
const REPLACE_CLASS: usize = 0x1c54b10;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(COUNTRY_LIST, "48 89 5c 24 18 48 89 6c 24 20 48 89 4c 24 08", "Rival and enemy names"),
        Point::keep(EXCLUDED, "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20", "Subject restrictions on rivals"),
        Point::keep(POTENTIAL, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "Possible rival"),
        Point::keep(BENEFITS, "48 89 5c 24 20 4c 89 44 24 18 48 89 54 24 10", "Effects of rival selection"),
        Point::keep(NAVY, "48 89 54 24 10 56 57 41 54 41 55 48 83 ec 28", "Naval strength of a possible rival"),
        Point::keep(0xedaea3, "e8 e8 18 a6 ff", "Calculate missing army strength").uses(&[functions::COUNTRY_ARMY_STRENGTH]),
        Point::keep(0xedb31c, "e8 2f 24 a6 ff", "Resolve naval modifiers"),
        ADJECTIVE.point(),
        COMPARE.point(),
        ZERO_ARMY.point(),
        REMOVE_TEXT.point(),
        Point::keep(0xedc0cc, "48 8d 15 c9 68 d5 00", "Rival selection tooltip terminator").uses(&[LINE_END]),
        Point::keep(0xefcc15, "3b 05 19 11 44 01", "Number of rival shields").uses(&[MAX_RIVALS]),
        Point::keep(0xedc220, "80 b9 9b 28 00 00 00", "Rival selection during war").uses(&[AT_WAR]),
        Point::keep(0xf151ca, "48 8b 9e 98 06 00 00", "Possible rivals list").uses(&[POSSIBLE_RIVALS]),
        Point::keep(0xf151e0, "48 8b 3b 48 8b 5b 10 41 b1 01 45 0f b6 c1 48 8b 57 10", "Possible rival list node and tag").uses(&[POSSIBLE_NEXT, POSSIBLE_TAG]),
        Point::keep(0xefbc74, "41 83 bd a8 06 00 00 00", "Number of possible rivals").uses(&[POTENTIAL_COUNT]),
        Point::keep(0xedae92, "48 8b b9 00 6e 00 00", "Cached army strength").uses(&[CountryCachedData::ARMY_STRENGTH]),
        Point::keep(0xedb322, "48 8b 9f 68 99 00 00", "Cached naval strength").uses(&[Country::NAVY_STRENGTH]),
        Point::keep(0xeda4b3, "c7 45 c8 12 00 00 00 c7 45 cc 01 00 00 00", "Diplomatic power cost of changing a rival").uses(&[CHANGE_COST]),
        Point::keep(0xeda937, "4c 8d 05 fa a7 d7 00", "Add rival command class").uses(&[ADD_CLASS]),
        Point::keep(0xeda95b, "c7 40 44 ae 2f 00 00", "Add rival command").uses(&[ADD]),
        Point::keep(0xf16492, "c7 40 44 af 2f 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 c0 e5 d3 00", "Remove rival command").uses(&[REMOVE_CLASS, REMOVE]),
        Point::keep(0xeda8d6, "4c 8d 0d 33 a2 d7 00 4c 89 08 c7 40 44 05 30 00 00", "Replace rival command").uses(&[REPLACE_CLASS, REPLACE]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub tag: Tag,
    pub enabled: bool,
    pub tip: Tip,
    pub remove: Option<ConfirmPrompt>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strength {
    pub value: i64,
    pub label: GameText,
    pub tip: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub tag: Tag,
    pub name: GameText,
    pub opinion: OpinionValue,
    pub army: Strength,
    pub navy: Strength,
    pub hostile: bool,
    pub tip: GameText,
    pub confirm: Option<(Command, ConfirmPrompt)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rivals {
    pub excluded: bool,
    pub unavailable: bool,
    pub at_war: bool,
    pub rivals: Box<[Shield]>,
    pub enemies: Box<[Shield]>,
    pub rival_tip: Tip,
    pub enemy_tip: Tip,
    pub hostile_tip: GameText,
    pub candidates: Box<[Candidate]>,
}

impl Rivals {
    pub(super) fn bytes(&self) -> usize {
        let shield = |s: &Shield| s.tip.bytes() + s.remove.as_ref().map_or(0, ConfirmPrompt::bytes);
        self.rival_tip.bytes()
            + self.enemy_tip.bytes()
            + len(&self.hostile_tip)
            + rows(&self.rivals, shield)
            + rows(&self.enemies, shield)
            + rows(&self.candidates, |c| {
                len(&c.name)
                    + c.opinion.bytes()
                    + len(&c.army.label)
                    + len(&c.army.tip)
                    + len(&c.navy.label)
                    + len(&c.navy.tip)
                    + len(&c.tip)
                    + c.confirm.as_ref().map_or(0, |(cmd, prompt)| cmd.bytes() + prompt.bytes())
            })
    }
}

fn lookup(m: &Memory, key: &CStr, values: &[(&CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}

fn label(m: &Memory, tags: &[Tag], key: &CStr, none: &CStr, description: &CStr) -> GResult<Tip> {
    let main = if tags.is_empty() {
        lookup(m, none, &[])?
    } else {
        let start = tags.as_ptr() as usize;
        let end = start + size_of_val(tags);
        let list = [start, end, end];
        let empty = [0usize; 3];
        let names = game_string::written(m, |out| COUNTRY_LIST.call(m, [out, list.as_ptr() as usize, empty.as_ptr() as usize]))?.1;
        lookup(m, key, &[(c"LIST", &names)])?
    };
    Ok(Tip::new(main, lookup(m, description, &[])?))
}

fn rivals(m: &Memory, c: Country) -> GResult<Vec<Tag>> {
    containers::chain(m, c.rivals(m)?, Country::RIVAL_NEXT, crate::MAX_COUNTRY_TAG_SLOTS)?
        .into_iter()
        .map(|node| Ok(Tag(m.u64(node + Country::RIVAL_TAG)?)))
        .collect()
}
fn enemies(m: &Memory, c: Country) -> GResult<Vec<Tag>> {
    let start = m.ptr(c.addr() + EXTRA)?;
    let count = containers::span(start, m.ptr(c.addr() + EXTRA + 8)?, 8, crate::MAX_COUNTRY_TAG_SLOTS)?;
    let mut seen = std::collections::HashSet::new();
    let mut tags = Vec::new();
    for i in 0..count {
        let tag = Tag(m.u64(start + 8 * i)?);
        if tag.valid() && tag.index() >= 0 && seen.insert(tag.index()) {
            tags.push(tag);
        }
    }
    Ok(tags)
}

fn benefits(m: &Memory, ctx: &Ctx, tag: Tag) -> GResult<GameText> {
    text(game_string::written(m, |out| BENEFITS.call(m, [ctx.country.addr(), out, tag.0 as usize]))?.1)
}

fn shield_benefits(m: &Memory, ctx: &Ctx, tag: Tag) -> GResult<GameText> {
    let mut bytes = game_string::written(m, |out| BENEFITS.call(m, [ctx.country.addr(), out, tag.0 as usize]))?.1;
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes.pop();
    }
    text(bytes)
}

fn change_label(m: &Memory, country: &GameText) -> GResult<Vec<u8>> {
    let mut label = country.as_bytes().to_vec();
    label.extend(lookup(m, c"CLICK_CHANGE_RIVAL", &[(c"COUNTRY", country.as_bytes())])?.as_bytes());
    Ok(label)
}

fn change_text(m: &Memory, country: &GameText) -> GResult<Vec<u8>> {
    let mut label = change_label(m, country)?;
    label.push(m.u8(m.at(LINE_END))?);
    Ok(label)
}

fn cost(m: &Memory, ctx: &Ctx, tag: Tag) -> GResult<i32> {
    power::cost(m, ctx.player, CHANGE_COST as i32, PowerKind::Dip, i32::from(tag.index()))
}

pub(super) fn shield(m: &Memory, ctx: &Ctx, tag: Tag, editable: bool, at_war: bool) -> GResult<Shield> {
    if !tag.valid() {
        let main = if at_war {
            lookup(m, c"NOT_ADD_RIVAL_AT_WAR", &[])?
        } else {
            let mut lines = lookup(m, c"NO_RIVAL_SELECTED", &[])?.as_bytes().to_vec();
            lines.extend(lookup(m, c"CLICK_TO_SELECT_RIVAL", &[])?.as_bytes());
            text(lines)?
        };
        return Ok(Shield { tag, enabled: true, tip: Tip::new(main, shield_benefits(m, ctx, tag)?), remove: None });
    }
    let other = country(m, ctx, tag)?;
    let country = name(m, other)?;
    let known = match other.capital(m)? {
        Some(capital) => {
            m.u8(ctx.world.addr() + super::OPINION_PLAYER_ACTIVE)? == 0
                || !ctx.player.normal()
                || crate::domain::discovered(m, capital, ctx.player)?
                || !crate::domain::dialogs::hover::lacks_contact(m, ctx.country, tag)?
        }
        None => false,
    };
    if !known {
        let main = lookup(m, c"CV_DIPLOMACY_NOTDISCOVEREDCOUNTRY", &[(c"COUNTRY", country.as_bytes())])?;
        return Ok(Shield { tag, enabled: false, tip: main.into(), remove: None });
    }
    if !editable {
        return Ok(Shield { tag, enabled: true, tip: country.into(), remove: None });
    }
    let change = change_text(m, &country)?;
    let (allowed, description) = game_string::written(m, |out| {
        game_string::append_checked(m, out, &change)?;
        CAN_DROP_RIVAL.call(m, [ctx.country.addr(), tag.0 as usize, out])
    })?;
    let remove = if allowed as u8 != 0 {
        let points = cost(m, ctx, tag)?;
        let native_name = functions::COUNTRY_NAME.call(m, [other.addr() + Country::TAG, 0, 0, 0])?;
        let body = game_string::written(m, |out| {
            REMOVE_TEXT.target().call(m, [out, c"CONFIRMREMOVERIVAL_TEXT".as_ptr() as usize, 0, native_name, 0, &raw const points as usize])
        })?
        .1;
        Some(ConfirmPrompt { title: lookup(m, c"CONFIRMREMOVERIVAL", &[])?, body: text(body)? })
    } else {
        None
    };
    Ok(Shield { tag, enabled: true, tip: Tip::new(text(description)?, shield_benefits(m, ctx, tag)?), remove })
}

struct Forces {
    army: i64,
    navy: i64,
}
fn forces(m: &Memory, c: Country) -> GResult<Forces> {
    let cached = c.modifiers().addr();
    let mut army = c.modifiers().army_strength(m)?;
    if army < 0 {
        ARMY.call(m, [cached, std::ptr::from_mut(&mut army) as usize, 0])?;
    }
    let mods = functions::COUNTRY_MODIFIERS.call(m, [cached])?;
    let mut navy = c.navy_strength(m)?;
    if navy < 0 {
        NAVY.call(m, [c.addr(), std::ptr::from_mut(&mut navy) as usize, mods + CountryModifiers::OWN])?;
    }
    Ok(Forces { army, navy })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Branch {
    Army,
    Navy,
}

fn relative(branch: Branch, value: i64, viewer: i64) -> Option<i64> {
    if viewer == 0 || value == 0 {
        return None;
    }
    // These comparisons use Q15, including the floor for negative percentages.
    let one = 1i64 << 15;
    let ratio = (value << 15) / viewer;
    if branch == Branch::Army && ratio == 0 {
        return None;
    }
    let difference = ratio - one;
    Some(if branch == Branch::Army { difference.min(1000 * one) } else { difference })
}

fn strength(m: &Memory, branch: Branch, value: i64, viewer: i64, c: Country, country: &GameText) -> GResult<Strength> {
    let army = branch == Branch::Army;
    let Some(delta) = relative(branch, value, viewer) else {
        let none = lookup(m, if army { c"ARMY_NONE" } else { c"NAVY_NONE" }, &[])?;
        let label = if army && value == 0 && viewer == 0 {
            let zero = 0i64;
            text(game_string::written(m, |out| ZERO_ARMY.target().call(m, [out, std::ptr::from_ref(&zero) as usize, 0, 0, 1]))?.1)?
        } else {
            let color = if viewer != 0 {
                b'G'
            } else if value != 0 {
                b'R'
            } else {
                b'Y'
            };
            text([&[0xa7, color], none.as_bytes(), b"\xa7!"].concat())?
        };
        let tip = if viewer != 0 {
            lookup(m, if army { c"RIVAL_ARMY_NONE" } else { c"RIVAL_NAVY_NONE" }, &[(c"COUNTRY", country.as_bytes())])?
        } else {
            let key = match (army, value == 0) {
                (true, true) => c"RIVAL_ARMY_NEITHER",
                (true, false) => c"RIVAL_PLAYER_ARMY_NONE",
                (false, true) => c"RIVAL_NAVY_NEITHER",
                (false, false) => c"RIVAL_PLAYER_NAVY_NONE",
            };
            lookup(m, key, &[])?
        };
        return Ok(Strength { value, label, tip });
    };
    let percent = (delta.wrapping_mul(100) >> 15) as i32;
    let fixed = percent.wrapping_mul(10);
    let label = text(game_string::written(m, |out| PERCENTAGE.call(m, [out, std::ptr::from_ref(&fixed) as usize, 0, 0, 1]))?.1)?;
    let adjective = ADJECTIVE.target().call(m, [c.addr() + Country::TAG])?;
    let tip = if delta == 0 {
        lookup(m, if army { c"RIVAL_ARMY_SAME" } else { c"RIVAL_NAVY_SAME" }, &[(c"ADJ", &game_string::read(m, adjective)?)])?
    } else {
        let key = match (army, delta < 0) {
            (true, true) => c"RIVAL_ARMY_WEAKER",
            (true, false) => c"RIVAL_ARMY_STRONGER",
            (false, true) => c"RIVAL_NAVY_WEAKER",
            (false, false) => c"RIVAL_NAVY_STRONGER",
        };
        let absolute = percent.wrapping_abs();
        text(game_string::written(m, |out| COMPARE.target().call(m, [out, key.as_ptr() as usize, 0, std::ptr::from_ref(&absolute) as usize, 0, adjective]))?.1)?
    };
    Ok(Strength { value, label, tip })
}

fn candidate_tags(m: &Memory, c: Country) -> GResult<Vec<Tag>> {
    let mut seen = std::collections::HashSet::new();
    let mut tags = Vec::new();
    for node in containers::chain(m, m.ptr(c.addr() + POSSIBLE_RIVALS)?, POSSIBLE_NEXT, crate::MAX_COUNTRY_TAG_SLOTS)? {
        let entry = m.ptr(node)?;
        if entry == 0 {
            continue;
        }
        let tag = Tag(m.u64(entry + POSSIBLE_TAG)?);
        if tag.valid() && tag.index() >= 0 && seen.insert(tag.index()) {
            tags.push(tag);
        }
    }
    for tag in enemies(m, c)? {
        if seen.insert(tag.index()) {
            tags.push(tag);
        }
    }
    Ok(tags)
}

fn candidates(m: &Memory, ctx: &Ctx, previous: Tag) -> GResult<Box<[Candidate]>> {
    let mut result = Vec::new();
    let viewer = forces(m, ctx.country)?;
    let effects = benefits(m, ctx, Tag::NONE)?;
    let current_rivals = rivals(m, ctx.country)?;
    let pool = candidate_tags(m, ctx.country)?;
    let old = if previous.valid() { Some(name(m, country(m, ctx, previous)?)?) } else { None };
    for tag in pool {
        if tag == ctx.player
            || !tag.normal()
            || POTENTIAL.call(m, [ctx.country.addr(), tag.0 as usize, 1, 1])? as u8 == 0
            || current_rivals.iter().any(|r| r.index() == tag.index())
        {
            continue;
        }
        let c = country(m, ctx, tag)?;
        if c.owned_count(m)? <= 0 && tag.kind() != 7 {
            continue;
        }
        let name = name(m, c)?;
        let (allowed, why) = game_string::written(m, |out| {
            if CAN_RIVAL.call(m, [ctx.country.addr(), tag.0 as usize, out])? as u8 == 0 {
                return Ok::<_, String>(false);
            }
            Ok(!previous.valid() || CAN_DROP_RIVAL.call(m, [ctx.country.addr(), previous.0 as usize, out])? as u8 != 0)
        })?;
        let (tip, confirm) = if allowed {
            let prompt = if let Some(old) = &old {
                ConfirmPrompt {
                    title: lookup(m, c"CONFIRMREPLACERIVAL", &[])?,
                    body: lookup(
                        m,
                        c"CONFIRMREPLACERIVAL_TEXT",
                        &[
                            (c"NAME", name.as_bytes()),
                            (c"COST", cost(m, ctx, tag)?.to_string().as_bytes()),
                            (c"EFF", effects.as_bytes()),
                            (c"OLDRIVAL", old.as_bytes()),
                        ],
                    )?,
                }
            } else {
                ConfirmPrompt {
                    title: lookup(m, c"CONFIRMADDRIVAL", &[])?,
                    body: lookup(m, c"CONFIRMADDRIVAL_TEXT", &[(c"NAME", name.as_bytes()), (c"EFF", effects.as_bytes())])?,
                }
            };
            let command = Command { actor: ctx.player, subject: Some(tag), order: Order::Rival { previous } };
            (text(change_label(m, &name)?)?, Some((command, prompt)))
        } else {
            (text(why)?, None)
        };
        let other = forces(m, c)?;
        let army = strength(m, Branch::Army, other.army, viewer.army, c, &name)?;
        let navy = strength(m, Branch::Navy, other.navy, viewer.navy, c, &name)?;
        let mut opinion = OpinionValue::for_player(m, ctx, c, ctx.player)?;
        opinion.label = text(game_string::written(m, |out| MONTHLY.call(m, [out, opinion.score as usize, 1]))?.1)?;
        let hostile = rivals(m, c)?.iter().any(|r| r.index() == ctx.player.index());
        result.push(Candidate { tag, name, opinion, army, navy, hostile, tip, confirm });
    }
    Ok(result.into())
}

pub(super) fn read(m: &Memory, ctx: &Ctx, c: Country, target: Tag, open: Option<Tag>) -> GResult<Rivals> {
    let own = target == ctx.player;
    let excluded = EXCLUDED.call(m, [c.addr(), Tag::NONE.0 as usize, 0])? as u8 != 0;
    let at_war = m.u8(c.addr() + AT_WAR)? != 0;
    let enemy_tags = enemies(m, c)?;
    let unavailable = excluded || (enemy_tags.is_empty() && m.i32(c.addr() + POTENTIAL_COUNT)? <= 0);
    let mut tags = Vec::new();
    let mut slots = Vec::new();
    for tag in rivals(m, c)? {
        if tag.valid() && (tag.kind() == 7 || country(m, ctx, tag)?.owned_count(m)? > 0) {
            tags.push(tag);
            slots.push(tag);
        } else if own {
            slots.push(Tag::NONE)
        }
    }
    if own {
        slots.resize(containers::bounded(m.i32(m.at(MAX_RIVALS))?, crate::MAX_COUNTRY_TAG_SLOTS)?, Tag::NONE);
    }
    let candidates = match open {
        Some(previous) if own && !at_war && !excluded && slots.contains(&previous) => candidates(m, ctx, previous)?,
        _ => Box::new([]),
    };
    Ok(Rivals {
        excluded,
        at_war,
        unavailable,
        rivals: slots.into_iter().map(|t| shield(m, ctx, t, own, at_war)).collect::<GResult<_>>()?,
        enemies: enemy_tags.iter().map(|&t| shield(m, ctx, t, false, at_war)).collect::<GResult<_>>()?,
        rival_tip: label(m, &tags, c"RIVALSWITH", c"RIVALS_NONE", c"RIVALS_DESC")?,
        enemy_tip: label(m, &enemy_tags, c"ENEMYWITH", c"ENEMIES_NONE", c"ENEMIES_DESC")?,
        hostile_tip: lookup(m, c"VIEW_US_AS_RIVALS", &[])?,
        candidates,
    })
}

impl Command {
    pub fn remove_rival(actor: Tag, tag: Tag) -> Self {
        Self { actor, subject: Some(tag), order: Order::Rival { previous: tag } }
    }
}

// A click cannot change meaning if a rival disappears or the active country
// changes while confirmation is open. Check the previous tag in full.
pub(in crate::domain::foreign) fn build(m: &Memory, source: Country, actor: Tag, tag: Tag, previous: Tag) -> Option<NativeCommand<'_>> {
    if previous.valid() {
        if !rivals(m, source).ok()?.contains(&previous) || CAN_DROP_RIVAL.call(m, [source.addr(), previous.0 as usize, 0]).ok()? as u8 == 0 {
            return None;
        }
        if previous == tag {
            return NativeCommand::two_countries(m, REMOVE_CLASS, REMOVE as u32, actor, tag).ok();
        }
    }
    if m.u8(source.addr() + AT_WAR).ok()? != 0
        || !tag.normal()
        || POTENTIAL.call(m, [source.addr(), tag.0 as usize, 1, 1]).ok()? as u8 == 0
        || CAN_RIVAL.call(m, [source.addr(), tag.0 as usize, 0]).ok()? as u8 == 0
    {
        return None;
    }
    if previous.valid() {
        NativeCommand::three_countries(m, REPLACE_CLASS, REPLACE as u32, actor, tag, previous).ok()
    } else {
        NativeCommand::two_countries(m, ADD_CLASS, ADD as u32, actor, tag).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn enemy_order_and_the_identity_of_a_replaced_rival_survive_publication() {
        let image = Image::new();
        let m = image.memory();
        let first = Tag(u64::from_le_bytes(*b"FRA\0\x02\0\0\x01"));
        let second = Tag(u64::from_le_bytes(*b"BUR\0\x03\0\0\x01"));
        let previous = Tag(u64::from_le_bytes(*b"OLD\0\x03\0\0\x01"));
        let node = Object::new(Country::RIVAL_NEXT + 8).u64(Country::RIVAL_TAG, second.0);
        let object = Object::new(Country::RIVALS + 8).vector(EXTRA, &[first.0, second.0, first.0]).points_to(Country::RIVALS, node);
        let source = Country::from_addr(object.at()).unwrap();
        assert_eq!(enemies(m, source).unwrap(), [first, second]);
        assert_eq!(rivals(m, source).unwrap(), [second]);
        assert!(build(m, source, Tag::NONE, first, previous).is_none());
        assert!(build(m, source, Tag::NONE, previous, previous).is_none());
    }

    #[test]
    fn strength_comparisons_round_down_in_both_directions() {
        let percent = |a, b| relative(Branch::Army, a, b).map(|v| (v * 100) >> 15);
        assert_eq!(percent(2, 3), Some(-34));
        assert_eq!(percent(4, 3), Some(33));
        assert_eq!(percent(1, 1), Some(0));
        assert_eq!(percent(0, 1), None);
        assert_eq!(percent(1, 0), None);
        assert_eq!(percent(0, 0), None);
        assert_eq!(percent(2000, 1), Some(100_000));
        assert_eq!(relative(Branch::Navy, 2000, 1), Some(1999 << 15));
    }
}
