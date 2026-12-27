//! The shield hover handlers also set temporary map highlights. Publish
//! their text from the simulation without running those GUI handlers.
use super::{country_name, decimal, loc, merchant, modifiers, rows, scaled_sources, t, tip, CheckedCall, Ctx, GResult, Memory, Point, Tag, Tip, EMBARGO};
use crate::{Country, NativeWorld, MAX_COUNTRY_TAG_SLOTS};
use eu4_harmony_core_native::{containers, game_string, objects::CountryRelation};

const FLAGS: usize = 0x46;
const EMBARGOED: u8 = 2;
const AGREEMENTS: usize = 0x248;
const AGREEMENT_COUNT: usize = 0x254;
const ENTRY_SIZE: usize = 0x10;
const AGREEMENT: usize = 8;
const WHO: usize = 0x10;
const TARGET: usize = 0x18;
const FRACTION: usize = 0x40;
const BASE_EFFICIENCY: usize = 0x233f268;
const NODE_COUNTRIES: usize = 0x24;
const RECIPIENTS: usize = 0x60;
const NEXT: usize = 0x18;
const AMOUNT: usize = 8;
const FIRST_EXCLUDED: usize = 15;
static LOSS: CheckedCall<5> = CheckedCall::direct(0x101a8f0, "e8 4b 82 36 ff", "Trade power lost to an embargo in one node");
static TRANSFER_LINE: CheckedCall<6> = CheckedCall::direct(0x101c3c4, "e8 47 33 59 ff", "Trade power transfer tooltip entry");
static NO_NODE: CheckedCall<0> = CheckedCall::direct(0x101c130, "e8 4b 4a b4 ff", "Empty node in trade transfers");

