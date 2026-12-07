//! Counts the game's live heap blocks by where they were allocated and when,
//! for finding what keeps the game's memory growing (a developer build with
//! `[heap-census] enabled = true`; a player build has none of this;
//! docs/dev-tools.md). The C
//! runtime's allocation functions in `eu4.exe` are observed, and each live
//! block is kept with its site, the code that allocated it, and its
//! generation, the number of generations ended before it was allocated. A
//! generation ends at every world reset and when remote control asks
//! (`memory.generation`). A leftover is a block still live two generations
//! after its own: it outlived two resets of the world it was made in. At
//! every world reset the leftovers of the generation two before are logged by
//! site, and remote control's `memory.leftovers` gives them all.
//!
//! A block `operator new` allocates is counted at the call of `operator new`;
//! one the game's generic allocation of a large buffer allocates, or a
//! string's growing, at the two calls above it. For every site the census counts
//! where its blocks were let go: the game's `operator delete` reaches `free`
//! by jumps alone, so `free` returns to the code that deleted the block.
//! Blocks allocated before the framework started are not counted, nor are
//! blocks of other modules' heaps and allocators.
use eu4_harmony_core_native::game_heap;
use eu4_harmony_core_native::hooks::Call;
#[cfg(test)]
use eu4_harmony_core_native::hooks::HookFrame;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::memory::{
    Freed, Generation, Holder, Holders, Kept, Leftovers, Lost, MemoryAnswer, MemoryRequest, Pages, Pinning, Quarantine, Site, Trend, Uncounted, Watching,
    Written,
};
use eu4_harmony_remote::{Code, Error};
use holders::{Held, Scan, Source, Target};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

mod holders;
mod pages;
mod pointers;
pub mod quarantine;
mod uncounted;
mod watch;

/// `(size)`, `(count, size)`, `(block, size)`, `(block)`: the C runtime's
/// allocation functions, on its heap.
const MALLOC: usize = 0x1a6837c;
const CALLOC: usize = 0x1a6989c;
const REALLOC: usize = 0x1a6dd98;
const FREE: usize = 0x1a6833c;
/// The end of `operator new` ([`game_heap::NEW`]), which calls [`MALLOC`].
const NEW_END: usize = 0x1a33310;
/// Where `operator new` returns in the game's generic allocation of a buffer
/// (`0x950b0`) for a large buffer, and, as the generic allocation jumps to it
/// for a small one, where a string growing calls the generic allocation: a
/// block from either is counted at the two calls above it.
const GENERIC: [usize; 2] = [0x950ce, 0x951a1];

/// A site: an RVA, or for a block of the generic allocation the two RVAs
/// above it, `(first << 32) | second`, with [`ABOVE`] set.
type SiteKey = u64;
const ABOVE: u64 = 1 << 63;

#[derive(Clone, Copy)]
struct Block {
    site: SiteKey,
    size: usize,
    generation: u32,
}

#[derive(Default)]
struct Shard {
    blocks: HashMap<usize, Block>,
    /// How many blocks of a site the code at an RVA let go.
    freed: HashMap<(SiteKey, u32), u64>,
}

const SHARDS: usize = 64;
static BLOCKS: [Mutex<Option<Shard>>; SHARDS] = [const { Mutex::new(None) }; SHARDS];
static GENERATION: AtomicU32 = AtomicU32::new(0);
/// Where `eu4.exe` lies, 0 before startup and in tests.
fn base() -> usize {
    eu4_harmony_core_native::memory().map_or(0, |m| m.base)
}

fn shard(block: usize) -> std::sync::MutexGuard<'static, Option<Shard>> {
    BLOCKS[((block >> 4) ^ (block >> 12)) % SHARDS].lock().unwrap_or_else(|e| e.into_inner())
}

/// The RVA of an address in `eu4.exe`, or 0 for one outside it.
fn rva(address: usize) -> u32 {
    let base = base();
    match address.checked_sub(base) {
        Some(rva) if rva < 0x4000000 => rva as u32,
        _ => 0,
    }
}

fn add(block: usize, site: SiteKey, size: usize) {
    if block != 0 {
        let generation = GENERATION.load(Ordering::Relaxed);
        shard(block).get_or_insert_with(Shard::default).blocks.insert(block, Block { site, size, generation });
        if watch::watches(site) {
            watch::added(block, size, site);
        }
    }
}

/// Takes a block off the census, and answers what it was; `by`, the
/// address the code that let it go returns to, when it was let go rather
/// than moved.
fn remove(block: usize, by: Option<usize>) -> Option<Block> {
    if block == 0 {
        return None;
    }
    let gone = {
        let mut shard = shard(block);
        let shard = shard.as_mut()?;
        let gone = shard.blocks.remove(&block)?;
        if let Some(by) = by {
            *shard.freed.entry((gone.site, rva(by))).or_default() += 1;
        }
        gone
    };
    if watch::watches(gone.site) {
        watch::removed(block);
    }
    Some(gone)
}

