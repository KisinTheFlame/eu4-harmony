pub use eu4_harmony_core_domain::game_text::*;

/// The bytes at `text` up to its NUL, or up to `most` of them.
///
/// # Safety
/// `text` is readable up to its NUL or for `most` bytes.
pub unsafe fn up_to_nul<'a>(text: *const u8, most: usize) -> &'a [u8] {
    let mut len = 0;
    while len < most && *text.add(len) != 0 {
        len += 1;
    }
    std::slice::from_raw_parts(text, len)
}
