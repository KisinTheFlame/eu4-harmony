use super::trade::{self, DEFINITION, ENTRIES, ENTRY_SIZE, HAS_MERCHANT, HOME, KEY, LINKS, LINK_SIZE, LINK_TO, MOST, NAME, STEER_LINK};
use crate::{
    commands::{write, Block},
    envoys::{self, Kind},
    Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    points::{GameFunction, Point},
};
use eu4_harmony_remote::merchants::Mission;
/// The trade nodes' and their countries' fields are trade's: a node's own
/// index, i32, and the province where a node's definition lies, i32.
pub const INDEX: usize = 0x120;
pub const LOCATION: usize = 0xdc;
/// Whether the country may send a merchant to the node, and the rules, the
/// ones that hold too: `(country, location, text, already there counts,
/// needs a free one, _) -> bool`.
pub const MAY_SEND: GameFunction<6> = GameFunction::at(0x3532c0);
/// Whether the country's merchant may steer there, and why not: `(node, tag,
/// reasons) -> bool`.
pub const MAY_STEER: GameFunction<3> = GameFunction::at(0xb5b290);
/// An envoy's ID, i32, and its mission; a mission's trade node, and its
/// phase, i32, [`RETURNING`] once the merchant is recalled.
pub const ENVOY_ID: usize = 0x44;
pub const ENVOY_NAME: usize = 0x20;
pub const MISSION: usize = 0x10;
pub const MISSION_TARGET: usize = 0x38;
pub const MISSION_NODE: usize = 0x80;
pub const PHASE: usize = 0x98;
pub const RETURNING: i32 = 2;
/// A merchant's mission's kind, u8: 0 collect, 1 steer.
pub const MISSION_KIND: usize = 0x9c;
/// The trading policies: `() -> database`, its policies an array of
/// pointers and their count, i32.
pub const POLICIES: GameFunction<0> = GameFunction::at(0xd38b60);
pub const POLICY_LIST: usize = 0x48;
pub const POLICY_COUNT: usize = 0x54;
/// A policy's key (`std::string`), sprite (`std::string`), index (i32), and
/// visibility trigger.
pub const POLICY_KEY: usize = 0x10;
pub const POLICY_SPRITE: usize = 0x30;
pub const POLICY_INDEX: usize = 0x50;
pub const POLICY_POTENTIAL: usize = 0x348;
pub const POLICY_POTENTIAL_LEN: usize = 0x35c;
/// A country's entry: its trading policy there, or null.
pub const POLICY: usize = 0xb0;
/// Whether the country may choose the policy in the node, and why not:
/// `(node, tag, policy, reasons) -> bool`, appending to `reasons`.
pub const MAY_CHOOSE: GameFunction<4> = GameFunction::at(0xb5c6a0);

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0x2741b4usize, "48 03 46 18", "trade node's countries").uses(&[ENTRIES]),
        Point::keep(0x2741c7usize, "80 b8 ae 00 00 00 00", "merchant present").uses(&[HAS_MERCHANT]),
        Point::keep(0x101d025usize, "80 b9 ad 00 00 00 00", "home node").uses(&[HOME]),
        Point::keep(0x5da5c4usize, "44 89 80 a8 00 00 00", "steered along").uses(&[STEER_LINK]),
        Point::keep(0x101cb42usize, "48 8b 90 a8 00 00 00 48 63 82 dc 00 00 00", "trade node location").uses(&[DEFINITION, LOCATION]),
        Point::keep(0x13fd6c7usize, "8b 8a 20 01 00 00", "trade node index").uses(&[INDEX]),
        Point::keep(0x13fce02usize, "4c 8b 88 98 00 00 00 4c 8b 80 a0 00 00 00", "trade node links").uses(&[LINKS]),
        Point::keep(0x13fce42usize, "48 6b c8 78", "trade node link size").uses(&[LINK_SIZE]),
        Point::keep(0xb5bdf6usize, "48 8b 44 11 30", "link's node").uses(&[LINK_TO]),
        // The trade node's writer in saves writes its definition's key, and
        // the province tooltip its name (docs/game/provinces/provinces.md).
        Point::keep(0x9d7595usize, "48 8b 98 a8 00 00 00 48 83 c3 10", "trade node key").uses(&[KEY]),
        Point::keep(0x9f0e20usize, "4c 8b 88 a8 00 00 00 49 83 c1 30", "trade node name").uses(&[NAME]),
        Point::keep(MAY_SEND, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "may send a merchant"),
        Point::keep(MAY_STEER, "48 89 5c 24 08 55 48 8b ec 48 81 ec 80 00 00 00", "may steer"),
        Point::keep(0x274834usize, "44 39 52 44", "merchant's ID").uses(&[ENVOY_ID]),
        Point::keep(0x13d0ac1usize, "4c 8d 4b 20", "merchant's name").uses(&[ENVOY_NAME]),
        Point::keep(0x2748d4usize, "49 8b 51 10", "merchant's mission").uses(&[MISSION]),
        Point::keep(0x13d0996usize, "48 8b 51 38", "merchant mission target province").uses(&[MISSION_TARGET]),
        Point::keep(0x274257usize, "88 81 9c 00 00 00", "merchant's mission kind").uses(&[MISSION_KIND]),
        // A recall sends the mission home: its node, and the phase it sets.
        Point::keep(0x25ba8eusize, "48 8b 81 80 00 00 00", "mission's trade node").uses(&[MISSION_NODE]),
        Point::keep(0x25baf7usize, "c7 83 98 00 00 00 02 00 00 00", "mission returning").uses(&[PHASE]),
        Point::keep(POLICIES, "48 89 5c 24 18 57 48 83 ec 20 48 8b 05 07 33 6f 01", "trading policies"),
        // The default policy is the first of the list whose conditions hold.
        Point::keep(0xd397dfusize, "48 8b 71 48 48 63 41 54", "trading policies' list").uses(&[POLICY_LIST, POLICY_COUNT]),
        // The policy's tooltip names it by its key's localisation.
        Point::keep(0xd37c7fusize, "48 8d 59 10", "trading policy key").uses(&[POLICY_KEY]),
        Point::keep(0x13cb968usize, "49 8d 54 24 30 ff 90 b0 02 00 00", "trading policy sprite").uses(&[POLICY_SPRITE]),
        Point::keep(0x13d59d9usize, "48 8b 99 50 03 00 00 48 63 81 5c 03 00 00", "trading policy potential")
            .uses(&[POLICY_POTENTIAL + 8, POLICY_POTENTIAL_LEN]),
        // The policy button's click: the command's policy and node.
        Point::keep(0x13cba84usize, "44 8b a1 d8 00 00 00", "trade node definition index").uses(&[trade::INDEX]),
        Point::keep(0x13cba8fusize, "4c 63 70 50", "trading policy index").uses(&[POLICY_INDEX]),
        Point::keep(0x13cc601usize, "48 8b ab b0 00 00 00", "node's trading policy").uses(&[POLICY]),
        Point::keep(MAY_CHOOSE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48 89 7c 24 20 41 56", "may choose a trading policy"),
    ]
}

