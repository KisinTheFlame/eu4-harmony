//! Both map name builders finish their vertices on the stack. Copy each
//! partial write before that stack is reused. The game still chooses the
//! font, layout, page, slot, UVs and indices.
use super::{names, producing_layers, vertices};
use crate::d3d9::uploads::Ticket;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::points::{GameFunction, Point};
pub(super) const GET_RENDERER: GameFunction<0> = GameFunction::at(0x16d4da0);
pub(super) const CREATE_VERTICES: GameFunction<6> = GameFunction::at(0x16d5f20);
pub(super) const RELEASE_VERTICES: GameFunction<1> = GameFunction::at(0x16d65d0);

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

const STRIDE: usize = 20;
const PAGE_VERTICES: usize = 18_000;
const SLOT_BYTES: usize = 0xe10;
const TASK_PAGES: usize = 0x10;
const VECTOR_BYTES: usize = 0x18;
const BYTE_OFFSET: usize = 0x20;
const MODE: usize = 0x28;
const CURVED_CALL: usize = 0xfd6e8f;
const CURVED_DONE: usize = 0xfd6e95;
const STRAIGHT_CALL: usize = 0xfd77dd;
const STRAIGHT_DONE: usize = 0xfd77e3;
const RELEASE_NEXT: usize = 0xfd812e;
const FIRST_VECTOR: usize = 0x40;
const ORIGIN: usize = 0x1d4a200;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(GET_RENDERER, "48 8b 05 41 f5 d7 00 c3", "get the current graphics renderer"),
        Point::keep(CREATE_VERTICES, "48 89 5c 24 10 44 89 4c 24 20", "create a vertex buffer"),
        Point::keep(RELEASE_VERTICES, "48 85 c9 74 5b 53 48 83 ec 20", "release a vertex buffer"),
        Point::keep(0xfd549e, "48 8d 4b 40", "first page vector within a name layer").uses(&[FIRST_VECTOR]),
        Point::mid_hook(0xfd5618, "48 89 5c 24 48", "reserve a straight label page before consulting the renderer", &STRAIGHT_PAGE),
        Point::keep(0xfd561d, "ff 15 5d bc ff 00 4c 8b 15 7e bb ff 00 48 8d 0d cf 4b d7 00 48 89 4c 24 28", "straight label page renderer and source").uses(&[ORIGIN]),
        Point::keep(0xfd564d, "48 89 44 24 30", "initialize the straight label page"),
        Point::mid_hook(0xfd6fd8, "48 89 5c 24 48", "reserve a curved label page before consulting the renderer", &CURVED_PAGE),
        Point::keep(0xfd6fdd, "ff 15 9d a2 ff 00 4c 8b 15 be a1 ff 00 48 8d 0d 0f 32 d7 00 48 89 4c 24 28", "curved label page renderer and source").uses(&[ORIGIN]),
        Point::keep(0xfd700d, "48 89 44 24 30", "initialize the curved label page"),
        Point::mid_hook(0xfd6e48, "ff 15 32 a4 ff 00", "omit the renderer for staged curved vertices", &CURVED_RENDERER),
        Point::keep(0xfd6e4e, "48 8b 15 ab a3 ff 00 48 8b c8 ff d2", "select the curved upload context"),
        Point::mid_hook(0xfd778e, "ff 15 ec 9a ff 00", "omit the renderer for staged straight vertices", &STRAIGHT_RENDERER),
        Point::keep(0xfd7794, "48 8b 15 65 9a ff 00 48 8b c8 ff d2", "select the straight upload context"),
        Point::keep(0xfd5636, "c6 44 24 20 01 33 d2 44 8d 4a 14 41 b8 50 46 00 00 48 8b c8 41 ff d2", "straight name page capacity and stride").uses(&[STRIDE, PAGE_VERTICES]),
        Point::keep(0xfd6ff6, "c6 44 24 20 01 33 d2 44 8d 4a 14 41 b8 50 46 00 00 48 8b c8 41 ff d2", "curved name page capacity and stride").uses(&[STRIDE, PAGE_VERTICES]),
        Point::keep(
            0xfd6e5a,
            "49 8b 54 24 10 44 0f bf 57 20 49 c1 e2 05 4c 03 12 49 8b 12 0f bf 4f 22 44 69 d1 10 0e 00 00 c7 44 24 28 01 00 00 00 44 89 54 24 20 45 8b ce",
            "curved name task pages, vertex buffer, byte offset, lock mode and count",
        ).uses(&[TASK_PAGES, SLOT_BYTES, BYTE_OFFSET, MODE]),
        Point::mid_hook(0xfd6e89, "4c 8b c3 48 8b c8", "capture the curved map name vertices", &CURVED),
        Point::keep(CURVED_CALL, "ff 15 fb a2 ff 00", "upload the curved name slot"),
        Point::keep(CURVED_DONE, "90 48 8d 8d 90 00 00 00", "destroy the temporary curved name strings"),
        Point::keep(
            0xfd77a0,
            "0f bf 4d 22 4c 8d 43 04 44 0f bf 5d 20 45 8b ce 48 8b bd 40 01 00 00 44 69 d1 10 0e 00 00 49 c1 e3 05 c7 44 24 28 01 00 00 00 48 8b 4f 70 44 89 54 24 20 48 8b 11",
            "straight name vertices, count, pages, byte offset and lock mode",
        ).uses(&[SLOT_BYTES, BYTE_OFFSET, MODE]),
        Point::mid_hook(0xfd77d6, "48 8b c8 49 8b 14 13", "capture the straight map name vertices", &STRAIGHT),
        Point::keep(STRAIGHT_CALL, "ff 15 ad 99 ff 00", "upload the straight name slot"),
        Point::keep(STRAIGHT_DONE, "48 8b 4f 78 4c 8d 45 00", "append the straight name draw record"),
        Point::keep(0xfd810c, "4c 8b f9 48 8b 89 90 00 00 00 48 85 c9 74 05 e8 a0 b8 73 00 49 8d 7f 48", "wait for the name task and select the first page vector end"),
        Point::mid_hook(0xfd8124, "48 ba cd cc cc cc cc cc cc cc", "retire both sets of map name pages before release", &RELEASE),
        Point::keep(RELEASE_NEXT, "41 bc 02 00 00 00 45 33 ed", "release both name page vectors"),
        Point::keep(0xfd81f0, "48 8b 5f f8 48 03 de 48 8b 0b 48 85 c9 74 09 ff 15 83 8f ff 00", "read the page vector at rdi minus one pointer and release its buffers"),
        Point::keep(0xfd8249, "48 83 c7 18 49 83 ec 01 0f 85 e9 fe ff ff", "advance to the next name page vector").uses(&[VECTOR_BYTES]),
    ]
}

