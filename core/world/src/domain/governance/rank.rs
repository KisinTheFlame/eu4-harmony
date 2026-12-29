use super::{
    cultures as cu,
    government::{COLONIAL, CORES, DEVELOPMENT, GROUP, MEMBERS, NAME, VALID},
    reforms as r, *,
};
use crate::{
    domain::{development, dialogs::hover::topbar::REFORM_PROGRESS, CheckedCall},
    economy::{localized as fill, Value},
    power,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::STATIC_MODIFIERS, Culture, RouteOptions},
};
use eu4_harmony_remote::{choices::PowerKind, cultures::CultureActionKind};

const KINGDOM_PRESTIGE: usize = 0x233f710;
const EMPIRE_PRESTIGE: usize = 0x233f70c;
const UNION_RANK_LOAD: usize = 0xf3b6a5;
static PRESTIGE_TEXT: CheckedCall<4> = CheckedCall::direct(0xf3b664, "e8 d7 85 7c 00", "Prestige awarded for raising government rank");
const CULTURE_PROVINCE: usize = 0x258;
const GROUP_PROVINCE: usize = 0x270;
const CULTURE_COUNTRY: usize = 0xe0;
const GROUP_COUNTRY: usize = 0xf8;
const FREE_CULTURES: usize = 0x1248;
const BROTHER_CULTURE: usize = 0x190;
const DEMOTE_UNREST_MODIFIER: usize = 0x1c0;
const LOCAL_UNREST_MOD_ID: i32 = 10;
const DEMOTE_UNREST_YEARS: usize = 0x233e28c;
const HAS_VALUES: usize = 0x90;
const DESCRIBE: usize = 0x50;
static PROVINCE_SHARE: CheckedCall<4> = CheckedCall::direct(0xf31730, "e8 1b ed 34 ff", "Owned and total province counts of a culture");
static ASSIMILATED_GROUP: CheckedCall<2> = CheckedCall::direct(0xf318ec, "e8 af ca 87 ff", "Assimilation modifier entry for a culture group");
static REFORM_ASSIMILATION: CheckedCall<1> = CheckedCall::direct(0xf31d99, "e8 12 14 88 ff", "Assimilation entries of a government reform");
const ASSIMILATION_MODIFIER: usize = 0x30;
const GROUP_KEY: usize = 0x38;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf3b63d, "8b 05 cd 40 40 01 83 fe 01 0f 4f 05 bf 40 40 01", "Prestige for the next government rank")
            .uses(&[KINGDOM_PRESTIGE, EMPIRE_PRESTIGE]),
        Point::keep(UNION_RANK_LOAD, "8b 0d d9 2b 40 01", "Rank required for a cultural union"),
        PRESTIGE_TEXT.point(),
        PROVINCE_SHARE.point(),
        ASSIMILATED_GROUP.point(),
        REFORM_ASSIMILATION.point(),
        Point::keep(0xf31907, "49 8d 50 30 48 8d 4d a0", "Assimilation static modifier").uses(&[ASSIMILATION_MODIFIER]),
        Point::keep(0xf31e33, "4d 8d 79 38 48 8d 5f 10", "Culture group and reform keys for assimilation").uses(&[GROUP_KEY, r::REFORM_KEY]),
        Point::keep(0xf2f0cd, "48 81 c1 58 02 00 00", "Culture modifiers for provinces").uses(&[CULTURE_PROVINCE]),
        Point::keep(0xf2f193, "48 81 c1 70 02 00 00", "Culture group modifiers for provinces").uses(&[GROUP_PROVINCE]),
        Point::keep(0xf2f259, "48 81 c1 e0 00 00 00", "Primary culture modifiers for countries").uses(&[CULTURE_COUNTRY]),
        Point::keep(0xf2f322, "48 81 c1 f8 00 00 00", "Primary culture group modifiers for countries").uses(&[GROUP_COUNTRY]),
        Point::keep(0xf2f0f4, "ff 50 50", "Describe culture modifiers").uses(&[DESCRIBE]),
        Point::keep(0xf2f3e8, "49 8b 87 48 12 00 00", "Freely accepted cultures").uses(&[FREE_CULTURES]),
        Point::keep(0xf2f88f, "48 8b b8 90 01 00 00", "Reduced penalties for a related culture").uses(&[BROTHER_CULTURE]),
        Point::keep(0xf30603, "48 8b 88 c0 01 00 00", "Demote culture unrest static modifier").uses(&[DEMOTE_UNREST_MODIFIER]),
        Point::keep(0xf30750, "8b 05 36 db 40 01", "Demote culture unrest duration years").uses(&[DEMOTE_UNREST_YEARS]),
        Point::keep(0xf2f89c, "ff 90 90 00 00 00", "Whether the related culture modifier applies").uses(&[HAS_VALUES]),
    ]
}

