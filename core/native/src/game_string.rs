//! The game's `std::string`, MSVC's: 16 bytes that hold the text while its
//! capacity is at most [`INLINE`] and point to it otherwise, then its size
//! and its capacity. The text is game text (`unicode::game_text`), followed
//! by a NUL inside the capacity. The framework reads and changes the game's
//! strings only through here, and grows them only through the game's own
//! append, so the game frees them as usual.
use super::game_text;
use crate::{
    memory::Memory,
    points::{Function, GameFunction, Point},
};
use eu4_harmony_core_base::Result;

pub const SIZE: usize = 0x10;
pub const CAPACITY: usize = 0x18;
/// The most text the 16 bytes hold.
pub const INLINE: usize = 15;
/// The string object itself.
pub const OBJECT: usize = 0x20;

/// The longest text [`read`] believes.
const MOST: usize = 1 << 20;

type Append = unsafe extern "C" fn(usize, *const u8, usize) -> usize;
type Assign = unsafe extern "C" fn(usize, *const u8, usize) -> usize;
type Destroy = unsafe extern "C" fn(*mut u8);
type VectorEmplaceRealloc = unsafe extern "C" fn(usize, usize, *mut u8) -> usize;

/// The game's `append(this, bytes, count)`, recorded at startup.
pub static APPEND: Function<Append> = Function::new();
/// The game's `assign(this, bytes, count)`, recorded at startup.
pub static ASSIGN: Function<Assign> = Function::new();
/// The game's `~basic_string(this)`, recorded at startup.
pub static DESTROY: Function<Destroy> = Function::new();
/// The game's `std::vector<std::string>::_Emplace_reallocate(vec, at, value)`,
/// recorded at startup.
static VECTOR_EMPLACE_REALLOC: Function<VectorEmplaceRealloc> = Function::new();
const APPEND_AT: usize = 0x932f0;
const ASSIGN_AT: usize = 0x95110;
const VECTOR_EMPLACE_REALLOC_AT: usize = 0x1f0240;
/// The game's destructor, which frees the text when it is not inline.
pub const DESTROY_AT: GameFunction<1> = GameFunction::at(0x95660);
/// The game's localisation lookup: (out, key, values, count); out is a
/// `std::string` slot it constructs, key a C string.
pub const LOCALIZE_AT: GameFunction<4> = GameFunction::at(0x14b34a0);
/// A value the lookup puts into a text where `$NAME$` stands, 0x68 bytes:
/// the name (a C string) at `+0`, its kind at `+0x28` (1 for text), the
/// text a `std::string` at `+0x30`. The game's constructor and destructor
/// of one, as its callers build an array of them on the stack.
pub const VALUE_NEW: GameFunction<1> = GameFunction::at(0x8f670);
pub const VALUE_DESTROY: GameFunction<1> = GameFunction::at(0x8ee90);
pub const VALUE: usize = 0x68;
const VALUE_KIND: usize = 0x28;
pub const VALUE_TEXT: usize = 0x30;
/// [`VALUE_KIND`] of a value given as text.
const TEXT_KIND: u64 = 1;
/// The localisation, its clear routine, its shared text arena bounds inside
/// `[LOCALISATION]`, and its lookup `(table, hash)` of a key's text, which
/// [`LOCALIZE_AT`] calls first.
pub const LOCALISATION: usize = 0x2357b20;
pub const LOCALISATION_ARENA: usize = 0x20;
pub const LOCALISATION_ARENA_END: usize = 0x28;
pub const CLEAR_STORE: usize = 0x16fb7c0;
pub const FIND_TEXT: GameFunction<2> = GameFunction::at(0x16fb030);