// Native allocation appends a wrapper followed by a free-slot vector. A
// null wrapper is an unbacked page that the native release loop skips.
// The allocation can move, so keep only the header and page number.
fn reserve(ctx: &mut MidContext) -> bool {
    unsafe { *(ctx.stack_addr(0x48) as *mut usize) = ctx.rbx };
    if producing_layers() {
        ctx.rax = 0;
        return true;
    }
    false
}

mid_hook! {
    STRAIGHT_PAGE(ctx) -> Native = 0xfd561d, Append = 0xfd564d => {
        if reserve(ctx) { Exit::Append } else { Exit::Native }
    }
}

mid_hook! {
    CURVED_PAGE(ctx) -> Native = 0xfd6fdd, Append = 0xfd700d => {
        if reserve(ctx) { Exit::Append } else { Exit::Native }
    }
}

mid_hook! {
    CURVED_RENDERER(ctx) -> Native = 0xfd6e4e, Stage = 0xfd6e5a => {
        if producing_layers() { return Exit::Stage; }
        ctx.rax = GET_RENDERER.call(&eu4_harmony_core_native::hooked_memory(), []).unwrap_or_default();
        Exit::Native
    }
}

mid_hook! {
    STRAIGHT_RENDERER(ctx) -> Native = 0xfd7794, Stage = 0xfd77a0 => {
        if producing_layers() { return Exit::Stage; }
        ctx.rax = GET_RENDERER.call(&eu4_harmony_core_native::hooked_memory(), []).unwrap_or_default();
        Exit::Native
    }
}

fn create_page(m: &Memory) -> Result<usize> {
    let renderer = GET_RENDERER.call(m, [])?;
    let handle = CREATE_VERTICES.call(m, [renderer, 0, PAGE_VERTICES, STRIDE, 1, m.at(ORIGIN)])?;
    if handle == 0 {
        return Err("map label page allocation failed".into());
    }
    if let Err(error) = validate_page(m, handle) {
        release_page(m, handle);
        return Err(error);
    }
    Ok(handle)
}

fn validate_page(m: &Memory, handle: usize) -> Result<()> {
    if vertices::capacity(m, handle, STRIDE)? != PAGE_VERTICES * STRIDE {
        return Err("map name vertex buffer unavailable".into());
    }
    Ok(())
}

fn release_page(m: &Memory, handle: usize) {
    if handle != 0 {
        if let Err(e) = RELEASE_VERTICES.call(m, [handle]) {
            log_once!("drawing: releasing map label page failed: {e}");
        }
    }
}

// The main thread can submit a full batch before continuing. Simulation
// instead bounds pending data by the number of live slots.
const MAX_WRITES: usize = 8192;

struct Write {
    first_byte: usize,
    data: Vec<u8>,
    #[cfg(feature = "dev")]
    curved: bool,
}

// Only the renderer keeps the handles. The address of the vector itself
// survives page array growth and identifies which layer releases the page.
#[derive(Clone, Copy)]
struct Target {
    pages: usize,
    handle: usize,
    page: usize,
}

impl Target {
    fn upload(self, m: &Memory, write: &Write) -> Result<Ticket> {
        validate_page(m, self.handle)?;
        vertices::update(m, self.handle, write.first_byte, STRIDE, &write.data, 1)
    }
}

struct Upload {
    target: Target,
    write: Arc<Write>,
    ticket: Option<Ticket>,
}

enum Builder {
    Curved { task: usize },
    Straight { pages: usize },
}

impl Upload {
    fn copy(m: &Memory, builder: Builder, handle: usize, source: usize, count: usize, first_byte: usize) -> Result<Self> {
        let pages = match builder {
            Builder::Curved { task } => m.ptr(task + TASK_PAGES)?,
            Builder::Straight { pages } => pages,
        };
        if pages == 0
            || count == 0
            || count > SLOT_BYTES / STRIDE
            || !count.is_multiple_of(4)
            || !first_byte.is_multiple_of(SLOT_BYTES)
            || first_byte >= PAGE_VERTICES * STRIDE
        {
            return Err("invalid map name vertex slot".into());
        }
        let target = Target { pages, handle, page: 0 };
        let data = m.bytes(source, count * STRIDE)?;
        #[cfg(feature = "dev")]
        if data != m.bytes(source, count * STRIDE)? {
            return Err("map name vertices changed during capture".into());
        }
        let write = Arc::new(Write {
            first_byte,
            data,
            #[cfg(feature = "dev")]
            curved: matches!(builder, Builder::Curved { .. }),
        });
        Ok(Self { target, write, ticket: None })
    }
}

#[derive(Default)]
pub(super) struct Snapshot {
    revision: u64,
    writes: Vec<Arc<Write>>,
}

