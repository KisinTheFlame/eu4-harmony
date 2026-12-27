use super::*;
use eu4_harmony_core_native::{game_heap, objects::list};
use panels::widgets::FrameTarget;

mod buildings;
static TOGGLE_SPRITE: CheckedCall<2> = CheckedCall::direct(0x124e6f1, "e8 da ef 2d 00", "Set the artwork on a building toggle");
const PROJECT_LIST: usize = 0x1a0;
const PROJECT_FIRST: usize = 0xe0;
const PROJECT_ROOT: usize = 0x60;
const HIDE_ROW_WINDOW: usize = 0x1f0;
const ALLOW_ROW_WINDOW: usize = 0x1f8;
pub(super) const OVERLAY_POS_SLOT: usize = 0x260;
pub(super) const POS_READ_SLOT: usize = 0x20;
static NEW: CheckedCall<3> = CheckedCall::direct(0x1398cd0, "e8 0b 9e 1e 00", "great project row window");

pub(super) fn points() -> Vec<Point> {
    vec![
        TOGGLE_SPRITE.point(),
        NEW.point(),
        Point::keep(0x13bcc53, "48 8b 4e 38 48 83 c1 08 48 8b 01 49 8b d5 ff 90 18 01 00 00", "Assign province tooltip group to edicts listbox")
            .uses(&[GuiListBox::ELEMENT, eu4_harmony_core_native::objects::gui::window_gui::SET_TOOLTIP_GROUP]),
        Point::keep(
            0x124e976,
            "48 8b 07 48 8b 98 60 02 00 00 48 8b 06 48 8b ce ff 90 60 02 00 00 48 8b 08 4c 8b 41 20",
            "Copy building toggle position to overlay subwindow",
        )
        .uses(&[OVERLAY_POS_SLOT, POS_READ_SLOT]),
        Point::keep(0x138e105, "48 8b b9 a0 01 00 00", "find great project list").uses(&[PROJECT_LIST]),
        Point::keep(0x139b59a, "48 8b 78 20", "attach great project row").uses(&[GuiListBox::ADD]),
        Point::keep(0x139b575, "ff 90 b8 00 00 00", "clear great project rows").uses(&[GuiListBox::CLEAR]),
        Point::keep(0x139b5e5, "48 8b 81 e0 00 00 00", "first great project node").uses(&[PROJECT_FIRST]),
        Point::keep(0x13993ef, "48 8b 4e 60", "great project row root").uses(&[PROJECT_ROOT]),
        Point::keep(0x1399b2f, "4c 8b 80 a8 00 00 00", "Great project completion percent").uses(&[SET_PROGRESS]),
        Point::keep(0x1399c58, "ff 90 f0 01 00 00", "Keep a project subwindow hidden during scrolling").uses(&[HIDE_ROW_WINDOW]),
        Point::keep(0x1399b06, "ff 90 f8 01 00 00", "Allow a project subwindow to appear").uses(&[ALLOW_ROW_WINDOW]),
        Point::keep(0x1399e3e, "48 83 c1 30", "Great project tier window element").uses(&[GuiWindow::GUI]),
        Point::keep(0x1399e2c, "ff 90 80 00 00 00", "Great project tier state").uses(&[GuiElement::ENABLE]),
        Point::keep(0x139a0ee, "4c 8b 90 80 00 00 00", "Great project picture state").uses(&[GuiElement::ENABLE]),
        Point::keep(0x138a160, "b2 01 ff 90 68 01 00 00", "reset plot left-click state").uses(&[eu4_harmony_core_native::objects::GuiButton::SET_LEFT_CLICK]),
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
        use eu4_harmony_core_world::domain::provinces::ShieldKind;
        let templates = self
            .page
            .shields
            .iter()
            .map(|s| match s.kind {
                ShieldKind::Core => b"CoreShieldItem".as_slice(),
                ShieldKind::TerritorialCore => b"TerritorialCoreShieldItem",
                ShieldKind::Claim => b"ClaimShieldItem",
                ShieldKind::PermanentClaim => b"PermanentClaimShieldItem",
            })
            .collect::<Vec<_>>();
        let mut highlights = BTreeMap::new();
        for (at, shield) in self.overlap(host, root, c"cores_box", &templates)?.into_iter().zip(&self.page.shields) {
            let tag = shield.tag;
            let tip = &shield.tip;
            let action = if shield.active { ShieldAction::Diplomacy } else { ShieldAction::Inactive };
            self.project_shield(at, c"CoreShieldButton", tag, action)?;
            if let Some(b) = self.w.button(at, c"CoreShieldButton")? {
                let hit = DisplayedObjectId::from_addr(b.0);
                self.tips.insert(hit, HoverContent::new(tip.main.clone(), tip.delayed.clone()));
                highlights.insert(hit, crate::drawing::tooltip::ShieldHighlight { tag, show_cores: true });
            }
        }
        crate::drawing::tooltip::bind_shields(self.lease.sequence(), host.live.root, highlights);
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
        for (field, label_name, box_name, template, icon) in [
            (Aggression, c"aggressiveness_label", c"aggressiveness_box", b"aggressiveness_window".as_slice(), c"aggressiveness_icon"),
            (Ferocity, c"ferocity_label", c"ferocity_box", b"ferocity_window", c"ferocity_icon"),
        ] {
            if root != 0 {
                if let Some(label) = self.w.label(root, label_name)? {
                    self.button_tip(label.0, field);
                }
            }
            let count = std::str::from_utf8(value(self.page, field)).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or_default().min(10);
            for at in self.overlap(host, root, box_name, &vec![template; count])? {
                self.icon(at, icon, true, None)?;
                self.icon_tip(at, icon, field)?;
            }
            if root != 0 {
                let box_at = self.w.overlapping_box(root, box_name)?;
                if box_at != 0 {
                    self.w.visible(box_at, true)?;
                }
            }
        }
        Ok(())
    }
    pub(super) fn details(&mut self, host: &mut Host, state: usize, buildings: usize, institutions: usize) -> Result<()> {
        let detail = self.page.query.detail;
        if !detail.has_buildings() {
            host.plots.retire(self.w, host.live.root.addr())?;
            host.building_art.clear();
            host.local.building_list = false;
            let root = self.child(host.live.root.addr(), b"buildings_window")?;
            self.show(root, b"select_building", false)?;
            self.show(root, b"select_building_large", false)?;
        }
        if !detail.has_edicts() {
            host.retire_edicts_window(self.w.m)?;
        }
        if detail.has_state() {
            self.state_panel(host, state)?;
        }
        if detail.has_edicts() {
            self.edicts_window(host)?;
        }
        if detail.has_buildings() {
            self.buildings(host, buildings)?;
        }
        if detail.has_institutions() {
            self.institutions_panel(host, institutions)?;
        }
        Ok(())
    }
    fn state_panel(&mut self, host: &mut Host, state: usize) -> Result<()> {
        self.state_controls(host, state)?;
        for (name, col) in [
            (c"sort_state_core", 0),
            (c"sort_state_province_name", 1),
            (c"sort_state_shield", 2),
            (c"sort_state_development", 3),
            (c"sort_state_religion", 4),
            (c"sort_state_province_culture", 5),
            (c"sort_state_unrest", 6),
            (c"sort_state_fort", 7),
            (c"sort_state_devastation", 8),
        ] {
            self.local(state, name, Local::SortState(col))?;
        }
        if state != 0 {
            if let Some(button) = self.w.button(state, c"core_all")? {
                let id = DisplayedObjectId::from_addr(button.0);
                let commands =
                    self.page.choices.iter().filter(|c| matches!(c.action, Action::StateCore(_))).filter_map(|c| c.command.clone()).collect::<Vec<_>>();
                let enabled = !commands.is_empty() && commands.len() <= panels::MAX_ORDERED_INPUTS;
                self.w.enabled(button, enabled)?;
                if enabled {
                    self.wanted.insert(id, Intent::StateCores(commands));
                } else {
                    self.wanted.insert(id, Intent::Disabled);
                }
            }
        }
        let mut members = self.page.state_provinces.iter().collect::<Vec<_>>();
        let state_sort = host.local.state_sort;
        members.sort_by(|a, b| {
            let cmp = match state_sort.column {
                0 => a.has_actor_core.cmp(&b.has_actor_core),
                2 => a.owner_name.as_bytes().cmp(b.owner_name.as_bytes()).then_with(|| a.owner.0.cmp(&b.owner.0)),
                3 => a.development_raw.cmp(&b.development_raw),
                4 => a.religion_name.as_bytes().cmp(b.religion_name.as_bytes()).then_with(|| a.religion_frame.cmp(&b.religion_frame)),
                5 => a.culture.as_bytes().cmp(b.culture.as_bytes()),
                6 => a.unrest_raw.cmp(&b.unrest_raw),
                7 => a.fort_level_raw.cmp(&b.fort_level_raw),
                8 => a.devastation_raw.cmp(&b.devastation_raw),
                _ => a.name.as_bytes().cmp(b.name.as_bytes()),
            }
            .then_with(|| a.name.as_bytes().cmp(b.name.as_bytes()))
            .then_with(|| a.id.get().cmp(&b.id.get()));
            if state_sort.reversed() {
                cmp.reverse()
            } else {
                cmp
            }
        });
        let keys = members.iter().map(|r| u64::from(r.id.get())).collect::<Vec<_>>();
        for (at, row) in self.list(host, state, b"provinces_listbox", b"state_province_entry", &keys)?.into_iter().zip(members) {
            self.label(at, c"name", row.name.as_bytes())?;
            self.local(at, c"name_overlay", Local::SelectProvince(row.id))?;
            self.diplomatic_shield(at, c"owner", row.owner)?;
            if !row.owner_tip.is_empty() {
                if let Some(b) = self.w.button(at, c"owner")? {
                    self.tips.tip(b.0, &row.owner_tip);
                }
            }
            self.icon(at, c"core_status", row.has_actor_core, None)?;
            if row.has_actor_core && !row.core_tip.is_empty() {
                if let Some(icon) = self.w.icon(at, c"core_status")? {
                    self.tips.tip(icon.0, &row.core_tip);
                }
            }
            self.icon(at, c"trade_company_icon", row.in_trade_company, None)?;
            if row.in_trade_company && !row.trade_company_tip.is_empty() {
                if let Some(icon) = self.w.icon(at, c"trade_company_icon")? {
                    self.tips.tip(icon.0, &row.trade_company_tip);
                }
            }
            self.label(at, c"development", row.development.as_bytes())?;
            if let Some(label) = self.w.label(at, c"development")? {
                self.tips.tip(label.0, &row.development_tip);
            }
            self.icon(at, c"religion", row.religion_frame > 0, Some(row.religion_frame))?;
            if row.religion_frame > 0 && !row.religion_tip.is_empty() {
                if let Some(icon) = self.w.icon(at, c"religion")? {
                    self.tips.tip(icon.0, &row.religion_tip);
                }
            }
            self.label(at, c"culture", row.culture.as_bytes())?;
            if let Some(label) = self.w.label(at, c"culture")? {
                self.tips.tip(label.0, &row.culture_tip);
            }
            self.label(at, c"sp_unrest", row.unrest.as_bytes())?;
            if let Some(label) = self.w.label(at, c"sp_unrest")? {
                self.tips.tip(label.0, &row.unrest_tip);
            }
            self.label(at, c"fort_level", row.fort_level.as_bytes())?;
            if let Some(label) = self.w.label(at, c"fort_level")? {
                self.tips.tip(label.0, &row.fort_tip);
            }
            self.label(at, c"sp_devastation", row.devastation.as_bytes())?;
            if let Some(label) = self.w.label(at, c"sp_devastation")? {
                self.tips.tip(label.0, &row.devastation_tip);
            }
        }
        Ok(())
    }
    fn edicts_window(&mut self, host: &mut Host) -> Result<()> {
        use eu4_harmony_core_native::objects::gui::window_gui;
        let m = self.w.m;
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let reuse =
            host.edicts_window.as_ref().is_some_and(|(win, _)| *win != 0 && m.ptr(*win) == Ok(m.at(classes::WINDOW)) && m.u8(*win + GuiWindow::DEAD) == Ok(0));
        if !reuse {
            host.retire_edicts_window(m)?;
            let win = game_string::with_string(m, b"edicts_window", |name| {
                self.w.check()?;
                m.call(m.vslot(manager.addr(), GuiManager::CREATE_WINDOW)?, &[manager.addr(), name])
            })?;
            if win == 0 || m.ptr(win)? != m.at(classes::WINDOW) {
                if win != 0 {
                    if let Ok(kill) = m.vslot(win, GuiWindow::KILL) {
                        let _ = m.call(kill, &[win]);
                    }
                }
                return Err("missing edicts window template".into());
            }
            let list_at = self.w.listbox(win, b"edicts_listbox")?;
            if list_at == 0 || m.ptr(list_at)? != m.at(classes::LIST_BOX) {
                let _ = m.call(m.vslot(win, GuiWindow::KILL)?, &[win]);
                return Err("missing edicts listbox".into());
            }
            let list_elem = list_at + GuiListBox::ELEMENT;
            let gui = win + GuiWindow::GUI;
            game_string::with_string(m, b"province_view", |s| {
                self.w.set(list_elem, window_gui::SET_TOOLTIP_GROUP, &[list_elem, s])?;
                self.w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, s])
            })?;
            host.edicts_window = Some((win, ManagedList::new(GuiListBox::from_addr(list_at).unwrap())));
        }
        let Some((win, _)) = host.edicts_window.as_ref() else { return Ok(()) };
        let win = *win;
        if let Some(prov_root) = GuiWindow::from_addr(host.live.root.addr()) {
            let [x, y] = prov_root.position().read_array(m)?;
            let packed = x as u32 as usize | ((y as u32 as usize) << 32);
            self.w.set(win, GuiWindow::SET_POSITION, &[win, packed])?;
        }
        if m.u8(win + GuiWindow::OPEN)? == 0 {
            let gui = win + GuiWindow::GUI;
            self.w.set(gui, window_gui::SHOW, &[gui])?;
        }
        self.windows.push(HostWindowId::from_addr(win));
        self.local(win, c"close_edicts_button", Local::Edicts)?;
        self.values(win, &[(c"edicts_list_title", EdictsTitle)])?;
        let keys = self.page.edicts.iter().map(|r| r.identity).collect::<Vec<_>>();
        let rows: Vec<usize> = {
            let (_, list) = host.edicts_window.as_mut().unwrap();
            list.update_with_template(
                self.w,
                manager,
                &keys,
                |_| b"state_edict_entry",
                |_, row_root| {
                    let gui = row_root + GuiWindow::GUI;
                    game_string::with_string(m, b"province_view", |s| self.w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, s]))
                },
            )?
            .iter()
            .map(|r| r.root.addr())
            .collect()
        };
        for (at, row) in rows.into_iter().zip(&self.page.edicts) {
            self.label(at, c"edicts_eff", row.effect.as_bytes())?;
            if let Some(eff) = self.w.label(at, c"edicts_eff")? {
                self.tips.tip(eff.0, &row.tip);
            }
            if let Some(icon) = self.w.icon(at, c"edict_icon")? {
                self.apply_modifier_icon(host, icon.0, &row.icon)?;
                self.w.scripted(icon.0, true)?;
                self.tips.tip(icon.0, &row.tip);
            }
            self.choice(at, c"select_edicts_button", row.action, false)?;
            if let Some(b) = self.w.button(at, c"select_edicts_button")? {
                game_string::with_string(m, row.caption.as_bytes(), |s| self.w.set(b.0, ROW_CAPTION, &[b.0, s, 0]))?;
                self.wanted.entry(DisplayedObjectId::from_addr(b.0)).or_insert(Intent::Disabled);
            }
        }
        Ok(())
    }
    fn institutions_panel(&mut self, host: &mut Host, institutions: usize) -> Result<()> {
        if institutions == 0 {
            return Ok(());
        }
        self.values(institutions, &[(c"growth_mod", GrowthModifier)])?;
        if let Some(all_present) = self.w.label(institutions, c"all_present")? {
            self.w.visible(all_present.0, self.page.institutions.is_empty())?;
        }
        let keys = self.page.institutions.iter().map(|r| u64::from(r.index)).collect::<Vec<_>>();
        for (at, row) in self.list(host, institutions, b"institutions", b"province_institution_entry", &keys)?.into_iter().zip(&self.page.institutions) {
            self.label(at, c"name", row.name.as_bytes())?;
            if let Some(label) = self.w.label(at, c"name")? {
                self.tips.tip(label.0, &row.name_tip);
            }
            self.label(at, c"progress_label", row.status.as_bytes())?;
            if let Some(label) = self.w.label(at, c"progress_label")? {
                self.tips.tip(label.0, &row.progress_tip);
            }
            if let Some(label) = self.w.label(at, c"growth_per_month")? {
                if let Some(growth) = &row.monthly_growth {
                    self.w.visible(label.0, true)?;
                    if self.w.m.ptr(label.0)? == self.w.m.at(classes::TEXT_BOX) {
                        self.w.text(label, growth.as_bytes())?;
                    }
                    self.tips.tip(label.0, &row.growth_tip);
                } else {
                    self.w.visible(label.0, false)?;
                }
            }
            if let Some(strip) = self.w.icon(at, c"progress")? {
                self.w.visible(strip.0, row.appeared)?;
                if row.appeared {
                    let bar_sprite = if row.embraced { b"GFX_province_institution_progress_embraced".as_slice() } else { b"GFX_province_institution_progress" };
                    self.sprite(strip.0, bar_sprite)?;
                    self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(row.progress)])?;
                    self.tips.tip(strip.0, &row.progress_tip);
                }
            }
            if let Some(frame) = self.w.icon(at, c"power_progress_frame")? {
                self.tips.tip(frame.0, &row.progress_tip);
            }
            if let Some(icon) = self.w.icon(at, c"icon")? {
                self.sprite(icon.0, row.sprite.as_bytes())?;
                self.w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.appeared)])?;
                self.tips.tip(icon.0, &row.name_tip);
            }
            if let Some(highlight) = self.w.icon(at, c"highlight")? {
                self.w.visible(highlight.0, false)?;
            }
        }
        Ok(())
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
                StateView::Banners => b"banners_state_view".as_slice(),
                StateView::Cawa => b"cawa_state_view",
                StateView::Janissaries => b"janissaries_state_view",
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
                StateView::Banners => {
                    self.choice(window, c"raise_banners_button", Action::RaiseBanners, false)?;
                    self.values(window, &[(c"banner_number", BannerCount)])?;
                    self.icon_tip(window, c"manchu_banner", BannerCount)?;
                }
                StateView::Cawa => {
                    self.choice(window, c"raise_cawa_button", Action::RaiseCawa, false)?;
                    self.values(window, &[(c"cawa_number", CawaCount)])?;
                    self.icon_tip(window, c"cawa_icon", CawaCount)?;
                }
                StateView::Janissaries => self.choice(window, c"create_janissaries_button", Action::CreateJanissaries, false)?,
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
    fn project_subwindow(&self, row: usize, name: &[u8], show: bool) -> Result<usize> {
        let window = self.child(row, name)?;
        if window != 0 {
            // The list shows every child when the row enters its viewport.
            // Preserve the same visibility flag as the native progress window.
            let element = window + GuiWindow::GUI;
            self.w.set(element, if show { ALLOW_ROW_WINDOW } else { HIDE_ROW_WINDOW }, &[element])?;
            if show && self.w.m.u8(row + GuiWindow::OPEN)? != 0 {
                self.w.window(window, true)?;
            }
        }
        Ok(window)
    }
    fn projects(&mut self, host: &mut Host, buildings: usize, scene: usize) -> Result<()> {
        let rows = &self.page.projects;
        let root = self.show(buildings, b"great_projects_window", !rows.is_empty())?;
        if root == 0 {
            return Ok(());
        }
        let templates = vec![b"great_project_entry".as_slice(); rows.len()];
        self.smooth(root, b"great_projects_list", &mut host.projects, &templates)?;
        for (&entry, row) in host.projects.iter().zip(rows) {
            let window = self.w.m.ptr(entry + PROJECT_ROOT)?;
            if window == 0 {
                continue;
            }
            self.label(window, c"name_label", row.name.as_bytes())?;
            if let Some(pic) = self.w.icon(window, c"great_project_pic")? {
                let found = self.has_sprite(scene, row.sprite.as_bytes())?;
                self.w.row_scripted(window, pic.0, found)?;
                if found {
                    self.sprite(pic.0, row.sprite.as_bytes())?;
                    self.w.set(pic.0, GuiElement::ENABLE, &[pic.0, usize::from(row.present)])?;
                    self.tips.tip(pic.0, &row.picture);
                }
            }
            for (level, name) in [b"tier_0_icon", b"tier_1_icon", b"tier_2_icon", b"tier_3_icon"].into_iter().enumerate() {
                let tier = self.project_subwindow(window, name, row.tier.is_some())?;
                if tier != 0 {
                    let element = tier + GuiWindow::GUI;
                    let reached = row.tier.is_some_and(|current| usize::from(current) >= level);
                    self.w.set(element, GuiElement::ENABLE, &[element, usize::from(reached)])?;
                    self.tips.tip(element, &row.tiers[level]);
                    if let Some(bg) = self.w.icon(tier, c"bg")? {
                        self.tips.tip(bg.0, &row.tiers[level]);
                    }
                }
            }
            for (name, operation) in [
                (c"build_upgrade_button", row.build),
                (c"move_button", row.relocate),
                (c"use_money_to_boost_button", row.money),
                (c"use_manpower_to_boost_button", row.manpower),
            ] {
                if let Some(button) = self.w.button(window, name)? {
                    self.w.row_scripted(window, button.0, operation.is_some())?;
                    if let Some(action) = operation {
                        self.choice(window, name, action, false)?;
                    } else {
                        self.w.enabled(button, false)?;
                    }
                }
            }
            let bar = self.project_subwindow(window, b"progress_bar_window", row.progress.is_some())?;
            if bar != 0 {
                if let Some(strip) = self.w.icon(bar, c"great_project_progress")? {
                    let percent = row.progress.as_ref().map_or(0, |p| usize::from(p.percent));
                    self.w.set(strip.0, SET_PROGRESS, &[strip.0, percent])?;
                    if let Some(progress) = &row.progress {
                        self.tips.tip(strip.0, &progress.tip);
                    }
                }
                if let Some(progress) = &row.progress {
                    self.choice(bar, c"great_project_cancel", progress.action, false)?;
                } else if let Some(cancel) = self.w.button(bar, c"great_project_cancel")? {
                    self.w.enabled(cancel, false)?;
                }
            }
        }
        Ok(())
    }
}
