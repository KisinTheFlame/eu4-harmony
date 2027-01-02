//! Run the native tree generator into two private, game-allocated vectors.
//! It still selects and orders every instance and emits the political mask.
//! A prepared rebuild substitutes null handles only in these private records.
//! The main thread fills them and exchanges both vectors after the last
//! successful upload. Until then even an inline draw has the old complete set.
use super::super::{
    glyphs::{CREATE_VERTICES, RELEASE_VERTICES},
    prepare, producing_layers, vertices,
};
use super::POLITICAL;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard};

const RECORDS: usize = 0x848;
const FLAGS: usize = 0x860;
const STRIDE: usize = 0x18;
const RECORD_SIZE: usize = 0x10;
const CREATE: usize = 0x1fd11a8;
const RELEASE: usize = 0x1fd1188;
const ORIGIN: usize = 0x1d750d0;
const GRAPHICS: usize = 8;
const RENDERER: usize = 0x88;
const MANAGED: usize = 0x30d;
const PRELOAD: usize = 0x48;
const FREE_RECORDS: GameFunction<1> = GameFunction::at(0xc0010);
pub(in crate::drawing) const FREE_FLAGS: GameFunction<1> = GameFunction::at(0x418950);
const REBUILT: usize = 0x12dac03;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x12dabf7, "80 79 20 00 74 06 48 8b 01 ff 50 30", "rebuild a loaded tree layer"),
        Point::keep(REBUILT, "80 7c 24 60 00 74 13", "strait refresh check after a tree rebuild"),
        Point::keep(0x12e85ab, "49 8d 9f 48 08 00 00 4d 8d 8f 60 08 00 00 49 8b 4f 08 44 0f b6 80 4a 01 00 00 48 8b d3 48 8b 89 88 00 00 00 e8 0c 51 00 00", "initial tree generation with instance and filter vectors").uses(&[RECORDS, FLAGS, POLITICAL]),
        Point::keep(0x12e8b90, "48 8b 05 51 32 14 01 4c 8d 89 60 08 00 00 48 8d 91 48 08 00 00 44 0f b6 80 4a 01 00 00", "tree rebuild output vectors and political option").uses(&[RECORDS, FLAGS, POLITICAL]),
        Point::mid_hook(0x12e8bad, "49 8b 01 49 89 41 08", "retain the previous tree filter until submission", &CLEAR_FILTER),
        Point::keep(0x12e8bb4, "48 8b 49 08 48 8b 89 88 00 00 00", "tree renderer").uses(&[GRAPHICS, RENDERER]),
        Point::keep(0x12e8bbf, "e9 1c 4b 00 00", "tree generation tail call"),
        Point::replace_hook(0x12ed6e0, "48 8b c4 4c 89 48 20 44 88 40 18 48 89 50 10", "capture tree instance generation", &GENERATE),
        Point::keep(0x12ed752, "4d 8b e1 4c 8b ea", "tree filter in r12 and batches in r13"),
        Point::keep(0x12ed780, "49 8b 4d 00 48 8b 0c 0b ff 15 fa 39 ce 00 48 8d 5b 10 48 83 ef 01 75 e8 4d 8b 55 00 4d 89 55 08 4d 85 e4 74 09 49 8b 04 24 49 89 44 24 08", "release tree buffers before clearing both vectors").uses(&[RELEASE, RECORD_SIZE]),
        Point::keep(0x12ee21c, "88 4c 24 72 88 44 24 73 66 44 89 44 24 70", "tree species, cell and low 16 bits of instance count"),
        Point::mid_hook(0x12ee22a, "48 8b 05 77 2f ce 00", "copy a complete tree instance batch", &BATCH).uses(&[CREATE]),
        Point::keep(0x12ee231, "4c 89 4c 24 28 c6 44 24 20 00 41 b9 18 00 00 00 49 8b d2 48 8b 8d 30 02 00 00 ff d0", "create a static tree instance buffer from r10").uses(&[STRIDE]),
        Point::keep(0x12ee24d, "48 89 44 24 68 49 8b 55 08 49 3b 55 10 74 0f 0f 10 44 24 68 0f 11 02 49 83 45 08 10 eb 0d 4c 8d 44 24 68 49 8b cd e8 98 40 e5 fe", "append the native tree instance descriptor").uses(&[RECORD_SIZE]),
        Point::keep(0x12ee278, "45 84 ff 74 30 83 fe 01 0f 94 c0 88 85 38 02 00 00 49 8b 54 24 08 49 3b 54 24 10 74 09 88 02 49 ff 44 24 08 eb 0f 4c 8d 85 38 02 00 00 49 8b cc e8 13 3f 49 ff", "append the political tree filter bit for the second group"),
        Point::keep(0x12ee2ad, "4c 8d 0d 1c 6e a8 00", "tree buffer creation source label").uses(&[ORIGIN]),
        Point::keep(0x16d5f59, "44 0f b6 b1 0d 03 00 00", "managed vertex buffer selection").uses(&[MANAGED]),
        Point::keep(0x16d6530, "4d 85 ff 74 5b", "skip vertex initialization for a null source"),
        Point::keep(0x16d6582, "45 84 f6 74 09 48 8b 0f 48 8b 11 ff 52 48", "preload managed vertex buffers after initialization").uses(&[PRELOAD]),
        Point::replace_hook(0x12e8080, "40 53 48 83 ec 20 48 8b d9", "retire destroyed tree instance vectors", &DESTROY),
        Point::keep(0x12e80ae, "48 8d 8b 60 08 00 00 e8 96 08 13 ff 48 8d 8b 48 08 00 00 e8 4a 7f dd fe", "destroy both tree vector allocations").uses(&[FLAGS, RECORDS]),
        Point::keep(FREE_RECORDS, "40 53 48 83 ec 20 48 8b d9 48 8b 09 48 85 c9", "free a tree batch vector"),
        Point::keep(FREE_FLAGS, "40 53 48 83 ec 20 48 8b d9 48 8b 09 48 85 c9", "free a tree filter vector"),
    ]
}

