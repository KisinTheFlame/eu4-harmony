use super::*;
use std::ffi::CString;
use Visibility::*;
const KEEP_TOP_BACKGROUND: usize = 0x6a0;
const REFORMS_PER_ROW: usize = 0xe0;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf397a8, "80 bb a0 06 00 00 00", "Keep the top government background").uses(&[KEEP_TOP_BACKGROUND]),
        Point::keep(0x1058ccc, "f7 b9 e0 00 00 00", "horizontal reform count from the position definition").uses(&[REFORMS_PER_ROW]),
    ]
}

pub(super) fn culture_frame(status: i32) -> Option<i32> {
    match status {
        3 => Some(1),
        2 => Some(2),
        1 => Some(3),
        _ => None,
    }
}
pub(super) fn field(name: &str) -> Result<CString> {
    CString::new(name).map_err(|_| "invalid control name".into())
}

pub(super) fn reform_template(count: usize, capacity: usize) -> Result<GameText> {
    let rows = count.div_ceil(capacity).clamp(1, 3);
    GameText::from_bytes(format!("gov_view_reform_level_entry_{rows}")).map_err(|_| "invalid reform template".into())
}

pub(super) fn sorted(sort: TableSort<Column>, rows: &[data::CultureRow]) -> Vec<&data::CultureRow> {
    let name = |a: &data::CultureRow, b: &data::CultureRow| a.name.as_bytes().cmp(b.name.as_bytes());
    sort.sorted(
        rows,
        |col, a, b| match col {
            Column::Name => name(a, b),
            Column::Status => a.status.cmp(&b.status),
            Column::Development => a.whole.cmp(&b.whole),
        },
        name,
    )
}

impl View<'_, '_> {
    fn reform_levels(&mut self, levels: &[data::Tier]) -> Result<()> {
        let width = self.template_width(b"number_of_reforms_per_row", REFORMS_PER_ROW)?;
        let capacity = if width > 0 { width as usize } else { 4 };
        let templates = levels.iter().map(|v| reform_template(v.reforms.len(), capacity)).collect::<Result<Vec<_>>>()?;
        // A vacant tier keeps its transparent placeholders, even when a
        // selected tier had no modifiers. Reserve zero for vacancy.
        let tiers = templates.iter().enumerate().map(|(i, t)| {
            let slots = levels[i].modifiers.as_ref().map_or(0, |v| 1 + v.len() as u64);
            RowSpec::new(i, t.as_bytes()).slot(slots)
        });
        self.rows(ListSpec::smooth(b"reform_level_list"), tiers, |tier, i| {
            let values = &levels[i];
            tier.label(c"reform_level_title", &values.name)?;
            tier.label(c"selected_reform_title", &values.title)?;
            tier.label(c"selected_reform_description", &values.description)?;
            if let Some(modifiers) = &values.modifiers {
                for i in 1..=6 {
                    let item = modifiers.get(i - 1);
                    let key = field(&format!("modifier_icon_{i}"))?;
                    tier.image(IconNode::new(&key, TipSpec::Empty).texture(item.map(|v| v.texture.as_bytes())).show(Scripted(item.is_some())))?;
                    if let Some(item) = item {
                        tier.label(&field(&format!("modifier_desc_{i}"))?, &item.value)?;
                    }
                }
            }
            for (line, chunk) in values.reforms.chunks(capacity).enumerate() {
                let name = format!("reform_level_{}", line + 1);
                let entries = chunk.iter().enumerate().map(|(i, item)| RowSpec::new(i, b"gov_view_reform_entry").slot(u64::from(item.selected)));
                tier.rows(ListSpec::list(name.as_bytes()), entries, |row, i| row.reform_entry(&chunk[i]))?;
            }
            Ok(())
        })
    }
    fn reform_entry(&mut self, item: &data::Reform) -> Result<()> {
        let show = Scripted(item.selected);
        let mut icon = IconNode::new(c"reform_icon", item.selected.then(|| item.action.tip())).show(show);
        icon.sprite = item.selected.then_some(item.sprite.as_bytes());
        self.image(icon)?;
        self.image(IconNode::new(c"reform_selected_frame", TipSpec::Empty).show(show))?;
        self.button(ButtonNode::action(c"reform_button", Some(&item.action)).sprite(item.sprite.as_bytes()))?;
        Ok(())
    }
    pub(super) fn interaction(&mut self, key: &CStr, item: &data::Interaction) -> Result<()> {
        self.button(ButtonNode::action(key, Some(&item.action)).sprite(item.sprite.as_bytes()))?;
        Ok(())
    }

