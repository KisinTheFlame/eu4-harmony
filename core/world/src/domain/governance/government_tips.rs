//! The non-scripted branches of the government page's hover handler.
//! Each pair of authority widgets shares a branch. The two culture
//! widgets have separate lists and even use different tooltip strings.
use super::{cultures as cu, government as gov, reform_tips, reforms, *};
use crate::{
    domain::{development, dialogs::hover::topbar::REFORM_PROGRESS, internal::missionaries::PROGRESS_SEPARATOR, mechanics, CheckedCall},
    economy::{
        localized,
        Value::{Fixed, Integer, Text},
        MAX_GAME_TEXT_BYTES,
    },
    modifiers,
};
pub use eu4_harmony_core_domain::governance::government_tips::GovernmentTips;
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::COUNTRY_NAME, Culture, ModifierType, StructVec},
};
use std::collections::HashSet;

static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0xf3aef5, "e8 96 dc 85 ff", "Government type description");
static BENEFITS: CheckedCall<7> = CheckedCall::direct(0xf3af5b, "e8 00 42 87 ff", "Government rank and reform benefits");
static CULTURE_EFFECTS: CheckedCall<1> = CheckedCall::direct(0xf3c298, "e8 b3 ff fe ff", "Accepted culture effects");
static SHARE: CheckedCall<4> = CheckedCall::direct(0xf3ba8c, "e8 af 81 7c 00", "Culture share with two decimal places");
static AGE_FACTORS: CheckedCall<2> = CheckedCall::direct(0xf3cd1a, "e8 11 fd 14 ff", "Age rules for absolutism");
const RANK_TYPES: usize = 0xc8;
const ABSOLUTISM_EFFECTS: usize = 0xee8;
const ZEAL_EFFECTS: usize = 0x1060;
const ZEAL_BASE: usize = 0x1fd4fc0;
const YEARLY_ABSOLUTISM: usize = 0x112;
const YEARLY_ZEAL: usize = 0x197;

pub(super) fn points() -> Vec<Point> {
    vec![
        DESCRIPTION.point(),
        BENEFITS.point(),
        CULTURE_EFFECTS.point(),
        SHARE.point(),
        AGE_FACTORS.point(),
        Point::keep(0xf3af8a, "83 3d f3 32 40 01 00", "Cultural union by government rank").uses(&[development::UNION_RANK]),
        Point::keep(0xf3cfac, "49 8b 8d c8 00 00 00", "Modifier types for the government rank").uses(&[RANK_TYPES]),
        Point::keep(0xf3cb8e, "48 8d 88 e8 0e 00 00", "Current effects of absolutism").uses(&[ABSOLUTISM_EFFECTS]),
        Point::keep(0xf3c863, "48 8d 88 60 10 00 00", "Current effects of revolutionary zeal").uses(&[ZEAL_EFFECTS]),
        Point::keep(0xf3ca4a, "48 8d 0d 6f 85 09 01 ff 50 50", "Describe the base effects of revolutionary zeal").uses(&[ZEAL_BASE]),
        Point::keep(0xf3cc84, "41 b8 12 01 00 00", "Yearly absolutism sources").uses(&[YEARLY_ABSOLUTISM]),
        Point::keep(0xf3c997, "41 b8 97 01 00 00", "Yearly revolutionary zeal").uses(&[YEARLY_ZEAL]),
    ]
}

fn name(m: &Memory, c: &Ctx, rank: i32, union: usize, separator: &[u8]) -> GResult<(Tip, Tip)> {
    let government = c.country.government(m)?;
    let kind = m.ptr(government + reforms::TYPE)?;
    let name = gov::government_title(m, c.country)?;
    let title = loc(m, c"YELLOW_TEXT", &[(c"NAME", &name)])?;
    let (_, description) = game_string::written(m, |out| DESCRIPTION.target().call(m, [kind, out]))?;
    let main = text([title.as_bytes(), separator, &description].concat())?;
    // The seventh argument is forwarded to both rank and reform modifier descriptions.
    let (_, mut delayed) =
        game_string::written(m, |out| BENEFITS.target().call(m, [government + reforms::STACK, out, rank as usize, 0, 0, 0, c.player.0 as usize]))?;
    let reform_type = Tip::new(main.clone(), text(&delayed)?);
    if crate::commands::movement::SETTING.call(m, [m.at(development::DLC_RANK)])? as u8 != 0
        && m.i32(m.at(development::UNION_RANK))? >= 0
        && union != 0
        && m.call(m.vslot(union, gov::VALID)?, &[union])? as u8 != 0
    {
        let group = game_string::read(m, union + gov::NAME)?;
        delayed.push(b'\n');
        delayed.extend(loc(m, c"CULTURAL_UNION_EXPLAIN", &[(c"NAME", &group), (c"GOV", &name)])?.as_bytes());
    }
    Ok((Tip::new(main, text(delayed)?), reform_type))
}