#[derive(Default)]
struct State {
    revision: u64,
    published: u64,
    queue: VecDeque<Upload>,
    scheduled: usize,
    retry: bool,
    layers: Vec<usize>,
    tainted_native_layers: BTreeSet<usize>,
    page_counts: BTreeMap<usize, usize>,
    owned_pages: BTreeMap<usize, Vec<usize>>,
    owned_layers: BTreeMap<usize, [usize; 3]>,
    retired_pages: Vec<usize>,
    retired_layers: Vec<[usize; 3]>,
}

impl State {
    // Earlier entries may overlap later ones in a page. On failure replay
    // the whole suffix, in order, even if a later entry already succeeded.
    fn poll(&mut self) {
        while let Some(ticket) = self.queue.front().and_then(|upload| upload.ticket.as_ref()) {
            match ticket.result() {
                None => return,
                Some(true) => {
                    self.queue.pop_front();
                    self.scheduled -= 1;
                }
                Some(false) => {
                    for upload in self.queue.iter_mut().take(self.scheduled) {
                        upload.ticket = None;
                    }
                    self.scheduled = 0;
                    self.retry = true;
                    return;
                }
            }
        }
    }

    fn retain(&mut self, keep: impl Fn(&Upload) -> bool) {
        self.changed();
        self.queue.retain(keep);
        self.scheduled = self.queue.iter().take_while(|u| u.ticket.is_some()).count();
        self.retry &= self.scheduled < self.queue.len();
    }

    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn push(&mut self, upload: Upload) -> bool {
        self.poll();
        if self.queue.len() >= MAX_WRITES {
            return false;
        }
        self.changed();
        self.queue.push_back(upload);
        true
    }

    // The constructor and initial layout can run before the first publication.
    // Move their handles once on the world owner, preserving existing vertices.
    fn take_initial(&mut self, m: &Memory, layer: usize) -> Result<()> {
        if self.owned_layers.contains_key(&layer) {
            return Ok(());
        }
        let slots = [layer, layer + names::STATE, layer + names::BLEND];
        let handles = [m.ptr(slots[0])?, m.ptr(slots[1])?, m.ptr(slots[2])?];
        if handles == [0; 3] {
            return Ok(());
        }
        if handles.contains(&0) {
            return Err("incomplete initial map label resources".into());
        }
        for pages in [layer + FIRST_VECTOR, layer + FIRST_VECTOR + VECTOR_BYTES] {
            let start = m.ptr(pages)?;
            let count = eu4_harmony_core_native::containers::span(start, m.ptr(pages + 8)?, names::GROUP, i16::MAX as usize + 1)?;
            let owned = self.owned_pages.entry(pages).or_default();
            for page in owned.len()..count {
                let slot = start + page * names::GROUP;
                let handle = m.ptr(slot)?;
                if handle == 0 {
                    // Staged appends follow the pages allocated during loading.
                    break;
                }
                m.write(slot, &0usize.to_ne_bytes())?;
                owned.push(handle);
            }
        }
        for slot in slots {
            m.write(slot, &0usize.to_ne_bytes())?;
        }
        self.owned_layers.insert(layer, handles);
        self.tainted_native_layers.insert(layer);
        self.layers.retain(|&l| l != layer);
        self.changed();
        Ok(())
    }

    fn require_pages(&mut self, pages: usize, count: usize) -> bool {
        let needed = self.page_counts.entry(pages).or_default();
        if count <= *needed {
            return false;
        }
        *needed = count;
        count > self.owned_pages.get(&pages).map_or(0, Vec::len)
    }

    fn defer_layer(&mut self, layer: usize) {
        self.tainted_native_layers.insert(layer);
        if !self.owned_layers.contains_key(&layer) && !self.layers.contains(&layer) {
            self.layers.push(layer);
            self.changed();
        }
    }

    fn note_layer_pages(&mut self, layer: usize, pages: usize, count: usize) {
        self.defer_layer(layer);
        if self.require_pages(pages, count) {
            self.changed();
        }
    }

    fn stage(&mut self, upload: Upload) {
        if upload.target.handle == 0 {
            self.require_pages(upload.target.pages, upload.target.page + 1);
        }
        self.changed();
        self.queue.push_back(upload);
        // A skipped publication can leave several fills of the same slot.
        // Only the last fill is drawn, even if the new label is shorter.
        if self.queue.len().is_multiple_of(MAX_WRITES) {
            self.poll();
            let mut seen = std::collections::HashSet::new();
            let mut retained = VecDeque::new();
            for item in self.queue.drain(self.scheduled..).rev() {
                let target = item.target;
                if seen.insert((target.pages, target.handle, target.page, item.write.first_byte)) {
                    retained.push_front(item);
                }
            }
            self.queue.append(&mut retained);
        }
    }

    fn retire(&mut self, first: usize) {
        let layer = first.wrapping_sub(FIRST_VECTOR);
        let banks = [first, first + VECTOR_BYTES];
        let mut changed = self.layers.contains(&layer);
        self.tainted_native_layers.remove(&layer);
        self.layers.retain(|&l| l != layer);
        for pages in banks {
            changed |= self.page_counts.remove(&pages).is_some();
            if let Some(handles) = self.owned_pages.remove(&pages) {
                self.retired_pages.extend(handles);
                changed = true;
            }
        }
        if let Some(handles) = self.owned_layers.remove(&layer) {
            self.retired_layers.push(handles);
            changed = true;
        }
        // Releasing a temporary layer also reaches this site. It must not
        // invalidate the publication we are about to submit.
        if changed || self.queue.iter().any(|u| banks.contains(&u.target.pages)) {
            self.retain(|u| !banks.contains(&u.target.pages));
        }
    }

