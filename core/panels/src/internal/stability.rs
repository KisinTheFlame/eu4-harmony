use super::*;
use eu4_harmony_core_domain::{
    input::GuiPos,
    internal::{expansion::Core, Stability},
};
use eu4_harmony_core_native::{game_string, objects::gui::positions, points::CheckedCall};
use std::cmp::Ordering;
const STABILITY_MARKER: usize = 0x520;
const STABILITY_LABEL: usize = 0x528;
static MOVE_MARKER: CheckedCall<2> = CheckedCall::direct(0xf88b93, "e8 78 d1 5f 00", "Move the stability threshold icon");
pub(super) fn points() -> Vec<Point> {
    vec![
        MOVE_MARKER.point(),
        Point::keep(
            0xf85acd,
            "49 89 85 28 05 00 00 8b 45 6f 41 89 85 20 05 00 00 8b 45 73 41 89 85 24 05 00 00",
            "Original stability label and marker positions",
        )
        .uses(&[STABILITY_LABEL, STABILITY_MARKER, STABILITY_MARKER + 4]),
    ]
}

fn stability_frame(step: i32) -> i32 {
    (step.max(0) * 100 + 1) / 3
}

fn stability_position(anchor: GuiPos, movement: GuiPos, step: i32) -> GuiPos {
    let [x, y] = anchor.xy();
    let [dx, dy] = movement.xy();
    GuiPos::new(x.saturating_add(dx.saturating_mul(step)), y.saturating_add(dy))
}

