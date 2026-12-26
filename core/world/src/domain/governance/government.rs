use super::{cultures as cu, mechanics as mech, reforms as r, *};
use crate::{
    domain::{
        development,
        internal::expansion::PROVOKE_DLC,
        mechanics::{AGE_ABSOLUTISM, REVOLUTION},
        CheckedCall, REFORMS,
    },
    modifiers, thousandths,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::COUNTRY_NAME, Culture},
    points::GameFunction,
};

const SPRITE: usize = 0x50;
const TEMPLATE: usize = 0x70;
pub(super) const GROUP: GameFunction<1> = GameFunction::at(0x2fc810);
pub(super) const DEVELOPMENT: GameFunction<4> = GameFunction::at(0x2fcfa0);
const ASSIMILATION: GameFunction<1> = GameFunction::at(0x7b30d0);
pub(super) static REFORM_SPRITE: CheckedCall<2> = CheckedCall::direct(0x105a9e7, "e8 54 bc ff ff", "reform sprite name");
static LEVEL: CheckedCall<1> = CheckedCall::direct(0x1057c93, "e8 b8 9e 75 ff", "current reform tier");
static AVAILABLE: CheckedCall<1> = CheckedCall::direct(0x1057cfb, "e8 50 36 3b ff", "available reform upgrades");
static ZEAL: CheckedCall<1> = CheckedCall::direct(0xf35fd6, "e8 85 88 87 ff", "government uses revolutionary zeal");
static MAX_ZEAL: CheckedCall<3> = CheckedCall::direct(0xf363de, "e8 fd f4 4c ff", "maximum revolutionary zeal");
pub(super) const CORES: usize = 0x1378;
pub(super) const COLONIAL: usize = 0x8a0;
pub(super) const VALID: usize = 0x40;
pub(super) const MEMBERS: usize = 0x10;
pub(super) const NAME: usize = 0x58;
const REVOLUTIONARY_ZEAL: usize = 0x60;
const MAX_ABSOLUTISM: usize = 0x113;
const TYPE_REFORMS: usize = 0x78;
const RANK_SIZE: usize = 0x150;
const SPREAD_ACTIVE: usize = 0x28;
const REVOLUTIONARY_DEVELOPMENT: usize = 0xe30;
static GOVERNMENT_NAME: CheckedCall<1> = CheckedCall::direct(0xf379d0, "e8 8b 00 3e ff", "Government name at the current rank");
static TYPE_FRAME: CheckedCall<1> = CheckedCall::direct(0xf37a6f, "e8 fc 55 87 ff", "Government type icon");
static RANKS: CheckedCall<0> = CheckedCall::direct(0xf3739a, "e8 21 8e 86 ff", "Government rank definitions");
static REVOLUTIONARY: CheckedCall<1> = CheckedCall::direct(0xf36493, "e8 38 27 49 ff", "Revolutionary government");
static EMBRACE: CheckedCall<3> = CheckedCall::direct(0xf364fb, "e8 40 47 b5 ff", "Can embrace the Revolution");
static SHOW_CLAIM: CheckedCall<2> = CheckedCall::direct(0xf36718, "e8 23 4f b5 ff", "Show claim to the Revolution");
static CAN_CLAIM: CheckedCall<3> = CheckedCall::direct(0xf36729, "e8 a2 4f b5 ff", "Can claim the Revolution");
// The icon uses the government's base type. Its tooltip tests the active
// reform stack in order, including the game's spelling of the republic key.
static TYPE_TIPS: [(CheckedCall<1>, &str); 6] = [
    (CheckedCall::direct(0xf3aaa6, "e8 75 1e 87 ff", "Nomad government tooltip"), "WE_HAVE_GOV_NOMADS"),
    (CheckedCall::direct(0xf3ab37, "e8 d4 17 87 ff", "Tribal government tooltip"), "WE_HAVE_GOV_TRIBAL"),
    (CheckedCall::direct(0xf3ab4f, "e8 bc 15 87 ff", "Religious government tooltip"), "WE_HAVE_GOV_RELIGIOUS"),
    (CheckedCall::direct(0xf3ab67, "e8 c4 16 87 ff", "Republic tooltip"), "WE_HAVE_GOV_REBUBLIC"),
    (CheckedCall::direct(0xf3ab7f, "e8 1c 16 87 ff", "Monarchy tooltip"), "WE_HAVE_GOV_MONARCHY"),
    (CheckedCall::direct(0xf3ab97, "e8 44 18 87 ff", "Dictatorship tooltip"), "WE_HAVE_GOV_DICTATORSHIP"),
];
pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        GOVERNMENT_NAME.point(),
        TYPE_FRAME.point(),
        RANKS.point(),
        REVOLUTIONARY.point(),
        EMBRACE.point(),
        SHOW_CLAIM.point(),
        CAN_CLAIM.point(),
        Point::keep(0xf360b1, "80 b9 e8 00 00 00 00", "Age permits absolutism").uses(&[AGE_ABSOLUTISM]),
        Point::keep(0xf37a6b, "48 83 c1 78", "Government type reforms").uses(&[TYPE_REFORMS]),
        Point::keep(0xf373aa, "3b 48 14", "Highest government rank").uses(&[containers::ARRAY_COUNT]),
        Point::keep(0xf373af, "4c 69 e9 50 01 00 00 4c 03 68 08", "Government rank record").uses(&[RANK_SIZE, containers::ARRAY_DATA]),
        Point::keep(0xf376b6, "49 8b 95 f8 00 00 00", "Rank modifier descriptions").uses(&[development::DESCRIPTIONS]),
        Point::keep(0xf364cd, "48 8d 0d 70 9a 40 01", "Emperor DLC for revolution spread").uses(&[PROVOKE_DLC]),
        Point::keep(0xf364e8, "80 78 28 00", "Active revolution spread").uses(&[SPREAD_ACTIVE]),
        Point::keep(0xf365c3, "49 63 8d 30 0e 00 00", "Development with revolution spread").uses(&[REVOLUTIONARY_DEVELOPMENT]),
        ZEAL.point(),
        LEVEL.point(),
        REFORM_SPRITE.point(),
        AVAILABLE.point(),
        Point::keep(0x13b41e2, "4c 8b 81 b0 02 00 00 48 8d 56 50", "interaction button sprite key").uses(&[SPRITE]),
        Point::keep(0x13b3f3e, "49 8d 51 70", "custom government interaction row template").uses(&[TEMPLATE]),
        Point::keep(0x13b49da, "6b c2 64", "government power bar scale"),
        MAX_ZEAL.point(),
        Point::keep(GROUP, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9", "effective culture group"),
        Point::keep(DEVELOPMENT, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "culture development in states"),
        Point::keep(ASSIMILATION, "40 53 48 83 ec 60 48 8b 99 d0 01 00 00 48 85 db", "assimilation rule"),
        Point::keep(0x2fc479, "48 8b 99 78 13 00 00", "country cores").uses(&[CORES]),
        Point::keep(0x2fc55e, "48 39 86 88 00 00 00", "culture group").uses(&[Culture::GROUP]),
        Point::keep(0x2fc65b, "48 8b 8e a0 08 00 00 48 8b 01 ff 50 40", "colonial region test").uses(&[COLONIAL, VALID]),
        Point::keep(0xf39c49, "ff 52 40", "effective culture group test").uses(&[VALID]),
        Point::keep(0xf39c62, "48 8b 5b 10", "culture group members").uses(&[MEMBERS]),
        Point::keep(0xf316ca, "48 83 c2 58", "culture group name").uses(&[NAME]),
        Point::keep(0xf36321, "41 8b 45 60", "revolutionary zeal").uses(&[REVOLUTIONARY_ZEAL]),
        Point::keep(0xf361af, "41 b8 13 01 00 00", "maximum absolutism").uses(&[MAX_ABSOLUTISM]),
    ];
    points.extend(TYPE_TIPS.iter().map(|(check, _)| check.point()));
    points
}