    fn has_staged_layer(&self, layer: usize) -> bool {
        let banks = [layer + FIRST_VECTOR, layer + FIRST_VECTOR + VECTOR_BYTES];
        self.tainted_native_layers.contains(&layer)
            || self.owned_layers.contains_key(&layer)
            || self.layers.contains(&layer)
            || banks.into_iter().any(|p| self.owned_pages.contains_key(&p) || self.page_counts.contains_key(&p))
    }

    fn reset(&mut self) {
        self.retired_pages.extend(std::mem::take(&mut self.owned_pages).into_values().flatten());
        self.retired_layers.extend(std::mem::take(&mut self.owned_layers).into_values());
        *self = Self {
            revision: self.revision.wrapping_add(1),
            published: self.published,
            tainted_native_layers: std::mem::take(&mut self.tainted_native_layers),
            retired_pages: std::mem::take(&mut self.retired_pages),
            retired_layers: std::mem::take(&mut self.retired_layers),
            ..Self::default()
        };
    }

    // A direct write can follow a failed flush. Never replay older contents
    // over a slot that the game has since assigned to a different label.
    fn native(&mut self, handle: usize, first: usize, count: usize) {
        let end = first + count * STRIDE;
        self.retain(|u| u.target.handle != handle || u.write.first_byte >= end || u.write.first_byte + u.write.data.len() <= first);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { revision: self.revision, writes: self.queue.iter().map(|u| u.write.clone()).collect() }
    }

    fn capture(&mut self) -> Snapshot {
        self.poll();
        self.published = self.revision;
        self.snapshot()
    }

    fn missing_pages(&self) -> Option<(usize, usize)> {
        self.page_counts.iter().find_map(|(&pages, &count)| (count > self.owned_pages.get(&pages).map_or(0, Vec::len)).then_some((pages, count)))
    }

    fn waiting(&mut self, unpublished_only: bool) -> Option<Snapshot> {
        self.poll();
        let resources = !unpublished_only && (!self.retired_pages.is_empty() || !self.retired_layers.is_empty() || self.missing_pages().is_some());
        if (!resources && self.layers.is_empty() && self.scheduled == self.queue.len()) || (unpublished_only && (self.retry || self.published == self.revision))
        {
            return None;
        }
        Some(self.snapshot())
    }

    // Each successful upload removes one entry. A retry may use either
    // the original frame or a later capture of the unsubmitted suffix.
    fn next<'a>(&self, frame: &'a Snapshot) -> Result<Option<(Target, &'a Write)>> {
        if self.revision != frame.revision {
            return Err("map name vertices superseded".into());
        }
        let Some(front) = self.queue.get(self.scheduled) else { return Ok(None) };
        let index = frame.writes.len().checked_sub(self.queue.len() - self.scheduled).ok_or("incomplete name vertex batch")?;
        let write = &frame.writes[index];
        if !Arc::ptr_eq(write, &front.write) {
            return Err("map name vertex order changed".into());
        }
        let mut target = front.target;
        if target.handle == 0 {
            target.handle = self.owned_pages.get(&target.pages).and_then(|v| v.get(target.page)).copied().ok_or("missing staged label page")?;
        }
        Ok(Some((target, write)))
    }
}

#[derive(Default)]
struct Store(Mutex<State>);

impl Store {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn current(&self, revision: u64) -> Result<MutexGuard<'_, State>> {
        let state = self.lock();
        if state.revision != revision {
            return Err("retired map label resources".into());
        }
        Ok(state)
    }

    fn layer(&self, revision: u64, layer: usize, create: impl FnOnce() -> Result<[usize; 3]>) -> Result<[usize; 3]> {
        if let Some(handles) = self.current(revision)?.owned_layers.get(&layer) {
            return Ok(*handles);
        }
        let handles = create()?;
        let mut state = self.lock();
        if state.revision != revision || state.owned_layers.contains_key(&layer) {
            state.retired_layers.push(handles);
            return Err("map label layer changed during creation".into());
        }
        state.owned_layers.insert(layer, handles);
        state.layers.retain(|&l| l != layer);
        Ok(handles)
    }

    fn materialize(&self, revision: u64, pages: usize, count: usize, mut create: impl FnMut() -> Result<usize>) -> Result<()> {
        let mut len = self.current(revision)?.owned_pages.get(&pages).map_or(0, Vec::len);
        while len < count {
            let handle = create()?;
            let mut state = self.lock();
            if state.revision != revision || state.owned_pages.get(&pages).map_or(0, Vec::len) != len {
                state.retired_pages.push(handle);
                return Err("map label pages changed during creation".into());
            }
            state.owned_pages.entry(pages).or_default().push(handle);
            len += 1;
        }
        Ok(())
    }

    fn submit(&self, frame: &Snapshot, mut upload: impl FnMut(Target, &Write) -> Result<Ticket>) -> Result<()> {
        self.lock().poll();
        loop {
            let Some((target, write)) = self.lock().next(frame)? else { return Ok(()) };
            // No lock across device calls. A reset or a nested submit
            // must never acknowledge the next upload on the same page.
            let result = upload(target, write);
            let mut state = self.lock();
            let index = state.scheduled;
            if state.revision != frame.revision || state.queue.get(index).is_none_or(|u| !std::ptr::eq(u.write.as_ref(), write)) {
                return Err("map name vertices retired during upload".into());
            }
            state.retry = result.is_err();
            let ticket = result?;
            if index == 0 && ticket.result() == Some(true) {
                state.queue.pop_front();
            } else {
                state.queue[index].ticket = Some(ticket);
                state.scheduled += 1;
            }
        }
    }
}

static STORE: LazyLock<Store> = LazyLock::new(Store::default);

pub(super) fn defer_layer(layer: usize) {
    STORE.lock().defer_layer(layer);
}

pub(super) fn take_initial(m: &Memory, layer: usize) -> Result<()> {
    debug_assert!(producing_layers());
    STORE.lock().take_initial(m, layer)
}