pub(super) fn change(m: &Memory, c: &Ctx) -> GResult<Tip> {
    let description = local(m, "GOTO_GOVERNMENT_REFORM_VIEW_DESC")?;
    let (_, progress) = game_string::written(m, |out| REFORM_PROGRESS.call(m, [c.country.addr(), out]))?;
    Ok(Tip::new(local(m, "GOTO_GOVERNMENT_REFORM_VIEW")?, text([description.as_bytes(), b"\n\n", &progress].concat())?))
}

pub(super) fn strengthen(m: &Memory, c: &Ctx) -> GResult<Action> {
    // The check writes both the refusal and the successful spending explanation to the main string.
    let (can, main) = game_string::written(m, |out| r::CAN_STRENGTHEN.call(m, [c.country.addr(), out]))?;
    let enabled = can as u8 != 0;
    let tip = text(main)?;
    let mut act = action(enabled, tip.clone(), power::written(c.player.letters(), r::STRENGTHEN, PowerKind::Mil, 0))?;
    if enabled {
        act.confirm = Some(crate::domain::ConfirmPrompt::new(local(m, "STRGOVTTITLE")?, tip));
    }
    Ok(act)
}

fn upgrade_benefits(m: &Memory, c: &Ctx, rank: i32) -> GResult<Vec<u8>> {
    let prestige = m.i32(m.at(if rank > 1 { EMPIRE_PRESTIGE } else { KINGDOM_PRESTIGE }))?;
    let (_, amount) = game_string::written(m, |out| PRESTIGE_TEXT.target().call(m, [out, std::ptr::from_ref(&prestige) as usize, 0, 0]))?;
    let mut explanation = [
        local(m, "UPGRADE_GOVERNMENT")?.as_bytes(),
        b" \xa7Y",
        local(m, &format!("RANK_{}", rank + 1))?.as_bytes(),
        b"\xa7! ",
        local(m, "RANK")?.as_bytes(),
        b". ",
        loc(m, c"UPGRADE_GOVERNMENT_PRESTIGE", &[(c"AMT", &amount)])?.as_bytes(),
    ]
    .concat();
    // Follow this checked RIP-relative load of the same define as the economy page.
    let end = m.at(UNION_RANK_LOAD) + 6;
    let union_rank = m.i32(end.wrapping_add_signed(m.i32(end - 4)? as isize))?;
    if union_rank >= 0 && rank + 1 == union_rank {
        if let Some(primary) = c.country.primary_culture(m)? {
            let group = game_string::read(m, primary.group(m)? + NAME)?;
            explanation.extend(loc(m, c"UPGRADE_GOVERNMENT_CULTURAL_UNION", &[(c"NAME", &group)])?.as_bytes());
        }
    }
    Ok(explanation)
}