    fn cultures(&mut self, page: usize, c: &data::Government, state: State) -> Result<()> {
        // The active culture window remains open under both secondary views.
        let visible = state.menu.is_closed();
        let ordinary = b"cultures_window".as_slice();
        let assimilated = b"assimilated_cultures_window".as_slice();
        let (active, inactive) = if c.assimilation { (assimilated, ordinary) } else { (ordinary, assimilated) };
        self.subwindow(inactive, Some(false))?;
        self.image(IconNode::new(c"background", TipSpec::Empty).show(Element(visible)))?;
        let top = !visible || self.memory().u8(page + KEEP_TOP_BACKGROUND)? != 0;
        self.image(IconNode::new(c"bg_top", TipSpec::Empty).show(Scripted(top)))?;
        let Some(mut window) = self.subwindow(active, Some(true))? else { return Ok(()) };
        window.field(LabelNode::new(c"accepted_culture_slots", Some(c.slots.as_bytes()), &c.tips.capacity_tip).show(Element(visible)))?;
        let lists = [
            ("accepted_cultures_listbox", "gov_view_cultureviewitem", "accepted_sort_union_btn"),
            ("non_accepted_cultures_listbox", "gov_view_cultureviewitem", "non_accepted_sort_brother_btn"),
            ("assimilated_cultures_listbox", "gov_view_presentcultureviewitem", "assimilated_sort_status_btn"),
            ("assimilated_culture_groups_listbox", "gov_view_presentculturegroupviewitem", "non_accepted_sort_bonus_btn"),
        ];
        for (i, values) in [&c.accepted, &c.other].into_iter().enumerate() {
            let index = usize::from(c.assimilation) * 2 + i;
            let (name, template, status) = lists[index];
            let prefix = if i == 0 { "accepted" } else { "non_accepted" };
            for (button, col) in [
                (format!("{prefix}_sort_name_btn"), Column::Name),
                (format!("{prefix}_sort_dev_btn"), Column::Development),
                (status.to_owned(), Column::Status),
            ] {
                let tip = match col {
                    Column::Name => &c.sort_name,
                    Column::Development => &c.sort_development,
                    Column::Status => &c.sort_group,
                };
                window.local(&field(&button)?, Local::Sort(index, col), tip)?;
            }

            let sorted = sorted(state.sort[index], values);
            let rows = sorted.iter().map(|v| RowSpec::new(v.id as usize, template.as_bytes()));
            window.rows(ListSpec::list(name.as_bytes()).visible(visible), rows, |row, i| {
                let v = sorted[i];
                row.label_tip(c"name", &v.name, &v.name_tip)?;
                row.label_tip(c"dev", &v.dev, &v.dev_tip)?;
                let frame = culture_frame(v.status);
                row.image(IconNode::new(c"acceptance_level_icon", frame.map(|_| &v.status_tip)).frame(frame).show(RowScripted(frame.is_some())))?;
                if !c.assimilation {
                    for (key, order) in [(c"select_button", &v.primary), (c"promote_button", &v.promote)] {
                        row.button(ButtonNode::action(key, order.as_ref()).show(RowScripted(order.is_some())).hidden(HiddenEnablement::ForceDisabled))?;
                    }
                    row.button(
                        ButtonNode::action(c"demote_button", v.demote.as_ref())
                            .show(RowScripted(v.demote.is_some()))
                            .hidden(HiddenEnablement::Sync(v.demote_enabled))
                            .frame(v.demote_frame),
                    )?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    pub(super) fn government(&mut self, page: usize, c: &data::Government, state: State) -> Result<()> {
        self.text_source(page, c.gov_kind);
        self.field(LabelNode::new(c"government_name", Some(c.name.as_bytes()), &c.tips.name).cached(c.rank as u64))?;
        self.icon(c"government_type_icon", Some(c.type_frame), &c.type_tip)?;
        for (i, tip) in c.tips.rank.iter().enumerate() {
            let item = c.rank_modifiers.get(i);
            let key = field(&format!("icon_government_desc_{}", i + 1))?;
            self.image(IconNode::new(&key, item.map(|_| tip)).texture(item.map(|m| m.texture.as_bytes())).show(Scripted(item.is_some())))?;
            self.field(LabelNode::new(&field(&format!("government_desc_{}", i + 1))?, Some(item.map_or(&[][..], |v| v.description.as_bytes())), tip))?;
        }
        self.revolution(&c.revolution)?;
        self.label_tip(c"monarch_cultures", &c.primary, &c.tips.cultures)?;
        for key in [c"primary_culture", c"monarch_cultures_icon"] {
            self.image(IconNode::new(key, &c.tips.cultures_icon))?;
        }
        self.button(ButtonNode::action(c"government_upgrade", Some(&c.upgrade)).frame(c.rank))?;
        self.action(c"strengthen_government", Some(&c.strengthen))?;
        for (mode, key, alias, value, tip) in [
            (false, "absolutism", c"government_absolutism", &c.authority, &c.tips.absolutism),
            (false, "max_absolutism", c"government_max_absolutism", &c.maximum, &c.tips.max_absolutism),
            (true, "revolutionary_zeal", c"revolutionary_zeal", &c.authority, &c.tips.zeal),
            (true, "max_revolutionary_zeal", c"max_revolutionary_zeal", &c.maximum, &c.tips.max_zeal),
        ] {
            let active = mode == c.zeal;
            for name in [field(&format!("{key}_value"))?.as_c_str(), alias] {
                self.field(LabelNode::new(name, active.then_some(value.as_bytes()), active.then_some(tip)).show(Scripted(active)))?;
            }
            let name = field(&format!("{key}_icon"))?;
            let mut icon = IconNode::new(&name, tip).show(Scripted(active));
            icon.input = (!mode && active).then_some(c.authority_enabled);
            self.image(icon)?;
            if key.starts_with("max_") {
                self.field(LabelNode::new(&field(&format!("{key}_label"))?, None, tip).show(Scripted(active)))?;
            }
        }
        self.modifier_boxes(&c.boxes)?;
        self.local(c"government_change", Local::Toggle(Menu::Reforms), &c.change)?;
        self.local(c"modifier_view_button", Local::Toggle(Menu::Modifiers), TipSpec::Empty)?;
        self.cultures(page, c, state)?;
        if let Some(mut window) = self.subwindow(b"modifier_view", Some(state.menu.is_open(Menu::Modifiers)))? {
            window.label(c"description", &c.modifier_description)?;
            window.local(c"back_button", Local::Close, TipSpec::Empty)?;
            window.list(b"modifier_listbox", b"gov_view_modifierviewitem", 0..c.modifiers.len(), |row, i| {
                let v = &c.modifiers[i];
                row.window_tip(&v.tip);
                row.label_tip(c"modifier_text", &v.text, &v.tip)?;
                let path = [b"gfx/interface/ideas_EU4/".as_slice(), v.key.as_bytes(), b".dds"].concat();
                row.image(IconNode::new(c"modifier_icon", TipSpec::Empty).texture(Some(&path)))?;
                Ok(())
            })?;
        }
        let m = self.memory();
        let chooser = m.ptr(page + REFORM)?;
        if chooser != 0 && m.ptr(chooser)? == m.at(eu4_harmony_core_native::objects::gui::classes::REFORM_SELECT) {
            let root = GuiWindow::from_addr(m.ptr(chooser + REFORM_ROOT)?);
            if let Some(mut window) = self.external_popup(root, state.menu.is_open(Menu::Reforms))? {
                window.local(c"back_button", Local::Close, TipSpec::Empty)?;
                window.label(c"government_type", &c.name)?;
                window.icon(c"government_type_icon", Some(c.type_frame), &c.type_tip)?;
                window.label(c"reform_progress_label", &c.progress)?;
                window.label(c"reform_upgrades_available", &c.available)?;
                window.label(c"reform_upgrades_next", &c.next_upgrade)?;
                window.image(IconNode::new(c"reform_progress", &c.progress).progress(Some(c.progress_percent)))?;
                window.action(c"expand_administration_button", Some(&c.expand))?;
                window.reform_levels(&c.tiers)?;
            }
        }
        self.mechanics(&c.mechanics)
    }
    fn mechanics(&mut self, items: &[data::MechanicRow]) -> Result<()> {
        use data::MechanicRow::*;
        self.image(IconNode::new(c"government_mechanics_bg", TipSpec::Empty).show(Scripted(!items.is_empty())))?;
        let list = ListSpec::smooth(b"specific_governments_list").centered(b"specific_governments_list_position").visible(!items.is_empty());
        let rows = items.iter().enumerate().map(|(i, row)| {
            RowSpec::new(
                i,
                match row {
                    Power { template, .. } if template.is_empty() => b"government_shared_power",
                    Power { template, .. } => template.as_bytes(),
                    Interactions(_) => b"government_mechanic_interactions",
                    StatesGeneral(_) => b"government_view_states_general_mechanic",
                },
            )
        });
        self.rows(list, rows, |row, i| match &items[i] {
            Power { bar, .. } => row.power_bar(Some(bar)),
            StatesGeneral(values) => row.states_general(values),
            Interactions(items) => {
                let buttons = items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| RowSpec::new(i, if item.template.is_empty() { b"government_interaction_type" } else { item.template.as_bytes() }));
                row.rows(ListSpec::smooth(b"government_interaction_list"), buttons, |button, i| {
                    button.interaction(c"government_interaction_button", &items[i])?;
                    button.power_bar(items[i].bar.as_ref())
                })
            }
        })
    }
    fn power_bar(&mut self, bar: Option<&data::PowerBar>) -> Result<()> {
        let visible = Element(bar.is_some());
        let tip = bar.map(|b| &b.tip);
        self.image(IconNode::new(c"government_power_bar", tip).show(visible).progress(bar.map(|b| b.percent)))?;
        self.image(IconNode::new(c"government_power_bar_frame", tip).show(visible))?;
        Ok(())
    }
}
