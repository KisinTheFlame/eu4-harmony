use crate::{Ctx, GResult, Tag};
pub use eu4_harmony_core_native::objects::world::trade_nodes::{NODES, NODE_COUNT, NODE_SIZE};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{campaign::globals, TradeNode as NativeTradeNode, TradeNodeDefinition},
    points::{GameFunction, Point},
};
/// A node's fields: its definition; its value and the part its provinces
/// make, fixed point in ducats; the trade power of all its countries; the
/// countries' entries, a pointer to [`ENTRY_SIZE`]-byte entries by the
/// country's index; what comes in, a vector (begin, end) of
/// [`INCOMING_SIZE`]-byte items.
pub const DEFINITION: usize = NativeTradeNode::DEFINITION;
pub const VALUE: usize = 0xb0;
pub const LOCAL_VALUE: usize = 0xb4;
pub const TOTAL_POWER: usize = 0xc8;
pub const ENTRIES: usize = 0x18;
pub const ENTRY_SIZE: usize = 0xc0;
pub const INCOMING: usize = 0xf0;
pub const INCOMING_SIZE: usize = 0x20;
/// An incoming item's value, fixed point, and the definition it comes from.
pub const INCOMING_VALUE: usize = 0x10;
pub const INCOMING_FROM: usize = 0x18;
/// A definition's key and name (`std::string`s), its index, and its links
/// downstream, a vector (begin, end) of [`LINK_SIZE`]-byte items, each with
/// the definition it leads to at [`LINK_TO`].
pub const KEY: usize = TradeNodeDefinition::KEY;
pub const NAME: usize = 0x30;
pub const INDEX: usize = 0xd8;
pub const LINKS: usize = 0x98;
pub const LINK_SIZE: usize = 0x78;
pub const LINK_TO: usize = 0x30;
/// A country's entry: its tag; its trade power before what it gives and
/// gets (`val`), the demand and power that bound it, what it gives away and
/// gets, fixed point; its merchant: whether it has one, of what kind
/// ([`STEER`] or collect), toward which link; whether it is its home node.
pub const ENTRY_TAG: usize = 0x10;
pub const OWN_POWER: usize = 0x48;
pub const MAX_DEMAND: usize = 0x44;
pub const MAX_POWER: usize = 0x4c;
pub const GIVEN: usize = 0x50;
pub const GOT: usize = 0x54;
pub const HAS_MERCHANT: usize = 0xae;
pub const MERCHANT_KIND: usize = 0xac;
pub const STEER: u8 = 1;
pub const STEER_LINK: usize = 0xa8;
pub const HOME: usize = 0xad;
/// The game's share of a country in a node: (node, out, tag), thousandths;
/// whether a country collects there: (node, tag).
pub const SHARE: GameFunction<3> = GameFunction::at(0xb573a0);
pub const COLLECTS: GameFunction<2> = GameFunction::at(0xb58e00);
/// The most nodes, links or flows believed.
pub const MOST: usize = 10_000;

