use super::*;
use eu4_harmony_core_domain::mechanics::curia::{CardinalValues, Side};
use eu4_harmony_core_native::points::CheckedCall;
use eu4_harmony_core_native::{game_string, objects::gui::window_gui};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Column {
    Loyalty,
    Amount,
    Chance,
    Influence,
    Invested,
}
type Sort = TableSort<Column>;
pub(in super::super) const DEFAULT_SORT: Sort = Sort::new(Column::Loyalty, true);

fn clicked(mut sort: Sort, by: Column) -> Sort {
    sort.toggle(by, |_| true);
    sort
}

fn compare(sort: Sort, a: CardinalValues, b: CardinalValues, names: impl FnOnce() -> Ordering) -> Ordering {
    sort.compare(&a, &b, |column, a, b| match column {
        Column::Loyalty => names(),
        Column::Amount => a.count.cmp(&b.count),
        Column::Chance => a.chance.cmp(&b.chance),
        Column::Influence => a.influence.cmp(&b.influence),
        Column::Invested => a.invested.cmp(&b.invested),
    })
}

const SCRIPTED_RECEIVER: usize = 0x110;
static BIND: CheckedCall<2> = CheckedCall::direct(0x12caef0, "e8 0b 20 b2 ff", "Bind papal scripted buttons");

pub(in super::super) fn points() -> Vec<Point> {
    vec![
        BIND.point(),
        Point::keep(0x12caee6, "48 8d 96 10 01 00 00 48 8b 0e", "Papal scripted button receiver").uses(&[SCRIPTED_RECEIVER]),
        Point::keep(0x12c9d41, "4c 8b 40 48", "Build the papal window from its definition").uses(&[GuiManager::CREATE_WINDOW]),
        Point::keep(0x12c9d87, "48 89 06", "Papal owner retains the GUI root").uses(&[PAPACY.root]),
    ]
}

/// A non-Catholic initial viewer can leave the papacy owner without a root.
/// CreateWindow registers a screen-relative window with the GUI manager and
/// applies its definition's position and orientation. The owner kills it at
/// teardown. The native full builder also evaluates world triggers for bulls,
/// so only the GUI constructor and scripted subscription run here.
pub(in super::super) fn ensure_root(w: &WidgetPass, owner: usize) -> Result<()> {
    w.check()?;
    let m = w.m;
    if owner == 0 {
        return Ok(());
    }
    let slot = owner + PAPACY.root;
    let mut root = m.ptr(slot)?;
    if root == 0 {
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let at = manager.addr();
        root = game_string::with_string(m, b"papacy_window", |key| {
            w.check()?;
            let window = m.call(m.vslot(at, GuiManager::CREATE_WINDOW)?, &[at, key])?;
            if window == 0 {
                return Err("missing papacy window definition".into());
            }
            let attach = w.check().and_then(|()| {
                if m.ptr(slot)? != 0 || m.ptr(window)? != m.at(classes::WINDOW) {
                    return Err("papacy window replaced during construction".into());
                }
                m.write(slot, &window.to_ne_bytes())
            });
            if let Err(error) = attach {
                // The GUI manager sweeps killed windows. Only an unattached
                // root needs explicit retirement here.
                m.call(m.vslot(window, GuiWindow::KILL)?, &[window])?;
                return Err(error);
            }
            Ok(window)
        })?;
        w.check()?;
        BIND.target().call(m, [root, owner + SCRIPTED_RECEIVER])?;
        w.check()?;
    }
    if m.ptr(slot)? != root {
        return Ok(());
    }
    if m.u8(root + GuiWindow::OPEN)? == 0 {
        w.set(root, GuiWindow::RAISE_NODE, &[root])?;
    }
    let gui = root + GuiWindow::GUI;
    game_string::with_string(m, b"papacy_window", |name| w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, name]))
}