#[derive(Default)]
pub(super) struct Batches {
    groups: Vec<Group>,
    filtered: bool,
}

struct Group {
    species: u8,
    cell: u8,
    second: bool,
    data: Vec<u8>,
}

impl Group {
    fn read(m: &Memory, source: usize, count: usize, key: usize, second: bool) -> Result<Self> {
        let bytes = count.checked_mul(STRIDE).filter(|n| *n != 0 && *n <= i32::MAX as usize).ok_or("invalid tree instance count")?;
        Ok(Self { species: (key >> 8) as u8, cell: key as u8, second, data: m.bytes(source, bytes)? })
    }

    fn count(&self) -> usize {
        self.data.len() / STRIDE
    }
}

// Both headers belong to one layer. Only the native allocator ever grows
// their storage. The CPU payload above owns no pointers into either vector.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Vector {
    begin: usize,
    end: usize,
    capacity: usize,
}

impl Vector {
    fn read(m: &Memory, address: usize) -> Result<Self> {
        Ok(Self { begin: m.ptr(address)?, end: m.ptr(address + 8)?, capacity: m.ptr(address + 16)? })
    }
    fn len(self, stride: usize) -> Result<usize> {
        self.end
            .checked_sub(self.begin)
            .filter(|len| self.end <= self.capacity && len.is_multiple_of(stride) && (*len == 0 || self.begin != 0))
            .map(|len| len / stride)
            .ok_or_else(|| "invalid tree vector range".into())
    }
}

#[repr(C)]
#[derive(Default)]
struct Pair {
    records: Vector,
    flags: Vector,
}

const _: () = {
    assert!(std::mem::size_of::<Vector>() == FLAGS - RECORDS);
    assert!(std::mem::size_of::<Pair>() == 48);
};

