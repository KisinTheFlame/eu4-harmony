pub(super) mod actions;
pub(super) mod header;
pub(in crate::drawing::panels) mod rivals;
mod status;
mod vassals;

use super::{panels, Binding, Local, Paint, Row, Sort, State, Tab, QUERY};
use crate::drawing::panels::tooltips::TipSet;
use crate::input::GuiPos;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{
        gui::{functions, overlapping},
        GuiEditBox, GuiElement,
    },
    points::Point,
};
use eu4_harmony_core_text::unicode::CountrySearchKey;
use eu4_harmony_core_world::domain::foreign::{Diplomacy, Opinion};
use panels::widgets::{WidgetPass, ICON_SIZE, LABEL_POS};
use std::ffi::{CStr, CString};

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xefb14c, "4c 8b 81 d0 02 00 00", "Feedback bar dimensions").uses(&[ICON_SIZE]),
        Point::keep(0xefb177, "4c 8b 88 88 02 00 00", "Feedback indicator position").uses(&[GuiElement::PLACE]),
        Point::keep(0xefb1bc, "4c 8b 88 60 02 00 00", "Feedback value position").uses(&[LABEL_POS]),
    ]
}

fn search(m: &Memory, root: usize) -> Result<Option<GuiEditBox>> {
    Ok(GuiEditBox::from_addr(functions::FIND_EDIT_BOX.call(m, [root, c"sort_search_edit".as_ptr() as usize])?))
}
pub(super) fn clear_search(m: &Memory, root: usize) -> Result<()> {
    if let Some(edit) = search(m, root)? {
        let editor = edit.editor().addr();
        let w = WidgetPass::new(m, &|| true);
        game_string::with_string(m, b"", |s| w.set(editor, panels::provinces::SET_EDITOR_TEXT, &[editor, s]))?;
        panels::provinces::DRAW_NAME.target().call(m, [edit.addr()])?;
    }
    Ok(())
}

fn opinions<'a>(input: &'a [Opinion], state: &State, query: &[u8]) -> Vec<&'a Opinion> {
    let mut rows: Vec<_> = input
        .iter()
        .filter(|c| {
            let included = match state.filter {
                1 => c.neighbor,
                2 => c.hostile,
                3 => c.access,
                4 => c.human,
                _ => true,
            };
            included && (query.is_empty() || CountrySearchKey::new(c.name.as_bytes()).matches(query))
        })
        .collect();
    rows.sort_by(|a, b| {
        let order = if state.sort == Sort::Opinion { b.towards.score.cmp(&a.towards.score) } else { a.name.as_bytes().cmp(b.name.as_bytes()) };
        if state.reverse {
            order.reverse()
        } else {
            order
        }
    });
    rows
}

struct Positions {
    indicator: GuiPos,
    label: GuiPos,
}
fn positions(bar: GuiPos, width: i32, value: i32) -> Positions {
    let [x, y] = bar.xy();
    let dx = ((i64::from(width) - 20) * i64::from(value.clamp(0, 100)) / 100) as i32;
    Positions { indicator: GuiPos::new(x - 12 + dx, y - 8), label: GuiPos::new(x - 5 + dx, y - 4) }
}

