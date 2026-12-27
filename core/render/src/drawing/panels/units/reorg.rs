//! The two lists can be sorted independently without changing the order
//! of the source unit that the simulation uses for a half transfer.
use super::*;
use eu4_harmony_core_native::objects::GuiButton;
use panels::widgets::Button;
use std::cmp::Reverse;

pub(super) enum Control {
    Category(usize),
    Transfer,
}

impl Control {
    pub(super) fn apply(self, w: &WidgetPass, button: Button) -> Result<()> {
        let clickable = match self {
            Self::Category(kind) => {
                w.button_frame(button, kind as i32 + 1)?;
                false
            }
            Self::Transfer => true,
        };
        w.enabled(button, true)?;
        for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
            w.set(button.0, slot, &[button.0, usize::from(clickable)])?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Column {
    #[default]
    Type,
    Condition,
}

#[derive(Default)]
pub(super) struct Order {
    column: Column,
    toggle: bool,
}

impl Order {
    pub(super) fn select(&mut self, column: Column) {
        if self.column == column {
            self.toggle = !self.toggle;
        }
        self.column = column;
    }

    pub(super) fn sorted<'a>(&self, members: &'a [Subunit]) -> Vec<&'a Subunit> {
        let mut rows: Vec<_> = members.iter().collect();
        match (self.column, self.toggle) {
            (Column::Type, false) => rows.sort_by_key(|r| (r.kind, Reverse(&r.type_key), Reverse(r.strength))),
            (Column::Type, true) => rows.sort_by_key(|r| (Reverse(r.kind), &r.type_key, Reverse(r.strength))),
            (Column::Condition, false) => rows.sort_by_key(|r| (r.strength, r.kind, Reverse(&r.type_key))),
            (Column::Condition, true) => rows.sort_by_key(|r| (Reverse(r.strength), r.kind, Reverse(&r.type_key))),
        }
        rows
    }
}

pub(super) fn submit(m: &Memory, idler: usize, root: HostWindowId, context: PublicationRoot, actor: Tag, command: Option<Command>) -> Result<()> {
    let Some(command) = command else { return Ok(()) };
    if native::ordered() && Windows::get(m, idler)?.reorg == root.addr() {
        let order = panels::OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Units(command) };
        panels::map_prompts::submit(context, [order]).map_err(|e| format!("unit transfer refused: {e:?}"))?;
        let _ = panels::play_named_sound_once(m, b"transferregimentship");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_buttons_stay_enabled_for_help_but_only_transfers_report_clicks() {
        use eu4_harmony_core_native::{
            objects::{gui::classes, GuiElement},
            test_image::{Image, Object},
        };
        extern "C" fn enable(button: usize, value: usize) {
            Memory { base: 0 }.write(button + GuiButton::STATE, &(if value == 0 { GuiButton::STATE_DISABLED } else { 0 }).to_le_bytes()).unwrap();
        }
        extern "C" fn left(button: usize, value: usize) {
            Memory { base: 0 }.write(button + GuiButton::LEFT_CLICK, &[value as u8]).unwrap();
        }
        extern "C" fn right(button: usize, value: usize) {
            Memory { base: 0 }.write(button + GuiButton::RIGHT_CLICK, &[value as u8]).unwrap();
        }
        let image = Image::new();
        image
            .u64(classes::BUTTON + GuiElement::FRAME, 0)
            .u64(classes::BUTTON + GuiElement::ENABLE, enable as *const () as usize as u64)
            .u64(classes::BUTTON + GuiButton::SET_LEFT_CLICK, left as *const () as usize as u64)
            .u64(classes::BUTTON + GuiButton::SET_RIGHT_CLICK, right as *const () as usize as u64);
        let m = image.memory();
        let w = WidgetPass::new(m, &|| true);
        let object = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64).i32(GuiButton::STATE, GuiButton::STATE_DISABLED);
        let button = GuiButton::from_addr(object.at()).unwrap();
        for kind in 0..7 {
            Control::Transfer.apply(&w, Button(button.addr())).unwrap();
            assert!(button.left_click(m).unwrap() && button.right_click(m).unwrap());
            Control::Category(kind).apply(&w, Button(button.addr())).unwrap();
            assert!(!button.left_click(m).unwrap() && !button.right_click(m).unwrap());
            assert_ne!(button.state(m).unwrap(), GuiButton::STATE_DISABLED);
            assert_eq!(button.frame(m).unwrap(), kind as i32 + 1);
        }
    }

    #[test]
    fn sort_toggles_are_independent_and_survive_column_changes() {
        let members = [(1, 1, b'b', 500), (2, 0, b'a', 500), (3, 0, b'b', 500), (4, 0, b'a', 700), (5, 0, b'a', 200)]
            .map(|(id, kind, key, strength)| Subunit { id, kind, type_key: Box::new([key]), strength, ..Default::default() });
        let ids = |selection: &Selection, side: Side| selection.reorg_order[side as usize].sorted(&members).iter().map(|row| row.id).collect::<Vec<_>>();
        let mut selection = Selection::default();
        assert_eq!(ids(&selection, Side::Left), [3, 4, 2, 5, 1]);
        selection.apply(&Local::SortReorg(Side::Left, Column::Type));
        assert_eq!(ids(&selection, Side::Left), [1, 4, 2, 5, 3]);
        selection.apply(&Local::SortReorg(Side::Left, Column::Condition));
        selection.apply(&Local::SortReorg(Side::Right, Column::Condition));
        assert_eq!(ids(&selection, Side::Left), [4, 3, 2, 1, 5]);
        assert_eq!(ids(&selection, Side::Right), [5, 3, 2, 1, 4]);
        selection.apply(&Local::SortReorg(Side::Left, Column::Condition));
        assert_eq!(ids(&selection, Side::Left), ids(&selection, Side::Right));
        assert_eq!(members.map(|r| r.id), [1, 2, 3, 4, 5]);
    }
}
