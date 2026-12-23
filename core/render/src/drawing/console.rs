//! The game console owns editing and history. Only owned game text crosses threads.
use super::{
    panels,
    publication::{GameText, InputPayload, WritebackKind},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{
        console::{GET, RUN},
        ConsoleResult,
    },
    points::{GameFunction, Point},
};

pub const WINDOW: usize = 0x23496d0;
const PRINT_LINE: GameFunction<2> = GameFunction::at(0x166d260);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x816bd9, "48 8b 3d f0 2a b3 01 80 7f 7c 00 74 5f 85", "game console and open flag").uses(&[WINDOW]),
        Point::mid_hook(0x166e141, "41 b0 7c 48 8d 95 08 01 00 00", "submit game console line after history", &ENTER),
        Point::keep(0x166e922, "48 8b 54 24 68 48 83 fa 10 72", "destroy game console line"),
        Point::keep(PRINT_LINE, "48 89 5c 24 10 48 89 6c 24 18 48 89", "print game console line"),
    ]
}

// The line at rsp+0x50 is the only remaining live temporary. Resume at its
// destructor before any split vectors, streams or results are constructed.
eu4_harmony_core_native::mid_hook! {
    ENTER(ctx) -> Native=0x166e14b, Done=0x166e922 => {
        if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
            ctx.r8 = (ctx.r8 & !255) | usize::from(b'|');
            ctx.rdx = ctx.rbp + 0x108;
            return Exit::Native;
        }
        let m = eu4_harmony_core_native::hooked_memory();
        if let Err(e) = submit(&m, ctx.stack_addr(0x50)) {
            eu4_harmony_core_base::log_once!("game console: {e}");
        }
        Exit::Done
    }
}

fn submit(m: &Memory, at: usize) -> Result<()> {
    let line = GameText::from_vec(game_string::read(m, at)?).map_err(|_| "game console line too long")?;
    let root = panels::ordered_root().ok_or("expired game console")?;
    panels::submit_input(root, InputPayload::ConsoleCommand { line })
}

fn trim_console(mut s: &[u8]) -> &[u8] {
    while let [b' ' | b'\t' | b'\r' | b'\n', rest @ ..] = s {
        s = rest;
    }
    while let [rest @ .., b' ' | b'\t' | b'\r' | b'\n'] = s {
        s = rest;
    }
    s
}

fn split_line(line: &[u8]) -> (impl Iterator<Item = &[u8]>, Option<&[u8]>) {
    let mut parts = line.split(|&b| b == b'|');
    let command = trim_console(parts.next().unwrap_or_default());
    let piped = match (parts.next(), parts.next()) {
        (Some(file), None) => Some(trim_console(file)),
        _ => None,
    };
    (command.split(|&b| b == b' '), piped)
}

pub(super) fn execute(m: &Memory, line: &GameText) -> WritebackKind {
    let m = *m;
    let line = line.clone();
    super::with_console_execution(move || run(&m, &line)).and_then(|r| r).unwrap_or_else(|e| WritebackKind::ConsoleOutput {
        succeeded: false,
        text: GameText::from_vec(e.into_bytes()).unwrap_or_else(|_| GameText::empty()),
        piped: None,
    })
}

fn borrowed_string(word: &[u8], backing: &mut Vec<u8>) -> [usize; 4] {
    let mut string = game_string::empty();
    if word.len() <= game_string::INLINE {
        // SAFETY: inline capacity includes room for the terminator.
        unsafe {
            game_string::set_inline(string.as_mut_ptr().cast(), word);
        }
    } else {
        backing.clear();
        backing.extend_from_slice(word);
        backing.push(0);
        string[0] = backing.as_ptr() as usize;
        string[2] = word.len();
        string[3] = word.len();
    }
    string
}

fn with_borrowed_string<T>(bytes: &[u8], f: impl FnOnce(usize) -> Result<T>) -> Result<T> {
    let mut backing = Vec::new();
    let string = borrowed_string(bytes, &mut backing);
    let out = f(string.as_ptr() as usize);
    drop(backing);
    out
}

