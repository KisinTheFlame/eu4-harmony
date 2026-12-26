use super::*;
use crate::domain::foreign::trade as t;
use eu4_harmony_core_native::{containers, objects::campaign::functions::COUNTRY_NAME};
use eu4_harmony_remote::merchants::Mission;

mod center;
pub(super) use center::capture as center;

use crate::domain::CheckedCall;
static PROVINCIAL: CheckedCall<3> = CheckedCall::direct(0x13c77c6, "e8 75 ff 78 ff", "provincial trade power");
static EFFICIENCY: CheckedCall<3> = CheckedCall::direct(0x13c7913, "e8 f8 12 79 ff", "node income multiplier");
static COMPETITION: CheckedCall<4> = CheckedCall::direct(0x13c7abf, "e8 7c b3 fb fe", "country trade power modifier");
static SHIPS: CheckedCall<4> = CheckedCall::direct(0x13c7c42, "e8 59 39 79 ff", "node ship power first term");
static SUPPORT: CheckedCall<5> = CheckedCall::direct(0x13c7c58, "e8 a3 c5 78 ff", "node ship power second term");
static TRANSFERS: CheckedCall<5> = CheckedCall::direct(0x13c7c75, "e8 36 be 78 ff", "node ship power third term");
static INCOME: CheckedCall<5> = CheckedCall::direct(0x13c7e2d, "e8 5e 10 79 ff", "collected income");
static DIRECTION: CheckedCall<3> = CheckedCall::direct(0x13c7469, "e8 a2 4b 79 ff", "trade direction indicator");
static STEERED: CheckedCall<3> = CheckedCall::direct(0x13c7fa0, "e8 0b 35 79 ff", "steered income");
static OTHER: CheckedCall<5> = CheckedCall::direct(0x13c8060, "e8 bb 7c 79 ff", "trade row without collection or steering");
const RETAIN: usize = 0xe0;
const PULL: usize = 0xdc;
const COLOR_KIND: usize = 0x24f0;
const CHANNELS: usize = 0x24f8;
const COLOR_FLAGS: usize = 0x2508;
fn color(m: &Memory, ctx: &Ctx, tag: Tag) -> GResult<Option<TradeColor>> {
    let Ok(country) = crate::country(m, ctx, tag) else { return Ok(None) };
    let c = country.addr();
    let channels = c + CHANNELS;
    Ok(Some(TradeColor {
        kind: m.u32(c + COLOR_KIND)?,
        red: m.u32(channels)?,
        green: m.u32(channels + 4)?,
        blue: m.u32(channels + 8)?,
        alpha: m.u32(channels + 12)?,
        flags: m.u8(c + COLOR_FLAGS)?,
    }))
}
const OUTGOING: usize = 0xbc;
const COUNT: usize = 0x24;
const MONEY: usize = 0x34;
const LIGHT_SHIPS: usize = 0x18;
const SHIP_POWER: usize = 0x1c;
const PRIVATEER_MONEY: usize = 0x24;
const PROVINCE_POWER: usize = 0x28;

