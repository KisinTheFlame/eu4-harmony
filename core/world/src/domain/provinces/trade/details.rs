//! Trade node links, fleet missions, pirate hunting and temporary power.
//! Only stable destinations, tags and finished game text reach the GUI.
use super::*;
#[cfg(test)]
mod tests;
use crate::{
    domain::{alerts::TradeNodeId, discovered},
    economy::{
        localized,
        Value::{Fixed, Text},
    },
};

const INCOMING_DEFINITIONS: usize = 0x80;
const PIRATE_HUNT: usize = 0xc4;
const PIRATE_GUNS: usize = 0x21e0;
const HUNTER_GUNS: usize = 0x21f8;
const PRIVATEER_POWER: usize = 0x20;
const MODIFIERS: usize = 0x90;
const NEXT: usize = 0x10;
const FLAT: usize = 0x34;
const PERCENT: usize = 0x38;
const MAX_ROWS: usize = 4096;

static KNOWN: CheckedCall<2> = CheckedCall::direct(0x13cc90b, "e8 d0 8c fa fe", "Any discovered province in the linked node");
static PROTECTING: CheckedCall<2> = CheckedCall::direct(0x13d33aa, "e8 e1 84 78 ff", "Ships protecting trade in this node");
static PRIVATEERS: CheckedCall<2> = CheckedCall::direct(0x13d33d8, "e8 c3 83 78 ff", "Ships privateering in this node");
static PERCENTAGE: CheckedCall<5> = CheckedCall::direct(0x13d06e6, "e8 a5 b7 0e 00", "Pirate hunting penalty as a percentage");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x13d34e4, "e8 57 07 33 00", "Pirate hunting penalty without percent sign");
static GUNS: CheckedCall<3> = CheckedCall::direct(0x13d3535, "e8 26 bc 0e 00", "Abbreviate gun counts");
static MODIFIER_TIP: CheckedCall<2> = CheckedCall::direct(0x13d2e65, "e8 26 a9 ff ff", "Trade power modifier and expiration");