impl Paint<'_> {
    pub(super) fn diplomacy(&mut self, root: usize, tab: Tab, s: &Diplomacy) -> Result<()> {
        let own = s.target == self.display.viewer;
        let may_release = s.vassals.as_ref().is_some_and(|v| v.enabled);
        self.display.state.create_vassals &= may_release;
        let creating = self.display.state.create_vassals;
        let masked = creating || self.display.state.rivals || panels::dialogs::outgoing::modal_open(self.widgets.m, self.idler)?;
        self.header(root, s)?;
        for (key, show) in [(c"domesticpanel_bg_top", masked), (c"domesticpanel_bg_bottom", !masked), (c"topGold", !masked)] {
            if let Some(icon) = self.widgets.icon(root, key)? {
                self.widgets.scripted(icon.0, show)?;
            }
        }
        if let Some(icon) = self.widgets.icon(root, c"sort_search")? {
            self.widgets.visible(icon.0, tab == Tab::Opinions)?;
        }
        for (name, select) in [(c"show_diploactions", Tab::Actions), (c"show_opinions", Tab::Opinions), (c"show_diplofeedback", Tab::Feedback)] {
            if let Some(button) = self.widgets.button(root, name)? {
                self.widgets.visible(button.0, !masked)?;
                self.widgets.button_frame(button, 1 + i32::from(tab == select))?;
                let enable = select != Tab::Actions || !own;
                if enable && !masked {
                    self.bind(button, Binding::Local(Local::Tab(select)))?;
                }
                self.widgets.enabled(button, enable)?;
            }
        }
        for (name, show, enable, action) in [
            (c"button_createvassals", own && tab != Tab::Feedback, (!own || may_release) && !creating, Local::Vassals(true)),
            (c"button_view_player_country", !own, true, Local::Select(self.display.viewer)),
        ] {
            if let Some(button) = self.widgets.button(root, name)? {
                self.widgets.visible(button.0, show && !masked)?;
                if enable && show && !masked {
                    self.bind(button, Binding::Local(action))?;
                }
                self.widgets.enabled(button, enable)?;
            }
        }

        // Populate every container, including those behind another tab or a child window.
        self.opinion_rows(root, tab, &s.opinions)?;
        self.actions(root, s)?;
        self.statuses(root, s)?;
        self.rivals(root, s)?;
        self.display.icons.retain(|at, _| self.boxes.contains(at));
        self.vassals(root, s)?;
        self.feedback(root, tab, masked, s)?;
        for (name, show) in [
            (b"diploaction_list".as_slice(), tab == Tab::Actions),
            (b"diploopinion_list", tab == Tab::Opinions),
            (b"diplomatic_listbox", true),
            (b"provincelist", tab == Tab::Feedback && own && !s.interests.is_empty()),
        ] {
            self.list_visible(root, name, !masked && show)?;
        }
        for &(name, ref tip) in &s.tips {
            let at = if let Some(b) = self.widgets.button(root, name)? {
                b.0
            } else if let Some(label) = self.widgets.label(root, name)? {
                label.0
            } else if let Some(icon) = self.widgets.icon(root, name)? {
                icon.0
            } else {
                continue;
            };
            self.tips.tip(at, tip);
        }
        Ok(())
    }

    fn overlap(&mut self, window: usize, name: &[u8], template: &[u8], keys: impl Iterator<Item = Row>) -> Result<Vec<usize>> {
        let name = CString::new(name).map_err(|e| e.to_string())?;
        let at = self.widgets.overlapping_box(window, &name)?;
        if at == 0 {
            return Ok(Vec::new());
        }
        self.boxes.insert(at);
        let tags = keys
            .map(|r| match r {
                Row::Country(t) | Row::RivalSlot(_, t) => t.0,
                _ => unreachable!(),
            })
            .collect();
        let windows = self.display.icons.entry(at).or_default().update(&self.widgets, at, template, tags)?;
        self.widgets.set(at, overlapping::FORMAT, &[at])?;
        Ok(windows)
    }
    fn opinion_rows(&mut self, root: usize, tab: Tab, input: &[Opinion]) -> Result<()> {
        let table = tab == Tab::Opinions;
        for (name, action) in [
            (c"sort_name", Local::Sort(Sort::Name)),
            (c"sort_opinion", Local::Sort(Sort::Opinion)),
            (c"sort_opinion_1", Local::Filter(0)),
            (c"sort_opinion_2", Local::Filter(1)),
            (c"sort_opinion_3", Local::Filter(2)),
            (c"sort_opinion_4", Local::Filter(3)),
            (c"sort_opinion_5", Local::Filter(4)),
        ] {
            if let Some(button) = self.widgets.button(root, name)? {
                self.widgets.visible(button.0, table)?;
                self.widgets.button_frame(button, 0)?;
                self.bind(button, Binding::Local(action))?;
            }
        }
        let m = self.widgets.m;
        let mut query = Vec::new();
        if let Some(edit) = search(m, root)? {
            self.widgets.visible(edit.addr(), table)?;
            if table && edit.editor().text().len(m)? != 0 {
                query = game_string::read(m, self.display.owner + QUERY)?;
            }
        }
        if !table {
            return Ok(());
        }
        let rows = opinions(input, &self.display.state, &query);
        let template: &[u8] = if panels::development::rows::template(&self.widgets, b"diploopinionentry")? != 0 {
            b"diploopinionentry"
        } else {
            // The baseline defines the opinion controls in countryactionentry.
            b"countryactionentry"
        };
        let windows = self.rows(root, b"diploopinion_list", template, rows.iter().map(|c| Row::Country(c.tag)))?;
        for (window, c) in windows.into_iter().zip(rows) {
            let at = self.label(window, c"country_name", c.name.as_bytes())?;
            self.tips.tip(at, &c.name);
            for (name, value) in [(c"country_opinion", &c.towards), (c"country_opinion_2", &c.from)] {
                let at = self.label(window, name, value.label.as_bytes())?;
                self.tips.tip(at, &value.tooltip);
            }
            if let Some(button) = self.widgets.button(window, c"country_flag")? {
                self.widgets.row_country_shield(self.idler, window, button, c.tag, true)?;
                self.bind(button, Binding::Local(Local::Select(c.tag)))?;
            }
            self.button(window, c"button_diploaction", Local::Select(c.tag))?;
        }
        Ok(())
    }

    fn feedback(&mut self, root: usize, tab: Tab, masked: bool, s: &Diplomacy) -> Result<()> {
        let active = tab == Tab::Feedback;
        let visible = active && !masked;
        let own = s.target == self.display.viewer;
        let foreign = visible && !own;
        for (i, name) in
            [c"manual_manage_checkbox", c"friendly_checkbox", c"hostile_checkbox", c"threat_checkbox", c"neutral_checkbox", c"join_offensive_wars_checkbox"]
                .into_iter()
                .enumerate()
        {
            if let Some(b) = self.widgets.button(root, name)? {
                self.widgets.visible(b.0, foreign)?;
                if i == 5 && (!active || own) {
                    continue;
                }
                if let Some(f) = s.feedback.get(i) {
                    self.widgets.button_frame(b, 1 + i32::from(f.checked))?;
                    if let Some(cmd) = &f.command {
                        self.bind(b, Binding::Order(cmd.clone()))?;
                    } else {
                        self.widgets.enabled(b, false)?;
                    }
                } else {
                    self.widgets.button_frame(b, 1)?;
                    self.widgets.enabled(b, i == 0)?;
                }
            }
        }
        for key in [c"manual_manage_label", c"neutral_label", c"friendly_label", c"hostile_label", c"threat_label", c"trust_label", c"favors_label"] {
            if let Some(t) = self.widgets.label(root, key)? {
                self.widgets.scripted(t.0, foreign)?;
            }
        }
        for key in [
            c"feedback_bg",
            c"neutral_icon",
            c"friendly_icon",
            c"hostile_icon",
            c"threatened_icon",
            c"diplomacy_trust_progress_bar",
            c"diplomacy_trust_progress_frame",
            c"diplomacy_trust_progress_indicator",
            c"diplomacy_favors_progress_bar",
            c"diplomacy_favors_progress_frame",
            c"diplomacy_favors_progress_indicator",
        ] {
            if let Some(icon) = self.widgets.icon(root, key)? {
                self.widgets.visible(icon.0, foreign)?;
            }
        }
        for (bar, indicator, label, value) in [
            (c"diplomacy_trust_progress_bar", c"diplomacy_trust_progress_indicator", c"trust_value", s.trust),
            (c"diplomacy_favors_progress_bar", c"diplomacy_favors_progress_indicator", c"favors_value", s.favors),
        ] {
            if let Some(t) = self.widgets.label(root, label)? {
                self.widgets.scripted(t.0, foreign)?;
            }
            if active {
                self.gauge(root, bar, indicator, label, value, if own { 50 } else { value })?;
            }
        }
        for (key, show) in [(c"provincelist_label", true), (c"provincelist_desc", s.interests.is_empty())] {
            if let Some(t) = self.widgets.label(root, key)? {
                self.widgets.scripted(t.0, visible && own && show)?;
            }
        }
        let rows = self.rows(root, b"provincelist", b"province_overview_entry", s.interests.iter().map(|p| Row::Province(p.id)))?;
        for (row, p) in rows.into_iter().zip(&s.interests) {
            self.label(row, c"info_text", p.name.as_bytes())?;
            if let Some(b) = self.widgets.button_or_checkbox(row, c"prov_button")? {
                let id = panels::ProvinceId::new(p.id).ok_or("invalid interest province")?;
                self.bind(b, Binding::Province(id))?;
            }
        }
        Ok(())
    }
    fn gauge(&self, root: usize, bar: &CStr, indicator: &CStr, label: &CStr, text_value: i32, bar_percent: i32) -> Result<()> {
        let label = self.widgets.label(root, label)?;
        if let Some(t) = label {
            self.widgets.text(t, text_value.to_string().as_bytes())?;
        }
        let Some(bar) = self.widgets.icon(root, bar)? else { return Ok(()) };
        let mut origin = [0i32; 2];
        let mut size = [0i32; 2];
        self.widgets.call(bar.0, GuiElement::PLACED, &[bar.0, origin.as_mut_ptr() as usize])?;
        self.widgets.call(bar.0, ICON_SIZE, &[bar.0, size.as_mut_ptr() as usize])?;
        let pos = positions(GuiPos::from_raw(origin), size[0], bar_percent);
        if let Some(i) = self.widgets.icon(root, indicator)? {
            let [x, y] = pos.indicator.xy();
            self.widgets.set(i.0, GuiElement::PLACE, &[i.0, x as u32 as usize | ((y as u32 as usize) << 32)])?;
        }
        if let Some(t) = label {
            self.widgets.set(t.0, LABEL_POS, &[t.0, std::ptr::from_ref(&pos.label) as usize])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{GameText, Tag};
    #[test]
    fn progress_follows_the_effective_bar() {
        let trust = GuiPos::new(409, 354);
        let own = positions(trust, 94, 50);
        assert_eq!(own.indicator.xy(), [434, 346]);
        assert_eq!(own.label.xy(), [441, 350]);
        let foreign = positions(trust, 93, 40);
        assert_eq!(foreign.indicator.xy(), [426, 346]);
        assert_eq!(foreign.label.xy(), [433, 350]);
        let favors = positions(GuiPos::new(409, 384), 94, 50);
        assert_eq!(favors.indicator.xy(), [434, 376]);
        assert_eq!(favors.label.xy(), [441, 380]);
        assert_eq!(positions(trust, 120, 130).label.xy(), [504, 350]);
    }
    #[test]
    fn opinions_intersect_search_with_each_filter_and_keep_ties_stable() {
        let value = |score| eu4_harmony_core_world::domain::foreign::OpinionValue { score, label: GameText::empty(), tooltip: GameText::empty() };
        let row = |n, name, score| Opinion {
            tag: Tag(n),
            name: GameText::from_bytes(name).unwrap(),
            towards: value(score),
            from: value(0),
            neighbor: n == 1,
            human: n == 2,
            hostile: n == 3,
            access: n < 3,
        };
        let rows = [row(1, "France", 55), row(2, "England", -2), row(3, "Austria", 55)];
        let ids = |filter, sort, reverse, query: &[u8]| {
            opinions(&rows, &State { filter, sort, reverse, ..Default::default() }, query).into_iter().map(|o| o.tag.0).collect::<Vec<_>>()
        };
        assert_eq!(ids(0, Sort::Name, false, b""), [3, 2, 1]);
        assert_eq!(ids(0, Sort::Opinion, false, b""), [1, 3, 2]);
        assert_eq!(ids(0, Sort::Opinion, true, b""), [2, 1, 3]);
        assert_eq!(ids(1, Sort::Name, false, b"fran"), [1]);
        assert_eq!(ids(2, Sort::Name, false, b""), [3]);
        assert_eq!(ids(3, Sort::Name, false, b""), [2, 1]);
        assert!(ids(4, Sort::Name, false, b"fran").is_empty());
    }
}
