//! Diplomacy refreshes assign countries to reusable controls in world order,
//! then sort a separate list of those controls. Compute the keys, columns
//! and orders once per distinct set of world values. Edits and sort clicks
//! can immediately select a different subset without waiting for a job.
mod capture;
mod native;

use eu4_harmony_core_native::objects::campaign::Tag;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_text::unicode::CountrySearchKey;
use std::collections::HashMap;
use std::sync::Arc;

pub(super) fn points() -> Vec<Point> {
    let mut points = native::points();
    points.extend(capture::points());
    points
}

#[derive(PartialEq, Eq)]
pub(super) struct Input {
    target: Tag,
    // One slot per active country, including undiscovered and landless ones.
    countries: Vec<Candidate>,
    filters: Filters,
}

#[derive(PartialEq, Eq)]
struct Candidate {
    tag: Tag,
    visible: Option<Details>,
}

#[derive(PartialEq, Eq)]
struct Details {
    name: Vec<u8>,
    towards_target: i16,
    from_target: i16,
    access: bool,
}

#[derive(Default, PartialEq, Eq)]
struct Filters {
    neighbors: Vec<u32>,
    neighbor_bits: usize,
    hostile: Vec<i32>,
    special: [i32; 3],
    additional: Vec<i16>,
    human: Vec<i16>,
}

impl Filters {
    fn matches(&self, target: Tag, candidate: Tag, access: bool) -> Membership {
        let index = candidate.index() as usize;
        let hostile = self.hostile.contains(&(index as i32))
            || self.special.contains(&(index as i32))
            || self.special.contains(&i32::from(target.index()))
            || self.additional.contains(&candidate.index());
        Membership {
            neighbor: index < self.neighbor_bits && self.neighbors.get(index / 32).is_some_and(|word| word & (1 << (index % 32)) != 0),
            hostile,
            access,
            human: self.human.contains(&candidate.index()),
        }
    }
}

struct Membership {
    neighbor: bool,
    hostile: bool,
    access: bool,
    human: bool,
}

impl Membership {
    fn includes(&self, filter: i32) -> bool {
        match filter {
            1 => self.neighbor,
            2 => self.hostile,
            3 => self.access,
            4 => self.human,
            _ => true,
        }
    }
}

// Both native columns use a signed decimal integer. Zero takes the red
// branch. Even the longest value fits in an inline game string.
#[derive(Clone, Copy)]
struct Column {
    value: i32,
    bytes: [u8; 8],
    len: u8,
}

impl Column {
    fn new(value: i16) -> Self {
        let mut bytes = [0; 8];
        let prefix: &[u8] = if value > 0 { b"\xa7G+" } else { b"\xa7R" };
        let decimal = value.to_string();
        let len = prefix.len() + decimal.len();
        bytes[..prefix.len()].copy_from_slice(prefix);
        bytes[prefix.len()..len].copy_from_slice(decimal.as_bytes());
        Self { value: value.into(), bytes, len: len as u8 }
    }

    fn text(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

struct Row {
    search: CountrySearchKey,
    membership: Membership,
    towards_target: Column,
    from_target: Column,
}

struct Slot {
    tag: Tag,
    row: Option<Row>,
}

pub(super) struct Output {
    target: Tag,
    slots: Vec<Slot>,
    by_tag: HashMap<u64, usize>,
    name: Vec<usize>,
    opinion: Vec<usize>,
}

// Equal keys share a rank. Their true input order is known only after
// native controls have been assigned and the list has grown or shrunk.
fn ranks(count: usize, indices: &mut [usize], compare: impl Fn(usize, usize) -> std::cmp::Ordering) -> Vec<usize> {
    indices.sort_unstable_by(|&a, &b| compare(a, b));
    let mut ranks = vec![0; count];
    for (rank, group) in indices.chunk_by(|&a, &b| compare(a, b).is_eq()).enumerate() {
        for &index in group {
            ranks[index] = rank;
        }
    }
    ranks
}

pub(super) fn compute(input: &Input) -> Output {
    let mut indices = Vec::new();
    let mut by_tag = HashMap::new();
    let mut slots = Vec::with_capacity(input.countries.len());
    for (index, country) in input.countries.iter().enumerate() {
        let row = country.visible.as_ref().map(|details| {
            indices.push(index);
            by_tag.insert(country.tag.0, index);
            Row {
                search: CountrySearchKey::new(&details.name),
                membership: input.filters.matches(input.target, country.tag, details.access),
                towards_target: Column::new(details.towards_target),
                from_target: Column::new(details.from_target),
            }
        });
        slots.push(Slot { tag: country.tag, row });
    }
    let details = |i: usize| input.countries[i].visible.as_ref().unwrap();
    let name = ranks(slots.len(), &mut indices, |a, b| details(a).name.cmp(&details(b).name));
    let opinion = ranks(slots.len(), &mut indices, |a, b| details(a).towards_target.cmp(&details(b).towards_target));
    Output { target: input.target, slots, name, opinion, by_tag }
}

// Kept on the calling thread for exactly one native refresh. Selection
// renumbers only the rows that pass the current query and filter.
struct Selection {
    table: Arc<Output>,
    ordinal: Vec<Option<usize>>,
    count: usize,
}

impl Selection {
    fn new(table: Arc<Output>, filter: i32, query: &[u8]) -> Self {
        let mut count = 0;
        let ordinal = table
            .slots
            .iter()
            .map(|slot| {
                let row = slot.row.as_ref()?;
                if !row.membership.includes(filter) || (!query.is_empty() && !row.search.matches(query)) {
                    return None;
                }
                count += 1;
                Some(count - 1)
            })
            .collect();
        Self { table, ordinal, count }
    }

    // Assign successive positions within each key in the order the
    // original merge would see the nodes. Reverse keys, never ties.
    fn order(&self, sort: i32, reverse: bool) -> Option<impl FnMut(usize) -> usize + '_> {
        let ranks = match sort {
            0 => &self.table.name,
            1 => &self.table.opinion,
            _ => return None,
        };
        let descending = reverse != (sort == 1);
        let mut starts = vec![0; ranks.len()];
        for (position, &rank) in self.ordinal.iter().zip(ranks) {
            if position.is_some() {
                starts[rank] += 1;
            }
        }
        let mut offset = 0;
        for start in &mut starts {
            let size = *start;
            *start = if descending { self.count - offset - size } else { offset };
            offset += size;
        }
        Some(move |i: usize| {
            let start = &mut starts[ranks[i]];
            *start += 1;
            *start - 1
        })
    }
}