fn type_tip(m: &Memory, stack: usize) -> GResult<GameText> {
    for (check, key) in &TYPE_TIPS {
        if check.target().call(m, [stack])? as u8 != 0 {
            return local(m, key);
        }
    }
    Ok(GameText::empty())
}

fn rank_modifiers(m: &Memory, rank: i32) -> GResult<Box<[RankModifier]>> {
    let ranks = RANKS.target().call(m, [])?;
    let index = if (1..=m.i32(ranks + containers::ARRAY_COUNT)?).contains(&rank) { rank as usize } else { 0 };
    let record = m.ptr(ranks + containers::ARRAY_DATA)? + index * RANK_SIZE;
    let descriptions = containers::entries(m, record + development::DESCRIPTIONS, game_string::OBJECT, 256)?;
    let count = development::texture_count(m, record)?.min(3);
    let mut rows = Vec::new();
    for (i, at) in descriptions.into_iter().take(count).enumerate() {
        let texture = development::texture(m, record, i)?;
        let description = text(game_string::read(m, at)?)?;
        rows.push(RankModifier { texture, description });
    }
    Ok(rows.into_boxed_slice())
}

fn revolution(m: &Memory, c: &Ctx) -> GResult<Revolution> {
    let manager = m.ptr(c.world.addr() + REVOLUTION)?;
    if manager == 0 {
        return Ok(Revolution::default());
    }
    let country = c.country.addr();
    let target = Tag(m.u64(manager)?);
    let spread = if crate::commands::movement::SETTING.call(m, [m.at(PROVOKE_DLC)])? as u8 != 0 && m.u8(manager + SPREAD_ACTIVE)? != 0 {
        let total = i64::from(m.i32(country + development::DEVELOPMENT)?);
        let affected = i64::from(m.i32(country + REVOLUTIONARY_DEVELOPMENT)?);
        Some(RevolutionSpread {
            can_embrace: EMBRACE.target().call(m, [manager, country, 0])? as u8 != 0,
            revolutionary: REVOLUTIONARY.target().call(m, [country])? as u8 != 0,
            percent: (affected * 100).checked_div(total).unwrap_or_default() as i32,
        })
    } else {
        None
    };
    Ok(Revolution {
        target: target.index() != 0 && target.index() == c.player.index(),
        show_claim: SHOW_CLAIM.target().call(m, [manager, country])? as u8 != 0,
        can_claim: CAN_CLAIM.target().call(m, [manager, country, 0])? as u8 != 0,
        spread,
    })
}

