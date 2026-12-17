//! A list can reuse a window and its controls for a different row.
//! Read only GUI bindings, never the country or decision they denote.
use super::{list, native, Target, OWNER};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{
        campaign::Tag,
        gui::{classes, list_box},
    },
    points::Point,
};
use eu4_harmony_core_render::drawing::interaction::{bound_action, BoundAction};

const ROWS: usize = 0xe0;
const ROW_WINDOW: usize = 8;
const OPINION: usize = 0x1d3a8a8;
const OPINION_ENTRY: usize = 0x1d3a7e8;
const INTERFACE: usize = 0x38;
const SELECTED: usize = 0x140;
const CANDIDATE: usize = 0x148;

pub(in super::super::super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xefc6c4, "48 8d 05 dd e1 e3 00 49 89 06 48 8d 05 13 e1 e3 00 49 89 46 38", "concrete country opinion row and list entry").uses(&[
            OPINION,
            OPINION_ENTRY,
            INTERFACE,
        ]),
        Point::method(OPINION, 0x20, 0xef4550, "open a country from a diplomatic opinion row"),
        Point::keep(0xef4550, "48 8b 91 48 01 00 00 48 8b 49 58 e9 10 d3 00 00", "country read at opinion row activation").uses(&[CANDIDATE]),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    Outside,
    Unknown,
    Order(BoundAction),
    Opinion { selected: Tag, candidate: Tag },
}

impl Row {
    fn opinion(m: &Memory, owner: usize, window: usize) -> Result<Self> {
        let Some(root) = owner.checked_sub(list_box::ELEMENT) else { return Ok(Self::Unknown) };
        if window == 0 || m.ptr(root)? != m.at(classes::LIST_BOX) || m.u8(root + ROWS + list::CHANGING)? != 0 {
            return Ok(Self::Unknown);
        }
        let count = containers::bounded(m.i32(root + ROWS + list::COUNT)?, containers::MOST)?;
        let mut node = m.ptr(root + ROWS + list::HEAD)?;
        for _ in 0..count {
            if node == 0 || m.u8(node + list::REMOVED)? != 0 {
                break;
            }
            let entry = m.ptr(node + list::ITEM)?;
            if entry == 0 || m.ptr(entry)? != m.at(OPINION_ENTRY) {
                break;
            }
            if m.ptr(entry + ROW_WINDOW)? == window {
                let Some(row) = entry.checked_sub(INTERFACE) else { break };
                if m.ptr(row)? != m.at(OPINION) {
                    break;
                }
                let selected = Tag(m.u64(row + SELECTED)?);
                let candidate = Tag(m.u64(row + CANDIDATE)?);
                if selected.normal() && candidate.normal() {
                    return Ok(Self::Opinion { selected, candidate });
                }
                break;
            }
            node = m.ptr(node + list::NEXT)?;
        }
        Ok(Self::Unknown)
    }

    pub(super) fn read(m: &Memory, hit: Target) -> Result<Self> {
        let mut node = hit.node;
        let mut window = 0;
        for _ in 0..128 {
            if node == 0 {
                return Ok(Self::Outside);
            }
            let owner = m.ptr(node + OWNER)?;
            if owner != 0 {
                let class = m.ptr(owner)?;
                if class == m.at(list_box::ELEMENT_CLASS) {
                    if let Some(action) = bound_action(hit.owner) {
                        return Ok(Self::Order(action));
                    }
                    return Self::opinion(m, owner, window);
                }
                if class == m.at(classes::WINDOW_GUI) {
                    window = native::window_of(m, node)?.unwrap_or(0);
                }
            }
            node = m.ptr(node + native::PARENT)?;
        }
        Ok(Self::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    #[test]
    fn an_opinion_row_retains_both_tags_even_when_the_control_is_reused() {
        let image = Image::new();
        let m = image.memory();
        let row = Object::new(0x158)
            .u64(0, m.at(OPINION) as u64)
            .u64(INTERFACE, m.at(OPINION_ENTRY) as u64)
            .u64(INTERFACE + ROW_WINDOW, 7)
            .u64(SELECTED, 0x0100_0001_0041_5246)
            .u64(CANDIDATE, 0x0100_0002_0047_4e45);
        let entry = Object::new(0x28).u64(list::ITEM, (row.at() + INTERFACE) as u64);
        let root = Object::new(0x128).u64(0, m.at(classes::LIST_BOX) as u64).u64(ROWS, entry.at() as u64).i32(ROWS + list::COUNT, 1);
        let current = || Row::opinion(m, root.at() + list_box::ELEMENT, 7).unwrap();
        let old = current();
        assert!(matches!(old, Row::Opinion { .. }));
        assert!(old == current());
        row.set(CANDIDATE, &0x0100_0003_0054_4143u64.to_le_bytes());
        assert!(old != current());
        row.set(INTERFACE, &0usize.to_le_bytes());
        assert!(current() == Row::Unknown);
    }
}
