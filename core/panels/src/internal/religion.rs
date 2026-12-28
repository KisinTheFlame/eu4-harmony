use super::*;
use eu4_harmony_core_domain::{
    input::GuiPos,
    internal::{Gauge, GaugeKind, Religion},
};
use eu4_harmony_core_native::{game_string, objects::GuiElement};
const FAITH_ICON_ANCHOR: usize = 0x18c;
const FAITH_ICON_SHIFT: i32 = 62;

fn faith_icon_position(anchor: GuiPos, secondary: bool, school: bool, sub_modifiers: bool) -> GuiPos {
    let [x, y] = anchor.xy();
    if secondary || school || sub_modifiers {
        anchor
    } else {
        GuiPos::new(x.wrapping_add(FAITH_ICON_SHIFT), y)
    }
}

const PLACE_GAUGE: eu4_harmony_core_native::points::GameFunction<7> = eu4_harmony_core_native::points::GameFunction::at(0x1488bc0);
const PIETY_OFFSET: i32 = 26;
const AUTHORITY_OFFSET: i32 = 6;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xe40c64, "ff 90 88 00 00 00 49 8b 4f 18 48 8b 01 ff 50 60", "Raise Confucian harmonization picker graphics node")
            .uses(&[GuiWindow::RAISE_NODE]),
        Point::keep(0xfe7ff3, "48 8b 86 8c 01 00 00 48 89 84 24 80 00 00 00 83 c0 3e", "Center the current religion icon from its original position")
            .uses(&[FAITH_ICON_ANCHOR, FAITH_ICON_SHIFT as usize]),
        Point::keep(0xfe8037, "48 ff a0 88 02 00 00", "Place the current religion icon").uses(&[GuiElement::PLACE]),
        Point::keep(PLACE_GAUGE, "48 89 5c 24 08 55 56 57 41 56 41 57 48 8b ec", "Place a faith marker and its label between live icon anchors"),
        Point::keep(0xfea414, "c7 45 a0 00 00 00 00 c7 45 a4 06 00 00 00", "Patriarch authority marker offset").uses(&[AUTHORITY_OFFSET as usize]),
        Point::keep(0xfea690, "c7 85 9c 04 00 00 1a 00 00 00", "Piety marker offset").uses(&[PIETY_OFFSET as usize]),
    ]
}

fn defender_action(defender: &eu4_harmony_core_domain::internal::faith::Defender) -> Option<Action> {
    if let Some(claim) = &defender.confirmation {
        Some(Action::Confirm(claim.order.clone(), claim.prompt.clone(), None))
    } else {
        defender.capital.map(Action::Center)
    }
}

fn conversion_time(progress: Option<i32>, months: i32) -> (u8, i32) {
    match progress {
        Some(p) => (0, -p),
        None if months > 0 => (1, months),
        None => (2, 99_999_999),
    }
}

