//! Dependency points (GLOSSARY): the places in the game's code the framework
//! relies on, in `eu4.exe` or in another module that comes with the game. Each is declared once, with the bytes it must hold and what the
//! framework does there, and that one declaration drives checking, hooking and
//! undoing (ADR framework-succeeds-or-fails-as-a-whole). [`install`] applies
//! every point or none, and [`Memory::at`] gives the address of only what a
//! point checks. [`this_build`] gathers every point of a build.
use super::{
    hooks::{self, ObservedEntry, Observer},
    memory::Memory,
};
use crate::base::Result;
use std::collections::HashMap;
use std::ffi::CStr;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::OnceLock;
use windows_sys::Win32::System::{
    Diagnostics::Debug::FlushInstructionCache,
    LibraryLoader::{GetModuleHandleW, GetProcAddress},
    Threading::GetCurrentProcess,
};

/// A module other than `eu4.exe` that comes with the game and that a
/// dependency point is in. Its bytes are checked as `eu4.exe`'s are, so a
/// game whose module differs does not start (ADR
/// framework-succeeds-or-fails-as-a-whole).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Module {
    /// Paradox's account, social and telemetry client.
    Pops,
}

impl Module {
    pub const fn file(self) -> &'static str {
        match self {
            Module::Pops => "pops_api.dll",
        }
    }
}

/// Where a dependency point is.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    /// An RVA into `eu4.exe`.
    Rva(usize),
    /// A function `eu4.exe` exports by name.
    Export(&'static CStr),
    /// An RVA into another module.
    In(Module, usize),
}

impl From<usize> for Place {
    fn from(rva: usize) -> Self {
        Self::Rva(rva)
    }
}

impl From<&'static CStr> for Place {
    fn from(name: &'static CStr) -> Self {
        Self::Export(name)
    }
}

/// Where a jump stub continues, and the slot holding that address for it.
pub struct Resume {
    pub rva: usize,
    pub address: &'static AtomicUsize,
}

/// Declares the places a jump stub continues at: a slot for each, which the
/// stub jumps through (`jmp qword ptr [rip + {slot}]`), and the list its
/// [`Point::jump`] takes.
macro_rules! resume {
    ($list:ident: $($slot:ident = $rva:expr),+ $(,)?) => {
        $(static $slot: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);)+
        static $list: [$crate::native::points::Resume; [$(stringify!($slot)),+].len()] =
            [$($crate::native::points::Resume { rva: $rva, address: &$slot }),+];
    };
}

/// A function of the game's that startup fills in, of the type its callers
/// call it as: the original code of a function a point replaces, or a point
/// recorded to be called.
pub struct Function<F> {
    address: AtomicUsize,
    kind: PhantomData<F>,
}

impl<F: Copy> Function<F> {
    pub const fn new() -> Self {
        Self { address: AtomicUsize::new(0), kind: PhantomData }
    }

    /// The function; startup must have filled it in.
    pub fn get(&self) -> F {
        let address = self.address.load(Ordering::Acquire);
        assert!(address != 0, "a game function was called before startup found it");
        unsafe { std::mem::transmute_copy(&address) }
    }

    /// Its address, 0 until startup has found it.
    pub fn address(&self) -> usize {
        self.address.load(Ordering::Acquire)
    }

    /// Where startup stores its address.
    pub fn slot(&'static self) -> &'static AtomicUsize {
        &self.address
    }
}

/// A function of the game's that the framework calls, at its RVA, and how
/// many arguments it takes: the dependency point that checks it names it
/// (`Point::keep(FUNCTION, ...)`), and calling it through it passes exactly
/// that many, so that a call with one too few does not compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameFunction<const ARGS: usize>(usize);

impl<const ARGS: usize> GameFunction<ARGS> {
    pub const fn at(rva: usize) -> Self {
        Self(rva)
    }

    pub const fn rva(self) -> usize {
        self.0
    }

    /// Calls it with integer or pointer arguments inside an SEH guard; a
    /// point must check it ([`Memory::at`]).
    pub fn call(self, m: &Memory, args: [usize; ARGS]) -> Result<usize> {
        let address = m.at(self.0);
        m.call(address, &args)
    }
}

impl<const ARGS: usize> From<GameFunction<ARGS>> for Place {
    fn from(function: GameFunction<ARGS>) -> Self {
        Self::Rva(function.0)
    }
}

/// Its RVA, for what compares an address with the function's or names it
/// as a vtable's method.
impl<const ARGS: usize> From<GameFunction<ARGS>> for usize {
    fn from(function: GameFunction<ARGS>) -> Self {
        function.0
    }
}

/// The address of the function `f`, a function pointer.
fn address<F: Copy>(f: F) -> usize {
    assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<usize>(), "not a function pointer");
    unsafe { std::mem::transmute_copy(&f) }
}