pub(super) fn note_layer_pages(layer: usize, pages: usize, count: usize) {
    STORE.lock().note_layer_pages(layer, pages, count);
}

pub(super) fn layer_resources(m: &Memory, layer: usize) -> Result<[usize; 3]> {
    if !super::on_main() {
        return Err("map label binding requires the main thread".into());
    }
    let revision = STORE.lock().revision;
    STORE.layer(revision, layer, || names::ensure_owned_layer(m))
}

pub(super) fn page_handles(m: &Memory, pages: usize, count: usize) -> Result<Vec<usize>> {
    if !super::on_main() {
        return Err("map label binding requires the main thread".into());
    }
    let revision = STORE.lock().revision;
    STORE.materialize(revision, pages, count, || create_page(m))?;
    let state = STORE.current(revision)?;
    Ok(state.owned_pages.get(&pages).map_or(&[][..], Vec::as_slice)[..count].to_vec())
}

fn drain_retired(m: &Memory) {
    if !super::on_main() {
        return;
    }
    let (pages, layers) = {
        let mut state = STORE.lock();
        (std::mem::take(&mut state.retired_pages), std::mem::take(&mut state.retired_layers))
    };
    for handle in pages {
        release_page(m, handle);
    }
    for handles in layers {
        names::release_owned_layer(m, handles);
    }
}

pub(super) fn capture() -> Snapshot {
    STORE.lock().capture()
}

impl Snapshot {
    pub(super) fn is_current(&self) -> bool {
        STORE.lock().revision == self.revision
    }

    pub(super) fn submit(&self, m: &Memory) -> Result<()> {
        if !super::on_main() {
            return Err("map labels require main thread submission".into());
        }
        drain_retired(m);
        loop {
            let layer = STORE.current(self.revision)?.layers.last().copied();
            let Some(layer) = layer else { break };
            STORE.layer(self.revision, layer, || names::ensure_owned_layer(m))?;
        }
        loop {
            let pending = STORE.current(self.revision)?.missing_pages();
            let Some((pages, count)) = pending else { break };
            STORE.materialize(self.revision, pages, count, || create_page(m))?;
        }
        #[cfg(feature = "dev")]
        let (mut curved, mut straight) = (0, 0);
        STORE.submit(self, |target, write| {
            let ticket = target.upload(m, write)?;
            #[cfg(feature = "dev")]
            if write.curved {
                curved += 1;
            } else {
                straight += 1;
            }
            Ok(ticket)
        })?;
        #[cfg(feature = "dev")]
        if curved + straight != 0 {
            log!("drawing: map name vertices matched the native fill and submitted, curved={curved} straight={straight}");
        }
        Ok(())
    }
}

pub(super) fn superseded() -> bool {
    let state = STORE.lock();
    state.revision != state.published
}

pub(super) fn retrying() -> bool {
    let mut state = STORE.lock();
    state.poll();
    state.retry
}

fn flush(m: &Memory, unpublished_only: bool) {
    let waiting = STORE.lock().waiting(unpublished_only);
    if let Some(frame) = waiting {
        if let Err(e) = frame.submit(m) {
            log_once!("drawing: inline map name upload failed: {e}");
        }
    }
}

pub(super) fn flush_inline(m: &Memory) {
    flush(m, false);
}

pub(super) fn flush_unpublished(m: &Memory) {
    flush(m, true);
}

pub(super) fn before_rebuild(m: &Memory) {
    if super::on_main() {
        flush_inline(m);
    }
    // A rebuild may remove every label without uploading anything.
    STORE.lock().changed();
}

pub(super) fn release_staged_map_layers(m: &Memory) {
    PREPARING.set(false);
    if !super::on_main() {
        if !STORE.lock().tainted_native_layers.is_empty() {
            super::FORCE_MAP_NAMES_REBUILD.store(true, std::sync::atomic::Ordering::Release);
        }
        reset();
        return;
    }
    let map =
        m.ptr(m.at(super::APP)).ok().filter(|&app| app != 0).and_then(|app| m.ptr(app + eu4_harmony_core_native::objects::Application::MAP).ok()).unwrap_or(0);
    let mut released_any = false;
    let mut released_country = false;
    if map != 0 {
        let country_layer = map + names::COUNTRY;
        let staged_layers: Vec<usize> = {
            let state = STORE.lock();
            [map + names::LOCAL, country_layer].into_iter().filter(|&layer| state.has_staged_layer(layer)).collect()
        };
        for layer in staged_layers {
            names::release_native_layer(m, layer);
            STORE.lock().tainted_native_layers.remove(&layer);
            released_any = true;
            released_country |= layer == country_layer;
        }
    }
    STORE.lock().reset();
    drain_retired(m);
    if released_country {
        use eu4_harmony_core_native::objects::GraphicalMap;
        let _ = m.write(map + GraphicalMap::NAMES_LEVEL, &GraphicalMap::NO_NAMES_LEVEL.to_ne_bytes());
    }
    if released_any {
        let _ = m.write(map + eu4_harmony_core_native::objects::GraphicalMap::NAMES_DUE, &[1]);
        super::FORCE_MAP_NAMES_REBUILD.store(true, std::sync::atomic::Ordering::Release);
    }
}

pub(super) fn reset() {
    PREPARING.set(false);
    STORE.lock().reset();
    if super::on_main() {
        if let Some(m) = eu4_harmony_core_native::memory() {
            drain_retired(m);
        }
    }
}

thread_local! {
    static PREPARING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn prepare<R>(run: impl FnOnce() -> R) -> R {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            PREPARING.set(self.0 && PREPARING.get());
        }
    }
    let _guard = Guard(PREPARING.replace(true));
    run()
}

