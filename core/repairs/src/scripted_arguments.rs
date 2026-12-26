//! A scripted trigger or effect already stores each argument in an owning
//! string. Only the temporary CToken loses values longer than 510 bytes.
//! Keep the native scan, escape handling and final seek. On the length error
//! alone, lend the native copy a larger destination for this one argument.
//! See docs/game/scripts/parameterized-script.md.
use eu4_harmony_core_native::{
    game_string,
    objects::saves_rva::{EQUALS, READER_TOKENIZER, READ_TOKEN_FN, TOKENIZER_NEXT},
    points::{Function, Point},
    text_lexer,
};
use std::{cell::Cell, sync::OnceLock};

pub(super) const REPAIR: super::Repair = super::Repair { points, ..super::Repair::NONE };

const NAME: usize = 0x34;
const PAIR: usize = 0x20;
const TEMP_TEXT: usize = 0x30;
const TEMP_QUOTED: usize = 0x254;
const PARAMETERS: usize = 0x58;
const ITEMS: usize = 8;
const COUNT: usize = 0x14;
static ERROR_LOG: Function<unsafe extern "C" fn() -> usize> = Function::new();

type Normalize = fn(&[u8]) -> Option<Vec<u8>>;
static NORMALIZE: OnceLock<Normalize> = OnceLock::new();

/// The text crate normally converts the fixed buffer after NextToken returns.
pub fn set_argument_normalizer(normalize: Normalize) {
    let _ = NORMALIZE.set(normalize);
}

struct Argument {
    token_text: usize,
    bytes: Vec<u8>,
}

thread_local! {
    // No borrow across a game call. Each nested read saves the previous
    // value, and no allocation survives the return to the argument loop.
    static ACTIVE: Cell<Option<Argument>> = const { Cell::new(None) };
}

fn reading(token_text: usize, read: impl FnOnce()) -> Option<Vec<u8>> {
    ACTIVE.with(|active| {
        let outer = active.replace(Some(Argument { token_text, bytes: Vec::new() }));
        read();
        let mut bytes = active.replace(outer)?.bytes;
        bytes.pop()?; // the terminator written by the native copy
        if let Some(end) = bytes.iter().position(|&b| b == 0) {
            bytes.truncate(end);
        }
        Some(bytes)
    })
}

fn destination(token_text: usize, length: u32) -> Option<*mut u8> {
    ACTIVE.with(|active| {
        let mut arg = active.take()?;
        let size = length as usize + 1;
        let dst = if arg.token_text == token_text && arg.bytes.is_empty() && arg.bytes.try_reserve_exact(size).is_ok() {
            arg.bytes.resize(size, 0);
            Some(arg.bytes.as_mut_ptr())
        } else {
            None
        };
        active.set(Some(arg));
        dst
    })
}

mid_hook! {
    // On entry EBX holds the decoded length, RCX the escape count, R12
    // the token text. Both native copy branches write through R12, then
    // recover the original token from the stack to set its type and flag.
    OVERLONG(ctx) -> Copy = 0x170e2d4, Report = 0x170e383 => {
        if let Some(dst) = destination(ctx.r12, ctx.ebx()) {
            // Leave a valid empty quoted token for peek and the reader's
            // fixed-size copies. Only the owning argument sees the bytes.
            unsafe { *(ctx.r12 as *mut u8) = 0 };
            ctx.r12 = dst as usize;
            Exit::Copy
        } else {
            ctx.rax = unsafe { ERROR_LOG.get()() };
            Exit::Report
        }
    }
}

/// The key has already been peeked by the caller. The read consumes it,
/// the operator and the value. Only the value can be an overlong quote
/// in a well-formed assignment.
///
/// # Safety
/// Both call sites pass a live reader and two uninitialized string slots
/// at rsp+0x20 and rsp+0x40. On success the game moves and destroys them.
unsafe fn read_argument(reader: usize, pair: usize) -> bool {
    let lexer = *((reader + READER_TOKENIZER) as *const usize);
    let token = text_lexer::token_text_ptr(lexer);
    // An @ declaration makes the reader consume further assignments
    // internally. It is not a single argument, so leave that read alone.
    if *token == b'@' {
        READ_TOKEN_FN.get()(reader);
        return false;
    }
    let Some(value) = reading(token as usize, || READ_TOKEN_FN.get()(reader)) else {
        return false;
    };
    let name = std::ffi::CStr::from_ptr((reader + NAME) as *const i8).to_bytes();
    let normalized = NORMALIZE.get().and_then(|convert| convert(&value));
    game_string::construct(pair as *mut u8, name);
    game_string::construct((pair + game_string::OBJECT) as *mut u8, normalized.as_deref().unwrap_or(&value));
    true
}

