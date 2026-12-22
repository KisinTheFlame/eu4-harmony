use super::{cultures as cu, mechanics as mech, reforms as r, *};
use crate::{
    conditions,
    domain::{CheckedCall, REFORMS},
    modifiers, power, thousandths,
};
use eu4_harmony_core_native::{containers, objects::Culture, points::GameFunction};
use eu4_harmony_remote::{choices::PowerKind, cultures::CultureActionKind};

const SPRITE: usize = 0x50;
const TEMPLATE: usize = 0x70;
const GROUP: GameFunction<1> = GameFunction::at(0x2fc810);
const DEVELOPMENT: GameFunction<4> = GameFunction::at(0x2fcfa0);
const ASSIMILATION: GameFunction<1> = GameFunction::at(0x7b30d0);
static REFORM_SPRITE: CheckedCall<2> = CheckedCall::direct(0x105a9e7, "e8 54 bc ff ff", "reform sprite name");
static LEVEL: CheckedCall<1> = CheckedCall::direct(0x1057c93, "e8 b8 9e 75 ff", "current reform tier");
static AVAILABLE: CheckedCall<1> = CheckedCall::direct(0x1057cfb, "e8 50 36 3b ff", "available reform upgrades");
static ZEAL: CheckedCall<1> = CheckedCall::direct(0xf35fd6, "e8 85 88 87 ff", "government uses revolutionary zeal");
static MAX_ZEAL: CheckedCall<3> = CheckedCall::direct(0xf363de, "e8 fd f4 4c ff", "maximum revolutionary zeal");
const CORES: usize = 0x1378;
const CULTURE_GROUP: usize = 0x88;
const COLONIAL: usize = 0x8a0;
const VALID: usize = 0x40;
const MEMBERS: usize = 0x10;
const NAME: usize = 0x58;
const REVOLUTIONARY_ZEAL: usize = 0x60;
const MAX_ABSOLUTISM: usize = 0x113;
pub(super) fn points() -> Vec<Point> {
    vec![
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
        Point::keep(0x2fc55e, "48 39 86 88 00 00 00", "culture group").uses(&[CULTURE_GROUP]),
        Point::keep(0x2fc65b, "48 8b 8e a0 08 00 00 48 8b 01 ff 50 40", "colonial region test").uses(&[COLONIAL, VALID]),
        Point::keep(0xf39c49, "ff 52 40", "effective culture group test").uses(&[VALID]),
        Point::keep(0xf39c62, "48 8b 5b 10", "culture group members").uses(&[MEMBERS]),
        Point::keep(0xf316ca, "48 83 c2 58", "culture group name").uses(&[NAME]),
        Point::keep(0xf36321, "41 8b 45 60", "revolutionary zeal").uses(&[REVOLUTIONARY_ZEAL]),
        Point::keep(0xf361af, "41 b8 13 01 00 00", "maximum absolutism").uses(&[MAX_ABSOLUTISM]),
    ]
}