pub fn points() -> Vec<Point> {
    // The append itself: the size and capacity, the inline test, the text.
    vec![
        Point::keep(
            APPEND_AT,
            "48 89 5c 24 18 55 56 57 41 55 41 56 48 83 ec 20 48 8b 69 18 49 8b f0 4c 8b 71 10 48 8b c5 49 2b c6 4c 8b ea 48 8b f9 \
         4c 3b c0 77 29 4b 8d 04 06 48 89 41 10 48 8b c1 48 83 fd 10 72 03 48 8b 01 4a 8d 1c 30 48 8b cb e8 14 24 9a 01 c6 04 33 00",
            "string append",
        )
        .recorded(APPEND.slot())
        .uses(&[CAPACITY, SIZE, INLINE + 1]),
        Point::keep(ASSIGN_AT, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 57 48 83", "std::string assign").recorded(ASSIGN.slot()),
        Point::keep(DESTROY_AT, "40 53 48 83 ec 20 48 8b 51 18 48 8b d9 48 83 fa", "string destructor").recorded(DESTROY.slot()).uses(&[CAPACITY]),
        Point::keep(
            VECTOR_EMPLACE_REALLOC_AT,
            "48 89 6c 24 18 56 57 41 57 48 83 ec 20 48 8b 41 08 48 8b ea 48 8b 11",
            "std::vector<std::string>::_Emplace_reallocate",
        )
        .recorded(VECTOR_EMPLACE_REALLOC.slot()),
        Point::keep(LOCALIZE_AT, "44 89 4c 24 20 4c 89 44 24 18 55 56 57 41 54 41 55 41 56 41 57", "localisation lookup"),
        // The constructor clears the name, the kind and both strings.
        Point::keep(VALUE_NEW, "33 c0 48 c7 41 20 0f 00 00 00 48 89 01 48 89 41 08 48 89 41 18 89 41 28 48 89 41 30", "localisation value constructor")
            .uses(&[VALUE_KIND, VALUE_TEXT]),
        Point::keep(VALUE_DESTROY, "40 53 48 83 ec 20 48 8b d9 48 83 c1 30 e8 be 67 00 00 48 8d 4b 08", "localisation value destructor").uses(&[VALUE_TEXT]),
        Point::keep(0x14b34beusize, "48 8b 05 5b 46 ea 00", "localisation table").uses(&[LOCALISATION]),
        Point::keep(0x14b34fbusize, "41 8b d2 e8 2d 7b 24 00", "localisation text by hash"),
        Point::keep(FIND_TEXT, "4c 8b 41 20 4c 8b d2 48 8b 41 28 49 2b c0 48 c1 f8 04 48 85 c0 75 01 c3", "find a localisation text"),
        Point::keep(0x16fa969usize, "41 8b 48 28 41 2b 48 20", "localisation arena begin and end offsets").uses(&[LOCALISATION_ARENA, LOCALISATION_ARENA_END]),
    ]
}

/// Where the text of the string at `string` is, given its capacity.
fn text_at(string: usize, capacity: usize, pointer: impl FnOnce() -> usize) -> usize {
    if capacity <= INLINE {
        string
    } else {
        pointer()
    }
}

/// The text of the string at `string`, read without trusting it.
pub fn read(m: &Memory, string: usize) -> Result<Vec<u8>> {
    let size = checked_size(m, string)?;
    if size > MOST {
        return Err(format!("invalid game string at {string:#x}"));
    }
    read_bytes(m, string, size)
}

fn checked_size(m: &Memory, string: usize) -> Result<usize> {
    let (size, capacity) = (m.u64(string + SIZE)? as usize, m.u64(string + CAPACITY)? as usize);
    if capacity > isize::MAX as usize || capacity < size {
        return Err(format!("invalid game string at {string:#x}"));
    }
    Ok(size)
}

/// Read only the display prefix, even when the full text exceeds the limit for ordinary reads.
pub fn read_truncated(m: &Memory, string: usize, limit: usize) -> Result<Vec<u8>> {
    let size = checked_size(m, string)?;
    let mut bytes = read_bytes(m, string, size.min(limit))?;
    if size > limit {
        eu4_harmony_core_base::log_once!("Truncating game text of {size} bytes to fit {limit} bytes");
        // Without reading past the limit a trailing 1252 byte may also be
        // the start of an incomplete UTF-8 sequence. Omit that suffix.
        for start in bytes.len().saturating_sub(3)..bytes.len() {
            if std::str::from_utf8(&bytes[start..]).is_err_and(|e| e.error_len().is_none()) {
                bytes.truncate(start);
                break;
            }
        }
    }
    Ok(bytes)
}

fn read_bytes(m: &Memory, string: usize, size: usize) -> Result<Vec<u8>> {
    if size == 0 {
        return Ok(Vec::new());
    }
    m.bytes(text_address(m, string)?, size)
}

/// The content key in the string at `string`: the name the game's or a
/// mod's script files give a thing, as they write it.
pub fn key(m: &Memory, string: usize) -> Result<String> {
    Ok(game_text::to_utf8(&read(m, string)?))
}

/// The text in the string at `string` as the player sees it in the game's
/// interface: without its color codes, an icon by its name
/// ([`game_text::plain`]).
pub fn shown(m: &Memory, string: usize) -> Result<String> {
    Ok(game_text::plain(&read(m, string)?))
}

/// Where the text of the string at `string` is: in the string itself, or
/// where it points; a NUL follows the text there.
pub fn text_address(m: &Memory, string: usize) -> Result<usize> {
    let capacity = m.u64(string + CAPACITY)? as usize;
    if capacity <= INLINE {
        Ok(string)
    } else {
        m.ptr(string)
    }
}

/// The text of the string at `string`, for hook code on the game's own
/// objects.
///
/// # Safety
/// `string` is a live `std::string` that nothing else changes while the
/// slice is in use.
pub unsafe fn text<'a>(string: *const u8) -> &'a [u8] {
    let size = (string.add(SIZE) as *const usize).read_unaligned();
    if size == 0 {
        return &[];
    }
    let capacity = (string.add(CAPACITY) as *const usize).read_unaligned();
    let ptr = text_at(string as usize, capacity, || (string as *const usize).read_unaligned()) as *const u8;
    if ptr.is_null() {
        return &[];
    }
    std::slice::from_raw_parts(ptr, size)
}

/// Like [`text`], but validates `size <= capacity`, `size <= max_len`, and a
/// non-null backing pointer before constructing the slice. Returns `None` when
/// the header looks torn or exceeds `max_len`.
///
/// # Safety
/// `string` must point to a readable `std::string` header (`OBJECT` bytes) and
/// any valid backing buffer must remain unmutated while the slice is in use.
pub unsafe fn text_bounded<'a>(string: *const u8, max_len: usize) -> Option<&'a [u8]> {
    let size = (string.add(SIZE) as *const usize).read_unaligned();
    let capacity = (string.add(CAPACITY) as *const usize).read_unaligned();
    if size > capacity || size > max_len || size > isize::MAX as usize {
        return None;
    }
    if size == 0 {
        return Some(&[]);
    }
    let ptr = text_at(string as usize, capacity, || (string as *const usize).read_unaligned()) as *const u8;
    if ptr.is_null() {
        return None;
    }
    Some(std::slice::from_raw_parts(ptr, size))
}

/// [`text`], to change the text in place (not its length).
///
/// # Safety
/// As [`text`], and nothing else reads the text while it changes.
pub unsafe fn text_mut<'a>(string: *mut u8) -> &'a mut [u8] {
    let size = (string.add(SIZE) as *const usize).read_unaligned();
    if size == 0 {
        return &mut [];
    }
    let capacity = (string.add(CAPACITY) as *const usize).read_unaligned();
    let ptr = text_at(string as usize, capacity, || (string as *const usize).read_unaligned()) as *mut u8;
    if ptr.is_null() {
        return &mut [];
    }
    std::slice::from_raw_parts_mut(ptr, size)
}

/// Shortens the string at `string` to `size` bytes.
///
/// # Safety
/// `string` is a live `std::string` at least `size` long.
pub unsafe fn truncate(string: *mut u8, size: usize) {
    let capacity = (string.add(CAPACITY) as *const usize).read_unaligned();
    let ptr = text_at(string as usize, capacity, || (string as *const usize).read_unaligned()) as *mut u8;
    if !ptr.is_null() {
        *ptr.add(size) = 0;
    }
    (string.add(SIZE) as *mut usize).write_unaligned(size);
}

/// Makes the string at `string`, which holds its text inline, hold `text`.
///
/// # Safety
/// `string` is a live `std::string` whose capacity is [`INLINE`], and
/// `text` is at most that long.
pub unsafe fn set_inline(string: *mut u8, text: &[u8]) {
    debug_assert!(text.len() <= INLINE);
    std::ptr::copy_nonoverlapping(text.as_ptr(), string, text.len());
    *string.add(text.len()) = 0;
    (string.add(SIZE) as *mut usize).write_unaligned(text.len());
}

/// An empty string, as a value to build in place.
pub fn empty() -> [usize; OBJECT / 8] {
    let mut string = [0; OBJECT / 8];
    string[CAPACITY / 8] = INLINE;
    string
}

/// Whether the string at `string` is empty and has never grown.
#[cfg(any(test, feature = "testing"))]
pub fn untouched(m: &Memory, string: usize) -> Result<bool> {
    Ok(m.u64(string + SIZE)? == 0 && m.u64(string + CAPACITY)? == INLINE as u64)
}

/// Appends `text` to the string at `string`.
///
/// # Safety
/// `string` is a live `std::string` and startup has recorded the append.
pub unsafe fn append(string: usize, text: &[u8]) {
    APPEND.get()(string, text.as_ptr(), text.len());
}

/// Borrows the raw byte slice held by a live MSVC `std::string` at `string`,
/// or `None` when `string` is null, empty, or its heap data pointer is null.
///
/// # Safety
/// `string` must be `0` or point to a valid, initialized MSVC `std::string`
/// that is not mutated for the lifetime `'a`.
pub unsafe fn raw_bytes<'a>(string: usize) -> Option<&'a [u8]> {
    if string == 0 {
        return None;
    }
    let len = ((string + SIZE) as *const usize).read_unaligned();
    if len == 0 {
        return None;
    }
    let cap = ((string + CAPACITY) as *const usize).read_unaligned();
    let ptr = if cap > INLINE { (string as *const usize).read_unaligned() as *const u8 } else { string as *const u8 };
    if ptr.is_null() {
        return None;
    }
    Some(std::slice::from_raw_parts(ptr, len))
}

/// [`append`], guarded: a fault in the game's code comes back as an error.
pub fn append_checked(m: &Memory, string: usize, text: &[u8]) -> Result<()> {
    m.call(APPEND.get() as usize, &[string, text.as_ptr() as usize, text.len()]).map(|_| ())
}

/// Destroys the string at `string` using the game's own destructor.
///
/// # Safety
/// `string` is a live `std::string` and startup has recorded the destructor.
pub unsafe fn destroy(string: *mut u8) {
    DESTROY.get()(string);
}

/// Destroys the string at `string` as the game does, guarded.
pub fn destroy_checked(m: &Memory, string: usize) -> Result<()> {
    DESTROY_AT.call(m, [string]).map(|_| ())
}

/// Has the game write text into a `std::string` of the framework's: `write`
/// is given the address of an empty one. Answers what `write` answered and
/// the text it left there; the string is destroyed as the game destroys its
/// own, also when `write` failed, before the failure is passed on.
pub fn written<T, E: From<String>>(m: &Memory, write: impl FnOnce(usize) -> std::result::Result<T, E>) -> std::result::Result<(T, Vec<u8>), E> {
    with_output(m, |at| Ok((write(at)?, read(m, at)?)))
}

/// Supply a read-only temporary `const std::string&` view over `bytes` without
/// touching the game heap. The callee must only read the string during
/// `use_string` and must not move, mutate, or retain it.
pub fn with_borrowed<T>(bytes: &[u8], use_string: impl FnOnce(usize) -> Result<T>) -> Result<T> {
    if bytes.len() <= INLINE {
        let mut string = empty();
        unsafe { set_inline(string.as_mut_ptr().cast(), bytes) };
        return use_string(string.as_ptr() as usize);
    }
    let mut nul_terminated = Vec::with_capacity(bytes.len() + 1);
    nul_terminated.extend_from_slice(bytes);
    nul_terminated.push(0);
    let mut string = [0usize; OBJECT / 8];
    string[0] = nul_terminated.as_ptr() as usize;
    string[SIZE / 8] = bytes.len();
    string[CAPACITY / 8] = bytes.len().max(INLINE + 1);
    let result = use_string(string.as_ptr() as usize);
    drop(nul_terminated);
    result
}

/// Supply an owned temporary game string. A setter may move or replace
/// the contents. Only inline contents have no allocation to release.
pub fn with_string<T>(m: &Memory, bytes: &[u8], use_string: impl FnOnce(usize) -> Result<T>) -> Result<T> {
    if bytes.len() > INLINE {
        return with_allocated_string(m, bytes, use_string);
    }
    let mut string = empty();
    unsafe { set_inline(string.as_mut_ptr().cast(), bytes) };
    let at = string.as_mut_ptr() as usize;
    let result = use_string(at);
    if string[CAPACITY / 8] > INLINE {
        destroy_checked(m, at)?;
    }
    result
}

/// Use the game's append and destruction path for interface-owned strings.
pub fn with_allocated_string<T>(m: &Memory, bytes: &[u8], use_string: impl FnOnce(usize) -> Result<T>) -> Result<T> {
    with_output(m, |at| {
        if !bytes.is_empty() {
            append_checked(m, at, bytes)?;
        }
        use_string(at)
    })
}

/// Destroy a temporary output string even when writing or reading its contents fails.
pub fn with_output<T, E: From<String>>(m: &Memory, use_string: impl FnOnce(usize) -> std::result::Result<T, E>) -> std::result::Result<T, E> {
    let mut string = empty();
    let at = string.as_mut_ptr() as usize;
    let result = use_string(at);
    destroy_checked(m, at)?;
    result
}

/// The game's lookup itself, into the `std::string` slot `out`, which it
/// constructs: the text of the key at `key`, a C string, with the `count`
/// values at `values`.
pub fn localize_into(m: &Memory, out: usize, key: usize, values: usize, count: usize) -> Result<()> {
    LOCALIZE_AT.call(m, [out, key, values, count]).map(|_| ())
}

/// The game's text for a localisation key, as its lookup writes it, with no
/// values: `key` is the address of the key, a C string.
pub fn localized(m: &Memory, key: usize) -> Result<Vec<u8>> {
    Ok(written(m, |out| LOCALIZE_AT.call(m, [out, key, 0, 0]))?.1)
}

/// The game's text for a localisation key with values, as its lookup writes
/// it: `key` is the address of the key, a C string, and each value a name (a
/// C string, `POWER_COST`) and the text that stands for `$POWER_COST$`,
/// formatted as the caller wants it.
pub fn localized_with(m: &Memory, key: usize, values: &[(&std::ffi::CStr, &[u8])]) -> Result<Vec<u8>> {
    let mut slots = vec![[0u64; VALUE / 8]; values.len()];
    let mut made = 0;
    let mut built = Ok(());
    for (slot, (name, text)) in slots.iter_mut().zip(values) {
        let at = slot.as_mut_ptr() as usize;
        if let Err(e) = VALUE_NEW.call(m, [at]) {
            built = Err(e);
            break;
        }
        made += 1;
        slot[0] = name.as_ptr() as u64;
        slot[VALUE_KIND / 8] = TEXT_KIND;
        if let Err(e) = append_checked(m, at + VALUE_TEXT, text) {
            built = Err(e);
            break;
        }
    }
    let text = built.and_then(|()| written(m, |out| LOCALIZE_AT.call(m, [out, key, slots.as_mut_ptr() as usize, values.len()])));
    for slot in &mut slots[..made] {
        VALUE_DESTROY.call(m, [slot.as_mut_ptr() as usize])?;
    }
    Ok(text?.1)
}

fn find_unformatted_ptr(m: &Memory, hash: u64) -> Result<Option<(usize, usize)>> {
    if m.base == 0 {
        return Ok(None);
    }
    let store = m.ptr(m.at(LOCALISATION))?;
    if store == 0 {
        return Ok(None);
    }
    let table = m.ptr(store)?;
    if table == 0 {
        return Ok(None);
    }
    let text = FIND_TEXT.call(m, [table, hash as usize])?;
    Ok((text != 0).then_some((store, text)))
}

fn read_unformatted_cstr(m: &Memory, text: usize, hash: u64) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    while out.len() < MOST {
        match m.u8(text + out.len())? {
            0 => return Ok(out),
            b => out.push(b),
        }
    }
    Err(format!("the text for hash {hash:#x} runs on"))
}