impl Mechanic<'_, '_> {
    pub(super) fn papal(&mut self, p: &Page, sort: Sort) -> Result<()> {
        let tip = |name| field(&p.tips, name);
        let ruler = p.ruler.or_else(|| (!tip(Field::Ruler).is_empty()).then_some(Tag(eu4_harmony_core_native::objects::RouteOptions::NO_TAG)));
        let emperor = p.papacy.emperor;
        let pope = p.papacy.papal_state;
        for (name, shown) in [
            (c"papacy_top_bg", !emperor),
            (c"papacy_top_emperor_bg", emperor),
            (c"papacy_bottom_bg", p.council == Council::Absent),
            (c"papacy_bottom_emperor_bg", p.council == Council::Active),
            (c"papacy_bottom_emperor_finished_bg", p.council == Council::Finished),
        ] {
            self.image(IconNode::new(name, TipSpec::Empty).show(Visibility::Scripted(shown)))?;
        }
        for (name, shown) in [
            (c"buy_indulgence_button", emperor && !pope),
            (c"appoint_cardinal_button", emperor && pope),
            (c"ecumenical_council_button", emperor && pope),
            (c"invest_button", !pope),
        ] {
            self.button(ButtonNode::new(name, Click::Inactive, TipSpec::Empty).show(Visibility::Scripted(shown)).hidden(HiddenEnablement::ForceDisabled))?;
        }
        for (name, field, column) in [
            (c"sort_loyalty", Field::Name, Column::Loyalty),
            (c"sort_amount", Field::Count, Column::Amount),
            (c"sort_influence", Field::Influence, Column::Influence),
            (c"sort_invested", Field::Invested, Column::Invested),
            (c"sort_chance", Field::Chance, Column::Chance),
        ] {
            self.local(name, Local::SortCardinals(clicked(sort, column)), tip(field))?;
        }
        self.image(
            IconNode::new(c"tithe_state", emperor.then(|| tip(Field::Tithe)))
                .show(Visibility::Scripted(emperor))
                .frame(emperor.then_some(p.papacy.tithe_frame)),
        )?;
        self.button(shield(c"controller_shield", ruler, tip(Field::Ruler)))?;
        self.button(shield(c"crusade_target_shield", p.papacy.crusade, tip(Field::Crusade)))?;
        self.label_tip(c"influence_value", &p.value, tip(Field::PapalInfluence))?;
        self.label_tip(c"chance_value", &p.description, tip(Field::PapalChance))?;
        self.field(LabelNode::new(c"curia_treasury_value", Some(p.secondary.as_bytes()), tip(Field::Tithe)).show(Visibility::Scripted(emperor)))?;
        self.label_tip(c"reform_desire_value", &p.growth, tip(Field::ReformDesire))?;
        self.image(IconNode::new(c"diplomatic_actions_icon", tip(Field::DiplomaticActions)))?;
        self.field(LabelNode::new(c"active_label", None, tip(Field::NextCardinals)))?;
        self.field(LabelNode::new(c"golden_bulls_label", None, tip(Field::GoldenBulls)).show(Visibility::Scripted(emperor)))?;
        for (state, list) in [
            (Council::Absent, b"active_cardinal_list".as_slice()),
            (Council::Active, b"active_cardinal_list_with_council"),
            (Council::Finished, b"active_cardinal_list_with_finished_council"),
        ] {
            self.list_visible(ListSpec::list(list), p.council == state)?;
            if p.council == state {
                let mut rows: Vec<_> = p.rows.iter().filter(|row| row.group == Group::Cardinals).collect();
                rows.sort_by(|a, b| compare(sort, a.cardinals, b.cardinals, || a.name.as_bytes().cmp(b.name.as_bytes())));
                self.list(list, b"cardinal_window", rows.iter().map(|r| r.key as usize), |scope, i| scope.papal_row(rows[i]))?;
            } else {
                self.clear_list(ListSpec::list(list))?;
            }
        }
        if let Some(mut council) = self.subwindow(b"council_of_trent_window", Some(p.council == Council::Active))? {
            council.field(LabelNode::new(c"council_title", None, tip(Field::CouncilTitle)))?;
            for row in &p.rows {
                if let Group::CouncilPosition(side) = row.group {
                    council.papal_row(row)?;
                    let name: &[u8] = match side {
                        Side::Harsh => b"harsh_list",
                        Side::Conciliatory => b"concilatory_list",
                    };
                    // A lazily created root has no native grid wrapper.
                    council.rows(ListSpec::smooth(name).replace_native(), [RowSpec::new(0, b"council_of_trent_side_list")], |wrapper, _| {
                        wrapper.entries(p, Group::CouncilSupport(side), ListSpec::grid(b"gridbox").replace_native(), b"council_support_window")
                    })?;
                }
            }
            council.entries(p, Group::CouncilConcessions(Side::Harsh), ListSpec::list(b"harsh_concessions"), b"council_concession_left")?;
            council.entries(p, Group::CouncilConcessions(Side::Conciliatory), ListSpec::list(b"concilatory_concessions"), b"council_concession_right")?;
        }
        if let Some(mut finished) = self.subwindow(b"council_of_trent_finished_window", Some(p.council == Council::Finished))? {
            finished.field(LabelNode::new(c"council_title", None, tip(Field::CouncilTitle)))?;
            finished.entries(p, Group::Concessions, ListSpec::list(b"picked_concessions"), b"council_concession_picked")?;
        }

        let active = p.rows.iter().find(|r| r.group == Group::Bulls && r.selected);
        let label = active.map_or(&p.breakdown, |r| &r.name);
        self.field(LabelNode::new(c"picked_bull_label", Some(label.as_bytes()), tip(Field::GoldenBulls)).show(Visibility::Scripted(emperor)))?;
        let mut icon =
            IconNode::new(c"picked_golden_bull_icon", active.map(|_| tip(Field::GoldenBulls))).show(Visibility::Scripted(emperor && active.is_some()));
        icon.sprite = active.map(|r| r.sprite.as_bytes());
        self.image(icon)?;
        let first = p.rows.iter().find(|r| r.group == Group::Bulls);
        let available = p.can_pick_bull && first.is_some() && active.is_none();
        if let Some(mut child) = self.picker(b"golden_bulls_window", c"pick_golden_bull_button", available, true)? {
            if let Some(row) = first {
                child.label(c"bull_cost", &row.value)?;
            }
            child.entries(p, Group::Bulls, ListSpec::list(b"bull_list"), b"golden_bull_entry")?;
        }
        let mut trigger =
            ButtonNode::new(c"pick_golden_bull_button", Click::Inactive, tip(Field::PickBull)).show(Visibility::Scripted(emperor && active.is_none()));
        if active.is_some() {
            trigger = trigger.hidden(HiddenEnablement::Sync(true));
        }
        self.button(trigger)?;
        self.entries(p, Group::Actions, ListSpec::grid(b"action_gridbox").replace_native(), b"papacy_action")
    }

