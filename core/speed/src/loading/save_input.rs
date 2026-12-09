//! A local text save read once, then parsed through the game's memory stream.
//! The original stream and its file remain owned by the native caller;
//! only its save description's borrowed input changes during `0x74b8a0` (full
//! load) or `0xb28ee0` (save-list meta parse).
//! See docs/game/program/saves.md, "File position queries while parsing text".
use eu4_harmony_core_base::{called_by_game, Result};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::stream,
    points::{Function, GameFunction, Point},
    speed_up::SpeedUp,
};

const LOAD: GameFunction<2> = GameFunction::at(0x74b8a0);
const PARSE_META: usize = 0xb28ee0;
const MAKE_STREAM: GameFunction<8> = GameFunction::at(0x171ebc0);
use eu4_harmony_core_native::objects::stream::FILE_VTABLE as FILE_STREAM;
const FILE_HOLDER: usize = 0x38;
const ZIPPED: usize = 0x28;
const LOAD_CALL: usize = 0x5d0c78;
const LOAD_NEXT: usize = 0x5d0c7d;
/// Unknown-token branch in `0xb28ee0` that copies the token name into a
/// stack-local `std::string` and immediately frees it before looping.
const META_UNKNOWN_TOKEN: usize = 0xb2981c;
const META_LOOP_CONTINUE: usize = 0xb295b1;
/// Maximum prefix buffered for a plain-text save's meta header before falling
/// back to the full text snapshot.
const META_PREFIX_LIMIT: usize = 8 * 1024 * 1024;

type ParseMeta = unsafe extern "C" fn(usize, usize) -> u8;
static ORIGINAL_PARSE_META: Function<ParseMeta> = Function::new();

pub const SPEED_UP: SpeedUp = SpeedUp::new("save-input", "loading", points, false);

fn points() -> Vec<Point> {
    vec![
        Point::jump(LOAD_CALL, "e8 23 ac 17 00", "in-game load reads a text save from memory", load_stub as *const () as usize, &LOAD_RESUME),
        Point::keep(LOAD_NEXT, "90 48 8b 4c 24 78", "in-game load releases its entry streams"),
        Point::replace(
            PARSE_META,
            "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55 41 54 41 55 41 56 41 57",
            "save meta parser reads a plain text save from memory",
            parse_meta as ParseMeta,
            &ORIGINAL_PARSE_META,
        ),
        Point::jump(
            META_UNKNOWN_TOKEN,
            "80 3d 0d e3 82 01 00",
            "skip dead unknown-token string copy in save meta parser",
            skip_meta_unknown as *const () as usize,
            &META_UNKNOWN_RESUME,
        ),
        Point::keep(META_LOOP_CONTINUE, "49 8b 4f 08 48 8b 01 ff 50 58", "save meta parser loop condition"),
        Point::keep(LOAD, "48 8b c4 53 56 57 48 83 ec 60 48 8b fa 48 8b f1", "world loads a save description"),
        Point::keep(0x74ba03usize, "48 c7 86 c8 74 00 00 00 00 00 00", "world stops borrowing the save description"),
        Point::keep(0x5ccff2usize, "48 89 11 33 c0 48 89 41 08 48 89 41 10 48 89 41 18 48 89 41 20 88 41 28", "save description borrows its source stream")
            .uses(&[ZIPPED]),
        Point::keep(0x1710c10usize, "48 83 ec 28 48 8b 49 38 48 8b 09 e8 00 80 2e 00", "file stream's file holder").uses(&[FILE_HOLDER]),
        Point::keep(MAKE_STREAM, "4c 8b dc 49 89 5b 08 49 89 6b 10 49 89 73 18 49 89 7b 20", "memory stream constructor"),
    ]
}

#[repr(align(8))]
struct Stream([u8; stream::SIZE]);

struct Input {
    // The native stream borrows this allocation, stable when Input moves.
    _bytes: Vec<u8>,
    stream: Stream,
    original: usize,
    reached_eof: bool,
}

impl Input {
    fn from_bytes(m: &Memory, original: usize, bytes: Vec<u8>, reached_eof: bool) -> Result<Self> {
        let at = m.call(m.vslot(original, 0x80)?, &[original])?;
        if at > bytes.len() {
            return Err(format!("stream offset {at} exceeds snapshot length {}", bytes.len()));
        }
        let mut stream = Stream([0; stream::SIZE]);
        MAKE_STREAM.call(m, [stream.0.as_mut_ptr() as usize, bytes.as_ptr() as usize, bytes.len(), 0, 1, 0, 0, 0])?;
        // Borrow the common base, including its name, character, put-back
        // flag and line number. Neither name nor buffers are ours to free
        // through a native destructor; only Rust's byte allocation is owned.
        m.read_into(original + stream::LINE, &mut stream.0[stream::LINE..stream::GROWING])?;
        stream.0[stream::AT..stream::AT + 4].copy_from_slice(&(at as u32).to_le_bytes());
        Ok(Self { _bytes: bytes, stream, original, reached_eof })
    }

