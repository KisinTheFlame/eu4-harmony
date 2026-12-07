//! Minimal test-only game object buffers (`Object`) and page-reserved fake
//! game image (`Image`) for unit tests in extracted `core-*` crates.

use crate::memory::{Memory, PAGE};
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
    vectors: Vec<Box<[u64]>>,
}

impl Object {
    /// `size` bytes, all zero.
    pub fn new(size: usize) -> Self {
        let words = size.div_ceil(8).max(1);
        Self { at: Box::into_raw(vec![0u64; words].into_boxed_slice()) as *mut u64, words, vectors: Vec::new() }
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

    pub fn u32(self, offset: usize, value: u32) -> Self {
        self.set(offset, &value.to_le_bytes());
        self
    }

    pub fn u64(self, offset: usize, value: u64) -> Self {
        self.set(offset, &value.to_le_bytes());
        self
    }

    /// A `std::vector` of `items` at `offset`: its begin and end.
    pub fn vector(mut self, offset: usize, items: &[u64]) -> Self {
        let items: Box<[u64]> = items.into();
        let begin = items.as_ptr() as u64;
        self = self.u64(offset, begin).u64(offset + 8, begin + 8 * items.len() as u64);
        self.vectors.push(items);
        self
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