/// A trade node of the world's.
pub struct Node {
    pub address: usize,
    pub definition: usize,
    pub key: String,
}

pub fn nodes(m: &Memory, ctx: &Ctx) -> GResult<Vec<Node>> {
    trade::nodes(m, ctx)?
        .into_iter()
        .map(|address| {
            let definition = m.ptr(address + DEFINITION)?;
            Ok(Node { address, definition, key: game_string::key(m, definition + KEY)? })
        })
        .collect()
}

pub fn node(m: &Memory, ctx: &Ctx, key: &str) -> GResult<Node> {
    nodes(m, ctx)?.into_iter().find(|n| n.key == key).ok_or_else(|| envoys::checks::unknown("trade node", key))
}

pub fn name(m: &Memory, definition: usize) -> GResult<String> {
    Ok(game_string::shown(m, definition + NAME)?)
}

/// The player's entry in the node.
pub fn entry(m: &Memory, ctx: &Ctx, node: &Node) -> GResult<usize> {
    Ok(m.ptr(node.address + ENTRIES)? + ctx.player.index() as usize * ENTRY_SIZE)
}

/// The definitions of the nodes downstream, in the links' order.
pub fn downstream(m: &Memory, definition: usize) -> GResult<Vec<usize>> {
    let (begin, end) = (m.ptr(definition + LINKS)?, m.ptr(definition + LINKS + 8)?);
    (0..containers::span(begin, end, LINK_SIZE, MOST)?).map(|i| Ok(m.ptr(begin + i * LINK_SIZE + LINK_TO)?)).collect()
}