    fn prepare(m: &Memory, save: usize) -> Result<Option<Self>> {
        if m.u8(save + ZIPPED)? != 0 {
            return Ok(None);
        }
        let original = m.ptr(save)?;
        if m.ptr(original)? != m.at(FILE_STREAM) {
            return Ok(None);
        }
        let file = m.ptr(m.ptr(original + FILE_HOLDER)?)?;
        let Some(bytes) = eu4_harmony_core_native::physfs::text_snapshot(file)? else { return Ok(None) };
        Self::from_bytes(m, original, bytes, true).map(Some)
    }

    fn prepare_meta(m: &Memory, save: usize) -> Result<Option<Self>> {
        if m.u8(save + ZIPPED)? != 0 {
            return Ok(None);
        }
        let original = m.ptr(save)?;
        if m.ptr(original)? != m.at(FILE_STREAM) {
            return Ok(None);
        }
        let file = m.ptr(m.ptr(original + FILE_HOLDER)?)?;
        if let Some((bytes, reached_eof)) = eu4_harmony_core_native::physfs::text_prefix_snapshot(file, META_PREFIX_LIMIT)? {
            return Self::from_bytes(m, original, bytes, reached_eof).map(Some);
        }
        let Some(bytes) = eu4_harmony_core_native::physfs::text_snapshot(file)? else { return Ok(None) };
        Self::from_bytes(m, original, bytes, true).map(Some)
    }

    fn consumed_to_end(&self) -> bool {
        let pos = u32::from_le_bytes(self.stream.0[stream::AT..stream::AT + 4].try_into().unwrap()) as usize;
        pos + 16 >= self._bytes.len()
    }
}

struct StreamRestoreGuard {
    save: usize,
    original: usize,
}

impl StreamRestoreGuard {
    unsafe fn swap(save: usize, replacement: usize, original: usize) -> Self {
        (save as *mut usize).write(replacement);
        Self { save, original }
    }
}

impl Drop for StreamRestoreGuard {
    fn drop(&mut self) {
        unsafe { (self.save as *mut usize).write(self.original) };
    }
}

#[called_by_game]
unsafe extern "C" fn parse_meta(meta: usize, save: usize) -> u8 {
    eu4_harmony_core_base::guarded("text save meta input", || {
        let m = eu4_harmony_core_native::hooked_memory();
        let mut input = match Input::prepare_meta(&m, save) {
            Ok(input) => input,
            Err(e) => {
                log!("loading: using the original save meta input: {e}");
                None
            }
        };
        let Some(input) = input.as_mut() else {
            return ORIGINAL_PARSE_META.get()(meta, save);
        };
        let result = {
            let stream_ptr = input.stream.0.as_mut_ptr() as usize;
            let _restore = StreamRestoreGuard::swap(save, stream_ptr, input.original);
            ORIGINAL_PARSE_META.get()(meta, save)
        };
        // If our prefix stopped before true EOF and the parser either failed
        // or ran to the end of the prefix (e.g. a stop marker inside a quoted
        // string), retry against a full in-memory snapshot before falling back
        // to the file stream (`0xb28ee0` calls `0xb29980(meta)` to reset `meta`).
        if !input.reached_eof && (result == 0 || input.consumed_to_end()) {
            if let Ok(Some(mut full)) = Input::prepare(&m, save) {
                let full_ptr = full.stream.0.as_mut_ptr() as usize;
                let _restore = StreamRestoreGuard::swap(save, full_ptr, full.original);
                return ORIGINAL_PARSE_META.get()(meta, save);
            }
            return ORIGINAL_PARSE_META.get()(meta, save);
        }
        result
    })
}

#[called_by_game]
extern "C" fn load(world: usize, save: usize) -> usize {
    eu4_harmony_core_base::guarded("text save input", || {
        let m = eu4_harmony_core_native::hooked_memory();
        let mut input = match Input::prepare(&m, save) {
            Ok(input) => input,
            Err(e) => {
                log!("loading: using the original save input: {e}");
                None
            }
        };
        let result = match input.as_mut() {
            None => LOAD.call(&m, [world, save]),
            Some(input) => {
                // The description is borrowed by this synchronous call.
                // Its entry streams are null for plain saves, its source
                // is restored before the native caller destroys anything.
                m.write(save, &(input.stream.0.as_mut_ptr() as usize).to_le_bytes()).expect("the save description must be writable");
                let result = LOAD.call(&m, [world, save]);
                m.write(save, &input.original.to_le_bytes()).expect("the borrowed save input must be restored");
                result
            }
        };
        result.unwrap_or_else(|e| {
            log!("loading: the world could not load the save: {e}");
            0
        })
    })
}

resume!(LOAD_RESUME: LOAD_CONTINUE = LOAD_NEXT);
resume!(META_UNKNOWN_RESUME: META_UNKNOWN_CONTINUE = META_LOOP_CONTINUE);

#[unsafe(naked)]
extern "C" fn load_stub() {
    std::arch::naked_asm!(
        call_rust!(call load -> rax),
        "jmp qword ptr [rip + {next}]",
        load = sym load,
        next = sym LOAD_CONTINUE,
    );
}

#[unsafe(naked)]
extern "C" fn skip_meta_unknown() {
    std::arch::naked_asm!(
        "jmp qword ptr [rip + {next}]",
        next = sym META_UNKNOWN_CONTINUE,
    );
}