    pub(super) fn bull_row(&mut self, picker: HostWindowId, row: &Row) -> Result<()> {
        let help = &row.choice;
        self.label_tip(c"bull_name", &row.name, help)?;
        self.button(ButtonNode::new(c"bull_button", click(select(self.actor(), help, picker, None)), help).sprite(row.sprite.as_bytes()))?;
        Ok(())
    }
    pub(super) fn papal_row(&mut self, row: &Row) -> Result<()> {
        let help = &row.choice;
        let tip = |name| field(&row.tips, name);
        match row.group {
            Group::Actions => {
                self.button(choice(c"action_button", self.actor(), help).frame((row.key as i32).wrapping_add(1)))?;
            }
            Group::CouncilPosition(side) => {
                let (button, count, title, icon) = match side {
                    Side::Harsh => (c"harsh_button", c"harsh_cardinals", c"harsh_title", c"harsh_cardinal_icon"),
                    Side::Conciliatory => (c"concilatory_button", c"concilatory_cardinals", c"concilatory_title", c"concilatory_cardinal_icon"),
                };
                self.button(choice(button, self.actor(), help))?;
                self.label_tip(count, &row.value, tip(Field::CouncilSide))?;
                self.field(LabelNode::new(title, None, tip(Field::CouncilSide)))?;
                self.image(IconNode::new(icon, tip(Field::CouncilSide)))?;
            }
            Group::CouncilSupport(_) => {
                self.button(shield(c"shield", row.country, help).show(Visibility::RowScripted(row.country.is_some())))?;
            }
            Group::CouncilConcessions(_) | Group::Concessions => {
                let enabled = help.command.is_some();
                self.button(
                    choice(c"action_button", self.actor(), help)
                        .sprite(row.sprite.as_bytes())
                        .show(Visibility::RowScripted(!row.selected))
                        .hidden(HiddenEnablement::Sync(enabled)),
                )?;
                self.image(
                    IconNode::new(c"selected_icon", row.selected.then_some(help)).sprite(row.sprite.as_bytes()).show(Visibility::RowScripted(row.selected)),
                )?;
                self.image(IconNode::new(c"selected", TipSpec::Empty).show(Visibility::RowScripted(row.selected)))?;
                self.paint(IconNode::new(c"frame", TipSpec::Empty), |w, icon| {
                    w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected || enabled)])
                })?;
            }
            Group::Cardinals => {
                self.button(shield(c"cardinal_vote_shield", row.country, help).show(Visibility::RowScripted(row.country.is_some())))?;
                self.label_tip(c"number_of_cardinals", &row.rank, tip(Field::Count))?;
                self.label_tip(c"influence", &row.value, tip(Field::Influence))?;
                self.label_tip(c"invested", &row.detail, tip(Field::Invested))?;
                self.label_tip(c"chance_of_pope", &row.tech, tip(Field::Chance))?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::globals,
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn each_cardinal_column_starts_descending_and_reverses_on_a_second_click() {
        let a = CardinalValues { count: 2, chance: 51, influence: 9890, invested: 4000 };
        let b = CardinalValues { count: 10, chance: 50, influence: 9891, invested: 3000 };
        let sort = DEFAULT_SORT;
        assert_eq!(compare(sort, a, b, || b"Z".cmp(b"A")), Ordering::Less);
        assert_eq!(compare(clicked(sort, Column::Loyalty), a, b, || b"Z".cmp(b"A")), Ordering::Greater);
        for (column, order) in
            [(Column::Amount, Ordering::Greater), (Column::Chance, Ordering::Less), (Column::Influence, Ordering::Greater), (Column::Invested, Ordering::Less)]
        {
            let first = clicked(sort, column);
            assert_eq!(compare(first, a, b, || unreachable!()), order);
            let second = clicked(first, column);
            assert_eq!(compare(second, a, b, || unreachable!()), order.reverse());
            assert_eq!(clicked(second, Column::Loyalty), sort);
        }
    }
    #[test]
    fn a_lazy_papal_root_belongs_to_the_owner_and_is_bound_only_once() {
        extern "C" fn create(manager: usize, _: usize) -> usize {
            unsafe {
                *((manager + 16) as *mut u8) += 1;
                *((manager + 8) as *const usize)
            }
        }
        extern "C" fn bind(window: usize, receiver: usize) -> usize {
            unsafe { *((window + 8) as *mut usize) = receiver };
            0
        }
        extern "C" fn raise(window: usize) -> usize {
            unsafe { *((window + 16) as *mut u8) += 1 };
            0
        }
        extern "C" fn group(_: usize, _: usize) -> usize {
            0
        }
        let _lock = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        let gui = Object::new(window_gui::SET_TOOLTIP_GROUP + 8).u64(window_gui::SET_TOOLTIP_GROUP, group as *const () as u64);
        let window = Object::new(0x120).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, gui.at() as u64);
        let manager = Object::new(24)
            .points_to(0, Object::new(GuiManager::CREATE_WINDOW + 8).u64(GuiManager::CREATE_WINDOW, create as *const () as u64))
            .u64(8, window.at() as u64);
        image
            .u64(globals::MANAGER, manager.at() as u64)
            .u64(classes::WINDOW + GuiWindow::RAISE_NODE, raise as *const () as u64)
            .function(BIND.target().rva(), bind as *const ());
        let owner = Object::new(SCRIPTED_RECEIVER + 8);
        let pass = WidgetPass::new(m, &|| true);
        for _ in 0..2 {
            ensure_root(&pass, owner.at()).unwrap();
        }
        assert_eq!(m.ptr(owner.at() + PAPACY.root).unwrap(), window.at());
        assert_eq!(m.ptr(window.at() + 8).unwrap(), owner.at() + SCRIPTED_RECEIVER);
        assert_eq!(m.u8(manager.at() + 16).unwrap(), 1);
        assert_eq!(m.u8(window.at() + 16).unwrap(), 2);
        assert_eq!(m.u8(window.at() + GuiWindow::OPEN).unwrap(), 0);
        window.set(GuiWindow::OPEN, &[1]);
        ensure_root(&pass, owner.at()).unwrap();
        assert_eq!(m.u8(window.at() + 16).unwrap(), 2);
    }
}
