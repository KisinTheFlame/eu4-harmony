use super::*;
use crate::domain::foreign::trade as t;
use details::TradeDetailsExt;
use eu4_harmony_core_native::{containers, objects::campaign::functions::COUNTRY_NAME};
use eu4_harmony_remote::merchants::Mission;

mod center;
mod details;
pub(super) use center::capture as center;
pub use details::{EnvoyOption, IncomingNode, MerchantChoice, PowerModifier, TradeDetails, TradePolicy};

use crate::domain::CheckedCall;
use crate::economy::{
    localized,
    Value::{Fixed, Integer, Text},
};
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
static ARRIVAL_DAYS: CheckedCall<2> = CheckedCall::direct(0x13d0ce2, "e8 19 ad e8 fe", "merchant travel days remaining");
static RECALL_DAYS: CheckedCall<3> = CheckedCall::direct(0x13cb44c, "e8 0f 11 e9 fe", "merchant recall travel days");
static POLICY_TIP: CheckedCall<5> = CheckedCall::direct(0x13cc717, "e8 24 b5 96 ff", "trading policy tooltip");
static POLICY_EFFECT: CheckedCall<4> = CheckedCall::direct(0x13cbdd9, "e8 92 a8 96 ff", "trading policy confirmation summary");
static DEFAULT_POLICY: CheckedCall<2> = CheckedCall::direct(0x13cc00b, "e8 20 d7 96 ff", "default trading policy for country");
static CHILD_CONDITIONS: CheckedCall<6> = CheckedCall::direct(0x13cc193, "e8 c8 c0 7c ff", "trading policy child conditions");
const POLICY_KEY: usize = 0x10;
const POLICY_COOLDOWN: usize = 0x57;
const POLICY_COOLDOWN_MONTHS: usize = 0x233f364;
const POLICY_BUTTON_TRIGGER: usize = 0x3c0;
const POLICY_BUTTON_COUNT: usize = 0x3d4;
const POLICY_MAINTAIN_TRIGGER: usize = 0x438;
const POLICY_MAINTAIN_COUNT: usize = 0x44c;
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
    all.extend(details::points());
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
        ARRIVAL_DAYS.point(),
        RECALL_DAYS.point(),
        POLICY_TIP.point(),
        POLICY_EFFECT.point(),
        DEFAULT_POLICY.point(),
        CHILD_CONDITIONS.point(),
        Point::keep(0x13cbdfc, "48 83 c2 10", "trading policy localisation key").uses(&[POLICY_KEY]),
        Point::keep(0x13cbdf2, "44 38 7a 57", "trading policy cooldown flag").uses(&[POLICY_COOLDOWN]),
        Point::keep(0x13cbef3, "8b 05 6b 34 f7 00", "trading policy cooldown months define").uses(&[POLICY_COOLDOWN_MONTHS]),
        Point::keep(0x13cc020, "83 b9 4c 04 00 00 00", "trading policy maintain trigger count").uses(&[POLICY_MAINTAIN_COUNT]),
        Point::keep(0x13cc02d, "48 81 c1 38 04 00 00", "trading policy maintain trigger").uses(&[POLICY_MAINTAIN_TRIGGER]),
        Point::keep(0x13cc169, "83 b9 d4 03 00 00 01", "trading policy button trigger count").uses(&[POLICY_BUTTON_COUNT]),
        Point::keep(0x13cc176, "48 81 c1 c0 03 00 00", "trading policy button trigger").uses(&[POLICY_BUTTON_TRIGGER]),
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
    page.put(Field::Incoming, format!("+{}", reads::decimal(incoming, 2)))?;
    page.put(Field::Local, format!("+{}", reads::decimal(local, 2)))?;
    if outgoing == 0 {
        page.put(Field::Outgoing, "0")?;
    } else {
        page.put(Field::Outgoing, format!("-{}", reads::decimal(outgoing, 2)))?;
    }
    page.put(Field::Total, reads::decimal(total, 2))?;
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
        // A temporary power modifier can be the only reason to show this
        // country. Capture it before filtering the separate power table.
        page.trade_details.modifiers(m, node, row, tag)?;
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
    details::capture(m, ctx, n, entry, page)?;
    let actor = ctx.player;
    let who = actor.0 as usize;
    let links = merchants::downstream(m, n.definition)?;
    let collecting = t::collects(m, node, actor)?;
    let has_merchant = m.u8(entry + t::HAS_MERCHANT)? != 0;
    if collecting {
        let mut raw = 0i32;
        INCOME.target().call(m, [node, &raw mut raw as usize, who, 1, 0])?;
        page.trade_income_raw = raw;
        page.put(Field::Income, localized(m, c"INCOME_IN_TRADE", [(c"VAL", Fixed(raw))])?.as_bytes())?;
    } else if DIRECTION.target().call(m, [node, who, 0])? as u8 != 0 {
        let mut raw = 0i32;
        STEERED.target().call(m, [node, &raw mut raw as usize, who])?;
        page.trade_income_raw = raw;
        if raw >= 0 && !links.is_empty() && has_merchant {
            let idx = usize::try_from(m.i32(entry + t::STEER_LINK)?).ok().filter(|&i| i < links.len()).unwrap_or(0);
            let where_name = game_string::read(m, links[idx] + t::NAME)?;
            page.put(Field::Income, localized(m, c"TRANSFER_IN_TRADE", [(c"VAL", Fixed(raw)), (c"WHERE", Text(&where_name))])?.as_bytes())?;
        }
    } else {
        page.trade_income_raw = -1000;
    }
    let home = m.u8(entry + t::HOME)? != 0;
    let end_node = links.is_empty();
    let steers = m.u8(entry + t::MERCHANT_KIND)? != 0;
    let sent = merchants::sent(m, ctx, n)?;
    let here = merchants::present(m, ctx, n)?;
    let envoy = merchants::merchant(m, ctx, n)?;
    let location = p.id(m)?;

    let office_caption = localized(m, c"TRADE_MISSION_OFFICE", [])?;
    let transit_caption = localized(m, c"TRADE_MISSION_TRANSIT", [])?;
    let cancel_caption = localized(m, c"TRADE_CANCEL", [])?;
    page.trade_details.picking_label = localized(m, c"EXPENSEMER", [])?;
    let mut arrival_status = None;
    if has_merchant {
        let mission_text = if m.u8(entry + t::MERCHANT_KIND)? == 1 { transit_caption.as_bytes() } else { office_caption.as_bytes() };
        let envoy_name = match &sent {
            Some(a) => game_string::read(m, a.envoy + merchants::ENVOY_NAME)?,
            None => Vec::new(),
        };
        page.trade_details.merchant_status = localized(m, c"TN_MERCHANT_PRESENT", [(c"NAME", Text(&envoy_name)), (c"TYPE", Text(mission_text))])?;
        page.trade_details.show_cancel_button = false;
    } else if let Some(a) = &sent {
        let days = ARRIVAL_DAYS.target().call(m, [a.mission, &raw const ctx.date as usize])? as i32;
        let envoy_name = game_string::read(m, a.envoy + merchants::ENVOY_NAME)?;
        let mission_text = if m.u8(a.mission + merchants::MISSION_KIND)? == 1 { transit_caption.as_bytes() } else { office_caption.as_bytes() };
        let mut status = localized(m, c"TRADE_MERCHANT_ARRIVAL_TIME", [(c"NAME", Text(&envoy_name)), (c"VAL", Integer(days))])?.into_bytes();
        status.extend_from_slice(b" (");
        status.extend_from_slice(mission_text);
        status.push(b')');
        let status = text(status)?;
        arrival_status = Some(status.clone());
        page.trade_details.merchant_status = status;
        page.trade_details.show_cancel_button = true;
    } else {
        page.trade_details.merchant_status = localized(m, c"TN_SEND_MERCHANT", [])?;
        page.trade_details.show_cancel_button = false;
    }

    let (may_send_free, send_reasons) = game_string::written(m, |out| merchants::MAY_SEND.call(m, [ctx.country.addr(), p.addr(), out, 0, 1, 0]))?;
    let unable_header = localized(m, c"TRADE_MERCHANT_UNABLE", [])?;
    let mut collect_allowed = false;
    let mut transfer_allowed = false;
    for (action, mission, main_key, desc_key) in [
        (Action::Collect, Mission::Collect, c"TRADE_SEND_MERCHANT", c"TRADE_SEND_MERCHANT_DESC"),
        (Action::Transfer, Mission::Steer, if home { c"TRADE_TRANSIT_NODE_CAPITAL" } else { c"TRADE_TRANSIT_NODE" }, c"TRADE_TRANSIT_NODE_DESC"),
    ] {
        let blocked = here.is_some_and(|h| h.arriving || h.mission == mission) || (home && mission == Mission::Steer);
        let allowed = !blocked && may_send_free as u8 != 0;
        if mission == Mission::Collect {
            collect_allowed = allowed;
        } else {
            transfer_allowed = allowed;
        }
        let (main, delayed) = if allowed {
            (localized(m, main_key, [])?, localized(m, desc_key, [])?)
        } else {
            let head = arrival_status.clone().unwrap_or_else(|| unable_header.clone());
            (head, text(&send_reasons)?)
        };
        let order = envoy.filter(|_| allowed).map(|id| merchants::send_written(actor, location, id, mission));
        page.offer(action, Tip::new(main, delayed), order, None)?;
    }

    let steer_locked = crate::envoys::merchant_steer_locked(m, ctx.country)?;
    let recall_allowed = !steer_locked && here.is_some();
    let recall_delayed = if steer_locked {
        let mut s = b"\n\n".to_vec();
        s.extend(game_string::localized(m, c"MERCHANTS_TRADE_STEER_LOCKED".as_ptr() as usize)?);
        s.extend_from_slice(b"\xa7!");
        text(s)?
    } else if let Some(capital) = ctx.country.capital(m)? {
        let days = RECALL_DAYS.target().call(m, [who, p.addr(), capital.addr()])? as i32;
        localized(m, c"TRADE_CANCEL_TIME", [(c"DATE", Integer(days))])?
    } else {
        GameText::empty()
    };
    page.offer(
        Action::Recall,
        Tip::new(cancel_caption.clone(), recall_delayed),
        recall_allowed.then(|| write("cancel_merchant", Block::new().word("node", location).tag("country", actor.letters()))),
        None,
    )?;

    if !has_merchant {
        page.trade_details.envoy_actions.push(EnvoyOption { action: Action::Collect, caption: office_caption, enabled: collect_allowed });
        if !home && !end_node {
            page.trade_details.envoy_actions.push(EnvoyOption { action: Action::Transfer, caption: transit_caption, enabled: transfer_allowed });
        }
    } else {
        if collecting && !home && !end_node {
            page.trade_details.envoy_actions.push(EnvoyOption { action: Action::Transfer, caption: transit_caption, enabled: transfer_allowed });
        } else if steers {
            page.trade_details.envoy_actions.push(EnvoyOption { action: Action::Collect, caption: office_caption, enabled: collect_allowed });
        }
        page.trade_details.envoy_actions.push(EnvoyOption { action: Action::Recall, caption: cancel_caption, enabled: recall_allowed });
    }

    if !has_merchant && envoy.is_none() && (collect_allowed || transfer_allowed) {
        for candidate in crate::envoys::all(m, ctx.country.addr(), crate::envoys::Kind::Merchant)? {
            let state = m.u8(candidate + crate::envoys::AWAY)?;
            let mission_ptr = m.ptr(candidate + merchants::MISSION)?;
            let target_prov = if mission_ptr != 0 { m.ptr(mission_ptr + merchants::MISSION_TARGET)? } else { ctx.country.capital(m)?.map_or(0, |c| c.addr()) };
            if target_prov != 0 && m.i32(target_prov + Province::ID)? == location {
                continue;
            }
            let envoy_id = m.i32(candidate + merchants::ENVOY_ID)?;
            let mut caption = game_string::read(m, candidate + merchants::ENVOY_NAME)?;
            if state != 0 {
                if let Some(target) = Province::from_addr(target_prov) {
                    if let Some(node_obj) = target.trade_node(m)? {
                        if let Some(def) = node_obj.definition(m)? {
                            caption.extend_from_slice(b" (");
                            caption.extend_from_slice(&def.name().read(m)?);
                            caption.push(b')');
                        }
                    }
                }
            }
            let caption = text(caption)?;
            let can_pick = state != 1;
            for (collect, mission, allowed_mission) in [(true, Mission::Collect, collect_allowed), (false, Mission::Steer, transfer_allowed)] {
                if !allowed_mission {
                    continue;
                }
                let action = Action::ReassignMerchant { envoy: envoy_id, collect };
                let order = can_pick.then(|| merchants::send_written(actor, location, envoy_id, mission));
                page.choice(action, [], order)?;
                let dest = if collect { &mut page.trade_details.collect_merchants } else { &mut page.trade_details.transfer_merchants };
                dest.push(MerchantChoice { action, caption: caption.clone(), enabled: can_pick });
            }
        }
    }
    let (may, why) = game_string::written(m, |out| merchants::MAY_STEER.call(m, [node, who, out]))?;
    for (i, target) in links.into_iter().enumerate() {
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
    let node_name = game_string::read(m, n.definition + t::NAME)?;
    let node_location = m.u32(n.definition + merchants::LOCATION)?;
    let confirm_ctx = PolicyConfirmContext { db, node, actor, who, node_name: &node_name, node_location };
    for i in 0..len as usize {
        let policy = m.ptr(list + 8 * i)?;
        if policy == 0 {
            continue;
        }
        if m.i32(policy + merchants::POLICY_POTENTIAL_LEN)? > 0 && !crate::conditions::holds(m, policy + merchants::POLICY_POTENTIAL, actor, 0)? {
            continue;
        }
        let index = m.i32(policy + merchants::POLICY_INDEX)?;
        let sprite = text(game_string::read(m, policy + merchants::POLICY_SPRITE)?)?;
        let active = current == policy;
        let allowed = merchants::MAY_CHOOSE.call(m, [node, who, policy, 0])? as u8 != 0;
        let enabled = if active { has_merchant } else { allowed };
        let tip = tooltip(m, |out| POLICY_TIP.target().call(m, [policy, ctx.country.addr(), node, usize::from(active), out]))?;
        page.trade_details.policies.push(TradePolicy { index, sprite, active, enabled });
        let can_select = has_merchant && !active && allowed;
        let prompt = if can_select { Some(policy_confirmation(m, &confirm_ctx, policy)?) } else { None };
        page.offer(
            Action::Policy(index),
            tip,
            can_select.then(|| {
                let members = Block::new().tag("dummy", actor.letters()).word("dummy", definition).word("dummy", index);
                write("select_trading_policy", Block::new().block("members", members))
            }),
            prompt,
        )?;
    }
    Ok(())
}

