use super::geography::sprite_if_changed;
use super::*;

mod buildings;
const BUILDINGS_VIEW: usize = 0x2160;
const BUILDINGS_WINDOW: usize = 0x18;
const CLOSE_POS_DEFAULT: usize = 0x64;
const CLOSE_POS_NATIVES: usize = 0x6c;
const BUTTON_GRAPHIC: usize = 0x2c0;
const SET_GRAPHIC_POS: usize = 0x168;
const PARENT_GRAPHICS: usize = 0x138;
const SET_PARENT_GRAPHICS: usize = 0xe8;
static TOGGLE_SPRITE: CheckedCall<2> = CheckedCall::direct(0x124e6f1, "e8 da ef 2d 00", "Set the artwork on a building toggle");
const PROJECT_LIST: usize = 0x1a0;
const PROJECT_FIRST: usize = 0xe0;
const PROJECT_ROOT: usize = 0x60;
const HIDE_ROW_WINDOW: usize = 0x1f0;
const ALLOW_ROW_WINDOW: usize = 0x1f8;
const ICON_TRANSPARENT: usize = 0x1e2;
pub(super) const OVERLAY_POS_SLOT: usize = 0x260;
pub(super) const POS_READ_SLOT: usize = 0x20;
static NEW: CheckedCall<3> = CheckedCall::direct(0x1398cd0, "e8 0b 9e 1e 00", "great project row window");

