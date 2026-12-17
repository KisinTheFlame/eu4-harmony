//! Diplomacy refreshes assign countries to reusable controls in world order,
//! then sort a separate list of those controls. Compute the keys, columns
//! and orders once per distinct set of world values. Edits and sort clicks
//! reuse the same table while the game binds the selected rows.
use super::{Page, Tag};
use eu4_harmony_core_text::unicode::CountrySearchKey;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(PartialEq, Eq)]
pub(super) struct Input {
    pub(super) viewer: Tag,
    pub(super) target: Tag,
    // One slot per active country, including undiscovered and landless ones.
    pub(super) countries: Vec<Candidate>,
    pub(super) filters: Filters,
}

#[derive(PartialEq, Eq)]
pub(super) struct Candidate {
    pub(super) tag: Tag,
    pub(super) visible: Option<Details>,
}

#[derive(PartialEq, Eq)]
pub(super) struct Details {
    pub(super) name: Vec<u8>,
    pub(super) towards_target: i16,
    pub(super) from_target: i16,
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct Filters {
    pub(super) neighbors: Vec<u32>,
    pub(super) neighbor_bits: usize,
    pub(super) hostile: Vec<i32>,
    pub(super) special: [i32; 3],
    pub(super) additional: Vec<i16>,
    pub(super) human: Vec<i16>,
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
pub(super) enum Filter {
    All,
    Neighbors,
    Hostile,
    Access(Vec<bool>),
    Human,
}

impl Filter {
    pub(super) fn new(value: i32) -> Self {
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
pub(super) struct Column {
    pub(super) value: i32,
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

    pub(super) fn text(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

struct Row {
    search: CountrySearchKey,
    membership: Membership,
    towards_target: Column,
    from_target: Column,
}

struct Table {
    input: Input,
    rows: Vec<Option<Row>>,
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

fn build(input: Input) -> Table {
    let mut indices = Vec::new();
    let mut by_tag = HashMap::new();
    let mut rows = Vec::with_capacity(input.countries.len());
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
        rows.push(row);
    }
    let details = |i: usize| input.countries[i].visible.as_ref().unwrap();
    let name = ranks(rows.len(), &mut indices, |a, b| details(a).name.cmp(&details(b).name));
    let opinion = ranks(rows.len(), &mut indices, |a, b| details(a).towards_target.cmp(&details(b).towards_target));
    Table { input, rows, name, opinion, by_tag }
}

pub(in crate::drawing::ui) struct Request {
    table: Arc<Table>,
    filter: Filter,
    query: Vec<u8>,
}

impl PartialEq for Request {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.table, &other.table) && self.filter == other.filter && self.query == other.query
    }
}

impl Eq for Request {}

impl Request {
    fn checked(previous: Option<Arc<Table>>, input: Input, filter: Filter, query: Vec<u8>) -> Self {
        let table = previous.filter(|table| table.input == input).unwrap_or_else(|| Arc::new(build(input)));
        Self { table, filter, query }
    }
}

fn compute(request: &Request) -> Selection {
    Selection::new(request.table.clone(), &request.filter, &request.query)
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

pub(in crate::drawing::ui) struct Selection {
    table: Arc<Table>,
    pub(super) ordinal: Vec<Option<usize>>,
    pub(super) count: usize,
    name: Vec<usize>,
    opinion: Vec<usize>,
    #[cfg(feature = "dev")]
    pub(super) filter: usize,
    #[cfg(feature = "dev")]
    pub(super) searching: bool,
}

impl Selection {
    fn new(table: Arc<Table>, filter: &Filter, query: &[u8]) -> Self {
        let mut count = 0;
        let ordinal: Vec<_> = table
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let row = row.as_ref()?;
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

// A selection may outlive the native walk. Only its binding cursor knows
// how far the game has advanced, including skipped and landless countries.
pub(super) struct Binding {
    pub(super) selection: Arc<Selection>,
    pub(super) next: usize,
    pub(super) applied: usize,
}

pub(super) struct Sample {
    pub(super) input: Input,
    pub(super) filter: Filter,
}

impl Sample {
    pub(super) fn select(self, page: &Page<Request, Selection>, valid: impl Fn() -> bool, query: Vec<u8>) -> Option<Binding> {
        let previous = page.previous(|last| last.table.clone());
        let request = Request::checked(previous, self.input, self.filter, query);
        let selection = page.resolve(request, valid, compute)?;
        Some(Binding { selection, next: 0, applied: 0 })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pair {
    pub(super) target: Tag,
    pub(super) country: Tag,
}

pub(super) struct Columns {
    pub(super) towards: Column,
    pub(super) from: Column,
}

pub(super) struct BoundRow {
    pub(super) pair: Pair,
    pub(super) towards: i32,
    pub(super) from: i32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    Bind { skip: usize, country: Tag },
    Done,
}

impl Binding {
    pub(super) fn advance(&mut self, viewer: Tag, target: Tag, remaining: usize) -> Option<Step> {
        let input = &self.selection.table.input;
        let pending = &self.selection.ordinal[self.next..];
        if input.viewer != viewer || input.target != target || pending.len() != remaining {
            return None;
        }
        let Some(skip) = pending.iter().position(Option::is_some) else {
            self.next += pending.len();
            return Some(Step::Done);
        };
        if pending[skip] != Some(self.applied) {
            return None;
        }
        let country = input.countries[self.next + skip].tag;
        self.next += skip + 1;
        Some(Step::Bind { skip, country })
    }

    fn index(&self, Pair { target, country }: Pair) -> Option<usize> {
        let input = &self.selection.table.input;
        let index = self.next.checked_sub(1)?;
        (input.target == target && input.countries[index].tag == country && self.selection.ordinal[index] == Some(self.applied)).then_some(index)
    }

    pub(super) fn name(&self, pair: Pair) -> Option<&[u8]> {
        let index = self.index(pair)?;
        Some(&self.selection.table.input.countries[index].visible.as_ref()?.name)
    }

    pub(super) fn columns(&mut self, pair: Pair) -> Option<Columns> {
        let index = self.index(pair)?;
        let row = self.selection.table.rows[index].as_ref()?;
        self.applied += 1;
        Some(Columns { towards: row.towards_target, from: row.from_target })
    }

    // Walk the incoming order, which is independent of row assignment.
    // A duplicate, a stale tag, or a column mismatch rejects the whole plan.
    pub(super) fn positions(&self, sort: i32, reverse: bool) -> Option<impl FnMut(BoundRow) -> Option<usize> + '_> {
        let selection = &self.selection;
        if self.next != selection.ordinal.len() || self.applied != selection.count {
            return None;
        }
        let mut order = selection.order(sort, reverse)?;
        let mut seen = vec![false; selection.count];
        Some(move |bound: BoundRow| {
            let &index = selection.table.by_tag.get(&bound.pair.country.0)?;
            let ordinal = selection.ordinal[index]?;
            let row = selection.table.rows[index].as_ref()?;
            if bound.pair.target != selection.table.input.target
                || bound.towards != row.towards_target.value
                || bound.from != row.from_target.value
                || std::mem::replace(&mut seen[ordinal], true)
            {
                return None;
            }
            Some(order(index))
        })
    }
}

#[cfg(test)]
#[path = "tests.rs"]
pub(super) mod tests;