pub(super) fn points() -> Vec<Point> {
    vec![
        LOSS.point(),
        TRANSFER_LINE.point(),
        NO_NODE.point(),
        Point::keep(0x10231a1, "48 8b 81 08 1d 00 00 48 63 89 14 1d 00 00", "Trade page active countries")
            .uses(&[NativeWorld::COUNTRIES, NativeWorld::COUNTRIES_COUNT]),
        Point::keep(0x102321c, "41 f6 45 46 02", "Trade embargo flag").uses(&[FLAGS, EMBARGOED as usize]),
        Point::keep(0x1023426, "49 8b 55 00 49 8b 45 10", "Diplomacy and counterpart of a trade relation").uses(&[CountryRelation::OTHER]),
        Point::keep(0x101bd9a, "49 8b 88 48 02 00 00 49 63 90 54 02 00 00", "Trade transfer agreements").uses(&[AGREEMENTS, AGREEMENT_COUNT]),
        Point::keep(0x101bdb8, "39 01 74 0e 48 83 c1 10", "Trade transfer counterpart index and entry size").uses(&[ENTRY_SIZE]),
        Point::keep(0x101bdca, "48 8b 79 08", "Matching transfer agreement").uses(&[AGREEMENT]),
        Point::keep(0x101beb0, "48 8b 47 18", "Trade transfer target").uses(&[TARGET]),
        Point::keep(0x101bed2, "48 8b 47 10", "Trade transfer source").uses(&[WHO]),
        Point::keep(0x101bdd7, "44 6b 47 40 64", "Fraction of trade power transferred").uses(&[FRACTION]),
        Point::keep(0x101b138, "8b 15 2a 41 32 01", "Base embargo efficiency").uses(&[BASE_EFFICIENCY]),
        Point::keep(0xb512aa, "48 63 41 24", "Number of country entries in a trade node").uses(&[NODE_COUNTRIES]),
        Point::keep(0x101c166, "48 8b 42 60", "Trade power recipients").uses(&[RECIPIENTS]),
        Point::keep(0x101c170, "48 8b 08 48 c1 e9 20 66 3b cb", "Match the recipient tag index"),
        Point::keep(0x101c17c, "48 8b 48 18", "Next trade power recipient").uses(&[NEXT]),
        Point::keep(0x101c1ea, "8b 48 08", "Trade power given to the viewer").uses(&[AMOUNT]),
        Point::keep(0x101c2c6, "83 f8 0f", "First omitted trade transfer rank").uses(&[FIRST_EXCLUDED]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shield {
    pub tag: Tag,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shields {
    pub outgoing: Box<[Shield]>,
    pub incoming: Box<[Shield]>,
    pub transfers: Box<[Shield]>,
}

impl Shields {
    pub(super) fn bytes(&self) -> usize {
        [&self.outgoing, &self.incoming, &self.transfers].into_iter().map(|group| rows(group, |s| s.tip.bytes())).sum()
    }
}

fn embargoed(m: &Memory, relation: CountryRelation) -> GResult<bool> {
    Ok(m.u8(relation.addr() + FLAGS)? & EMBARGOED != 0)
}

fn agreement(m: &Memory, relation: CountryRelation) -> GResult<Option<usize>> {
    let Some(diplomacy) = relation.diplomacy(m)? else { return Ok(None) };
    let data = m.ptr(diplomacy.addr() + AGREEMENTS)?;
    let count = containers::bounded(m.i32(diplomacy.addr() + AGREEMENT_COUNT)?, MAX_COUNTRY_TAG_SLOTS)?;
    let index = i32::from(relation.other(m)?.index());
    for i in 0..count {
        let entry = data + i * ENTRY_SIZE;
        if m.i32(entry)? == index {
            return Ok(Some(m.ptr(entry + AGREEMENT)?));
        }
    }
    Ok(None)
}

pub(super) fn read(m: &Memory, ctx: &Ctx, nodes: &[merchant::Node], viewer_name: &[u8]) -> GResult<Shields> {
    if !ctx.player.normal() {
        return Ok(Shields::default());
    }
    let mut outgoing = Vec::new();
    let mut incoming = Vec::new();
    let mut transfers = Vec::new();
    let active = ctx.world.countries(m)?;
    let count = containers::bounded(ctx.world.countries_count(m)?, MAX_COUNTRY_TAG_SLOTS)?;
    for i in 0..count {
        let Some(other) = Country::from_addr(m.ptr(active + i * 8)?) else { continue };
        let tag = other.tag(m)?;
        if !tag.normal() {
            continue;
        }
        let Some(relation) = ctx.country.relations().get(m, tag.index() as usize, MAX_COUNTRY_TAG_SLOTS)? else { continue };
        let reverse = other.relations().get(m, ctx.player.index() as usize, MAX_COUNTRY_TAG_SLOTS)?;
        let ours = embargoed(m, relation)?;
        let theirs = reverse.map(|r| embargoed(m, r)).transpose()?.unwrap_or(false);
        if ours || theirs {
            let name = country_name(m, tag)?;
            let names = [(c"WHO", viewer_name), (c"TARGET", name.as_slice())];
            if ours {
                let main = game_string::localized_with(m, c"WE_EMBARGO".as_ptr() as usize, &names)?;
                outgoing.push(Shield { tag, tip: embargo(m, nodes, ctx.country, other, main, false)? });
            }
            if theirs {
                let main = game_string::localized_with(m, c"THEY_EMBARGO".as_ptr() as usize, &names)?;
                incoming.push(Shield { tag, tip: embargo(m, nodes, other, ctx.country, main, true)? });
            }
        }
        if let Some(at) = agreement(m, relation)? {
            transfers.push(Shield { tag, tip: transfer(m, nodes, ctx.player, tag, at)? });
        }
    }
    Ok(Shields { outgoing: outgoing.into(), incoming: incoming.into(), transfers: transfers.into() })
}

fn embargo(m: &Memory, nodes: &[merchant::Node], source: Country, target: Country, mut main: Vec<u8>, include_efficiency: bool) -> GResult<Tip> {
    let tag = source.tag(m)?;
    let mut delayed = if include_efficiency {
        let set = modifiers::values(m, source.addr())?;
        let base = m.i32(m.at(BASE_EFFICIENCY))?;
        let total = base.wrapping_add(modifiers::value(m, set, EMBARGO as i32)?);
        let mut efficiency = decimal(m, total.wrapping_mul(100), 1)?;
        efficiency.extend_from_slice(b"%\n");
        let mut delayed = game_string::localized_with(m, c"EMBARGO_EFFICIENCY".as_ptr() as usize, &[(c"VAL", &efficiency)])?;
        delayed.push(b'\t');
        delayed.extend(loc(m, c"EMBARGO_BASE")?);
        delayed.extend_from_slice(b" \xa7Y");
        delayed.extend(decimal(m, base.wrapping_mul(100), 1)?);
        delayed.extend_from_slice(b"%\xa7!\n");
        delayed.extend(scaled_sources(m, set, EMBARGO, true)?.into_bytes());
        delayed
    } else {
        Vec::new()
    };
    main.push(b'\n');
    for node in nodes {
        let mut loss = 0i32;
        let out = &raw mut loss as usize;
        let calculate = |details| LOSS.target().call(m, [target.addr(), out, node.address, tag.0 as usize, details]);
        calculate(0)?;
        if loss <= 0 {
            continue;
        }
        let name = game_string::read(m, node.definition + t::NAME)?;
        delayed.extend_from_slice(b"\xa7Y");
        delayed.extend_from_slice(&name);
        delayed.extend_from_slice(b":\xa7!\n");
        delayed.extend(game_string::written(m, calculate)?.1);
        main.extend_from_slice(b"\xa7Y");
        main.extend(name);
        main.extend_from_slice(b": \xa7R-");
        main.extend(decimal(m, loss.wrapping_mul(100), 2)?);
        main.extend_from_slice(b"%\xa7W\n");
    }
    trim_trailing_newlines(&mut main);
    trim_trailing_newlines(&mut delayed);
    tip(main, delayed)
}

fn trim_trailing_newlines(bytes: &mut Vec<u8>) {
    while bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
}

fn power(m: &Memory, node: usize, source: Tag, viewer: Tag) -> GResult<Option<i32>> {
    let count = containers::bounded(m.i32(node + NODE_COUNTRIES)?, MAX_COUNTRY_TAG_SLOTS)?;
    let entries = m.ptr(node + t::ENTRIES)?;
    if entries == 0 || source.index() as usize >= count {
        return Ok(None);
    }
    let first = m.ptr(entries + source.index() as usize * t::ENTRY_SIZE + RECIPIENTS)?;
    for item in containers::chain(m, first, NEXT, MAX_COUNTRY_TAG_SLOTS)? {
        if Tag(m.u64(item)?).index() == viewer.index() {
            return Ok(Some(m.i32(item + AMOUNT)?));
        }
    }
    // The tooltip sorts every node with an entry, including zero transfers.
    Ok(Some(0))
}

struct Flow {
    amount: i32,
    name: Vec<u8>,
    native_name: usize,
}

fn rank(flows: &mut Vec<Flow>) {
    // 0xd98160 orders by amount then by the game text bytes. The tooltip
    // walks the sorted range backwards, stopping before rank fifteen.
    flows.sort_unstable_by(|a, b| b.amount.cmp(&a.amount).then_with(|| b.name.cmp(&a.name)));
    flows.truncate(FIRST_EXCLUDED - 1);
}

fn transfer(m: &Memory, nodes: &[merchant::Node], viewer: Tag, source: Tag, agreement: usize) -> GResult<Tip> {
    if agreement == 0 {
        return Ok(Tip::default());
    }
    let who = country_name(m, Tag(m.u64(agreement + WHO)?))?;
    let target = country_name(m, Tag(m.u64(agreement + TARGET)?))?;
    let mut amount = decimal(m, m.i32(agreement + FRACTION)?.wrapping_mul(100), 0)?;
    amount.push(b'%');
    let mut main = game_string::localized_with(m, c"THEY_TRANSFER".as_ptr() as usize, &[(c"WHO", &who), (c"TARGET", &target), (c"AMOUNT", &amount)])?;
    // The manager builds one node per definition (0xb4c620). The page
    // omits index zero, which this tooltip resolves to the empty node.
    let mut flows = Vec::with_capacity(nodes.len() + 1);
    for node in std::iter::once(NO_NODE.target().call(m, [])?).chain(nodes.iter().map(|n| n.address)) {
        let Some(amount) = power(m, node, source, viewer)? else { continue };
        let native_name = m.ptr(node + t::DEFINITION)? + t::NAME;
        flows.push(Flow { amount, native_name, name: game_string::read(m, native_name)? });
    }
    if flows.is_empty() {
        main.push(b'\n');
        main.extend(loc(m, c"NOTHING")?);
    }
    rank(&mut flows);
    for flow in flows {
        // 0x5af710 moves the amount string and borrows the node name.
        main.extend(game_string::with_string(m, &decimal(m, flow.amount, 1)?, |val| {
            Ok(game_string::written(m, |out| {
                TRANSFER_LINE.target().call(m, [out, c"THEY_TRANSFER_LIST_ENTRY".as_ptr() as usize, 0, val, c"NODE".as_ptr() as usize, flow.native_name])
            })?
            .1)
        })?);
    }
    tip(main, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CountryTable;
    use eu4_harmony_core_native::test_image::Object;

    const VIEWER: Tag = Tag(0x0100_0001_0041_5246);
    const OTHER: Tag = Tag(0x0100_0002_0047_4e45);

    #[test]
    fn relation_flags_and_agreements_are_independent() {
        let m = Memory { base: 0 };
        let entries = Object::new(ENTRY_SIZE * 2).i32(0, 3).u64(AGREEMENT, 12).i32(ENTRY_SIZE, 2).u64(ENTRY_SIZE + AGREEMENT, 34);
        let diplomacy = Object::new(AGREEMENT_COUNT + 4).points_to(AGREEMENTS, entries).i32(AGREEMENT_COUNT, 2);
        let ours = Object::new(CountryRelation::SIZE).points_to(0, diplomacy).u64(CountryRelation::OTHER, OTHER.0).u8(FLAGS, 0xfd);
        let theirs = Object::new(CountryRelation::SIZE).u64(CountryRelation::OTHER, VIEWER.0).u8(FLAGS, 0x82);
        let forward = CountryRelation::from_addr(ours.at()).unwrap();
        let reverse = CountryRelation::from_addr(theirs.at()).unwrap();
        assert!(!embargoed(&m, forward).unwrap());
        assert!(embargoed(&m, reverse).unwrap());
        assert_eq!(agreement(&m, forward).unwrap(), Some(34));
        assert_eq!(agreement(&m, reverse).unwrap(), None);
        ours.set(CountryRelation::OTHER, &VIEWER.0.to_le_bytes());
        assert_eq!(agreement(&m, forward).unwrap(), None);
    }

    #[test]
    fn active_country_order_and_observer_gate_apply_before_tooltips() {
        let m = Memory { base: 0 };
        let third = Tag(0x0100_0003_0053_4143);
        let entries = Object::new(2 * ENTRY_SIZE).i32(0, 2).i32(ENTRY_SIZE, 3);
        let diplomacy = Object::new(AGREEMENT_COUNT + 4).points_to(AGREEMENTS, entries).i32(AGREEMENT_COUNT, 2);
        let stride = CountryRelation::SIZE;
        let records = Object::new(4 * stride)
            .u64(2 * stride, diplomacy.at() as u64)
            .u64(2 * stride + CountryRelation::OTHER, OTHER.0)
            .u64(3 * stride, diplomacy.at() as u64)
            .u64(3 * stride + CountryRelation::OTHER, third.0);
        let country =
            Object::new(Country::RELATIONS + 24).u64(Country::RELATIONS, records.at() as u64).u64(Country::RELATIONS + 8, (records.at() + 4 * stride) as u64);
        let first = Object::new(Country::RELATIONS + 24).u64(Country::TAG, third.0);
        let second = Object::new(Country::RELATIONS + 24).u64(Country::TAG, OTHER.0);
        let active = [first.at(), second.at()];
        let world = Object::new(NativeWorld::COUNTRIES_COUNT + 4).u64(NativeWorld::COUNTRIES, active.as_ptr() as u64).i32(NativeWorld::COUNTRIES_COUNT, 2);
        let mut ctx = Ctx {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            player: VIEWER,
            country: Country::from_addr(country.at()).unwrap(),
            date: 0,
            countries: CountryTable::from_addr(active.as_ptr() as usize).unwrap(),
        };
        let shields = read(&m, &ctx, &[], b"").unwrap();
        assert_eq!(shields.transfers.iter().map(|s| s.tag).collect::<Vec<_>>(), [third, OTHER]);
        assert_eq!(shields.bytes(), 2 * size_of::<Shield>());
        ctx.player = Tag(VIEWER.0 | (7 << 48));
        assert_eq!(read(&m, &ctx, &[], b"").unwrap(), Shields::default());
    }

    #[test]
    fn transfer_power_uses_the_source_row_and_the_viewers_recipient_index() {
        let m = Memory { base: 0 };
        let recipient = Object::new(NEXT + 8).u64(0, VIEWER.0).i32(AMOUNT, 1250);
        let head = Object::new(NEXT + 8).u64(0, OTHER.0).i32(AMOUNT, 880).points_to(NEXT, recipient);
        let entries = Object::new(3 * t::ENTRY_SIZE).points_to(2 * t::ENTRY_SIZE + RECIPIENTS, head);
        let node = Object::new(NODE_COUNTRIES + 4).i32(NODE_COUNTRIES, 3).points_to(t::ENTRIES, entries);
        assert_eq!(power(&m, node.at(), OTHER, VIEWER).unwrap(), Some(1250));
        assert_eq!(power(&m, node.at(), VIEWER, OTHER).unwrap(), Some(0));
        assert_eq!(power(&m, node.at(), Tag(3 << 32), VIEWER).unwrap(), None);
    }

    #[test]
    fn transfer_lines_take_fourteen_highest_amounts_then_names_in_reverse_order() {
        let mut flows = (0..16).map(|i| Flow { amount: (i / 2) as i32, name: vec![i], native_name: 0 }).collect::<Vec<_>>();
        rank(&mut flows);
        assert_eq!(flows.iter().map(|flow| flow.name[0]).collect::<Vec<_>>(), (2..16).rev().collect::<Vec<_>>());
    }

    #[test]
    fn embargo_tooltip_lines_strip_trailing_newlines() {
        let mut main = b"Header\n\xa7YVenice: \xa7R-27.60%\xa7W\n".to_vec();
        let mut delayed = b"\xa7YVenice:\xa7!\nshare\n".to_vec();
        trim_trailing_newlines(&mut main);
        trim_trailing_newlines(&mut delayed);
        assert_eq!(main, b"Header\n\xa7YVenice: \xa7R-27.60%\xa7W");
        assert_eq!(delayed, b"\xa7YVenice:\xa7!\nshare");
    }
}