impl Pair {
    fn read(m: &Memory, address: usize) -> Result<Self> {
        Ok(Self { records: Vector::read(m, address)?, flags: Vector::read(m, address + FLAGS - RECORDS)? })
    }

    fn validate(&self, m: &Memory, batches: &Batches, deferred: bool) -> Result<()> {
        let count = batches.groups.len();
        if self.records.len(RECORD_SIZE)? != count || self.flags.len(1)? != if batches.filtered { count } else { 0 } {
            return Err("tree instance and filter counts differ".into());
        }
        for (i, group) in batches.groups.iter().enumerate() {
            let record = self.records.begin + i * RECORD_SIZE;
            let tag = m.u32(record + 8)?.to_le_bytes();
            let [lo, hi] = (group.count() as u16).to_le_bytes();
            if tag != [lo, hi, group.species, group.cell]
                || (batches.filtered && m.u8(self.flags.begin + i)? != group.second as u8)
                || (deferred && m.ptr(record)? != 0)
            {
                return Err("tree batch differs from the native descriptor".into());
            }
        }
        Ok(())
    }

    fn free(&mut self, m: &Memory) {
        for (function, vector) in [(FREE_FLAGS, &mut self.flags), (FREE_RECORDS, &mut self.records)] {
            if vector.begin != 0 {
                if let Err(e) = function.call(m, [(vector as *mut Vector) as usize]) {
                    log_once!("drawing: freeing tree vectors failed: {e}");
                }
            }
        }
    }
}

// A private pair has no device resources between attempts. Losing the
// device, invalidating the layer or replacing an unsubmitted generation
// can therefore drop it without calling into the graphics back end.
struct Pending {
    pair: Pair,
    memory: Memory,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.pair.free(&self.memory);
    }
}

struct Capture {
    deferred: bool,
    batches: Result<Batches>,
}

thread_local! { static BUILD: RefCell<Option<Capture>> = const { RefCell::new(None) }; }

mid_hook! {
    CLEAR_FILTER(ctx) -> Continue = 0x12e8bb4, Generate = 0x12e8bbf => {
        // The generator repeats this clear. Delay it until it has selected
        // the real or private vector so a failed build keeps the old mask.
        if producing_layers() {
            // The only use of the renderer is the buffer creation in BATCH.
            // Do not load the live filter header or renderer on this path.
            ctx.rcx = 0;
            return Exit::Generate;
        }
        ctx.rax = unsafe { *(ctx.r9 as *const usize) };
        if !prepare::rebuilding_passes() {
            unsafe { *((ctx.r9+8) as *mut usize) = ctx.rax; }
        }
        Exit::Continue
    }
}

mid_hook! {
    BATCH(ctx) -> Create = 0x12ee231, Append = 0x12ee24d => {
        let m = eu4_harmony_core_native::hooked_memory();
        let defer = BUILD.with_borrow_mut(|slot| {
            let Some(capture) = slot else { return false };
            if let Ok(batches) = &mut capture.batches {
                match Group::read(&m, ctx.r10, ctx.r8, ctx.rdi, ctx.rsi == 1) {
                    Ok(group) => batches.groups.push(group),
                    Err(e) => capture.batches = Err(e),
                }
            }
            capture.deferred
        });
        if defer {
            ctx.rax = 0;
            Exit::Append
        } else {
            ctx.rax = unsafe { *(m.at(CREATE) as *const usize) };
            Exit::Create
        }
    }
}