/// Whether `site` is inside `operator new`, which counts its own blocks.
fn in_new(site: usize) -> bool {
    let base = base();
    (base + game_heap::NEW.rva()..base + NEW_END).contains(&site)
}

/// The site of a block `operator new` returned to `site`: the site itself,
/// or for the generic allocation the two calls above it on the stack.
fn site_of(site: usize) -> SiteKey {
    let site_rva = rva(site);
    if !GENERIC.contains(&(site_rva as usize)) {
        return site_rva as SiteKey;
    }
    let mut frames = [std::ptr::null_mut(); 24];
    let n = unsafe { windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace(0, 24, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let frames: Vec<usize> = frames[..n].iter().map(|f| *f as usize).collect();
    let Some(at) = frames.iter().position(|f| *f == site) else { return site_rva as SiteKey };
    let mut above = frames[at + 1..].iter().map(|f| rva(*f)).filter(|r| *r != 0 && !GENERIC.contains(&(*r as usize)));
    match (above.next(), above.next()) {
        (Some(first), second) => ABOVE | ((first as u64) << 32) | second.unwrap_or(0) as u64,
        (None, _) => site_rva as SiteKey,
    }
}

fn malloc_after(call: &mut Call) {
    if let Some(block) = call.result().filter(|_| !in_new(call.caller())) {
        add(block, rva(call.caller()) as SiteKey, call.arg(0));
    }
}

fn calloc_after(call: &mut Call) {
    if let Some(block) = call.result() {
        add(block, rva(call.caller()) as SiteKey, call.arg(0).saturating_mul(call.arg(1)));
    }
}

thread_local! {
    /// The block a `realloc` on this thread is moving, and what the census
    /// kept of it.
    static MOVING: Cell<Option<(usize, Block)>> = const { Cell::new(None) };
}

/// A block `realloc` moves comes off the census before the call: once the
/// C runtime has let it go, another thread can be given its address. One
/// `realloc` lets go to no size it lets go through `free`, whose observer
/// takes it off.
fn realloc_before(call: &mut Call) {
    let (block, size) = (call.arg(0), call.arg(1));
    if size != 0 {
        MOVING.set(remove(block, None).map(|gone| (block, gone)));
    }
}

/// The block `realloc` returned goes on the census; when it returned none,
/// the block it was given is still the caller's, and goes back as it was.
fn realloc_after(call: &mut Call) {
    let moving = MOVING.take().filter(|(block, _)| *block == call.arg(0));
    if let Some(moved) = call.result().filter(|&r| r != 0) {
        add(moved, rva(call.caller()) as SiteKey, call.arg(1));
    } else if let Some((block, kept)) = moving {
        shard(block).get_or_insert_with(Shard::default).blocks.insert(block, kept);
        if watch::watches(kept.site) {
            watch::added(block, kept.size, kept.site);
        }
    }
}

/// A block is let go: off the census; read first while sites are watched;
/// and kept instead of freed while a repair lets it go with the quarantine
/// on, `free` then given null.
fn free_before(call: &mut Call) {
    let (block, by) = (call.arg(0), call.caller());
    if let Some(gone) = remove(block, Some(by)) {
        let m = call.memory();
        watch::letting_go(block, gone.size, gone.site, rva(by), |offset, out| m.read_into(block + offset, out).is_ok());
        if let Some(repair) = quarantine::releasing() {
            if quarantine::keep(block, gone.size, gone.site, repair, gone.generation, free_now) {
                call.set_arg(0, 0);
            }
        }
    }
}

/// Frees a block of the game's heap, as `free` does, past the census.
fn free_now(block: usize) {
    unsafe { windows_sys::Win32::System::Memory::HeapFree(super::memory_account::game_heap() as _, 0, block as _) };
}

fn new_after(call: &mut Call) {
    if let Some(block) = call.result() {
        add(block, site_of(call.caller()), call.arg(0));
    }
}

pub fn points() -> Vec<Point> {
    vec![
        Point::observe(MALLOC, "40 53 48 83 ec 20 48 8b d9 48 83 f9 e0", "census malloc", 1, None, Some(malloc_after)),
        Point::observe(CALLOC, "40 53 48 83 ec 20 4c 8b c2 48 8b d9", "census calloc", 2, None, Some(calloc_after)),
        Point::observe(REALLOC, "48 89 5c 24 08 57 48 83 ec 20 48 8b da 48 8b f9", "census realloc", 2, Some(realloc_before), Some(realloc_after)),
        Point::observe(FREE, "48 85 c9 74 37 53 48 83 ec 20", "census free", 1, Some(free_before), None),
        Point::observe(game_heap::NEW, "40 53 48 83 ec 20 48 8b d9 eb 0f", "census new", 1, None, Some(new_after)),
        Point::keep(0x950c9usize, "e8 06 e2 99 01 48 8b c8", "the generic allocation calls operator new"),
        Point::keep(0x9519cusize, "e8 0f ff ff ff 4c 8b c6", "a string's buffer from the generic allocation"),
    ]
}

/// Ends the generation, and answers the one that begins.
fn end_generation() -> u32 {
    GENERATION.fetch_add(1, Ordering::Relaxed) + 1
}

/// What the census counts, gathered from every shard: live blocks and bytes
/// by generation, and by site and generation; and how many blocks of each
/// site each place let go.
#[derive(Default)]
struct Counts {
    generations: BTreeMap<u32, (u64, u64)>,
    sites: HashMap<SiteKey, BTreeMap<u32, (u64, u64)>>,
    freed: HashMap<SiteKey, HashMap<u32, u64>>,
}

fn counts(with_sites: bool) -> Counts {
    let mut counts = Counts::default();
    for shard in &BLOCKS {
        let shard = shard.lock().unwrap_or_else(|e| e.into_inner());
        let Some(shard) = shard.as_ref() else { continue };
        for block in shard.blocks.values() {
            let g = counts.generations.entry(block.generation).or_default();
            *g = (g.0 + 1, g.1 + block.size as u64);
            if with_sites {
                let s = counts.sites.entry(block.site).or_default().entry(block.generation).or_default();
                *s = (s.0 + 1, s.1 + block.size as u64);
            }
        }
        if with_sites {
            for ((site, by), n) in &shard.freed {
                *counts.freed.entry(*site).or_default().entry(*by).or_default() += n;
            }
        }
    }
    counts
}

/// How many recent generations [`per_generation`] averages over.
const RECENT: usize = 3;

/// The leftovers of one site, from its live blocks by generation, when the
/// generation is `now`: what each generation old enough left, its trend and
/// what it leaves per generation. Generation 0, which holds what the game
/// loaded at startup, counts toward the trend only as one of the first.
fn leftovers_of(now: u32, live: &BTreeMap<u32, (u64, u64)>) -> (Vec<Generation>, Trend, u64) {
    let Some(last) = now.checked_sub(2) else { return (Vec::new(), Trend::Sometimes, 0) };
    let left: Vec<Generation> = live.range(..=last).map(|(g, (blocks, bytes))| Generation { generation: *g, blocks: *blocks, bytes: *bytes }).collect();
    let bytes_of = |g: u32| left.iter().find(|l| l.generation == g).map_or(0, |l| l.bytes);
    let recent: Vec<u64> = (1..=last).rev().take(RECENT).map(bytes_of).collect();
    let trend = if !recent.is_empty() && recent.iter().all(|b| *b > 0) {
        Trend::Steady
    } else if left.iter().all(|l| l.generation <= 1) {
        Trend::First
    } else {
        Trend::Sometimes
    };
    let per_generation = if recent.is_empty() { 0 } else { recent.iter().sum::<u64>() / recent.len() as u64 };
    (left, trend, per_generation)
}

fn hex(rva: u32) -> String {
    format!("{rva:#x}")
}

/// The start of the function `rva` is in, from the image's exception
/// directory, following chained entries to the function's first.
fn function_of(rva: u32) -> Option<u32> {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
    let base = base();
    if rva == 0 || base == 0 {
        return None;
    }
    let mut image = 0u64;
    let entry = unsafe { RtlLookupFunctionEntry(base as u64 + rva as u64, &mut image, std::ptr::null_mut()) };
    if entry.is_null() || image as usize != base {
        return None;
    }
    // UNW_FLAG_CHAININFO: the unwind information ends with the entry this
    // one continues.
    let mut current = unsafe { *entry };
    for _ in 0..32 {
        let (begin, unwind) = (current.BeginAddress, unsafe { current.Anonymous.UnwindData });
        let info = (base + unwind as usize) as *const u8;
        let (flags, codes) = unsafe { (*info >> 3, *info.add(2) as usize) };
        if flags & 4 == 0 {
            return Some(begin);
        }
        current = unsafe { std::ptr::read_unaligned(info.add(4 + codes.div_ceil(2) * 4).cast()) };
    }
    None
}

/// A site as remote control writes it: its RVA, or for a block of the
/// generic allocation `"0xA < 0xB"`, the call above it and the one above
/// that (`0x0` when the stack has none); and the function of the first.
fn named(site: SiteKey) -> (String, Option<String>) {
    if site & ABOVE == 0 {
        let rva = site as u32;
        return (hex(rva), function_of(rva).map(hex));
    }
    let (first, second) = (((site >> 32) & 0x7fff_ffff) as u32, site as u32);
    let text = format!("{} < {}", hex(first), hex(second));
    (text, function_of(first).map(hex))
}

/// The leftovers, by site, from the census's counts: the `sites` that leave
/// the most per generation first, with what each generation left there and
/// where the site's blocks were let go; and the sites given, in the same
/// order. `name` writes a site and its function.
fn leftovers_from(now: u32, counts: &Counts, sites: usize, name: impl Fn(SiteKey) -> (String, Option<String>)) -> (Leftovers, Vec<SiteKey>) {
    let mut all: Vec<(SiteKey, Vec<Generation>, Trend, u64)> = counts
        .sites
        .iter()
        .map(|(site, live)| {
            let (left, trend, per_generation) = leftovers_of(now, live);
            (*site, left, trend, per_generation)
        })
        .filter(|(_, left, _, _)| !left.is_empty())
        .collect();
    let total = |left: &[Generation]| (left.iter().map(|l| l.blocks).sum::<u64>(), left.iter().map(|l| l.bytes).sum::<u64>());
    let (blocks, bytes) = all.iter().fold((0, 0), |(n, b), (_, left, _, _)| {
        let (ln, lb) = total(left);
        (n + ln, b + lb)
    });
    all.sort_by_key(|(site, left, _, per_generation)| (std::cmp::Reverse(*per_generation), std::cmp::Reverse(total(left).1), *site));
    all.truncate(sites);
    let keys = all.iter().map(|(site, ..)| *site).collect();
    let sites = all
        .into_iter()
        .map(|(site, generations, trend, per_generation)| {
            let (site_text, function) = name(site);
            let mut freed: Vec<(u32, u64)> = counts.freed.get(&site).map(|by| by.iter().map(|(by, n)| (*by, *n)).collect()).unwrap_or_default();
            freed.sort_by_key(|(by, n)| (std::cmp::Reverse(*n), *by));
            let freed_at = freed
                .into_iter()
                .take(5)
                .map(|(by, n)| {
                    let (by_text, by_function) = name(by as SiteKey);
                    Freed { site: by_text, function: by_function, blocks: n }
                })
                .collect();
            let (blocks, bytes) = total(&generations);
            Site { site: site_text, function, trend, per_generation, blocks, bytes, generations, freed_at, holders: None }
        })
        .collect();
    (Leftovers { generation: now, blocks, bytes, sites }, keys)
}

/// How many leftovers each last owner, by its site and the RVA of the code
/// that let it go, pointed at.
type Owners = HashMap<(SiteKey, u32), u64>;

/// The game's writable sections, by RVA and size, from its headers.
fn writable_sections(m: &eu4_harmony_core_native::memory::Memory) -> Vec<(u32, usize)> {
    const WRITE: u32 = 0x8000_0000;
    let read = || -> eu4_harmony_core_base::Result<Vec<(u32, usize)>> {
        let nt = m.base + m.u32(m.base + 0x3c)? as usize;
        let count = m.u16(nt + 6)? as usize;
        let first = nt + 24 + m.u16(nt + 20)? as usize;
        let mut sections = Vec::new();
        for i in 0..count {
            let header = first + i * 40;
            let (size, rva, flags) = (m.u32(header + 8)? as usize, m.u32(header + 12)?, m.u32(header + 36)?);
            if flags & WRITE != 0 {
                sections.push((rva, size));
            }
        }
        Ok(sections)
    };
    read().unwrap_or_default()
}

/// Reads `size` bytes from `start` into the scan, a megabyte at a time;
/// what cannot be read is passed over.
fn scan_range(m: &eu4_harmony_core_native::memory::Memory, scan: &mut Scan, buffer: &mut [u8], source: Source, start: usize, size: usize) {
    let mut offset = 0;
    while offset + 8 <= size {
        let n = (size - offset).min(buffer.len()) & !7;
        if m.read_into(start + offset, &mut buffer[..n]).is_ok() {
            scan.read(source, offset, &buffer[..n]);
        }
        offset += n;
    }
}

/// What still points at the leftovers of `sites` when the generation is
/// `now`: the game's writable data and every live block the census counts
/// are read, with every shard of the census locked, so that none of those
/// blocks is let go meanwhile; the game's threads wait at their next
/// allocation until the reading is done.
fn holders_of(now: u32, sites: &[SiteKey]) -> HashMap<SiteKey, Holders> {
    let Some(last) = now.checked_sub(2) else { return HashMap::new() };
    let began = std::time::Instant::now();
    let m = eu4_harmony_core_native::memory::Memory { base: base() };
    let wanted: HashSet<SiteKey> = sites.iter().copied().collect();
    let shards: Vec<_> = BLOCKS.iter().map(|s| s.lock().unwrap_or_else(|e| e.into_inner())).collect();
    let live = || shards.iter().filter_map(|s| s.as_ref()).flat_map(|s| s.blocks.iter());
    let targets: Vec<Target> = live()
        .filter(|(_, b)| b.generation <= last && wanted.contains(&b.site))
        .map(|(start, b)| Target { start: *start, size: b.size, site: b.site })
        .collect();
    let looked_for = targets.len();
    let mut scan = Scan::new(targets);
    let mut buffer = vec![0u8; 1 << 20];
    let mut read = 0usize;
    for (rva, size) in writable_sections(&m) {
        scan_range(&m, &mut scan, &mut buffer, Source::Data { rva }, m.base + rva as usize, size);
        read += size;
    }
    for (start, block) in live() {
        scan_range(&m, &mut scan, &mut buffer, Source::Block { start: *start, site: block.site }, *start, block.size);
        read += block.size;
    }
    drop(shards);
    log!(
        "census: looked for what points at {looked_for} leftovers of {} sites in {:.0} MB, in {} ms",
        sites.len(),
        read as f64 / MB,
        began.elapsed().as_millis()
    );
    // For the watched sites' leftovers nothing points at, the last owners
    // let go while they pointed at them.
    let mut lost: HashMap<SiteKey, (Owners, u64)> = HashMap::new();
    for target in scan.unheld().filter(|t| watch::watches(t.site)) {
        let (owners, unrecorded) = lost.entry(target.site).or_default();
        match watch::last_owner(target.start) {
            Some(owner) => *owners.entry(owner).or_default() += 1,
            None => *unrecorded += 1,
        }
    }
    scan.found()
        .into_iter()
        .map(|(site, (held, references))| {
            let count = |h: Held| held.get(&h).copied().unwrap_or(0);
            let mut top: Vec<(holders::Holder, u64)> = references.into_iter().collect();
            top.sort_by_key(|(holder, n)| (std::cmp::Reverse(*n), *holder));
            let top = top
                .into_iter()
                .take(5)
                .map(|(holder, references)| match holder {
                    holders::Holder::Data(rva) => Holder { kind: "data".into(), at: hex(rva), function: None, references },
                    holders::Holder::Site(site) => {
                        let (at, function) = named(site);
                        Holder { kind: "block".into(), at, function, references }
                    }
                })
                .collect();
            let (owners, unrecorded) = lost.remove(&site).unwrap_or_default();
            let mut owners: Vec<((SiteKey, u32), u64)> = owners.into_iter().collect();
            owners.sort_by_key(|(owner, n)| (std::cmp::Reverse(*n), *owner));
            let lost_with = owners
                .into_iter()
                .take(5)
                .map(|((owner, by), blocks)| {
                    let (owner, owner_function) = named(owner);
                    let (let_go_at, let_go_function) = named(by as SiteKey);
                    Lost { owner, owner_function, let_go_at, let_go_function, blocks }
                })
                .collect();
            let holders = Holders {
                by_data: count(Held::Data),
                by_blocks: count(Held::Blocks),
                by_leftovers: count(Held::Leftovers),
                by_nothing: count(Held::Nothing),
                top,
                watched: watch::watches(site),
                lost_with,
                unrecorded,
            };
            (site, holders)
        })
        .collect()
}

/// A site as [`named`] writes it, `0xA` or `0xA < 0xB`.
fn parse_site(text: &str) -> Option<SiteKey> {
    let rva = |t: &str| u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok();
    match text.split_once('<') {
        Some((first, second)) => Some(ABOVE | ((rva(first)? as u64) << 32) | rva(second)? as u64),
        None => rva(text).map(|r| r as SiteKey),
    }
}

/// The generation now, and the census's live blocks by generation.
pub fn generations() -> (u32, Vec<Generation>) {
    let counts = counts(false);
    let generations = counts.generations.iter().map(|(g, (blocks, bytes))| Generation { generation: *g, blocks: *blocks, bytes: *bytes }).collect();
    (GENERATION.load(Ordering::Relaxed), generations)
}

/// Answers remote control's memory group, memory with the memory account's
/// figures.
pub fn answer(request: MemoryRequest) -> Result<MemoryAnswer, Error> {
    Ok(match request {
        MemoryRequest::Get {} => {
            let mut memory = super::memory_account::memory();
            (memory.generation, memory.generations) = generations();
            MemoryAnswer::Get(memory)
        }
        MemoryRequest::Leftovers { sites, holders } => {
            let now = GENERATION.load(Ordering::Relaxed);
            let (mut leftovers, keys) = leftovers_from(now, &counts(true), sites.unwrap_or(40) as usize, named);
            if holders == Some(true) {
                let mut found = holders_of(now, &keys);
                for (site, key) in leftovers.sites.iter_mut().zip(&keys) {
                    site.holders = Some(found.remove(key).unwrap_or(Holders {
                        by_data: 0,
                        by_blocks: 0,
                        by_leftovers: 0,
                        by_nothing: 0,
                        top: Vec::new(),
                        watched: watch::watches(*key),
                        lost_with: Vec::new(),
                        unrecorded: 0,
                    }));
                }
            }
            MemoryAnswer::Leftovers(leftovers)
        }
        MemoryRequest::Watch { sites } => {
            let words: Vec<&str> = sites.split(',').filter(|w| !w.trim().is_empty()).collect();
            let keys: Vec<SiteKey> = words.iter().filter_map(|w| parse_site(w)).collect();
            if keys.len() < words.len() || keys.len() > watch::MOST {
                return Err(Error::new(
                    Code::InvalidArgument,
                    format!("{sites:?} is not at most {} sites, such as \"0x1529f85,0x15a2658 < 0x152a00a\"", watch::MOST),
                ));
            }
            let mut live = Vec::new();
            for shard in &BLOCKS {
                let shard = shard.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(shard) = shard.as_ref() {
                    live.extend(shard.blocks.iter().filter(|(_, b)| keys.contains(&b.site)).map(|(start, b)| (*start, b.size, b.site)));
                }
            }
            let blocks = live.len() as u64;
            watch::start(&keys, live.into_iter());
            let sites: Vec<String> = watch::sites().into_iter().map(|site| named(site).0).collect();
            log!("census: watching {} with {blocks} live blocks", if sites.is_empty() { "no site".to_string() } else { sites.join(", ") });
            MemoryAnswer::Watch(Watching { sites, blocks })
        }
        MemoryRequest::Generation {} => {
            let now = end_generation();
            log!("census: generation {now} begins, as remote control asked");
            MemoryAnswer::Generation(now)
        }
        MemoryRequest::Quarantine { on } => {
            let now = || GENERATION.load(Ordering::Relaxed);
            let report = match on {
                Some(true) => {
                    quarantine::start(now);
                    log!("census: the quarantine keeps what the repairs let go");
                    quarantine::report()
                }
                Some(false) => {
                    let report = quarantine::stop(now(), free_now);
                    log!(
                        "census: the quarantine is off; it freed {} blocks, {:.1} MB, and found {} written to",
                        report.blocks,
                        report.bytes as f64 / MB,
                        report.written.len()
                    );
                    report
                }
                None => quarantine::report(),
            };
            MemoryAnswer::Quarantine(quarantined(report))
        }
        MemoryRequest::Pages { sites } => MemoryAnswer::Pages(pages_now(sites.unwrap_or(40) as usize)?),
        MemoryRequest::Uncounted { sizes, samples } => MemoryAnswer::Uncounted(uncounted_now(sizes.unwrap_or(20) as usize, samples.unwrap_or(3) as usize)?),
    })
}

/// What keeps the game's heap's pages committed now, by site.
fn pages_now(sites: usize) -> Result<Pages, Error> {
    let heap = super::memory_account::game_heap();
    if heap == 0 {
        return Err(Error::new(Code::Unavailable, "the game has not made its heap yet"));
    }
    let began = std::time::Instant::now();
    let census: usize = BLOCKS.iter().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |s| s.blocks.len())).sum();
    let walk = pages::walk(heap, (census + eu4_harmony_core_base::heap::blocks()) * 5 / 4 + (1 << 20));
    let found = pages::pages(&walk);
    let totals = pages::totals(&found);
    let now = GENERATION.load(Ordering::Relaxed);
    let site_of = |start: usize| shard(start).as_ref()?.blocks.get(&start).map(|b| (b.site, b.generation + 2 <= now));
    let (by_site, by_leftovers) = pages::pinning(&found, &walk.busy, site_of);
    let mut by_site: Vec<(Option<SiteKey>, pages::Pin)> = by_site.into_iter().collect();
    by_site.sort_by(|a, b| b.1.pinned.total_cmp(&a.1.pinned));
    let took_ms = began.elapsed().as_millis() as u64;
    log!(
        "census: the heap's {:.0} MB of committed pages: {:.0} MB used, {:.0} MB of pages no block is on, {:.0} MB free on the others ({:.0} MB of it kept by leftovers); walked in {took_ms} ms{}",
        totals.committed as f64 / MB,
        totals.used as f64 / MB,
        totals.free_pages as f64 / MB,
        totals.free_on_used_pages as f64 / MB,
        by_leftovers / MB,
        if walk.complete { "" } else { ", not to its end" }
    );
    Ok(Pages {
        committed: totals.committed,
        used: totals.used,
        free_pages: totals.free_pages,
        free_on_used_pages: totals.free_on_used_pages,
        by_leftovers: by_leftovers as u64,
        by_use: totals.by_use.to_vec(),
        sites: by_site
            .into_iter()
            .take(sites)
            .map(|(site, pin)| {
                let (site, function) = site.map_or(("not counted".to_string(), None), named);
                Pinning { site, function, blocks: pin.blocks, bytes: pin.bytes, pinned: pin.pinned as u64, leftovers: pin.leftovers }
            })
            .collect(),
        complete: walk.complete,
        took_ms,
    })
}