/// The localisation's text for `key` as its file has it, its values such as
/// `$COST$` not given, which [`localized`] leaves out; empty for a key it
/// does not have. The lookup finds a key by the FNV-1 hash of its bytes in
/// the table at [`LOCALISATION`] and verifies the stored key in the arena.
pub fn unformatted(m: &Memory, key: &str) -> Result<Vec<u8>> {
    let hash = key.bytes().fold(0x811c_9dc5u32, |h, b| (h.wrapping_mul(0x0100_0193)) ^ (b as i8 as i32 as u32)) as u64;
    let Some((store, text)) = find_unformatted_ptr(m, hash)? else {
        return Ok(Vec::new());
    };
    let arena_begin = m.ptr(store + LOCALISATION_ARENA)?;
    let arena_end = m.ptr(store + LOCALISATION_ARENA_END)?;
    if !localisation_key_matches_checked(m, arena_begin, arena_end, text, key.as_bytes())? {
        return Ok(Vec::new());
    }
    read_unformatted_cstr(m, text, hash)
}

/// Resolve a definition hash without interpreting parameters or scope expressions.
pub fn unformatted_hash(m: &Memory, hash: u64) -> Result<Vec<u8>> {
    if hash == 0 {
        return Ok(Vec::new());
    }
    let Some((_, text)) = find_unformatted_ptr(m, hash)? else {
        return Ok(Vec::new());
    };
    read_unformatted_cstr(m, text, hash)
}

