use super::*;
mod charts;
mod geography;
mod rows;
use super::Local;
use eu4_harmony_core_native::{
    containers,
    objects::{
        gui::{classes, overlapping},
        GuiEditBox, GuiListBox, GuiManager,
    },
};
use eu4_harmony_core_world::{domain::CheckedCall, economy::GameText};
use std::ffi::CStr;
use Field::*;

pub(in crate::drawing::panels) const SET_REBEL_FLAG: usize = 0x130;
pub(in crate::drawing::panels) const SHOW_REBEL_FLAG: usize = 0x300;
const SET_PROGRESS: usize = 0xa8;
const ROW_CAPTION: usize = 0x290;
const SET_EDITOR_TEXT: usize = 0x80;
static DRAW_NAME: CheckedCall<1> = CheckedCall::direct(0x134764c, "e8 5f d5 1e 00", "display province name");
static CARET: CheckedCall<1> = CheckedCall::direct(0x134765b, "e8 40 e2 1e 00", "update province name caret");
pub(super) fn points() -> Vec<Point> {
    let mut all = rows::points();
    all.extend(charts::points());
    all.extend(geography::points());
    all.extend([
        Point::keep(0x1370733, "4c 8b b9 a8 00 00 00", "set construction percent").uses(&[SET_PROGRESS]),
        Point::keep(0x1376a43, "ff 90 30 01 00 00", "rebel flag index").uses(&[SET_REBEL_FLAG]),
        Point::keep(0x1376a91, "ff 90 00 03 00 00", "reveal rebel flag").uses(&[SHOW_REBEL_FLAG]),
        DRAW_NAME.point(),
        CARET.point(),
        Point::keep(0x1347642, "41 ff 90 80 00 00 00", "set province edit text").uses(&[SET_EDITOR_TEXT]),
        Point::keep(0x13c9aac, "48 8b b1 90 02 00 00", "merchant order caption").uses(&[ROW_CAPTION]),
    ]);
    all
}
struct Pass<'a> {
    w: &'a WidgetPass<'a>,
    idler: usize,
    lease: &'a PublicationLease<'a>,
    page: &'a Page,
    wanted: BTreeMap<DisplayedObjectId, Intent>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
    windows: Vec<HostWindowId>,
}
pub(super) fn run(w: &WidgetPass, idler: usize, lease: &PublicationLease<'_>, host: &mut Host, page: &Page) -> Result<()> {
    let mut pass = Pass { w, idler, lease, page, wanted: BTreeMap::new(), tips: BTreeMap::new(), windows: vec![] };
    let root = host.live.root.addr();
    if matches!(page.query.view, View::Province | View::Colony) {
        pass.geography(host, root)?
    }
    match page.query.view {
        View::Province => pass.province(root, host)?,
        View::Colony => pass.colony(root, host)?,
        View::Siege => pass.siege(root)?,
        View::Trade => pass.trade(root, host)?,
    }
    if page.query.view != View::Province {
        pass.windows.push(host.live.root)
    }
    // A valid country takes precedence over province ROOT in the evaluator.
    let scope = ScriptedHostScope::province(page.actor, ScriptedProvince::some(page.province.get()));
    for id in &host.scripted {
        if !pass.windows.contains(id) {
            scripted::scripted_window_destroyed(*id)
        }
    }
    for &id in &pass.windows {
        w.check()?;
        if host.scope != Some(scope) || !host.scripted.contains(&id) {
            scripted::prepare_host_scope(w.m, id, scope);
        }
        scripted::reproject_host(w.m, id, lease);
    }
    host.scope = Some(scope);
    host.scripted = pass.windows;
    w.check()?;
    host.bind(page.actor, pass.wanted)?;
    if !tooltips::publish_host(host.live.root, lease.sequence(), pass.tips) {
        return Err("province tooltip capacity".into());
    }
    Ok(())
}
fn value(page: &Page, field: Field) -> &[u8] {
    page.values.iter().find(|(f, _)| *f == field).map_or(&[], |(_, t)| t.as_bytes())
}
impl Pass<'_> {
    fn child(&self, root: usize, name: &[u8]) -> Result<usize> {
        if root == 0 {
            return Ok(0);
        }
        let at = self.w.subwindow(root, name)?;
        Ok(if at != 0 && self.w.m.ptr(at)? == self.w.m.at(classes::WINDOW) { at } else { 0 })
    }
    fn show(&self, root: usize, name: &[u8], show: bool) -> Result<usize> {
        let at = self.child(root, name)?;
        self.w.window(at, show)?;
        Ok(if show { at } else { 0 })
    }
    fn show_root(&self, root: usize, name: &[u8], show: bool) -> Result<usize> {
        let at = self.child(root, name)?;
        if show {
            self.w.show_root(at)?;
        } else {
            self.w.hide_root(at)?;
        }
        Ok(if show { at } else { 0 })
    }
    fn label(&self, root: usize, name: &CStr, bytes: &[u8]) -> Result<()> {
        if root != 0 {
            if let Some(label) = self.w.label(root, name)? {
                if self.w.m.ptr(label.0)? == self.w.m.at(classes::TEXT_BOX) {
                    self.w.text(label, bytes)?
                }
            }
        }
        Ok(())
    }
    fn values(&mut self, root: usize, fields: &[(&CStr, Field)]) -> Result<()> {
        for &(name, field) in fields {
            self.label(root, name, value(self.page, field))?;
            if root != 0 && self.page.explanations.iter().any(|(f, _)| *f == field) {
                if let Some(label) = self.w.label(root, name)? {
                    self.button_tip(label.0, field);
                }
            }
        }
        Ok(())
    }
    fn shield(&self, root: usize, name: &CStr, tag: panels::Tag) -> Result<()> {
        if root != 0 {
            if let Some(b) = self.w.button(root, name)? {
                if !tag.valid() || !self.w.country_shield(self.idler, b, tag, false)? {
                    self.w.visible(b.0, false)?
                }
            }
        }
        Ok(())
    }
    fn local(&mut self, root: usize, name: &CStr, action: Local) -> Result<()> {
        if root != 0 {
            if let Some(b) = self.w.button(root, name)? {
                self.w.enabled(b, true)?;
                self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Local(action));
            }
        }
        Ok(())
    }
    fn choice(&mut self, root: usize, name: &CStr, action: Action, caption: bool) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        let Some(b) = self.w.button(root, name)? else { return Ok(()) };
        let id = DisplayedObjectId::from_addr(b.0);
        let choice = self.page.choices.iter().find(|c| c.action == action);
        self.w.enabled(b, choice.is_some_and(|c| c.command.is_some()))?;
        if let Some(c) = choice {
            if !c.tip.is_empty() || !c.delayed.is_empty() {
                self.tips.insert(id, HoverContent::new(c.tip.clone(), c.delayed.clone()));
                if caption && !c.tip.is_empty() {
                    let line = c.tip.as_bytes().split(|&b| b == b'\n').next().unwrap_or_default();
                    game_string::with_string(self.w.m, line, |s| self.w.set(b.0, ROW_CAPTION, &[b.0, s, 0]))?;
                }
            }
            if let Some(command) = &c.command {
                self.wanted.insert(id, Intent::Order(command.clone()));
            }
        }
        Ok(())
    }
    fn orders(&mut self, root: usize, items: &[(&CStr, Action)]) -> Result<()> {
        for &(name, action) in items {
            self.choice(root, name, action, false)?
        }
        Ok(())
    }
    fn progress(&mut self, root: usize, bar: Option<&ProgressBar>, military: bool) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        let (name, frame, icon, cancel) = if military {
            (c"unit_progress", c"unit_progress_frame", c"unit_progress_icon", c"unit_cancel")
        } else {
            (c"mutually_progress", c"mutually_progress_frame", c"mutually_progress_icon", c"mutually_cancel")
        };
        if let Some(background) = self.w.icon(root, frame)? {
            self.w.visible(background.0, bar.is_some())?
        }
        if let Some(strip) = self.w.icon(root, name)? {
            self.w.visible(strip.0, bar.is_some())?;
            if let Some(bar) = bar {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(bar.percent)])?;
                if let Some(choice) = self.page.choices.iter().find(|c| c.action == bar.action) {
                    self.tips.insert(DisplayedObjectId::from_addr(strip.0), HoverContent::new(choice.tip.clone(), choice.delayed.clone()));
                }
            }
        }
        let target = if military {
            self.w.icon(root, icon)?.map(panels::widgets::FrameTarget::Icon)
        } else {
            self.w.button(root, icon)?.map(panels::widgets::FrameTarget::Button)
        };
        if let Some(target) = target {
            let object = match &target {
                panels::widgets::FrameTarget::Icon(i) => i.0,
                panels::widgets::FrameTarget::Button(b) => b.0,
            };
            self.w.visible(object, bar.is_some())?;
            if let Some(bar) = bar {
                self.w.frame(target, bar.icon)?
            }
        }
        if let Some(b) = self.w.button(root, cancel)? {
            self.w.visible(b.0, bar.is_some())?;
            if let Some(bar) = bar {
                self.choice(root, cancel, bar.action, false)?
            }
        }
        Ok(())
    }
    fn development(&mut self, root: usize) -> Result<()> {
        self.values(
            root,
            &[
                (c"tax_base_value", Tax),
                (c"prod_base_value", Production),
                (c"mp_base_value", Manpower),
                (c"development_value", Development),
                (c"devastation_value", Devastation),
            ],
        )
    }
    fn header(&mut self, top: usize, state: bool) -> Result<()> {
        if top == 0 {
            return Ok(());
        }
        for (button, remove) in [(c"add_parliament", false), (c"remove_parliament", true)] {
            let action = Action::Seat(remove);
            if let Some(b) = self.w.button(top, button)? {
                self.w.visible(b.0, self.page.choices.iter().any(|c| c.action == action))?;
                self.choice(top, button, action, false)?;
            }
        }
        self.local(top, c"close_button", Local::Close)?;
        for (name, active, action) in [(c"states_tab_button", true, Local::ToggleState), (c"province_tab_button", false, Local::State(false))] {
            self.local(top, name, action)?;
            if let Some(b) = self.w.button(top, name)? {
                self.w.button_frame(b, if state == active { 1 } else { 2 })?
            }
        }
        self.values(top, &[(c"area_name", Area), (c"region_name", Region)])?;
        self.orders(top, &[(c"move_capital", Action::MoveCapital), (c"move_trade_port", Action::MovePort)])?;
        use eu4_harmony_core_world::domain::dialogs::rename::Place;
        use panels::dialogs::rename::{self, Target};
        for (key, field, place) in [(c"provincename", Name, Place::Province), (c"capitalname", CapitalName, Place::Capital)] {
            let at = self.w.call(top, GuiWindow::FIND_EDIT_BOX, &[top, key.as_ptr() as usize])?;
            let Some(edit) = GuiEditBox::from_addr(at) else { continue };
            let Some((_, name)) = self.page.values.iter().find(|(f, _)| *f == field) else { continue };
            if self.w.m.ptr(at)? == self.w.m.at(classes::EDIT_BOX) && rename::bind(self.w, edit, Target::Place(self.page.province, place), name)? {
                let editor = edit.editor().addr();
                game_string::with_string(self.w.m, name.as_bytes(), |s| self.w.set(editor, SET_EDITOR_TEXT, &[editor, s]))?;
                DRAW_NAME.target().call(self.w.m, [at])?;
                self.w.check()?;
                CARET.target().call(self.w.m, [at])?;
                self.w.check()?;
            }
        }
        Ok(())
    }
    fn province(&mut self, root: usize, host: &mut Host) -> Result<()> {
        let local = host.local;
        self.header(self.child(root, b"top_section_window")?, local.state)?;
        let state = self.show(root, b"state_window", local.state)?;
        let province = self.show_root(root, b"province_window", true)?;
        let buildings = self.show_root(root, b"buildings_window", !local.state && local.buildings)?;
        let institutions = self.show(root, b"institutions_window", !local.state && local.institutions)?;
        for window in [state, province, buildings] {
            if window != 0 {
                self.windows.push(HostWindowId::from_addr(window))
            }
        }
        self.local(state, c"view_edicts_button", Local::Edicts)?;
        self.details(host, state, buildings, institutions)?;
        self.local(root, c"institution_icon", Local::Institutions)?;
        if let Some(b) = self.w.button(root, c"institution_icon")? {
            self.button_tip(b.0, Institutions);
        }
        self.local(institutions, c"institution_close_button", Local::Institutions)?;
        self.local(buildings, c"building_close_button", Local::Buildings)?;
        self.values(state, &[(c"state_name", Area), (c"current_edict", Edict), (c"income_value", StateIncome)])?;
        if state != 0 {
            if let Some(strip) = self.w.icon(state, c"prosperity_progress")? {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(self.page.prosperity_percent)])?;
            }
            if let Some(label) = self.w.label(state, c"income_value")? {
                if let Some((_, maintenance)) = self.page.values.iter().find(|(f, _)| *f == Maintenance) {
                    self.tips.insert(DisplayedObjectId::from_addr(label.0), HoverContent::new(maintenance.clone(), GameText::empty()));
                }
            }
        }
        self.orders(
            state,
            &[
                (c"concentrate_development", Action::Concentrate),
                (c"centralize_state", Action::Centralize),
                (c"make_state", Action::State),
                (c"abandon_state", Action::Territory),
            ],
        )?;
        if state != 0 {
            if let Some(icon) = self.w.icon(state, c"prosperity")? {
                if let Some((_, tip)) = self.page.values.iter().find(|(f, _)| *f == Prosperity) {
                    self.tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(tip.clone(), GameText::empty()));
                }
            }
        }
        if province == 0 {
            return Ok(());
        }
        self.development(province)?;
        for (name, field) in [(c"build_landunit_button", RecruitArmy), (c"build_merc_button", HireMercenaries), (c"build_navy_button", BuildNavy)] {
            if let Some(b) = self.w.button(province, name)? {
                self.button_tip(b.0, field);
            }
        }
        self.cores(host, province)?;
        self.icon_tip(province, c"loot_icon", Loot)?;
        if let Some(loot) = self.w.icon(province, c"loot_progress")? {
            self.w.set(loot.0, SET_PROGRESS, &[loot.0, usize::from(self.page.loot)])?
        }
        let bars = self.show(province, b"progress_bar_window", self.page.recruitment.is_some() || self.page.construction.is_some())?;
        self.progress(bars, self.page.recruitment.as_ref(), true)?;
        self.progress(bars, self.page.construction.as_ref(), false)?;
        let action = self.page.choices.iter().find(|c| matches!(c.action, Action::Empire(_))).map_or(Action::Empire(false), |c| c.action);
        self.choice(province, c"hre_button", action, false)?;
        for (button, action) in [
            (c"fort_maintenance_checkbox", self.page.choices.iter().find(|c| matches!(c.action, Action::Mothball(_)))),
            (c"trade_company_button", self.page.choices.iter().find(|c| matches!(c.action, Action::Company(_)))),
        ] {
            if let Some(c) = action {
                self.choice(province, button, c.action, false)?
            } else if let Some(b) = self.w.button(province, button)? {
                self.w.enabled(b, false)?
            }
        }
        self.choice(province, c"change_culture_button", Action::CultureOptions, false)?;
        if !self.page.cultures.is_empty() {
            self.local(province, c"change_culture_button", Local::Cultures)?;
        }
        let cultures = self.show(province, b"change_culture_view", !local.state && local.cultures && !self.page.cultures.is_empty())?;
        self.local(cultures, c"back_button", Local::Cultures)?;
        let keys = self.page.cultures.iter().map(|c| u64::from(c.token)).collect::<Vec<_>>();
        for (at, row) in self.list(host, cultures, b"cultures", b"culture_item", &keys)?.into_iter().zip(&self.page.cultures) {
            self.label(at, c"culture_name", row.name.as_bytes())?;
            self.label(at, c"dip_cost", row.cost.as_bytes())?;
            for (label, icon, tip) in [(c"dip_cost", c"dip_icon", &row.cost_tip), (c"culture_name", c"culture_option_bg", &row.origin_tip)] {
                if !tip.is_empty() {
                    for target in [self.w.label(at, label)?.map(|v| v.0), self.w.icon(at, icon)?.map(|v| v.0)].into_iter().flatten() {
                        self.tips.insert(DisplayedObjectId::from_addr(target), HoverContent::new(tip.clone(), GameText::empty()));
                    }
                }
            }
            if let Some(icon) = self.w.icon(at, c"culture_acceptance_icon")? {
                self.w.visible(icon.0, row.accepted)?;
            }
            let action = Action::Convert(row.token);
            self.choice(at, c"change_culture", action, false)?;
            self.confirm(host, at, c"change_culture", action)?;
            if local.confirm == Some(action) {
                self.label(at, c"culture_name", b"Confirm")?
            }
        }
        self.values(
            province,
            &[
                (c"local_autonomy_value", Autonomy),
                (c"unrest_value", Unrest),
                (c"religion", Religion),
                (c"culture", Culture),
                (c"garrison_value", Garrison),
                (c"fort_number", Fort),
                (c"manpower_value", AvailableManpower),
                (c"sailor_value", Sailors),
                (c"supply_value", Supply),
                (c"tradepower_value", TradePower),
                (c"resource_price_value", MarketPrice),
                (c"tradevalue_value", TradeValue),
                (c"goodsproduced_value", Produced),
            ],
        )?;
        for (icon, field) in [
            (c"tradepower", TradePower),
            (c"tradevalue", TradeValue),
            (c"goodsproduced", Produced),
            (c"manpower", AvailableManpower),
            (c"sailor", Sailors),
            (c"supply", Supply),
            (c"devastation_icon", Devastation),
            (c"resource_price_gold", MarketPrice),
            (c"religion_icon", Religion),
            (c"building_fort", Fort),
            (c"no_building_fort", Fort),
        ] {
            self.icon_tip(province, icon, field)?;
        }
        self.local(province, c"buildings_button", Local::Buildings)?;
        if let Some(b) = self.w.button(province, c"buildings_button")? {
            self.w.scripted(b.0, !local.buildings && !local.institutions)?;
        }
        if let Some(id) = self.page.trade_node {
            self.local(province, c"tradenode_button", Local::TradeNode(id))?;
        } else if let Some(b) = self.w.button(province, c"tradenode_button")? {
            self.w.enabled(b, false)?;
        }
        self.local(province, c"resource_icon", Local::Goods)?;
        if let Some(button) = self.w.button(province, c"resource_icon")? {
            self.w.button_frame(button, self.page.good_frame)?;
            self.button_tip(button.0, GoodDescription);
        }
        if let Some(b) = self.w.button(province, c"likely_rebel_shield")? {
            self.w.visible(b.0, self.page.rebel_shield.is_some())?;
            if let Some(index) = self.page.rebel_shield {
                self.w.set(b.0, SET_REBEL_FLAG, &[b.0, index as u32 as usize])?;
                self.w.set(b.0, SHOW_REBEL_FLAG, &[b.0])?;
                self.button_tip(b.0, Faction);
            }
        }

        let allies = self.page.choices.iter().filter_map(|c| if let Action::HandOver(tag) = c.action { Some((tag, c)) } else { None }).collect::<Vec<_>>();
        self.choice(province, c"transfer_occupation_button", Action::Occupation, false)?;
        if !allies.is_empty() {
            self.local(province, c"transfer_occupation_button", Local::Transfer)?;
        }
        let charter = !value(self.page, CharterTitle).is_empty();
        if charter && province != 0 {
            self.local(province, c"trade_company_button", Local::Charter)?;
            if let Some(b) = self.w.button(province, c"trade_company_button")? {
                self.w.visible(b.0, true)?;
                self.button_tip(b.0, CharterTitle);
            }
        }
        let price = local.charter.filter(|_| charter);
        let transfer = self.show(province, b"transfer_occupation_window", !local.state && (price.is_some() || local.transfer && !allies.is_empty()))?;
        if let Some(price) = price.filter(|_| transfer != 0) {
            self.charter(host, transfer, price)?;
        } else if transfer != 0 {
            self.label(transfer, c"transfer_occupation_header", value(self.page, TransferTitle))?;
            self.local(transfer, c"back_button", Local::Transfer)?;
            let keys = allies.iter().map(|(tag, _)| tag.0).collect::<Vec<_>>();
            for (row, (tag, c)) in self.list(host, transfer, b"eligitable_allies", b"allies_selection_entry", &keys)?.into_iter().zip(allies) {
                self.shield(row, c"country_selection_button", tag)?;
                self.label(row, c"name", c.tip.as_bytes())?;
                self.choice(row, c"country_selection_button", c.action, false)?;
            }
        }
        let goods = self.show(province, b"tradegoods_province_window", !local.state && local.goods)?;
        if goods != 0 {
            self.local(goods, c"close_button", Local::Goods)?;
        }
        self.values(
            goods,
            &[
                (c"tradegoods_name", Goods),
                (c"tradegoods_base_price_value", BasePrice),
                (c"tradegoods_current_price_value", MarketPrice),
                (c"tradegoods_production_value", Produced),
            ],
        )?;
        for (icon, field) in [(c"tradegoods_base_price_value_gold", BasePrice), (c"tradegoods_current_price_value_gold", MarketPrice)] {
            self.icon_tip(goods, icon, field)?;
        }
        self.shield(province, c"occupied_by_shield", self.page.controller)?;
        self.shield(self.child(province, b"foreign_province_window")?, c"shield", self.page.owner)?;
        self.orders(
            province,
            &[
                (c"tax_base_increase_button", Action::Improve(0)),
                (c"prod_base_increase_button", Action::Improve(1)),
                (c"mp_base_increase_button", Action::Improve(2)),
                (c"tax_base_exploit_button", Action::Exploit(0)),
                (c"prod_base_exploit_button", Action::Exploit(1)),
                (c"mp_base_exploit_button", Action::Exploit(2)),
                (c"inc_autonomy_button", Action::Raise),
                (c"dec_autonomy_button", Action::Lower),
                (c"add_core_button", Action::Core),
                (c"raze_button", Action::Raze),
                (c"religion_button", Action::Missionary),
            ],
        )
    }
    fn charter(&mut self, host: &mut Host, window: usize, price: i32) -> Result<()> {
        self.local(window, c"back_button", Local::Charter)?;
        let mut title = value(self.page, CharterTitle).to_vec();
        title.extend(format!("  {price} ").bytes());
        title.push(0xa4);
        self.label(window, c"transfer_occupation_header", &title)?;
        // Reuse the province's choice list. Distinct row identities keep a
        // price adjustment from turning into a transfer during a press.
        let steps = [-100, -10, -1, 1, 10, 100, 0];
        let keys = steps.map(|d: i32| u64::MAX - u64::from(d as u32));
        let rows = self.list(host, window, b"eligitable_allies", b"allies_selection_entry", &keys)?;
        for (row, step) in rows.into_iter().zip(steps) {
            let name = c"country_selection_button";
            if step == 0 {
                self.shield(row, name, self.page.owner)?;
                self.label(row, c"name", &title)?;
                self.choice(row, name, Action::Charter(price), false)?;
            } else {
                self.shield(row, name, self.page.actor)?;
                self.label(row, c"name", format!("{step:+}").as_bytes())?;
                self.local(row, name, Local::Price(step))?;
            }
        }
        Ok(())
    }
    fn button_tip(&mut self, at: usize, field: Field) {
        if let Some((_, tip)) = self.page.explanations.iter().find(|(f, _)| *f == field) {
            self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(tip.main.clone(), tip.delayed.clone()));
        } else if let Some((_, tip)) = self.page.values.iter().find(|(f, _)| *f == field) {
            self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(tip.clone(), GameText::empty()));
        }
    }
    fn colony(&mut self, root: usize, host: &mut Host) -> Result<()> {
        self.development(root)?;
        self.local(root, c"close_button", Local::Close)?;
        self.values(root, &[(c"province_name", Name)])?;
        let settled = self.page.owner.valid();
        let colony = self.show(root, b"colonist_window", settled)?;
        self.values(colony, &[(c"culture_type", Culture), (c"growth_value", Growth), (c"growth_chance_value", Chance)])?;
        if colony != 0 {
            if let Some(strip) = self.w.icon(colony, c"city_progress")? {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(self.page.settlement_percent)])?;
            }
            self.icon_tip(colony, c"city_progress", Population)?;
        }
        self.values(self.show(root, b"no_colonist_window", !settled)?, &[(c"region_text", Region), (c"devastation_value", Devastation)])?;
        self.shield(self.child(root, b"controller_window")?, c"controller_shield", self.page.controller)?;
        let economy = self.child(root, b"economy_window")?;
        if economy != 0 {
            if let Some(icon) = self.w.icon(economy, c"resource_icon")? {
                self.w.frame(panels::widgets::FrameTarget::Icon(icon), self.page.good_frame)?;
                self.button_tip(icon.0, GoodDescription);
            }
        }
        let natives = self.child(root, b"natives_window")?;
        self.values(natives, &[(c"natives_value", Natives), (c"aggressiveness_value", Aggression), (c"ferocity_value", Ferocity)])?;
        self.icon_tip(natives, c"natives_icon", Natives)?;
        self.natives(host, natives)?;
        let working = self.page.choices.iter().any(|c| c.action == Action::RecallColonist && c.command.is_some());
        let send = self.show(root, b"send_envoy_window", !working)?;
        let recall = self.show(root, b"present_envoy_window", working)?;
        self.values(send, &[(c"time_value", Arrival), (c"chance_value", SettlementChance)])?;
        self.icon_tip(send, c"time_icon", Arrival)?;
        self.icon_tip(send, c"chance_icon", SettlementChance)?;
        self.orders(send, &[(c"send_colonist", Action::Colonist), (c"siberian_frontier", Action::Frontier)])?;
        self.orders(recall, &[(c"cancel_colonist", Action::RecallColonist)])
    }
    fn siege(&mut self, root: usize) -> Result<()> {
        let attacker = self.page.controller == self.page.actor;
        for (name, show) in [(c"siege_bg", attacker), (c"siege_attacker_bg", !attacker)] {
            if let Some(icon) = self.w.icon(root, name)? {
                self.w.scripted(icon.0, show)?;
            }
        }
        for (name, show) in [
            (b"siege_default".as_slice(), true),
            (b"siege_native", false),
            (b"siege_asian", false),
            (b"siege_muslim", false),
            (b"siege_indian", false),
            (b"siege_polynesian", false),
            (b"siege_african", false),
        ] {
            self.show(root, name, show)?;
        }
        self.local(root, c"closebutton", Local::Close)?;
        self.siege_timer(root)?;
        self.values(root, &[(c"label_siegename", Name), (c"fort_def_value", FortDefense)])?;
        if let Some(tag) = self.page.attacker {
            self.shield(root, c"attacker_shield", tag)?
        }
        self.shield(root, c"defender_shield", self.page.controller)?;
        for (name, field) in [
            (c"fort_def_icon", FortDefense),
            (c"fort_icon", Fort),
            (c"siege_chance_icon", Chance),
            (c"modifier_leader_icon", Leader),
            (c"modifier_art_icon", Artillery),
            (c"modifier_breach_icon", Breach),
            (c"modifier_noblockade_icon", Blockade),
            (c"modifier_fort_icon", FortPenalty),
            (c"modifier_progress_icon", Progress),
            (c"modifier_roll_icon", Roll),
        ] {
            self.icon_tip(root, name, field)?
        }
        for (name, field) in [(c"attacker_shield", AttackerLeader), (c"defender_shield", DefenderLeader)] {
            if let Some(button) = self.w.button(root, name)? {
                if let Some((_, tip)) = self.page.values.iter().find(|(f, _)| *f == field) {
                    self.tips.insert(DisplayedObjectId::from_addr(button.0), HoverContent::new(tip.clone(), GameText::empty()));
                }
            }
        }
        self.values(
            root,
            &[
                (c"garrison_value", Garrison),
                (c"wall_size", Fort),
                (c"siege_chance_value", Chance),
                (c"modifier_breach_value", Breach),
                (c"modifier_art_value", Artillery),
                (c"modifier_noblockade_value", Blockade),
                (c"modifier_fort_value", FortPenalty),
                (c"modifier_leader_value", Leader),
                (c"modifier_progress_value", Progress),
                (c"modifier_roll_value", Roll),
            ],
        )?;
        self.orders(
            root,
            &[
                (c"assault_button", Action::Assault),
                (c"artillery_barrage_button", Action::Barrage),
                (c"naval_barrage_button", Action::NavalBarrage),
                (c"sorties_button", Action::Sortie),
            ],
        )
    }
    fn list(&self, host: &mut Host, root: usize, name: &[u8], template: &[u8], keys: &[u64]) -> Result<Vec<usize>> {
        self.managed(&mut host.lists, root, name, template, keys)
    }
    fn managed(&self, lists: &mut BTreeMap<usize, ManagedList<u64>>, root: usize, name: &[u8], template: &[u8], keys: &[u64]) -> Result<Vec<usize>> {
        if root == 0 {
            return Ok(vec![]);
        }
        let at = self.w.listbox(root, name)?;
        if at == 0 || self.w.m.ptr(at)? != self.w.m.at(classes::LIST_BOX) {
            return Ok(vec![]);
        }
        let Some(manager) = GuiManager::current(self.w.m)? else { return Ok(vec![]) };
        let list = lists.entry(at).or_insert_with(|| ManagedList::new(GuiListBox::from_addr(at).unwrap()));
        Ok(list.update(self.w, manager, template, keys)?.iter().map(|row| row.root.addr()).collect())
    }
    fn trade(&mut self, root: usize, host: &mut Host) -> Result<()> {
        self.local(root, c"closebutton", Local::Close)?;
        self.local(root, c"close_button", Local::Close)?;
        self.values(
            root,
            &[
                (c"tradenode_label", Name),
                (c"incoming_value", Incoming),
                (c"local_value", Field::Local),
                (c"outgoing_value", Outgoing),
                (c"total_value", Total),
                (c"our_from_this", Income),
                (c"piracy_value", Privateering),
                (c"light_ships_in_node_value", Ships),
            ],
        )?;
        for (name, column) in [
            (c"sort_name", Column::Name),
            (c"sort_trader", Column::Merchant),
            (c"sort_income", Column::Income),
            (c"sort_income_indicator", Column::Indicator),
            (c"sort_income_modifier", Column::IncomeModifier),
            (c"sort_max_tp_modifier", Column::PowerModifier),
            (c"sort_ships", Column::Ships),
            (c"sort_province", Column::Province),
            (c"sort_current_power", Column::Power),
        ] {
            self.local(root, name, Local::Sort(column))?;
        }
        self.charts(root)?;
        let rows = host.local.sorted(&self.page.countries);
        let keys = rows.iter().map(|r| r.tag.0).collect::<Vec<_>>();
        for (at, r) in self.list(host, root, b"power_list", b"trade_power_item", &keys)?.into_iter().zip(rows) {
            self.shield(at, c"shield", r.tag)?;
            self.label(at, c"country", r.name.as_bytes())?;
            let mission = if !r.merchant {
                1
            } else if r.indicator == 1 {
                2
            } else {
                3
            };
            for (name, frame) in [(c"trader_mission", mission), (c"income_indicator", i32::from(r.indicator))] {
                if let Some(icon) = self.w.icon(at, name)? {
                    self.w.frame(panels::widgets::FrameTarget::Icon(icon), frame)?;
                }
            }
            for (name, n) in [(c"income_modifier", r.income_modifier), (c"competition_modifier", r.power_modifier)] {
                self.label(at, name, format!("{:+.1}%", f64::from(n) / 10.).as_bytes())?;
            }
            for (name, n) in [(c"income", r.income), (c"ship_power", r.ships), (c"province_power", r.province), (c"current_power", r.power)] {
                self.label(at, name, format!("{:.2}", n as f64 / 1000.0).as_bytes())?;
            }
        }
        self.choice(root, c"cancel", Action::Recall, false)?;
        for (at, action) in self.list(host, root, b"envoy_list", b"envoy_item", &[0, 1])?.into_iter().zip([Action::Collect, Action::Transfer]) {
            self.choice(at, c"item", action, true)?;
        }
        let policies = self
            .page
            .choices
            .iter()
            .filter_map(|c| match c.action {
                Action::Policy(index) => Some(index as u64),
                _ => None,
            })
            .collect::<Vec<_>>();
        for (at, index) in self.list(host, root, b"policy_list", b"policy_list_item", &policies)?.into_iter().zip(policies) {
            self.choice(at, c"button", Action::Policy(index as i32), true)?;
        }
        self.links(root, host)
    }
    fn links(&mut self, root: usize, host: &mut Host) -> Result<()> {
        let links = self.page.choices.iter().filter(|c| matches!(c.action, Action::Steer(_))).collect::<Vec<_>>();
        let templates = vec![b"TradeNodeLink".as_slice(); links.len()];
        for (at, c) in self.overlap(host, root, c"outgoing_nodes_listbox", &templates)?.into_iter().zip(links) {
            self.label(at, c"NextNodeButton_label", c.tip.as_bytes().split(|&b| b == b'\n').next().unwrap_or_default())?;
            self.choice(at, c"NextNodeButton", c.action, false)?;
        }
        Ok(())
    }
}