/// The game's heap's blocks the census does not count, against the last
/// ask.
fn uncounted_now(sizes: usize, samples: usize) -> Result<Uncounted, Error> {
    let heap = super::memory_account::game_heap();
    if heap == 0 {
        return Err(Error::new(Code::Unavailable, "the game has not made its heap yet"));
    }
    let began = std::time::Instant::now();
    let census: usize = BLOCKS.iter().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |s| s.blocks.len())).sum();
    let walk = pages::walk(heap, (census + eu4_harmony_core_base::heap::blocks()) * 5 / 4 + (1 << 20));
    let counted = |start: usize| shard(start).as_ref().is_some_and(|s| s.blocks.contains_key(&start));
    let mut found = uncounted::uncounted(&walk, counted, sizes, samples);
    found.took_ms = began.elapsed().as_millis() as u64;
    log!(
        "census: {} blocks, {:.1} MB, of the game's heap not counted; {} blocks, {:.1} MB, made since the last ask; walked in {} ms",
        found.blocks,
        found.bytes as f64 / MB,
        found.made_blocks,
        found.made_bytes as f64 / MB,
        found.took_ms
    );
    Ok(found)
}

/// The quarantine's report as remote control gives it.
fn quarantined(report: quarantine::Report) -> Quarantine {
    Quarantine {
        on: report.on,
        blocks: report.blocks,
        bytes: report.bytes,
        freed: report.freed,
        checks: report.checks,
        repairs: report.repairs.into_iter().map(|(repair, blocks, bytes)| Kept { repair: repair.to_string(), blocks, bytes }).collect(),
        written: report
            .written
            .into_iter()
            .map(|w| {
                let (site, function) = named(w.site);
                Written {
                    repair: w.repair.to_string(),
                    site,
                    function,
                    size: w.size as u64,
                    offset: w.offset as u64,
                    bytes: w.bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
                    generation: w.generation,
                    found: w.found,
                }
            })
            .collect(),
    }
}

