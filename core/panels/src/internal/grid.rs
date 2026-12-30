//! Religion grids follow the effective dimensions and native fill order.
use super::*;
use eu4_harmony_core_native::game_string;
const DIMENSIONS: usize = 0x160;
const LOCATION: usize = 0x168;
const FRONT: usize = 0x60;
const RELEASE: usize = 0x78;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1060247, "48 8b 87 60 01 00 00 48 8b d8 48 c1 eb 20 0f af d8", "Live teaching grid dimensions").uses(&[DIMENSIONS]),
        Point::keep(0x10624cf, "48 8b 87 60 01 00 00 48 8b d8 48 c1 eb 20 0f af d8", "Live ancestor grid dimensions").uses(&[DIMENSIONS]),
        Point::keep(0x10618ec, "48 8b 58 48", "Create the ancestor picker").uses(&[GuiManager::CREATE_WINDOW]),
        Point::keep(0x1061993, "ff 90 68 01 00 00 48 8b 8e f0 01 00 00 48 8b 01 48 8b 55 48 ff 50 30", "Anchor the ancestor picker to its grid entry")
            .uses(&[LOCATION, GuiWindow::SET_POSITION]),
        Point::keep(0x1061bfe, "ff 50 60", "Raise the ancestor picker").uses(&[FRONT]),
        Point::keep(0x1060fe5, "48 8b b0 b0 02 00 00", "Choose the ancestor personality sprite").uses(&[0x2b0]),
        Point::keep(0x105e4c1, "ff 90 68 01 00 00 49 8b 8e d0 02 00 00 48 8b 01 48 8b 55 40 ff 50 30", "Anchor the teaching picker to the add button")
            .uses(&[LOCATION, GuiWindow::SET_POSITION]),
        Point::keep(0x105e634, "ff 50 60", "Raise the teaching picker").uses(&[FRONT]),
        Point::keep(0x105e36f, "ff 50 78", "Release the teaching picker").uses(&[RELEASE]),
    ]
}

pub(super) fn show_picker(w: &WidgetPass, popup: &mut usize, anchor: usize, template: &[u8]) -> Result<()> {
    let m = w.m;
    let fresh = *popup == 0;
    if fresh {
        let at = GuiManager::current(m)?.ok_or("missing GUI manager")?.addr();
        *popup = game_string::with_string(m, template, |name| w.call(at, GuiManager::CREATE_WINDOW, &[at, name]))?;
    }
    if *popup != 0 && (fresh || m.u8(*popup + GuiWindow::OPEN)? == 0) {
        let mut pos = 0u64;
        w.call(anchor, LOCATION, &[anchor, std::ptr::from_mut(&mut pos) as usize])?;
        w.set(*popup, GuiWindow::SET_POSITION, &[*popup, pos as usize])?;
        w.window(*popup, true)?;
        w.set(*popup, FRONT, &[*popup])?;
    }
    Ok(())
}

pub(super) fn release_picker(m: &Memory, popup: usize) {
    if popup != 0 && m.ptr(popup) == Ok(m.at(classes::WINDOW)) && m.u8(popup + GuiWindow::DEAD) == Ok(0) {
        let gui = popup + GuiWindow::GUI;
        let _ = WidgetPass::new(m, &panels::on_gui_thread).set(gui, RELEASE, &[gui]);
    }
}