pub(super) fn points() -> Vec<Point> {
    vec![
        TOGGLE_SPRITE.point(),
        Point::keep(0x1346215, "48 8d 8b 60 21 00 00 e8 2f 79 04 00", "Inline province buildings sub-controller").uses(&[BUILDINGS_VIEW]),
        Point::keep(0x13908bb, "4c 39 61 18", "Buildings window in sub-controller").uses(&[BUILDINGS_WINDOW]),
        Point::keep(
            0x1391eb0,
            "48 8b 10 48 8b c8 ff 92 c0 02 00 00 48 8b 08 4c 8b 81 68 01 00 00 48 8b c8 80 bd 80 00 00 00 00 74 24 49 8d 56 6c 41 ff d0",
            "Position building_close_button for native buildings",
        )
        .uses(&[BUTTON_GRAPHIC, SET_GRAPHIC_POS, CLOSE_POS_NATIVES]),
        Point::keep(0x1391ef6, "49 8d 56 64 41 ff d0", "Restore default building_close_button position").uses(&[CLOSE_POS_DEFAULT]),
        NEW.point(),
        Point::keep(
            0x13bcba0,
            "48 8b 47 30 48 8b 98 e8 00 00 00 48 8b 4e 08 48 8b 01 ff 90 38 01 00 00 48 8b d0 48 8d 4f 30 ff d3",
            "Attach edicts window to province view graphics",
        )
        .uses(&[GuiWindow::GUI, SET_PARENT_GRAPHICS, PARENT_GRAPHICS]),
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
        Point::keep(0x1157b06, "44 88 b8 e2 01 00 00", "clear holy order icon click-through in read-only mode").uses(&[ICON_TRANSPARENT]),
    ]
}
impl Pass<'_, '_> {
    pub(super) fn cores(&mut self, root: usize) -> Result<()> {
        use eu4_harmony_core_domain::provinces::ShieldKind;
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
        self.overlap(root, c"cores_box", &templates, |pass, at, i| {
            let shield = &pass.page.shields[i];
            let tag = shield.tag;
            let tip = &shield.tip;
            let action = if shield.active { ShieldAction::Diplomacy } else { ShieldAction::Inactive };
            pass.project_shield(at, c"CoreShieldButton", tag, action)?;
            if let Some(b) = pass.w.button(at, c"CoreShieldButton")? {
                let hit = DisplayedObjectId::from_addr(b.0);
                pass.scope.element_tip(hit, tip);
                highlights.insert(hit, crate::ShieldHighlight { tag, show_cores: true });
            }

            Ok(())
        })?;
        crate::host().bind_shields(self.sequence, self.live.root, highlights);
        Ok(())
    }
    pub(super) fn natives(&mut self, root: usize) -> Result<()> {
        for (field, label_name, box_name, template, icon) in [
            (Aggression, c"aggressiveness_label", c"aggressiveness_box", b"aggressiveness_window".as_slice(), c"aggressiveness_icon"),
            (Ferocity, c"ferocity_label", c"ferocity_box", b"ferocity_window", c"ferocity_icon"),
        ] {
            if root != 0 {
                self.label_explanation(root, label_name, field)?;
            }
            let count = std::str::from_utf8(value(self.page, field)).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or_default().min(10);
            self.overlap(root, box_name, &vec![template; count], |pass, at, _| {
                pass.icon(at, icon, true, None)?;
                pass.icon_tip(at, icon, field)?;

                Ok(())
            })?;
            if root != 0 {
                let box_at = self.w.overlapping_box(root, box_name)?;
                if box_at != 0 {
                    self.w.visible(box_at, true)?;
                }
            }
        }
        Ok(())
    }
    pub(super) fn details(&mut self, host: &mut Display, state: usize, buildings: usize, institutions: usize) -> Result<()> {
        let detail = self.page.query.detail;
        if !detail.has_buildings() {
            host.plots.retire(self.w, self.live.root.addr())?;
            host.building_art.clear();
            host.local.building_list = false;
            let root = self.child(self.live.root.addr(), b"buildings_window")?;
            self.show(root, b"select_building", false)?;
            self.show(root, b"select_building_large", false)?;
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
            self.institutions_panel(institutions)?;
        }
        Ok(())
    }
    fn state_panel(&mut self, host: &mut Display, state: usize) -> Result<()> {
        self.state_controls(state)?;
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
        if state == 0 {
            return Ok(());
        }
        let commands = self.page.choices.iter().filter(|c| matches!(c.action, Action::StateCore(_))).filter_map(|c| c.command.clone()).collect::<Vec<_>>();
        let enabled = !commands.is_empty() && commands.len() <= panels::MAX_ORDERED_INPUTS;
        let intent = if enabled { Intent::StateCores(commands, self.page.state_cores_confirm.clone()) } else { Intent::Disabled };
        self.at(state).button(ButtonNode::new(c"core_all", Click::Action { enabled, intent }, TipSpec::Empty))?;
        let mut members = self.page.state_provinces.iter().collect::<Vec<_>>();
        let order = host.local.state_sort.order();
        members.sort_by(|a, b| {
            order.compare(a, b, |column, a, b| {
                match column {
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
                .then_with(|| a.id.get().cmp(&b.id.get()))
            })
        });
        self.rows(
            state,
            ListSpec::list(b"provinces_listbox"),
            members.iter().map(|r| RowSpec::new(r.id.get() as usize, b"state_province_entry")),
            |pass, at, i| {
                let row = members[i];
                pass.scope.label(c"name", &row.name)?;
                pass.local(at, c"name_overlay", Local::SelectProvince(row.id))?;
                pass.diplomatic_shield(at, c"owner", row.owner)?;
                pass.scope.button(ButtonNode::new(c"owner", Click::Inactive, &row.owner_tip))?;
                for (name, show, frame, tip) in [
                    (c"core_status", row.has_actor_core, None, &row.core_tip),
                    (c"trade_company_icon", row.in_trade_company, None, &row.trade_company_tip),
                    (c"religion", row.religion_frame > 0, Some(row.religion_frame), &row.religion_tip),
                ] {
                    pass.scope.image(IconNode::new(name, show.then_some(tip)).show(Visibility::Scripted(show)).frame(frame.filter(|_| show)))?;
                }
                pass.scope.label_tip(c"development", &row.development, &row.development_tip)?;
                pass.scope.label_tip(c"culture", &row.culture, &row.culture_tip)?;
                pass.scope.label_tip(c"sp_unrest", &row.unrest, &row.unrest_tip)?;
                pass.scope.label_tip(c"fort_level", &row.fort_level, &row.fort_tip)?;
                pass.scope.label_tip(c"sp_devastation", &row.devastation, &row.devastation_tip)
            },
        )
    }
    fn edicts_window(&mut self, host: &mut Display) -> Result<()> {
        use eu4_harmony_core_native::objects::gui::window_gui;
        let m = self.w.m;
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        if host.edicts_window.is_none() {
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
            host.edicts_window =
                Some(EdictsWindow { window: GuiWindow::from_addr(win).unwrap(), list: GuiListBox::from_addr(list_at).unwrap(), parent_root: 0 });
        }
        let prov_root = self.live.root.addr();
        let edicts = host.edicts_window.as_mut().unwrap();
        let win = edicts.window.addr();
        if prov_root != 0 && edicts.parent_root != prov_root {
            let parent = self.w.call(prov_root, PARENT_GRAPHICS, &[prov_root])?;
            if parent != 0 {
                let gui = win + GuiWindow::GUI;
                self.w.set(gui, SET_PARENT_GRAPHICS, &[gui, parent])?;
                edicts.parent_root = prov_root;
            }
        }

        if m.u8(win + GuiWindow::OPEN)? == 0 {
            let gui = win + GuiWindow::GUI;
            self.w.set(gui, window_gui::SHOW, &[gui])?;
        }
        self.outputs.windows.push(HostWindowId::from_addr(win));
        self.local(win, c"close_edicts_button", Local::Edicts)?;
        self.values(win, &[(c"edicts_list_title", EdictsTitle)])?;
        let page = self.page;
        let w = self.w;
        let outputs = &mut *self.outputs;
        self.scope.at_window(GuiWindow::from_addr(win).unwrap()).initialized_list(
            ListSpec::list(b"edicts_listbox"),
            page.edicts.iter().map(|r| RowSpec::new(r.identity as usize, b"state_edict_entry")),
            |w, _, window| {
                let gui = window.addr() + GuiWindow::GUI;
                game_string::with_string(m, b"province_view", |s| w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, s]))
            },
            |scope, i| {
                let row = &page.edicts[i];
                scope.label_tip(c"edicts_eff", &row.effect, &row.tip)?;
                scope.paint(IconNode::new(c"edict_icon", &row.tip).show(Visibility::Scripted(true)), |_, icon| {
                    outputs.apply_modifier_icon(w, host, icon.0, &row.icon)
                })?;
                scope.paint_button(choice_node(page, c"select_edicts_button", row.action)?.or_disabled(Intent::Disabled), |w, b| {
                    caption(w, b.0, row.caption.as_bytes())
                })?;
                Ok(())
            },
        )
    }
    fn institutions_panel(&mut self, institutions: usize) -> Result<()> {
        if institutions == 0 {
            return Ok(());
        }
        self.values(institutions, &[(c"growth_mod", GrowthModifier)])?;
        let rows = &self.page.institutions;
        self.at(institutions).field(LabelNode::new(c"all_present", None, TipSpec::Empty).show(Visibility::Element(rows.is_empty())))?;
        self.rows(
            institutions,
            ListSpec::list(b"institutions"),
            rows.iter().map(|r| RowSpec::new(r.index as usize, b"province_institution_entry")),
            |pass, _, i| {
                let row = &rows[i];
                let scope = &mut pass.scope;
                scope.label_tip(c"name", &row.name, &row.name_tip)?;
                scope.label_tip(c"progress_label", &row.status, &row.progress_tip)?;
                scope.optional_label(c"growth_per_month", row.monthly_growth.as_ref(), &row.growth_tip)?;
                let sprite = if row.embraced { b"GFX_province_institution_progress_embraced".as_slice() } else { b"GFX_province_institution_progress" };
                scope.image(IconNode::new(c"progress", row.appeared.then_some(&row.progress_tip)).show(Visibility::Element(row.appeared)))?;
                if row.appeared {
                    if let Some(strip) = pass.w.icon(scope.window().addr(), c"progress")? {
                        sprite_if_changed(pass.w, strip.0, sprite)?;
                    }
                    scope.image(IconNode::new(c"progress", TipSpec::Empty).progress(Some(i32::from(row.progress))))?;
                }
                scope.image(IconNode::new(c"power_progress_frame", &row.progress_tip))?;
                scope.paint(IconNode::new(c"icon", &row.name_tip), |w, icon| {
                    sprite_if_changed(w, icon.0, row.sprite.as_bytes())?;
                    w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.appeared)])
                })?;
                scope.image(IconNode::new(c"highlight", TipSpec::Empty).show(Visibility::Element(false)))?;
                Ok(())
            },
        )
    }
    fn state_controls(&mut self, root: usize) -> Result<()> {
        use eu4_harmony_core_domain::provinces::StateView;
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
        self.rows(root, ListSpec::native_smooth(b"stateviews_listbox"), templates.iter().enumerate().map(|(i, t)| RowSpec::new(i, t)), |pass, window, i| {
            let view = &pass.page.state_views[i];
            match view {
                StateView::Banners => {
                    pass.choice(window, c"raise_banners_button", Action::RaiseBanners)?;
                    pass.values(window, &[(c"banner_number", BannerCount)])?;
                    pass.icon_tip(window, c"manchu_banner", BannerCount)?;
                }
                StateView::Cawa => {
                    pass.choice(window, c"raise_cawa_button", Action::RaiseCawa)?;
                    pass.values(window, &[(c"cawa_number", CawaCount)])?;
                    pass.icon_tip(window, c"cawa_icon", CawaCount)?;
                }
                StateView::Janissaries => pass.choice(window, c"create_janissaries_button", Action::CreateJanissaries)?,
                StateView::HolyOrders => {
                    let founder = pass.page.holy_order_founder.as_ref().map_or(&[][..], |t| t.as_bytes());
                    pass.at(window).field(LabelNode::new(c"founder", Some(founder), TipSpec::Empty).show(Visibility::Scripted(!founder.is_empty())))?;
                    let keys = pass.page.holy_orders.iter().map(|r| r.identity).collect::<Vec<_>>();
                    pass.list(window, b"holy_orders_list", b"holy_order_item", &keys, |pass, at, i| {
                        let row = &pass.page.holy_orders[i];
                        pass.scope.label(c"description", &row.description)?;
                        if row.selectable {
                            if let Some(action) = row.action {
                                let node = choice_node(pass.page, c"button", action)?.show(Visibility::Scripted(true));
                                pass.at(at).button(node)?;
                            }
                            let icon = IconNode::new(c"icon", TipSpec::Empty).show(Visibility::Element(true)).frame(Some(row.icon_frame));
                            pass.scope.paint(icon, |w, icon| {
                                sprite_if_changed(w, icon.0, row.sprite.as_bytes())?;
                                w.m.write(icon.0 + ICON_TRANSPARENT, &[1])
                            })?;
                        } else {
                            pass.at(at).button(
                                ButtonNode::new(c"button", Click::Bound(Intent::Disabled), TipSpec::Empty).show(Visibility::Scripted(false)).keep_receiver(),
                            )?;
                            let icon = IconNode::new(c"icon", row.icon_tip.as_ref()).show(Visibility::Element(true)).frame(Some(row.icon_frame));
                            pass.scope.paint(icon, |w, icon| {
                                sprite_if_changed(w, icon.0, row.sprite.as_bytes())?;
                                w.m.write(icon.0 + ICON_TRANSPARENT, &[0])
                            })?;
                        }
                        Ok(())
                    })?;
                }
                StateView::Pasha => {
                    let pasha = pass.page.choices.iter().find(|c| matches!(c.action, Action::Pasha(_))).map_or(Action::Pasha(false), |c| c.action);
                    pass.choice(window, c"add_pasha_button", pasha)?;
                }
                StateView::Metropolitan => pass.choice(window, c"consecrate_patriarch_button", Action::Metropolitan)?,
                StateView::Investments => pass.investments(window)?,
            }
            Ok(())
        })
    }
    fn investments(&mut self, root: usize) -> Result<()> {
        let groups = self.page.categories.chunks(2).collect::<Vec<_>>();
        self.rows(
            root,
            ListSpec::list(b"investment_category_pair_list"),
            groups.iter().map(|g| RowSpec::new(g[0].id as usize, b"investment_category_pair_item")),
            |pass, pair, i| {
                let groups = groups[i];
                pass.rows(
                    pair,
                    ListSpec::list(b"investment_category_list"),
                    groups.iter().map(|g| RowSpec::new(g.id as usize, b"investment_category_item")),
                    |pass, at, i| {
                        let group = &groups[i];
                        pass.scope.label(c"title", &group.label)?;
                        pass.rows(
                            at,
                            ListSpec::list(b"investment_list"),
                            group.items.iter().map(|item| RowSpec::new(item.index as usize, b"investment_item")),
                            |pass, row, i| {
                                let item = &group.items[i];
                                pass.choice(row, c"button", Action::Invest(item.index))?;
                                pass.scope.label(c"cost_text", &item.price)?;
                                pass.scope.image(IconNode::new(c"built_icon", TipSpec::Empty).show(Visibility::Element(item.made)))?;
                                Ok(())
                            },
                        )
                    },
                )
            },
        )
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
    fn projects(&mut self, buildings: usize, scene: usize) -> Result<()> {
        let rows = &self.page.projects;
        let root = self.show(buildings, b"great_projects_window", !rows.is_empty())?;
        if root == 0 {
            return Ok(());
        }
        self.rows(root, ListSpec::native_smooth(b"great_projects_list"), (0..rows.len()).map(|i| RowSpec::new(i, b"great_project_entry")), |pass, window, i| {
            let row = &rows[i];
            pass.label(window, c"name_label", row.name.as_bytes())?;
            if let Some(pic) = pass.w.icon(window, c"great_project_pic")? {
                let found = pass.has_sprite(scene, row.sprite.as_bytes())?;
                pass.w.row_scripted(window, pic.0, found)?;
                if found {
                    pass.sprite(pic.0, row.sprite.as_bytes())?;
                    pass.w.set(pic.0, GuiElement::ENABLE, &[pic.0, usize::from(row.present)])?;
                    pass.scope.element_tip(DisplayedObjectId::from_addr(pic.0), &row.picture);
                }
            }
            for (level, name) in [b"tier_0_icon", b"tier_1_icon", b"tier_2_icon", b"tier_3_icon"].into_iter().enumerate() {
                let tier = pass.project_subwindow(window, name, row.tier.is_some())?;
                if tier != 0 {
                    let element = tier + GuiWindow::GUI;
                    let reached = row.tier.is_some_and(|current| usize::from(current) >= level);
                    pass.w.set(element, GuiElement::ENABLE, &[element, usize::from(reached)])?;
                    pass.scope.element_tip(DisplayedObjectId::from_addr(element), &row.tiers[level]);
                    pass.at(tier).image(IconNode::new(c"bg", &row.tiers[level]))?;
                }
            }
            for (name, operation) in [
                (c"build_upgrade_button", row.build),
                (c"move_button", row.relocate),
                (c"use_money_to_boost_button", row.money),
                (c"use_manpower_to_boost_button", row.manpower),
            ] {
                let node = match operation {
                    Some(action) => choice_node(pass.page, name, action)?,
                    None => ButtonNode::new(name, Click::Inactive, TipSpec::Empty),
                };
                pass.scope.button(node.show(Visibility::RowScripted(operation.is_some())).hidden(HiddenEnablement::ForceDisabled))?;
            }
            let bar = pass.project_subwindow(window, b"progress_bar_window", row.progress.is_some())?;
            if bar != 0 {
                let progress = row.progress.as_ref();
                let percent = progress.map_or(0, |p| i32::from(p.percent));
                pass.at(bar).image(IconNode::new(c"great_project_progress", progress.map(|p| &p.tip)).progress(Some(percent)))?;
                let name = c"great_project_cancel";
                let node = match progress {
                    Some(p) => choice_node(pass.page, name, p.action)?,
                    None => ButtonNode::new(name, Click::Decorative { enabled: false }, TipSpec::Empty),
                };
                pass.at(bar).button(node)?;
            }
            Ok(())
        })
    }
}