struct PolicyConfirmContext<'a> {
    db: usize,
    node: usize,
    actor: Tag,
    who: usize,
    node_name: &'a [u8],
    node_location: u32,
}

fn policy_confirmation(m: &Memory, ctx: &PolicyConfirmContext<'_>, policy: usize) -> GResult<ConfirmPrompt> {
    let PolicyConfirmContext { db, node, actor, who, node_name, node_location } = *ctx;
    let policy_key = std::ffi::CString::new(game_string::key(m, policy + POLICY_KEY)?).map_err(|e| e.to_string())?;
    let title = localized(m, &policy_key, [])?;
    let (_, mut body) = game_string::written(m, |out| POLICY_EFFECT.target().call(m, [policy, out, who, node]))?;
    let desc = if m.u8(policy + POLICY_COOLDOWN)? == 0 {
        localized(m, c"CONFIRM_SELECT_TRADING_POLICY_DESC_NO_COOLDOWN", [(c"NAME", Text(title.as_bytes())), (c"NODE", Text(node_name))])?
    } else {
        let months = m.i32(m.at(POLICY_COOLDOWN_MONTHS))?;
        localized(m, c"CONFIRM_SELECT_TRADING_POLICY_DESC", [(c"NAME", Text(title.as_bytes())), (c"NODE", Text(node_name)), (c"MONTHS", Integer(months))])?
    };
    body.extend_from_slice(desc.as_bytes());
    let default_policy = DEFAULT_POLICY.target().call(m, [db, who])?;
    if default_policy != 0 {
        let (_from, mut scope) = crate::conditions::Scope::with_province_from(m, actor, node_location)?;
        let scope_at = scope.address();
        let if_lines = if m.i32(policy + POLICY_MAINTAIN_COUNT)? != 0 {
            game_string::written(m, |out| crate::conditions::LINES.call(m, [policy + POLICY_MAINTAIN_TRIGGER, out, scope_at, 0, 0, 0]))?.1
        } else if m.i32(policy + POLICY_BUTTON_COUNT)? > 1 {
            game_string::written(m, |out| CHILD_CONDITIONS.target().call(m, [policy + POLICY_BUTTON_TRIGGER, out, scope_at, 0, 0, 0]))?.1
        } else {
            Vec::new()
        };
        if !if_lines.is_empty() {
            let def_key = std::ffi::CString::new(game_string::key(m, default_policy + POLICY_KEY)?).map_err(|e| e.to_string())?;
            let def_name = localized(m, &def_key, [])?;
            let maintained = localized(m, c"TRADING_POLICY_MAINTAINED_IF", [(c"DEFAULT", Text(def_name.as_bytes())), (c"IF", Text(&if_lines))])?;
            body.extend_from_slice(maintained.as_bytes());
        }
    }
    Ok(ConfirmPrompt::country_message(title, text(body)?))
}