impl View<'_, '_> {
    fn gauge(&mut self, g: &Gauge) -> Result<()> {
        let window = self.window().addr();
        if self.memory().u8(window + GuiWindow::OPEN)? == 0 {
            return Ok(());
        }
        let (low, high, marker, label, title, dy) = match g.kind {
            GaugeKind::Piety => (c"low_piety", c"high_piety", c"current_piety", c"current_piety_value", c"current_piety_text", PIETY_OFFSET),
            GaugeKind::Karma => (c"low_karma", c"high_karma", c"current_karma", c"current_karma_value", c"current_karma_text", 0),
            GaugeKind::Authority => (
                c"low_patriarch_authority",
                c"high_patriarch_authority",
                c"current_patriarch_authority",
                c"current_patriarch_authority_value",
                c"current_patriarch_authority_text",
                AUTHORITY_OFFSET,
            ),
            GaugeKind::Harmony => (c"low_harmony", c"high_harmony", c"current_harmony", c"current_harmony_value", c"harmony_label", 0),
        };
        self.icon_tip(low, &g.low)?;
        self.icon_tip(high, &g.high)?;
        self.icon_tip(marker, &g.current)?;
        self.text_tip(label, &g.current)?;
        self.text_tip(title, &g.current)?;
        let w = self.widgets();
        if let (Some(left), Some(right), Some(pointer), Some(value)) =
            (w.icon(window, low)?, w.icon(window, high)?, w.icon(window, marker)?, w.label(window, label)?)
        {
            let offset = [0, dy];
            game_string::with_string(w.m, g.value.as_bytes(), |caption| {
                w.check()?;
                PLACE_GAUGE.call(w.m, [caption, &raw const g.position as usize, left.0, right.0, pointer.0, value.0, offset.as_ptr() as usize])?;
                w.changed.set(true);
                w.check()
            })?;
        } else {
            self.label(label, &g.value)?;
        }

        if g.kind == GaugeKind::Karma {
            self.label_tip(c"karma_effects", &g.effects, &g.current)?;
        }
        if g.kind == GaugeKind::Harmony {
            self.label_tip(c"harmony_value", &g.value, &g.current)?;
            self.label_tip(c"yearly_harmony", &g.harmony.yearly, &g.current)?;
            self.framed(c"harmony_progress", g.position / 10, &g.current)?;
            self.framed(c"harmonization_progress", g.harmony.progress, TipSpec::Empty)?;
            self.framed(c"harmonizing_with_icon", g.harmony.frame, TipSpec::Empty)?;
            self.entries(b"harmonized_listbox", b"harmonized_listbox_item", &g.harmony.rows, |row, item| row.framed(c"icon", item.frame, &item.choice))?;
        }
        Ok(())
    }

