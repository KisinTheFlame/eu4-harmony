//! Trade: the trade nodes, and one node as the trade node view shows it
//! (docs/game/provinces/trade.md). The view shows every country's trade power and
//! merchants in any node the player has discovered, so the player's view
//! leaves out only the nodes none of whose provinces the player has
//! discovered, which the trade map leaves out.
use super::{geography, thousandths, with_state, Ctx, GResult, Session, Status, Tag};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Province, TradeNode as NativeTradeNode, TradeNodeDefinition};
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::trade::args;
use eu4_harmony_remote::{
    trade::{Flow, Merchant, MerchantAction, NodeValue, TradeNode, TradePower},
    CountryTag,
};
use std::collections::BTreeSet;

pub(super) use eu4_harmony_core_world::domain::foreign::trade::*;

// Shared query points are registered once by the world domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

fn key_of(m: &Memory, definition: TradeNodeDefinition) -> GResult<String> {
    Ok(definition.key().key(m)?)
}

/// The definitions of the nodes `session` sees: every node in the full view; in
/// the player's view those with a province the player has discovered.
fn seen(session: Session) -> GResult<Option<BTreeSet<TradeNodeDefinition>>> {
    if session.sees_full() {
        return Ok(None);
    }
    let eyes = session.eyes();
    let mut seen = BTreeSet::new();
    for address in with_state(|s| s.geography.addresses(session.m, &session.ctx))? {
        let Some(prov) = Province::from_addr(address) else {
            continue;
        };
        if let Some(node) = prov.trade_node(session.m)? {
            if !geography::undiscovered(session.m, eyes, address)? {
                if let Some(definition) = node.definition(session.m)? {
                    seen.insert(definition);
                }
            }
        }
    }
    Ok(Some(seen))
}

/// Every trade node with its value; in the player's view those with a
/// province the player has discovered.
pub fn list(session: Session) -> GResult<Vec<NodeValue>> {
    let Session { m, ctx, .. } = session;
    let seen = seen(session)?;
    let mut out = Vec::new();
    for node in trade_nodes(m, &ctx)? {
        let Some(definition) = node.definition(m)? else {
            continue;
        };
        if seen.as_ref().is_none_or(|s| s.contains(&definition)) {
            out.push((node, definition));
        }
    }
    out.into_iter()
        .map(|(node, definition)| {
            Ok(NodeValue {
                node: key_of(m, definition)?,
                name: game_string::shown(m, definition.addr() + NAME)?,
                value: thousandths(node.read_at::<i32>(m, VALUE)?),
            })
        })
        .collect()
}

/// The incoming items of a node: (from definition, value).
fn incoming(m: &Memory, node: NativeTradeNode) -> GResult<Vec<(TradeNodeDefinition, i32)>> {
    let begin = node.read_at::<usize>(m, INCOMING)?;
    let count = containers::span(begin, node.read_at::<usize>(m, INCOMING + 8)?, INCOMING_SIZE, MOST)?;
    (0..count)
        .map(|i| begin + i * INCOMING_SIZE)
        .map(|item| {
            let from = TradeNodeDefinition::from_addr(m.ptr(item + INCOMING_FROM)?).ok_or_else(|| "null incoming trade node definition".to_string())?;
            Ok((from, m.i32(item + INCOMING_VALUE)?))
        })
        .collect()
}