fn position_stability(w: &WidgetPass, root: usize, page: usize, step: i32) -> Result<()> {
    let m = w.m;
    let db = GuiManager::current(m)?.ok_or("missing GUI manager")?.definitions_addr();
    let definition = game_string::with_string(m, b"stability_progress_threshold_move", |s| w.call(db, positions::FIND, &[db, s]))?;
    if definition == 0 {
        return Ok(());
    }
    let position = |address| -> Result<GuiPos> {
        let xy = m.u64(address)?;
        Ok(GuiPos::new(xy as i32, (xy >> 32) as i32))
    };
    let movement = position(definition + positions::VALUE)?;
    // The page constructor saves both positions after resolving the active layout.
    if let Some(icon) = w.icon(root, c"stability_progress_threshold")? {
        let [x, y] = stability_position(position(page + STABILITY_MARKER)?, movement, step).xy();
        MOVE_MARKER.target().call(m, [icon.0, x as u32 as usize | ((y as u32 as usize) << 32)])?;
        w.check()?;
    }
    if let Some(label) = w.label(root, c"stability_value")? {
        move_label(w, label, stability_position(position(page + STABILITY_LABEL)?, movement, step))?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CoreColumn {
    #[default]
    Province,
    Development,
    Culture,
    Impact,
    Cost,
    Status,
}

impl CoreColumn {
    fn compare(self, a: &Core, b: &Core) -> Ordering {
        match self {
            Self::Province => a.name.main.cmp(&b.name.main),
            Self::Development => b.development_value.cmp(&a.development_value),
            Self::Culture => a.culture.main.cmp(&b.culture.main),
            Self::Impact => b.impact_share.cmp(&a.impact_share),
            Self::Cost => a.points.cmp(&b.points),
            Self::Status => {
                // Eligible before blocked, running before idle within each group.
                let rank = |row: &Core| (row.build.command.is_none(), row.completion.is_none());
                rank(a).cmp(&rank(b)).then_with(|| match (a.completion, b.completion) {
                    (Some(left), Some(right)) => right.cmp(&left),
                    _ => a.name.main.cmp(&b.name.main),
                })
            }
        }
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct CoreTies {
    ties: [Option<TableSort<CoreColumn>>; 5],
    reverse_owned: bool,
}
impl CoreTies {
    fn reset(&mut self, sort: TableSort<CoreColumn>) {
        self.ties = [None; 5];
        self.reverse_owned = sort.by == CoreColumn::Status && sort.descending;
    }
    pub(super) fn select(&mut self, sort: &mut TableSort<CoreColumn>, column: CoreColumn) {
        let prior = *sort;
        sort.toggle(column, |_| prior.descending);
        // Native merge takes the right row on equal keys, reversing their prior
        // order. Reversed status alone negates the whole predicate, including ties.
        let flip = column != CoreColumn::Status || !sort.descending;
        let mut keep = std::iter::once(prior).chain(self.ties.into_iter().flatten()).filter(|k| k.by != column);
        self.ties = std::array::from_fn(|_| keep.next().map(|key| TableSort::new(key.by, key.descending ^ flip)));
        self.reverse_owned ^= flip;
    }
    fn compare(&self, a: &Core, b: &Core) -> Ordering {
        for key in self.ties.iter().flatten() {
            let order = key.compare(a, b, CoreColumn::compare);
            if !order.is_eq() {
                return order;
            }
        }
        if self.reverse_owned {
            a.owned_index.cmp(&b.owned_index)
        } else {
            b.owned_index.cmp(&a.owned_index)
        }
    }
}
impl View<'_, '_> {
    pub(super) fn stability(&mut self, page: usize, s: &Stability, selection: &mut Selection, viewer: Tag) -> Result<()> {
        let stats = &s.stats;
        self.label_tip(c"stability_value", &s.stability, &stats.stability)?;
        self.text_tip(c"stability", &stats.stability)?;
        self.icon_tip(c"stability_icon", &stats.stability_icon)?;
        self.text_tip(c"disasters", &stats.disasters)?;
        self.label_tip(c"states_text", &stats.states_label, &stats.states)?;
        self.label_tip(c"territories_text", &stats.territories_label, &stats.territories)?;
        for (icon, value, text, tip) in [
            (c"warex_progress", c"warex_progress_value", &s.exhaustion, &stats.exhaustion),
            (c"warex_development_icon", c"warex_development_value", &s.stats.monthly_label, &stats.monthly),
            (c"colonial_range_icon", c"colonial_range_value", &s.range, &stats.range),
            (c"colonial_growth_icon", c"colonial_growth_value", &s.growth, &stats.growth),
            (c"administrative_efficiency_icon", c"administrative_efficiency_value", &s.efficiency, &stats.efficiency),
            (c"governing_capacity_icon", c"govcap_progress_value", &s.capacity, &stats.capacity),
            (c"overex_icon", c"overex_progress_value", &s.overextension, &stats.overextension),
            (c"base_unrest_icon", c"base_unrest_value", &s.unrest, &stats.unrest),
        ] {
            self.icon_tip(icon, tip)?;
            self.label_tip(value, text, tip)?;
        }
        self.icon_tip(c"warex_icon", &stats.exhaustion)?;
        self.framed(c"break_country_progress", stats.collapse_frame, &stats.collapse)?;
        self.framed(c"govcap_progress", s.capacity_frame, &stats.capacity)?;
        self.icon_tip(c"overex_progress", &stats.overextension)?;
        self.icon_tip(c"national_unrest_icon", &stats.unrest)?;
        self.text_tip(c"overex", &stats.overextension)?;
        self.framed(c"warex_progress", stats.war_frame, &stats.exhaustion)?;
        self.framed(c"warex_development_icon", stats.monthly_frame, &stats.monthly)?;
        self.group(c"disasters_box", s.disasters.iter().map(|d| RowSpec::new(d.id as usize, b"disaster_item")), |row, i| {
            let d = &s.disasters[i];
            let active = d.frame >= 0;
            row.image(IconNode::new(c"icon", &d.icon).sprite(d.sprite.as_bytes()).frame(Some(if active { 1 } else { -d.frame })))?;
            row.image(IconNode::new(c"progress", &d.progress).show(Scripted(active)).frame(Some(d.frame.max(0))))?;
            row.image(IconNode::new(c"progress_frame", &d.progress).show(Scripted(active)))?;
            Ok(())
        })?;
        self.framed(c"stability_positive_progress", stability_frame(s.step), &stats.stability)?;
        self.framed(c"stability_negative_progress", 100 - stability_frame(-s.step), &stats.stability)?;
        position_stability(self.widgets(), self.window().addr(), page, s.step)?;
        self.command(c"stability_boost", &s.boost)?;
        self.command(c"reduce_warex", &s.reduce)?;
        for (name, item) in [c"native_policy_coexist", c"native_policy_trade", c"native_policy_hostile"].into_iter().zip(&s.native) {
            self.command(name, item)?;
        }
        let available = !s.provinces.is_empty();
        self.button(ButtonNode::new(c"overex_manage", click(available.then_some(Local::Overextension.into())), &s.manage))?;
        if !available && selection.popup.is_open(Local::Overextension) {
            selection.popup.close();
        }
        let open = if let Some(mut popup) = self.subwindow(b"manage_overext_window", Some(selection.popup.is_open(Local::Overextension)))? {
            popup.overextension(s, selection)?;
            true
        } else {
            selection.core_ties.reset(selection.core_sort);
            false
        };
        self.label(c"sub_title", if open { &s.manage.main } else { &stats.rebel_title })?;
        self.field(LabelNode::new(c"show_subject_revolts_label", None, TipSpec::Empty).show(Scripted(!open)))?;
        let mut toggle = ButtonNode::local(c"show_subject_revolts", Local::SubjectRevolts, &s.show_subjects).show(Scripted(!open));
        toggle.frame = (!open).then_some(1 + i32::from(selection.subject_revolts));
        self.button(toggle)?;
        self.rebels(&s.rebels, viewer, selection)
    }
    fn overextension(&mut self, s: &Stability, selection: &Selection) -> Result<()> {
        self.local(c"back", Local::Back, TipSpec::Empty)?;
        for (name, column) in [
            (c"sort_overext_province", CoreColumn::Province),
            (c"sort_overext_tax", CoreColumn::Development),
            (c"sort_overext_culture", CoreColumn::Culture),
            (c"sort_overext_overext", CoreColumn::Impact),
            (c"sort_overext_cost", CoreColumn::Cost),
            (c"sort_cores", CoreColumn::Status),
        ] {
            self.local(name, Local::SortCores(column), TipSpec::Empty)?;
        }
        let orders = s
            .provinces
            .iter()
            .filter(|p| p.included)
            .map(|p| p.build.command.clone().ok_or("missing included core order"))
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let rows = selection.core_sort.sorted(&s.provinces, CoreColumn::compare, |a, b| selection.core_ties.compare(a, b));
        self.list(b"list", b"countrystabilityview_overext_item", rows.iter().map(|r| r.id.get() as usize), |row, i| {
            let item = rows[i];
            row.local(c"goto", Action::Center(item.id), TipSpec::Empty)?;
            for (name, text, tip) in [
                (c"name", &item.name.main, &item.name),
                (c"culture", &item.culture.main, &item.culture),
                (c"tax", &item.development, &item.development_tip),
                (c"cost", &item.cost, &item.cost_tip),
                (c"overext", &item.impact, &item.impact_tip),
            ] {
                row.label_tip(name, text, tip)?;
            }
            let running = item.completion.is_some();
            row.image(IconNode::new(c"province_coreprogress_frame", &item.progress_tip).show(Scripted(running)))?;
            row.image(IconNode::new(c"province_coreprogress_bar", &item.progress_tip).show(Scripted(running)).frame(item.completion.map(|p| p / 10)))?;
            row.field(LabelNode::new(c"build_text", None, &item.build).show(Scripted(!running)))?;
            row.button(choice(c"build", &item.build).show(Scripted(!running)))?;
            row.button(choice(c"province_coreprogress_cancel", &item.cancel).show(Scripted(running)))?;
            Ok(())
        })?;
        let all = (!orders.is_empty()).then(|| Action::CoreAll(orders.into()));
        self.button(ButtonNode::new(c"core_all", click(all), &s.stats.core_all))?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn compare(selection: &Selection, a: &Core, b: &Core) -> Ordering {
        selection.core_sort.compare(a, b, CoreColumn::compare).then_with(|| selection.core_ties.compare(a, b))
    }
    #[test]
    fn stability_positions_start_at_the_original_anchor_and_shift_only_x_per_step() {
        use super::GuiPos;
        let marker = GuiPos::new(7, 11);
        let label = GuiPos::new(-3, 20);
        let movement = GuiPos::new(17, -2);
        assert_eq!(stability_position(marker, movement, -3), GuiPos::new(-44, 9));
        assert_eq!(stability_position(label, movement, 2), GuiPos::new(31, 18));
        assert_eq!(stability_position(marker, movement, 0), GuiPos::new(7, 9));
    }

    fn core(id: u32, name: &[u8]) -> Core {
        Core {
            id: eu4_harmony_core_domain::ProvinceId::new(id).unwrap(),
            owned_index: id as usize,
            name: GameText::from_bytes(name).unwrap().into(),
            culture: Default::default(),
            development: Default::default(),
            development_tip: Default::default(),
            impact: Default::default(),
            impact_tip: Default::default(),
            cost: Default::default(),
            cost_tip: Default::default(),
            build: Default::default(),
            cancel: Default::default(),
            completion: None,
            progress_tip: Default::default(),
            included: false,
            points: 0,
            development_value: 0,
            impact_share: 0,
        }
    }

    #[test]
    fn core_sort_keeps_direction_across_columns_and_reverses_ties_only_on_click() {
        let mut a = core(1, b"A");
        let mut b = core(2, b"B");
        a.culture = b.name.clone();
        b.culture = a.name.clone();
        a.development_value = 9999;
        b.development_value = 10000;
        a.impact_share = -1000;
        b.impact_share = 0;
        let mut sort = Selection::default();
        assert!(compare(&sort, &a, &b).is_lt());
        sort.apply(Local::SortCores(CoreColumn::Cost));
        assert!(compare(&sort, &a, &b).is_gt());
        assert!(compare(&sort, &b, &a).is_lt());
        sort.apply(Local::SortCores(CoreColumn::Development));
        assert!(compare(&sort, &a, &b).is_gt());
        sort.apply(Local::SortCores(CoreColumn::Development));
        assert!(compare(&sort, &a, &b).is_lt());
        sort.apply(Local::SortCores(CoreColumn::Impact));
        assert!(compare(&sort, &a, &b).is_lt());
        sort.apply(Local::SortCores(CoreColumn::Culture));
        assert!(compare(&sort, &a, &b).is_lt());
        a.points = 10;
        b.points = 9;
        sort.apply(Local::SortCores(CoreColumn::Cost));
        assert!(compare(&sort, &a, &b).is_lt());
    }

    #[test]
    fn core_status_compares_eligibility_and_unrounded_progress() {
        let mut eligible = core(1, b"D");
        eligible.build.command = Some(Command::Written(GameText::empty()));
        let mut earlier = core(2, b"B");
        earlier.completion = Some(501);
        let mut later = core(3, b"C");
        later.completion = Some(504);
        let blocked = core(4, b"A");
        let mut rows = [&earlier, &blocked, &later, &eligible];
        let mut sort = Selection::default();
        sort.apply(Local::SortCores(CoreColumn::Status));
        rows.sort_unstable_by(|a, b| compare(&sort, a, b));
        assert_eq!(rows.map(|row| row.id.get()), [1, 3, 2, 4]);
        sort.apply(Local::SortCores(CoreColumn::Status));
        rows.sort_unstable_by(|a, b| compare(&sort, a, b));
        assert_eq!(rows.map(|row| row.id.get()), [4, 2, 3, 1]);
    }

    #[test]
    fn stability_bars_round_thirds_and_meet_at_zero() {
        let steps = [-3, -2, -1, 0, 1, 2, 3];
        assert_eq!(steps.map(stability_frame), [0, 0, 0, 0, 33, 67, 100]);
        assert_eq!(steps.map(|step| 100 - stability_frame(-step)), [0, 33, 67, 100, 100, 100, 100]);
    }
}