    pub(super) fn religion(&mut self, r: &Religion, selection: &mut Selection, faith: &mut Faith) -> Result<()> {
        let h = &r.header;
        self.label_tip(c"current_religion_name", &r.faith, &h.current)?;
        self.icon_tip(c"religious_unity_icon_with_frame", &h.unity_icon)?;
        self.label_tip(c"religiousunity_value", &r.unity, &h.unity_value)?;
        self.icon_tip(c"missionary_strength_icon", &h.strength)?;
        self.label_tip(c"missionary_strength_value", &r.strength, &h.strength)?;
        self.text_tip(c"label_tolerance", &h.tolerance)?;
        for (i, (icon, value)) in [
            (c"icon_tolerance_own", c"val_tolerance_own"),
            (c"icon_tolerance_heretic", c"val_tolerance_heretic"),
            (c"icon_tolerance_heathen", c"val_tolerance_heathen"),
        ]
        .into_iter()
        .enumerate()
        {
            self.framed(icon, h.frames[i], &h.icons[i])?;
            self.label_tip(value, &r.tolerance[i], &h.values[i])?;
        }
        let other = h.secondary.as_ref();
        let visible = Scripted(other.is_some());
        self.image(IconNode::new(c"secondary_religion_icon", other.map(|o| &o.tip)).show(visible).frame(other.map(|o| o.frame)))?;
        self.image(IconNode::new(c"secondary_religion_banner", TipSpec::Empty).show(visible))?;
        self.field(LabelNode::new(c"secondary_religion_name", other.map(|o| o.name.as_bytes()), other.map(|o| &o.tip)).show(visible))?;
        self.entries(b"religion_modifiers_listbox", b"religion_modifier_item", &h.modifiers, |row, item| {
            row.label_tip(c"modifier_bonus", &item.values[0], &item.choice)?;
            let path = item.values[1].as_bytes();
            row.image(IconNode::new(c"modifier_icon", TipSpec::Empty).texture((!path.is_empty()).then_some(path)))?;
            Ok(())
        })?;
        // Restore template artwork when a slot loses both image sources.
        let rows = h
            .sub_modifiers
            .iter()
            .map(|item| RowSpec::new(item.slot as usize, b"religion_sub_modifier_item").slot(u64::from(item.sprite.is_empty() && item.texture.is_empty())));
        self.rows(ListSpec::list(b"religion_sub_modifiers_listbox"), rows, |row, i| {
            let item = &h.sub_modifiers[i];
            let texture = (item.sprite.is_empty() && !item.texture.is_empty()).then(|| item.texture.as_bytes());
            row.image(IconNode::new(c"modifier_icon", &item.tip).sprite(item.sprite.as_bytes()).texture(texture))?;
            row.text_tip(c"modifier_bonus", &item.tip)
        })?;
        let pickers = self.faith_controls(r, selection, faith)?;
        self.label(c"conversion", &h.conversion[usize::from(pickers.harmonize_open)])?;
        let root = self.window().addr();
        self.paint(IconNode::new(c"current_religion_icon", &h.current), |w, icon| {
            w.frame(panels::widgets::FrameTarget::Icon(icon), r.icon)?;
            let school = w.subwindow(root, b"religious_school_window")?;
            let open = school != 0 && w.m.u8(school + GuiWindow::OPEN)? != 0;
            // PLACE writes the live position elsewhere. Always start from the layout anchor.
            let raw = w.m.u64(icon.0 + FAITH_ICON_ANCHOR)?;
            let anchor = GuiPos::new(raw as i32, (raw >> 32) as i32);
            let pos = faith_icon_position(anchor, h.secondary.is_some(), open, !h.sub_modifiers.is_empty());
            w.set(icon.0, GuiElement::PLACE, &[icon.0, packed(pos)])
        })?;
        self.defender(r)?;
        if let Some((mut catholic, value)) =
            self.subwindow(b"catholic_specific_window", Some(r.influence.is_some() && !pickers.exclusive_open))?.zip(r.influence.as_ref())
        {
            catholic.label_tip(c"papal_influence_value", value, &h.influence)?;
            catholic.icon_tip(c"papal_influence_icon", &h.influence)?;
            catholic.label_tip(c"reform_desire_value", &h.desire_label, &h.desire)?;
            catholic.icon_tip(c"reform_desire_icon", &h.desire)?;
            catholic.button(ButtonNode::local(c"papacy_icon", Action::Papacy, &h.open_papacy).frame(1))?;
            let rows = h.cardinals.iter().map(|card| RowSpec::new(card.id as usize, b"countryreligionview_cardinalitem"));
            catholic.group(c"active_cardinals", rows, |row, i| row.icon_tip(c"cardinal", &h.cardinals[i].tip))?;
            catholic.field(LabelNode::new(c"no_active_cardinals", None, h.no_cardinals.as_ref()).show(Scripted(h.no_cardinals.is_some())))?;
            catholic.label_tip(c"reform_resistance_value", &h.resistance_label, &h.resistance)?;
            catholic.icon_tip(c"reform_resistance_icon", &h.resistance)?;
            let controller = ButtonNode::new(c"papacy_controller", click(r.controller_capital.map(Action::Center)), &h.controller_tip)
                .show(Scripted(h.controller.is_some()));
            catholic.country_button(controller, h.controller)?;
        }
        let muslim = r.piety.is_some() && !pickers.exclusive_open;
        let buddhist = r.gauge.as_ref().is_some_and(|g| g.kind == GaugeKind::Karma) && !pickers.exclusive_open;
        self.subwindow(b"muslim_specific_window", Some(muslim))?;
        self.subwindow(b"buddhist_specific_window", Some(buddhist))?;
        if let Some(g) = &r.gauge {
            let name: Option<&[u8]> = match g.kind {
                GaugeKind::Piety if muslim => Some(b"muslim_specific_window"),
                GaugeKind::Karma if buddhist => Some(b"buddhist_specific_window"),
                GaugeKind::Authority => Some(b"orthodox_specific_window"),
                GaugeKind::Harmony => Some(b"confucianism_specific_window"),
                _ => None,
            };
            if let Some(name) = name {
                if let Some(mut window) = self.subwindow(name, None)? {
                    window.gauge(g)?;
                }
            }
        }
        if let Some([high, low]) = r.piety.as_ref().filter(|_| muslim) {
            if let Some(mut window) = self.subwindow(b"muslim_specific_window", None)? {
                window.command(c"high_piety_action", high)?;
                window.command(c"low_piety_action", low)?;
            }
        }
        let show = !pickers.any_open;
        if faith.bottom_open != show {
            self.image(IconNode::new(c"religionpanel_bg_top", TipSpec::Empty).show(Scripted(!show)))?;
            faith.bottom_open = show;
        }
        self.missionaries(r, selection, show)
    }