mid_hook! {
    TRIGGER(ctx) -> Original = 0xb99876, Append = 0xb998f5 => {
        if unsafe { read_argument(ctx.rcx, ctx.stack_addr(PAIR as isize)) } { Exit::Append } else { Exit::Original }
    }
}

mid_hook! {
    EFFECT(ctx) -> Original = 0xdd3d96, Append = 0xdd3e15 => {
        if unsafe { read_argument(ctx.rcx, ctx.stack_addr(PAIR as isize)) } { Exit::Append } else { Exit::Original }
    }
}

// The native finder at 0xdb0d60 recurses once per dollar pair and starts
// over on a missing closing dollar. Keep each new invocation within the
// worst case for a single vanilla quoted token. This counts delimiters
// in template source only, never bytes in an argument at the call site.
fn can_scan_parameters(source: &[u8]) -> bool {
    let limit = text_lexer::TOK_TEXT_SIZE - 2;
    let dollars = source.iter().filter(|&&b| b == b'$').take(limit + 1).count();
    dollars <= limit && dollars.is_multiple_of(2)
}

// A call written inside another definition passes through a first lexer
// before the game even knows the callee. Preserve the literal through that
// pass, including its delimiters. The second pass still enforces the normal
// limit unless the consumer is one of the two argument readers above.
fn nested_literal(value: &[u8]) -> Option<Vec<u8>> {
    // The definition's conditional-block scanner sees brackets even
    // inside quotes, where a stray ']' can close an enclosing block.
    if value.contains(&b'[') || value.contains(&b']') || !can_scan_parameters(value) {
        return None;
    }
    let mut out = Vec::with_capacity(value.len() + 2);
    out.push(b'"');
    for &b in value {
        if matches!(b, b'"' | b'\\') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b'"');
    Some(out)
}

mid_hook! {
    DEFINITION(ctx) -> Original = 0xdb052e, Append = 0xdb0759 => {
        let lexer = unsafe { *((ctx.rbp + READER_TOKENIZER) as *const usize) };
        let table = unsafe { *(lexer as *const usize) };
        let next: text_lexer::NativeNextToken = unsafe { std::mem::transmute(*((table + TOKENIZER_NEXT) as *const usize)) };
        // The lexer still holds the previous token at the top of the loop.
        // Never extend keys, bare list items or top-level definition values.
        if ctx.edi() <= 1 || unsafe { text_lexer::token_type(lexer) } != EQUALS as i32 {
            unsafe { next(lexer) };
            return Exit::Original;
        }
        let Some(value) = reading(text_lexer::token_text_ptr(lexer) as usize, || unsafe { next(lexer); }) else {
            return Exit::Original;
        };
        let Some(literal) = nested_literal(&value) else {
            log!("repair: skipped an overlong nested quoted value with square brackets, an unmatched '$' or too many parameter references");
            return Exit::Original;
        };
        // Include the quotes before parameter offsets are computed.
        // This token cannot change brace depth or be an @ reference.
        unsafe {
            game_string::assign(ctx.stack_addr(TEMP_TEXT as isize) as *mut u8, &literal);
            *(ctx.stack_addr(TEMP_QUOTED as isize) as *mut u8) = 0;
        }
        Exit::Append
    }
}

/// In a definition without conditional blocks the cached positions for
/// "$NAME$" start one byte early (before the opening quote was appended).
/// Reuse the game's conditional-block rescan only for calls forwarding a
/// long value. Short calls keep their exact original behavior.
unsafe fn needs_rescan(arguments: usize, text: usize) -> bool {
    let count = *((arguments + COUNT) as *const i32);
    let items = *((arguments + ITEMS) as *const usize);
    let has_long_value = (0..count).any(|i| {
        let value = items + i as usize * (2 * game_string::OBJECT) + game_string::OBJECT;
        *((value + game_string::SIZE) as *const usize) >= text_lexer::TOK_TEXT_SIZE - 1
    });
    if !has_long_value {
        return false;
    }
    let source = game_string::text(text as *const u8);
    if !source.contains(&b'"') {
        return false;
    }
    if !can_scan_parameters(source) {
        log!("repair: kept cached script parameter positions to avoid an unbounded recursive scan");
        return false;
    }
    true
}

