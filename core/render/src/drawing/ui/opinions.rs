//! Diplomacy refreshes assign countries to reusable controls in world order,
//! then sort a separate list of those controls. Compute the keys, columns
//! and orders once per distinct set of world values. Edits and sort clicks
//! reuse the same table while the game binds the selected rows.
mod capture;
mod native;

use eu4_harmony_core_native::objects::campaign::Tag;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_text::unicode::CountrySearchKey;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub(super) fn points() -> Vec<Point> {
    let mut points = native::points();
    points.extend(capture::points());
    points
}

#[derive(PartialEq, Eq)]
struct Input {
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
    fn matches(&self, target: Tag, candidate: Tag) -> Membership {
        let index = candidate.index() as usize;
        let hostile = self.hostile.contains(&(index as i32))
            || self.special.contains(&(index as i32))
            || self.special.contains(&i32::from(target.index()))
            || self.additional.contains(&candidate.index());
        Membership {
            neighbor: index < self.neighbor_bits && self.neighbors.get(index / 32).is_some_and(|word| word & (1 << (index % 32)) != 0),
            hostile,
            human: self.human.contains(&candidate.index()),
        }
    }
}

struct Membership {
    neighbor: bool,
    hostile: bool,
    human: bool,
}

// Military access is evaluated only for filter 3. Keep its row mask in
// the request, so switching filters never invalidates the country table.
#[derive(Clone, PartialEq, Eq)]
enum Filter {
    All,
    Neighbors,
    Hostile,
    Access(Vec<bool>),
    Human,
}

impl Filter {
    fn new(value: i32) -> Self {
        match value {
            1 => Self::Neighbors,
            2 => Self::Hostile,
            3 => Self::Access(Vec::new()),
            4 => Self::Human,
            _ => Self::All,
        }
    }

    fn includes(&self, index: usize, membership: &Membership) -> bool {
        match self {
            Self::All => true,
            Self::Neighbors => membership.neighbor,
            Self::Hostile => membership.hostile,
            Self::Access(grants) => grants[index],
            Self::Human => membership.human,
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

struct Table {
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

fn build(input: &Input) -> Table {
    let mut indices = Vec::new();
    let mut by_tag = HashMap::new();
    let mut slots = Vec::with_capacity(input.countries.len());
    for (index, country) in input.countries.iter().enumerate() {
        let row = country.visible.as_ref().map(|details| {
            indices.push(index);
            by_tag.insert(country.tag.0, index);
            Row {
                search: CountrySearchKey::new(&details.name),
                membership: input.filters.matches(input.target, country.tag),
                towards_target: Column::new(details.towards_target),
                from_target: Column::new(details.from_target),
            }
        });
        slots.push(Slot { tag: country.tag, row });
    }
    let details = |i: usize| input.countries[i].visible.as_ref().unwrap();
    let name = ranks(slots.len(), &mut indices, |a, b| details(a).name.cmp(&details(b).name));
    let opinion = ranks(slots.len(), &mut indices, |a, b| details(a).towards_target.cmp(&details(b).towards_target));
    Table { target: input.target, slots, name, opinion, by_tag }
}

// The country table is independent of edits and column clicks. The single
// interface thread builds it once, even if a second edit supersedes the
// first before it has finished. The main thread never waits on this cell.
struct Source {
    input: Input,
    table: OnceLock<Arc<Table>>,
}

pub(super) struct Request {
    source: Arc<Source>,
    filter: Filter,
    query: Vec<u8>,
}

impl PartialEq for Request {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.source, &other.source) && self.filter == other.filter && self.query == other.query
    }
}

impl Eq for Request {}

impl Request {
    // Start an edit against the last table while the main thread samples
    // the world. A new access filter has no recorded permissions yet.
    fn edit(&self, filter: &Filter, query: &[u8]) -> Option<Self> {
        let filter = if matches!(filter, Filter::Access(_)) {
            if !matches!(self.filter, Filter::Access(_)) {
                return None;
            }
            &self.filter
        } else {
            filter
        };
        if filter == &self.filter && query == self.query {
            return None;
        }
        Some(Self { source: self.source.clone(), filter: filter.clone(), query: query.to_vec() })
    }

    fn checked(previous: Option<Arc<Source>>, input: Input, filter: Filter, query: Vec<u8>) -> Self {
        let source = previous.filter(|source| source.input == input).unwrap_or_else(|| Arc::new(Source { input, table: OnceLock::new() }));
        Self { source, filter, query }
    }
}

pub(super) fn compute(request: &Request) -> Selection {
    let table = request.source.table.get_or_init(|| Arc::new(build(&request.source.input)));
    Selection::new(table.clone(), &request.filter, &request.query)
}

// Prefix counts give each equal-key group a range in either direction,
// independent of the order in which native controls later arrive.
fn boundaries(ordinal: &[Option<usize>], ranks: &[usize]) -> Vec<usize> {
    let mut limits = vec![0; ranks.len() + 1];
    for (position, &rank) in ordinal.iter().zip(ranks) {
        if position.is_some() {
            limits[rank + 1] += 1;
        }
    }
    for i in 1..limits.len() {
        limits[i] += limits[i - 1];
    }
    limits
}

pub(super) struct Selection {
    table: Arc<Table>,
    ordinal: Vec<Option<usize>>,
    count: usize,
    name: Vec<usize>,
    opinion: Vec<usize>,
    #[cfg(feature = "dev")]
    filter: usize,
    #[cfg(feature = "dev")]
    searching: bool,
}

impl Selection {
    fn new(table: Arc<Table>, filter: &Filter, query: &[u8]) -> Self {
        let mut count = 0;
        let ordinal: Vec<_> = table
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                let row = slot.row.as_ref()?;
                if !filter.includes(index, &row.membership) || (!query.is_empty() && !row.search.matches(query)) {
                    return None;
                }
                count += 1;
                Some(count - 1)
            })
            .collect();
        Self {
            name: boundaries(&ordinal, &table.name),
            opinion: boundaries(&ordinal, &table.opinion),
            table,
            ordinal,
            count,
            #[cfg(feature = "dev")]
            filter: match filter {
                Filter::All => 0,
                Filter::Neighbors => 1,
                Filter::Hostile => 2,
                Filter::Access(_) => 3,
                Filter::Human => 4,
            },
            #[cfg(feature = "dev")]
            searching: !query.is_empty(),
        }
    }

    #[cfg(feature = "dev")]
    fn log_application(&self) {
        use std::sync::atomic::{AtomicU16, Ordering};
        static SEEN: AtomicU16 = AtomicU16::new(0);
        let bit = 1 << (self.filter * 2 + usize::from(self.searching));
        if SEEN.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            log!("drawing: opinion selection applied (filter {}, search {}, {} rows)", self.filter, self.searching, self.count);
        }
    }

    // Native ties follow the incoming chain, not country order.
    fn order(&self, sort: i32, reverse: bool) -> Option<impl FnMut(usize) -> usize + '_> {
        let (ranks, limits) = match sort {
            0 => (&self.table.name, &self.name),
            1 => (&self.table.opinion, &self.opinion),
            _ => return None,
        };
        let descending = reverse != (sort == 1);
        let mut used = vec![0; ranks.len()];
        Some(move |i: usize| {
            let rank = ranks[i];
            let first = if descending { self.count - limits[rank + 1] } else { limits[rank] };
            let position = first + used[rank];
            used[rank] += 1;
            position
        })
    }
}