pub(super) fn upgrade(m: &Memory, c: &Ctx, rank: i32) -> GResult<Action> {
    let rank_name = local(m, &format!("RANK_{rank}"))?;
    let current = loc(m, c"CURRENT_GOVERNMENT_RANK_US", &[(c"RANK", rank_name.as_bytes())])?;
    let main = text([&b"\xa7Y"[..], local(m, "UPGRADE_GOV_RANK")?.as_bytes(), b"\xa7!\n", current.as_bytes()].concat())?;
    let (can, why) = game_string::written(m, |out| r::CAN_RAISE.call(m, [c.country.addr(), out]))?;
    let enabled = can as u8 != 0;
    let mut delayed = if enabled { upgrade_benefits(m, c, rank)? } else { why };
    delayed.push(b'\n');
    delayed.extend(
        loc(
            m,
            c"CURRENT_GOVERNMENT_RANK_DESC",
            &[(c"RANK1", local(m, "RANK_1")?.as_bytes()), (c"RANK2", local(m, "RANK_2")?.as_bytes()), (c"RANK3", local(m, "RANK_3")?.as_bytes())],
        )?
        .as_bytes(),
    );
    action(enabled, Tip::new(main, text(delayed)?), r::written_rank(c.player, rank + 1))
}

pub(super) struct Lists {
    pub(super) first: Vec<CultureRow>,
    pub(super) second: Vec<CultureRow>,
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

fn describe(m: &Memory, at: usize, compact: bool) -> GResult<Vec<u8>> {
    let method = m.vslot(at, DESCRIBE)?;
    Ok(game_string::written(m, |out| m.call(method, &[at, out, 0, 0, usize::from(compact), RouteOptions::NO_TAG as usize, 0]))?.1)
}

fn append_line(buffer: &mut Vec<u8>, line: &[u8]) {
    buffer.extend(line);
    if !buffer.is_empty() && !buffer.ends_with(b"\n") {
        buffer.push(b'\n');
    }
}

fn culture_name(m: &Memory, c: &Ctx, item: Culture, name: &GameText, group_name: &[u8]) -> GResult<Tip> {
    let mut main = Vec::new();
    let group = item.group(m)?;
    let title = loc(m, c"CULTURE_VIEW_IS_IN_GROUP", &[(c"NAME", name.as_bytes()), (c"GROUP", group_name)])?;
    append_line(&mut main, title.as_bytes());
    for (set, source, key) in [
        (item.addr() + CULTURE_PROVINCE, name.as_bytes(), c"CUL_BENEFIT_PROV_X"),
        (group + GROUP_PROVINCE, group_name, c"CUL_BENEFIT_PROV_X"),
        (item.addr() + CULTURE_COUNTRY, name.as_bytes(), c"CUL_BENEFIT_COUNTRY"),
        (group + GROUP_COUNTRY, group_name, c"CUL_BENEFIT_COUNTRY"),
    ] {
        let modifiers = describe(m, set, true)?;
        if !modifiers.is_empty() {
            let line = loc(m, key, &[(c"CUL", source), (c"EFF", &modifiers)])?;
            append_line(&mut main, line.as_bytes());
        }
    }
    for node in containers::chain(m, m.ptr(c.country.addr() + FREE_CULTURES)?, cu::ACCEPTED_NEXT, 10_000)? {
        if m.ptr(node)? == item.addr() {
            append_line(&mut main, local(m, "FREELY_ACCEPTED_CULTURE_DESC")?.as_bytes());
            break;
        }
    }
    Ok(Tip::from(text(main)?))
}

fn related_penalties(m: &Memory) -> GResult<GameText> {
    let set = m.ptr(STATIC_MODIFIERS.call(m, [])? + BROTHER_CULTURE)?;
    if set != 0 && m.call(m.vslot(set, HAS_VALUES)?, &[set])? as u8 != 0 {
        text(describe(m, set, false)?)
    } else {
        Ok(GameText::empty())
    }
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
    let group = item.group(m)?;
    let group_name = game_string::read(m, group + NAME)?;
    let related = primary.filter(|p| *p != item).map(|p| p.group(m)).transpose()? == Some(group);
    let status = if primary == Some(item) {
        3
    } else if accepted {
        2
    } else if related {
        1
    } else {
        0
    };
    let name_tip = culture_name(m, c, item, &name, &group_name)?;
    let percent = share / 10;
    let dev_tip = Tip::from(loc(m, c"CULTURE_VIEW_DEV_EXPLAIN", &[(c"DEV", whole.to_string().as_bytes()), (c"PERC", percent.to_string().as_bytes())])?);
    let primary_name = if let Some(p) = primary.filter(|_| related) { game_string::read(m, p.addr() + cu::culture::NAME)? } else { Vec::new() };
    let same_group = [(c"NAME", name.as_bytes()), (c"PRIMARY", &primary_name[..])];
    let accepted_tip =
        if related && membership == Membership::Promoted { loc(m, c"CULTURE_VIEW_ACCEPTED_IS_BROTHER", &same_group)? } else { GameText::empty() };
    let grouped = [(c"NAME", name.as_bytes()), (c"GROUP", &group_name[..])];
    let status_tip = match status {
        3 => Tip::from(loc(m, c"CULTURE_VIEW_IS_OUR_PRIMARY_CULTURE", &[(c"NAME", name.as_bytes())])?),
        2 if membership == Membership::Automatic => Tip::from(loc(m, c"CULTURE_VIEW_IS_IN_CULTURAL_UNION", &grouped)?),
        2 => Tip::new(loc(m, c"CULTURE_VIEW_IS_ACCEPTED_CULTURE", &grouped)?, accepted_tip.clone()),
        1 => Tip::new(loc(m, c"CULTURE_VIEW_IS_BROTHER_CULTURE", &same_group)?, related_penalties(m)?),
        _ => Tip::default(),
    };
    // The refresh tests affordability even when the union, rather than a
    // promotion, grants acceptance. Only promoted rows have a command.
    let demote_enabled = accepted && primary != Some(item) && power::cost(m, c.player, cu::DEMOTE, PowerKind::Dip, id)? <= c.country.power_dip(m)?;
    let button = |kind| -> GResult<Action> {
        let title = local(
            m,
            match kind {
                CultureActionKind::SetPrimary => "SELECT_CULTURE",
                CultureActionKind::Promote => "PROMOTE_CULTURE",
                CultureActionKind::Demote => "DEMOTE_CULTURE",
            },
        )?;
        let (can, main) = game_string::written(m, |out| {
            game_string::append_checked(m, out, title.as_bytes())?;
            game_string::append_checked(m, out, b"\n")?;
            match kind {
                CultureActionKind::SetPrimary => cu::MAY_SET_PRIMARY.call(m, [country, at, out]),
                CultureActionKind::Promote => cu::MAY_PROMOTE.call(m, [country, at, out, 0]),
                CultureActionKind::Demote => cu::MAY_DEMOTE.call(m, [country, at, out]),
            }
        })?;
        let delayed = if matches!(kind, CultureActionKind::Demote) { accepted_tip.clone() } else { GameText::empty() };
        let tooltip = Tip::new(crate::domain::internal::tooltip::trim(m, &main)?, delayed);
        // The row compares diplomatic points to the spending cost for
        // demotion. Its tooltip still comes from the culture check.
        let enabled = if matches!(kind, CultureActionKind::Demote) { demote_enabled } else { can as u8 != 0 };
        let mut act = action(enabled, tooltip, cu::written(c.player, kind, id))?;
        if enabled {
            let prompt = match kind {
                CultureActionKind::SetPrimary => {
                    let cost = power::cost(m, c.player, cu::SET_PRIMARY, PowerKind::Dip, id)?;
                    crate::domain::ConfirmPrompt::new(
                        local(m, "SELECT_CULTURE_CONFIRM_TITLE")?,
                        fill(m, c"SELECT_CULTURE_CONFIRM_DESC", [(c"NAME", Value::Text(name.as_bytes())), (c"COST", Value::Integer(cost))])?,
                    )
                }
                CultureActionKind::Promote => {
                    let cost = power::cost(m, c.player, cu::PROMOTE, PowerKind::Dip, id)?;
                    crate::domain::ConfirmPrompt::new(
                        local(m, "PROMOTE_CULTURE_CONFIRM_TITLE")?,
                        fill(m, c"PROMOTE_CULTURE_CONFIRM_DESC", [(c"NAME", Value::Text(name.as_bytes())), (c"COST", Value::Integer(cost))])?,
                    )
                }
                CultureActionKind::Demote => {
                    let cost = power::cost(m, c.player, cu::DEMOTE, PowerKind::Dip, id)?;
                    let set = m.ptr(STATIC_MODIFIERS.call(m, [])? + DEMOTE_UNREST_MODIFIER)?;
                    let raw_unrest = if set == 0 { 0 } else { crate::modifiers::value(m, set, LOCAL_UNREST_MOD_ID)? };
                    let (_, unrest) =
                        game_string::written(m, |out| crate::domain::mechanics::SIGNED_BALANCE.call(m, [out, &raw const raw_unrest as usize, 0, 0, 0]))?;
                    let years = m.i32(m.at(DEMOTE_UNREST_YEARS))?;
                    crate::domain::ConfirmPrompt::new(
                        local(m, "DEMOTE_CULTURE_CONFIRM_TITLE")?,
                        fill(
                            m,
                            c"DEMOTE_CULTURE_CONFIRM_DESC",
                            [
                                (c"NAME", Value::Text(name.as_bytes())),
                                (c"COST", Value::Integer(cost)),
                                (c"UNREST", Value::Text(&unrest)),
                                (c"YEARS", Value::Integer(years)),
                            ],
                        )?,
                    )
                }
            };
            act.confirm = Some(prompt);
        }
        Ok(act)
    };
    // Native select and demote controls are present only for explicit
    // promotions. A cultural union can accept an entire group.
    let promoted = membership == Membership::Promoted && primary != Some(item);
    Ok(CultureRow {
        id,
        name_tip,
        dev_tip,
        status_tip,
        whole,
        dev: text(format!("{percent}%"))?,
        demote_frame: if related || primary == Some(item) { 2 } else { 1 },
        demote_enabled,
        status,
        modifier: None,
        primary: promoted.then(|| button(CultureActionKind::SetPrimary)).transpose()?,
        promote: (membership == Membership::Other).then(|| button(CultureActionKind::Promote)).transpose()?,
        demote: promoted.then(|| button(CultureActionKind::Demote)).transpose()?,
        name,
    })
}

fn group_row(m: &Memory, c: &Ctx, gov: usize, adopted: &[usize], id: i32, group: usize) -> GResult<CultureRow> {
    let group_name = game_string::read(m, group + NAME)?;
    let mut owned = 0i32;
    let mut total = 0i32;
    let mut members = loc(m, c"CULTURE_VIEW_GROUP_CONTAINS", &[(c"GROUP", &group_name)])?.into_bytes();
    if !members.is_empty() && !members.ends_with(b"\n") {
        members.push(b'\n');
    }
    for node in containers::chain(m, m.ptr(group + MEMBERS)?, cu::ACCEPTED_NEXT, 10_000)? {
        let culture = m.ptr(node)?;
        if culture == 0 {
            continue;
        }
        let mut counts = [0i32; 2];
        PROVINCE_SHARE.target().call(m, [culture, counts.as_mut_ptr() as usize, c.player.0 as usize, 0])?;
        owned = owned.saturating_add(counts[0]);
        total = total.saturating_add(counts[1]);
        let member_name = game_string::read(m, culture + cu::culture::NAME)?;
        if !member_name.is_empty() {
            let yellow = loc(m, c"YELLOW_TEXT", &[(c"NAME", &member_name)])?;
            append_line(&mut members, yellow.as_bytes());
        }
    }
    let ratio_milli = if total <= 0 { -1 } else { ((i64::from(owned) * 1000) / i64::from(total)) as i32 };
    let percent = if ratio_milli < 0 { 0 } else { (ratio_milli * 100) / 1000 };
    let share_main = fill(
        m,
        c"CULTURE_VIEW_GROUP_NOT_ASSIMILATED",
        [(c"PROVINCES", Value::Integer(total)), (c"OWNED", Value::Integer(owned)), (c"PERC", Value::Fixed(ratio_milli.max(0)))],
    )?;
    let dev_tip = Tip::new(share_main.clone(), text(members)?);
    let assimilated = total > 0 && owned >= total;
    let progress_delayed = if assimilated { GameText::empty() } else { share_main };
    let entry = if gov == 0 { 0 } else { ASSIMILATED_GROUP.target().call(m, [gov + r::STACK, group])? };
    let (name_tip, modifier) = if entry != 0 {
        let mut owner_reform = 0;
        for &reform in adopted {
            let list = REFORM_ASSIMILATION.target().call(m, [reform])?;
            if list != 0 && containers::array(m, list, 256)?.contains(&entry) {
                owner_reform = reform;
                break;
            }
        }
        let (header, desc) = if owner_reform != 0 {
            let reform_key = game_string::key(m, owner_reform + r::REFORM_KEY)?;
            let group_key = game_string::key(m, group + GROUP_KEY)?;
            let title = local(m, &format!("{reform_key}_{group_key}_assimilated"))?;
            let body = local(m, &format!("{reform_key}_{group_key}_assimilated_desc"))?;
            (loc(m, c"ASSIMILATED_CULTURE_HEADER", &[(c"TITLE", title.as_bytes())])?, body)
        } else {
            (loc(m, c"ASSIMILATED_CULTURE_HEADER", &[(c"TITLE", &group_name)])?, GameText::empty())
        };
        let set = entry + ASSIMILATION_MODIFIER;
        let effects = describe(m, set, false)?;
        let mod_tip = Tip::new(lines(&[header.as_bytes(), &effects])?, progress_delayed.clone());
        let modifier = if development::texture_count(m, set)? > 0 {
            let texture = development::texture(m, set, 0)?;
            let (_, value) = game_string::written(m, |out| reform_tips::MODIFIER_VALUE.target().call(m, [set, out, 0]))?;
            Some(CultureModifier { texture, label: text(value)?, tip: mod_tip, assimilated })
        } else {
            None
        };
        (Tip::new(lines(&[header.as_bytes(), desc.as_bytes()])?, progress_delayed), modifier)
    } else {
        let header = loc(m, c"ASSIMILATED_CULTURE_HEADER", &[(c"TITLE", &group_name)])?;
        let body = local(m, "ASSIMILATED_CULTURE_NO_BENEFIT")?;
        (Tip::new(lines(&[header.as_bytes(), body.as_bytes()])?, progress_delayed), None)
    };
    let status = i32::from(modifier.is_some()) + i32::from(assimilated);
    Ok(CultureRow {
        id,
        name_tip,
        dev_tip,
        status_tip: Tip::default(),
        name: text(group_name)?,
        whole: percent,
        dev: text(format!("{percent}%"))?,
        demote_frame: 1,
        demote_enabled: false,
        status,
        modifier,
        primary: None,
        promote: None,
        demote: None,
    })
}

pub(super) fn lists(m: &Memory, c: &Ctx, assimilation: bool) -> GResult<Lists> {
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
            let group = item.group(m)?;
            if group != 0 && !groups.contains(&group) {
                groups.push(group)
            }
            first.push(entry)
        }
        let gov = country.government(m)?;
        let adopted = if gov != 0 { r::adopted(m, gov)? } else { Vec::new() };
        for (id, group) in groups.into_iter().enumerate() {
            second.push(group_row(m, c, gov, &adopted, id as i32, group)?);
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
            let membership = if promoted.contains(&item) && item.group(m)? != group { Membership::Promoted } else { Membership::Automatic };
            first.push(row(m, c, item, membership)?)
        }
        let mut seen = std::collections::HashSet::new();
        for node in containers::chain(m, m.ptr(country.addr() + CORES)?, cu::ACCEPTED_NEXT, crate::MAX_PROVINCES)? {
            let Some(p) = map.get(m.u32(node)? as usize) else { continue };
            if p.owner(m)?.index() != c.player.index() {
                continue;
            }
            let Some(item) = p.culture(m)? else { continue };
            if Some(item) != primary && !promoted.contains(&item) && item.group(m)? != group && seen.insert(item.addr()) {
                second.push(row(m, c, item, Membership::Other)?)
            }
        }
    }
    Ok(Lists { first, second })
}
