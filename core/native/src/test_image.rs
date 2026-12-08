//! Minimal test-only game object buffers (`Object`) and page-reserved fake
//! game image (`Image`) for unit tests in extracted `core-*` crates.

use crate::{
    game_string,
    memory::{Memory, PAGE},
    objects::{list, map},
};
use windows_sys::Win32::System::{
    Diagnostics::Debug::FlushInstructionCache,
    Memory::{VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_NOACCESS},
    Threading::GetCurrentProcess,
};

/// An object of the game's, in a buffer of the test's: zero until a field is
/// set, and the vectors it points to kept with it.
pub struct Object {
    at: *mut u64,
    words: usize,
    kept: Vec<Object>,
    vectors: Vec<Box<[u64]>>,
}

impl Object {
    /// `size` bytes, all zero.
    pub fn new(size: usize) -> Self {
        let words = size.div_ceil(8).max(1);
        Self { at: Box::into_raw(vec![0u64; words].into_boxed_slice()) as *mut u64, words, kept: Vec::new(), vectors: Vec::new() }
    }

    /// Where it is.
    pub fn at(&self) -> usize {
        self.at as usize
    }

    /// Writes `bytes` at `offset`, as the game's code writes it.
    pub fn set(&self, offset: usize, bytes: &[u8]) {
        assert!(offset + bytes.len() <= self.words * 8, "{offset:#x}+{} is past the object's {:#x} bytes", bytes.len(), self.words * 8);
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (self.at as *mut u8).add(offset), bytes.len()) };
    }

    pub fn u8(self, offset: usize, value: u8) -> Self {
        self.set(offset, &[value]);
        self
    }

    pub fn i32(self, offset: usize, value: i32) -> Self {
        self.set(offset, &value.to_le_bytes());
        self
    }

    pub fn u32(self, offset: usize, value: u32) -> Self {
        self.set(offset, &value.to_le_bytes());
        self
    }

    pub fn u64(self, offset: usize, value: u64) -> Self {
        self.set(offset, &value.to_le_bytes());
        self
    }

    /// A pointer at `offset` to `object`, which it keeps.
    pub fn points_to(mut self, offset: usize, object: Object) -> Self {
        self = self.u64(offset, object.at() as u64);
        self.kept.push(object);
        self
    }

    /// One of the game's lists at `offset` (`objects::list`), holding
    /// `items` in order, each with whether the game removed its node while
    /// walking the list; the nodes and the items are kept.
    pub fn list(mut self, offset: usize, items: Vec<(Object, bool)>) -> Self {
        let count = items.len();
        let nodes: Vec<Object> =
            items.into_iter().map(|(item, removed)| Object::new(list::NODE_SIZE).u8(list::REMOVED, removed.into()).points_to(list::ITEM, item)).collect();
        for i in 0..count {
            let previous = if i == 0 { 0 } else { nodes[i - 1].at() as u64 };
            let next = nodes.get(i + 1).map_or(0, |n| n.at() as u64);
            nodes[i].set(list::PREVIOUS, &previous.to_le_bytes());
            nodes[i].set(list::NEXT, &next.to_le_bytes());
        }
        let (head, tail) = (nodes.first().map_or(0, |n| n.at() as u64), nodes.last().map_or(0, |n| n.at() as u64));
        self = self.u64(offset + list::HEAD, head).u64(offset + list::TAIL, tail).i32(offset + list::COUNT, count as i32);
        self.kept.extend(nodes);
        self
    }

    /// The head of a `std::map` (`objects::map`) holding `values`, each the
    /// first 8 bytes of a node's value: a root and a chain of right
    /// children, every other child the head, as the game's empty ones are.
    pub fn map(values: &[u64]) -> Self {
        let head = Self::new(map::NODE_SIZE).u8(map::NIL, 1);
        let mut nodes: Vec<Object> = values.iter().map(|&v| Self::new(map::NODE_SIZE).u64(map::VALUE, v)).collect();
        let at = |n: &Object| n.at() as u64;
        for i in 0..nodes.len() {
            let parent = if i == 0 { at(&head) } else { at(&nodes[i - 1]) };
            let right = nodes.get(i + 1).map_or(at(&head), at);
            nodes[i].set(map::PARENT, &parent.to_le_bytes());
            nodes[i].set(map::LEFT, &at(&head).to_le_bytes());
            nodes[i].set(map::RIGHT, &right.to_le_bytes());
        }
        let root = nodes.first().map_or(at(&head), at);
        let mut head = head.u64(map::PARENT, root);
        head.kept.append(&mut nodes);
        head
    }

    /// A `std::vector` of `items` at `offset`: its begin and end.
    pub fn vector(mut self, offset: usize, items: &[u64]) -> Self {
        let items: Box<[u64]> = items.into();
        let begin = items.as_ptr() as u64;
        self = self.u64(offset, begin).u64(offset + 8, begin + 8 * items.len() as u64);
        self.vectors.push(items);
        self
    }

    /// A `std::string` at `offset` holding `text` in itself, as one of at
    /// most 15 bytes is held.
    pub fn string(self, offset: usize, text: &str) -> Self {
        assert!(text.len() <= game_string::INLINE, "{text:?} is longer than a string holds in itself");
        self.set(offset, text.as_bytes());
        self.u64(offset + game_string::SIZE, text.len() as u64).u64(offset + game_string::CAPACITY, game_string::INLINE as u64)
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(self.at, self.words)) });
    }
}

