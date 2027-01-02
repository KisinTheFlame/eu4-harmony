use super::{text, GResult, GameText, Memory, Point};
use eu4_harmony_core_native::{game_string, points::GameFunction};

pub(in crate::domain) const TRIM: GameFunction<2> = GameFunction::at(0x17043c0);
const EFFECT_TEXT: usize = 0x1fd30e8;
pub(super) const EFFECT_LINES: usize = 0x58;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(TRIM, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Trim the outer whitespace of tooltip lines"),
        Point::keep(0x1063235, "48 8d 0d ac fe f6 00 e8 cf 1e 03 ff", "Clear the game's effect text before formatting").uses(&[EFFECT_TEXT]),
        Point::keep(0x1063278, "ff 50 58", "Format effects in the selected country scope").uses(&[EFFECT_LINES]),
    ]
}

pub(in crate::domain) fn trim(m: &Memory, bytes: &[u8]) -> GResult<GameText> {
    let (_, trimmed) = game_string::with_string(m, bytes, |raw| game_string::written(m, |out| TRIM.call(m, [raw, out])))?;
    text(trimmed)
}

#[cfg(test)]
pub(in crate::domain) use tests::install_test_trim;

/// Both the decision and mission formatters clear the shared string and
/// supply a separate empty string as the fifth argument. The caller trims
/// after adding any heading to the returned lines.
pub(in crate::domain) fn effect_lines(m: &Memory, effect: usize, scope: usize) -> GResult<GameText> {
    effect_lines_with_prefix(m, effect, scope, b"")
}

pub(in crate::domain) fn effect_lines_with_prefix(m: &Memory, effect: usize, scope: usize, prefix_bytes: &[u8]) -> GResult<GameText> {
    // Eager publication also evaluates rows the player never hovers.
    // Restore the shared formatter string even when a description fails.
    let scratch = m.at(EFFECT_TEXT);
    let saved = game_string::read(m, scratch)?;
    let assign = |at: usize, bytes: &[u8]| m.call(game_string::ASSIGN.get() as usize, &[at, bytes.as_ptr() as usize, bytes.len()]);
    assign(scratch, b"")?;
    let result = (|| -> GResult<GameText> {
        let format = m.vslot(effect, EFFECT_LINES)?;
        // The callee takes the prefix by value and destroys it.
        let mut prefix = game_string::empty();
        if !prefix_bytes.is_empty() {
            assign(prefix.as_mut_ptr() as usize, prefix_bytes)?;
        }
        let (_, lines) = game_string::written(m, |out| m.call(format, &[effect, out, scope, 0, prefix.as_mut_ptr() as usize, 0, 0]))?;
        text(lines)
    })();
    assign(scratch, &saved)?;
    result
}

pub(super) fn describe(m: &Memory, effect: usize, scope: usize) -> GResult<GameText> {
    let format = m.vslot(effect, EFFECT_LINES)?;
    // The callee takes the prefix by value and destroys it.
    let mut prefix = game_string::empty();
    let (_, lines) = game_string::written(m, |out| m.call(format, &[effect, out, scope, 0, prefix.as_mut_ptr() as usize, 0, 0]))?;
    text(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Image;

    pub(in crate::domain) fn install_test_trim(image: &Image) {
        extern "C" fn trim_lines(raw: usize, out: usize) -> usize {
            let bytes = unsafe { game_string::text(raw as *const u8) };
            let trimmed = crate::domain::dialogs::hover::trim_tooltip_bytes(bytes);
            crate::test_strings::append(out, trimmed.as_ptr(), trimmed.len())
        }
        crate::test_strings::install(image);
        image.function(TRIM.rva(), trim_lines as *const ());
    }
}