fn rank_tips(m: &Memory, rank: i32) -> GResult<[Tip; 3]> {
    let record = gov::rank_record(m, rank)?;
    let count = development::texture_count(m, record)?.min(3);
    let ids = containers::entries(m, record + RANK_TYPES, size_of::<u32>(), 256)?;
    let descriptions = containers::entries(m, record + development::DESCRIPTIONS, game_string::OBJECT, 256)?;
    let types = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "missing modifier types".to_string())?;
    let mut tips: [Tip; 3] = Default::default();
    for (slot, (id, description)) in tips.iter_mut().take(count).zip(ids.into_iter().zip(descriptions)) {
        let def = types.get(m, m.u32(id)? as usize, 4096)?.ok_or_else(|| "invalid government rank modifier".to_string())?;
        let label = stats::name(m, def, Tag::NONE)?;
        *slot = Tip::from(text([label.as_bytes(), b": ", &game_string::read(m, description)?].concat())?);
    }
    Ok(tips)
}

fn capacity(m: &Memory, c: &Ctx) -> GResult<Tip> {
    // The non-null second argument appends the breakdown to the heading.
    let at = c.country.addr();
    let max = cu::SLOTS_MAX.call(m, [at, 0])? as i32;
    let free = max.wrapping_sub(m.i32(at + cu::SLOTS_USED)?);
    let heading = localized(m, c"ACCEPTED_CULTURE_SLOTS_DESC", [(c"FREE", Integer(free)), (c"MAX", Integer(max))])?;
    let (_, main) = game_string::written(m, |out| {
        game_string::append_checked(m, out, heading.as_bytes())?;
        cu::SLOTS_MAX.call(m, [at, out])
    })?;
    let effects = development::modifier_lines(m, CULTURE_EFFECTS.target().call(m, [at])?, false)?;
    let delayed =
        if effects.is_empty() { GameText::empty() } else { text([local(m, "NUM_ACCEPTED_CULTURES_EFFECT")?.as_bytes(), b"\n", effects.as_bytes()].concat())? };
    Ok(Tip::new(text(main)?, delayed))
}

fn append(out: &mut Vec<u8>, part: &[u8]) -> GResult<()> {
    if part.len() > MAX_GAME_TEXT_BYTES - out.len() {
        return Err("culture tooltip exceeds the publication limit".to_string().into());
    }
    out.extend_from_slice(part);
    Ok(())
}

fn sorted_names(out: &mut Vec<u8>, names: impl Iterator<Item = GResult<Vec<u8>>>) -> GResult<()> {
    let mut remaining = MAX_GAME_TEXT_BYTES - out.len();
    let mut sorted = Vec::new();
    for name in names {
        let name = name?;
        remaining = remaining.checked_sub(name.len() + 4).ok_or_else(|| "culture list exceeds the publication limit".to_string())?;
        sorted.push(name);
    }
    sorted.sort_unstable();
    append(out, b"\xa7Y")?;
    for name in sorted {
        append(out, b"\n   ")?;
        append(out, &name)?;
    }
    append(out, b"\xa7!")
}