mid_hook! {
    FORWARD(ctx) -> Cached = 0xdb0964, Rescan = 0xdb08d2 => {
        if unsafe { needs_rescan(ctx.rsi, ctx.rdi) } {
            Exit::Rescan
        } else {
            ctx.r9 = ctx.rbx + PARAMETERS;
            ctx.r8 = ctx.rsi;
            Exit::Cached
        }
    }
}

fn points() -> Vec<Point> {
    vec![
        Point::keep(0x170adf0, "48 8b 4f 28 80 79 18 40 75 2a", "reader handles @ declarations before the key").uses(&[READER_TOKENIZER, text_lexer::TOK_TEXT]),
        Point::keep(0xb9986e, "48 8b cf", "trigger passes the reader"),
        Point::keep(0xdd3d8e, "48 8b cf", "effect passes the reader"),
        Point::mid_hook(0xdb0524, "48 8b 4d 28 48 8b 01 ff 50 08", "read a scripted definition token", &DEFINITION).uses(&[READER_TOKENIZER, TOKENIZER_NEXT]),
        Point::keep(0xdb050a, "48 89 4c 24 30 48 89 4c 24 40 48 c7 44 24 48 0f 00 00 00 88 4c 24 30 8d 79 01", "definition temporary string and initial depth")
            .uses(&[TEMP_TEXT]),
        Point::keep(0xdb052e, "4c 8b 45 28 49 8d 40 14", "definition reads token from lexer").uses(&[text_lexer::TOK_TYPE]),
        Point::keep(0xdb0718, "8b 44 24 50 83 f8 03 75 04 ff c7 eb 07 83 f8 04 75 02 ff cf", "definition tracks brace depth in edi"),
        Point::keep(0xdb0759, "4d 8d 46 58 c6 44 24 20 01 45 33 c9 48 8d 54 24 30 49 8b ce e8 ee 05 00 00", "scan definition token parameters"),
        Point::keep(0xdb0772, "0f b6 9c 24 54 02 00 00 84 db 74 16", "definition token quoted flag").uses(&[TEMP_QUOTED]),
        Point::keep(0xdb087a, "49 8b f8 48 8b f2 48 8b d9 e8 08 01 00 00", "script output, arguments and definition"),
        Point::keep(0xdb09da, "48 63 42 14 48 89 85 a8 00 00 00 48 85 c0", "scripted argument count").uses(&[COUNT]),
        Point::keep(0xdb0a00, "48 8b 5a 08 48 03 d9 33 f6", "scripted argument array").uses(&[ITEMS]),
        Point::keep(0xdb0ae8, "48 8b 8d a0 00 00 00 48 83 c1 40 48 89 8d a0 00 00 00", "scripted argument stride"),
        Point::mid_hook(0xdb095d, "4c 8d 4b 58 4c 8b c6", "select cached parameter positions", &FORWARD).uses(&[PARAMETERS]),
        Point::keep(0xdb0964, "48 8b d7 e8 94 0e 00 00", "substitute cached parameters"),
        Point::keep(0xdb08d2, "48 8d 2d 4f 18 f3 00 48 89 6c 24 30 45 33 f6", "rescan parameters in resolved text"),
        Point::keep(0xdb08fe, "e8 5d 04 00 00 4c 8d 4c 24 30 4c 8b c6 48 8b d7 e8 ed 0e 00 00", "find and substitute resolved parameters"),
        Point::mid_hook(0xb99871, "e8 2a 15 b7 00", "read one scripted trigger argument", &TRIGGER),
        Point::keep(0xb99876, "48 8d 57 34 4c 89 74 24 20", "trigger argument name and pair").uses(&[NAME, PAIR]),
        Point::keep(0xb998f5, "48 8d 54 24 20 48 8d 4d 50 e8 3d 45 00 00", "append trigger argument"),
        Point::mid_hook(0xdd3d91, "e8 0a 70 93 00", "read one scripted effect argument", &EFFECT),
        Point::keep(0xdd3d96, "48 8d 57 34 4c 89 74 24 20", "effect argument name and pair").uses(&[NAME, PAIR]),
        Point::keep(0xdd3e15, "48 8d 54 24 20 48 8d 4d 58 e8 1d a0 dc ff", "append effect argument"),
        Point::keep(0x170e0a0, "4c 8b a5 c8 00 00 00 4d 03 e5", "quoted token text destination"),
        Point::keep(
            0x170e2b5,
            "40 b6 01 41 8b de 48 63 4c 24 34 2b d9 89 9d c0 00 00 00 81 fb ff 01 00 00 0f 8d aa 00 00 00",
            "decoded quote length and overflow branch",
        ),
        Point::mid_hook(0x170e37e, "e8 bd 39 00 00", "overlong quoted value", &OVERLONG),
        Point::keep(0x1711d40, "40 53 48 83 ec 20 48 8b 05 73", "lexer error logger").recorded(ERROR_LOG.slot()),
        Point::keep(0x170e383, "48 8b d8 48 8d 05 9b 19 6b 00", "report an overlong quoted value"),
        Point::keep(0x170e2d4, "85 c9 75 1f 48 8b 07 45 8b c6 49 8b d4 48 8b cf ff 50 20 48 63 c3 42 c6 04 20 00", "copy plain quoted text and terminate it"),
        Point::keep(0x170e310, "8b 1e 48 8b 07 49 63 d6 49 03 d4 44 8b c3 48 8b cf ff 50 20 44 03 f3", "copy escaped quote segment"),
        Point::keep(0x170e36e, "48 63 c3 42 c6 04 20 00 45 33 f6 e9 06 03 00 00", "terminate escaped quoted text"),
        Point::keep(
            0x170e684,
            "48 8b 07 41 8b d7 48 8b cf ff 50 60 48 8b 85 c8 00 00 00 c7 00 0f 00 00 00 c6 80 04 02 00 00 01",
            "seek past the quote and mark the original token",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_literals_reject_template_delimiters_without_changing_direct_arguments() {
        for suffix in [b"[Root.GetName]".as_slice(), b"[", b"]", b"$", b"$OK$ $"] {
            let mut value = vec![b' '; 600];
            value.extend_from_slice(suffix);
            assert!(nested_literal(&value).is_none());
            let direct = reading(1, || {
                let dst = destination(1, value.len() as u32).unwrap();
                unsafe { dst.copy_from_nonoverlapping(value.as_ptr(), value.len()) };
            });
            assert_eq!(direct, Some(value));
        }
    }

    #[test]
    fn recursive_scan_is_bounded_by_parameter_count_not_source_length() {
        let mut value = vec![b' '; 100_000];
        value.extend(b"$ARG$".repeat(255));
        assert!(nested_literal(&value).is_some());
        value.extend_from_slice(b"$ARG$");
        assert!(!can_scan_parameters(&value));
        assert!(nested_literal(&value).is_none());
    }

    #[test]
    fn nested_literals_restore_escapes_and_keep_parameter_positions_inside_quotes() {
        let literal = nested_literal(br#"log = "a\b $NAME$""#).unwrap();
        assert_eq!(literal, br#""log = \"a\\b $NAME$\"""#);
    }

    #[test]
    fn only_the_current_argument_can_borrow_a_destination() {
        assert!(destination(1, 511).is_none());
        assert_eq!(reading(1, || {}), None);
        let outer = reading(1, || {
            assert!(destination(2, 511).is_none());
            let dst = destination(1, 511).unwrap();
            let inner = reading(2, || {
                assert!(destination(1, 512).is_none());
                let nested = destination(2, 512).unwrap();
                unsafe { nested.write_bytes(b'b', 512) };
            });
            assert_eq!(inner.unwrap(), vec![b'b'; 512]);
            assert!(destination(1, 511).is_none());
            unsafe { dst.write_bytes(b'a', 511) };
        });
        assert_eq!(outer.unwrap(), vec![b'a'; 511]);
        assert!(destination(1, 511).is_none());
    }

    #[test]
    fn an_embedded_nul_ends_the_argument_like_the_game_string_copy() {
        let value = reading(1, || {
            let dst = destination(1, 8192).unwrap();
            unsafe {
                dst.write_bytes(b'x', 8192);
                dst.add(4096).write(0);
                dst.add(8192).write(0);
            }
        });
        assert_eq!(value.unwrap(), vec![b'x'; 4096]);
    }
}