fn collect(ctx: &MidContext, builder: Builder) -> bool {
    // Both sites just wrote these two DWORD arguments in the current frame.
    let first = unsafe { *(ctx.stack_addr(BYTE_OFFSET as isize) as *const u32) } as usize;
    let mode = unsafe { *(ctx.stack_addr(MODE as isize) as *const u32) };
    let count = ctx.r9d() as usize;
    let staging = producing_layers();
    if PREPARING.get() && (staging || super::on_main()) && mode == 1 {
        let m = eu4_harmony_core_native::hooked_memory();
        let page = if staging || ctx.rdx == 0 {
            match builder {
                Builder::Curved { .. } => unsafe { *((ctx.rdi + 0x20) as *const u16) as usize },
                Builder::Straight { .. } => ctx.r11 / names::GROUP,
            }
        } else {
            0
        };
        if staging && page > i16::MAX as usize {
            log_once!("drawing: invalid staged map name page");
            return true;
        }
        match Upload::copy(&m, builder, if staging { 0 } else { ctx.rdx }, ctx.r8, count, first) {
            Ok(mut upload) => {
                upload.target.page = page;
                let mut state = STORE.lock();
                if staging {
                    state.stage(upload);
                    return true;
                }
                if state.push(upload) {
                    // Include this write before entering the driver. A
                    // nested release can then retire the entire batch.
                    let full = state.queue.len() == MAX_WRITES;
                    drop(state);
                    if full {
                        flush_inline(&m);
                    }
                    return true;
                }
            }
            Err(e) => {
                if staging {
                    log_once!("drawing: invalid staged map name upload: {e}");
                    return true;
                }
                log_once!("drawing: using native map name upload: {e}");
                flush_inline(&m);
            }
        }
    }
    if staging {
        return true;
    }
    STORE.lock().native(ctx.rdx, first, count);
    false
}

mid_hook! {
    CURVED(ctx) -> Native = CURVED_CALL, Done = CURVED_DONE => {
        ctx.r8 = ctx.rbx;
        ctx.rcx = ctx.rax;
        if collect(ctx, Builder::Curved { task: ctx.r12 }) { Exit::Done } else { Exit::Native }
    }
}

mid_hook! {
    STRAIGHT(ctx) -> Native = STRAIGHT_CALL, Done = STRAIGHT_DONE => {
        let pages = ctx.rcx;
        ctx.rcx = ctx.rax;
        ctx.rdx = if producing_layers() { 0 } else { unsafe { *(ctx.r11.wrapping_add(ctx.rdx) as *const usize) } };
        if collect(ctx, Builder::Straight { pages }) { Exit::Done } else { Exit::Native }
    }
}

