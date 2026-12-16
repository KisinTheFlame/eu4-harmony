//! A contiguous list of owned, one-shot device calls. Keeping the captured
//! values inline avoids one allocation per draw, state change or buffer bind.
//! A command can move (including across threads) until it is invoked.
use std::mem::MaybeUninit;
use windows::core::HRESULT;

type Word = MaybeUninit<u128>;
type Invoke<D> = unsafe fn(*mut Word, Option<&D>) -> HRESULT;

#[repr(C)]
struct Entry<D, F> {
    invoke: Invoke<D>,
    words: usize,
    operation: F,
}

#[repr(C)]
struct Header<D> {
    invoke: Invoke<D>,
    words: usize,
}

pub(super) struct Calls<D> {
    storage: Vec<Word>,
    start: usize,
    external: usize,
    device: std::marker::PhantomData<fn(&D)>,
}

impl<D> Calls<D> {
    pub const fn new() -> Self {
        Self { storage: Vec::new(), start: 0, external: 0, device: std::marker::PhantomData }
    }

    pub fn bytes(&self) -> usize {
        self.external.saturating_add(self.storage.len() * size_of::<Word>())
    }

    pub fn push<F>(&mut self, external: usize, operation: F)
    where
        F: FnOnce(&D) -> HRESULT + Send + 'static,
    {
        // The private append path admits only Send + 'static operations.
        // D itself (the device on the consumer) never goes in the list.
        const { assert!(align_of::<Entry<D, F>>() <= align_of::<Word>()) };
        let words = size_of::<Entry<D, F>>().div_ceil(size_of::<Word>());
        self.storage.reserve(words);
        let end = self.storage.len();
        let entry = Entry { invoke: invoke::<D, F>, words, operation };
        // Each entry begins at a word boundary. Spare bytes and padding
        // remain uninitialized, including on Vec growth.
        unsafe {
            self.storage.as_mut_ptr().add(end).cast::<Entry<D, F>>().write(entry);
            self.storage.set_len(end + words);
        }
        self.external = self.external.saturating_add(external);
    }

    pub fn execute(&mut self, device: &D) -> Option<HRESULT> {
        let mut failure = None;
        while let Some(hr) = self.next(Some(device)) {
            if hr.is_err() {
                failure.get_or_insert(hr);
            }
        }
        self.storage.clear();
        self.start = 0;
        self.external = 0;
        failure
    }

    fn next(&mut self, device: Option<&D>) -> Option<HRESULT> {
        if self.start == self.storage.len() {
            return None;
        }
        // Both repr(C) layouts begin with the same two fields. Advance
        // before moving the entry out, so unwinding drops only the suffix.
        unsafe {
            let ptr = self.storage.as_mut_ptr().add(self.start);
            let header = &*ptr.cast::<Header<D>>();
            let invoke = header.invoke;
            self.start += header.words;
            Some(invoke(ptr, device))
        }
    }
}

impl<D> Drop for Calls<D> {
    fn drop(&mut self) {
        while self.next(None).is_some() {}
    }
}

// Only the monomorphization stored in this exact entry may read it.
unsafe fn invoke<D, F: FnOnce(&D) -> HRESULT>(ptr: *mut Word, device: Option<&D>) -> HRESULT {
    let entry = unsafe { ptr.cast::<Entry<D, F>>().read() };
    match device {
        Some(device) => (entry.operation)(device),
        None => HRESULT(0),
    }
}
