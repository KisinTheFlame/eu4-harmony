use super::*;
use crate::domain::dialogs::hover::topbar::describe;
use crate::domain::{development, internal::expansion::PROVOKE_DLC, CheckedCall};
use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions};

const INDULGENCE_HEADER: GameFunction<3> = GameFunction::at(0xdbe2d0);
const PICK_GOLDEN_BULL_CHECK: GameFunction<3> = GameFunction::at(0xdbf5e0);
const PAPAL_ACTION_TIP: GameFunction<2> = GameFunction::at(0x12c7aa0);
const GOLDEN_BULL_ENTRY_TIP: GameFunction<2> = GameFunction::at(0x12c5b20);
const CHANCE_PERCENT: GameFunction<4> = GameFunction::at(0x14bc620);
use curia::{CONTROLLER_MODIFIER, HAS_BENEFITS};
const ACTION_OFFSET: usize = 0x18;
const BULL_OFFSET: usize = 0x60;
const PAPAL_TAG: usize = 0x58;
const CRUSADE: usize = 0xd8;
const CONCESSIONS: usize = 0x40;
const CONCESSION_KEY: usize = 0x10;
const CONCESSION_INDEX: usize = 0x30;
const PICKS: usize = 0x98;
const TITHE_LOW: usize = 0x233e658;
const TITHE_MEDIUM: usize = 0x233e654;
const TITHE_HIGH: usize = 0x233e5b4;
const TITHE_FULL: usize = 0x233e5b0;
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x12d3aaa, "e8 91 01 43 00", "Curia treasury fixed precision");
static INVEST_HEADER: CheckedCall<4> = CheckedCall::direct(0x12d21e4, "e8 27 27 00 00", "Papal investment amount and modified cost");
static BULL_COST: CheckedCall<4> = CheckedCall::direct(0x12d3e70, "e8 5b 9f f1 fe", "Golden bull price with a fixed-point localisation value");
static CAN_APPOINT: CheckedCall<4> = CheckedCall::direct(0x12d3ef3, "e8 e8 8c ae ff", "Papal cardinal appointment eligibility");
static CAN_PAY: CheckedCall<5> = CheckedCall::direct(0x12d3f10, "e8 7b 97 ae ff", "Papal cardinal appointment cost check");