    fn defender(&mut self, r: &Religion) -> Result<()> {
        let defender = &r.defender;
        for name in
            [c"defender_of_the_faith_button", c"defender_of_the_faith_shield", c"defender_of_the_faith_emperor_button", c"defender_of_the_faith_emperor_shield"]
        {
            self.button(ButtonNode::new(name, Click::Inactive, TipSpec::Empty).show(Scripted(false)))?;
        }
        let tier = defender.tier.as_ref();
        self.image(IconNode::new(c"defender_of_the_faith_tier", tier.map(|t| &t.description)).show(Scripted(tier.is_some())).frame(tier.map(|t| t.frame)))?;
        let (button, shield) = if defender.tier.is_some() {
            (c"defender_of_the_faith_emperor_button", c"defender_of_the_faith_emperor_shield")
        } else {
            (c"defender_of_the_faith_button", c"defender_of_the_faith_shield")
        };

        let name = if defender.holder.is_some() { shield } else { button };
        self.country_button(ButtonNode::new(name, click(defender_action(defender)), &defender.claim).show(Scripted(true)), defender.holder)
    }

    fn missionaries(&mut self, r: &Religion, selection: &Selection, show: bool) -> Result<()> {
        for name in [c"religionpanel_bg_bottom", c"automatic_missionariy_BG"] {
            self.image(IconNode::new(name, TipSpec::Empty).show(Element(show)))?;
        }
        let automatic = &r.automatic;
        self.field(
            LabelNode::new(c"automatic_missionary_title", show.then(|| automatic.title.as_bytes()), show.then_some(&automatic.tip)).show(Element(show)),
        )?;
        self.button(choice(c"assign_automatic_missionary", &automatic.assign).show(Element(show)))?;
        let subjects = Scripted(show && r.header.subject_conversion);
        self.field(LabelNode::new(c"show_subjects_title", None, TipSpec::Empty).show(subjects))?;
        let mut toggle =
            CheckboxNode::new(c"show_subjects", selection.subjects, Click::Action { enabled: true, intent: Local::Subjects.into() }, TipSpec::Empty);
        toggle.0.visibility = subjects;
        self.checkbox(toggle)?;
        let mut group = None;
        for name in [c"missionary_icon_list", c"automated_missionaries"] {
            let at = self.widgets().overlapping_box(self.window().addr(), name)?;
            if at != 0 {
                self.widgets().visible(at, show)?;
                group.get_or_insert(name);
            }
        }
        let empty = r.provinces.is_empty();
        self.field(LabelNode::new(c"full_unity", None, TipSpec::Empty).show(Element(show && empty)))?;
        self.image(IconNode::new(c"full_unity_bg", TipSpec::Empty).show(Element(show && empty)))?;
        for (i, (name, action)) in [
            (c"sort_name", MissionaryColumn::Name),
            (c"sort_religion", MissionaryColumn::Religion),
            (c"sort_time", MissionaryColumn::Time),
            (c"sort_unity", MissionaryColumn::Unity),
            (c"sort_mission", MissionaryColumn::Mission),
        ]
        .into_iter()
        .enumerate()
        {
            let mut node = ButtonNode::local(name, Local::SortMissionaries(action), r.header.sort.get(i)).show(Element(show && !empty));
            node.keep_receiver = show;
            self.button(node)?;
        }
        let list = self.widgets().listbox(self.window().addr(), b"province_listbox")?;
        if list != 0 {
            self.widgets().visible(list + GuiListBox::ELEMENT, show && !empty)?;
        }
        if !show {
            return Ok(());
        }
        if let Some(group) = group {
            let rows = (0..automatic.count as usize).map(|i| RowSpec::new(i, b"automated_missionary_button_entry"));
            self.group(group, rows, |row, _| row.command(c"missionary_icon", &automatic.remove))?;
        }
        if empty {
            return Ok(());
        }
        // The native reversal includes ties. Keep the country's original
        // order for equal keys before reversing the entire result.
        let mut rows: Vec<_> = r.provinces.iter().collect();
        match selection.missionary_sort.by {
            MissionaryColumn::Name => rows.sort_by(|a, b| a.name.cmp(&b.name)),
            MissionaryColumn::Religion => rows.sort_by(|a, b| a.religion.main.cmp(&b.religion.main)),
            MissionaryColumn::Mission => rows.sort_by_key(|row| std::cmp::Reverse(row.upkeep)),
            MissionaryColumn::Time => rows.sort_by_key(|row| conversion_time(row.progress, row.months)),
            MissionaryColumn::Unity => rows.sort_by_key(|row| row.unity_change),
        }
        if selection.missionary_sort.descending {
            rows.reverse();
        }
        self.list(b"province_listbox", b"countryreligionview_provincelistitem", rows.iter().map(|r| r.id as usize), |row, i| row.conversion(rows[i]))
    }