replace_hook! {
    GENERATE(ctx) => {
        let m = eu4_harmony_core_native::hooked_memory();
        let address = ctx.rdx;
        if address == 0 || ctx.r9 != address + FLAGS-RECORDS {
            reset();
            return if producing_layers() { Replace::Return } else { Replace::Original };
        }
        let caller = unsafe { *(ctx.stack_addr(0) as *const usize) };
        let deferred = producing_layers() || (prepare::rebuilding_passes() && caller == m.at(REBUILT));
        let mut private = Pending {pair:Pair::default(), memory:m};
        let (records,flags) = if deferred {
            ((&raw mut private.pair.records) as usize, (&raw mut private.pair.flags) as usize)
        } else { (address,ctx.r9) };
        let capture = Capture { deferred, batches: Ok(Batches {groups:Vec::new(), filtered:ctx.r8 as u8 != 0}) };
        let previous = BUILD.replace(Some(capture));
        let run: unsafe extern "C" fn(usize,usize,u8,usize) = unsafe { GENERATE.original() };
        unsafe { run(ctx.rcx,records,ctx.r8 as u8,flags) };
        let capture = BUILD.replace(previous).unwrap();
        let result = capture.batches.and_then(|batches| {
            Pair::read(&m, records)?.validate(&m, &batches, deferred)?;
            Ok(batches)
        });
        match result {
            Ok(batches) => {
                #[cfg(feature = "dev")]
                log!("drawing: {} tree batches match native descriptors, deferred {deferred}", batches.groups.len());
                let mut state = state();
                let transfer = if deferred { Transfer::Waiting(private) } else { Transfer::Complete };
                state.stage(Resident {address, batches: Arc::new(batches), transfer}, producing_layers());
                Replace::Return
            }
            Err(e) => {
                reset();
                log!("drawing: tree instance capture failed: {e}");
                // The deferred path touched only private headers. A native
                // build already ran synchronously in the other case.
                if deferred && !producing_layers() { Replace::Original } else { Replace::Return }
            }
        }
    }
}

replace_hook! {
    DESTROY(ctx) => {
        let address = ctx.rcx + RECORDS;
        let mut state = state();
        if state.current.as_ref().is_some_and(|r| r.address == address) {
            *state = State::default();
        }
        Replace::Original
    }
}

struct Resident {
    address: usize,
    batches: Arc<Batches>,
    transfer: Transfer,
}

enum Transfer {
    Complete,
    Waiting(Pending),
    Uploading,
}

#[derive(Default)]
struct State {
    current: Option<Resident>,
    earlier: Vec<Resident>,
    published: bool,
}

static STATE: Mutex<State> = Mutex::new(State { current: None, earlier: Vec::new(), published: false });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn capture(m: &Memory, layer: usize) -> Result<Arc<Batches>> {
    let address = layer + RECORDS;
    let mut state = state();
    if state.current.as_ref().is_none_or(|r| r.address != address) {
        if Vector::read(m, address)?.len(RECORD_SIZE)? != 0 {
            return Err("no matching tree instance generation".into());
        }
        state.stage(Resident { address, batches: Arc::default(), transfer: Transfer::Complete }, false);
    }
    state.published = true;
    Ok(state.current.as_ref().unwrap().batches.clone())
}

impl State {
    fn stage(&mut self, next: Resident, ordered: bool) {
        // An earlier publication may still be leased. Keep its private
        // headers only until the last reader leaves or a newer set installs.
        self.published = false;
        if let Some(previous) = self.current.replace(next) {
            if ordered && self.current.as_ref().is_some_and(|r| r.address == previous.address) {
                self.earlier.push(previous);
                self.earlier.retain(|r| Arc::strong_count(&r.batches) > 1);
            } else {
                self.earlier.clear();
            }
        }
    }

    fn matching(&mut self, batches: &Arc<Batches>) -> Result<&mut Resident> {
        self.current.iter_mut().chain(&mut self.earlier).find(|r| Arc::ptr_eq(&r.batches, batches)).ok_or_else(|| "tree instances superseded".into())
    }

    fn installed(&mut self, batches: &Arc<Batches>) {
        let count = self.earlier.iter().position(|r| Arc::ptr_eq(&r.batches, batches)).unwrap_or(self.earlier.len());
        self.earlier.drain(..count);
    }
}