pub(super) fn points() -> Vec<Point> {
    vec![
        DECIMAL.point(),
        INVEST_HEADER.point(),
        BULL_COST.point(),
        CAN_APPOINT.point(),
        CAN_PAY.point(),
        Point::keep(0x12d03e6, "49 8b 56 58", "Papal state in the cardinal list").uses(&[PAPAL_TAG]),
        Point::keep(0x12d1ee7, "48 8b 8e d8 00 00 00", "Crusade target tag").uses(&[CRUSADE]),
        Point::keep(0x12ce2cf, "4d 8b 74 24 48 49 63 44 24 54", "Papal council concessions")
            .uses(&[CONCESSIONS + containers::ARRAY_DATA, CONCESSIONS + containers::ARRAY_COUNT]),
        Point::keep(0x12c8881, "48 8d 56 10", "Council concession sprite key").uses(&[CONCESSION_KEY]),
        Point::keep(0x12ce2f3, "49 63 4f 30", "Council concession index").uses(&[CONCESSION_INDEX]),
        Point::keep(0x12ce2fb, "48 8b 80 98 00 00 00", "Chosen sides of council concessions").uses(&[PICKS]),
        Point::keep(0x12d3a5c, "48 8d 0d e1 c4 06 01", "Emperor papacy controls").uses(&[PROVOKE_DLC]),
        Point::keep(0x12d3ad2, "3b 05 80 ab 06 01", "Low treasury tithe threshold").uses(&[TITHE_LOW]),
        Point::keep(0x12d3ada, "3b 05 74 ab 06 01", "Medium treasury tithe threshold").uses(&[TITHE_MEDIUM]),
        Point::keep(0x12d3af1, "3b 05 bd aa 06 01", "High treasury tithe threshold").uses(&[TITHE_HIGH]),
        Point::keep(0x12d3b08, "3b 05 a2 aa 06 01", "Full treasury tithe threshold").uses(&[TITHE_FULL]),
        Point::keep(INDULGENCE_HEADER, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Indulgence cost and benefits"),
        Point::keep(PICK_GOLDEN_BULL_CHECK, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Golden bull selection requirements"),
        Point::keep(PAPAL_ACTION_TIP, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Papal action tooltip"),
        Point::keep(GOLDEN_BULL_ENTRY_TIP, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Golden bull tooltip"),
        Point::keep(CHANCE_PERCENT, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 54 41", "Colored election probability"),
        Point::keep(0x12d1acd, "48 8b 98 40 06 00 00", "Curia controller modifier").uses(&[CONTROLLER_MODIFIER]),
        Point::keep(0x12d1ada, "ff 90 90 00 00 00", "Curia controller benefits available").uses(&[HAS_BENEFITS]),
        Point::keep(0x12c7cc7, "48 8b 4e 18", "Papal action in the tooltip input").uses(&[ACTION_OFFSET]),
        Point::keep(0x12c5c2a, "49 8b 4d 60", "Golden bull in the tooltip input").uses(&[BULL_OFFSET]),
    ]
}

// Each native formatter only reads the content pointer at the checked offset.
#[repr(C)]
struct Entry<const OFFSET: usize> {
    padding: [u8; OFFSET],
    item: usize,
}

fn entry_tip<const OFFSET: usize>(m: &Memory, formatter: GameFunction<2>, item: usize) -> GResult<Tip> {
    let entry = Entry { padding: [0; OFFSET], item };
    aggregate(m, |out| formatter.call(m, [&raw const entry as usize, out]))
}

fn controller(m: &Memory, p: &Page) -> GResult<Tip> {
    let name = if p.ruler.is_some() {
        p.title.clone()
    } else if game_string::unformatted(m, "NO_CONTROLLER")?.is_empty() {
        localized(m, "none")?
    } else {
        localized(m, "NO_CONTROLLER")?
    };
    let main = format_text(m, c"PAPACY_CONTROLLER", &[(c"NAME", name.as_bytes()), (c"COUNTRY", name.as_bytes())])?;
    let db = STATIC_MODIFIERS.call(m, [])?;
    let mut delayed = Vec::new();
    if db != 0 {
        let modifier = m.ptr(db + CONTROLLER_MODIFIER)?;
        if modifier != 0 && m.call(m.vslot(modifier, HAS_BENEFITS)?, &[modifier])? as u8 != 0 {
            delayed.extend_from_slice(localized(m, "CURIA_BENEFIT")?.as_bytes());
            if !delayed.ends_with(b"\n") {
                delayed.push(b'\n');
            }
            delayed.extend(describe(m, modifier, Tag(RouteOptions::NO_TAG))?);
            delayed.extend_from_slice(b"\n\n");
        }
    }
    let mut list = Vec::new();
    for key in ["CALL_CRUSADETITLE", "EXCOMMUNICATETITLE"] {
        list.extend_from_slice(localized(m, key)?.as_bytes());
        list.push(b'\n');
    }
    delayed.extend_from_slice(format_text(m, c"PAPAL_CONTROLLER_DIPACTIONS_DESC", &[(c"LIST", &list)])?.as_bytes());
    Ok(Tip::new(main, text(delayed)?))
}

fn with_reasons(header: &[u8], reasons: &[u8]) -> GResult<GameText> {
    if reasons.is_empty() {
        return text(header);
    }
    let mut bytes = header.to_vec();
    if !bytes.is_empty() {
        let before = header.iter().rev().take_while(|&&b| b == b'\n').count();
        let after = reasons.iter().take_while(|&&b| b == b'\n').count();
        bytes.extend(std::iter::repeat_n(b'\n', 2usize.saturating_sub(before + after)));
    }
    bytes.extend_from_slice(reasons);
    text(bytes)
}

fn controls(m: &Memory, p: &mut Page, at: usize) -> GResult<()> {
    use curia::*;
    for (field, key) in [
        (Field::Name, "SORT_BY_LOYALTY"),
        (Field::Count, "SORT_BY_NCARDINALS"),
        (Field::Influence, "SORT_BY_PAPAL_INFLUENCE"),
        (Field::Invested, "SORT_BY_INVESTED"),
        (Field::Chance, "SORT_BY_CHANCE"),
    ] {
        p.tips.push((field, localized(m, key)?.into()));
    }
    p.tips.push((Field::Ruler, controller(m, p)?));
    let actor = p.actor.0 as usize;
    let mut cost = 0i32;
    INVEST_COST.call(m, [at, &raw mut cost as usize, actor])?;
    let raw = m.i32(m.at(INVEST_AMOUNT))?;
    let investment = text(game_string::written(m, |out| INVEST_HEADER.target().call(m, [out, 0, 0, &raw const cost as usize]))?.1)?;
    let indulgence = text(game_string::written(m, |out| INDULGENCE_HEADER.call(m, [at, out, actor]))?.1)?;
    for (action, check, header, written) in [
        (Action::Invest, MAY_INVEST, investment, invest_text(p.actor, raw)),
        (Action::Council, MAY_CALL_COUNCIL, GameText::empty(), members_text("call_ecumenical_council", p.actor)),
        (Action::Indulgence, MAY_BUY_INDULGENCE, indulgence, members_text("buy_indulgence", p.actor)),
    ] {
        let (may, reasons) = game_string::written(m, |out| check.call(m, [at, actor, out]))?;
        p.actions.push((action, p.choice("", may as u8 != 0, with_reasons(header.as_bytes(), &reasons)?, written)?));
    }
    let mut title = localized(m, "PICK_GOLDEN_BULL_TOOLTIP")?.as_bytes().to_vec();
    if !title.ends_with(b"\n") {
        title.push(b'\n');
    }
    let (may, main) = game_string::written(m, |out| {
        game_string::append_checked(m, out, &title)?;
        PICK_GOLDEN_BULL_CHECK.call(m, [at, actor, out])
    })?;
    p.can_pick_bull = may as u8 != 0;
    p.tips.push((Field::PickBull, Tip::new(text(main)?, localized(m, "PAPAL_BULL_EXPLANATION")?)));
    Ok(())
}

fn decimal(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const value as usize, precision, 0]))?.1)
}

fn chance_percent(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| CHANCE_PERCENT.call(m, [out, &raw const value as usize, precision, 1]))?.1)
}