    fn conversion(&mut self, c: &Conversion) -> Result<()> {
        if let Some(id) = u32::try_from(c.id).ok().and_then(ProvinceId::new) {
            self.row_action(
                Action::Center(id),
                &[c"name", c"religion", c"unity", c"time"],
                &[c"province_religion", c"missionary_progress", c"missionary_progress_frame"],
            )?;
        }
        let progress = Scripted(c.progress.is_some());
        self.image(IconNode::new(c"missionary_progress", &c.progress_tip).show(progress).frame(c.progress.map(|p| p / 1000)))?;
        self.image(IconNode::new(c"missionary_progress_frame", &c.progress_tip).show(progress))?;
        self.label(c"name", &c.name)?;
        self.label_tip(c"religion", &c.religion.main, &c.religion)?;
        self.label_tip(c"unity", &c.unity, &c.unity_tip)?;
        self.label_tip(c"send_missionary_text", &c.caption, &c.send)?;
        self.framed(c"province_religion", c.frame, &c.religion)?;
        self.field(LabelNode::new(c"time", Some(c.time.as_bytes()), &c.time_tip).show(Scripted(c.progress.is_none())))?;
        self.command(c"send_missionary", &c.send)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_claim_takes_precedence_over_the_incumbents_capital() {
        use super::{defender_action, Action, ConfirmPrompt, ProvinceId, Tag};
        use eu4_harmony_core_domain::internal::faith::{Claim, Defender};
        let id = ProvinceId::new(183).unwrap();
        let holder = Some(Tag(1));
        let order = Command::ClaimDefender { religion: 3, holder };
        let prompt = ConfirmPrompt::new(GameText::empty(), GameText::empty());
        let mut defender = Defender {
            holder,
            capital: Some(id),
            tier: None,
            claim: Default::default(),
            confirmation: Some(Box::new(Claim { order: order.clone(), prompt: prompt.clone() })),
        };
        assert!(defender_action(&defender) == Some(Action::Confirm(order.clone(), prompt, None)));
        assert_ne!(order, Command::ClaimDefender { religion: 3, holder: Some(Tag(2)) });
        defender.confirmation = None;
        assert!(defender_action(&defender) == Some(Action::Center(id)));
        defender.capital = None;
        assert!(defender_action(&defender).is_none());
    }

    #[test]
    fn religion_icon_uses_the_gui_anchor_unless_it_has_the_header_to_itself() {
        use super::{faith_icon_position, GuiPos};
        let anchor = GuiPos::new(-11, 91);
        for flags in 0..8 {
            let position = faith_icon_position(anchor, flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
            assert_eq!(position, if flags == 0 { GuiPos::new(51, 91) } else { anchor });
        }
    }

    #[test]
    fn conversion_order_keeps_blocked_provinces_in_country_order() {
        let mut items = [(None, 0), (Some(75), 4), (None, -1), (None, 13), (None, -2), (Some(90), 5)];
        items.sort_by_key(|&(p, months)| conversion_time(p, months));
        assert_eq!(items.map(|(_, months)| months), [5, 4, 13, 0, -1, -2]);
    }
}