// The native bar first truncates the three fixed-point values separately.
pub(super) fn percent(value: i32, min: i32, max: i32) -> i32 {
    let start = min / 1000;
    let width = max / 1000 - start;
    if width == 0 {
        0
    } else {
        ((value / 1000 - start) * 100 / width).clamp(0, 100)
    }
}

fn mechanics(m: &Memory, c: &Ctx) -> GResult<Box<[Mechanic]>> {
    let mut result = Vec::new();
    for state in mech::states(m, c.country)? {
        let def = m.ptr(state + mech::state::DEFINITION)?;
        let key = game_string::key(m, def + mech::definition::KEY)?;
        let mut powers = Vec::new();
        let mut bars = std::collections::BTreeMap::new();
        for at in containers::array(m, def + mech::definition::POWERS, mech::MOST)? {
            let entry = mech::POWER.call(m, [state, m.u32(at + mech::power::TOKEN)? as usize])?;
            let value = if entry == 0 { 0 } else { m.i32(entry + mech::VALUE)? };
            let (_, mut s) = game_string::written(m, |out| mech::POWER_NAME.call(m, [at, out, c.country.addr()]))?;
            s.extend(format!(" {} / {}", thousandths(value), thousandths(m.i32(at + mech::power::MAX)?)).bytes());
            let label = text(s)?;
            let percent = percent(value, m.i32(at + mech::power::MIN)?, m.i32(at + mech::power::MAX)?);
            bars.insert(m.u32(at + mech::power::TOKEN)?, PowerBar { label: label.clone(), percent });
            powers.push(label)
        }
        let mut interactions = Vec::new();
        for at in mech::interactions(m, c.player, def)? {
            let name = text(game_string::written(m, |out| mech::INTERACTION_NAME.call(m, [at, out, c.country.addr()]))?.1)?;
            let cmd = mech::written(c.player, &key, &game_string::key(m, at + mech::interaction::KEY)?);
            let action = check(m, |out| mech::MAY_USE.call(m, [at, state, out]), &name, cmd)?;
            let sprite = text(game_string::read(m, at + SPRITE)?)?;
            let template = text(game_string::read(m, at + TEMPLATE)?)?;
            let bar = bars.get(&m.u32(at + mech::interaction::COST_POWER)?).cloned();
            interactions.push(Interaction { name, sprite, template, bar, action })
        }
        result.push(Mechanic { name: local(m, &format!("ability_{key}"))?, powers: powers.into_boxed_slice(), interactions: interactions.into_boxed_slice() })
    }
    Ok(result.into_boxed_slice())
}

pub(in crate::domain) fn government_title(m: &Memory, country: crate::Country) -> GResult<Vec<u8>> {
    Ok(game_string::read(m, GOVERNMENT_NAME.target().call(m, [country.addr()])?)?)
}