fn desire_color(desire: i32) -> u8 {
    match desire {
        500.. => b'R',
        250.. => b'Y',
        _ => b'W',
    }
}

fn tithe_frame(treasury: i32, levels: [i32; 4]) -> i32 {
    levels.iter().rposition(|&level| treasury >= level).map_or(1, |i| i as i32 + 2)
}

fn picked_concessions(m: &Memory, papacy: usize, at: usize, p: &mut Page) -> GResult<()> {
    let picks = m.ptr(at + PICKS)?;
    if picks == 0 {
        return Ok(());
    }
    let definitions = containers::array(m, papacy + CONCESSIONS, 4096)?;
    for &item in &definitions {
        let index = m.i32(item + CONCESSION_INDEX)? as usize;
        if index >= definitions.len() {
            continue;
        }
        let side = m.i32(picks + index * 4)?;
        if side == 0 {
            continue;
        }
        let suffix = if side == 2 { "harsh" } else { "concilatory" };
        let key = game_string::key(m, item + CONCESSION_KEY)?;
        let mut row = Row::new(Group::Concessions, index as u64, GameText::empty());
        row.sprite = text(format!("GFX_{key}_{suffix}"))?;
        p.rows.push(row);
    }
    Ok(())
}

pub(super) fn papacy(m: &Memory, ctx: &World, c: Country, p: &mut Page) -> GResult<()> {
    use curia::*;
    let Some(curia::PapacyContext { papacy, curia: at }) = curia::papacy(m, c)? else { return Ok(()) };
    if at == 0 || m.u8(at + CURIA_ACTIVE)? == 0 {
        return Ok(());
    }
    let actor = p.actor.0 as usize;
    p.ruler(m, Tag(m.u64(at + CONTROLLER)?))?;
    let influence = c.papal_influence(m)?;
    let treasury = m.i32(at + CURIA_TREASURY)?;
    let pope = Tag(m.u64(papacy + PAPAL_TAG)?);
    let target = Tag(m.u64(at + CRUSADE)?);
    let emperor = crate::commands::movement::SETTING.call(m, [m.at(PROVOKE_DLC)])? as u8 != 0;
    p.papacy = PapacyState {
        emperor,
        papal_state: pope.index() == p.actor.index(),
        crusade: target.valid().then_some(target),
        tithe_frame: tithe_frame(treasury, [m.i32(m.at(TITHE_LOW))?, m.i32(m.at(TITHE_MEDIUM))?, m.i32(m.at(TITHE_HIGH))?, m.i32(m.at(TITHE_FULL))?]),
        can_appoint: emperor
            && CAN_APPOINT.target().call(m, [at, actor, actor, 0])? as u8 != 0
            && CAN_PAY.target().call(m, [at, actor, actor, 0, 0])? as u8 != 0,
    };
    p.value = if p.papacy.papal_state { text(b"-")? } else { decimal(m, influence, 2)? };
    p.secondary = decimal(m, treasury, 2)?;
    let desire = m.i32(at + DESIRE)?;
    p.growth = text([&[0xa7, desire_color(desire)][..], decimal(m, desire.wrapping_mul(100), 0)?.as_bytes(), b"%\xa7!"].concat())?;
    let mut chance = 0i32;
    PAPAL_CHANCE.call(m, [at, &raw mut chance as usize, actor])?;
    p.description = chance_percent(m, chance, 0)?;
    p.breakdown = localized(m, "NO_PICKED_BULL")?;
    p.council = if FINISHED.call(m, [])? as u8 != 0 {
        Council::Finished
    } else if COUNCIL.call(m, [])? as u8 != 0 {
        Council::Active
    } else {
        Council::Absent
    };
    controls(m, p, at)?;
    let mut counts = std::collections::BTreeMap::new();
    let curia = Curia::from_addr(at).ok_or_else(|| "missing curia".to_owned())?;
    for cardinal in curia.cardinals().read(m, 4096)? {
        if let Some(province) = cardinal.province(m)? {
            let owner = province.owner(m)?;
            if owner.normal() {
                *counts.entry(owner.0).or_insert(0usize) += 1;
            }
        }
    }
    // Vanilla adds the papal state even if none of its provinces has a
    // cardinal. The viewer has no such exemption.
    counts.entry(pope.0).or_default();
    let investments = m.ptr(at + INVESTED)?;
    let religion = c.state_religion(m)?;
    for (raw, count) in counts {
        let tag = Tag(raw);
        if !tag.normal() || investments == 0 {
            continue;
        }
        let owner = country(m, ctx, tag)?;
        if tag.index() != pope.index() && owner.state_religion(m)? != religion {
            continue;
        }
        let mut row = Row::new(Group::Cardinals, tag.0, nation(m, tag)?);
        row.country = Some(tag);
        row.rank = number(count)?;
        let influence = owner.papal_influence(m)?;
        row.value = development::number(m, influence)?;
        let invested = m.i32(investments + tag.index() as usize * 4)?.wrapping_mul(1000);
        row.detail = development::number(m, invested)?;
        let mut chance = 0i32;
        PAPAL_CHANCE.call(m, [at, std::ptr::from_mut(&mut chance) as usize, tag.0 as usize])?;
        row.tech = chance_percent(m, chance, 1)?;
        row.choice.tooltip = text([b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7!"].concat())?;
        let percent = chance_percent(m, chance, 2)?;
        let investment = decimal(m, invested, 2)?;
        let influence = decimal(m, influence, 2)?;
        for (field, key, value) in [
            (Field::Count, c"CARDINAL_TOOLTIP_AMOUNT", row.rank.as_bytes()),
            (Field::Influence, c"CARDINAL_TOOLTIP_PAPAL", influence.as_bytes()),
            (Field::Invested, c"CARDINAL_TOOLTIP_INVESTED", investment.as_bytes()),
            (Field::Chance, c"CARDINAL_TOOLTIP_CHANCE", percent.as_bytes()),
        ] {
            let main = format_text(m, key, &[(c"COUNTRY", row.name.as_bytes()), (c"AMOUNT", value), (c"VAL", value), (c"NUM", value)])?;
            row.tips.push((field, main.into()));
        }
        p.rows.push(row);
    }
    // The default loyalty comparator uses the localized country name in
    // descending byte order, not the country tag or the shield index.
    p.rows.sort_by(|a, b| b.name.as_bytes().cmp(a.name.as_bytes()));
    if p.council == Council::Finished {
        picked_concessions(m, papacy, at, p)?;
    }
    if let Some(age) = ctx.world.age(m)? {
        let value = i64::from(m.i32(age.addr() + CURIA_BASE_VALUE)?) * i64::from(m.i32(m.at(BULL_COST_FACTOR))?);
        let price = (value / 1000) as i32;
        let cost = text(
            game_string::written(m, |out| {
                BULL_COST.target().call(m, [out, c"GOLDEN_BULL_COST".as_ptr() as usize, c"COST".as_ptr() as usize, &raw const price as usize])
            })?
            .1,
        )?;
        for (i, (key, bull)) in bulls(m)?.into_iter().enumerate() {
            let mut row = Row::new(Group::Bulls, i as u64, localized(m, &key)?);
            row.sprite = text(format!("GFX_{key}"))?;
            row.value = cost.clone();
            row.selected = m.ptr(at + CURIA_BULL)? == bull;
            let may = p.can_pick_bull && MAY_PICK_BULL.call(m, [at, bull, actor, 0])? as u8 != 0;
            let tip = entry_tip::<BULL_OFFSET>(m, GOLDEN_BULL_ENTRY_TIP, bull)?;
            row.choice = p.choice(&key, may, tip, bull_text(p.actor, &key))?;
            p.rows.push(row);
        }
    }
    for a in containers::array(m, papacy + PAPACY_ACTIONS, 4096)? {
        if !conditions::holds(m, a + ACTION_POTENTIAL, p.actor, 0)? {
            continue;
        }
        let index = m.i32(a + ACTION_INDEX)?;
        let key = game_string::key(m, a + ACTION_KEY)?;
        let mut row = Row::new(Group::Actions, index as u64, localized(m, &key)?);
        let mut cost = 0i32;
        let mut dues = 0i32;
        ACTION_COST.call(m, [a, std::ptr::from_mut(&mut cost) as usize, actor])?;
        ACTION_TREASURY_COST.call(m, [a, std::ptr::from_mut(&mut dues) as usize, actor])?;
        let mut scope = Scope::new(m, p.actor, 0)?;
        let may = scope.holds(a + ACTION_ALLOW)? && influence >= cost && (dues <= 0 || treasury >= dues);
        let help = entry_tip::<ACTION_OFFSET>(m, PAPAL_ACTION_TIP, a)?;
        row.choice = p.choice(&key, may, help, papal_action_text(p.actor, index))?;
        p.rows.push(row);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papal_desire_and_tithe_change_at_the_native_boundaries() {
        assert_eq!([0, 249, 250, 499, 500, 1980].map(desire_color), *b"WWYYRR");
        let levels = [100_000, 200_000, 300_000, 400_000];
        assert_eq!([0, 99_999, 100_000, 150_000, 200_000, 300_000, 400_000].map(|n| tithe_frame(n, levels)), [1, 1, 2, 2, 3, 4, 5]);
    }

    #[test]
    fn papal_requirements_preserve_the_heading_and_use_one_paragraph_break() {
        for header in [b"Cost".as_slice(), b"Cost\n", b"Cost\n\n"] {
            assert_eq!(with_reasons(header, b"Rule").unwrap().as_bytes(), b"Cost\n\nRule");
        }
        assert_eq!(with_reasons(b"Cost\n", b"\nRule").unwrap().as_bytes(), b"Cost\n\nRule");
        assert_eq!(with_reasons(b"Cost", b"").unwrap().as_bytes(), b"Cost");
        assert_eq!(with_reasons(b"", b"Rule").unwrap().as_bytes(), b"Rule");
    }
}
