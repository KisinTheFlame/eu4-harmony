//! Classify the segments the native camera kept, in their original order.
//! See 0x12ddac7..0x12ddd20 and docs/game/interface/map-drawing-reads.md.
//! All slices belong to the captured frame. No game memory is consulted here.

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Province {
    /// Includes the selection bit projected before this part of the pass.
    pub(super) flags: u8,
    pub(super) owner: i16,
    pub(super) group: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Segment {
    pub(super) left: u16,
    pub(super) right: u16,
    pub(super) kind: u8,
    pub(super) mode_flag: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Visible {
    pub(super) segment: u16,
    pub(super) views: u8,
}

pub(super) struct Inputs<'a> {
    pub(super) provinces: &'a [Province],
    pub(super) segments: &'a [Segment],
    pub(super) countries: &'a [u32],
    pub(super) country_limit: u32,
    pub(super) selected: u32,
    pub(super) show_group: bool,
    pub(super) alternate: bool,
    pub(super) special_province: i16,
    pub(super) special_color: u8,
    pub(super) map_mode: i32,
}

/// The native list item, read again in 0x12ddf00.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) segment: u16,
    pub(super) color: u8,
    pub(super) views: u8,
}

const _: () = assert!(std::mem::size_of::<Entry>() == 4);

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Lists(pub(super) [Vec<Entry>; 9]);

impl Inputs<'_> {
    fn marked(&self, owner: i16) -> bool {
        // movsx then an unsigned comparison. A negative index fails the
        // bound even if its low bits name a marked country.
        let index = owner as u32;
        index < self.country_limit && self.countries[(index >> 5) as usize] & (1 << (index & 31)) != 0
    }

    fn color(&self, segment: Segment, left: Province, right: Province, selected_group: i32) -> u8 {
        let flags = left.flags | right.flags;
        if flags & 4 != 0 {
            return 6;
        }
        let group_border = selected_group != 0
            && left.group != right.group
            && (left.group == selected_group || right.group == selected_group)
            && u32::from(segment.left) != self.selected
            && u32::from(segment.right) != self.selected;
        if flags & 1 != 0 || group_border {
            return 1;
        }
        if left.owner != right.owner && (self.marked(left.owner) || self.marked(right.owner)) {
            return 7;
        }
        if flags & 2 != 0 {
            return 5 + u8::from(self.alternate);
        }
        // The override is sign-extended, the two province numbers are zero-extended.
        let special = i32::from(self.special_province);
        if i32::from(segment.left) == special || i32::from(segment.right) == special {
            return self.special_color;
        }
        if self.map_mode == 0x1a && segment.mode_flag == 1 {
            return 11;
        }
        0
    }
}

impl Lists {
    fn fill(&mut self, inputs: &Inputs<'_>, visible: &[Visible]) -> Option<()> {
        if visible.is_empty() {
            return Some(());
        }
        if (inputs.country_limit as usize).div_ceil(32) > inputs.countries.len() {
            return None;
        }
        let group = if inputs.show_group { inputs.provinces.get(inputs.selected as usize)?.group } else { 0 };
        for &Visible { segment, views } in visible {
            let &source = inputs.segments.get(usize::from(segment))?;
            let &left = inputs.provinces.get(usize::from(source.left))?;
            let &right = inputs.provinces.get(usize::from(source.right))?;
            let color = inputs.color(source, left, right, group);
            self.0.get_mut(usize::from(source.kind))?.push(Entry { segment, color, views });
        }
        Some(())
    }
}