fn cultures(m: &Memory, c: &Ctx, primary: Culture, promoted: &[Culture], union: usize) -> GResult<Tip> {
    let group = primary.group(m)?;
    let name = game_string::read(m, primary.addr() + cu::culture::NAME)?;
    let group_name = game_string::read(m, group + gov::NAME)?;
    let mut main = loc(m, c"OUR_PRIMARY_CULTURE", &[(c"CULTURE", &name), (c"GROUP", &group_name)])?.into_bytes();
    let mut delayed = Vec::new();
    let secondary = m.i32(c.country.addr() + cu::SLOTS_USED)? > 0;
    if group == union || secondary {
        let country = game_string::read(m, COUNTRY_NAME.call(m, [&raw const c.player.0 as usize, 0, 0, 0])?)?;
        if group == union {
            main.push(b' ');
            main.extend(loc(m, c"CG_UNION_DESC", &[(c"COUNTRY", &country), (c"GROUP", &group_name)])?.as_bytes());
        }
        if secondary {
            delayed = loc(m, c"SECONDARYCULTURE", &[(c"NAME", &country)])?.into_bytes();
            sorted_names(&mut delayed, promoted.iter().map(|item| Ok(game_string::read(m, item.addr() + cu::culture::NAME)?)))?;
        }
    }
    append(&mut delayed, b"\n")?;
    append(&mut delayed, loc(m, c"CULTURES_IN_PRIMARY_GROUP", &[(c"GROUP", &group_name)])?.as_bytes())?;
    let members = containers::chain(m, m.ptr(group + gov::MEMBERS)?, cu::ACCEPTED_NEXT, 10_000)?;
    sorted_names(&mut delayed, members.into_iter().map(|node| Ok(game_string::read(m, m.ptr(node)? + cu::culture::NAME)?)))?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn culture_line(m: &Memory, c: &Ctx, item: Culture, union: usize) -> GResult<GameText> {
    let name = game_string::read(m, item.addr() + cu::culture::NAME)?;
    if item.group(m)? == union {
        return loc(m, c"COURTVIEW_CULTUREUNION", &[(c"NAME", &name)]);
    }
    let mut whole = 0i32;
    let mut share = 0i32;
    gov::DEVELOPMENT.call(m, [c.country.addr(), item.addr(), (&raw mut whole) as usize, (&raw mut share) as usize])?;
    let percent = share.wrapping_mul(100);
    let (_, value) = game_string::written(m, |out| SHARE.target().call(m, [out, (&raw const percent) as usize, 2, 0]))?;
    loc(m, c"COURTVIEW_CULTURE", &[(c"NAME", &name), (c"COL", b"\xa7Y"), (c"VAL", &value)])
}

// The icon has no immediate text and lists promotions before owned
// cores in encounter order, unlike the sorted lists on the label.
fn icon_list(
    heading: GameText,
    primary: Culture,
    promoted: &[Culture],
    cores: impl Iterator<Item = GResult<Option<Culture>>>,
    line: impl Fn(Culture) -> GResult<GameText>,
) -> GResult<Tip> {
    let mut delayed = heading.into_bytes();
    append(&mut delayed, b"\n")?;
    let mut seen = HashSet::from([primary.addr()]);
    for candidate in promoted.iter().map(|&item| Ok(Some(item))).chain(cores) {
        let Some(item) = candidate? else { continue };
        if seen.insert(item.addr()) {
            append(&mut delayed, line(item)?.as_bytes())?;
            append(&mut delayed, b"\n")?;
        }
    }
    Ok(Tip::new(GameText::empty(), text(delayed)?))
}

fn cultures_icon(m: &Memory, c: &Ctx, primary: Culture, promoted: &[Culture], union: usize) -> GResult<Tip> {
    let name = game_string::read(m, primary.addr() + cu::culture::NAME)?;
    let heading = loc(m, c"COURTVIEW_PRIMARY", &[(c"NAME", &name)])?;
    let map = crate::province_array(m, c.world)?;
    let nodes = containers::chain(m, m.ptr(c.country.addr() + gov::CORES)?, cu::ACCEPTED_NEXT, crate::MAX_PROVINCES)?;
    let cores = nodes.into_iter().map(|node| {
        let Some(p) = map.get(m.u32(node)? as usize) else { return Ok(None) };
        if p.owner(m)?.index() != c.player.index() {
            return Ok(None);
        }
        Ok(p.culture(m)?)
    });
    icon_list(heading, primary, promoted, cores, |item| culture_line(m, c, item, union))
}

struct AuthorityTips {
    current: Tip,
    maximum: Tip,
}

fn absolutism_main(title: &[u8], effects: &[u8], impact: &[u8]) -> GResult<GameText> {
    let mut main = [b"\xa7Y".as_slice(), title, b"\xa7!\n"].concat();
    if !effects.is_empty() {
        main.extend(effects);
        main.push(b'\n');
    }
    main.extend(impact);
    text(main)
}

fn absolutism(m: &Memory, c: &Ctx, sets: usize, separator: &[u8]) -> GResult<AuthorityTips> {
    let age = c.world.age(m)?.map(|age| age.addr()).unwrap_or_default();
    let active = age != 0 && m.u8(age + mechanics::AGE_ABSOLUTISM)? != 0;
    if !active && c.country.absolutism(m)? <= 0 {
        let locked = Tip::from(local(m, "ABSOLUTISM_NOT_YET_TOOLTIP")?);
        return Ok(AuthorityTips { current: locked.clone(), maximum: locked });
    }
    let values = sets + modifiers::VALUES;
    let sources = development::institutions::scaled_sources(m, values, gov::MAX_ABSOLUTISM, false)?;
    let title = local(m, "MODIFIER_MAX_ABSOLUTISM")?;
    let maximum = Tip::from(absolutism_main(title.as_bytes(), &[], sources.as_bytes())?);
    let effects = development::modifier_lines(m, sets + ABSOLUTISM_EFFECTS, false)?;
    if !active {
        let past = local(m, "ABSOLUTISM_PAST_TIME")?;
        let current = Tip::from(text([past.as_bytes(), separator, separator, effects.as_bytes()].concat())?);
        return Ok(AuthorityTips { current, maximum });
    }
    let title = local(m, "absolutism")?;
    let impact = local(m, "ABSOLUTISM_IMPACT_TT")?;
    let main = absolutism_main(title.as_bytes(), effects.as_bytes(), impact.as_bytes())?;
    let yearly = development::institutions::scaled_sources(m, values, YEARLY_ABSOLUTISM, false)?;
    let mut delayed = Vec::new();
    if !yearly.is_empty() {
        let change = modifiers::value(m, values, YEARLY_ABSOLUTISM as i32)?;
        let (_, amount) = game_string::written(m, |out| mechanics::SIGNED_BALANCE.call(m, [out, &raw const change as usize, 2, 1, 0]))?;
        delayed = loc(m, c"ABSO_YEARLY_CHANGE", &[(c"EFF", yearly.as_bytes()), (c"CHANGE", &amount)])?.into_bytes();
    }
    delayed.extend(game_string::written(m, |out| AGE_FACTORS.target().call(m, [age, out]))?.1);
    Ok(AuthorityTips { current: Tip::new(main, text(delayed)?), maximum })
}

fn zeal_main(mut instant: Vec<u8>, separator: &[u8], change: &[u8]) -> GResult<GameText> {
    if !instant.is_empty() && !instant.ends_with(b"\n") {
        instant.extend(separator);
    }
    instant.extend(change);
    text(instant)
}

fn zeal(m: &Memory, c: &Ctx, sets: usize, separator: &[u8]) -> GResult<AuthorityTips> {
    let effects = development::modifier_lines(m, sets + ZEAL_EFFECTS, false)?;
    let amount = m.i32(c.country.addr() + gov::REVOLUTIONARY_ZEAL)?;
    let instant = localized(m, c"REVOLUTIONARY_ZEAL_INSTANT", [(c"VAL", Fixed(amount)), (c"MODIFIERS", Text(effects.as_bytes()))])?;
    let values = sets + modifiers::VALUES;
    let delta = modifiers::value(m, values, YEARLY_ZEAL as i32)?;
    let sources = development::institutions::scaled_sources(m, values, YEARLY_ZEAL, false)?;
    let change = localized(m, c"REV_ZEAL_CHANGE_TT", [(c"VAL", Fixed(delta)), (c"WHY", Text(sources.as_bytes()))])?;
    let main = zeal_main(instant.into_bytes(), separator, change.as_bytes())?;
    let base = development::modifier_lines(m, m.at(ZEAL_BASE), false)?;
    let delayed = loc(m, c"REVOLUTIONARY_ZEAL_DELAYED", &[(c"MODIFIERS", base.as_bytes())])?;

    let mut max = 0i32;
    let (_, details) = game_string::written(m, |out| gov::MAX_ZEAL.target().call(m, [c.country.addr(), (&raw mut max) as usize, out]))?;
    let limit = localized(m, c"MAX_REVOLUTIONARY_ZEAL_INSTANT", [(c"MAX", Fixed(max)), (c"DETAILS", Text(&details))])?;
    let maximum = Tip::new(limit, local(m, "MAX_REVOLUTIONARY_ZEAL_DELAYED")?);
    Ok(AuthorityTips { current: Tip::new(main, delayed), maximum })
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<GovernmentTips> {
    let separator = game_string::read(m, m.at(PROGRESS_SEPARATOR))?;
    let rank = m.i32(c.country.addr() + reforms::RANK)?;
    let union = gov::GROUP.call(m, [c.country.addr()])?;
    let mut cultures_tip = Tip::default();
    let mut icon = Tip::default();
    if let Some(primary) = c.country.primary_culture(m)? {
        let promoted = cu::promoted(m, c.country)?;
        cultures_tip = cultures(m, c, primary, &promoted, union)?;
        icon = cultures_icon(m, c, primary, &promoted, union)?;
    }
    let sets = modifiers::of_country(m, c.country.addr())?;
    let absolutism = absolutism(m, c, sets, &separator)?;
    let zeal = zeal(m, c, sets, &separator)?;
    let (name, reform_type) = name(m, c, rank, union, &separator)?;
    let (_, progress_tip) = game_string::written(m, |out| REFORM_PROGRESS.call(m, [c.country.addr(), out]))?;
    let upgrades = gov::AVAILABLE.target().call(m, [c.country.addr()])? as i32;
    let upgrades_available = Tip::from(localized(m, c"N_REFORM_UPGRADES_AVAILABLE_TOOLTIP", [(c"UPGRADES", Integer(upgrades))])?);
    let upgrades_next = reform_tips::next_upgrade_tip(m, c.country.addr())?;
    Ok(GovernmentTips {
        name,
        reform_type,
        reform_progress: Tip::from(text(progress_tip)?),
        upgrades_available,
        upgrades_next,
        rank: rank_tips(m, rank)?,
        cultures: cultures_tip,
        cultures_icon: icon,
        capacity_tip: capacity(m, c)?,
        absolutism: absolutism.current,
        max_absolutism: absolutism.maximum,
        zeal: zeal.current,
        max_zeal: zeal.maximum,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_preserves_encounter_order_across_promotions_and_cores_without_repeating_the_primary() {
        let [a, b, c, d] = (*b"ABCD").map(|id| Culture::from_addr(usize::from(id)).unwrap());
        let cores = [Some(a), Some(b), None, Some(d), Some(b)].into_iter().map(Ok);
        let tip = icon_list(text(b"A").unwrap(), a, &[d, a, c], cores, |item| text([item.addr() as u8])).unwrap();
        assert!(tip.main.is_empty());
        assert_eq!(tip.delayed.as_bytes(), b"A\nD\nC\nB\n");
    }

    #[test]
    fn label_sorts_game_text_and_keeps_distinct_cultures_with_the_same_name() {
        let mut out = vec![b'#'];
        let names = [b"\xe9".to_vec(), b"AB".to_vec(), b"A".to_vec(), b"A".to_vec()];
        sorted_names(&mut out, names.into_iter().map(Ok)).unwrap();
        assert_eq!(out, b"#\xa7Y\n   A\n   A\n   AB\n   \xe9\xa7!");
    }

    #[test]
    fn culture_list_accounts_for_color_and_indentation_in_the_text_limit() {
        let mut out = vec![0; MAX_GAME_TEXT_BYTES - 9];
        sorted_names(&mut out, std::iter::once(Ok(vec![1]))).unwrap();
        assert_eq!(out.len(), MAX_GAME_TEXT_BYTES);
        assert!(append(&mut out, b"\n").is_err());
        assert!(sorted_names(&mut out, std::iter::once(Ok(vec![1]))).is_err());
    }

    #[test]
    fn absolutism_skips_empty_effects_and_retains_the_games_own_newlines() {
        assert_eq!(absolutism_main(b"A", b"", b"B").unwrap().as_bytes(), b"\xa7YA\xa7!\nB");
        assert_eq!(absolutism_main(b"A", b"C\n", b"B").unwrap().as_bytes(), b"\xa7YA\xa7!\nC\n\nB");
    }

    #[test]
    fn zeal_adds_a_separator_only_to_an_unterminated_nonempty_heading() {
        for (heading, expected) in [(b"".as_slice(), b"B".as_slice()), (b"A", b"A\r\nB"), (b"A\n", b"A\nB")] {
            assert_eq!(zeal_main(heading.to_vec(), b"\r\n", b"B").unwrap().as_bytes(), expected);
        }
    }
}