// An upload attempt owns every new handle until it has installed both
// headers. A partial upload leaves no new handle visible to drawing.
struct Attempt<'a> {
    memory: &'a Memory,
    handles: Vec<usize>,
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        for handle in self.handles.drain(..) {
            if let Err(e) = RELEASE_VERTICES.call(self.memory, [handle]) {
                log_once!("drawing: tree instance release failed: {e}");
            }
        }
    }
}

impl Pending {
    fn install(&mut self, m: &Memory, layer: usize, batches: &Arc<Batches>) -> Result<()> {
        // The device can have been reset between attempts. Resolve the
        // current renderer just as the native layer's rebuild does.
        let renderer = m.ptr(m.ptr(layer + GRAPHICS)? + RENDERER)?;
        let managed = m.u8(renderer + MANAGED)? != 0;
        let mut created = Attempt { memory: m, handles: Vec::with_capacity(batches.groups.len()) };
        for group in &batches.groups {
            // Same static-buffer creation as the generator. Supplying the
            // bytes separately makes a failed Lock or Unlock observable.
            let handle = CREATE_VERTICES.call(m, [renderer, 0, group.count(), STRIDE, 0, m.at(ORIGIN)])?;
            if handle == 0 {
                return Err("tree instance creation failed".into());
            }
            created.handles.push(handle);
            vertices::upload(m, handle, 0, STRIDE, &group.data, 0)?;
            if managed {
                let buffer = m.ptr(handle)?;
                m.call(m.vslot(buffer, PRELOAD)?, &[buffer])?;
            }
        }
        for (i, handle) in created.handles.iter().enumerate() {
            m.write_in_process(self.pair.records.begin + i * RECORD_SIZE, &handle.to_ne_bytes())?;
        }
        let mut old = {
            // Device calls can destroy a layer or install a newer
            // generation. Resolve the destination only after those calls.
            let mut state = state();
            let address = state.matching(batches)?.address;
            let old = Pair::read(m, address)?;
            old.records.len(RECORD_SIZE)?;
            old.flags.len(1)?;
            // Two adjacent MSVC vector headers, six initialized machine words.
            let headers = unsafe { std::slice::from_raw_parts((&raw const self.pair).cast::<u8>(), std::mem::size_of::<Pair>()) };
            m.write(address, headers)?;
            state.installed(batches);
            self.pair = Pair::default();
            created.handles.clear();
            old
        };
        // The renderer now owns the new buffers. Only retire the old
        // allocations here, even if release itself re-enters a hook.
        for record in (old.records.begin..old.records.end).step_by(RECORD_SIZE) {
            if let Err(e) = m.ptr(record).and_then(|handle| RELEASE_VERTICES.call(m, [handle])) {
                log_once!("drawing: retiring an old tree buffer failed: {e}");
            }
        }
        old.free(m);
        #[cfg(feature = "dev")]
        log!("drawing: uploaded {} tree batches, {} instances", batches.groups.len(), batches.groups.iter().map(Group::count).sum::<usize>());
        Ok(())
    }
}

pub(super) fn submit(m: &Memory, batches: &Arc<Batches>) -> Result<()> {
    let (layer, mut pending) = {
        let mut state = state();
        let current = state.matching(batches)?;
        match std::mem::replace(&mut current.transfer, Transfer::Uploading) {
            Transfer::Complete => {
                current.transfer = Transfer::Complete;
                return Ok(());
            }
            Transfer::Uploading => return Err("tree upload already in progress".into()),
            Transfer::Waiting(pending) => (current.address - RECORDS, pending),
        }
    };
    let result = pending.install(m, layer, batches);
    state().matching(batches)?.transfer = if result.is_ok() { Transfer::Complete } else { Transfer::Waiting(pending) };
    result
}

pub(super) fn flush_inline(m: &Memory) {
    let batches = state().current.as_ref().filter(|r| matches!(r.transfer, Transfer::Waiting(_))).map(|r| r.batches.clone());
    if let Some(batches) = batches {
        if let Err(e) = submit(m, &batches) {
            log_once!("drawing: inline tree instance upload failed: {e}");
        }
    }
}

