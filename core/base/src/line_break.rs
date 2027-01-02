//! Unicode line breaking (UAX #14) over UTF-8 text via `icu_segmenter`'s
//! compiled rule tables (ADR bundled-unicode-line-breaking).
use icu_segmenter::{options::LineBreakOptions, LineSegmenter, LineSegmenterBorrowed};

const SEGMENTER: LineSegmenterBorrowed<'static> = LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default());

/// Byte offsets where a line may break, ascending, excluding the start (`0`)
/// and ending with `text.len()` when `text` is non-empty.
pub fn line_breaks(text: &str) -> impl Iterator<Item = usize> + '_ {
    SEGMENTER.segment_str(text).filter(|&offset| offset > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text_has_no_breaks() {
        assert_eq!(line_breaks("").collect::<Vec<_>>(), Vec::<usize>::new());
    }

    #[test]
    fn chinese_breaks_between_characters_but_not_before_a_comma() {
        let offsets: Vec<usize> = line_breaks("中文，测试").collect();
        // 中|文，|测|试: never between 文 and ，.
        assert_eq!(offsets, [3, 9, 12, 15]);
    }

    #[test]
    fn spaces_and_newlines_produce_expected_break_offsets() {
        let offsets: Vec<usize> = line_breaks("ab cd\nef").collect();
        assert_eq!(offsets, [3, 6, 8]);
    }

    #[test]
    fn supplementary_and_combining_characters_stay_intact() {
        let text = "a\u{20bb7}e\u{301} 中";
        let offsets: Vec<usize> = line_breaks(text).collect();
        // "a" (1) | "\u{20bb7}" (4) | "e\u{301} " (4) | "中" (3) -> byte offsets [1, 5, 9, 12]
        assert_eq!(offsets, [1, 5, 9, 12]);
    }

    #[test]
    fn crlf_is_not_split() {
        let offsets: Vec<usize> = line_breaks("ab\r\ncd").collect();
        assert_eq!(offsets, [4, 6]);
    }

    #[test]
    fn japanese_prohibits_breaking_before_small_kana_and_prolonged_mark() {
        // Strict UAX #14 treats CJ (small kana っ/ッ, prolonged mark ー) as non-starter (NS):
        // カ|ー|ド -> "カー" (6 bytes) | "ド" (3 bytes), never between カ and ー.
        assert_eq!(line_breaks("カード").collect::<Vec<_>>(), [6, 9]);
        // す|っ|き|り -> "すっ" (6 bytes) | "き" (3 bytes) | "り" (3 bytes), never before っ.
        assert_eq!(line_breaks("すっきり").collect::<Vec<_>>(), [6, 9, 12]);
    }
}
