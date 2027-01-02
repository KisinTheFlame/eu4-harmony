pub use crate::Tip;
use std::ffi::CStr;

pub fn tip_bytes(tips: &[(&CStr, Tip)]) -> usize {
    size_of_val(tips) + tips.iter().map(|(_, t)| t.bytes()).sum::<usize>()
}

pub fn trim_tooltip_whitespace(bytes: &[u8]) -> &[u8] {
    let is_ws = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    let start = bytes.iter().position(|&b| !is_ws(b)).unwrap_or(bytes.len());
    let end = bytes[start..].iter().rposition(|&b| !is_ws(b)).map_or(start, |i| start + i + 1);
    &bytes[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_tooltip_whitespace_strips_ascii_whitespace_on_both_ends() {
        assert_eq!(trim_tooltip_whitespace(b" \t\r\nOttoman Cavalry: \xa7Y8000\xa7!\n\r "), b"Ottoman Cavalry: \xa7Y8000\xa7!");
        assert_eq!(trim_tooltip_whitespace(b" \t\r\n "), b"");
    }
}