/// SEH-guarded counterpart of [`localisation_key_matches`] using [`Memory`]
/// reads, used by [`unformatted`].
fn localisation_key_matches_checked(m: &Memory, arena_begin: usize, arena_end: usize, val_ptr: usize, key: &[u8]) -> Result<bool> {
    if key.contains(&0) || arena_begin == 0 || arena_end <= arena_begin || val_ptr < arena_begin || val_ptr >= arena_end {
        return Ok(false);
    }
    let Some(needed) = key.len().checked_add(1) else {
        return Ok(false);
    };
    let offset = val_ptr - arena_begin;
    if offset < needed {
        return Ok(false);
    }
    let key_start = val_ptr - needed;
    if m.u8(val_ptr - 1)? != 0 {
        return Ok(false);
    }
    if offset > needed && m.u8(key_start - 1)? != 0 {
        return Ok(false);
    }
    if key.is_empty() {
        return Ok(true);
    }
    Ok(m.bytes(key_start, key.len())? == key)
}

/// Whether a localisation value pointer `val_ptr` inside the shared arena
/// `arena_begin..arena_end` (`[LOCALISATION] + 0x20..+0x28`) belongs to `key`.
///
/// Every writer into the localisation store (`0x16fa8d0`, `0x16faae0`,
/// `0x16fb940`) appends `key\0val\0` consecutively to the arena and records
/// `val_offset = key_offset + key.len() + 1`. Checking the bytes immediately
/// preceding `val_ptr` rejects 32-bit FNV-1 false collisions (such as
/// double-localized UTF-8 display text colliding with an unrelated key's hash)
/// in O(`key.len()`) time with zero extra memory.
///
/// # Safety
/// When `arena_begin != 0` and `arena_begin < arena_end`, `arena_begin..arena_end`
/// must be readable memory belonging to the localisation arena.
#[inline]
pub unsafe fn localisation_key_matches(arena_begin: usize, arena_end: usize, val_ptr: usize, key: &[u8]) -> bool {
    debug_assert!(!key.contains(&0), "localisation keys are NUL-terminated C strings and cannot contain interior NUL");
    if arena_begin == 0 || arena_end <= arena_begin || val_ptr < arena_begin || val_ptr >= arena_end {
        return false;
    }
    let Some(needed) = key.len().checked_add(1) else {
        return false;
    };
    let offset = val_ptr - arena_begin;
    if offset < needed {
        return false;
    }
    let key_start = val_ptr - needed;
    // The stored key must terminate with NUL immediately before `val_ptr`.
    if *((val_ptr - 1) as *const u8) != 0 {
        return false;
    }
    // Either this is the first entry in the arena, or the preceding entry's
    // value ended with NUL (prevents suffix false matches such as `bar`
    // matching `foo_bar`).
    if offset > needed && *((key_start - 1) as *const u8) != 0 {
        return false;
    }
    std::slice::from_raw_parts(key_start as *const u8, key.len()) == key
}