pub fn points() -> Vec<Point> {
    vec![
        // A province's node found by its definition's index.
        Point::keep(
            0x8bd173usize,
            "48 63 83 d8 00 00 00 48 8b 0d f7 2c a8 01 85 c0 7e 18 3b 81 bc 21 00 00 7d 10 48 69 c0 38 01 00 00 48 03 81 b0 21 00 00",
            "trade node by index",
        )
        .uses(&[INDEX, globals::WORLD, NODE_COUNT, NODE_SIZE, NODES]),
        Point::keep(0x25c175usize, "4c 8b a0 a8 00 00 00 49 83 c4 30", "trade node name").uses(&[DEFINITION, NAME]),
        Point::keep(0xcc34fdusize, "39 82 b0 00 00 00", "trade node value").uses(&[VALUE]),
        Point::keep(0x13d37dbusize, "8b 88 b4 00 00 00", "trade node local value").uses(&[LOCAL_VALUE]),
        Point::keep(0xb56fc9usize, "48 8b 81 f8 00 00 00 48 2b 81 f0 00 00 00 48 c1 f8 05", "trade node incoming").uses(&[INCOMING + 8, INCOMING]),
        // The daily push writes an incoming item: its value, what steering added, where from.
        Point::keep(0xb54c79usize, "89 5a 10 89 4a 14 4c 89 42 18", "trade node incoming item").uses(&[INCOMING_VALUE, INCOMING_FROM]),
        Point::keep(0xb54745usize, "4d 8b bd a8 00 00 00 49 81 c7 98 00 00 00", "trade node links").uses(&[DEFINITION, LINKS]),
        Point::keep(0xb54befusize, "48 6b 44 24 50 78", "trade node link size").uses(&[LINK_SIZE]),
        Point::keep(0xb54bfdusize, "48 8b 40 30 48 63 88 d8 00 00 00", "trade node link's target").uses(&[LINK_TO, INDEX]),
        Point::keep(0x13d29f8usize, "48 8b 53 10", "trade node country's tag").uses(&[ENTRY_TAG]),
        Point::keep(0xb5e5e6usize, "45 8b 86 a8 00 00 00", "trade node merchant's link").uses(&[STEER_LINK]),
        // The share: the country's power, bounded by its demand, plus what it gets, less what it gives.
        Point::keep(
            SHARE,
            "48 89 5c 24 18 49 c1 e8 20 48 8d 5c 24 08 49 0f bf c0 4c 8b da c7 44 24 08 e8 03 00 00 4c 8d 0c 40 49 c1 e1 06 4c 03 49 18 \
             48 63 89 c8 00 00 00 49 63 41 44 4d 63 41 4c 4c 0f af c0 48 b8 cf f7 53 e3 a5 9b c4 20 49 f7 e8 45 33 c0 48 c1 fa 07 48 8b c2 \
             48 c1 e8 3f 48 03 d0 41 8b 41 54 85 d2 44 0f 4f c2 41 2b 41 50 45 39 41 48 45 0f 4c 41 48 44 03 c0",
            "trade share",
        )
        .uses(&[ENTRIES, TOTAL_POWER, MAX_DEMAND, MAX_POWER, GOT, GIVEN, OWN_POWER]),
        // Whether a country collects: the pirates, a merchant collecting, or its home node with none steering.
        Point::keep(
            COLLECTS,
            "48 8b 49 18 48 8b c2 48 c1 e8 20 48 0f bf c0 48 c1 ea 20 4c 8d 04 40 0f bf c2 49 c1 e0 06 49 03 c8 3b 05 b1 4a 7e 01 75 05 \
             48 85 c9 75 2c 32 d2 38 91 ae 00 00 00 74 10 0f b6 81 ac 00 00 00 84 c0 0f 95 c2 84 c0 74 12 48 85 c9 74 10 80 b9 ad 00 00 00 00",
            "trade node collecting",
        )
        .uses(&[ENTRIES, HAS_MERCHANT, MERCHANT_KIND, HOME]),
    ]
}

/// The nodes, by their place: place 0 is left out.
pub fn trade_nodes(m: &Memory, ctx: &Ctx) -> GResult<Vec<NativeTradeNode>> {
    let data = ctx.world.read_at::<usize>(m, NODES)?;
    let count = ctx.world.read_at::<i32>(m, NODE_COUNT)?;
    if !(0..=MOST as i32).contains(&count) {
        return Err("trade node count".to_string().into());
    }
    let mut out = Vec::new();
    for place in 1..count as usize {
        let Some(node) = NativeTradeNode::from_addr(data + place * NODE_SIZE) else {
            return Err(format!("trade node {place} is not in its place").into());
        };
        let Some(definition) = node.definition(m)? else {
            return Err(format!("trade node {place} is not in its place").into());
        };
        if definition.read_at::<i32>(m, INDEX)? as usize != place {
            return Err(format!("trade node {place} is not in its place").into());
        }
        out.push(node);
    }
    Ok(out)
}

/// The nodes, by their place: (place, address); place 0 is left out.
pub fn nodes(m: &Memory, ctx: &Ctx) -> GResult<Vec<usize>> {
    Ok(trade_nodes(m, ctx)?.into_iter().map(NativeTradeNode::addr).collect())
}

/// Whether the country `tag` collects in the node at `node`.
pub fn collects(m: &Memory, node: usize, tag: Tag) -> GResult<bool> {
    Ok(COLLECTS.call(m, [node, tag.0 as usize])? as u8 != 0)
}