struct Lists {
    first: Vec<CultureRow>,
    second: Vec<CultureRow>,
}
fn valid(m: &Memory, at: usize) -> GResult<bool> {
    Ok(at != 0 && m.call(m.vslot(at, VALID)?, &[at])? as u8 != 0)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Membership {
    Automatic,
    Promoted,
    Other,
}
fn row(m: &Memory, c: &Ctx, item: Culture, membership: Membership) -> GResult<CultureRow> {
    let at = item.addr();
    let country = c.country.addr();
    let id = m.i32(at + cu::culture::INDEX)?;
    let mut whole = 0i32;
    let mut share = 0i32;
    DEVELOPMENT.call(m, [country, at, (&raw mut whole) as usize, (&raw mut share) as usize])?;
    let name = text(game_string::read(m, at + cu::culture::NAME)?)?;
    let primary = c.country.primary_culture(m)?;
    let accepted = cu::accepts(m, c.country, item)?;
    let status = if primary == Some(item) {
        3
    } else if accepted {
        2
    } else if primary.is_some_and(|p| m.ptr(p.addr() + CULTURE_GROUP) == m.ptr(at + CULTURE_GROUP)) {
        1
    } else {
        0
    };
    let button = |kind| -> GResult<Action> {
        let (can, why) = game_string::written(m, |out| match kind {
            CultureActionKind::SetPrimary => cu::MAY_SET_PRIMARY.call(m, [country, at, out]),
            CultureActionKind::Promote => cu::MAY_PROMOTE.call(m, [country, at, out, 0]),
            CultureActionKind::Demote => cu::MAY_DEMOTE.call(m, [country, at, out]),
        })?;
        let cost = power::Spending::new(m, cu::spending(kind), PowerKind::Dip, id)?.cost(m, c.player)?;
        let tooltip = lines(&[name.as_bytes(), &why, &[cost.to_string().as_bytes(), b" \xa3dip\xa3"].concat()])?;
        action(can as u8 != 0, tooltip, cu::written(c.player, kind, id))
    };
    // Native select and demote controls are present only for explicit
    // promotions. A cultural union can accept an entire group.
    let promoted = membership == Membership::Promoted && primary != Some(item);
    Ok(CultureRow {
        id,
        whole,
        dev: text(format!("{whole} ({}%)", share / 10))?,
        status,
        primary: promoted.then(|| button(CultureActionKind::SetPrimary)).transpose()?,
        promote: (membership == Membership::Other).then(|| button(CultureActionKind::Promote)).transpose()?,
        demote: promoted.then(|| button(CultureActionKind::Demote)).transpose()?,
        name,
    })
}

fn lists(m: &Memory, c: &Ctx, assimilation: bool) -> GResult<Lists> {
    let country = c.country;
    let map = crate::province_array(m, c.world)?;
    let mut first = Vec::new();
    let mut second = Vec::new();
    if assimilation {
        let data = country.owned(m)?;
        let mut seen = std::collections::HashSet::new();
        let mut groups = Vec::new();
        for i in 0..containers::bounded(country.owned_count(m)?, crate::MAX_PROVINCES)? {
            let Some(p) = map.get(m.u32(data + i * 4)? as usize) else { continue };
            if valid(m, m.ptr(p.addr() + COLONIAL)?)? {
                continue;
            }
            let Some(item) = p.culture(m)? else { continue };
            if !seen.insert(item.addr()) {
                continue;
            }
            let entry = row(m, c, item, Membership::Automatic)?;
            let group = m.ptr(item.addr() + CULTURE_GROUP)?;
            if group != 0 && !groups.contains(&group) {
                groups.push(group)
            }
            first.push(entry)
        }
        for (id, group) in groups.into_iter().enumerate() {
            let mut whole = 0i32;
            for node in containers::chain(m, m.ptr(group + MEMBERS)?, cu::ACCEPTED_NEXT, 10000)? {
                let mut n = 0i32;
                let mut share = 0i32;
                DEVELOPMENT.call(m, [country.addr(), m.ptr(node)?, (&raw mut n) as usize, (&raw mut share) as usize])?;
                whole = whole.saturating_add(n)
            }
            second.push(CultureRow {
                id: id as i32,
                name: text(game_string::read(m, group + NAME)?)?,
                whole,
                dev: text(whole.to_string())?,
                status: 0,
                primary: None,
                promote: None,
                demote: None,
            })
        }
    } else {
        let group = GROUP.call(m, [country.addr()])?;
        let mut accepted = Vec::new();
        let primary = country.primary_culture(m)?;
        let promoted = cu::promoted(m, country)?;
        if valid(m, group)? {
            for node in containers::chain(m, m.ptr(group + MEMBERS)?, cu::ACCEPTED_NEXT, 10000)? {
                if let Some(item) = Culture::from_addr(m.ptr(node)?) {
                    accepted.push(item)
                }
            }
        } else {
            accepted.extend(primary)
        }
        for &item in &promoted {
            if !accepted.contains(&item) {
                accepted.push(item)
            }
        }
        for item in accepted {
            let membership =
                if promoted.contains(&item) && m.ptr(item.addr() + CULTURE_GROUP)? != group { Membership::Promoted } else { Membership::Automatic };
            first.push(row(m, c, item, membership)?)
        }
        let mut seen = std::collections::HashSet::new();
        for node in containers::chain(m, m.ptr(country.addr() + CORES)?, cu::ACCEPTED_NEXT, crate::MAX_PROVINCES)? {
            let Some(p) = map.get(m.u32(node)? as usize) else { continue };
            if p.owner(m)?.index() != c.player.index() {
                continue;
            }
            let Some(item) = p.culture(m)? else { continue };
            if Some(item) != primary && !promoted.contains(&item) && m.ptr(item.addr() + CULTURE_GROUP)? != group && seen.insert(item.addr()) {
                second.push(row(m, c, item, Membership::Other)?)
            }
        }
    }
    Ok(Lists { first, second })
}

fn tiers(m: &Memory, c: &Ctx, gov: usize) -> GResult<Box<[Tier]>> {
    let adopted = r::adopted(m, gov)?;
    let mut tiers = Vec::new();
    for (i, (key, options)) in r::tiers(m, gov)?.into_iter().enumerate() {
        let change = options.iter().any(|at| adopted.contains(at));
        let mut cost = 0i32;
        if change {
            cost = m.i32(m.at(r::CHANGE_COST))?
        } else {
            r::SELECT_COST.call(m, [gov, (&raw mut cost) as usize, i])?;
        }
        let mut reforms = Vec::new();
        for at in options {
            let selected = adopted.contains(&at);
            if !selected && !conditions::holds(m, at + r::POTENTIAL, c.player, 0)? {
                continue;
            }
            let addr = at + r::REFORM_KEY;
            let key = game_string::key(m, addr)?;
            let name = local(m, &key)?;
            let enabled = !selected
                && (if change { r::CAN_CHANGE.call(m, [c.country.addr(), addr, 0])? } else { r::CAN_SELECT.call(m, [c.country.addr(), addr])? }) as u8 != 0;
            let cmd = if change { r::written_change(c.player, &key, i) } else { r::written_select(c.player, &key) };
            let why = if selected || enabled { Vec::new() } else { conditions::Scope::new(m, c.player, 0)?.formatted_lines(at + r::TRIGGER)? };
            let tip = lines(&[name.as_bytes(), local(m, &format!("{key}_desc"))?.as_bytes(), thousandths(cost).to_string().as_bytes(), &why])?;
            let sprite = text(game_string::written(m, |out| REFORM_SPRITE.target().call(m, [at, out]))?.1)?;
            reforms.push(Reform { name, sprite, selected, action: action(enabled, tip, cmd)? })
        }
        tiers.push(Tier { name: local(m, &key)?, reforms: reforms.into_boxed_slice() })
    }
    Ok(tiers.into_boxed_slice())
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

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Government> {
    let at = c.country.addr();
    let gov = c.country.government(m)?;
    if gov == 0 {
        return Err("country has no government".to_string().into());
    }
    let name = local(m, &game_string::key(m, m.ptr(gov + r::TYPE)? + r::TYPE_KEY)?)?;
    let rank = m.i32(at + r::RANK)?;
    let upgrade = check(m, |out| r::CAN_RAISE.call(m, [at, out]), &name, r::written_rank(c.player, rank + 1))?;
    let cost = power::Spending::new(m, r::STRENGTHEN, PowerKind::Mil, 0)?.cost(m, c.player)?;
    let strengthen = check(
        m,
        |out| r::CAN_STRENGTHEN.call(m, [at, out]),
        &text([cost.to_string().as_bytes(), b" \xa3mil\xa3"].concat())?,
        power::written(c.player.letters(), r::STRENGTHEN, PowerKind::Mil, 0),
    )?;
    let value = m.i32(at + r::REFORM_PROGRESS)?;
    let mut cost = 0i32;
    r::SELECT_COST.call(m, [gov, (&raw mut cost) as usize, usize::MAX])?;
    let tiers = tiers(m, c, gov)?;
    let complete = LEVEL.target().call(m, [gov + r::STACK])? as u32 as usize == tiers.len();
    let progress_percent = if complete || cost <= 0 { 100 } else { (i64::from(value) * 100 / i64::from(cost)).clamp(0, 100) as i32 };
    let progress = if complete { text((value / 1000).to_string())? } else { text(format!("{} / {}", value / 1000, cost / 1000))? };
    let available = AVAILABLE.target().call(m, [at])? as i32;
    let available =
        text(game_string::localized_with(m, c"N_REFORM_UPGRADES_AVAILABLE".as_ptr() as usize, &[(c"UPGRADES", available.to_string().as_bytes())])?)?;
    let assimilation = m.i32(ASSIMILATION.call(m, [gov + r::STACK])? + containers::ARRAY_COUNT)? != 0;
    let lists = lists(m, c, assimilation)?;
    let primary = match c.country.primary_culture(m)? {
        Some(p) => text(game_string::read(m, p.addr() + cu::culture::NAME)?)?,
        None => GameText::empty(),
    };
    let slots = text(format!("{} / {}", m.i32(at + cu::SLOTS_USED)?, cu::SLOTS_MAX.call(m, [at, 0])? as i32))?;
    let zeal = ZEAL.target().call(m, [REFORMS.target().call(m, [at])?])? as u8 != 0;
    let mut maximum = 0i32;
    let authority = if zeal {
        MAX_ZEAL.target().call(m, [at, (&raw mut maximum) as usize, 0])?;
        m.i32(at + REVOLUTIONARY_ZEAL)?
    } else {
        maximum = modifiers::value(m, modifiers::values(m, at)?, MAX_ABSOLUTISM as i32)?;
        c.country.absolutism(m)?
    };
    let mut modifiers = Vec::new();
    for (index, item) in modifiers::named_modifiers(m, c.country.named_modifiers().read(m, containers::MOST)?, false)?.into_iter().enumerate() {
        modifiers.push(Modifier { index: index as i32, text: local(m, &item.key)? })
    }
    Ok(Government {
        name,
        rank,
        upgrade,
        strengthen,
        progress,
        assimilation,
        primary,
        slots,
        zeal,
        authority: text((authority / 1000).to_string())?,
        maximum: text(thousandths(maximum).to_string())?,
        accepted: lists.first.into_boxed_slice(),
        other: lists.second.into_boxed_slice(),
        tiers,
        available,
        progress_percent,
        modifier_summary: lines(&modifiers.iter().map(|item| item.text.as_bytes()).collect::<Vec<_>>())?,
        modifiers: modifiers.into_boxed_slice(),
        mechanics: mechanics(m, c)?,
    })
}