/// C-string wrapper around [`localisation_key_matches`].
///
/// # Safety
/// Same as [`localisation_key_matches`], plus `key` must be null or point to a
/// valid NUL-terminated byte string.
#[inline]
pub unsafe fn localisation_key_matches_cstr(arena_begin: usize, arena_end: usize, val_ptr: usize, key: *const u8) -> bool {
    if key.is_null() {
        return false;
    }
    let key_bytes = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
    localisation_key_matches(arena_begin, arena_end, val_ptr, key_bytes)
}

/// Builds `text` in `slot`, a string nothing has constructed yet; whoever
/// gets it frees it as the game's own.
///
/// # Safety
/// `slot` has room for a `std::string`, and startup has recorded the append.
pub unsafe fn construct(slot: *mut u8, text: &[u8]) {
    std::ptr::copy_nonoverlapping(empty().as_ptr() as *const u8, slot, OBJECT);
    append(slot as usize, text);
}

/// Makes the string at `string` hold `text`.
///
/// # Safety
/// `string` is a live `std::string` and startup has recorded the append.
pub unsafe fn assign(string: *mut u8, text: &[u8]) {
    truncate(string, 0);
    append(string as usize, text);
}

/// Appends one `std::string` holding `bytes` to a live MSVC
/// `std::vector<std::string>` at `vec_ptr`, growing it through the game's
/// `_Emplace_reallocate` (`0x1f0240`) when full so the game frees it as usual.
///
/// # Safety
/// `vec_ptr` points to a valid `std::vector<std::string>` (`[begin, end, cap]`),
/// and startup has recorded `APPEND`, `DESTROY`, and `VECTOR_EMPLACE_REALLOC`.
pub unsafe fn push_to_vector(vec_ptr: usize, bytes: &[u8]) {
    let mut tmp = empty();
    let tmp_ptr = tmp.as_mut_ptr().cast::<u8>();
    if !bytes.is_empty() {
        append(tmp_ptr as usize, bytes);
    }
    let end = ((vec_ptr + 8) as *const usize).read_unaligned();
    let cap = ((vec_ptr + 16) as *const usize).read_unaligned();
    if end < cap {
        std::ptr::copy_nonoverlapping(tmp_ptr, end as *mut u8, OBJECT);
        ((vec_ptr + 8) as *mut usize).write_unaligned(end + OBJECT);
    } else {
        VECTOR_EMPLACE_REALLOC.get()(vec_ptr, end, tmp_ptr);
        destroy(tmp_ptr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inline(text: &[u8]) -> [u8; OBJECT] {
        let mut string = [0u8; OBJECT];
        string[..text.len()].copy_from_slice(text);
        string[SIZE..SIZE + 8].copy_from_slice(&text.len().to_le_bytes());
        string[CAPACITY..CAPACITY + 8].copy_from_slice(&INLINE.to_le_bytes());
        string
    }

    fn on_heap(text: &[u8]) -> [u8; OBJECT] {
        let mut string = [0u8; OBJECT];
        string[..8].copy_from_slice(&(text.as_ptr() as usize).to_le_bytes());
        string[SIZE..SIZE + 8].copy_from_slice(&text.len().to_le_bytes());
        string[CAPACITY..CAPACITY + 8].copy_from_slice(&31usize.to_le_bytes());
        string
    }

    #[test]
    fn strings_hold_their_text_inline_or_on_the_heap() {
        let m = Memory { base: 0 };
        let heap = b"a longer string on the heap".to_vec();
        let (small, large) = (inline(b"hello"), on_heap(&heap));
        assert_eq!(read(&m, small.as_ptr() as usize).unwrap(), b"hello");
        assert_eq!(read(&m, large.as_ptr() as usize).unwrap(), heap);
        unsafe {
            assert_eq!(text(small.as_ptr()), b"hello");
            assert_eq!(text(large.as_ptr()), heap.as_slice());
            assert_eq!(raw_bytes(small.as_ptr() as usize), Some(&b"hello"[..]));
            assert_eq!(raw_bytes(large.as_ptr() as usize), Some(heap.as_slice()));
            assert_eq!(raw_bytes(inline(b"").as_ptr() as usize), None);
            assert_eq!(raw_bytes(0), None);
        }
        let mut broken = inline(b"hi");
        broken[CAPACITY..CAPACITY + 8].copy_from_slice(&1usize.to_le_bytes());
        assert!(read(&m, broken.as_ptr() as usize).is_err());
    }

    /// A content key comes back as the scripts write it; text the player
    /// sees comes back as the interface shows it, its color codes gone and
    /// an icon by its name; both as Unicode.
    #[test]
    fn a_string_is_read_as_a_key_or_as_the_player_sees_it() {
        let m = Memory { base: 0 };
        let nobles = inline(b"estate_nobles");
        assert_eq!(key(&m, nobles.as_ptr() as usize).unwrap(), "estate_nobles");
        let text = game_text::from_str("§RÎle £icon_tax£§!");
        let name = on_heap(&text);
        assert_eq!(shown(&m, name.as_ptr() as usize).unwrap(), "Île tax");
        assert_eq!(key(&m, name.as_ptr() as usize).unwrap(), "§RÎle £icon_tax£§!");
    }

    #[test]
    fn strings_change_in_place() {
        let m = Memory { base: 0 };
        let mut string = inline(b"hello");
        unsafe {
            truncate(string.as_mut_ptr(), 2);
            assert_eq!(text(string.as_ptr()), b"he");
            assert_eq!(string[2], 0);
            set_inline(string.as_mut_ptr(), "中".as_bytes());
            assert_eq!(text(string.as_ptr()), "中".as_bytes());
        }
        let empty = empty();
        assert!(untouched(&m, empty.as_ptr() as usize).unwrap());
        assert!(!untouched(&m, string.as_ptr() as usize).unwrap());
    }

    #[test]
    fn localisation_key_matches_rejects_false_collisions_and_suffixes() {
        // Arena with three consecutive `key\0val\0` entries:
        // 1. First entry at offset 0 (`key_offset == 0`): "foo_bar\0val1\0"
        // 2. Real issue #519 colliding key: "flavor_vij.EVTDESC9\0Sri Krishna...\0"
        // 3. Empty key entry: "\0empty_val\0"
        let mut arena = Vec::new();
        let mut push_entry = |k: &[u8], v: &[u8]| -> usize {
            arena.extend_from_slice(k);
            arena.push(0);
            let val_off = arena.len();
            arena.extend_from_slice(v);
            arena.push(0);
            val_off
        };
        let off_first = push_entry(b"foo_bar", b"val1");
        let off_vij = push_entry(b"flavor_vij.EVTDESC9", b"Sri Krishna Deva Raya");
        let off_trade = push_entry(b"INCOME_IN_TRADE", b"We made $VAL$ in trade.");
        let off_empty = push_entry(b"", b"empty_val");

        let begin = arena.as_ptr() as usize;
        let end = begin + arena.len();
        let m = Memory { base: 0 };

        unsafe {
            // Exact matches at offset 0, mid-arena, and empty key.
            assert!(localisation_key_matches(begin, end, begin + off_first, b"foo_bar"));
            assert!(localisation_key_matches(begin, end, begin + off_vij, b"flavor_vij.EVTDESC9"));
            assert!(localisation_key_matches(begin, end, begin + off_trade, b"INCOME_IN_TRADE"));
            assert!(localisation_key_matches(begin, end, begin + off_empty, b""));

            // Issue #519: UTF-8 "强力专制" has the same 32-bit FNV-1 hash (0x33766eb6)
            // as "flavor_vij.EVTDESC9", and "全屏模式" shares 0xcac08589 with
            // `$`-bearing "INCOME_IN_TRADE"; both must be rejected as key mismatches.
            let colliding_utf8 = "强力专制".as_bytes();
            assert!(!localisation_key_matches(begin, end, begin + off_vij, colliding_utf8));
            assert!(!localisation_key_matches_cstr(begin, end, begin + off_vij, c"强力专制".as_ptr().cast()));
            assert!(localisation_key_matches_cstr(begin, end, begin + off_vij, c"flavor_vij.EVTDESC9".as_ptr().cast()));
            assert!(!localisation_key_matches(begin, end, begin + off_trade, "全屏模式".as_bytes()));
            assert!(!localisation_key_matches_cstr(begin, end, begin + off_trade, c"全屏模式".as_ptr().cast()));

            // Suffix of a stored key must not match (preceding byte is '_', not NUL).
            assert!(!localisation_key_matches(begin, end, begin + off_first, b"bar"));
            assert!(!localisation_key_matches(begin, end, begin + off_first, b""));
            // Prefix / longer string must not match.
            assert!(!localisation_key_matches(begin, end, begin + off_first, b"xfoo_bar"));
            assert!(!localisation_key_matches(begin, end, begin + off_vij, b"xflavor_vij.EVTDESC9"));

            // Out-of-bounds, null, and unaligned value pointers are rejected.
            assert!(!localisation_key_matches(0, end, begin + off_vij, b"flavor_vij.EVTDESC9"));
            assert!(!localisation_key_matches(begin, begin, begin + off_vij, b"flavor_vij.EVTDESC9"));
            assert!(!localisation_key_matches(begin, end, 0, b"flavor_vij.EVTDESC9"));
            assert!(!localisation_key_matches(begin, end, end, b"flavor_vij.EVTDESC9"));
            assert!(!localisation_key_matches(begin, end, begin + off_first + 1, b"foo_bar"));
            assert!(!localisation_key_matches_cstr(begin, end, begin + off_vij, std::ptr::null()));
        }

        // SEH-guarded helper used by `unformatted` agrees across exact matches,
        // false collisions (including `$`-bearing entries), suffixes, and bounds.
        assert!(localisation_key_matches_checked(&m, begin, end, begin + off_first, b"foo_bar").unwrap());
        assert!(localisation_key_matches_checked(&m, begin, end, begin + off_vij, b"flavor_vij.EVTDESC9").unwrap());
        assert!(localisation_key_matches_checked(&m, begin, end, begin + off_trade, b"INCOME_IN_TRADE").unwrap());
        assert!(localisation_key_matches_checked(&m, begin, end, begin + off_empty, b"").unwrap());
        assert!(!localisation_key_matches_checked(&m, begin, end, begin + off_vij, "强力专制".as_bytes()).unwrap());
        assert!(!localisation_key_matches_checked(&m, begin, end, begin + off_trade, "全屏模式".as_bytes()).unwrap());
        assert!(!localisation_key_matches_checked(&m, begin, end, begin + off_first, b"bar").unwrap());
        assert!(!localisation_key_matches_checked(&m, begin, end, begin + off_vij, b"val1\0flavor_vij.EVTDESC9").unwrap());
        assert!(!localisation_key_matches_checked(&m, 0, end, begin + off_vij, b"flavor_vij.EVTDESC9").unwrap());
    }
}
