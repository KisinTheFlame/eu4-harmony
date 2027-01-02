pub(super) mod actions;
pub(super) mod header;
pub(crate) mod rivals;
mod status;
mod vassals;

use super::*;
use eu4_harmony_core_domain::foreign::{Diplomacy, Opinion};
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{gui::functions, GuiEditBox, GuiElement},
    points::Point,
};

use panels::widgets::{ICON_SIZE, LABEL_POS};

pub(super) const STATUS_LIST_WIDTH: usize = 0x1c0;
pub(super) const STATUS_BOX_SIZE: usize = 0xd0;
pub(super) const STATUS_BOX_MARGIN: i32 = 0x28;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xefb14c, "4c 8b 81 d0 02 00 00", "Feedback bar dimensions").uses(&[ICON_SIZE]),
        Point::keep(0xefb177, "4c 8b 88 88 02 00 00", "Feedback indicator position").uses(&[GuiElement::PLACE]),
        Point::keep(0xefb1bc, "4c 8b 88 60 02 00 00", "Feedback value position").uses(&[LABEL_POS]),
        Point::keep(0xedc280, "8b 82 c0 01 00 00", "Relation list width").uses(&[STATUS_LIST_WIDTH]),
        Point::keep(
            0xef6976,
            "48 8b 08 4c 8b 81 98 00 00 00 48 8d 54 24 60 48 8b c8 41 ff d0 44 2b 30 41 83 ee 28",
            "Relation shield box placement and right margin",
        )
        .uses(&[GuiElement::PLACED, STATUS_BOX_MARGIN as usize]),
        Point::keep(0xef69a9, "48 89 87 d0 00 00 00", "Relation shield box dimensions").uses(&[STATUS_BOX_SIZE]),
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
            included && (query.is_empty() || crate::host().country_matches(c.name.as_bytes(), query))
        })
        .collect();
    rows.sort_by(|a, b| {
        state.sort.compare(
            a,
            b,
            |column, a, b| {
                if column == Sort::Opinion {
                    b.towards.score.cmp(&a.towards.score)
                } else {
                    a.name.as_bytes().cmp(b.name.as_bytes())
                }
            },
        )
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

impl View<'_, '_> {
    pub(super) fn diplomacy(&mut self, owner: usize, tab: Tab, s: &Diplomacy, state: &mut State) -> Result<()> {
        let own = s.target == self.actor();
        let may_release = s.vassals.as_ref().is_some_and(|v| v.enabled);
        if !may_release {
            state.change(&Local::Vassals(false));
        }
        let creating = state.menu.is_open(Menu::Vassals);
        let masked = creating || state.menu.is_open(Menu::Rivals) || panels::dialogs::outgoing::modal_open(self.memory(), self.idler().addr())?;
        self.header(owner, s)?;
        for (key, show) in [(c"domesticpanel_bg_top", masked), (c"domesticpanel_bg_bottom", !masked), (c"topGold", !masked)] {
            self.image(IconNode::new(key, TipSpec::Empty).show(Scripted(show)))?;
        }
        self.image(IconNode::new(c"sort_search", TipSpec::Empty).show(Element(tab == Tab::Opinions)))?;
        for (name, select) in [(c"show_diploactions", Tab::Actions), (c"show_opinions", Tab::Opinions), (c"show_diplofeedback", Tab::Feedback)] {
            let enable = select != Tab::Actions || !own;
            self.button(
                ButtonNode::new(name, available(enable.then_some(Local::Tab(select).into())), TipSpec::Empty)
                    .show(Element(!masked))
                    .hidden(HiddenEnablement::Sync(enable))
                    .frame(1 + i32::from(tab == select)),
            )?;
        }
        for (name, show, enable, action) in [
            (c"button_createvassals", own && tab != Tab::Feedback, (!own || may_release) && !creating, Local::Vassals(true)),
            (c"button_view_player_country", !own, true, Local::Select(self.actor())),
        ] {
            self.button(
                ButtonNode::new(name, available(enable.then_some(action.into())), TipSpec::Empty)
                    .show(Element(show && !masked))
                    .hidden(HiddenEnablement::Sync(enable)),
            )?;
        }
        // Populate every container, including those behind another tab or a child window.
        self.opinion_rows(owner, tab, &s.opinions, state)?;
        self.actions(s, state)?;
        self.statuses(s)?;
        self.rivals(s, state)?;
        self.vassals(s, creating)?;
        self.feedback(tab, masked, s)?;
        for (name, show) in [
            (b"diploaction_list".as_slice(), tab == Tab::Actions),
            (b"diploopinion_list", tab == Tab::Opinions),
            (b"diplomatic_listbox", true),
            (b"provincelist", tab == Tab::Feedback && own && !s.interests.is_empty()),
        ] {
            self.list_visible(ListSpec::list(name), !masked && show)?;
        }
        for &(name, ref tip) in &s.tips {
            if !self.button(ButtonNode::new(name, Click::Inactive, tip))? && !self.field(LabelNode::new(name, None, tip))? {
                self.image(IconNode::new(name, tip))?;
            }
        }
        Ok(())
    }

    fn opinion_rows(&mut self, owner: usize, tab: Tab, input: &[Opinion], state: &State) -> Result<()> {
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
            self.button(ButtonNode::local(name, action, TipSpec::Empty).show(Element(table)).frame(0).keep_receiver())?;
        }
        let m = self.memory();
        let root = self.window().addr();
        let mut query = Vec::new();
        if let Some(edit) = search(m, root)? {
            self.widgets().visible(edit.addr(), table)?;
            if table && edit.editor().text().len(m)? != 0 {
                query = game_string::read(m, owner + QUERY)?;
            }
        }
        if !table {
            return Ok(());
        }
        let rows = opinions(input, state, &query);
        let template: &[u8] = if panels::development::rows::template(self.widgets(), b"diploopinionentry")? != 0 {
            b"diploopinionentry"
        } else {
            // The baseline defines the opinion controls in countryactionentry.
            b"countryactionentry"
        };
        self.list(b"diploopinion_list", template, rows.iter().map(|c| c.tag.0 as usize), |row, i| {
            let c = rows[i];
            row.label_tip(c"country_name", &c.name, &c.name)?;
            for (name, value) in [(c"country_opinion", &c.towards), (c"country_opinion_2", &c.from)] {
                row.label_tip(name, &value.label, &value.tooltip)?;
            }
            row.button(shield(c"country_flag", c.tag, available(Some(Local::Select(c.tag).into())), TipSpec::Empty))?;
            row.local(c"button_diploaction", Local::Select(c.tag), TipSpec::Empty)
        })
    }

    fn feedback(&mut self, tab: Tab, masked: bool, s: &Diplomacy) -> Result<()> {
        let active = tab == Tab::Feedback;
        let visible = active && !masked;
        let own = s.target == self.actor();
        let foreign = visible && !own;
        for (i, name) in
            [c"manual_manage_checkbox", c"friendly_checkbox", c"hostile_checkbox", c"threat_checkbox", c"neutral_checkbox", c"join_offensive_wars_checkbox"]
                .into_iter()
                .enumerate()
        {
            if i == 5 && (!active || own) {
                self.button(ButtonNode::new(name, Click::Inactive, TipSpec::Empty).show(Element(foreign)))?;
                continue;
            }
            let feedback = s.feedback.get(i);
            let click = feedback.map_or(Click::Decorative { enabled: i == 0 }, |f| available(f.command.clone().map(Binding::Order)));
            // Feedback uses two-frame buttons, including when covered by a picker.
            let face =
                ButtonNode::new(name, click, TipSpec::Empty).show(Element(foreign)).keep_receiver().frame(1 + i32::from(feedback.is_some_and(|f| f.checked)));
            self.checkbox(CheckboxNode(face))?;
        }
        for key in [c"manual_manage_label", c"neutral_label", c"friendly_label", c"hostile_label", c"threat_label", c"trust_label", c"favors_label"] {
            self.field(LabelNode::new(key, None, TipSpec::Empty).show(Scripted(foreign)))?;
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
            self.image(IconNode::new(key, TipSpec::Empty).show(Element(foreign)))?;
        }
        for (bar, indicator, label, value) in [
            (c"diplomacy_trust_progress_bar", c"diplomacy_trust_progress_indicator", c"trust_value", s.trust),
            (c"diplomacy_favors_progress_bar", c"diplomacy_favors_progress_indicator", c"favors_value", s.favors),
        ] {
            self.field(LabelNode::new(label, None, TipSpec::Empty).show(Scripted(foreign)))?;
            if active {
                self.gauge(bar, indicator, label, value, if own { 50 } else { value })?;
            }
        }
        for (key, show) in [(c"provincelist_label", true), (c"provincelist_desc", s.interests.is_empty())] {
            self.field(LabelNode::new(key, None, TipSpec::Empty).show(Scripted(visible && own && show)))?;
        }
        self.list(b"provincelist", b"province_overview_entry", s.interests.iter().map(|p| p.id as usize), |row, i| {
            let p = &s.interests[i];
            row.label(c"info_text", &p.name)?;
            let id = panels::ProvinceId::new(p.id).ok_or("invalid interest province")?;
            let mut node = ButtonNode::local(c"prov_button", Binding::Province(id), TipSpec::Empty);
            node.lookup = Lookup::ButtonOrCheckbox;
            row.button(node).map(drop)
        })
    }
    fn gauge(&mut self, bar: &CStr, indicator: &CStr, label: &CStr, text_value: i32, bar_percent: i32) -> Result<()> {
        self.field(LabelNode::new(label, Some(text_value.to_string().as_bytes()), TipSpec::Empty))?;
        let Some(bar) = self.widgets().icon(self.window().addr(), bar)? else { return Ok(()) };
        let mut origin = [0i32; 2];
        let mut size = [0i32; 2];
        self.widgets().call(bar.0, GuiElement::PLACED, &[bar.0, origin.as_mut_ptr() as usize])?;
        self.widgets().call(bar.0, ICON_SIZE, &[bar.0, size.as_mut_ptr() as usize])?;
        let pos = positions(GuiPos::from_raw(origin), size[0], bar_percent);
        let mut icon = IconNode::new(indicator, TipSpec::Empty);
        icon.position = Some(pos.indicator);
        self.image(icon)?;
        let mut field = LabelNode::new(label, None, TipSpec::Empty);
        field.position = Some(pos.label);
        self.field(field)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GameText, Tag};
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
        let value = |score| eu4_harmony_core_domain::foreign::OpinionValue { score, label: GameText::empty(), tooltip: GameText::empty() };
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
            opinions(&rows, &State { filter, sort: TableSort::new(sort, reverse), ..Default::default() }, query)
                .into_iter()
                .map(|o| o.tag.0)
                .collect::<Vec<_>>()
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