/// The player's merchant in the node, or on its way there: what it does,
/// whether it is still on its way, and where it steers to.
#[derive(Clone, Copy)]
pub struct Present {
    pub mission: Mission,
    pub arriving: bool,
    pub steers_to: Option<usize>,
}

/// The player's merchant whose mission is in the node, not recalled, and
/// the mission.
pub struct MerchantAssignment {
    pub envoy: usize,
    pub mission: usize,
}

pub fn sent(m: &Memory, ctx: &Ctx, node: &Node) -> GResult<Option<MerchantAssignment>> {
    let location = (node.definition != 0).then(|| m.i32(node.definition + LOCATION)).transpose()?;
    for envoy in envoys::all(m, ctx.country.addr(), Kind::Merchant)? {
        let mission = m.ptr(envoy + MISSION)?;
        if mission == 0 || m.i32(mission + PHASE)? == RETURNING {
            continue;
        }
        let matches_node = m.ptr(mission + MISSION_NODE)? == node.address;
        let matches_target = if !matches_node && m.u8(envoy + envoys::AWAY)? != 0 {
            let target = m.ptr(mission + MISSION_TARGET)?;
            target != 0 && Some(m.i32(target + eu4_harmony_core_native::objects::Province::ID)?) == location
        } else {
            false
        };
        if matches_node || matches_target {
            return Ok(Some(MerchantAssignment { envoy, mission }));
        }
    }
    Ok(None)
}

pub fn present(m: &Memory, ctx: &Ctx, node: &Node) -> GResult<Option<Present>> {
    let entry = entry(m, ctx, node)?;
    let arrived = m.u8(entry + HAS_MERCHANT)? != 0;
    let mission = match sent(m, ctx, node)? {
        Some(MerchantAssignment { mission, .. }) => {
            if m.u8(mission + MISSION_KIND)? == 0 {
                Mission::Collect
            } else {
                Mission::Steer
            }
        }
        None if !arrived => return Ok(None),
        None if trade::collects(m, node.address, ctx.player)? => Mission::Collect,
        None => Mission::Steer,
    };
    let steers_to = if arrived && mission == Mission::Steer {
        let along = m.i32(entry + STEER_LINK)?;
        usize::try_from(along).ok().and_then(|i| downstream(m, node.definition).ok()?.get(i).copied())
    } else {
        None
    };
    Ok(Some(Present { mission, arriving: !arrived, steers_to }))
}

/// The merchant the trade view sends for a mission in the node: the one the
/// player has there, whose mission then changes, or else a free one.
pub fn merchant(m: &Memory, ctx: &Ctx, node: &Node) -> GResult<Option<i32>> {
    selected(m, ctx, node)?.map(|envoy| Ok(m.i32(envoy + ENVOY_ID)?)).transpose()
}

pub(super) fn selected(m: &Memory, ctx: &Ctx, node: &Node) -> GResult<Option<usize>> {
    if let Some(MerchantAssignment { envoy, .. }) = sent(m, ctx, node)? {
        return Ok(Some(envoy));
    }
    for envoy in envoys::all(m, ctx.country.addr(), Kind::Merchant)? {
        if envoys::free(m, envoy)? {
            return Ok(Some(envoy));
        }
    }
    Ok(None)
}

/// The command the trade view's send button posts: the node by the province
/// where it lies, the merchant by its ID, and the mission, 0 to collect and
/// 1 to steer.
pub fn send_written(player: Tag, location: i32, merchant: i32, mission: Mission) -> String {
    let kind = match mission {
        Mission::Collect => 0,
        Mission::Steer => 1,
    };
    write("send_merchant", Block::new().word("province", location).tag("country", player.letters()).word("name", merchant).word("type", kind))
}
