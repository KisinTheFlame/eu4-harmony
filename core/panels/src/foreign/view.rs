use super::*;

impl From<Local> for Binding {
    fn from(value: Local) -> Self {
        Self::Local(value)
    }
}

pub(super) fn available(intent: Option<Binding>) -> Click<Binding> {
    match intent {
        Some(intent) => Click::Action { enabled: true, intent },
        None => Click::Decorative { enabled: false },
    }
}
impl PanelAction<Binding> for Choice {
    fn click(&self) -> Click<Binding> {
        available(self.command.clone().map(|cmd| match &self.confirm {
            Some(prompt) => Binding::Confirm(cmd, prompt.clone()),
            None => Binding::Order(cmd),
        }))
    }
    fn tip(&self) -> TipSpec<'_> {
        (&self.tooltip).into()
    }
}

// The page uses ordinary buttons, even for empty rival slots. Keep the
// receiver when the flag texture is temporarily unavailable.
pub(super) fn shield<'a>(name: &'a CStr, tag: Tag, click: Click<Binding>, tip: impl Into<TipSpec<'a>>) -> ButtonNode<'a, Binding> {
    ButtonNode::new(name, click, tip).country_button(tag).show(RowScripted(true))
}

pub(super) fn caption(w: &WidgetPass, b: crate::widgets::Button, value: &GameText) -> Result<()> {
    game_string::with_string(w.m, value.as_bytes(), |s| w.set(b.0, CAPTION, &[b.0, s, 0]))
}

pub(super) fn sync_closed_popups(w: &WidgetPass, root: usize, page: Page, state: &State) -> Result<()> {
    let hide = |name: &[u8]| w.window(w.subwindow(root, name)?, false);
    match page {
        Page::Diplomacy => {
            if !state.menu.is_open(Menu::Rivals) {
                hide(b"select_rivals_window")?;
            }
            if !state.menu.is_open(Menu::Vassals) {
                hide(b"vassal_select_window")?;
            }
        }
        Page::Trade => {
            if state.merchant.is_closed() {
                hide(b"send_merchant_window")?;
                hide(b"trade_node_list_window")?;
            }
        }
        Page::Subjects => {
            if !state.menu.is_open(Menu::Colonies) {
                hide(b"colony_select_window")?;
            }
            if !state.menu.is_open(Menu::Focus) {
                hide(b"subject_military_focus_window")?;
            }
            if state.subject().is_none() {
                hide(b"subject_interaction_window")?;
                hide(b"selected_subject_window")?;
            }
        }
    }
    Ok(())
}

impl View<'_, '_> {
    fn disable(&mut self, names: &[&CStr]) -> Result<()> {
        for name in names {
            self.button(ButtonNode::new(name, available(None), TipSpec::Empty))?;
        }
        Ok(())
    }
    // An outstanding demand can span input frames. Close native popups and
    // hide stale rows until this viewer and selection have a publication.
    pub(super) fn pending(&mut self, page: Page) -> Result<()> {
        let w = self.widgets();
        let root = self.window().addr();
        let hide = |name: &[u8]| w.window(w.subwindow(root, name)?, false);
        match page {
            Page::Diplomacy => {
                hide(b"select_rivals_window")?;
                hide(b"vassal_select_window")?;
                // Preserve the checkbox's scripted defaults or last feedback state.
                self.button(ButtonNode::new(c"join_offensive_wars_checkbox", Click::Inactive, TipSpec::Empty).show(Element(false)))?;
                self.disable(&[
                    c"show_diploactions",
                    c"show_opinions",
                    c"show_diplofeedback",
                    c"button_view_player_country",
                    c"button_createvassals",
                    c"manual_manage_checkbox",
                    c"friendly_checkbox",
                    c"hostile_checkbox",
                    c"threat_checkbox",
                    c"neutral_checkbox",
                    c"sort_name",
                    c"sort_opinion",
                    c"sort_opinion_1",
                    c"sort_opinion_2",
                    c"sort_opinion_3",
                    c"sort_opinion_4",
                    c"sort_opinion_5",
                ])?;
                for name in [b"diploopinion_list".as_slice(), b"diploaction_list", b"diplomatic_listbox", b"provincelist"] {
                    self.list_visible(ListSpec::list(name), false)?;
                }
            }
            Page::Trade => {
                self.disable(&[c"promote_mercantilism"])?;
                hide(b"send_merchant_window")?;
                hide(b"trade_node_list_window")?;
                self.trade_shields(None)?;
            }
            Page::Subjects => {
                for name in [
                    b"colony_select_window".as_slice(),
                    b"subject_interaction_window",
                    b"selected_subject_window",
                    b"subject_military_focus_window",
                    b"country_subjects_info",
                ] {
                    hide(name)?;
                }
                for name in [b"subjects_listbox".as_slice(), b"interactions_listbox"] {
                    self.list_visible(ListSpec::smooth(name), false)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn button_tips(&mut self, tips: &[eu4_harmony_core_domain::foreign::ButtonTip]) -> Result<()> {
        // The definition hashes are checked in tooltip::demands. Leave both
        // halves to that lookup if the effective .gui supplies either one.
        const MAIN_HASH: usize = 0x70;
        const DELAYED_HASH: usize = 0x78;
        let m = self.memory();
        for tip in tips {
            let Some(button) = self.widgets().button(self.window().addr(), tip.name)? else { continue };
            let def = m.ptr(button.0 + eu4_harmony_core_native::objects::GuiElement::DEFINITION)?;
            if def == 0 || (m.u64(def + MAIN_HASH)? == 0 && m.u64(def + DELAYED_HASH)? == 0) {
                self.element_tip(DisplayedObjectId::from_addr(button.0), &tip.main);
            }
        }
        Ok(())
    }

    pub(super) fn captioned(&mut self, node: ButtonNode<Binding>, value: &GameText) -> Result<()> {
        self.paint_button(node, |w, b| caption(w, b, value)).map(drop)
    }
}