mid_hook! {
    RELEASE(ctx) -> Next = RELEASE_NEXT => {
        ctx.rdx = 0xcccc_cccc_cccc_cccd;
        let first = ctx.rdi - size_of::<usize>();
        STORE.lock().retire(first);
        names::invalidate_layer(first.wrapping_sub(FIRST_VECTOR));
        Exit::Next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(pages: usize, slot: usize, value: u8, count: usize) -> Upload {
        let target = Target { pages, handle: pages + 1, page: 0 };
        let write = Arc::new(Write {
            first_byte: slot * SLOT_BYTES,
            data: vec![value; count * STRIDE],
            #[cfg(feature = "dev")]
            curved: false,
        });
        Upload { target, write, ticket: None }
    }

    #[test]
    fn staged_page_survives_vector_growth_and_only_the_submitter_allocates() {
        let m = Memory { base: 0 };
        let mut layer = [0usize; 19];
        let address = layer.as_ptr() as usize;
        let pages = address + FIRST_VECTOR;
        let old = [0usize; 8];
        layer[8] = old.as_ptr() as usize;
        layer[9] = layer[8] + size_of_val(&old);
        let mut source = [23u8; STRIDE * 4];
        let store = Store::default();
        let mut staged = Upload::copy(&m, Builder::Straight { pages }, 0, source.as_ptr() as usize, 4, 0).unwrap();
        staged.target.page = 1;
        store.lock().stage(staged);
        source.fill(0);
        assert_eq!(store.lock().page_counts[&pages], 2);
        let grown = [0usize; 12];
        layer[8] = grown.as_ptr() as usize;
        layer[9] = layer[8] + size_of_val(&grown);
        let original = layer;
        store.lock().note_layer_pages(address, pages, 3);
        let frame = store.lock().capture();
        assert!(store.lock().next(&frame).is_err());
        let resources = [77, 78, 79];
        assert_eq!(store.layer(frame.revision, address, || Ok(resources)).unwrap(), resources);
        assert_eq!(store.layer(frame.revision, address, || panic!()).unwrap(), resources);
        assert!(store.lock().waiting(false).is_some());
        let mut created = 100;
        store
            .materialize(frame.revision, pages, 3, || {
                created += 1;
                Ok(created)
            })
            .unwrap();
        store.materialize(frame.revision, pages, 3, || panic!()).unwrap();
        store.lock().note_layer_pages(address, pages, 3);
        store
            .submit(&frame, |target, write| {
                assert_eq!(target.handle, 102);
                assert_eq!(write.data, [23; STRIDE * 4]);
                Ok(Ticket::default())
            })
            .unwrap();
        assert_eq!(layer, original);
        assert_eq!(old, [0; 8]);
        assert_eq!(grown, [0; 12]);
        let mut state = store.lock();
        assert!(state.waiting(false).is_none());
        state.retire(0x1000);
        assert_eq!(state.revision, frame.revision);
        state.retire(pages);
        assert!(state.owned_pages.is_empty() && state.owned_layers.is_empty() && state.page_counts.is_empty());
        assert_eq!(state.retired_pages, [101, 102, 103]);
        assert_eq!(state.retired_layers, [resources]);
        assert!(state.waiting(false).is_some());
        assert!(state.waiting(true).is_none());
    }

    #[test]
    fn initial_handles_move_from_both_banks_and_survive_until_reset() {
        let m = Memory { base: 0 };
        let mut layer = [0usize; 19];
        let address = layer.as_mut_ptr() as usize;
        let mut first = [11usize, 1, 2, 3, 0, 0, 0, 0];
        let mut second = [12usize, 4, 5, 6];
        layer[0] = 7;
        layer[16] = 8;
        layer[17] = 9;
        layer[8] = first.as_mut_ptr() as usize;
        layer[9] = layer[8] + size_of_val(&first);
        layer[11] = second.as_mut_ptr() as usize;
        layer[12] = layer[11] + size_of_val(&second);
        let mut state = State::default();
        state.defer_layer(address);
        state.take_initial(&m, address).unwrap();
        assert_eq!([layer[0], layer[16], layer[17]], [0; 3]);
        assert_eq!(first, [0, 1, 2, 3, 0, 0, 0, 0]);
        assert_eq!(second, [0, 4, 5, 6]);
        assert!(state.layers.is_empty());
        assert_eq!(state.owned_layers[&address], [7, 8, 9]);
        assert_eq!(state.owned_pages[&(address + FIRST_VECTOR)], [11]);
        assert_eq!(state.owned_pages[&(address + FIRST_VECTOR + VECTOR_BYTES)], [12]);
        state.reset();
        state.reset();
        assert_eq!(state.retired_pages, [11, 12]);
        assert_eq!(state.retired_layers, [[7, 8, 9]]);
    }

    #[test]
    fn changed_revision_retires_resources_allocated_without_the_store_lock() {
        let store = Store::default();
        let layer = 0x1000;
        let pages = layer + FIRST_VECTOR;
        store.lock().note_layer_pages(layer, pages, 1);
        let frame = store.lock().capture();
        assert!(store
            .layer(frame.revision, layer, || {
                store.lock().retire(pages);
                Ok([11, 12, 13])
            })
            .is_err());
        store.lock().note_layer_pages(layer, pages, 1);
        let frame = store.lock().capture();
        assert!(store
            .materialize(frame.revision, pages, 1, || {
                store.lock().reset();
                Ok(14)
            })
            .is_err());
        let state = store.lock();
        assert!(state.owned_layers.is_empty() && state.owned_pages.is_empty());
        assert_eq!(state.retired_layers, [[11, 12, 13]]);
        assert_eq!(state.retired_pages, [14]);
    }

    #[test]
    fn unsubmitted_layers_retire_with_both_page_vectors() {
        let mut state = State::default();
        state.layers.extend([32, 192]);
        state.stage(upload(32 + FIRST_VECTOR, 0, 1, 4));
        state.stage(upload(32 + FIRST_VECTOR + VECTOR_BYTES, 1, 2, 4));
        state.retire(32 + FIRST_VECTOR);
        assert_eq!(state.layers, [192]);
        assert!(state.queue.is_empty());
        assert!(state.waiting(false).is_some());
        state.retire(192 + FIRST_VECTOR);
        assert!(state.waiting(false).is_none());
    }

    #[test]
    fn both_builders_copy_the_last_slot_before_the_stack_is_reused() {
        let m = Memory { base: 0 };
        let wrapper = [17, STRIDE | (PAGE_VERTICES << 32), 0];
        let task = [0usize, 0, 42];
        let handle = wrapper.as_ptr() as usize;
        let mut scratch = [23u8; SLOT_BYTES];
        let first = 99 * SLOT_BYTES;
        for builder in [Builder::Curved { task: task.as_ptr() as usize }, Builder::Straight { pages: 42 }] {
            scratch.fill(31);
            let upload = Upload::copy(&m, builder, handle, scratch.as_ptr() as usize, 180, first).unwrap();
            scratch.fill(0);
            assert_eq!(upload.target.pages, 42);
            assert_eq!(upload.target.handle, handle);
            validate_page(&m, handle).unwrap();
            assert_eq!(upload.write.first_byte, first);
            assert_eq!(upload.write.data, [31; SLOT_BYTES]);
        }
        for (count, offset) in [(0, 0), (3, 0), (184, 0), (4, first + 1), (4, first + SLOT_BYTES), (usize::MAX, 0)] {
            assert!(Upload::copy(&m, Builder::Straight { pages: 42 }, handle, scratch.as_ptr() as usize, count, offset).is_err());
        }
    }

    #[test]
    fn repeated_slots_replay_in_order_and_a_paused_frame_does_not_replay_twice() {
        let store = Store::default();
        let empty = store.lock().capture();
        assert!(store.lock().push(upload(5, 0, 1, 8)));
        assert!(store.lock().push(upload(5, 0, 2, 4)));
        assert!(store.submit(&empty, |_, _| panic!("stale empty frame")).is_err());
        let frame = store.lock().capture();
        assert!(store.lock().waiting(true).is_none());
        let mut page = [0; STRIDE * 8];
        store
            .submit(&frame, |_, w| {
                page[w.first_byte..w.first_byte + w.data.len()].copy_from_slice(&w.data);
                Ok(Ticket::default())
            })
            .unwrap();
        assert_eq!(&page[..4 * STRIDE], &[2; 4 * STRIDE]);
        assert_eq!(&page[4 * STRIDE..], &[1; 4 * STRIDE]);
        store.submit(&frame, |_, _| panic!("duplicate paused upload")).unwrap();
        assert!(store.lock().waiting(false).is_none());
    }

    #[test]
    fn late_failure_replays_the_suffix_including_newer_writes_to_the_same_slot() {
        let store = Store::default();
        for value in 1..=3 {
            store.lock().push(upload(7, 0, value, 4));
        }
        let frame = store.lock().capture();
        let mut reports = Vec::new();
        store
            .submit(&frame, |_, _| {
                let (ticket, report) = Ticket::deferred();
                reports.push(report);
                Ok(ticket)
            })
            .unwrap();
        store.submit(&frame, |_, _| panic!("duplicated in-flight write")).unwrap();
        for (report, success) in reports.into_iter().zip([true, false, true]) {
            report(success);
        }
        let mut replay = Vec::new();
        store
            .submit(&frame, |_, write| {
                replay.push(write.data[0]);
                Ok(Ticket::default())
            })
            .unwrap();
        assert_eq!(replay, [2, 3]);
        assert!(store.lock().queue.is_empty());
    }

    #[test]
    fn skipped_draws_retain_only_the_unsubmitted_suffix_on_failure() {
        let store = Store::default();
        for value in 1..=3 {
            assert!(store.lock().push(upload(7, 3, value, 4)));
        }
        let frame = store.lock().waiting(true).unwrap();
        let mut values = Vec::new();
        assert!(store
            .submit(&frame, |_, w| {
                values.push(w.data[0]);
                if w.data[0] == 2 {
                    Err("device lost".into())
                } else {
                    Ok(Ticket::default())
                }
            })
            .is_err());
        assert!(store.lock().retry);
        assert!(store.lock().waiting(true).is_none());
        let retry = store.lock().waiting(false).unwrap();
        assert_eq!(retry.writes.len(), 2);
        assert!(Arc::ptr_eq(&retry.writes[0], &frame.writes[1]));
        store
            .submit(&retry, |_, w| {
                values.push(w.data[0]);
                Ok(Ticket::default())
            })
            .unwrap();
        assert_eq!(values, [1, 2, 2, 3]);
        assert!(!store.lock().retry);
        store.submit(&frame, |_, _| panic!("already recovered")).unwrap();
    }

    #[test]
    fn synchronous_writes_after_failure_protect_new_labels_and_keep_other_slots() {
        let store = Store::default();
        assert!(store.lock().push(upload(5, 0, 1, 8)));
        assert!(store.lock().push(upload(5, 1, 2, 4)));
        assert!(store.lock().push(upload(15, 0, 3, 4)));
        let frame = store.lock().capture();
        assert!(store.submit(&frame, |_, _| Err("device lost".into())).is_err());
        store.lock().native(6, 0, 4);
        assert!(store.submit(&frame, |_, _| panic!("superseded frame")).is_err());
        let retry = store.lock().waiting(false).unwrap();
        assert_eq!(retry.writes.len(), 2);
        assert_eq!(retry.writes[0].data[0], 2);
        assert_eq!(retry.writes[1].data[0], 3);
        store.lock().native(6, SLOT_BYTES, 4);
        store.lock().native(16, 0, 4);
        assert!(!store.lock().retry);
    }

    #[test]
    fn retirement_during_submit_clears_both_vectors_and_preserves_the_other_layer() {
        let store = Store::default();
        assert!(store.lock().push(upload(7, 0, 1, 4)));
        assert!(store.lock().push(upload(7 + VECTOR_BYTES, 0, 2, 4)));
        assert!(store.lock().push(upload(77, 0, 3, 4)));
        let frame = store.lock().capture();
        assert!(store
            .submit(&frame, |_, _| {
                store.lock().retire(7);
                assert!(store.lock().push(upload(7, 0, 4, 4)));
                Ok(Ticket::default())
            })
            .is_err());
        assert!(store.submit(&frame, |_, _| panic!("recycled handle")).is_err());
        let current = store.lock().capture();
        assert_eq!(current.writes.len(), 2);
        assert_eq!(current.writes[0].data[0], 3);
        assert_eq!(current.writes[1].data[0], 4);
    }

    #[test]
    fn full_queue_does_not_overwrite_the_first_retry() {
        let mut state = State::default();
        for _ in 0..MAX_WRITES {
            assert!(state.push(upload(7, 0, 1, 4)));
        }
        let frame = state.capture();
        assert!(!state.push(upload(7, 0, 2, 4)));
        assert_eq!(state.queue.len(), MAX_WRITES);
        assert_eq!(state.next(&frame).unwrap().unwrap().1.data[0], 1);
    }

    #[test]
    fn only_the_planned_scope_collects_and_a_nested_transition_ends_it() {
        assert!(!PREPARING.get());
        prepare(|| {
            prepare(|| assert!(PREPARING.get()));
            assert!(PREPARING.get());
            prepare(|| PREPARING.set(false));
            assert!(!PREPARING.get());
        });
        assert!(!PREPARING.get());
    }

    #[test]
    fn staged_layer_tracking_distinguishes_in_game_staging_from_native_frontend_layers() {
        let mut state = State::default();
        let local = 0x10_0000 + names::LOCAL;
        let country = 0x10_0000 + names::COUNTRY;
        assert!(!state.has_staged_layer(local));
        assert!(!state.has_staged_layer(country));

        state.note_layer_pages(country, country + FIRST_VECTOR, 2);
        assert!(!state.has_staged_layer(local));
        assert!(state.has_staged_layer(country));

        state.retire(country + FIRST_VECTOR);
        assert!(!state.has_staged_layer(country));
    }

    #[test]
    fn staged_layer_taint_survives_reset_until_native_layer_is_retired() {
        let mut state = State::default();
        let country = 0x10_0000 + names::COUNTRY;
        state.note_layer_pages(country, country + FIRST_VECTOR, 1);
        assert!(state.has_staged_layer(country));

        // An intermediate reset (such as a device reset or non-main teardown)
        // clears staged queues but must keep the native layer marked tainted
        // until main-thread native layer release runs.
        state.reset();
        assert!(state.layers.is_empty() && state.page_counts.is_empty());
        assert!(state.has_staged_layer(country));

        state.retire(country + FIRST_VECTOR);
        assert!(!state.has_staged_layer(country));
    }
}