pub(super) fn pending() -> bool {
    state().current.as_ref().is_some_and(|r| !matches!(r.transfer, Transfer::Complete))
}

pub(super) fn superseded() -> bool {
    !state().published
}

pub(super) fn unpublish() {
    // The layer can outlive a DX9 reset. Its source vectors are gone
    // after generation, so retain the CPU copy until DESTROY or GENERATE.
    let mut state = state();
    state.published = false;
    state.earlier.clear();
}

fn reset() {
    *state() = State::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_instances_and_compares_both_native_vectors_in_order() {
        let m = Memory { base: 0 };
        let mut pixels = [1u8; STRIDE * 2];
        let mut groups = Vec::new();
        for (key, second) in [(0x0123, false), (0x0345, true)] {
            groups.push(Group::read(&m, pixels.as_ptr() as usize, 2, key, second).unwrap());
            pixels.fill(5);
        }
        let batches = Batches { groups, filtered: true };
        assert_eq!(batches.groups[0].data, [1; STRIDE * 2]);
        assert_eq!(batches.groups[1].data, [5; STRIDE * 2]);
        let records = [0usize, 0x23010002, 0, 0x45030002];
        let flags = [0u8, 1];
        let start = records.as_ptr() as usize;
        let mask = flags.as_ptr() as usize;
        let mut pair =
            Pair { records: Vector { begin: start, end: start + 32, capacity: start + 32 }, flags: Vector { begin: mask, end: mask + 2, capacity: mask + 2 } };
        pair.validate(&m, &batches, true).unwrap();
        let mut reversed = batches;
        reversed.groups.reverse();
        assert!(pair.validate(&m, &reversed, true).is_err());
        reversed.groups.reverse();
        pair.flags.end -= 1;
        assert!(pair.validate(&m, &reversed, true).is_err());
        pair.flags.end = mask;
        reversed.filtered = false;
        pair.validate(&m, &reversed, true).unwrap();
    }

    #[test]
    fn leased_tree_batches_survive_new_generation_until_the_gui_installs_it() {
        let mut state = State::default();
        let batch = || Resident { address: 5, batches: Arc::default(), transfer: Transfer::Complete };
        state.stage(batch(), true);
        let previous = state.current.as_ref().unwrap().batches.clone();
        state.stage(batch(), true);
        let skipped = Arc::downgrade(&state.current.as_ref().unwrap().batches);
        state.stage(batch(), true);
        assert!(skipped.upgrade().is_none());
        assert!(state.matching(&previous).is_ok());
        let current = state.current.as_ref().unwrap().batches.clone();
        state.installed(&current);
        assert!(state.matching(&previous).is_err());
        assert!(state.matching(&current).is_ok());
    }

    #[test]
    fn rejects_a_late_frame_even_when_the_layer_address_is_reused() {
        let previous = Arc::new(Batches::default());
        let mut state = State { current: Some(Resident { address: 5, batches: previous.clone(), transfer: Transfer::Complete }), ..State::default() };
        assert!(state.matching(&previous).is_ok());
        state.current = Some(Resident { address: 5, batches: Arc::default(), transfer: Transfer::Complete });
        assert!(state.matching(&previous).is_err());
    }

    #[test]
    fn no_partial_descriptors_or_impossible_source_lengths() {
        let m = Memory { base: 0 };
        assert!(Group::read(&m, 0, usize::MAX, 0, false).is_err());
        assert!(Vector { begin: 4, end: 20, capacity: 16 }.len(RECORD_SIZE).is_err());
        assert!(Vector { begin: 4, end: 21, capacity: 24 }.len(RECORD_SIZE).is_err());
        assert_eq!(Vector::default().len(RECORD_SIZE).unwrap(), 0);
    }
}
