use super::super::{activate, active, scope, Draw, Snapshot};
use super::*;
use std::sync::Arc;

fn packed(letters: &[u8; 3], index: i16, kind: u8) -> Tag {
    let [a, b, c] = *letters;
    let [lo, hi] = index.to_le_bytes();
    Tag(u64::from_le_bytes([a, b, c, 0, lo, hi, kind, 1]))
}

fn colony(texture: u32) -> Values {
    let colony = packed(b"C00", 1, 1);
    let parent = packed(b"FRA", 2, 0);
    let tags = [colony, parent, packed(b"k_s", 3, 0), packed(b"C00", 3, 1)];
    let mut result = Values::default();
    for i in 0..BUCKETS {
        result.buckets.push(result.tags.len());
        result.tags.extend(tags.iter().filter(|tag| bucket(tag.letters()) == Some(i)).map(|tag| tag.0));
    }
    result.buckets.push(result.tags.len());
    let tint = Color { rgba: [1, 2, 3, 4], ..Default::default() };
    result.entries = vec![
        Entry::default(),
        Entry { related: Some(parent), tint: Some(tint), ..Default::default() },
        Entry { modes: Modes { government: true, ..Default::default() }, pattern: Some(0), ..Default::default() },
        Entry::default(),
    ];
    result.patterns.push(Pattern { texture, ..Default::default() });
    result
}

#[test]
fn lookup_preserves_the_first_exact_match_and_the_constructor_prefix() {
    let values = colony(0);
    assert_eq!(bucket(*b"k_s"), Some(61));
    assert_eq!(values.lookup(*b"k_s").index(), 3);
    assert_eq!(values.lookup(*b"C00").index(), 1);
    assert_eq!(values.lookup(*b"c00"), MISSING);
    assert_eq!(values.lookup(*b"???").letters(), *b"---");
    assert_eq!(values.inline(MISSING).atlas, 0);
    assert_eq!(values.inline(packed(b"BAD", -1, 2)).atlas, 0);
}

#[test]
fn shield_options_gate_modes_independently_without_switching_the_palette() {
    let mut values = colony(12);
    let tag = values.lookup(*b"FRA");
    for allow in [true, false] {
        for suppress in [true, false] {
            for (modes, enabled) in [
                (Modes::default(), false),
                (Modes { always: true, ..Default::default() }, true),
                (Modes { government: true, ..Default::default() }, !suppress),
                (Modes { special: true, ..Default::default() }, allow),
                (Modes { government: true, special: true, ..Default::default() }, allow || !suppress),
            ] {
                values.entries[2].modes = modes;
                assert_eq!(values.pattern(tag, allow, suppress).map(|p| p.texture), enabled.then_some(12));
            }
        }
    }
}

#[test]
fn related_pattern_and_original_capital_are_independent_of_the_input_kind() {
    let values = colony(17);
    let input = values.lookup(*b"C00");
    let flag = values.inline(input);
    assert_eq!(flag.tag, input);
    assert!(flag.colonial);
    assert_eq!(flag.atlas, 2);
    assert_eq!(flag.pattern.unwrap().texture, 17);
    assert_eq!(flag.tint.unwrap().rgba, [1, 2, 3, 4]);
    let alias = values.inline(packed(b"ALT", 1, 0));
    assert_eq!(alias.pattern, flag.pattern);
    assert!(alias.colonial);
    assert!(alias.tint.is_none());
}

#[test]
fn an_invalid_related_tag_can_select_custom_mode_but_keep_the_original_design() {
    let mut values = colony(17);
    let input = values.lookup(*b"C00");
    let related = values.entries[1].related.unwrap();
    values.entries[1].related = Some(Tag(related.0 & 0x00ff_ffff_ffff_ffff));
    values.entries[1].pattern = Some(1);
    values.patterns.push(Pattern { texture: 33, ..Default::default() });
    let flag = values.inline(input);
    assert_eq!(flag.atlas, 2);
    assert_eq!(flag.pattern.unwrap().texture, 33);
    assert_eq!(values.pattern(related, true, false).unwrap().texture, 17);
    values.entries[2].modes = Modes::default();
    assert_eq!(values.inline(input).pattern, None);
}

#[test]
fn a_new_lookup_sees_a_changed_capital_without_mutating_an_older_frame() {
    let mut changed = colony(1);
    changed.entries[1].tint.as_mut().unwrap().rgba[1] = 53;
    let old = Arc::new(colony(1));
    let new = Arc::new(changed);
    let tag = old.lookup(*b"C00");
    assert_eq!(tag, new.lookup(*b"C00"));
    assert_eq!(old.inline(tag).tint.unwrap().rgba[1], 2);
    assert_eq!(new.inline(tag).tint.unwrap().rgba[1], 53);
    assert_eq!(old.inline(tag).pattern, new.inline(tag).pattern);
}

#[test]
fn retained_values_do_not_follow_an_inline_draw_for_the_same_text() {
    let first = Snapshot(Arc::new(colony(1)));
    let other = Snapshot(Arc::new(colony(2)));
    assert!(first != other);
    assert!(first == Snapshot(Arc::new(colony(1))));
    assert!(active().is_none());
    {
        let _frame = activate(&first, true);
        assert!(Arc::ptr_eq(&active().unwrap(), &first.0));
        {
            let _nested = scope(other.0.clone(), Draw::Inline);
            assert_eq!(active().unwrap().patterns[0].texture, 2);
        }
        assert_eq!(active().unwrap().patterns[0].texture, 1);
    }
    assert!(active().is_none());
}