const MB: f64 = 1024.0 * 1024.0;

/// A world reset: the generation ends, and the leftovers of the generation
/// two before are logged, by site.
pub fn world_reset() {
    let now = end_generation();
    let counts = counts(true);
    let by_generation: Vec<String> = counts.generations.iter().map(|(g, (n, bytes))| format!("{g}: {n} blocks {:.1} MB", *bytes as f64 / MB)).collect();
    log!("census: generation {now} begins; live by generation: {}", by_generation.join(", "));
    let Some(looked_at) = now.checked_sub(2) else { return };
    let mut sites: Vec<(SiteKey, (u64, u64))> = counts.sites.iter().filter_map(|(site, live)| live.get(&looked_at).map(|left| (*site, *left))).collect();
    sites.sort_by_key(|(site, (_, bytes))| (std::cmp::Reverse(*bytes), *site));
    for (site, (count, bytes)) in sites.iter().take(40) {
        log!("census: generation {looked_at} left {count} blocks {:.2} MB at {}", *bytes as f64 / MB, named(*site).0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(of: &[(u32, u64)]) -> BTreeMap<u32, (u64, u64)> {
        of.iter().map(|(g, bytes)| (*g, (1, *bytes))).collect()
    }

    fn live_block(block: usize) -> Option<Block> {
        shard(block).as_ref()?.blocks.get(&block).copied()
    }

    fn call(args: [usize; 2], return_address: usize) -> HookFrame {
        HookFrame::new(&args).from(return_address)
    }

    /// Runs an observer of the census on a call, as the seam does.
    fn run(observer: fn(&mut Call), frame: &mut HookFrame) {
        observer(&mut Call::new(frame, eu4_harmony_core_native::memory::Memory { base: 0 }));
    }

    #[test]
    fn a_block_realloc_moves_is_off_the_census_before_its_address_can_be_reused() {
        let (old, moved) = (0x7a00_1000, 0x7a00_2000);
        add(old, 0x10, 16);
        let mut frame = call([old, 32], 0x50);
        run(realloc_before, &mut frame);
        // While realloc runs, another thread's malloc gets the address it let go.
        add(old, 0x20, 8);
        let mut frame = frame.returned(moved);
        run(realloc_after, &mut frame);
        assert_eq!(live_block(old).map(|b| (b.site, b.size)), Some((0x20, 8)));
        assert_eq!(live_block(moved).map(|b| (b.site, b.size)), Some((0x50, 32)));
    }

    #[test]
    fn a_block_realloc_fails_to_grow_stays_as_it_was() {
        let block = 0x7a00_3000;
        add(block, 0x10, 16);
        let before = live_block(block).unwrap().generation;
        let mut frame = call([block, 1 << 40], 0x50);
        run(realloc_before, &mut frame);
        run(realloc_after, &mut frame);
        assert_eq!(live_block(block).map(|b| (b.site, b.size, b.generation)), Some((0x10, 16, before)));
    }

    #[test]
    fn a_block_realloc_lets_go_is_counted_by_free() {
        // realloc to no size calls free, whose observer takes the block off.
        let block = 0x7a00_4000;
        add(block, 0x10, 16);
        let mut frame = call([block, 0], 0x50);
        run(realloc_before, &mut frame);
        assert!(live_block(block).is_some());
        run(free_before, &mut call([block, 0], 0x60));
        run(realloc_after, &mut frame);
        assert!(live_block(block).is_none());
    }

    #[test]
    fn a_site_every_generation_leaves_to_is_steady() {
        // Generation 7 now: 0 to 5 are old enough; 6 is not, and is not counted.
        let (left, trend, per_generation) = leftovers_of(7, &live(&[(0, 900), (2, 100), (3, 200), (4, 300), (5, 400), (6, 50)]));
        assert_eq!(trend, Trend::Steady);
        assert_eq!(per_generation, 300);
        assert_eq!(left.iter().map(|l| l.generation).collect::<Vec<_>>(), [0, 2, 3, 4, 5]);
    }

    #[test]
    fn a_site_only_the_first_generations_left_to_is_a_cache() {
        let (_, trend, per_generation) = leftovers_of(6, &live(&[(0, 900), (1, 300), (5, 10)]));
        assert_eq!(trend, Trend::First);
        assert_eq!(per_generation, 0);
        let (_, trend, _) = leftovers_of(6, &live(&[(1, 300), (3, 20)]));
        assert_eq!(trend, Trend::Sometimes);
    }

    #[test]
    fn nothing_is_a_leftover_before_two_generations_have_ended() {
        assert!(leftovers_of(1, &live(&[(0, 900), (1, 10)])).0.is_empty());
        let (left, trend, per_generation) = leftovers_of(2, &live(&[(0, 900), (1, 10)]));
        assert_eq!((left.len(), trend, per_generation), (1, Trend::First, 0));
    }

    #[test]
    fn a_site_is_read_as_it_is_written() {
        for site in [0x1529f85, ABOVE | (0x15a2658 << 32) | 0x152a00a, ABOVE | (0x40 << 32)] {
            assert_eq!(parse_site(&named(site).0), Some(site));
        }
        assert_eq!(parse_site(" 0x1529f85 "), Some(0x1529f85));
        assert_eq!(parse_site("nothing"), None);
    }

    #[test]
    fn the_sites_that_leave_most_per_generation_come_first() {
        let mut counts = Counts::default();
        counts.sites.insert(0x10, live(&[(0, 1 << 30)]));
        counts.sites.insert(0x20, live(&[(1, 10), (2, 10), (3, 10)]));
        counts.sites.insert(0x30, live(&[(1, 50), (2, 50), (3, 50), (4, 7)]));
        counts.sites.insert(ABOVE | (0x40 << 32) | 0x41, live(&[(4, 7)]));
        counts.freed.insert(0x30, HashMap::from([(0x90, 2), (0x91, 9)]));
        let name = |site: SiteKey| (format!("{site:#x}"), None);
        let (leftovers, keys) = leftovers_from(5, &counts, 2, name);
        assert_eq!(keys, [0x30, 0x20]);
        assert_eq!(leftovers.sites.iter().map(|s| s.site.as_str()).collect::<Vec<_>>(), ["0x30", "0x20"]);
        assert_eq!(leftovers.sites[0].per_generation, 50);
        assert_eq!(leftovers.sites[0].bytes, 150);
        assert_eq!(leftovers.sites[0].freed_at.iter().map(|f| (f.site.as_str(), f.blocks)).collect::<Vec<_>>(), [("0x91", 9), ("0x90", 2)]);
        assert_eq!((leftovers.blocks, leftovers.bytes), (7, (1 << 30) + 180));
    }
}