/// Reuse list capacity. An inconsistent capture leaves no previous or partial output.
pub(super) fn classify(inputs: &Inputs<'_>, visible: &[Visible], out: &mut Lists) -> bool {
    out.0.iter_mut().for_each(Vec::clear);
    if out.fill(inputs, visible).is_none() {
        out.0.iter_mut().for_each(Vec::clear);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame<'a>(provinces: &'a [Province], segments: &'a [Segment]) -> Inputs<'a> {
        Inputs {
            provinces,
            segments,
            countries: &[],
            country_limit: 0,
            selected: 0,
            show_group: false,
            alternate: false,
            special_province: -1,
            special_color: 9,
            map_mode: 0,
        }
    }

    fn single(inputs: &Inputs<'_>) -> u8 {
        let mut lists = Lists::default();
        assert!(classify(inputs, &[Visible { segment: 0, views: 2 }], &mut lists));
        lists.0[0][0].color
    }

    #[test]
    fn overlapping_highlights_follow_native_priority_on_either_side() {
        let segments = [Segment { left: 0, right: 1, mode_flag: 1, kind: 0 }];
        for (flags, marked, alternate, expected) in
            [(7, true, true, 6), (3, true, true, 1), (2, true, false, 7), (2, false, false, 5), (2, false, true, 6), (0, false, true, 9)]
        {
            for side in 0..2 {
                let mut provinces = [Province { owner: 31, ..Province::default() }, Province { owner: 32, ..Province::default() }];
                provinces[side].flags = flags;
                let mut inputs = frame(&provinces, &segments);
                inputs.countries = if marked { &[0, 1] } else { &[0, 0] };
                inputs.country_limit = 33;
                inputs.alternate = alternate;
                inputs.special_province = 1;
                inputs.map_mode = 0x1a;
                assert_eq!(single(&inputs), expected);
            }
        }
    }

    #[test]
    fn groups_mark_only_external_edges_away_from_the_selected_province() {
        let provinces = [3, 3, 4, 0, 3].map(|group| Province { group, ..Province::default() });
        for (left, right, selected, expected) in [(1, 2, 0, 1), (2, 1, 0, 1), (1, 4, 0, 0), (2, 3, 0, 0), (0, 2, 0, 0), (1, 2, 3, 0)] {
            let segments = [Segment { left, right, ..Segment::default() }];
            let mut inputs = frame(&provinces, &segments);
            inputs.selected = selected;
            assert_eq!(single(&inputs), 0);
            inputs.show_group = true;
            assert_eq!(single(&inputs), expected);
        }
    }

    #[test]
    fn owner_index_is_signed_and_country_limit_excludes_padding_bits() {
        let segments = [Segment { left: 0, right: 1, ..Segment::default() }];
        for (left, right, expected) in [(31, 31, 0), (31, -1, 7), (-1, 32, 7), (-1, 33, 0)] {
            let provinces = [left, right].map(|owner| Province { owner, ..Province::default() });
            let mut inputs = frame(&provinces, &segments);
            inputs.countries = &[1 << 31, 3];
            inputs.country_limit = 33;
            assert_eq!(single(&inputs), expected);
        }
    }

    #[test]
    fn mode_color_requires_the_exact_flag_and_a_nonmatching_override() {
        let provinces = [Province::default()];
        for (mode_flag, map_mode, expected) in [(1, 0x1a, 11), (2, 0x1a, 0), (1, 0, 0)] {
            let segments = [Segment { mode_flag, ..Segment::default() }];
            let mut inputs = frame(&provinces, &segments);
            inputs.map_mode = map_mode;
            assert_eq!(single(&inputs), expected);
        }
        // A disabled override (-1) cannot match a zero-extended 0xffff endpoint.
        let inputs = frame(&[], &[]);
        assert_eq!(inputs.color(Segment { right: u16::MAX, ..Segment::default() }, provinces[0], provinces[0], 0), 0);
    }

    #[test]
    fn lists_keep_camera_order_and_masks_and_clear_on_empty_or_invalid_frames() {
        let segments = [8, 4, 7, 6, 5, 4, 3, 2, 1, 0].map(|kind| Segment { kind, ..Segment::default() });
        let provinces = [Province::default()];
        let mut inputs = frame(&provinces, &segments);
        let mut out = Lists::default();
        let visible = [5, 3, 4, 2, 1, 0, 6, 7, 8, 9].map(|segment| Visible { segment, views: if segment == 5 { 4 } else { 1 } });
        assert!(classify(&inputs, &visible, &mut out));
        assert!(out.0.iter().all(|list| !list.is_empty()));
        assert_eq!(out.0[4], [Entry { segment: 5, color: 0, views: 4 }, Entry { segment: 1, color: 0, views: 1 }]);
        let capacity = out.0[4].capacity();
        assert!(classify(&inputs, &[], &mut out));
        assert_eq!(out, Lists::default());
        assert_eq!(out.0[4].capacity(), capacity);
        for invalid in [Segment { kind: 9, ..Segment::default() }, Segment { right: 1, ..Segment::default() }] {
            let bad = [invalid, segments[1]];
            assert!(!classify(&frame(&provinces, &bad), &[visible[4], visible[5]], &mut out));
            assert_eq!(out, Lists::default());
        }
        inputs.country_limit = 1;
        assert!(!classify(&inputs, &visible, &mut out));
        inputs.country_limit = 0;
        inputs.show_group = true;
        inputs.selected = 1;
        assert!(!classify(&inputs, &visible, &mut out));
        assert_eq!(out, Lists::default());
    }
}