/// What the framework does at a dependency point.
pub enum Action {
    /// Relies on it only: calls it, reads it or continues there.
    Keep,
    /// Runs `before` and `after` around every call of the function there.
    Observe { argc: u32, before: Option<Observer>, after: Option<Observer> },
    /// Sends calls to `with`; the original stays callable through `original`.
    Replace { with: usize, original: &'static AtomicUsize },
    /// Jumps from inside a function to `stub`, which does what the point's
    /// bytes did and continues at one of `resume`.
    Jump { stub: usize, resume: &'static [Resume] },
    /// Overwrites the point's bytes with these, of the same length.
    Write(&'static str),
    /// Sends a method's calls to `with`, written in its place in the
    /// vtable; the function it held stays callable through `original`.
    Redirect { with: usize, original: &'static AtomicUsize },
}

pub struct Point {
    pub place: Place,
    /// What must be there, as space-separated hex.
    pub bytes: &'static str,
    pub what: &'static str,
    pub action: Action,
    /// Receives the point's address, for code that calls or reads it.
    pub record: Option<&'static AtomicUsize>,
    /// The field offsets, globals and other numbers its bytes use, by name
    /// where they are named; a test checks the bytes against them.
    pub uses: &'static [usize],
    /// For a vtable's method, the function whose address must be there in
    /// place of bytes.
    pub method: Option<usize>,
    /// For a function `eu4.exe` imports, the module and the function's name
    /// its import table must give for the place, in place of bytes.
    pub import: Option<(&'static str, &'static str)>,
}

impl Point {
    fn new(place: impl Into<Place>, bytes: &'static str, what: &'static str, action: Action) -> Self {
        Self { place: place.into(), bytes, what, action, record: None, uses: &[], method: None, import: None }
    }

    pub fn keep(place: impl Into<Place>, bytes: &'static str, what: &'static str) -> Self {
        Self::new(place, bytes, what, Action::Keep)
    }

    pub fn observe(place: impl Into<Place>, bytes: &'static str, what: &'static str, argc: u32, before: Option<Observer>, after: Option<Observer>) -> Self {
        Self::new(place, bytes, what, Action::Observe { argc, before, after })
    }

    /// Replaces the function there with `with`, which has its type.
    pub fn replace<F: Copy>(place: impl Into<Place>, bytes: &'static str, what: &'static str, with: F, original: &'static Function<F>) -> Self {
        Self::new(place, bytes, what, Action::Replace { with: address(with), original: original.slot() })
    }

    pub fn jump(place: impl Into<Place>, bytes: &'static str, what: &'static str, stub: usize, resume: &'static [Resume]) -> Self {
        Self::new(place, bytes, what, Action::Jump { stub, resume })
    }

    pub fn write(place: impl Into<Place>, bytes: &'static str, what: &'static str, replacement: &'static str) -> Self {
        Self::new(place, bytes, what, Action::Write(replacement))
    }

    /// The method a class has at `offset` in its vtable at `vtable`: the
    /// function at `function`.
    pub fn method(vtable: usize, offset: usize, function: usize, what: &'static str) -> Self {
        Self { method: Some(function), ..Self::new(vtable + offset, "", what, Action::Keep) }
    }

    /// The address of the function `eu4.exe` imports as `name` from `module`,
    /// where its import table keeps it, at `iat`: checked by the import table
    /// rather than by bytes, which the loader writes.
    pub fn import(iat: usize, module: &'static str, name: &'static str, what: &'static str) -> Self {
        Self { import: Some((module, name)), ..Self::new(iat, "", what, Action::Keep) }
    }

    /// Sends the calls of a method ([`Self::method`]) or an import
    /// ([`Self::import`]) through its slot to
    /// `with`, which reaches the method's function through `original`.
    pub fn redirected(mut self, with: usize, original: &'static AtomicUsize) -> Self {
        self.action = Action::Redirect { with, original };
        self
    }

    /// Stores the point's address in `slot` when it is installed.
    pub fn recorded(mut self, slot: &'static AtomicUsize) -> Self {
        self.record = Some(slot);
        self
    }

    /// Says which numbers its bytes use: offsets, RVAs a RIP-relative operand
    /// reaches, immediates.
    pub fn uses(mut self, values: &'static [usize]) -> Self {
        self.uses = values;
        self
    }
}

/// The RVAs the dependency points check, as ranges from the first to the
/// last: each point's bytes and the address right after them, where a call
/// among them returns or a jump stub continues; a method's function; and the
/// numbers a point's bytes use, which a test finds in them.
struct Checked(Vec<(usize, usize)>);

impl Checked {
    fn of(points: &[Point]) -> Self {
        let mut ranges = Vec::new();
        for point in points {
            let Place::Rva(rva) = point.place else { continue };
            match point.method {
                Some(function) => ranges.extend([(rva, rva + 8), (function, function)]),
                None => ranges.push((rva, rva + point.bytes.split_whitespace().count())),
            }
            ranges.extend(point.uses.iter().map(|&value| (value, value)));
        }
        ranges.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
        for (start, end) in ranges {
            match merged.last_mut() {
                Some(last) if start <= last.1 + 1 => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        Self(merged)
    }

    fn contains(&self, rva: usize) -> bool {
        let after = self.0.partition_point(|&(start, _)| start <= rva);
        after > 0 && rva <= self.0[after - 1].1
    }
}

static CHECKED: OnceLock<Checked> = OnceLock::new();

/// Records the declared dependency points once at startup so [`checks`]
/// recognizes every verified RVA without a back-channel provider.
pub(crate) fn register_checked(points: &[Point]) {
    let _ = CHECKED.set(Checked::of(points));
}

/// Whether a dependency point checks the game's bytes at `rva`, or a point's
/// bytes use it: one of the points this build declares, which the offline
/// checks check.
pub(crate) fn checks(rva: usize) -> bool {
    CHECKED
        .get_or_init(|| {
            #[cfg(test)]
            let points = crate::app::this_build::declared();
            #[cfg(not(test))]
            let points: Vec<Point> = Vec::new();
            Checked::of(&points)
        })
        .contains(rva)
}

/// What [`install`] did, for the log and the startup report.
#[derive(Debug, PartialEq, Eq)]
pub struct Installed {
    pub checked: usize,
    pub hooks: usize,
    pub writes: usize,
}

/// A JMP rel32, which is what a hook writes at its target.
const HOOK_LEN: usize = 5;

fn hex(text: &str) -> Result<Vec<u8>> {
    text.split_whitespace().map(|b| u8::from_str_radix(b, 16).ok().filter(|_| b.len() == 2).ok_or_else(|| format!("{b:?} is not a byte in hex"))).collect()
}

fn spaced(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// Finds what a place names outside `eu4.exe`'s RVAs: a function it exports
/// by name, and where another module is loaded.
struct Lookup<'a> {
    export: &'a dyn Fn(&CStr) -> Result<usize>,
    module: &'a dyn Fn(Module) -> Result<usize>,
}

/// `eu4.exe`'s own exports, in the running game.
fn game_export(name: &CStr) -> Result<usize> {
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    unsafe { GetProcAddress(module, name.as_ptr() as *const u8) }
        .map(|f| f as usize)
        .ok_or_else(|| format!("eu4.exe does not export {}", name.to_string_lossy()))
}

/// Where another module is loaded, in the running game.
fn game_module(module: Module) -> Result<usize> {
    let name: Vec<u16> = module.file().encode_utf16().chain([0]).collect();
    let base = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
    if base == 0 {
        return Err(format!("{} is not loaded", module.file()));
    }
    Ok(base)
}

fn resolve(m: Memory, place: Place, lookup: &Lookup) -> Result<usize> {
    match place {
        Place::Rva(rva) => Ok(m.base + rva),
        Place::Export(name) => (lookup.export)(name),
        Place::In(module, rva) => Ok((lookup.module)(module)? + rva),
    }
}

fn describe(point: &Point) -> String {
    match point.place {
        Place::Rva(rva) => format!("{} at {rva:#x}", point.what),
        Place::Export(name) => format!("{} ({})", point.what, name.to_string_lossy()),
        Place::In(module, rva) => format!("{} in {} at {rva:#x}", point.what, module.file()),
    }
}

/// The bytes a point's action changes, starting at its address.
fn changed_len(point: &Point, expected: usize) -> usize {
    match point.action {
        Action::Keep => 0,
        Action::Observe { .. } | Action::Replace { .. } => HOOK_LEN,
        Action::Jump { .. } | Action::Write(_) => expected,
        // The method's address in the vtable.
        Action::Redirect { .. } => 8,
    }
}

/// What is wrong with how a point is written, whatever the game holds: bytes
/// that do not parse, a replacement of another length, too little to hook.
fn malformed(point: &Point) -> Vec<String> {
    if point.method.is_some() || point.import.is_some() {
        let keeps = point.bytes.is_empty() && matches!(point.action, Action::Keep | Action::Redirect { .. });
        return if keeps { Vec::new() } else { vec![format!("{}: a method or an import only names its function", describe(point))] };
    }
    let mut problems = Vec::new();
    let expected = match hex(point.bytes) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        Ok(_) => return vec![format!("{}: no bytes", describe(point))],
        Err(e) => return vec![format!("{}: {e}", describe(point))],
    };
    if let Action::Redirect { .. } = point.action {
        problems.push(format!("{}: only a method or an import is redirected", describe(point)));
    }
    if let Action::Write(bytes) = point.action {
        match hex(bytes) {
            Ok(replacement) if replacement.len() == expected.len() => {}
            Ok(_) => problems.push(format!("{}: replacement is not {} bytes long", describe(point), expected.len())),
            Err(e) => problems.push(format!("{}: replacement: {e}", describe(point))),
        }
    }
    if let Action::Jump { .. } | Action::Observe { .. } | Action::Replace { .. } = point.action {
        if expected.len() < HOOK_LEN {
            problems.push(format!("{}: fewer than {HOOK_LEN} bytes to hook", describe(point)));
        }
    }
    if let (Place::In(..), Action::Jump { .. }) = (point.place, &point.action) {
        problems.push(format!("{}: a jump stub continues in eu4.exe only", describe(point)));
    }
    problems
}

/// Refuses two points that change the same bytes, except multiple
/// [`Action::Observe`] points at the exact same address (up to
/// [`hooks::MAX_OBSERVERS`]), which [`apply`] combines into one hook.
fn disjoint(points: &[Point], addresses: &[usize]) -> Result<()> {
    let mut observe_counts: HashMap<usize, (usize, &Point)> = HashMap::new();
    let mut changed: Vec<(usize, usize, &Point)> = Vec::new();
    for (p, &at) in points.iter().zip(addresses) {
        let len = changed_len(p, p.bytes.split_whitespace().count());
        if len == 0 {
            continue;
        }
        if matches!(p.action, Action::Observe { .. }) {
            let entry = observe_counts.entry(at).or_insert((0, p));
            entry.0 += 1;
            if entry.0 == 1 {
                changed.push((at, at + len, p));
            } else if entry.0 > hooks::MAX_OBSERVERS {
                return Err(format!("{} exceeds the limit of {} combined observers at {at:#x}", describe(p), hooks::MAX_OBSERVERS));
            }
        } else {
            changed.push((at, at + len, p));
        }
    }
    changed.sort_by_key(|&(start, _, _)| start);
    for pair in changed.windows(2) {
        if pair[1].0 < pair[0].1 {
            return Err(format!("{} and {} change the same bytes", describe(pair[0].2), describe(pair[1].2)));
        }
    }
    Ok(())
}

/// Resolves every point and compares its bytes, reporting every mismatch.
fn check(m: Memory, points: &[Point], lookup: &Lookup) -> Result<Vec<usize>> {
    let mut addresses = Vec::with_capacity(points.len());
    let mut problems = Vec::new();
    for point in points {
        let wrong = malformed(point);
        if !wrong.is_empty() {
            problems.extend(wrong);
            continue;
        }
        if let Some((module, name)) = point.import {
            match (resolve(m, point.place, lookup), imported_at(m, module, name)) {
                (Ok(at), Ok(rva)) if at == m.base + rva => addresses.push(at),
                (Ok(at), Ok(rva)) => problems.push(format!("{}: the import table has it at {rva:#x}, not {:#x}", describe(point), at - m.base)),
                (Err(e), _) | (_, Err(e)) => problems.push(format!("{}: {e}", describe(point))),
            }
            continue;
        }
        let expected = match point.method {
            Some(function) => ((m.base + function) as u64).to_le_bytes().to_vec(),
            None => hex(point.bytes)?,
        };
        let found = resolve(m, point.place, lookup).and_then(|at| m.bytes(at, expected.len()).map(|found| (at, found)));
        match (found, point.method) {
            (Ok((at, found)), _) if found == expected => addresses.push(at),
            (Ok((_, found)), Some(function)) => {
                let held = (u64::from_le_bytes(found.try_into().unwrap()) as usize).wrapping_sub(m.base);
                problems.push(format!("{}: expected the function at {function:#x}, found {held:#x}", describe(point)))
            }
            (Ok((_, found)), None) => problems.push(format!("{}: expected {}, found {}", describe(point), point.bytes, spaced(&found))),
            (Err(e), _) => problems.push(format!("{}: {e}", describe(point))),
        }
    }
    if !problems.is_empty() {
        return Err(format!(
            "{} of {} dependency points do not match:
{}",
            problems.len(),
            points.len(),
            problems.join(
                "
"
            )
        ));
    }
    disjoint(points, &addresses)?;
    Ok(addresses)
}

/// Where `eu4.exe`'s import table keeps the address of `name`, imported
/// from `module`: the RVA of its entry, found by the names the loader leaves
/// as they are.
fn imported_at(m: Memory, module: &str, name: &str) -> Result<usize> {
    let rd = |rva: usize| m.u32(m.base + rva).map(|v| v as usize);
    let text = |rva: usize| -> Result<String> {
        let bytes = m.bytes(m.base + rva, 64)?;
        Ok(String::from_utf8_lossy(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(64)]).into_owned())
    };
    let imports = rd(rd(0x3c)? + 24 + 120)?;
    for d in (imports..).step_by(20) {
        let (names, dll, entries) = (rd(d)?, rd(d + 12)?, rd(d + 16)?);
        if dll == 0 {
            break;
        }
        if !text(dll)?.eq_ignore_ascii_case(module) {
            continue;
        }
        for i in 0.. {
            let thunk = m.u64(m.base + names + 8 * i)?;
            if thunk == 0 {
                break;
            }
            if thunk >> 63 == 0 && text(thunk as usize + 2)? == name {
                return Ok(entries + 8 * i);
            }
        }
    }
    Err(format!("eu4.exe does not import {name} from {module}"))
}

fn write_code(m: Memory, at: usize, bytes: &[u8]) -> Result<()> {
    m.write(at, bytes)?;
    unsafe { FlushInstructionCache(GetCurrentProcess(), at as _, bytes.len()) };
    Ok(())
}

/// What a failed install has to put back.
#[derive(Default)]
struct Undo {
    hooks: Vec<usize>,
    writes: Vec<(usize, Vec<u8>)>,
}

impl Undo {
    fn run(self, m: Memory) {
        for target in self.hooks {
            hooks::remove(target);
        }
        for (at, original) in self.writes.into_iter().rev() {
            // An import's slot is in read-only data.
            if let Err(e) = write_code(m, at, &original).or_else(|_| m.write_read_only(at, &original)) {
                log!("cannot restore {at:#x}: {e}");
            }
        }
    }
}

#[cfg(test)]
static FAIL_BEFORE_ENABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// MinHook x64 trampoline slot size (`MEMORY_SLOT_SIZE` in `vendor/minhook/src/buffer.h`).
const TRAMPOLINE_LEN: usize = 64;

/// Maximum span assumed for a naked jump stub (`jump_stub_index` uses the same bound).
const JUMP_STUB_LEN: usize = 0x400;

/// One installed hook or patch range recorded for lock-free crash-stack attribution.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InstalledRange {
    start: usize,
    end: usize,
    label: String,
}

/// One hooked function entry recorded for attributing crash frames inside its body.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InstalledFunction {
    entry: usize,
    label: String,
}

/// Snapshot of installed dependency points published once after [`install`] succeeds.
struct InstalledSites {
    ranges: Vec<InstalledRange>,
    functions: Vec<InstalledFunction>,
}

static INSTALLED_SITES: AtomicPtr<InstalledSites> = AtomicPtr::new(std::ptr::null_mut());

fn publish_sites(mut ranges: Vec<InstalledRange>, mut functions: Vec<InstalledFunction>) {
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    // Trim any jump-stub upper bound that would overlap the next recorded range.
    for i in 0..ranges.len().saturating_sub(1) {
        let next_start = ranges[i + 1].start;
        if ranges[i].end > next_start && next_start > ranges[i].start {
            ranges[i].end = next_start;
        }
    }
    functions.sort_unstable_by_key(|f| f.entry);
    let mut merged: Vec<InstalledFunction> = Vec::with_capacity(functions.len());
    for f in functions {
        if let Some(last) = merged.last_mut().filter(|last| last.entry == f.entry) {
            if last.label != f.label {
                last.label.push_str(" + ");
                last.label.push_str(&f.label);
            }
        } else {
            merged.push(f);
        }
    }
    let leaked = Box::into_raw(Box::new(InstalledSites { ranges, functions: merged }));
    INSTALLED_SITES.store(leaked, Ordering::Release);
}

fn format_place_rva(m: Memory, at: usize) -> String {
    if m.base != 0 && at >= m.base {
        format!("{:#x}", at - m.base)
    } else {
        format!("{at:#x}")
    }
}

/// Annotates a crash stack address using the installed dependency points,
/// observer stubs, jump stubs, and MinHook trampolines. Lock-free and safe to
/// call during crash handling.
pub(crate) fn annotate(address: usize, function_entry: Option<usize>) -> Option<String> {
    let ptr = INSTALLED_SITES.load(Ordering::Acquire);
    if ptr.is_null() {
        return None;
    }
    let sites = unsafe { &*ptr };
    let pos = sites.ranges.partition_point(|r| r.start <= address);
    if let Some(i) = pos.checked_sub(1) {
        let r = &sites.ranges[i];
        if address < r.end {
            return Some(r.label.clone());
        }
    }
    if let Some(entry) = function_entry {
        if let Ok(i) = sites.functions.binary_search_by_key(&entry, |f| f.entry) {
            return Some(sites.functions[i].label.clone());
        }
    }
    None
}

struct ObserveGroup {
    at: usize,
    argc: u32,
    first_desc: String,
    entries: Vec<ObservedEntry>,
}

fn apply(m: Memory, points: &[Point], addresses: &[usize], undo: &mut Undo) -> Result<(Vec<InstalledRange>, Vec<InstalledFunction>)> {
    let mut observe_groups: Vec<ObserveGroup> = Vec::new();
    let mut observe_index: HashMap<usize, usize> = HashMap::new();
    let mut ranges = Vec::new();
    let mut functions = Vec::new();

    for (point, &at) in points.iter().zip(addresses) {
        if let Some(slot) = point.record {
            slot.store(at, Ordering::Release);
        }
        let made = |r: Result<()>| r.map_err(|e| format!("{}: {e}", describe(point)));
        match &point.action {
            Action::Keep | Action::Write(_) | Action::Redirect { .. } => continue,
            Action::Observe { argc, before, after } => {
                let entry = ObservedEntry { what: point.what, before: *before, after: *after };
                if let Some(&idx) = observe_index.get(&at) {
                    let group = &mut observe_groups[idx];
                    group.argc = group.argc.max(*argc);
                    group.entries.push(entry);
                } else {
                    observe_index.insert(at, observe_groups.len());
                    observe_groups.push(ObserveGroup { at, argc: *argc, first_desc: describe(point), entries: vec![entry] });
                }
                continue;
            }
            Action::Replace { with, original } => {
                let trampoline = hooks::create(at, *with).map_err(|e| format!("{}: {e}", describe(point)))?;
                original.store(trampoline, Ordering::Release);
                let place = format_place_rva(m, at);
                ranges.push(InstalledRange { start: at, end: at + HOOK_LEN, label: format!("replaced: {}", point.what) });
                ranges.push(InstalledRange { start: trampoline, end: trampoline + TRAMPOLINE_LEN, label: format!("trampoline for {} at {place}", point.what) });
                functions.push(InstalledFunction { entry: at, label: format!("in replaced: {}", point.what) });
            }
            Action::Jump { stub, resume } => {
                made(hooks::create(at, *stub).map(|_| ()))?;
                for r in *resume {
                    r.address.store(m.base + r.rva, Ordering::Release);
                }
                let len = point.bytes.split_whitespace().count();
                let place = format_place_rva(m, at);
                ranges.push(InstalledRange { start: at, end: at + len, label: format!("jump: {}", point.what) });
                ranges.push(InstalledRange {
                    start: *stub,
                    end: stub.saturating_add(JUMP_STUB_LEN),
                    label: format!("jump stub for {} at {place}", point.what),
                });
            }
        }
        undo.hooks.push(at);
    }

    for group in observe_groups {
        let hook = hooks::observe_many(group.at, group.argc, m, &group.entries).map_err(|e| format!("{}: {e}", group.first_desc))?;
        undo.hooks.push(group.at);
        let names = group.entries.iter().map(|e| e.what).collect::<Vec<_>>().join(" + ");
        let place = format_place_rva(m, group.at);
        ranges.push(InstalledRange { start: group.at, end: group.at + HOOK_LEN, label: format!("observed: {names}") });
        ranges.push(InstalledRange { start: hook.thunk, end: hook.thunk + hooks::OBSERVER_STUB_LEN, label: format!("observer stub for {names} at {place}") });
        ranges.push(InstalledRange { start: hook.original, end: hook.original + TRAMPOLINE_LEN, label: format!("trampoline for {names} at {place}") });
        functions.push(InstalledFunction { entry: group.at, label: format!("in observed: {names}") });
    }

    for (point, &at) in points.iter().zip(addresses) {
        if let Action::Write(bytes) = point.action {
            let replacement = hex(bytes)?;
            let original = m.bytes(at, replacement.len())?;
            write_code(m, at, &replacement).map_err(|e| format!("{}: {e}", describe(point)))?;
            undo.writes.push((at, original));
            ranges.push(InstalledRange { start: at, end: at + replacement.len(), label: format!("written: {}", point.what) });
        }
        if let Action::Redirect { with, original } = point.action {
            let held = m.bytes(at, 8)?;
            let target_fn = u64::from_le_bytes(held.as_slice().try_into().map_err(|_| "a method's slot is 8 bytes".to_string())?) as usize;
            original.store(target_fn, Ordering::Release);
            // An import's slot is in read-only data.
            m.write_read_only(at, &(with as u64).to_le_bytes()).map_err(|e| format!("{}: {e}", describe(point)))?;
            undo.writes.push((at, held));
            functions.push(InstalledFunction { entry: target_fn, label: format!("in redirected: {}", point.what) });
        }
    }
    #[cfg(test)]
    if FAIL_BEFORE_ENABLE.load(Ordering::SeqCst) {
        return Err("injected failure".into());
    }
    hooks::enable(&undo.hooks)?;
    Ok((ranges, functions))
}

/// How many jump stubs [`JUMP_STUBS`] can name.
const JUMP_STUBS_KEPT: usize = 256;

/// The jump stubs installed, each with the place in the game that jumps to
/// it, for a profiler outside the process: a stub has no unwind data, and
/// was jumped into rather than called, so that the stack above it is
/// walked from the place in the game function that jumped to it
/// (`cargo xtask profile`). `count` entries are filled, each the stub's
/// address and the place's.
#[repr(C)]
pub struct JumpStubs {
    count: AtomicUsize,
    stubs: [[AtomicUsize; 2]; JUMP_STUBS_KEPT],
}

#[unsafe(export_name = "eu4h_jump_stubs")]
pub static JUMP_STUBS: JumpStubs = JumpStubs { count: AtomicUsize::new(0), stubs: [const { [const { AtomicUsize::new(0) }; 2] }; JUMP_STUBS_KEPT] };

/// Names the jump stubs of `points`, installed at `addresses`, in
/// [`JUMP_STUBS`], sorted by stub address so [`jump_stub_index`] and the
/// sampler can binary-search them.
fn name_jump_stubs(points: &[Point], addresses: &[usize]) {
    let mut pairs: Vec<(usize, usize)> = points
        .iter()
        .zip(addresses)
        .filter_map(|(point, &at)| match point.action {
            Action::Jump { stub, .. } => Some((stub, at)),
            _ => None,
        })
        .collect();
    pairs.sort_unstable_by_key(|&(stub, _)| stub);
    if pairs.len() > JUMP_STUBS_KEPT {
        static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        crate::base::broken_invariant(
            &REPORTED,
            format_args!("points: {} jump stubs exceed JUMP_STUBS_KEPT ({JUMP_STUBS_KEPT}); truncating unwind table", pairs.len()),
        );
        pairs.truncate(JUMP_STUBS_KEPT);
    }
    JUMP_STUBS.count.store(0, Ordering::Release);
    for (i, &(stub, at)) in pairs.iter().enumerate() {
        JUMP_STUBS.stubs[i][0].store(stub, Ordering::Relaxed);
        JUMP_STUBS.stubs[i][1].store(at, Ordering::Relaxed);
    }
    JUMP_STUBS.count.store(pairs.len(), Ordering::Release);
    super::stub::clear_unwind_cache();
}

/// Returns the 1-based entry index in [`JUMP_STUBS`] whose stub contains
/// `return_address`, for `eu4h_call_rust`'s machine-frame unwind lookup.
pub(crate) fn jump_stub_index(return_address: usize) -> Option<u32> {
    const STUB_SIZE: usize = 0x400;
    let count = JUMP_STUBS.count.load(Ordering::Acquire).min(JUMP_STUBS_KEPT);
    let i = (0..count).collect::<Vec<_>>();
    let pos = i.partition_point(|&idx| JUMP_STUBS.stubs[idx][0].load(Ordering::Relaxed) <= return_address).checked_sub(1)?;
    let stub = JUMP_STUBS.stubs[pos][0].load(Ordering::Relaxed);
    (return_address.saturating_sub(stub) < STUB_SIZE).then_some((pos + 1) as u32)
}

/// Checks every point, then hooks and writes all of them and enables the
/// hooks. If anything fails, nothing stays changed and the error says why.
pub fn install(m: Memory, points: &[Point]) -> Result<Installed> {
    let addresses = check(m, points, &Lookup { export: &game_export, module: &game_module })?;
    let mut undo = Undo::default();
    match apply(m, points, &addresses, &mut undo) {
        Ok((ranges, functions)) => {
            name_jump_stubs(points, &addresses);
            publish_sites(ranges, functions);
            Ok(Installed { checked: points.len(), hooks: undo.hooks.len(), writes: undo.writes.len() })
        }
        Err(e) => {
            undo.run(m);
            Err(e)
        }
    }
}

/// Skips a Rust comment (`//`, nested `/* ... */`), string literal (`"..."`,
/// `b"..."`, `c"..."`), raw string (`r#"..."#`, `br#"..."#`, `cr#"..."#`), or
/// char/byte literal (`'x'`, `'\''`, `b'"'`) starting at `b[i]`.
/// Returns `Some((next_index, is_comment))`.
#[cfg(test)]
fn skip_rust_non_code(b: &[u8], i: usize) -> Option<(usize, bool)> {
    fn is_ident_byte(c: u8) -> bool {
        c.is_ascii_alphanumeric() || c == b'_'
    }

    let n = b.len();
    if i + 1 < n && b[i] == b'/' && b[i + 1] == b'/' {
        let mut j = i + 2;
        while j < n && b[j] != b'\n' {
            j += 1;
        }
        return Some((j, true));
    }
    if i + 1 < n && b[i] == b'/' && b[i + 1] == b'*' {
        let mut j = i + 2;
        let mut depth = 1usize;
        while j + 1 < n && depth > 0 {
            if b[j] == b'/' && b[j + 1] == b'*' {
                depth += 1;
                j += 2;
            } else if b[j] == b'*' && b[j + 1] == b'/' {
                depth -= 1;
                j += 2;
            } else {
                j += 1;
            }
        }
        return Some((j, true));
    }
    // Raw strings: `r"..."`, `r#"..."#`, `br"..."`, `br#"..."#`, `cr"..."`, `cr#"..."#`.
    let raw_r = if b[i] == b'r' && (i == 0 || !is_ident_byte(b[i - 1])) {
        Some(i)
    } else if (b[i] == b'b' || b[i] == b'c') && i + 1 < n && b[i + 1] == b'r' && (i == 0 || !is_ident_byte(b[i - 1])) {
        Some(i + 1)
    } else {
        None
    };
    if let Some(r_pos) = raw_r {
        let mut j = r_pos + 1;
        let mut hashes = 0usize;
        while j < n && b[j] == b'#' {
            hashes += 1;
            j += 1;
        }
        if j < n && b[j] == b'"' {
            j += 1;
            while j < n {
                if b[j] == b'"' {
                    let mut k = 0usize;
                    while k < hashes && j + 1 + k < n && b[j + 1 + k] == b'#' {
                        k += 1;
                    }
                    if k == hashes {
                        return Some((j + 1 + hashes, false));
                    }
                }
                j += 1;
            }
            return Some((n, false));
        }
    }
    // Byte / C / normal strings: `b"..."`, `c"..."`, `"..."`.
    let quote_pos = if b[i] == b'"' {
        Some(i)
    } else if (b[i] == b'b' || b[i] == b'c') && i + 1 < n && b[i + 1] == b'"' && (i == 0 || !is_ident_byte(b[i - 1])) {
        Some(i + 1)
    } else {
        None
    };
    if let Some(q) = quote_pos {
        let mut j = q + 1;
        while j < n {
            if b[j] == b'\\' {
                j = (j + 2).min(n);
                continue;
            }
            if b[j] == b'"' {
                return Some((j + 1, false));
            }
            j += 1;
        }
        return Some((n, false));
    }
    // Byte / normal char literals: `b'x'`, `'x'`, `'\''`, `'\u{...}'`, skipping lifetimes `'a`.
    let tick_pos = if b[i] == b'\'' {
        Some(i)
    } else if b[i] == b'b' && i + 1 < n && b[i + 1] == b'\'' && (i == 0 || !is_ident_byte(b[i - 1])) {
        Some(i + 1)
    } else {
        None
    };
    if let Some(t) = tick_pos {
        if t + 2 < n && b[t + 1] == b'\\' {
            // Skip `\` and the escaped byte itself (critical for `'\''` / `b'\''`),
            // then scan to the closing `'`.
            let mut j = t + 3;
            while j < n && b[j] != b'\'' && b[j] != b'\n' {
                j += 1;
            }
            if j < n && b[j] == b'\'' {
                return Some((j + 1, false));
            }
        } else if t + 2 < n && b[t + 2] == b'\'' {
            return Some((t + 3, false));
        }
    }
    None
}

/// Strips `#[cfg(test)]` (and `#[cfg(all(test, ...))]`) attributes and the
/// single item/field/variant/statement each governs, handling comments, strings,
/// raw strings, byte/char literals, comma-terminated items, and multi-brace
/// `const`/`static` items.
#[cfg(test)]
pub(crate) fn strip_cfg_test_items(src: &str) -> String {
    fn cfg_test_attr_end(b: &[u8], i: usize) -> Option<usize> {
        let n = b.len();
        if i + 2 >= n || b[i] != b'#' || b[i + 1] != b'[' {
            return None;
        }
        let mut j = i + 2;
        let mut br = 1usize;
        while j < n && br > 0 {
            if let Some((next, _)) = skip_rust_non_code(b, j) {
                j = next;
                continue;
            }
            if b[j] == b'[' {
                br += 1;
            } else if b[j] == b']' {
                br -= 1;
            }
            j += 1;
        }
        if br != 0 {
            return None;
        }
        let inner: String = std::str::from_utf8(&b[i + 2..j - 1]).ok()?.chars().filter(|c| !c.is_whitespace()).collect();
        if inner == "cfg(test)" || inner.starts_with("cfg(all(test,") {
            Some(j)
        } else {
            None
        }
    }

    fn item_requires_semicolon(b: &[u8], mut i: usize) -> bool {
        let n = b.len();
        let read_word = |pos: &mut usize| -> Option<&[u8]> {
            while *pos < n {
                if b[*pos].is_ascii_whitespace() {
                    *pos += 1;
                } else if let Some((next, true)) = skip_rust_non_code(b, *pos) {
                    *pos = next;
                } else {
                    break;
                }
            }
            let start = *pos;
            while *pos < n && (b[*pos].is_ascii_alphanumeric() || b[*pos] == b'_') {
                *pos += 1;
            }
            (*pos > start).then_some(&b[start..*pos])
        };
        let Some(mut word) = read_word(&mut i) else { return false };
        if word == b"pub" {
            while i < n && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < n && b[i] == b'(' {
                let mut p = 1usize;
                i += 1;
                while i < n && p > 0 {
                    if b[i] == b'(' {
                        p += 1;
                    } else if b[i] == b')' {
                        p -= 1;
                    }
                    i += 1;
                }
            }
            let Some(next) = read_word(&mut i) else { return false };
            word = next;
        }
        matches!(word, b"const" | b"static" | b"let" | b"use" | b"type")
    }

    let b = src.as_bytes();
    let n = b.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        if let Some((next, _)) = skip_rust_non_code(b, i) {
            out.extend_from_slice(&b[i..next]);
            i = next;
            continue;
        }
        if let Some(after_cfg) = cfg_test_attr_end(b, i) {
            i = after_cfg;
            // Skip whitespace, comments (including `///` doc comments), and stacked attributes.
            loop {
                while i < n && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                if let Some((next, true)) = skip_rust_non_code(b, i) {
                    i = next;
                    continue;
                }
                if i + 1 < n && b[i] == b'#' && b[i + 1] == b'[' {
                    let mut br = 0usize;
                    while i < n {
                        if let Some((next, _)) = skip_rust_non_code(b, i) {
                            i = next;
                            continue;
                        }
                        if b[i] == b'[' {
                            br += 1;
                        } else if b[i] == b']' {
                            br -= 1;
                            if br == 0 {
                                i += 1;
                                break;
                            }
                        }
                        i += 1;
                    }
                    continue;
                }
                break;
            }
            let needs_semi = item_requires_semicolon(b, i);
            let mut brace = 0usize;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut saw_brace = false;
            while i < n {
                if let Some((next, _)) = skip_rust_non_code(b, i) {
                    i = next;
                    continue;
                }
                match b[i] {
                    b'{' => {
                        saw_brace = true;
                        brace += 1;
                        i += 1;
                    }
                    b'}' => {
                        if brace == 0 && paren == 0 && bracket == 0 {
                            // Unmatched closing brace belongs to an enclosing enum/struct/match.
                            break;
                        }
                        i += 1;
                        brace = brace.saturating_sub(1);
                        if !needs_semi && saw_brace && brace == 0 && paren == 0 && bracket == 0 {
                            // Consume an optional trailing comma (e.g. `match` arm or struct variant).
                            let mut k = i;
                            while k < n && b[k].is_ascii_whitespace() {
                                k += 1;
                            }
                            if k < n && b[k] == b',' {
                                i = k + 1;
                            }
                            break;
                        }
                    }
                    b'(' => {
                        paren += 1;
                        i += 1;
                    }
                    b')' => {
                        if brace == 0 && paren == 0 && bracket == 0 {
                            break;
                        }
                        paren = paren.saturating_sub(1);
                        i += 1;
                    }
                    b'[' => {
                        bracket += 1;
                        i += 1;
                    }
                    b']' => {
                        if brace == 0 && paren == 0 && bracket == 0 {
                            break;
                        }
                        bracket = bracket.saturating_sub(1);
                        i += 1;
                    }
                    b';' if brace == 0 && paren == 0 && bracket == 0 && (needs_semi || !saw_brace) => {
                        i += 1;
                        break;
                    }
                    b',' if !needs_semi && !saw_brace && brace == 0 && paren == 0 && bracket == 0 => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            out.push(b'\n');
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Strips `#[cfg(test)]` items and all comments while preserving string/char
/// literals intact (using [`skip_rust_non_code`]).
#[cfg(test)]
pub(crate) fn strip_comments_and_cfg_test(src: &str) -> String {
    let prod = strip_cfg_test_items(src);
    let b = prod.as_bytes();
    let n = b.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        if let Some((next, is_comment)) = skip_rust_non_code(b, i) {
            if is_comment {
                for &ch in &b[i..next] {
                    out.push(if ch == b'\n' { b'\n' } else { b' ' });
                }
            } else {
                out.extend_from_slice(&b[i..next]);
            }
            i = next;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Strips `#[cfg(test)]` items and replaces comments AND the interiors of
/// string/char literals with spaces (preserving quotes and newlines), so naive
/// delimiter scans (`{`, `}`, `(`, `)`) and identifier searches never match
/// inside comments or literal text.
#[cfg(test)]
pub(crate) fn blank_non_code_after_cfg_test(src: &str) -> String {
    let prod = strip_cfg_test_items(src);
    let b = prod.as_bytes();
    let n = b.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        if let Some((next, is_comment)) = skip_rust_non_code(b, i) {
            if is_comment {
                for &ch in &b[i..next] {
                    out.push(if ch == b'\n' { b'\n' } else { b' ' });
                }
            } else {
                // Keep outer quotes / literal boundary while blanking interior bytes.
                out.push(b[i]);
                for &ch in &b[i + 1..next.saturating_sub(1)] {
                    out.push(if ch == b'\n' { b'\n' } else { b' ' });
                }
                if next > i + 1 {
                    out.push(b[next - 1]);
                }
            }
            i = next;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::hooks::Call;
    use super::*;
    use std::sync::Mutex;
    use windows_sys::Win32::System::Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE};

    /// MinHook's state is process-wide.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// Code in a fresh page, as a stand-in for the game image.
    fn code(bytes: &str, protection: u32) -> Memory {
        let bytes = hex(bytes).unwrap();
        let base = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, protection) } as usize;
        assert_ne!(base, 0);
        let m = Memory { base };
        write_code(m, base, &bytes).unwrap();
        m
    }

    fn call(m: Memory, arg: usize) -> usize {
        let f: extern "C" fn(usize) -> usize = unsafe { std::mem::transmute(m.base) };
        f(arg)
    }

    /// mov rax, rcx; add rax, 1; add rax, 2; add rax, 4; ret
    const ADDER: &str = "48 89 c8 48 83 c0 01 48 83 c0 02 48 83 c0 04 c3";

    resume!(RESUME_AT: RESUME = 15);

    /// Does `add rax, 100` instead of the two additions it replaces.
    #[unsafe(naked)]
    extern "C" fn add_hundred() {
        std::arch::naked_asm!("add rax, 100", "jmp qword ptr [rip + {resume}]", resume = sym RESUME);
    }

    /// Points at absolute addresses, for code spread over several pages.
    const ANYWHERE: Memory = Memory { base: 0 };

    #[test]
    fn jump_runs_the_stub_and_resumes() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let m = code(ADDER, PAGE_EXECUTE_READWRITE);
        assert_eq!(call(m, 10), 17);
        let point = Point::jump(7usize, "48 83 c0 02 48 83 c0 04", "two additions", add_hundred as *const () as usize, &RESUME_AT);
        assert_eq!(install(m, &[point]).unwrap(), Installed { checked: 1, hooks: 1, writes: 0 });
        assert_eq!(call(m, 10), 111);
    }

    static SEEN: AtomicUsize = AtomicUsize::new(0);
    fn remember(call: &mut Call) {
        SEEN.store(call.arg(0), Ordering::SeqCst);
    }

    type Adder = extern "C" fn(usize) -> usize;
    static ORIGINAL: Function<Adder> = Function::new();
    extern "C" fn doubled(x: usize) -> usize {
        ORIGINAL.get()(x) * 2
    }

    static RECORDED: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn observe_replace_write_and_record_apply_together() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let observed = code(ADDER, PAGE_EXECUTE_READWRITE);
        let replaced = code(ADDER, PAGE_EXECUTE_READWRITE);
        // mov eax, 1; ret
        let written = code("b8 01 00 00 00 c3", PAGE_EXECUTE_READWRITE);
        let points = [
            Point::observe(observed.base, "48 89 c8 48 83 c0 01", "observed", 1, Some(remember), None),
            Point::replace(replaced.base, "48 89 c8 48 83 c0 01", "replaced", doubled as Adder, &ORIGINAL),
            Point::write(written.base, "b8 01 00 00 00", "written", "b8 02 00 00 00"),
            Point::keep(observed.base + 15, "c3", "return").recorded(&RECORDED),
        ];
        assert_eq!(install(ANYWHERE, &points).unwrap(), Installed { checked: 4, hooks: 2, writes: 1 });
        assert_eq!(call(observed, 5), 12);
        assert_eq!(SEEN.load(Ordering::SeqCst), 5);
        assert_eq!(call(replaced, 5), 24);
        assert_eq!(call(written, 0), 2);
        assert_eq!(RECORDED.load(Ordering::SeqCst), observed.base + 15);
    }

    static OBSERVED: AtomicUsize = AtomicUsize::new(0);
    static ELSEWHERE: AtomicUsize = AtomicUsize::new(0);
    /// Counts a call of a function given its own address.
    fn counts(call: &mut Call) {
        let counter = if call.observed() == Some(call.arg(0)) { &OBSERVED } else { &ELSEWHERE };
        counter.fetch_add(1, Ordering::SeqCst);
    }

    /// There is no limit on how many functions are observed, and each
    /// observer knows its own.
    #[test]
    fn any_number_of_functions_can_be_observed() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        const FUNCTIONS: usize = 600;
        let pages: Vec<Memory> = (0..FUNCTIONS.div_ceil(256)).map(|_| code(&[ADDER; 256].join(" "), PAGE_EXECUTE_READWRITE)).collect();
        let functions: Vec<usize> = (0..FUNCTIONS).map(|i| pages[i / 256].base + 16 * (i % 256)).collect();
        let points: Vec<Point> = functions.iter().map(|&f| Point::observe(f, "48 89 c8 48 83 c0 01", "counted", 1, Some(counts), None)).collect();
        assert_eq!(install(ANYWHERE, &points).unwrap(), Installed { checked: FUNCTIONS, hooks: FUNCTIONS, writes: 0 });
        for &f in &functions {
            assert_eq!(call(Memory { base: f }, f), f + 7);
        }
        assert_eq!((OBSERVED.load(Ordering::SeqCst), ELSEWHERE.load(Ordering::SeqCst)), (FUNCTIONS, 0));
    }

    static FIRST_AND_LAST: Mutex<Option<(usize, usize)>> = Mutex::new(None);
    static RESULT_AND_CALLER: Mutex<Option<(Option<usize>, usize)>> = Mutex::new(None);
    fn sees_twelve(call: &mut Call) {
        *FIRST_AND_LAST.lock().unwrap() = Some((call.arg(0), call.arg(11)));
        call.set_arg(11, call.arg(11) + 1000);
    }
    fn sees_the_result(call: &mut Call) {
        *RESULT_AND_CALLER.lock().unwrap() = Some((call.result(), call.caller()));
    }

    /// An observer is given the arguments passed on the stack as well as in
    /// registers, and its change reaches the original.
    #[test]
    fn an_observer_forwards_twelve_arguments() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        // mov rax, [rsp + 0x60]; add rax, [rsp + 0x28]; ret: the twelfth argument and the fifth.
        let m = code("48 8b 44 24 60 48 03 44 24 28 c3", PAGE_EXECUTE_READWRITE);
        let point = Point::observe(0usize, "48 8b 44 24 60", "twelve", 12, Some(sees_twelve), Some(sees_the_result));
        install(m, &[point]).unwrap();
        let args: Vec<usize> = (1..=12).map(|i| i * 10).collect();
        assert_eq!(m.call(m.base, &args).unwrap(), 50 + 1120);
        assert_eq!(*FIRST_AND_LAST.lock().unwrap(), Some((10, 120)));
        let (result, caller) = RESULT_AND_CALLER.lock().unwrap().unwrap();
        assert_eq!(result, Some(1170));
        assert_ne!(caller, 0);
    }

    /// A caller that knows the function it calls leaves r10 and r11 alone,
    /// as the game's code compiled as a whole may, finds them as they were.
    #[test]
    fn an_observer_leaves_the_caller_s_registers() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let m = code(ADDER, PAGE_EXECUTE_READWRITE);
        // mov r10, 0x1111; mov r11, 0x2222; sub rsp, 0x28; mov rax, <the adder>; call rax;
        // add rsp, 0x28; lea rax, [r10 + r11]; ret
        let mut caller = hex("49 c7 c2 11 11 00 00 49 c7 c3 22 22 00 00 48 83 ec 28 48 b8").unwrap();
        caller.extend(m.base.to_le_bytes());
        caller.extend(hex("ff d0 48 83 c4 28 4b 8d 04 1a c3").unwrap());
        write_code(m, m.base + 0x20, &caller).unwrap();
        let point = Point::observe(0usize, "48 89 c8 48 83 c0 01", "adder", 1, Some(remember), Some(remember));
        install(m, &[point]).unwrap();
        assert_eq!(call(Memory { base: m.base + 0x20 }, 6), 0x3333);
        assert_eq!(SEEN.load(Ordering::SeqCst), 6);
    }

    static FAULTED: AtomicUsize = AtomicUsize::new(0);
    fn sees_the_fault(call: &mut Call) {
        FAULTED.store(usize::from(call.faulted()) + 1, Ordering::SeqCst);
    }

    /// A fault in the original passes through the observer, which sees it,
    /// to the code that called it.
    #[test]
    fn a_fault_passes_through_an_observer() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        // mov rax, [rcx]; nop; nop; ret
        let m = code("48 8b 01 90 90 c3", PAGE_EXECUTE_READWRITE);
        let point = Point::observe(0usize, "48 8b 01 90 90", "faulting", 1, None, Some(sees_the_fault));
        install(m, &[point]).unwrap();
        let value = 41usize;
        assert_eq!(m.call(m.base, &[&value as *const usize as usize]).unwrap(), 41);
        assert_eq!(FAULTED.load(Ordering::SeqCst), 1);
        let err = m.call(m.base, &[8]).unwrap_err();
        assert!(err.contains("faulted: 0xc0000005"), "{err}");
        assert_eq!(FAULTED.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn mismatch_changes_nothing_and_names_every_point() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let m = code(ADDER, PAGE_EXECUTE_READWRITE);
        let points = [
            Point::observe(0usize, "48 89 c8 48 83 c0 01", "fine", 1, Some(remember), None),
            Point::keep(3usize, "48 83 c0 09", "first wrong"),
            Point::keep(7usize, "90 90", "second wrong"),
        ];
        let err = install(m, &points).unwrap_err();
        assert!(err.starts_with("2 of 3 dependency points do not match"), "{err}");
        assert!(err.contains("first wrong at 0x3: expected 48 83 c0 09, found 48 83 c0 01"), "{err}");
        assert!(err.contains("second wrong at 0x7"), "{err}");
        assert_eq!(m.bytes(m.base, 16).unwrap(), hex(ADDER).unwrap());
    }

    #[test]
    fn overlapping_changes_are_refused() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let m = code(ADDER, PAGE_EXECUTE_READWRITE);
        let points = [Point::write(3usize, "48 83 c0 01", "one", "90 90 90 90"), Point::observe(0usize, "48 89 c8 48 83 c0 01", "two", 1, None, None)];
        let err = install(m, &points).unwrap_err();
        assert!(err.contains("change the same bytes"), "{err}");
        assert_eq!(m.bytes(m.base, 16).unwrap(), hex(ADDER).unwrap());
    }

