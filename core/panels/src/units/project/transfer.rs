use super::*;

impl View<'_, '_> {
    fn categories(&mut self, side: reorg::Side, card: &Card, page: &Snapshot) -> Result<()> {
        let suffix = match side {
            reorg::Side::Left => "left",
            reorg::Side::Right => "right",
        };
        let naval = card.id.kind == MapUnitKind::Navy;
        let prefix = if naval { "nu" } else { "lu" };
        let transfer = if naval { "naval" } else { "land" };
        let totals = Totals::of(&card.rows);
        for (index, category) in card.display.categories.iter().enumerate() {
            let kind = if naval { index + 3 } else { index };
            let tip = &page.reorg_tips[kind];
            let number = index + 1;
            let key = |field: &str| std::ffi::CString::new(format!("{prefix}_unit_type_{number}{field}_{suffix}")).unwrap();

            self.paint_button(ButtonNode::new(&key(""), Click::Inactive, tip), |w, b| reorg::Control::Category(kind).apply(w, b))?;
            self.field(LabelNode::new(&key("_count"), Some(totals.counts[kind].to_string().as_bytes()), tip))?;
            if !naval {
                self.label_tip(&key("_value"), &category.composition, tip)?;
            }
            let name = std::ffi::CString::new(format!("{transfer}_transfer_{suffix}{number}")).unwrap();
            let action = Action::TransferKind { source: card.id, kind, half: false };
            let choice = page.actions.iter().find(|v| v.action == action);
            let command = choice.and_then(|c| c.command.clone());
            let click = command.map_or(Click::Inactive, |cmd| Click::Bound(Intent::TransferKind(self.actor(), cmd)));
            self.paint_button(ButtonNode::new(&name, click, choice.map(|c| &c.help)), |w, b| {
                choice.ok_or("missing transfer category")?.command.as_ref().ok_or("missing transfer order")?;
                reorg::Control::Transfer.apply(w, b)
            })?;
        }
        Ok(())
    }

    pub(super) fn reorganize(&mut self, page: &Snapshot, selection: &Selection) -> Result<()> {
        use reorg::{Column, Side};
        self.local(c"closebutton", Local::Reorganize, TipSpec::Empty)?;
        let [left, right] = &*page.cards else { return Ok(()) };
        let naval = left.id.kind == MapUnitKind::Navy;
        let navy = self.subwindow(b"naval_window", Some(naval))?.map(|v| v.window());
        let army = self.subwindow(b"army_window", Some(!naval))?.map(|v| v.window());
        for (key, side, column) in [
            (c"sort_type_left", Side::Left, Column::Type),
            (c"sort_condition_left", Side::Left, Column::Condition),
            (c"sort_type_right", Side::Right, Column::Type),
            (c"sort_condition_right", Side::Right, Column::Condition),
        ] {
            self.local(key, Local::SortReorg(side, column), TipSpec::Empty)?;
        }
        let choices: BTreeMap<_, _> = page
            .actions
            .iter()
            .filter_map(|c| match c.action {
                Action::Transfer(row) => Some((row, c)),
                _ => None,
            })
            .collect();
        for (side, card, list, template, name, select) in [
            (Side::Left, left, b"left_list".as_slice(), b"reorg_entry".as_slice(), c"unitname_1", c"select_button_left"),
            (Side::Right, right, b"right_list", b"reorg_entry_right", c"unitname_2", c"select_button_right"),
        ] {
            if let Some(window) = navy.or(army) {
                self.at_window(window).categories(side, card, page)?;
            }
            self.name(name, Target::Reorganize(card.id), &card.name)?;
            self.local_tip(select, (!card.rows.is_empty()).then_some(Local::Units(UnitSelection::Select(card.id))), &page.reorg_select)?;

            let sorted = reorg::sorted(selection.reorg_order[side as usize], &card.rows);
            self.rows(ListSpec::list(list), sorted.iter().map(|r| RowSpec::new(r.id as usize, template)), |v, i| {
                let row = sorted[i];
                v.text(c"subunit_name", row.name.as_bytes())?;
                v.image(IconNode::new(c"unit_type", TipSpec::Empty).frame(Some(row.kind as i32 + 1)))?;
                v.text(c"subunit_type", row.model.as_bytes())?;
                v.text(c"subunit_strength", row.amount.as_bytes())?;
                let flagship_band = row.flagship || row.stolen;
                for (index, key) in [
                    c"band_reorg_regiment",
                    c"band_reorg_regiment_mercenary",
                    c"band_reorg_regiment_banner",
                    c"band_reorg_regiment_streltsy",
                    c"band_reorg_regiment_cossacks",
                    c"band_reorg_regiment_janissaries",
                    c"band_reorg_regiment_rajput",
                    c"band_reorg_regiment_marines",
                    c"band_reorg_regiment_revolutionary_guard",
                    c"band_reorg_regiment_cawa",
                    c"band_reorg_regiment_carolean",
                    c"band_reorg_regiment_hussars",
                    c"band_reorg_regiment_tercio",
                    c"band_reorg_regiment_musketeer",
                    c"band_reorg_regiment_samurai",
                    c"band_reorg_regiment_geobukseon",
                    c"band_reorg_regiment_man_of_war",
                    c"band_reorg_regiment_galleon",
                    c"band_reorg_regiment_galleass",
                    c"band_reorg_regiment_caravel",
                    c"band_reorg_regiment_voc_indiamen",
                    c"band_reorg_regiment_qizilbash",
                    c"band_reorg_regiment_mamluks",
                ]
                .into_iter()
                .enumerate()
                {
                    v.image(IconNode::new(key, TipSpec::Empty).show(RowScripted(reorg_band_visible(index, row.special, flagship_band))))?;
                }
                v.image(IconNode::new(c"band_reorg_regiment_flagship", TipSpec::Empty).show(RowScripted(flagship_band)))?;
                v.drill(row)?;
                v.image(IconNode::new(c"flagship_icon", row.flagship.then_some(&row.flagship_tip)).show(RowScripted(row.flagship)))?;
                v.button(order(v.actor(), c"transferbutton", choices.get(&row.id).copied(), None))?;
                Ok(())
            })?;
        }
        Ok(())
    }
}
fn reorg_band_visible(index: usize, special: usize, flagship_or_stolen: bool) -> bool {
    index == special && !(index == 0 && flagship_or_stolen)
}

#[test]
fn reorg_bands_hide_default_banner_only_for_flagships() {
    assert!(reorg_band_visible(0, 0, false));
    assert!(!reorg_band_visible(0, 0, true));
    assert!(!reorg_band_visible(19, 0, false));
    assert!(reorg_band_visible(19, 19, false));
    assert!(reorg_band_visible(19, 19, true));
}