pub(super) fn points() -> Vec<Point> {
    let mut all = center::points();
    all.extend([
        PROVINCIAL.point(),
        EFFICIENCY.point(),
        COMPETITION.point(),
        SHIPS.point(),
        SUPPORT.point(),
        TRANSFERS.point(),
        INCOME.point(),
        DIRECTION.point(),
        STEERED.point(),
        OTHER.point(),
        Point::keep(0x13d786c, "4c 63 81 e0 00 00 00 48 63 b9 dc 00 00 00", "retention and pull power").uses(&[RETAIN, PULL]),
        Point::keep(0x13d7dce, "8b 82 f0 24 00 00 0f 10 82 f8 24 00 00 0f b6 8a 08 25 00 00", "trade share colors").uses(&[COLOR_KIND, CHANNELS, COLOR_FLAGS]),
        Point::keep(0x13d3ddc, "8b 88 bc 00 00 00", "outgoing value").uses(&[OUTGOING]),
        Point::keep(0x13d28b4, "48 8b 58 18 48 63 40 24 48 8d 3c 40 48 c1 e7 06", "trade country rows").uses(&[t::ENTRIES, COUNT]),
        Point::keep(0x13d2abf, "48 81 c3 c0 00 00 00", "trade country stride").uses(&[t::ENTRY_SIZE]),
        Point::keep(0x13d2953, "83 7b 34 00", "trade income").uses(&[MONEY]),
        Point::keep(0x13d2977, "83 7b 18 00 75 74 83 7b 20 00 75 6e 83 7b 24 00", "protecting ships and privateer income")
            .uses(&[LIGHT_SHIPS, PRIVATEER_MONEY]),
        Point::keep(0xb5e488, "41 8b 5e 1c", "ship power").uses(&[SHIP_POWER]),
        Point::keep(0x13d2935, "83 7b 28 00", "province power").uses(&[PROVINCE_POWER]),
    ]);
    all
}
fn fixed(n: i32) -> String {
    format!("{:.2}", crate::thousandths(n))
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, n: &merchants::Node, page: &mut Page) -> GResult<()> {
    let node = n.address;
    page.shares = TradeShares { retain: m.i32(node + RETAIN)?.max(0), pull: m.i32(node + PULL)?.max(0) };
    let sum = i64::from(page.shares.retain) + i64::from(page.shares.pull);
    if sum > 0 {
        let mut tip = game_string::localized(m, c"TRADE_RETENTION".as_ptr() as usize)?;
        tip.extend_from_slice(format!(" {:.1}%\n", 100. * f64::from(page.shares.retain) / sum as f64).as_bytes());
        tip.extend(game_string::localized(m, c"TRADE_PULL".as_ptr() as usize)?);
        tip.extend_from_slice(format!(" {:.1}%", 100. * f64::from(page.shares.pull) / sum as f64).as_bytes());
        page.put(Field::Retention, tip)?;
    }
    page.put(Field::Name, game_string::read(m, n.definition + t::NAME)?)?;
    let first = m.ptr(node + t::INCOMING)?;
    let count = containers::span(first, m.ptr(node + t::INCOMING + 8)?, t::INCOMING_SIZE, t::MOST)?;
    let mut incoming = 0i32;
    for i in 0..count {
        incoming = incoming.saturating_add(m.i32(first + i * t::INCOMING_SIZE + t::INCOMING_VALUE)?);
    }
    let local = m.i32(node + t::LOCAL_VALUE)?;
    let outgoing = m.i32(node + OUTGOING)?;
    let total = incoming.saturating_add(local).saturating_sub(outgoing);
    for (field, value) in [(Field::Local, local), (Field::Incoming, incoming), (Field::Outgoing, outgoing), (Field::Total, total)] {
        page.put(field, fixed(value))?
    }
    let entries = m.ptr(node + t::ENTRIES)?;
    let count = m.i32(node + COUNT)?;
    if entries == 0 || !(1..=crate::MAX_COUNTRY_TAG_SLOTS as i32).contains(&count) || !(0..count).contains(&i32::from(ctx.player.index())) {
        return Err("invalid trade country count".to_string().into());
    }
    for i in 0..count as usize {
        let row = entries + i * t::ENTRY_SIZE;
        let tag = Tag(m.u64(row + t::ENTRY_TAG)?);
        if !tag.valid() || tag.index() as usize != i {
            continue;
        }
        let read = |off: usize| m.i32(row + off);
        let income = read(MONEY)?;
        let ships = read(SHIP_POWER)?;
        let province = read(PROVINCE_POWER)?;
        let merchant = m.u8(row + t::HAS_MERCHANT)? != 0;
        let cap = (i64::from(read(t::MAX_DEMAND)?) * i64::from(read(t::MAX_POWER)?) / 1000).clamp(0, i32::MAX as i64) as i32;
        let power = read(t::OWN_POWER)?.min(cap).saturating_add(read(t::GOT)?).saturating_sub(read(t::GIVEN)?);
        if !merchant && power == 0 && income == 0 && ships == 0 && province == 0 && m.u8(row + t::HOME)? == 0 && read(PRIVATEER_MONEY)? == 0 {
            continue;
        }
        let Ok(country) = crate::country(m, ctx, tag) else { continue };
        let who = tag.0 as usize;
        let indicator = if t::COLLECTS.call(m, [node, who])? as u8 != 0 {
            1
        } else if DIRECTION.target().call(m, [node, who, 0])? as u8 != 0 {
            2
        } else {
            3
        };
        let mut income = 0i32;
        let out = &raw mut income as usize;
        match indicator {
            1 => INCOME.target().call(m, [node, out, who, 1, 0])?,
            2 => STEERED.target().call(m, [node, out, who])?,
            _ => OTHER.target().call(m, [0, out, node, who, 0])?,
        };
        let mut income_modifier = 0i32;
        EFFICIENCY.target().call(m, [node, &raw mut income_modifier as usize, who])?;
        let mut power_modifier = 0i32;
        COMPETITION.target().call(m, [country.addr(), &raw mut power_modifier as usize, node, 0])?;
        let mut province = 0i32;
        PROVINCIAL.target().call(m, [node, &raw mut province as usize, who])?;
        let mut ships = 0i32;
        let mut support = 0i32;
        let mut transfers = 0i32;
        SHIPS.target().call(m, [node, &raw mut ships as usize, who, 0])?;
        SUPPORT.target().call(m, [node, &raw mut support as usize, who, 0, 0])?;
        TRANSFERS.target().call(m, [node, &raw mut transfers as usize, who, 0, 0])?;
        let ships = ships.saturating_add(support).saturating_add(transfers);
        let name = COUNTRY_NAME.call(m, [row + t::ENTRY_TAG, 0, 0, 0])?;
        page.countries.push(CountryRow {
            color: if power > 0 { color(m, ctx, tag)? } else { None },
            tag,
            name: text(game_string::read(m, name)?)?,
            power,
            income,
            ships,
            province,
            merchant,
            indicator,
            income_modifier: income_modifier.saturating_sub(1000),
            power_modifier,
        });
    }
    let total = page.countries.iter().map(|r| i64::from(r.power.max(0))).sum::<i64>();
    if total > 0 {
        let mut sorted = page.countries.iter().filter(|r| r.power > 0).collect::<Vec<_>>();
        sorted.sort_by_key(|r| std::cmp::Reverse(r.power));
        let mut tip = Vec::new();
        for r in sorted.into_iter().take(32) {
            if !tip.is_empty() {
                tip.push(b'\n')
            }
            tip.extend_from_slice(r.name.as_bytes());
            tip.extend_from_slice(format!(" {:.1}%", 100. * f64::from(r.power) / total as f64).as_bytes());
        }
        page.put(Field::Distribution, tip)?;
    }
    let entry = merchants::entry(m, ctx, n)?;
    page.put(Field::Ships, m.i32(entry + LIGHT_SHIPS)?.to_string())?;
    page.put(Field::Income, fixed(m.i32(entry + MONEY)?))?;
    page.put(Field::Privateering, fixed(m.i32(entry + PRIVATEER_MONEY)?))?;
    let home = m.u8(entry + t::HOME)? != 0;
    let here = merchants::present(m, ctx, n)?;
    let envoy = merchants::merchant(m, ctx, n)?;
    let actor = ctx.player;
    let location = p.id(m)?;
    let (may, why) =
        if here.is_some() { (1, vec![]) } else { game_string::written(m, |out| merchants::MAY_SEND.call(m, [ctx.country.addr(), p.addr(), out, 0, 1, 0]))? };
    for (action, mission, key) in [(Action::Collect, Mission::Collect, c"TRADE_MISSION_OFFICE"), (Action::Transfer, Mission::Steer, c"TRADE_MISSION_TRANSIT")] {
        let mut tip = game_string::localized(m, key.as_ptr() as usize)?;
        if !why.is_empty() {
            tip.push(b'\n');
            tip.extend_from_slice(&why)
        }
        let blocked = here.is_some_and(|h| h.mission == mission) || (home && mission == Mission::Steer);
        let order = envoy.filter(|_| !blocked && may as u8 != 0).map(|id| merchants::send_written(actor, location, id, mission));
        page.choice(action, tip, order)?;
    }
    page.choice(
        Action::Recall,
        game_string::localized(m, c"RECALL".as_ptr() as usize)?,
        here.filter(|h| !h.arriving).map(|_| write("cancel_merchant", Block::new().word("node", location).tag("country", actor.letters()))),
    )?;
    let (may, why) = game_string::written(m, |out| merchants::MAY_STEER.call(m, [node, actor.0 as usize, out]))?;
    for (i, target) in merchants::downstream(m, n.definition)?.into_iter().enumerate() {
        let mut tip = game_string::read(m, target + t::NAME)?;
        if !why.is_empty() {
            tip.push(b'\n');
            tip.extend_from_slice(&why)
        }
        let index = m.i32(node + merchants::INDEX)?;
        page.choice(
            Action::Steer(i as u32),
            tip,
            (may as u8 != 0 && here.is_some_and(|h| h.steers_to != Some(target)))
                .then(|| write("steer_command", Block::new().tag("country", actor.letters()).word("to", i).word("trade", index))),
        )?;
    }
    let db = merchants::POLICIES.call(m, [])?;
    if db == 0 {
        return Ok(());
    }
    let list = m.ptr(db + merchants::POLICY_LIST)?;
    let len = m.i32(db + merchants::POLICY_COUNT)?;
    if list == 0 || !(0..=1024).contains(&len) {
        return Ok(());
    }
    let current = m.ptr(entry + merchants::POLICY)?;
    let definition = m.i32(n.definition + t::INDEX)?;
    for i in 0..len as usize {
        let policy = m.ptr(list + 8 * i)?;
        if policy == 0 {
            continue;
        }
        let key = std::ffi::CString::new(game_string::read(m, policy + merchants::POLICY_KEY)?).map_err(|e| e.to_string())?;
        let mut name = game_string::localized(m, key.as_ptr() as usize)?;
        let index = m.i32(policy + merchants::POLICY_INDEX)?;
        let (allowed, reasons) = game_string::written(m, |out| merchants::MAY_CHOOSE.call(m, [node, actor.0 as usize, policy, out]))?;
        if !reasons.is_empty() {
            name.push(b'\n');
            name.extend(reasons)
        }
        page.choice(
            Action::Policy(index),
            name,
            (here.is_some() && current != policy && allowed as u8 != 0).then(|| {
                let members = Block::new().tag("dummy", actor.letters()).word("dummy", definition).word("dummy", index);
                write("select_trading_policy", Block::new().block("members", members))
            }),
        )?;
    }
    Ok(())
}