    #[test]
    fn a_failed_hook_undoes_the_ones_before_it() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let good = code(ADDER, PAGE_EXECUTE_READWRITE);
        let data = code(ADDER, PAGE_READWRITE);
        let points = [
            Point::replace(good.base, "48 89 c8 48 83 c0 01", "good", doubled as Adder, &ORIGINAL),
            Point::replace(data.base, "48 89 c8 48 83 c0 01", "not code", doubled as Adder, &ORIGINAL),
        ];
        let err = install(ANYWHERE, &points).unwrap_err();
        assert!(err.contains("not code"), "{err}");
        assert_eq!(good.bytes(good.base, 16).unwrap(), hex(ADDER).unwrap());
        assert_eq!(call(good, 10), 17);
        // The target was released, so it can be hooked again.
        assert!(install(ANYWHERE, &points[..1]).is_ok());
        assert_eq!(call(good, 10), 34);
    }

    /// How every point is written, without the game: its bytes parse, a
    /// replacement keeps their length, a hook has room, and no two points
    /// change the same bytes.
    #[test]
    fn every_point_is_well_formed() {
        let points = crate::app::this_build::declared();
        let problems: Vec<String> = points.iter().flat_map(malformed).collect();
        assert!(problems.is_empty(), "{problems:#?}");
        // Exports are far from the image and from each other.
        let addresses: Vec<usize> = points
            .iter()
            .enumerate()
            .map(|(i, p)| match p.place {
                Place::Rva(rva) => rva,
                Place::Export(_) => 0x1_0000_0000 + 0x1000 * i,
                // Another module lies far from the image and from exports.
                Place::In(_, rva) => 0x10_0000_0000 + rva,
            })
            .collect();
        disjoint(&points, &addresses).unwrap();
    }

    /// A jump stub continues where a point checks the code: inside one's
    /// bytes, or right after them, where the jump's own bytes end.
    #[test]
    fn every_jump_resumes_at_code_a_point_checks() {
        let points = crate::app::this_build::declared();
        let checked: Vec<(usize, usize)> = points
            .iter()
            .filter(|p| p.method.is_none())
            .filter_map(|p| match p.place {
                Place::Rva(rva) => Some((rva, rva + p.bytes.split_whitespace().count())),
                Place::Export(_) | Place::In(..) => None,
            })
            .collect();
        let mut loose = Vec::new();
        for point in &points {
            if let Action::Jump { resume, .. } = point.action {
                for r in resume.iter().filter(|r| !checked.iter().any(|&(start, end)| (start..=end).contains(&r.rva))) {
                    loose.push(format!("{} resumes at {:#x}, which no point checks", describe(point), r.rva));
                }
            }
        }
        assert!(loose.is_empty(), "{loose:#?}");
    }

    /// Every point carries in its own bytes, decoded where they lie, the
    /// numbers it says it uses: a named field or global and the instruction
    /// kept for it cannot drift apart.
    #[test]
    fn every_point_uses_what_it_names() {
        let mut wrong = Vec::new();
        for point in crate::app::this_build::declared().iter().filter(|p| !p.uses.is_empty()) {
            let Place::Rva(rva) = point.place else { continue };
            let code = eu4_harmony_analysis::instructions(&hex(point.bytes).unwrap(), rva);
            let carried: Vec<u64> = code.iter().flat_map(eu4_harmony_analysis::values).collect();
            for &value in point.uses {
                if !carried.contains(&(value as u64)) {
                    wrong.push(format!("{} does not use {value:#x}", describe(point)));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The least RVA a constant counts as an address from: above every
    /// field's offset (the largest, 0x32604, is the interface's), below the
    /// game's code.
    const IMAGE: usize = 1 << 18;

    /// The game addresses a source file names: the constants of at least
    /// `IMAGE`, and the places its points are given, as a number or as one
    /// of its constants.
    fn addresses_named(text: &str) -> std::collections::BTreeSet<usize> {
        let hex = |token: &str| token.strip_prefix("0x").and_then(|digits| usize::from_str_radix(&digits.replace('_', ""), 16).ok());
        let mut constants = std::collections::HashMap::new();
        let mut named = std::collections::BTreeSet::new();
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with("//")) {
            // A game function, wherever it is declared: its RVA.
            for (at, _) in line.match_indices("GameFunction::at(") {
                let value = line[at + "GameFunction::at(".len()..].split(')').next().and_then(hex);
                if let Some(value) = value {
                    named.insert(value);
                    if let Some((name, _)) = line.split_once("const ").and_then(|(_, rest)| rest.split_once(": GameFunction<")) {
                        constants.insert(name.to_string(), value);
                    }
                }
            }
            let Some((_, rest)) = line.split_once("const ") else { continue };
            // An array of them: each of its numbers.
            if let Some((_, values)) = rest.split_once("] = [").filter(|(kind, _)| kind.contains(": [usize; ")) {
                named.extend(values.trim_end_matches("];").split(',').filter_map(|v| hex(v.trim())).filter(|&v| v >= IMAGE));
                continue;
            }
            let Some((name, value)) = rest.split_once(": usize = ") else { continue };
            if let Some(value) = hex(value.trim_end_matches(';')) {
                constants.insert(name.to_string(), value);
                if value >= IMAGE {
                    named.insert(value);
                }
            }
        }
        let word = |text: &str| -> String { text.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect() };
        let number = |token: &str| {
            let token = token.trim_end_matches("usize");
            hex(token).or_else(|| token.parse().ok()).or_else(|| constants.get(token).copied())
        };
        for (i, _) in text.match_indices("Point::") {
            let Some(open) = text[i..].find('(') else { continue };
            let after = text[i + open + 1..].trim_start();
            let first = word(after);
            let Some(mut place) = number(&first) else { continue };
            // A place written as an offset from another: `NAME + 0x41`.
            let rest = after[first.len()..].trim_start();
            if let Some((sign, operand)) = rest.strip_prefix('+').map(|r| (1, r)).or_else(|| rest.strip_prefix('-').map(|r| (-1, r))) {
                if let Some(offset) = number(&word(operand)) {
                    place = if sign > 0 { place + offset } else { place - offset };
                }
            }
            named.insert(place);
        }
        named
    }

    /// Each function, global and place of the game's code is named in one
    /// file, which every part that relies on it reads it from: a second
    /// declaration of it is a second understanding of it, which a fix would
    /// not reach.
    #[test]
    fn every_game_address_is_named_in_one_file() {
        let (root, files) = sources();
        let mut by_address: std::collections::BTreeMap<usize, Vec<String>> = std::collections::BTreeMap::new();
        for file in &files {
            let name = file.strip_prefix(&root).unwrap().display().to_string();
            for address in addresses_named(&std::fs::read_to_string(file).unwrap()) {
                by_address.entry(address).or_default().push(name.clone());
            }
        }
        let twice: Vec<String> = by_address.iter().filter(|(_, files)| files.len() > 1).map(|(a, files)| format!("{a:#x}: {}", files.join(", "))).collect();
        assert!(twice.is_empty(), "{twice:#?}");
    }

    /// Every `Place::Rva` `Action::Keep` dependency point across the build is
    /// declared at most once (ADR framework-succeeds-or-fails-as-a-whole):
    /// shared RVAs belong in `native::objects::points()`, not re-declared by
    /// each consumer.
    #[test]
    fn every_rva_keep_point_is_declared_once() {
        let mut by_rva: std::collections::BTreeMap<usize, Vec<&'static str>> = std::collections::BTreeMap::new();
        for point in crate::app::this_build::declared() {
            if let (Place::Rva(rva), Action::Keep) = (point.place, point.action) {
                by_rva.entry(rva).or_default().push(point.what);
            }
        }
        let twice: Vec<String> = by_rva.iter().filter(|(_, whats)| whats.len() > 1).map(|(rva, whats)| format!("{rva:#x}: {}", whats.join(", "))).collect();
        assert!(twice.is_empty(), "duplicate Point::keep RVAs:\n{twice:#?}");
    }

    /// A field of the game's objects that more than one module reads is
    /// named in `objects`, and no other file names it again. A field is
    /// told by its name and its offset together: small offsets are shared
    /// by many unrelated objects, so only those of at least `0x100` count,
    /// where the same name at the same offset is the same field. The same
    /// field under two names is not found here.
    #[test]
    fn every_field_is_named_in_one_file() {
        const LEAST: usize = 0x100;
        let (root, files) = sources();
        let mut by_field: std::collections::BTreeMap<(String, usize), std::collections::BTreeSet<String>> = std::collections::BTreeMap::new();
        for file in &files {
            let name = file.strip_prefix(&root).unwrap().display().to_string();
            for line in std::fs::read_to_string(file).unwrap().lines().map(str::trim).filter(|l| !l.starts_with("//")) {
                let Some((field, value)) = line.split_once("const ").and_then(|(_, rest)| rest.split_once(": usize = 0x")) else { continue };
                let Ok(offset) = usize::from_str_radix(&value.trim_end_matches(';').replace('_', ""), 16) else { continue };
                if (LEAST..IMAGE).contains(&offset) {
                    by_field.entry((field.to_string(), offset)).or_default().insert(name.clone());
                }
            }
        }
        let twice: Vec<String> = by_field
            .iter()
            .filter(|(_, files)| files.len() > 1)
            .map(|((field, offset), files)| format!("{field} = {offset:#x}: {}", files.iter().cloned().collect::<Vec<_>>().join(", ")))
            .collect();
        assert!(twice.is_empty(), "{twice:#?}");
    }

    /// The core's source files, and the folder they are in.
    fn sources() -> (std::path::PathBuf, Vec<std::path::PathBuf>) {
        fn under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().map(std::result::Result::unwrap) {
                let path = entry.path();
                if path.is_dir() {
                    under(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        under(&root, &mut files);
        (root, files)
    }

    /// A game function is called through its [`GameFunction`], which says
    /// how many arguments it takes, never at its address: what is called at
    /// an address is a method or a pointer the game keeps.
    #[test]
    fn game_functions_are_called_through_their_handles() {
        let (root, files) = sources();
        let mut found = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            for (i, _) in text.match_indices(".call(") {
                let first = text[i + ".call(".len()..].split([',', ')']).next().unwrap_or("");
                if first.contains(".at(") {
                    found.push(format!("{}: {}", file.strip_prefix(&root).unwrap().display(), text[i..].lines().next().unwrap()));
                }
            }
        }
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn addresses_are_read_from_constants_and_points() {
        let text = "const FIELD: usize = 0x28c0;\nconst F: usize = 0x93d750;\n// const OLD: usize = 0x200000;\n\
                    const SITE: usize = 0x9a1f0;\nconst BOTH: [usize; 2] = [0x300000, 0x300010];\nPoint::keep(SITE, \"c3\", \"x\");\nPoint::keep(\n    0xcd1db1usize, \"c3\", \"y\");\nPoint::keep(FIELD + 1, \"c3\", \"z\");\n\
                    const CALLED: GameFunction<2> = GameFunction::at(0x500000);\nPoint::keep(CALLED, \"c3\", \"w\");\n\
                    const TABLE: [(usize, GameFunction<1>); 1] = [(0x10, GameFunction::at(0x600000))];";
        assert_eq!(addresses_named(text), [0x28c1, 0x9a1f0, 0x93d750, 0xcd1db1, 0x300000, 0x300010, 0x500000, 0x600000].into());
    }

    #[test]
    fn a_point_checks_its_bytes_what_they_use_and_a_method_its_function() {
        let points = [
            Point::keep(0x100usize, "48 89 c8 c3", "four bytes").uses(&[0x5000]),
            Point::keep(0x102usize, "c3 90 90 90 90", "overlapping"),
            Point::method(0x200, 8, 0x300, "method"),
            Point::keep(c"PHYSFS_init", "48 89 5c 24 08", "export"),
        ];
        let checked = Checked::of(&points);
        // The bytes of both, and the address right after the second's.
        assert!((0x100..=0x107).all(|rva| checked.contains(rva)));
        assert!(!checked.contains(0xff) && !checked.contains(0x108));
        assert!(checked.contains(0x5000) && !checked.contains(0x5001));
        // The vtable's slot and the function it holds.
        assert!(checked.contains(0x208) && checked.contains(0x300));
        assert!(!checked.contains(0x200) && !checked.contains(0x301));
    }

    #[test]
    #[should_panic(expected = "the framework used 0x100000000, which no dependency point checks")]
    fn an_address_no_point_checks_is_refused() {
        // Past the end of the game image.
        Memory { base: 0 }.at(0x1_0000_0000usize);
    }

    #[test]
    fn a_point_in_another_module_is_checked_there() {
        let image = code("90 90 90 90 90", PAGE_READWRITE);
        let other = code("b8 01 00 00 00", PAGE_READWRITE);
        let lookup = Lookup { export: &|_| Err("no exports".into()), module: &|_| Ok(other.base) };
        let there = check(image, &[Point::keep(Place::In(Module::Pops, 0), "b8 01 00 00 00", "there")], &lookup).unwrap();
        assert_eq!(there, [other.base]);
        let err = check(image, &[Point::keep(Place::In(Module::Pops, 0), "90 90 90 90 90", "here")], &lookup).unwrap_err();
        assert!(err.contains("here in pops_api.dll at 0x0"), "{err}");
    }

    #[test]
    fn a_method_is_checked_by_its_function_address() {
        let m = code(ADDER, PAGE_EXECUTE_READWRITE);
        // A vtable at RVA 0x100 whose method at 8 is the function at RVA 3.
        m.write(m.base + 0x108, &((m.base + 3) as u64).to_le_bytes()).unwrap();
        let lookup = Lookup { export: &|_| Err("no exports".into()), module: &|_| Err("no modules".into()) };
        assert_eq!(check(m, &[Point::method(0x100, 8, 3, "method")], &lookup).unwrap(), [m.base + 0x108]);
        let err = check(m, &[Point::method(0x100, 8, 5, "method")], &lookup).unwrap_err();
        assert!(err.contains("method at 0x108: expected the function at 0x5, found 0x3"), "{err}");
    }

    #[test]
    fn malformed_points_are_named() {
        let bad = [
            Point::keep(1usize, "48 8g", "not hex"),
            Point::keep(2usize, "488b", "run together"),
            Point::write(3usize, "90 90", "short replacement", "90"),
            Point::observe(4usize, "48 89 c8", "too short to hook", 1, None, None),
        ];
        let problems: Vec<String> = bad.iter().flat_map(malformed).collect();
        assert_eq!(problems.len(), 4, "{problems:#?}");
        for (problem, what) in problems.iter().zip(["not hex", "run together", "short replacement", "too short to hook"]) {
            assert!(problem.starts_with(what), "{problem}");
        }
    }

    /// Maps a module from disk the way the loader lays it out, without running
    /// it, and returns where.
    fn map_module(path: &std::path::Path) -> usize {
        let image = eu4_harmony_analysis::map_file(&std::fs::read(path).unwrap()).leak();
        eu4_harmony_analysis::relocate(image, image.as_ptr() as u64);
        image.as_ptr() as usize
    }

    /// The game's files, mapped: `eu4.exe` and the other modules points are
    /// in. Calls `with` with the image and what to look places up with.
    fn with_game(with: impl FnOnce(Memory, &Lookup)) {
        let dir = std::path::PathBuf::from(std::env::var("EU4_GAME_DIR").expect("set EU4_GAME_DIR"));
        let (m, exports) = map_game(&dir.join("eu4.exe"));
        let pops = map_module(&dir.join(Module::Pops.file()));
        let export = |name: &CStr| exports.get(name.to_str().unwrap()).map(|&rva| m.base + rva).ok_or_else(|| format!("no export {name:?}"));
        let module = |module: Module| match module {
            Module::Pops => Ok(pops),
        };
        with(m, &Lookup { export: &export, module: &module });
    }

    /// Maps `eu4.exe` from disk the way the loader lays it out, without running
    /// it, and returns it with its exports.
    fn map_game(path: &std::path::Path) -> (Memory, std::collections::HashMap<String, usize>) {
        let image = eu4_harmony_analysis::map_file(&std::fs::read(path).unwrap()).leak();
        eu4_harmony_analysis::relocate(image, image.as_ptr() as u64);
        let rd = |rva: usize| u32::from_le_bytes(image[rva..rva + 4].try_into().unwrap()) as usize;
        let export_dir = rd(rd(0x3c) + 24 + 112);
        let (names, ordinals, functions) = (rd(export_dir + 32), rd(export_dir + 36), rd(export_dir + 28));
        let mut exports = std::collections::HashMap::new();
        for i in 0..rd(export_dir + 24) {
            let name_rva = rd(names + 4 * i);
            let end = image[name_rva..].iter().position(|&b| b == 0).unwrap();
            let name = String::from_utf8_lossy(&image[name_rva..name_rva + end]).into_owned();
            let ordinal = u16::from_le_bytes(image[ordinals + 2 * i..ordinals + 2 * i + 2].try_into().unwrap()) as usize;
            exports.insert(name, rd(functions + 4 * ordinal));
        }
        (Memory { base: image.as_ptr() as usize }, exports)
    }

    /// Every dependency point against the installed game:
    /// `EU4_GAME_DIR=<install dir> cargo test -p eu4-harmony-core -- --ignored`
    #[test]
    #[ignore]
    fn every_point_matches_the_installed_game() {
        with_game(|m, lookup| {
            assert_eq!(crate::native::baseline::recognize(&m).unwrap(), "1.37.5");
            let points = crate::app::this_build::declared();
            let addresses = check(m, &points, lookup).unwrap();
            assert_eq!(addresses.len(), points.len());
        });
    }

    /// Every observe point forwards at least as many arguments as its function
    /// reads, by the function's code: same environment variable as above.
    #[test]
    #[ignore]
    fn observers_forward_every_argument_their_function_reads() {
        let mut found = None;
        with_game(|m, lookup| found = Some((m, check(m, &crate::app::this_build::declared(), lookup).unwrap())));
        let (m, addresses) = found.unwrap();
        let points = crate::app::this_build::declared();
        let image = unsafe { eu4_harmony_analysis::loaded(m.base) };
        let mut short = Vec::new();
        for (point, &at) in points.iter().zip(&addresses) {
            let (Place::Rva(_) | Place::Export(_), Action::Observe { argc, .. }) = (point.place, &point.action) else { continue };
            let argc = *argc;
            let rva = at - m.base;
            // Exports (PhysFS) live outside the game's code; their arity is
            // the library's documented one.
            let Some(range) = eu4_harmony_analysis::bounds(image, rva) else { continue };
            let needed = eu4_harmony_analysis::arguments(&image[range.clone()], rva);
            if needed > argc {
                short.push(format!("{} at {rva:#x}: forwards {argc}, reads {needed}", point.what));
            }
        }
        assert!(short.is_empty(), "{short:#?}");
        // The check sees stack arguments: the main text method takes eleven,
        // the button text method fifteen (forwarding fewer once crashed the game).
        // The map's markers' update reads its first argument only in the
        // body the compiler split from its prologue.
        for (rva, count) in [(0x15988e0, 11), (0x1596660, 15), (0x10a6d00, 4)] {
            let range = eu4_harmony_analysis::bounds(image, rva).unwrap();
            assert_eq!(eu4_harmony_analysis::arguments(&image[range], rva), count, "{rva:#x}");
        }
    }

    #[test]
    fn a_redirected_method_goes_to_its_entry_and_keeps_its_function() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
        // A vtable whose method at 8 is the function at `function`.
        let vtable = code("00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00", PAGE_READWRITE);
        let function = code(ADDER, PAGE_EXECUTE_READWRITE).base;
        vtable.write(vtable.base + 8, &(function as u64).to_le_bytes()).unwrap();
        let point = || [Point::method(vtable.base, 8, function, "method").redirected(0x1234, &ORIGINAL)];
        FAIL_BEFORE_ENABLE.store(true, Ordering::SeqCst);
        assert_eq!(install(ANYWHERE, &point()).unwrap_err(), "injected failure");
        FAIL_BEFORE_ENABLE.store(false, Ordering::SeqCst);
        assert_eq!(vtable.ptr(vtable.base + 8).unwrap(), function);
        install(ANYWHERE, &point()).unwrap();
        assert_eq!(vtable.ptr(vtable.base + 8).unwrap(), 0x1234);
        assert_eq!(ORIGINAL.load(Ordering::Acquire), function);
        let not_a_method = Point { action: Action::Redirect { with: 0x1234, original: &ORIGINAL }, ..Point::keep(vtable.base, "00", "not a method") };
        assert!(malformed(&not_a_method)[0].contains("only a method or an import is redirected"));
    }

    #[test]
    fn a_late_failure_restores_written_bytes() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let hooked = code(ADDER, PAGE_EXECUTE_READWRITE);
        let written = code("b8 01 00 00 00 c3", PAGE_EXECUTE_READWRITE);
        let points = [
            Point::observe(hooked.base, "48 89 c8 48 83 c0 01", "hooked", 1, Some(remember), None),
            Point::write(written.base, "b8 01 00 00 00", "written", "b8 02 00 00 00"),
        ];
        FAIL_BEFORE_ENABLE.store(true, Ordering::SeqCst);
        let err = install(ANYWHERE, &points).unwrap_err();
        FAIL_BEFORE_ENABLE.store(false, Ordering::SeqCst);
        assert_eq!(err, "injected failure");
        assert_eq!(call(written, 0), 1);
        assert_eq!(hooked.bytes(hooked.base, 16).unwrap(), hex(ADDER).unwrap());
    }

    #[test]
    fn combined_observers_share_one_hook_with_lifo_after_isolated_state_and_attribution() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        static TRACE: Mutex<Vec<String>> = Mutex::new(Vec::new());
        fn first_before(call: &mut hooks::Call) {
            call.set_state(call.arg(0) + 10);
            TRACE.lock().unwrap().push(format!("a_before:{}", call.state()));
        }
        fn first_after(call: &mut hooks::Call) {
            TRACE.lock().unwrap().push(format!("a_after:{}:{}", call.state(), call.result().unwrap()));
        }
        fn second_before(call: &mut hooks::Call) {
            call.set_state(call.arg(0) + 20);
            TRACE.lock().unwrap().push(format!("b_before:{}", call.state()));
        }
        fn second_after(call: &mut hooks::Call) {
            TRACE.lock().unwrap().push(format!("b_after:{}:{}", call.state(), call.result().unwrap()));
        }

        TRACE.lock().unwrap().clear();
        let target = code(ADDER, PAGE_EXECUTE_READWRITE);
        let points = [
            Point::observe(target.base, "48 89 c8 48 83 c0 01", "first observer", 1, Some(first_before), Some(first_after)),
            Point::observe(target.base, "48 89 c8 48 83 c0 01 48 83 c0 02", "second observer", 2, Some(second_before), Some(second_after)),
        ];
        let installed = install(ANYWHERE, &points).unwrap();
        assert_eq!(installed, Installed { checked: 2, hooks: 1, writes: 0 });
        assert_eq!(call(target, 5), 12);
        assert_eq!(*TRACE.lock().unwrap(), ["a_before:15", "b_before:25", "b_after:25:12", "a_after:15:12"]);

        // Attribution recognizes both the hooked entry and offsets inside the function body.
        assert_eq!(annotate(target.base, None).as_deref(), Some("observed: first observer + second observer"));
        assert_eq!(annotate(target.base + 0x20, Some(target.base)).as_deref(), Some("in observed: first observer + second observer"));
        assert_eq!(annotate(target.base + 0x20, None), None);
    }

    #[test]
    fn disjoint_refuses_observe_limit_mixed_actions_and_offset_overlaps() {
        let too_many: Vec<Point> = (0..=hooks::MAX_OBSERVERS).map(|_| Point::observe(0usize, "48 89 c8 48 83 c0 01", "obs", 1, None, None)).collect();
        let addrs = vec![0x1000usize; too_many.len()];
        let err = disjoint(&too_many, &addrs).unwrap_err();
        assert!(err.contains("exceeds the limit"), "{err}");

        static ORIG: Function<extern "C" fn()> = Function::new();
        extern "C" fn dummy() {}
        let mixed = [
            Point::observe(0usize, "48 89 c8 48 83 c0 01", "obs", 1, None, None),
            Point::replace(0usize, "48 89 c8 48 83 c0 01", "rep", dummy as extern "C" fn(), &ORIG),
        ];
        assert!(disjoint(&mixed, &[0x1000, 0x1000]).is_err());

        let offset = [Point::observe(0usize, "48 89 c8 48 83 c0 01", "obs1", 1, None, None), Point::observe(2usize, "c8 48 83 c0 01", "obs2", 1, None, None)];
        assert!(disjoint(&offset, &[0x1000, 0x1002]).is_err());
    }

    resume!(SEH_JUMP_RESUME: SEH_JUMP_NEXT = 15);
    static JUMP_SEH_FRAMES: Mutex<Vec<u64>> = Mutex::new(Vec::new());

    extern "C" fn jump_seh_probe(trigger: usize) {
        unsafe extern "C" {
            fn eu4h_test_access_violation() -> usize;
        }
        let ctx = crate::base::stack::Context::capture();
        let mut frames = [0u64; 16];
        crate::base::stack::walk(&ctx.0, &mut frames);
        *JUMP_SEH_FRAMES.lock().unwrap_or_else(|e| e.into_inner()) = frames.into_iter().take_while(|&f| f != 0).collect();
        if trigger > 1 {
            unsafe { eu4h_test_access_violation() };
        }
    }

    #[unsafe(naked)]
    extern "C" fn jump_seh_stub() {
        std::arch::naked_asm!(
            call_rust!("mov rcx, rax", call probe),
            "jmp qword ptr [rip + {resume}]",
            probe = sym jump_seh_probe,
            resume = sym SEH_JUMP_NEXT,
        );
    }

    #[test]
    fn jump_stub_unwinds_stack_and_seh_to_jump_site() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let m = code(ADDER, PAGE_EXECUTE_READWRITE);
        let point = Point::jump(7usize, "48 83 c0 02 48 83 c0 04", "seh jump test", jump_seh_stub as *const () as usize, &SEH_JUMP_RESUME);
        install(m, &[point]).unwrap();

        let wrapped = Memory { base: 0 };
        // ADDER adds 1 before jumping at +7, then skips +2 and +4 to ret at +15.
        assert_eq!(wrapped.call(m.base, &[0]).unwrap(), 1);
        let frames = JUMP_SEH_FRAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert!(frames.contains(&(m.base as u64 + 7)), "expected jump site {:#x} in unwound frames: {frames:x?}", m.base + 7);
        let test_fn = jump_stub_unwinds_stack_and_seh_to_jump_site as *const () as u64;
        assert!(frames.iter().any(|&ip| (test_fn..test_fn + 0x400).contains(&ip)), "expected caller unwind past jump site: {frames:x?}");

        let err = wrapped.call(m.base, &[1]).unwrap_err();
        assert!(err.contains("c0000005"), "{err}");
    }

    fn file_module_path(root: &std::path::Path, file: &std::path::Path) -> Vec<String> {
        let rel = file.strip_prefix(root).unwrap();
        let mut parts: Vec<String> = rel.parent().map(|p| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        let stem = rel.file_stem().unwrap().to_string_lossy();
        if stem != "mod" && stem != "lib" {
            parts.push(stem.into_owned());
        }
        parts
    }

    /// Resolves `crate::`, `self::`, and nested `super::` prefixes against the
    /// current module path `scope`.
    fn qualify_path(raw: &str, scope: &[String]) -> String {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed.strip_prefix("crate::") {
            return rest.to_string();
        }
        if let Some(rest) = trimmed.strip_prefix("self::") {
            return if scope.is_empty() { rest.to_string() } else { format!("{}::{rest}", scope.join("::")) };
        }
        let mut s = trimmed;
        let mut ups = 0usize;
        while let Some(rest) = s.strip_prefix("super::") {
            ups += 1;
            s = rest;
        }
        if ups > 0 {
            let keep = scope.len().saturating_sub(ups);
            return if keep == 0 { s.to_string() } else { format!("{}::{s}", scope[..keep].join("::")) };
        }
        trimmed.to_string()
    }

    struct RvaIndex {
        qualified_scalars: std::collections::HashMap<String, usize>,
        unique_scalars: std::collections::HashMap<String, usize>,
        qualified_arrays: std::collections::HashMap<String, Vec<usize>>,
        unique_arrays: std::collections::HashMap<String, Vec<usize>>,
        qualified_game_fns: std::collections::HashMap<String, usize>,
        unique_game_fns: std::collections::HashMap<String, usize>,
    }

    impl RvaIndex {
        fn build(root: &std::path::Path, files: &[std::path::PathBuf]) -> Self {
            use std::collections::{BTreeSet, HashMap};
            let hex = |token: &str| token.strip_prefix("0x").and_then(|digits| usize::from_str_radix(&digits.replace('_', ""), 16).ok());
            let mut qualified_scalars = HashMap::new();
            let mut scalar_sets: HashMap<String, BTreeSet<usize>> = HashMap::new();
            let mut qualified_arrays = HashMap::new();
            let mut array_sets: HashMap<String, BTreeSet<Vec<usize>>> = HashMap::new();
            let mut qualified_game_fns = HashMap::new();
            let mut game_fn_sets: HashMap<String, BTreeSet<usize>> = HashMap::new();
            let mut forwarded: Vec<(Vec<String>, String, String, bool)> = Vec::new();

            for file in files {
                let file_mod = file_module_path(root, file);
                let text = std::fs::read_to_string(file).unwrap();
                let code = blank_non_code_after_cfg_test(&text);
                let bytes = code.as_bytes();
                let n = bytes.len();
                let mut mod_stack: Vec<(String, usize)> = Vec::new();
                let mut brace_depth = 0usize;
                let mut i = 0usize;
                while i < n {
                    match bytes[i] {
                        b'{' => {
                            brace_depth += 1;
                            i += 1;
                            continue;
                        }
                        b'}' => {
                            brace_depth = brace_depth.saturating_sub(1);
                            while mod_stack.last().is_some_and(|&(_, d)| brace_depth <= d) {
                                mod_stack.pop();
                            }
                            i += 1;
                            continue;
                        }
                        _ => {}
                    }
                    let prev_ok = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_' || bytes[i - 1] == b'*');
                    if prev_ok && brace_depth == mod_stack.len() && bytes[i..].starts_with(b"mod ") {
                        let after = code[i + 4..].trim_start();
                        let mname: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                        let after_name = after[mname.len()..].trim_start();
                        if !mname.is_empty() && after_name.starts_with('{') {
                            mod_stack.push((mname, brace_depth));
                            i += 4;
                            continue;
                        }
                    }
                    if prev_ok && brace_depth == mod_stack.len() && bytes[i..].starts_with(b"const ") && !bytes[i + 6..].starts_with(b"fn ") {
                        let start = i + 6;
                        let mut j = start;
                        let mut d = 0usize;
                        while j < n {
                            match bytes[j] {
                                b'{' | b'(' | b'[' => d += 1,
                                b'}' | b')' | b']' => d = d.saturating_sub(1),
                                b';' if d == 0 => break,
                                _ => {}
                            }
                            j += 1;
                        }
                        if j < n && bytes[j] == b';' {
                            let stmt: String = code[start..j].split_whitespace().collect::<Vec<_>>().join(" ");
                            let mut scope = file_mod.clone();
                            scope.extend(mod_stack.iter().map(|(m, _)| m.clone()));
                            let qual = |name: &str| if scope.is_empty() { name.to_string() } else { format!("{}::{name}", scope.join("::")) };
                            if let Some((name, after)) =
                                stmt.split_once(": GameFunction<").or_else(|| stmt.split_once(": crate::native::points::GameFunction<"))
                            {
                                let name = name.trim();
                                if let Some(at) = after.find("GameFunction::at(") {
                                    if let Some(val) = after[at + "GameFunction::at(".len()..].split(')').next().and_then(|s| hex(s.trim())) {
                                        let q = qual(name);
                                        qualified_scalars.insert(q.clone(), val);
                                        scalar_sets.entry(name.to_string()).or_default().insert(val);
                                        qualified_game_fns.insert(q, val);
                                        game_fn_sets.entry(name.to_string()).or_default().insert(val);
                                    }
                                } else if let Some((_, rhs)) = after.split_once('=') {
                                    forwarded.push((scope.clone(), name.to_string(), rhs.trim().to_string(), true));
                                }
                            } else if let Some((head, values)) = stmt.split_once("] = [").filter(|(kind, _)| kind.contains(": [usize;")) {
                                if let Some((name, _)) = head.split_once(':') {
                                    let vals: Vec<usize> =
                                        values.trim_end_matches(']').split(',').filter_map(|v| hex(v.trim())).filter(|&v| v >= IMAGE).collect();
                                    if !vals.is_empty() {
                                        let name = name.trim();
                                        qualified_arrays.insert(qual(name), vals.clone());
                                        array_sets.entry(name.to_string()).or_default().insert(vals);
                                    }
                                }
                            } else if let Some((name, value)) = stmt.split_once(": usize =") {
                                let name = name.trim();
                                let rhs = value.trim();
                                if let Some(val) = hex(rhs.trim_end_matches("usize").trim()) {
                                    if val >= IMAGE {
                                        qualified_scalars.insert(qual(name), val);
                                        scalar_sets.entry(name.to_string()).or_default().insert(val);
                                    }
                                } else {
                                    forwarded.push((scope.clone(), name.to_string(), rhs.to_string(), false));
                                }
                            }
                            i = j + 1;
                            continue;
                        }
                    }
                    i += 1;
                }
            }

            for (scope, name, rhs, is_game_fn) in forwarded {
                let target = rhs.strip_suffix(".rva()").unwrap_or(&rhs).trim();
                if target.is_empty() || !target.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':') {
                    continue;
                }
                let q_target = qualify_path(target, &scope);
                let val = Self::resolve_qualified(&qualified_scalars, &q_target).or_else(|| {
                    (!q_target.contains("::")).then(|| scalar_sets.get(&q_target).filter(|s| s.len() == 1).map(|s| *s.iter().next().unwrap())).flatten()
                });
                if let Some(val) = val {
                    let q = if scope.is_empty() { name.clone() } else { format!("{}::{name}", scope.join("::")) };
                    qualified_scalars.insert(q.clone(), val);
                    scalar_sets.entry(name.clone()).or_default().insert(val);
                    if is_game_fn {
                        qualified_game_fns.insert(q, val);
                        game_fn_sets.entry(name).or_default().insert(val);
                    }
                }
            }

            let unique_scalars = scalar_sets.into_iter().filter_map(|(k, s)| (s.len() == 1).then(|| (k, *s.iter().next().unwrap()))).collect();
            let unique_arrays = array_sets.into_iter().filter_map(|(k, s)| (s.len() == 1).then(|| (k, s.into_iter().next().unwrap()))).collect();
            let unique_game_fns = game_fn_sets.into_iter().filter_map(|(k, s)| (s.len() == 1).then(|| (k, *s.iter().next().unwrap()))).collect();
            Self { qualified_scalars, unique_scalars, qualified_arrays, unique_arrays, qualified_game_fns, unique_game_fns }
        }

        fn resolve_qualified(map: &std::collections::HashMap<String, usize>, path: &str) -> Option<usize> {
            let suffix = format!("::{path}");
            let mut found: Option<usize> = None;
            for (k, &v) in map {
                if k == path || k.ends_with(&suffix) {
                    if let Some(prev) = found {
                        if prev != v {
                            return None;
                        }
                    }
                    found = Some(v);
                }
            }
            found
        }

        fn resolve_qualified_array(map: &std::collections::HashMap<String, Vec<usize>>, path: &str) -> Option<Vec<usize>> {
            let suffix = format!("::{path}");
            let mut found: Option<Vec<usize>> = None;
            for (k, v) in map {
                if k == path || k.ends_with(&suffix) {
                    if let Some(prev) = &found {
                        if prev != v {
                            return None;
                        }
                    }
                    found = Some(v.clone());
                }
            }
            found
        }
    }

    /// Parses every `m.at(...)` and `GAME_FN.call(...)` game-address lookup in
    /// `raw_src` and resolves it using `super::`/`self::`/`crate::`-aware paths,
    /// file-local constants (including forwarded constants), qualified module
    /// paths, and uniquely named crate-wide constants.
    fn memory_at_rvas(raw_src: &str, file_mod: &[String], index: &RvaIndex) -> Vec<(String, usize)> {
        let code = blank_non_code_after_cfg_test(raw_src);
        let hex = |token: &str| token.strip_prefix("0x").and_then(|digits| usize::from_str_radix(&digits.replace('_', ""), 16).ok());
        let mut aliases: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for (idx, _) in code.match_indices(" as ") {
            let before = code[..idx].trim_end();
            let orig: String =
                before.chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ':').collect::<String>().chars().rev().collect();
            let alias: String = code[idx + 4..].trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            let orig_tail = orig.rsplit("::").next().unwrap_or(&orig);
            if !orig_tail.is_empty() && !alias.is_empty() && orig_tail.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                aliases.insert(alias, orig);
            }
        }
        let prefix = if file_mod.is_empty() { String::new() } else { format!("{}::", file_mod.join("::")) };
        let mut local_scalars = std::collections::HashMap::new();
        let mut local_arrays = std::collections::HashMap::new();
        let mut local_game_fns = std::collections::HashMap::new();
        for (k, &v) in &index.qualified_scalars {
            if let Some(tail) = k.strip_prefix(&prefix) {
                if !tail.contains("::") {
                    local_scalars.insert(tail.to_string(), v);
                }
            }
        }
        for (k, v) in &index.qualified_arrays {
            if let Some(tail) = k.strip_prefix(&prefix) {
                if !tail.contains("::") {
                    local_arrays.insert(tail.to_string(), v.clone());
                }
            }
        }
        for (k, &v) in &index.qualified_game_fns {
            if let Some(tail) = k.strip_prefix(&prefix) {
                if !tail.contains("::") {
                    local_game_fns.insert(tail.to_string(), v);
                }
            }
        }

        let resolve_from = |raw_path: &str,
                            locals: &std::collections::HashMap<String, usize>,
                            qualified: &std::collections::HashMap<String, usize>,
                            uniques: &std::collections::HashMap<String, usize>|
         -> Option<usize> {
            let trimmed = raw_path.trim();
            if !trimmed.contains("::") {
                if let Some(&v) = locals.get(trimmed) {
                    return Some(v);
                }
                if let Some(orig) = aliases.get(trimmed) {
                    let q = qualify_path(orig, file_mod);
                    if let Some(v) = RvaIndex::resolve_qualified(qualified, &q) {
                        return Some(v);
                    }
                    let tail = q.rsplit("::").next().unwrap_or(&q);
                    if let Some(&v) = uniques.get(tail) {
                        return Some(v);
                    }
                }
                return uniques.get(trimmed).copied();
            }
            let q = qualify_path(trimmed, file_mod);
            RvaIndex::resolve_qualified(qualified, &q)
        };

        let mut out = Vec::new();
        let mut off = 0usize;
        while let Some(pos) = code[off..].find(".at(") {
            let abs = off + pos;
            let before = &code[..abs];
            let after = &code[abs + 4..];
            off = abs + 4;
            if before.ends_with("GameFunction:") || before.ends_with(':') {
                continue;
            }
            let mut depth = 1usize;
            let mut arg_end = None;
            for (i, ch) in after.char_indices() {
                if ch == '(' {
                    depth += 1;
                } else if ch == ')' {
                    depth -= 1;
                    if depth == 0 {
                        arg_end = Some(i);
                        break;
                    }
                }
            }
            let Some(arg_end) = arg_end else { continue };
            let expr: String = after[..arg_end].split_whitespace().collect::<Vec<_>>().join(" ");
            let base = expr.strip_suffix(".rva()").unwrap_or(&expr).trim();
            if let Some(val) = hex(base.trim_end_matches("usize")) {
                if val >= IMAGE {
                    out.push((expr, val));
                }
                continue;
            }
            if let Some((arr_part, idx_part)) = base.split_once('[').and_then(|(a, b)| b.strip_suffix(']').map(|i| (a, i))) {
                let arr_trim = arr_part.trim();
                let arr = if !arr_trim.contains("::") {
                    local_arrays.get(arr_trim).cloned().or_else(|| {
                        let canonical = aliases.get(arr_trim).map(String::as_str).unwrap_or(arr_trim);
                        let q = qualify_path(canonical, file_mod);
                        if q.contains("::") {
                            RvaIndex::resolve_qualified_array(&index.qualified_arrays, &q)
                        } else {
                            index.unique_arrays.get(&q).cloned()
                        }
                    })
                } else {
                    let q = qualify_path(arr_trim, file_mod);
                    RvaIndex::resolve_qualified_array(&index.qualified_arrays, &q)
                };
                if let (Some(vals), Ok(i)) = (arr, idx_part.trim().parse::<usize>()) {
                    if let Some(&val) = vals.get(i) {
                        out.push((expr, val));
                    }
                }
                continue;
            }
            if let Some(val) = resolve_from(base, &local_scalars, &index.qualified_scalars, &index.unique_scalars) {
                out.push((expr, val));
            }
        }

        let mut call_off = 0usize;
        while let Some(pos) = code[call_off..].find(".call(") {
            let abs = call_off + pos;
            call_off = abs + 6;
            let before = code[..abs].trim_end();
            let recv: String =
                before.chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ':').collect::<String>().chars().rev().collect();
            let tail = recv.rsplit("::").next().unwrap_or(&recv);
            if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                if let Some(val) = resolve_from(&recv, &local_game_fns, &index.qualified_game_fns, &index.unique_game_fns) {
                    out.push((format!("{recv}.call"), val));
                }
            }
        }
        out
    }

    fn declared_speed_up_name(raw_src: &str) -> Option<String> {
        let prod = strip_comments_and_cfg_test(raw_src);
        let at = prod.find("SpeedUp::new(")?;
        let rest = prod[at + "SpeedUp::new(".len()..].trim_start();
        let rest = rest.strip_prefix('"')?;
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    }

    #[test]
    fn strip_cfg_test_items_handles_commas_escapes_raw_strings_and_doc_comments() {
        let sample = r###"
enum E {
    #[cfg(test)]
    TestOnly,
    Live,
}
struct S {
    #[cfg(test)]
    /// helper; doc comment
    rate: f64,
    keep: usize,
}
#[cfg(test)]
const MULTI: [usize; 2] = [{ 1 }, { 2 }];
const CHARS: [char; 3] = ['\'', '"', '}'];
const RAW: &str = r#""#[cfg(test)]" // not a comment"#;
const BRAW: &[u8] = br#"\"#;
fn kept() {}
"###;
        let stripped = strip_cfg_test_items(sample);
        assert!(!stripped.contains("TestOnly"), "{stripped}");
        assert!(!stripped.contains("rate: f64"), "{stripped}");
        assert!(!stripped.contains("MULTI"), "{stripped}");
        assert!(stripped.contains("Live,"), "{stripped}");
        assert!(stripped.contains("keep: usize,"), "{stripped}");
        assert!(stripped.contains("CHARS"), "{stripped}");
        assert!(stripped.contains("RAW"), "{stripped}");
        assert!(stripped.contains("BRAW"), "{stripped}");
        assert!(stripped.contains("fn kept()"), "{stripped}");

        let no_comments = strip_comments_and_cfg_test(sample);
        assert!(no_comments.contains("fn kept()"), "{no_comments}");
        assert!(no_comments.contains("r#\"\"#[cfg(test)]\" // not a comment\"#"), "{no_comments}");
    }

    /// Every game address passed to `Memory::at(...)` or `GameFunction::call(...)`
    /// anywhere in production code must be covered by a dependency point in
    /// `this_build::declared()`.
    #[test]
    fn every_memory_at_address_is_checked() {
        let (root, files) = sources();
        let index = RvaIndex::build(&root, &files);
        let checked = Checked::of(&crate::app::this_build::declared());
        let mut unchecked = Vec::new();
        for file in &files {
            let rel = file.strip_prefix(&root).unwrap().display().to_string();
            // `dev/` modules are only compiled and declared in `dev` builds.
            if !cfg!(feature = "dev") && (rel.starts_with("dev\\") || rel.starts_with("dev/")) {
                continue;
            }
            let text = std::fs::read_to_string(file).unwrap();
            let file_mod = file_module_path(&root, file);
            for (expr, rva) in memory_at_rvas(&text, &file_mod, &index) {
                if !checked.contains(rva) {
                    unchecked.push(format!("{rel}: {expr} -> {rva:#x} is not covered by any dependency point"));
                }
            }
        }
        assert!(unchecked.is_empty(), "unchecked Memory::at / GameFunction::call addresses:\n{unchecked:#?}");
    }

    /// Every speed-up must remain self-contained with the always-installed
    /// base points (`this_build::base_points()` + its own `points()`): no
    /// speed-up may rely on a `Memory::at(...)` or `GameFunction::call(...)`
    /// RVA that is only checked by a different speed-up (which `dev.toml`'s
    /// `game-paths` can disable). Covers single-file, `mod.rs`, and Rust 2018
    /// `<stem>.rs` + `<stem>/` directory-module speed-ups.
    #[test]
    fn speed_ups_do_not_borrow_other_speed_ups_points() {
        let (root, files) = sources();
        let index = RvaIndex::build(&root, &files);
        let base_checked = Checked::of(&crate::app::this_build::base_points());
        let mut decls: Vec<(std::path::PathBuf, Option<std::path::PathBuf>, String)> = Vec::new();
        let mut decl_files = std::collections::HashSet::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            let Some(name) = declared_speed_up_name(&text) else { continue };
            let dir_scope = if file.file_name().is_some_and(|n| n == "mod.rs") {
                Some(file.parent().unwrap().to_path_buf())
            } else {
                let sibling = file.with_extension("");
                sibling.is_dir().then_some(sibling)
            };
            decl_files.insert(file.clone());
            decls.push((file.clone(), dir_scope, name));
        }

        let mut borrowed = Vec::new();
        for (decl_file, dir_scope, name) in &decls {
            let Some(su_points) = crate::app::this_build::speed_up_points(name) else { continue };
            let own_checked = Checked::of(&su_points);
            for file in &files {
                let in_scope = file == decl_file || (dir_scope.as_ref().is_some_and(|d| file.starts_with(d)) && !decl_files.contains(file));
                if !in_scope {
                    continue;
                }
                let text = std::fs::read_to_string(file).unwrap();
                let file_mod = file_module_path(&root, file);
                let rel = file.strip_prefix(&root).unwrap().display().to_string();
                for (expr, rva) in memory_at_rvas(&text, &file_mod, &index) {
                    if !base_checked.contains(rva) && !own_checked.contains(rva) {
                        borrowed.push(format!("{rel} ({name}): {expr} -> {rva:#x} is not checked by base points or `{name}` itself"));
                    }
                }
            }
        }
        assert!(borrowed.is_empty(), "speed-ups borrowing another speed-up's dependency points:\n{borrowed:#?}");
    }
}