fn run(m: &Memory, line: &GameText) -> Result<WritebackKind> {
    // The same getter and runner are verified by the game console capability.
    let console = GET.call(m, [])?;
    if console == 0 {
        return Err("game console unavailable".into());
    }
    let (words, piped) = split_line(line.as_bytes());
    let mut bytes = Vec::new();
    let mut strings = Vec::new();
    for word in words {
        let mut backing = Vec::new();
        let string = borrowed_string(word, &mut backing);
        if !backing.is_empty() {
            bytes.push(backing);
        }
        strings.push(string);
    }
    let range = strings.as_ptr_range();
    let vector = [range.start, range.end, range.end];
    let mut answer = [0u64; ConsoleResult::SIZE / 8];
    let result = ConsoleResult::from_addr(answer.as_mut_ptr() as usize).unwrap();
    RUN.call(m, [console, result.addr(), vector.as_ptr() as usize])?;
    let succeeded = result.succeeded(m);
    let raw_text = result.text().read(m);
    game_string::destroy_checked(m, result.text().addr())?;
    let raw_text = raw_text?;
    let piped = match piped {
        Some(file) => {
            if !file.is_empty() {
                let path = eu4_harmony_core_native::game_text::to_utf8(file);
                let _ = std::fs::write(&path, &raw_text);
            }
            Some(GameText::from_vec(file.to_vec()).map_err(|_| "game console pipe target too long")?)
        }
        None => None,
    };
    Ok(WritebackKind::ConsoleOutput { succeeded: succeeded?, text: GameText::from_vec(raw_text).map_err(|_| "game console output too long")?, piped })
}

// `0x166d260` forwards its argument only to the copying text-box setter `0x152ad90`.
pub(super) fn print(m: &Memory, succeeded: bool, text: &GameText, piped: Option<&GameText>) -> Result<()> {
    for line in text.as_bytes().split(|&b| b == b'\n') {
        let wnd = m.ptr(m.at(WINDOW))?;
        if wnd == 0 {
            return Ok(());
        }
        let colored = [if succeeded { &b"\xa7W"[..] } else { &b"\xa7R"[..] }, line, b"\xa7!"].concat();
        with_borrowed_string(&colored, |s| PRINT_LINE.call(m, [wnd, s]))?;
    }
    if let Some(file) = piped {
        let wnd = m.ptr(m.at(WINDOW))?;
        if wnd != 0 {
            let notice = [&b"Output written to "[..], file.as_bytes()].concat();
            with_borrowed_string(&notice, |s| PRINT_LINE.call(m, [wnd, s]))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_console_keeps_empty_arguments_and_parses_single_pipe_targets_only() {
        let (words, piped) = split_line(b" \tcash  100\r\n | output.txt \n");
        assert_eq!(words.collect::<Vec<_>>(), [&b"cash"[..], b"", b"100"]);
        assert_eq!(piped, Some(&b"output.txt"[..]));

        let (words2, piped2) = split_line(b"cash 100 | a.txt | b.txt");
        assert_eq!(words2.collect::<Vec<_>>(), [&b"cash"[..], b"100"]);
        assert_eq!(piped2, None);
    }

    #[test]
    fn console_output_uses_game_text_and_colors_each_line_with_optional_pipe_notice() {
        use eu4_harmony_core_base::called_by_game;
        use eu4_harmony_core_native::test_image::Image;
        thread_local! { static LINES: std::cell::RefCell<Vec<Vec<u8>>> = const { std::cell::RefCell::new(Vec::new()) }; }
        #[called_by_game]
        unsafe extern "C" fn append(wnd: usize, string: usize) -> usize {
            if wnd == 1 {
                if let Ok(line) = game_string::read(&Memory { base: 0 }, string) {
                    LINES.with_borrow_mut(|v| v.push(line));
                }
            }
            0
        }
        let image = Image::new();
        image.function(PRINT_LINE.rva(), append as *const ()).u64(WINDOW, 1);
        let m = image.memory();
        print(m, true, &GameText::from_bytes(b"a\nb").unwrap(), Some(&GameText::from_bytes(b"out.txt").unwrap())).unwrap();
        print(m, false, &GameText::from_bytes(b"no").unwrap(), None).unwrap();
        image.u64(WINDOW, 0);
        print(m, false, &GameText::empty(), None).unwrap();
        assert_eq!(LINES.take(), [b"\xa7Wa\xa7!".to_vec(), b"\xa7Wb\xa7!".to_vec(), b"Output written to out.txt".to_vec(), b"\xa7Rno\xa7!".to_vec()]);
    }
}
