use super::*;
use crate::domain::dialogs::hover::topbar::describe;
use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions};

const INDULGENCE_HEADER: GameFunction<3> = GameFunction::at(0xdbe2d0);
const PICK_GOLDEN_BULL_CHECK: GameFunction<3> = GameFunction::at(0xdbf5e0);
const PAPAL_ACTION_TIP: GameFunction<2> = GameFunction::at(0x12c7aa0);
const GOLDEN_BULL_ENTRY_TIP: GameFunction<2> = GameFunction::at(0x12c5b20);
const CHANCE_PERCENT: GameFunction<4> = GameFunction::at(0x14bc620);
use curia::{CONTROLLER_MODIFIER, HAS_BENEFITS};
const ACTION_OFFSET: usize = 0x18;
const BULL_OFFSET: usize = 0x60;

pub(super) fn points() -> Vec<Point> {
    vec![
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
    p.tips.push((Field::Ruler, controller(m, p)?));
    let actor = p.actor.0 as usize;
    let mut cost = 0i32;
    INVEST_COST.call(m, [at, &raw mut cost as usize, actor])?;
    let raw = m.i32(m.at(INVEST_AMOUNT))?;
    let amount = if raw.unsigned_abs() < 1000 { text(format!("{raw}.00"))? } else { fixed(raw)? };
    let investment = format_text(m, c"PAPAL_INVEST", &[(c"MOD_COST", fixed(cost)?.as_bytes()), (c"COST", amount.as_bytes()), (c"AMOUNT", amount.as_bytes())])?;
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

pub(super) fn papacy(m: &Memory, ctx: &World, c: Country, p: &mut Page) -> GResult<()> {
    use curia::*;
    let Some((papacy, at)) = curia::papacy(m, c)? else { return Ok(()) };
    if at == 0 || m.u8(at + CURIA_ACTIVE)? == 0 {
        return Ok(());
    }
    let actor = p.actor.0 as usize;
    p.ruler(m, Tag(m.u64(at + CONTROLLER)?))?;
    let influence = c.papal_influence(m)?;
    let treasury = m.i32(at + CURIA_TREASURY)?;
    p.value = fixed(influence)?;
    p.secondary = fixed(treasury)?;
    p.growth = text(format!("{:.1}%", crate::thousandths(m.i32(at + DESIRE)?) * 100.0))?;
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
    counts.entry(p.actor.0).or_default();
    let investments = m.ptr(at + INVESTED)?;
    for (raw, count) in counts {
        let tag = Tag(raw);
        if !tag.normal() || investments == 0 {
            continue;
        }
        let mut row = Row::new(Group::Cardinals, tag.0, nation(m, tag)?);
        row.country = Some(tag);
        row.rank = number(count)?;
        row.value = fixed(country(m, ctx, tag)?.papal_influence(m)?)?;
        let invested = m.i32(investments + tag.index() as usize * 4)?;
        row.detail = number(invested)?;
        let mut chance = 0i32;
        PAPAL_CHANCE.call(m, [at, std::ptr::from_mut(&mut chance) as usize, tag.0 as usize])?;
        row.tech = text(format!("{:.1}%", crate::thousandths(chance) * 100.0))?;
        row.choice.tooltip = text([b"\xa7Y".as_slice(), row.name.as_bytes(), b"\xa7!"].concat())?;
        let percent = game_string::written(m, |out| CHANCE_PERCENT.call(m, [out, &raw const chance as usize, 2, 1]))?.1;
        let investment = format!("{invested}.00");
        for (field, key, value) in [
            (Field::Count, c"CARDINAL_TOOLTIP_AMOUNT", row.rank.as_bytes()),
            (Field::Influence, c"CARDINAL_TOOLTIP_PAPAL", row.value.as_bytes()),
            (Field::Invested, c"CARDINAL_TOOLTIP_INVESTED", investment.as_bytes()),
            (Field::Chance, c"CARDINAL_TOOLTIP_CHANCE", percent.as_slice()),
        ] {
            let main = format_text(m, key, &[(c"COUNTRY", row.name.as_bytes()), (c"AMOUNT", value), (c"VAL", value), (c"NUM", value)])?;
            row.tips.push((field, main.into()));
        }
        p.rows.push(row);
    }
    if let Some(age) = ctx.world.age(m)? {
        let value = i64::from(m.i32(age.addr() + CURIA_BASE_VALUE)?) * i64::from(m.i32(m.at(BULL_COST_FACTOR))?);
        let cost = text(format!("{:.2}", value as f64 / 1_000_000.0))?;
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
    fn papal_requirements_preserve_the_heading_and_use_one_paragraph_break() {
        for header in [b"Cost".as_slice(), b"Cost\n", b"Cost\n\n"] {
            assert_eq!(with_reasons(header, b"Rule").unwrap().as_bytes(), b"Cost\n\nRule");
        }
        assert_eq!(with_reasons(b"Cost\n", b"\nRule").unwrap().as_bytes(), b"Cost\n\nRule");
        assert_eq!(with_reasons(b"Cost", b"").unwrap().as_bytes(), b"Cost");
        assert_eq!(with_reasons(b"", b"Rule").unwrap().as_bytes(), b"Rule");
    }
}