/// One trade node, by its key; in the player's view one none of whose
/// provinces the player has discovered is refused.
pub fn node(session: Session, args::Node { node: key }: args::Node) -> GResult<TradeNode> {
    let Session { m, ctx, .. } = session;
    let all = trade_nodes(m, &ctx)?;
    let mut found = None;
    for &node in &all {
        let Some(definition) = node.definition(m)? else {
            continue;
        };
        if key_of(m, definition)? == key {
            found = Some((node, definition));
        }
    }
    let Some((node, definition)) = found else {
        return super::fail(Status::NotFound, format!("no trade node {key}"));
    };
    if seen(session)?.is_some_and(|s| !s.contains(&definition)) {
        return super::fail(Status::NotFound, format!("the player has not discovered trade node {key}"));
    }
    let by_definition = |d: TradeNodeDefinition| -> GResult<NativeTradeNode> {
        let place = d.read_at::<i32>(m, INDEX)?;
        all.get((place as usize).wrapping_sub(1)).copied().filter(|_| place > 0).ok_or_else(|| format!("no trade node {place}").into())
    };
    let incoming_flows =
        incoming(m, node)?.into_iter().map(|(from, value)| Ok(Flow { node: key_of(m, from)?, ducats: thousandths(value) })).collect::<GResult<_>>()?;
    let links = links(m, definition)?;
    let mut outgoing = Vec::new();
    for &to in &links {
        let target = by_definition(to)?;
        let ducats = incoming(m, target)?.into_iter().filter(|&(from, _)| from == definition).map(|(_, v)| v).sum();
        outgoing.push(Flow { node: key_of(m, to)?, ducats: thousandths(ducats) });
    }
    let mut countries = countries_in(m, &ctx, node, &links)?;
    countries.sort_by(|a, b| b.power.total_cmp(&a.power));
    Ok(TradeNode {
        node: key,
        name: game_string::shown(m, definition.addr() + NAME)?,
        value: thousandths(node.read_at::<i32>(m, VALUE)?),
        local_value: thousandths(node.read_at::<i32>(m, LOCAL_VALUE)?),
        incoming: incoming_flows,
        outgoing,
        countries,
    })
}

/// The definitions a node's links lead to, in their order.
fn links(m: &Memory, definition: TradeNodeDefinition) -> GResult<Vec<TradeNodeDefinition>> {
    let begin = definition.read_at::<usize>(m, LINKS)?;
    let count = containers::span(begin, definition.read_at::<usize>(m, LINKS + 8)?, LINK_SIZE, MOST)?;
    (0..count)
        .map(|i| {
            let target = TradeNodeDefinition::from_addr(m.ptr(begin + i * LINK_SIZE + LINK_TO)?)
                .ok_or_else(|| "null trade node link target".to_string())?;
            Ok(target)
        })
        .collect()
}

/// The countries with trade power, a merchant or their home in the node, as
/// the view lists them.
fn countries_in(m: &Memory, ctx: &Ctx, node: NativeTradeNode, links: &[TradeNodeDefinition]) -> GResult<Vec<TradePower>> {
    let entries = node.read_at::<usize>(m, ENTRIES)?;
    let mut out = Vec::new();
    for tag in geography::countries(m, ctx)? {
        if !tag.normal() {
            continue;
        }
        let entry = entries + tag.index() as usize * ENTRY_SIZE;
        if Tag(m.u64(entry + ENTRY_TAG)?).0 != tag.0 {
            continue;
        }
        let fixed = |at: usize| m.i32(entry + at);
        let bound = ((fixed(MAX_DEMAND)? as i64 * fixed(MAX_POWER)? as i64) / 1000).max(0) as i32;
        let power = fixed(OWN_POWER)?.min(bound) + fixed(GOT)? - fixed(GIVEN)?;
        let has_merchant = m.u8(entry + HAS_MERCHANT)? != 0;
        let home = m.u8(entry + HOME)? != 0;
        if power == 0 && !has_merchant && !home {
            continue;
        }
        let merchant = if !has_merchant {
            None
        } else if m.u8(entry + MERCHANT_KIND)? == STEER {
            let link = m.i32(entry + STEER_LINK)?;
            let toward = links.get(link as usize).filter(|_| link >= 0).map(|&d| key_of(m, d)).transpose()?;
            Some(Merchant { action: MerchantAction::Steer, toward })
        } else {
            Some(Merchant { action: MerchantAction::Collect, toward: None })
        };
        let mut share = 0i32;
        let out_at = &mut share as *mut i32 as usize;
        SHARE.call(m, [node.addr(), out_at, tag.0 as usize])?;
        let collects = collects(m, node.addr(), tag)?;
        out.push(TradePower { country: CountryTag(tag.letters()), power: thousandths(power), share: share as f64 / 10.0, collects, home, merchant });
    }
    Ok(out)
}

crate::catalogue::bind! {
    eu4_harmony_remote::trade: TradeRequest => TradeAnswer;
    Nodes => list;
    Node => node;
}