/// Past the furthest RVA a dependency point names.
const IMAGE: usize = 40 << 20;

/// The game's image, for a test: reserved as far as the game's, with only
/// what the test puts there, the game's globals and its functions at their
/// RVAs. A function is the test's own, reached from its RVA by a jump.
pub struct Image {
    base: usize,
}

impl Image {
    pub fn new() -> Self {
        let base = unsafe { VirtualAlloc(std::ptr::null(), IMAGE, MEM_RESERVE, PAGE_NOACCESS) } as usize;
        assert!(base != 0, "reserving a test's image failed");
        Self { base }
    }

    /// The game's memory with this image, as tests read it.
    pub fn memory(&self) -> &'static Memory {
        Box::leak(Box::new(Memory { base: self.base }))
    }

    /// The bytes at `rva`, committed first.
    fn put(&self, rva: usize, bytes: &[u8]) {
        assert!(rva + bytes.len() <= IMAGE, "{rva:#x} is past the test's image");
        let first = rva / PAGE * PAGE;
        let committed = unsafe { VirtualAlloc((self.base + first) as _, rva + bytes.len() - first, MEM_COMMIT, PAGE_EXECUTE_READWRITE) };
        assert!(!committed.is_null(), "committing the test's image at {rva:#x} failed");
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (self.base + rva) as *mut u8, bytes.len()) };
    }

    pub fn i32(&self, rva: usize, value: i32) -> &Self {
        self.put(rva, &value.to_le_bytes());
        self
    }

    pub fn u64(&self, rva: usize, value: u64) -> &Self {
        self.put(rva, &value.to_le_bytes());
        self
    }

    /// The game's function at `rva`, as `function`: `mov rax, function;
    /// jmp rax`, which leaves its arguments as the caller passed them.
    pub fn function(&self, rva: usize, function: *const ()) -> &Self {
        let mut jump = vec![0x48, 0xb8];
        jump.extend_from_slice(&(function as u64).to_le_bytes());
        jump.extend_from_slice(&[0xff, 0xe0]);
        self.put(rva, &jump);
        unsafe { FlushInstructionCache(GetCurrentProcess(), (self.base + rva) as _, jump.len()) };
        self
    }
}

impl Default for Image {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { VirtualFree(self.base as _, 0, MEM_RELEASE) };
    }
}