pub(super) fn points() -> Vec<Point> {
    vec![
        KNOWN.point(),
        PROTECTING.point(),
        PRIVATEERS.point(),
        PERCENTAGE.point(),
        DECIMAL.point(),
        GUNS.point(),
        MODIFIER_TIP.point(),
        Point::keep(0x13d55c0, "48 8b 8a 88 00 00 00 48 2b 8a 80 00 00 00 48 c1 f9 03", "Incoming trade node definitions")
            .uses(&[INCOMING_DEFINITIONS + 8, INCOMING_DEFINITIONS]),
        Point::keep(0x13d06c1, "8b 89 c4 00 00 00 f7 d9", "Negated pirate hunting penalty").uses(&[PIRATE_HUNT]),
        Point::keep(0x13d351a, "48 63 88 20 01 00 00 48 8b 83 e0 21 00 00", "Privateer guns by node").uses(&[merchants::INDEX, PIRATE_GUNS]),
        Point::keep(0x13d3544, "48 63 91 20 01 00 00 48 8b 8b f8 21 00 00", "Hunter guns by node").uses(&[merchants::INDEX, HUNTER_GUNS]),
        Point::keep(0x13d3400, "8b 5a 20", "Privateer trade power").uses(&[PRIVATEER_POWER]),
        Point::keep(0x13d815b, "48 8b bb 90 00 00 00", "Trade power modifiers by country").uses(&[MODIFIERS]),
        Point::keep(0x13d84fe, "48 8b 7f 10", "Next trade power modifier").uses(&[NEXT]),
        Point::keep(0x13d8170, "48 8b 07 83 78 34 00 75 0a 83 78 38 00", "Nonzero flat or percentage trade power").uses(&[FLAT, PERCENT]),
        Point::keep(0x13d82de, "49 89 5f 50 4d 89 6f 58 4d 89 67 60", "Trade modifier tooltip inputs").uses(&[
            std::mem::offset_of!(ModifierRow, tag),
            std::mem::offset_of!(ModifierRow, modifier),
            std::mem::offset_of!(ModifierRow, node),
        ]),
        Point::keep(0x13cd7c8, "4d 8b 45 60 4d 8d 75 50", "Read node and country for a trade modifier")
            .uses(&[std::mem::offset_of!(ModifierRow, node), std::mem::offset_of!(ModifierRow, tag)]),
        Point::keep(0x13cd7fd, "49 8b 55 58 48 3b 17", "Match the trade modifier by identity").uses(&[std::mem::offset_of!(ModifierRow, modifier)]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingNode {
    pub name: GameText,
    pub tip: Tip,
    pub node: TradeNodeId,
    pub location: Option<ProvinceId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerModifier {
    pub country: Tag,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvoyOption {
    pub action: Action,
    pub caption: GameText,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MerchantChoice {
    pub action: Action,
    pub caption: GameText,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradePolicy {
    pub index: i32,
    pub sprite: GameText,
    pub active: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TradeDetails {
    pub incoming: Vec<IncomingNode>,
    pub outgoing: Vec<IncomingNode>,
    pub modifiers: Vec<PowerModifier>,
    pub pirates: Option<Tag>,
    pub merchant_status: GameText,
    pub picking_label: GameText,
    pub show_cancel_button: bool,
    pub envoy_actions: Vec<EnvoyOption>,
    pub collect_merchants: Vec<MerchantChoice>,
    pub transfer_merchants: Vec<MerchantChoice>,
    pub policies: Vec<TradePolicy>,
}

// The native formatter only reads these three fields. It never touches the
// row's GUI base, and writes to a caller-owned string. No live row is needed.
#[repr(C)]
struct ModifierRow {
    unused: [u8; 0x50],
    tag: u64,
    modifier: usize,
    node: usize,
}

impl TradeDetails {
    pub(in crate::domain::provinces) fn bytes(&self) -> usize {
        self.incoming.capacity() * size_of::<IncomingNode>()
            + self.incoming.iter().map(|r| r.name.byte_len() + r.tip.bytes()).sum::<usize>()
            + self.outgoing.capacity() * size_of::<IncomingNode>()
            + self.outgoing.iter().map(|r| r.name.byte_len() + r.tip.bytes()).sum::<usize>()
            + self.modifiers.capacity() * size_of::<PowerModifier>()
            + self.modifiers.iter().map(|r| r.tip.bytes()).sum::<usize>()
            + self.merchant_status.byte_len()
            + self.picking_label.byte_len()
            + self.envoy_actions.capacity() * size_of::<EnvoyOption>()
            + self.envoy_actions.iter().map(|r| r.caption.byte_len()).sum::<usize>()
            + self.collect_merchants.capacity() * size_of::<MerchantChoice>()
            + self.collect_merchants.iter().map(|r| r.caption.byte_len()).sum::<usize>()
            + self.transfer_merchants.capacity() * size_of::<MerchantChoice>()
            + self.transfer_merchants.iter().map(|r| r.caption.byte_len()).sum::<usize>()
            + self.policies.capacity() * size_of::<TradePolicy>()
            + self.policies.iter().map(|r| r.sprite.byte_len()).sum::<usize>()
    }

    pub(super) fn modifiers(&mut self, m: &Memory, node: usize, entry: usize, country: Tag) -> GResult<()> {
        let first = m.ptr(entry + MODIFIERS)?;
        if first == 0 {
            return Ok(());
        }
        for link in containers::chain(m, first, NEXT, MAX_ROWS)? {
            let modifier = m.ptr(link)?;
            if modifier == 0 || (m.i32(modifier + FLAT)? == 0 && m.i32(modifier + PERCENT)? == 0) {
                continue;
            }
            if self.modifiers.len() == MAX_ROWS {
                return Err("too many trade power modifiers".to_string().into());
            }
            let row = ModifierRow { unused: [0; 0x50], tag: country.0, modifier, node };
            let (_, tip) = game_string::written(m, |out| MODIFIER_TIP.target().call(m, [&raw const row as usize, out]))?;
            self.modifiers.push(PowerModifier { country, tip: text(tip)?.into() });
        }
        Ok(())
    }
}

fn incoming_tip(known: bool, discovered: bool) -> Option<&'static std::ffi::CStr> {
    match (known, discovered) {
        (false, _) => Some(c"TRADE_NODE_NOT_YET_DISCOVERED"),
        (true, false) => Some(c"TRADE_NODE_LOCATION_NOT_YET_DISCOVERED"),
        (true, true) => None,
    }
}

fn node_links(m: &Memory, ctx: &Ctx, definitions: Vec<usize>, count: usize, provinces: crate::ProvinceArray) -> GResult<Vec<IncomingNode>> {
    let nodes = ctx.world.read_at::<usize>(m, t::NODES)?;
    let mut rows = Vec::new();
    for target in definitions {
        if target == 0 {
            continue;
        }
        let index = m.i32(target + t::INDEX)? as usize;
        if !(1..count).contains(&index) {
            continue;
        }
        let address = nodes + index * t::NODE_SIZE;
        let Some(node) = TradeNodeId::identify(m, ctx.world, address)? else { continue };
        if m.ptr(address + t::DEFINITION)? != target {
            continue;
        }
        let known = KNOWN.target().call(m, [ctx.country.addr(), target])? as u8 != 0;
        let name = if known { text(game_string::read(m, target + t::NAME)?)? } else { text(b"?????")? };
        let location = ProvinceId::new(m.i32(target + merchants::LOCATION)? as u32);
        let location = match location.and_then(|id| provinces.get(id.get() as usize)) {
            Some(p) if discovered(m, p, ctx.player)? => location,
            _ => None,
        };
        let tip = match incoming_tip(known, location.is_some()) {
            Some(key) => localized(m, key, [])?.into(),
            None => Tip::default(),
        };
        rows.push(IncomingNode { name, tip, node, location });
    }
    Ok(rows)
}

fn piracy(m: &Memory, ctx: &Ctx, node: usize, count: usize, page: &mut Page) -> GResult<()> {
    let penalty = m.i32(node + PIRATE_HUNT)?.wrapping_neg();
    let (_, label) = game_string::written(m, |out| PERCENTAGE.target().call(m, [out, &raw const penalty as usize, 2, 0, 1]))?;
    page.put(Field::Privateering, label)?;
    let index = m.i32(node + merchants::INDEX)? as usize;
    if !(1..count).contains(&index) {
        return Ok(());
    }
    let guns = |offset| -> GResult<Vec<u8>> {
        let table = ctx.world.read_at::<usize>(m, offset)?;
        let number = if table == 0 { 0 } else { m.i32(table + index * size_of::<i32>())? };
        Ok(game_string::written(m, |out| GUNS.target().call(m, [out, number as usize, 2]))?.1)
    };
    let pirate = guns(PIRATE_GUNS)?;
    let hunt = guns(HUNTER_GUNS)?;
    let amount = penalty.wrapping_mul(100);
    let (_, number) = game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const amount as usize, 2, 0]))?;
    let color = if amount == 0 { b"\xa7G" } else { b"\xa7R" };
    let penalty = [color.as_slice(), &number, b"\xa7!"].concat();
    // Vanilla uses HUNT. Also supply EFFICIENCY for alternate localisations.
    let tip =
        localized(m, c"PIRATE_HUNT_TOOLTIP", [(c"HUNT", Text(&hunt)), (c"EFFICIENCY", Text(&hunt)), (c"PIRATE", Text(&pirate)), (c"PENALTY", Text(&penalty))])?;
    page.explain(Field::Privateering, tip)
}

fn ships(m: &Memory, actor: Tag, node: usize, entry: usize, page: &mut Page) -> GResult<()> {
    let tag = actor.0 as usize;
    let count = PROTECTING.target().call(m, [node, tag])? as i32;
    let mut power = 0i32;
    SHIPS.target().call(m, [node, &raw mut power as usize, tag, 0])?;
    let count = count.to_string();
    page.put(Field::Ships, &count)?;
    let main = localized(m, c"TRADE_SHIPS_IN_NODE", [(c"COUNT", Text(count.as_bytes())), (c"TRADEPOWER", Fixed(power))])?;
    let privateer_power = m.i32(entry + PRIVATEER_POWER)?;
    let delayed = if privateer_power > 0 {
        let count = (PRIVATEERS.target().call(m, [node, tag])? as i32).to_string();
        localized(m, c"PRIVATEERS_IN_NODE", [(c"PRIVATEERCOUNT", Text(count.as_bytes())), (c"PRIVATEERTRADEPOWER", Fixed(privateer_power))])?
    } else {
        GameText::empty()
    };
    page.explain_pair(Field::Ships, main, delayed)
}

fn incoming(m: &Memory, ctx: &Ctx, definition: usize, count: usize, provinces: crate::ProvinceArray) -> GResult<Vec<IncomingNode>> {
    node_links(m, ctx, containers::pointers(m, definition + INCOMING_DEFINITIONS, MAX_ROWS)?, count, provinces)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, n: &merchants::Node, entry: usize, page: &mut Page) -> GResult<()> {
    let count = containers::bounded(ctx.world.read_at::<i32>(m, t::NODE_COUNT)?, t::MOST)?;
    let provinces = crate::province_array(m, ctx.world)?;
    let outgoing_defs = merchants::downstream(m, n.definition)?;
    page.trade_details.incoming = incoming(m, ctx, n.definition, count, provinces)?;
    page.trade_details.outgoing = node_links(m, ctx, outgoing_defs, count, provinces)?;
    page.trade_details.pirates = crate::country_named(m, ctx, eu4_harmony_remote::CountryTag(*b"PIR")).ok();
    piracy(m, ctx, n.address, count, page)?;
    ships(m, ctx.player, n.address, entry, page)
}