impl View<'_, '_> {
    pub(super) fn rite_cells(&mut self, template: &[u8], draw: impl FnMut(&mut View, usize) -> Result<()>) -> Result<()> {
        let w = self.widgets();
        let m = w.m;
        let grid = w.grid(self.window().addr(), b"gridbox")?;
        if grid == 0 {
            return Ok(());
        }
        let columns = m.i32(grid + DIMENSIONS)?;
        let rows = m.i32(grid + DIMENSIONS + 4)?;
        let Some(count) = columns.checked_mul(rows).filter(|n| columns > 0 && (1..=256).contains(n)) else { return Err("invalid religion grid size".into()) };
        let slots = (0..count as usize).map(|i| RowSpec::new(i, template).slot(columns as u64));
        self.rows(ListSpec::batched_grid(b"gridbox"), slots, draw)
    }
    pub(super) fn gurus(
        &mut self,
        faith: &mut Faith,
        popup: Subpanel<Local>,
        gurus: Option<&eu4_harmony_core_domain::internal::Options>,
        teachings: Option<&eu4_harmony_core_domain::internal::Options>,
    ) -> Result<()> {
        let guru_items = gurus.map_or(&[][..], |o| o.items.as_ref());
        let guru_tips = gurus.map_or(&[][..], |o| o.row_tips.as_ref());
        let teaching_items = teachings.map_or(&[][..], |o| o.items.as_ref());
        let teaching_tips = teachings.map_or(&[][..], |o| o.row_tips.as_ref());
        let can_pick = teachings.is_some_and(|o| o.enabled);

        let selected = popup.is_open(Local::Rite(Rite::Teaching)) && can_pick;
        let window = self.subwindow(b"sikh_guru_window", Some(!guru_items.is_empty()))?;
        let Some(mut window) = window else { return self.widgets().window(faith.teaching_picker, false) };
        if !selected && faith.teaching_picker != 0 {
            window.widgets().window(faith.teaching_picker, false)?;
        }
        for (idx, (key, guru)) in [b"current_guru".as_slice(), b"next_guru"].into_iter().zip(guru_items).enumerate() {
            if let Some(mut host) = window.subwindow(key, None)? {
                let tip = guru_tips.get(idx).filter(|t| !t.main.is_empty());
                host.label_tip(c"name", &guru.choice.title, tip)?;
                host.label_tip(c"effect", &guru.choice.detail, tip)?;
            }
        }
        let taken = teaching_items.partition_point(|e| e.frame == 2);
        let mut anchor = None;
        if let Some(mut parent) = window.subwindow(b"teachings", None)? {
            parent.rite_cells(b"guru_teaching_entry", |cell, i| {
                let add = i == taken;
                let tip = teachings.filter(|_| add).map(|g| &g.button);
                cell.button(ButtonNode::new(c"frame_button", Click::Inactive, tip).show(Scripted(true)))?;
                let action = click(can_pick.then_some(Local::Rite(Rite::Teaching).into()));
                cell.button(ButtonNode::new(c"add_button", action, tip).show(Scripted(add)))?;
                let taken_choice = (i < taken).then(|| &teaching_items[i].choice);
                let taken_click = taken_choice.map_or(Click::Inactive, PanelAction::click);
                cell.button(ButtonNode::new(c"button", taken_click, taken_choice).show(Scripted(i < taken)))?;
                if add && can_pick {
                    anchor = Some(cell.window());
                }
                Ok(())
            })?;
        }
        if !selected {
            return Ok(());
        }
        let Some(anchor) = anchor else { return self.widgets().window(faith.teaching_picker, false) };
        show_picker(self.widgets(), &mut faith.teaching_picker, anchor.addr(), b"guru_new_teachings_list")?;
        let Some(picker) = GuiWindow::from_addr(faith.teaching_picker) else { return Ok(()) };
        let mut picker = self.at_window(picker);
        picker.local(c"close_button", Local::Back, TipSpec::Empty)?;
        picker.entries(b"list", b"potential_guru_teaching_entry", &teaching_items[taken..], |row, item| {
            let index = item.id as usize;
            let tip = teaching_tips.get(index);
            row.label_tip(c"name", &item.choice.title, tip)?;
            row.label_tip(c"effect", &item.choice.detail, tip)?;
            let mut button = if index == taken {
                ButtonNode::local(c"button", Local::Back, TipSpec::Empty)
            } else {
                let click = click(item.choice.command.clone().map(|cmd| match &item.choice.confirm {
                    Some(prompt) => Action::PickTeaching(cmd, prompt.clone()),
                    None => Action::Post(cmd),
                }));
                ButtonNode::new(c"button", click, &item.choice)
            };
            // Preserve the complete teaching tooltip, including delayed text.
            if let Some(tip) = tip.filter(|t| !t.is_empty()) {
                button = button.tip(tip);
            }
            row.button(button).map(drop)
        })
    }
}
