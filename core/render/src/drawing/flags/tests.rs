use super::super::{activate, activate_for_input, active, input_values, scope, Draw, Snapshot};
use super::*;
use std::sync::Arc;

fn packed(letters: &[u8; 3], index: i16, kind: u8) -> Tag {
    let [a, b, c] = *letters;
    let [lo, hi] = index.to_le_bytes();
    Tag(u64::from_le_bytes([a, b, c, 0, lo, hi, kind, 1]))
}

pub(in crate::drawing::flags) fn colony(texture: u32) -> Values {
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
        Entry { country: colony, related: Some(parent), colonial_parent: Some(parent), tint: Some(tint), ..Default::default() },
        Entry { country: parent, modes: Modes { government: true, ..Default::default() }, pattern: Some(0), ..Default::default() },
        Entry { country: tags[2], ..Default::default() },
    ];
    result.tag_count = result.entries.len() as i32;
    result.patterns.push(Pattern { texture, ..Default::default() });
    result
}

#[test]
fn a_colony_takes_two_parent_colors_and_its_own_third_color_and_capital_tint() {
    use eu4_harmony_core_base::called_by_game;
    use eu4_harmony_core_native::test_image::{Image, Object};
    #[called_by_game]
    extern "C" fn no(_: usize) -> usize {
        0
    }
    #[called_by_game]
    extern "C" fn colors(country: usize, output: *mut [[u32; 4]; 3]) -> usize {
        let index = Tag(unsafe { *((country + Country::TAG) as *const u64) }).index() as u32;
        unsafe { output.write([[index; 4], [index + 10; 4], [index + 20; 4]]) };
        0
    }
    let image = Image::new();
    image.function(ENTITY_COLORS.rva(), colors as *const ()).function(GOVERNMENT_FLAG.rva(), no as *const ()).function(SPECIAL_FLAG.rva(), no as *const ());
    let m = image.memory();
    let subject = packed(b"C00", 1, 1);
    let parent = packed(b"FRA", 2, 0);
    let definition = Object::new(0x58).u32(0x38, 31).u32(0x44, 34);
    let region = Object::new(0x20).points_to(0x10, definition);
    let capital = Object::new(0x900).points_to(Province::COLONIAL_REGION, region);
    let colony = Object::new(0x2700).u64(Country::TAG, subject.0).u64(RELATED, parent.0).points_to(Country::CAPITAL, capital);
    let overlord = Object::new(0x2700).u64(Country::TAG, parent.0);
    let countries = [None, Country::from_addr(colony.at()), Country::from_addr(overlord.at())];
    let mut values = Values::default();
    values.entries.push(Entry::default());
    for &country in countries.iter().flatten() {
        let entry = values.read_entry(m, &countries, country, &mut None).unwrap();
        values.entries.push(entry);
    }
    let ordinary = values.entity(parent).unwrap();
    assert_eq!(ordinary.colors, [[2; 4], [12; 4], [22; 4]]);
    let inherited = values.entity(subject).unwrap();
    assert_eq!(inherited.colors, [[2; 4], [12; 4], [21; 4]]);
    assert_eq!(inherited.tint, [31, 0, 0, 34]);
    assert_eq!(inherited.texture, Texture::Atlas(2));

    colony.set(FORCE_CUSTOM, &[1]);
    let mut forced = values.read_entry(m, &countries, countries[1].unwrap(), &mut None).unwrap();
    assert_eq!(forced.related, None);
    assert_eq!(forced.tint.unwrap().rgba, inherited.tint);
    forced.pattern = Some(0);
    values.entries[1] = forced;
    values.patterns.push(Pattern { texture: 7, colors: [Color { rgba: [91; 4], ..Default::default() }; 3], ..Default::default() });
    assert_eq!(values.entity(subject).unwrap().tint, [0; 4]);
    values.entries[2].modes.government = true;
    let custom = values.entity(subject).unwrap();
    assert_eq!(custom.texture, Texture::Custom(7));
    assert_eq!(custom.colors, [[91; 4]; 3]);
    assert_eq!(custom.tint, inherited.tint);
    assert_eq!(values.inline(subject).tint, None);
}

#[test]
fn caption_lookup_rejects_incomplete_or_custom_flags_and_tracks_the_selected_frame() {
    let mut values = colony(17);
    assert_eq!(Values::default().caption_atlas(*b"FRA"), None);
    assert_eq!(values.caption_atlas(*b"k_s"), Some(3));
    assert_eq!(values.caption_atlas(*b"K_S"), None);
    assert_eq!(values.caption_atlas(*b"FRA"), None);
    assert_eq!(values.caption_atlas(*b"C00"), None);
    values.entries[2].pattern = None;
    assert_eq!(values.caption_atlas(*b"C00"), None);
    values.entries[2].modes = Modes::default();
    assert_eq!(values.caption_atlas(*b"C00"), Some(2));
    let frame = Snapshot(Arc::new(values));
    let current = || input_values(|v| v.caption_atlas(*b"C00")).flatten();
    assert_eq!(current(), None);
    {
        let _scope = activate_for_input(&frame);
        assert_eq!(current(), Some(2));
        {
            let _nested = activate(&frame, true);
            assert_eq!(current(), None);
        }
        assert_eq!(current(), Some(2));
    }
    assert_eq!(current(), None);
    let mut values = Arc::into_inner(frame.0).unwrap();
    let tint = values.entries[1].tint.take();
    assert_eq!(values.caption_atlas(*b"C00"), None);
    values.entries[1].tint = tint;
    values.entries[2] = Entry::default();
    assert_eq!(values.caption_atlas(*b"C00"), None);
    values.entries[1].related = Some(packed(b"BAD", -1, 0));
    assert_eq!(values.caption_atlas(*b"C00"), None);
    let changed = Snapshot(Arc::new(values));
    let _scope = activate_for_input(&changed);
    assert_eq!(current(), None);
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