pub(in crate::domain) fn government_frame(m: &Memory, kind: usize) -> GResult<i32> {
    Ok(TYPE_FRAME.target().call(m, [kind + TYPE_REFORMS])? as i32)
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Government> {
    let at = c.country.addr();
    let gov = c.country.government(m)?;
    if gov == 0 {
        return Err("country has no government".to_string().into());
    }
    let name = text(government_title(m, c.country)?)?;
    let type_frame = government_frame(m, m.ptr(gov + r::TYPE)?)? as u8;
    let rank = m.i32(at + r::RANK)?;
    let upgrade = rank::upgrade(m, c, rank)?;
    let strengthen = rank::strengthen(m, c)?;
    let value = m.i32(at + r::REFORM_PROGRESS)?;
    let mut cost = 0i32;
    r::SELECT_COST.call(m, [gov, (&raw mut cost) as usize, usize::MAX])?;
    let level = LEVEL.target().call(m, [gov + r::STACK])? as i32;
    let available = AVAILABLE.target().call(m, [at])? as i32;
    let tiers = reform_tips::tiers(m, c, gov, level + available)?;
    let complete = level as usize == tiers.len();
    let progress_percent = if complete || cost <= 0 { 100 } else { (i64::from(value) * 100 / i64::from(cost)).clamp(0, 100) as i32 };
    let progress = if complete {
        text((value / 1000).to_string())?
    } else if cost == 0 {
        local(m, "REFORM_ENACT_FOR_FREE")?
    } else {
        text(format!("{}/{}", value / 1000, cost / 1000))?
    };
    let available =
        text(game_string::localized_with(m, c"N_REFORM_UPGRADES_AVAILABLE".as_ptr() as usize, &[(c"UPGRADES", available.to_string().as_bytes())])?)?;
    let assimilation = m.i32(ASSIMILATION.call(m, [gov + r::STACK])? + containers::ARRAY_COUNT)? != 0;
    let lists = rank::lists(m, c, assimilation)?;
    let primary = match c.country.primary_culture(m)? {
        Some(p) => {
            let mut name = game_string::read(m, p.addr() + cu::culture::NAME)?;
            let group = p.group(m)?;
            if group != 0 {
                name.extend(b" (");
                name.extend(game_string::read(m, group + NAME)?);
                name.push(b')');
            }
            text(name)?
        }
        None => GameText::empty(),
    };
    let slots = loc(
        m,
        c"ACCEPTED_CULTURES_COUNT",
        &[(c"CURR", m.i32(at + cu::SLOTS_USED)?.to_string().as_bytes()), (c"MAX", (cu::SLOTS_MAX.call(m, [at, 0])? as i32).to_string().as_bytes())],
    )?;
    let zeal = ZEAL.target().call(m, [REFORMS.target().call(m, [at])?])? as u8 != 0;
    let mut maximum = 0i32;
    let authority = if zeal {
        MAX_ZEAL.target().call(m, [at, (&raw mut maximum) as usize, 0])?;
        m.i32(at + REVOLUTIONARY_ZEAL)?
    } else {
        maximum = modifiers::value(m, modifiers::values(m, at)?, MAX_ABSOLUTISM as i32)?;
        c.country.absolutism(m)?
    };
    let authority_enabled = zeal
        || authority > 0
        || match c.world.age(m)? {
            Some(age) => m.u8(age.addr() + AGE_ABSOLUTISM)? != 0,
            None => false,
        };
    let country_name = game_string::read(m, COUNTRY_NAME.call(m, [&raw const c.player.0 as usize, 0, 0, 0])?)?;
    Ok(Government {
        name,
        type_frame: i32::from(type_frame),
        type_tip: type_tip(m, gov + r::STACK)?,
        rank_modifiers: rank_modifiers(m, rank)?,
        revolution: revolution(m, c)?,
        rank,
        upgrade,
        strengthen,
        progress,
        assimilation,
        primary,
        slots,
        zeal,
        authority_enabled,
        authority: if authority_enabled { text((authority / 1000).to_string())? } else { text("?")? },
        maximum: if authority_enabled { text(thousandths(maximum).to_string())? } else { text("?")? },
        accepted: lists.first.into_boxed_slice(),
        other: lists.second.into_boxed_slice(),
        tiers,
        available,
        next_upgrade: reform_tips::next_upgrade(m, at)?,
        expand: court::expand_administration(m, c)?,
        progress_percent,
        change: rank::change(m, c)?,
        sort_name: local(m, "SORT_BY_NAME")?,
        sort_development: local(m, "SORT_BY_DEVELOPMENT")?,
        sort_group: local(m, "SORT_BY_PRIMARY_CULTURE_GROUP")?,
        modifier_description: loc(m, c"MODIFIERS_IN_COUNTRY", &[(c"COUNTRY", &country_name)])?,
        modifiers: stats::capture(m, c)?,
        mechanics: mechanics(m, c)?,
    })
}
