use super::*;
use eu4_harmony_core_native::{game_heap, objects::list};
use panels::widgets::FrameTarget;

const PROVINCE_BUILDINGS: usize = 0x2160;
static SELECTOR: CheckedCall<1> = CheckedCall::direct(0x138e8b2, "e8 29 03 00 00", "building selector for the GUI resolution");
const PROJECT_LIST: usize = 0x1a0;
const PROJECT_FIRST: usize = 0xe0;
const PROJECT_ROOT: usize = 0x60;
static NEW: CheckedCall<3> = CheckedCall::direct(0x1398cd0, "e8 0b 9e 1e 00", "great project row window");

pub(super) fn points() -> Vec<Point> {
    vec![
        SELECTOR.point(),
        Point::keep(0x1347c22, "48 8d 8f 60 21 00 00", "building panel in the province controller").uses(&[PROVINCE_BUILDINGS]),
        NEW.point(),
        Point::keep(0x138e105, "48 8b b9 a0 01 00 00", "find great project list").uses(&[PROJECT_LIST]),
        Point::keep(0x139b59a, "48 8b 78 20", "attach great project row").uses(&[GuiListBox::ADD]),
        Point::keep(0x139b575, "ff 90 b8 00 00 00", "clear great project rows").uses(&[GuiListBox::CLEAR]),
        Point::keep(0x139b5e5, "48 8b 81 e0 00 00 00", "first great project node").uses(&[PROJECT_FIRST]),
        Point::keep(0x13993ef, "48 8b 4e 60", "great project row root").uses(&[PROJECT_ROOT]),
    ]
}
impl Pass<'_> {
    pub(super) fn overlap(&self, host: &mut Host, root: usize, name: &CStr, templates: &[&[u8]]) -> Result<Vec<usize>> {
        if root == 0 {
            return Ok(vec![]);
        }
        let at = self.w.overlapping_box(root, name)?;
        if at == 0 {
            return Ok(vec![]);
        }
        let Some(manager) = GuiManager::current(self.w.m)? else { return Ok(vec![]) };
        let signal = at + overlapping::ENTRIES;
        let first = self.w.call(signal, overlapping::CONTENTS, &[signal])?;
        if first == 0 {
            return Ok(vec![]);
        }
        let nodes = containers::chain(self.w.m, self.w.m.ptr(first)?, overlapping::NEXT, 4096)?;
        let rows = host.overlaps.entry(at).or_default();
        if templates.len() > 4096 {
            return Err("too many province icons".into());
        }
        if nodes.len() != templates.len()
            || rows.len() != templates.len()
            || nodes.iter().zip(rows.iter()).zip(templates).any(|((&n, r), &t)| r.template != t || self.w.m.ptr(n) != Ok(r.row.entry.addr()))
        {
            rows.clear();
            self.w.set(at, overlapping::CLEAR, &[at])?;
            for &template in templates {
                let row = panels::lists::create(self.w, manager.addr(), template)?;
                self.w.set(at, overlapping::ADD, &[at, row.entry.addr(), 1])?;
                rows.push(OverlapRow { template: template.to_vec(), row });
            }
        }
        Ok(rows.iter().map(|r| r.row.root.addr()).collect())
    }
    pub(super) fn cores(&mut self, host: &mut Host, root: usize) -> Result<()> {
        let mut templates = vec![b"CoreShieldItem".as_slice(); self.page.cores.len()];
        templates.resize(templates.len() + self.page.claims.len(), b"ClaimShieldItem");
        let shields = self.page.cores.iter().chain(&self.page.claims).zip(&self.page.core_tips);
        for (at, (&tag, tip)) in self.overlap(host, root, c"cores_box", &templates)?.into_iter().zip(shields) {
            self.shield(at, c"CoreShieldButton", tag)?;
            if let Some(b) = self.w.button(at, c"CoreShieldButton")? {
                self.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(tip.main.clone(), tip.delayed.clone()));
            }
        }
        Ok(())
    }
    pub(super) fn icon_tip(&mut self, root: usize, name: &CStr, field: Field) -> Result<()> {
        if root != 0 {
            if let Some(icon) = self.w.icon(root, name)? {
                self.button_tip(icon.0, field);
            }
        }
        Ok(())
    }
    pub(super) fn natives(&mut self, host: &mut Host, root: usize) -> Result<()> {
        for (field, box_name, template, icon) in [
            (Aggression, c"aggressiveness_box", b"aggressiveness_window".as_slice(), c"aggressiveness_icon"),
            (Ferocity, c"ferocity_box", b"ferocity_window", c"ferocity_icon"),
        ] {
            let count = std::str::from_utf8(value(self.page, field)).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or_default().min(10);
            for at in self.overlap(host, root, box_name, &vec![template; count])? {
                self.icon_tip(at, icon, field)?
            }
        }
        Ok(())
    }
    pub(super) fn confirm(&mut self, host: &Host, at: usize, name: &CStr, action: Action) -> Result<()> {
        if at != 0 && host.local.confirm != Some(action) {
            if let Some(b) = self.w.button(at, name)? {
                let id = DisplayedObjectId::from_addr(b.0);
                if let Some(intent) = self.wanted.get_mut(&id) {
                    *intent = Intent::Local(Local::Confirm(action));
                }
            }
        }
        Ok(())
    }
    pub(super) fn details(&mut self, host: &mut Host, state: usize, buildings: usize, institutions: usize) -> Result<()> {
        let keys = self.page.rows.iter().map(|r| r.identity).collect::<Vec<_>>();
        match self.page.query.detail {
            Detail::Main => {}
            Detail::State => {
                self.state_controls(host, state)?;
                if state != 0 {
                    if let Some(button) = self.w.button(state, c"core_all")? {
                        let id = DisplayedObjectId::from_addr(button.0);
                        let commands =
                            self.page.choices.iter().filter(|c| matches!(c.action, Action::StateCore(_))).filter_map(|c| c.command.clone()).collect::<Vec<_>>();
                        let enabled = !commands.is_empty() && commands.len() <= panels::MAX_ORDERED_INPUTS;
                        self.w.enabled(button, enabled)?;
                        if enabled {
                            self.wanted.insert(id, Intent::StateCores(commands));
                        }
                        if let Some((_, cost)) = self.page.values.iter().find(|(f, _)| *f == CoreCost) {
                            self.tips.insert(id, HoverContent::new(cost.clone(), GameText::empty()));
                        }
                    }
                }
                let mut members = self.page.rows.iter().filter(|row| !matches!(row.choice, Some(Action::HolyOrder(_)))).collect::<Vec<_>>();
                members.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()).then_with(|| a.identity.cmp(&b.identity)));
                let keys = members.iter().map(|r| r.identity).collect::<Vec<_>>();
                self.values(state, &[(c"governing_capacity_value", StateCost)])?;
                for (at, row) in self.list(host, state, b"provinces_listbox", b"state_province_entry", &keys)?.into_iter().zip(members) {
                    let id = u32::try_from(row.identity).ok().and_then(ProvinceId::new);
                    let owner = id.and_then(|id| self.lease.publication().provinces().get(id)).and_then(|p| p.owner).unwrap_or_default();
                    self.label(at, c"name", row.name.as_bytes())?;
                    self.label(at, c"development", row.amount.as_bytes())?;
                    self.shield(at, c"owner", owner)?;
                    if let Some(id) = id {
                        self.local(at, c"name_overlay", Local::SelectProvince(id))?;
                    }
                }
            }
            Detail::Institutions => {
                for (at, row) in self.list(host, institutions, b"institutions", b"province_institution_entry", &keys)?.into_iter().zip(&self.page.rows) {
                    self.label(at, c"name", row.name.as_bytes())?;
                    self.label(at, c"progress_label", row.amount.as_bytes())?;
                    let field = Spread(row.identity as u32);
                    self.label(at, c"growth_per_month", value(self.page, field))?;
                    for name in [c"name", c"growth_per_month", c"progress_label"] {
                        if let Some(label) = self.w.label(at, name)? {
                            self.button_tip(label.0, field);
                        }
                    }
                    if let Some(strip) = self.w.icon(at, c"progress")? {
                        self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(row.progress)])?;
                        self.button_tip(strip.0, field);
                    }
                    self.icon_tip(at, c"icon", field)?;
                    if let Some(icon) = self.w.icon(at, c"icon")? {
                        self.w.frame(FrameTarget::Icon(icon), row.identity as i32 + 1)?
                    }
                    if let Some(icon) = self.w.icon(at, c"highlight")? {
                        self.w.visible(icon.0, row.progress == 100)?
                    }
                }
            }
            Detail::Edicts => {
                self.values(state, &[(c"governing_capacity_value", StateCost)])?;
                let keys = keys.into_iter().map(|i| i | (1 << 63)).collect::<Vec<_>>();
                for (at, row) in self.list(host, state, b"provinces_listbox", b"state_edict_entry", &keys)?.into_iter().zip(&self.page.rows) {
                    self.label(at, c"edicts_eff", row.name.as_bytes())?;
                    if let Some(action) = row.choice {
                        self.choice(at, c"select_edicts_button", action, false)?
                    }
                }
            }
            Detail::Buildings => {
                self.orders(
                    self.child(buildings, b"province_values_window")?,
                    &[(c"expand_infrastructure_button", Action::Expand), (c"reduce_infrastructure_button", Action::Reduce)],
                )?;
                self.values(self.child(buildings, b"province_values_window")?, &[(c"capacity_value", GoverningCost)])?;
                let rows = self.page.rows.iter().filter(|r| !matches!(r.choice, Some(Action::Upgrade(..)))).collect::<Vec<_>>();
                let keys = rows.iter().map(|r| r.identity).collect::<Vec<_>>();
                if buildings == 0 {
                    return Ok(());
                }
                let small = self.child(buildings, b"select_building")?;
                let large = self.child(buildings, b"select_building_large")?;
                self.w.check()?;
                let preferred = SELECTOR.target().call(self.w.m, [host.live.owner + PROVINCE_BUILDINGS])?;
                let selector = if large != 0 && (preferred == large || small == 0) { large } else { small };
                self.w.window(small, !rows.is_empty() && selector == small)?;
                self.w.window(large, !rows.is_empty() && selector == large)?;
                self.local(selector, c"back_button", Local::BuildingList)?;
                if !rows.is_empty() && !host.local.building_list && self.grid(host, selector)? {
                    return self.projects(host, buildings);
                }
                for (at, row) in self.list(host, selector, b"list1", b"possible_building_entry", &keys)?.into_iter().zip(rows) {
                    self.label(at, c"name", row.name.as_bytes())?;
                    self.label(at, c"cost", row.amount.as_bytes())?;
                    if let Some(action) = row.choice {
                        self.choice(at, c"building", action, false)?;
                        if matches!(action, Action::Destroy(_) | Action::Cancel(..)) {
                            self.confirm(host, at, c"building", action)?;
                            let desc: &[u8] = if host.local.confirm == Some(action) {
                                b"Confirm".as_slice()
                            } else if matches!(action, Action::Destroy(_)) {
                                b"Destroy"
                            } else {
                                b"Cancel"
                            };
                            self.label(at, c"desc", desc)?;
                        } else {
                            self.label(at, c"desc", b"")?
                        }
                    }
                }
                self.projects(host, buildings)?
            }
        }
        Ok(())
    }
    fn grid(&mut self, host: &mut Host, selector: usize) -> Result<bool> {
        use std::ffi::CString;
        let windows = self.list(host, selector, b"list1", b"new_buildings_entry2", &[u64::MAX])?;
        let Some(&root) = windows.first() else { return Ok(false) };
        let mut found = false;
        for slot in &self.page.slots {
            let Some(row) = self.page.rows.iter().find(|r| r.identity == slot.identity && !matches!(r.choice, Some(Action::Upgrade(..)))) else { continue };
            let Some(action) = row.choice else { continue };
            let key = if slot.manufactory { b"manufactory".as_slice() } else { slot.key.as_bytes() };
            let button = CString::new([b"build_".as_slice(), key].concat()).map_err(|e| e.to_string())?;
            let Some(b) = self.w.button(root, &button)? else { continue };
            let cost = CString::new([key, b"_cost"].concat()).map_err(|e| e.to_string())?;
            self.building_sprite(b.0, slot.key.as_bytes())?;
            self.choice(root, &button, action, false)?;
            let label = if matches!(action, Action::Cancel(..) | Action::Destroy(_)) {
                self.confirm(host, root, &button, action)?;
                if host.local.confirm == Some(action) {
                    b"Confirm".as_slice()
                } else if matches!(action, Action::Destroy(_)) {
                    b"Destroy"
                } else {
                    row.amount.as_bytes()
                }
            } else {
                row.amount.as_bytes()
            };
            self.label(root, &cost, label)?;
            found = true;
        }
        Ok(found)
    }
    fn state_controls(&mut self, host: &mut Host, root: usize) -> Result<()> {
        use eu4_harmony_core_world::domain::provinces::StateView;
        if root == 0 {
            return Ok(());
        }
        let templates: Vec<&'static [u8]> = self
            .page
            .state_views
            .iter()
            .map(|v| match v {
                StateView::Pasha => b"pasha_state_view".as_slice(),
                StateView::HolyOrders => b"holy_orders_view",
                StateView::Metropolitan => b"patriarch_state_view",
                StateView::Investments => b"trade_company_investment_view",
            })
            .collect();
        if templates != host.state_templates {
            host.state_rows.clear();
        }
        let changed = self.smooth(root, b"stateviews_listbox", &mut host.state_rows, &templates)?;
        if changed {
            host.state_lists.clear();
        }
        host.state_templates = templates;
        for (&entry, view) in host.state_rows.iter().zip(&self.page.state_views) {
            let window = self.w.m.ptr(entry + PROJECT_ROOT)?;
            if window == 0 {
                continue;
            }
            match view {
                StateView::HolyOrders => {
                    let orders = self.page.rows.iter().filter(|row| matches!(row.choice, Some(Action::HolyOrder(_))));
                    let keys = orders.clone().map(|r| r.identity).collect::<Vec<_>>();
                    for (at, row) in self.managed(&mut host.state_lists, window, b"holy_orders_list", b"holy_order_item", &keys)?.into_iter().zip(orders) {
                        self.label(at, c"description", row.name.as_bytes())?;
                        if let Some(action) = row.choice {
                            self.choice(at, c"button", action, false)?;
                        }
                    }
                }
                StateView::Pasha => {
                    let pasha = self.page.choices.iter().find(|c| matches!(c.action, Action::Pasha(_))).map_or(Action::Pasha(false), |c| c.action);
                    self.choice(window, c"add_pasha_button", pasha, false)?;
                }
                StateView::Metropolitan => self.choice(window, c"consecrate_patriarch_button", Action::Metropolitan, false)?,
                StateView::Investments => self.investments(&mut host.state_lists, window)?,
            }
        }
        Ok(())
    }
    fn investments(&mut self, lists: &mut BTreeMap<usize, ManagedList<u64>>, root: usize) -> Result<()> {
        let groups = self.page.categories.chunks(2);
        let keys = groups.clone().map(|pair| pair[0].id).collect::<Vec<_>>();
        let pairs = self.managed(lists, root, b"investment_category_pair_list", b"investment_category_pair_item", &keys)?;
        for (pair, groups) in pairs.into_iter().zip(groups) {
            let keys = groups.iter().map(|group| group.id).collect::<Vec<_>>();
            let categories = self.managed(lists, pair, b"investment_category_list", b"investment_category_item", &keys)?;
            for (at, group) in categories.into_iter().zip(groups) {
                self.label(at, c"title", group.label.as_bytes())?;
                let keys = group.items.iter().map(|item| item.index as u64).collect::<Vec<_>>();
                let rows = self.managed(lists, at, b"investment_list", b"investment_item", &keys)?;
                for (row, item) in rows.into_iter().zip(&group.items) {
                    self.choice(row, c"button", Action::Invest(item.index), false)?;
                    self.label(row, c"cost_text", item.price.as_bytes())?;
                    if let Some(icon) = self.w.icon(row, c"built_icon")? {
                        self.w.visible(icon.0, item.made)?;
                    }
                }
            }
        }
        Ok(())
    }
    // These lists store the secondary interface at entry + 0x38. The
    // list owns attached windows and destroys them on clear.
    fn smooth(&self, root: usize, list_name: &[u8], owned: &mut Vec<usize>, templates: &[&[u8]]) -> Result<bool> {
        let w = self.w;
        let m = w.m;
        let at = game_string::with_string(m, list_name, |s| w.call(root, PROJECT_LIST, &[root, s]))?;
        if at == 0 {
            owned.clear();
            return Ok(true);
        }
        let nodes = containers::chain(m, m.ptr(at + PROJECT_FIRST)?, list::NEXT, 4096)?;
        if nodes.len() == owned.len()
            && nodes.len() == templates.len()
            && nodes.iter().zip(owned.iter()).all(|(&n, &ptr)| m.ptr(n) == Ok(ptr + panels::lists::ENTRY_INTERFACE))
        {
            return Ok(false);
        }
        owned.clear();
        let Some(manager) = GuiManager::current(m)? else { return Ok(true) };
        w.set(at, GuiListBox::CLEAR, &[at])?;
        for &template in templates {
            game_string::with_string(m, template, |name| {
                w.check()?;
                let size = PROJECT_ROOT + size_of::<usize>();
                let ptr = game_heap::new(m, size)?;
                if ptr == 0 {
                    return Err("cannot allocate province row".into());
                }
                if let Err(e) = NEW.target().call(m, [ptr, manager.addr(), name]) {
                    game_heap::delete(m, ptr, size)?;
                    return Err(e);
                }
                if let Err(e) = w.set(at, GuiListBox::ADD, &[at, ptr, 1]) {
                    m.call(m.vslot(ptr, 0)?, &[ptr, 1])?;
                    return Err(e);
                }
                owned.push(ptr);
                Ok(())
            })?;
        }
        Ok(true)
    }
    fn projects(&mut self, host: &mut Host, buildings: usize) -> Result<()> {
        let rows = self.page.rows.iter().filter(|r| matches!(r.choice, Some(Action::Upgrade(..)))).collect::<Vec<_>>();
        let root = self.show(buildings, b"great_projects_window", !rows.is_empty())?;
        if root == 0 {
            return Ok(());
        }
        let templates = vec![b"great_project_entry".as_slice(); rows.len()];
        self.smooth(root, b"great_projects_list", &mut host.projects, &templates)?;
        for (&entry, row) in host.projects.iter().zip(rows) {
            let window = self.w.m.ptr(entry + PROJECT_ROOT)?;
            self.label(window, c"name_label", row.name.as_bytes())?;
            if let Some(action) = row.choice {
                self.choice(window, c"build_upgrade_button", action, false)?
            }
        }
        Ok(())
    }
}
