use super::*;
use crate::drawing::panels::tooltips::TipSet;
mod charts;
pub(super) use charts::TradeChart;
mod center;
mod companies;
mod economics;
mod geography;
mod growth;
mod history;
mod military;
mod minorities;
pub(super) use minorities::{hide_minorities, submit_colonist};
mod overview;
mod rows;
mod siege;
pub(super) use siege::{pending_siege, SiegeDestination};
mod society;
mod subviews;
mod top_tips;
mod trade;
pub(super) use trade::PICKING_MERCHANT;
mod tribal;
mod values;
use super::Local;
use eu4_harmony_core_native::{
    containers,
    objects::{
        gui::{classes, overlapping},
        GuiEditBox, GuiElement, GuiListBox, GuiManager,
    },
};
use eu4_harmony_core_world::{domain::CheckedCall, economy::GameText};
use std::ffi::CStr;
use Field::*;

enum ShieldAction {
    Diplomacy,
    Selection,
    Inactive,
}

pub(in crate::drawing::panels) const SET_REBEL_FLAG: usize = 0x130;
pub(in crate::drawing::panels) const SHOW_REBEL_FLAG: usize = 0x300;
const SET_PROGRESS: usize = 0xa8;
const ROW_CAPTION: usize = 0x290;
pub(in crate::drawing::panels) const SET_EDITOR_TEXT: usize = 0x80;
pub(in crate::drawing::panels) static DRAW_NAME: CheckedCall<1> = CheckedCall::direct(0x134764c, "e8 5f d5 1e 00", "display province name");
pub(in crate::drawing::panels) static CARET: CheckedCall<1> = CheckedCall::direct(0x134765b, "e8 40 e2 1e 00", "update province name caret");
pub(super) fn points() -> Vec<Point> {
    let mut all = rows::points();
    all.extend(charts::points());
    all.extend(trade::points());
    all.extend(center::points());
    all.extend(companies::points());
    all.extend(tribal::points());
    all.extend(geography::points());
    all.extend(growth::points());
    all.extend(history::points());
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
    right_clicks: BTreeMap<DisplayedObjectId, RightClick>,
    wanted: BTreeMap<DisplayedObjectId, Intent>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
    windows: Vec<HostWindowId>,
    applied_images: BTreeMap<DisplayedObjectId, eu4_harmony_core_world::domain::provinces::ModifierIcon>,
}
pub(super) fn run(w: &WidgetPass, idler: usize, lease: &PublicationLease<'_>, host: &mut Host, page: &Page) -> Result<()> {
    let mut pass = Pass {
        w,
        idler,
        lease,
        page,
        right_clicks: BTreeMap::new(),
        wanted: BTreeMap::new(),
        tips: BTreeMap::new(),
        windows: vec![],
        applied_images: BTreeMap::new(),
    };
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
    if matches!(page.query.view, View::Province | View::Colony) {
        host.images = pass.applied_images;
    }
    w.check()?;
    host.bind(page.actor, pass.wanted, pass.right_clicks)?;
    pass.tips.retain(|hit, tip| {
        !tip.is_empty() && GuiElement::from_addr(hit.addr()).is_some_and(|element| element.visible(w.m) == Ok(true) && element.dead(w.m) == Ok(false))
    });
    if !tooltips::publish_host(host.live.root, lease.sequence(), pass.tips) {
        return Err("province tooltip capacity".into());
    }
    Ok(())
}
fn value(page: &Page, field: Field) -> &[u8] {
    page.values.iter().find(|(f, _)| *f == field).map_or(&[], |(_, t)| t.as_bytes())
}

fn hide_seat_button(w: &WidgetPass, button: panels::widgets::Button, parliament: bool) -> Result<()> {
    // Without an active parliament, 0x13497f0 leaves the previous enabled state alone.
    if parliament {
        w.enabled(button, false)?;
    }
    w.scripted(button.0, false)
}

// The colony controller's original listeners remain attached while a
// selection or picker change is waiting for its first publication.
pub(super) fn pending_colony(w: &WidgetPass, host: &mut Host) -> Result<()> {
    let root = host.live.root.addr();
    let mut wanted = BTreeMap::new();
    let mut block = |window, names: &[&CStr]| -> Result<()> {
        if window != 0 && w.m.ptr(window)? == w.m.at(classes::WINDOW) {
            for name in names {
                if let Some(button) = w.button(window, name)? {
                    wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Disabled);
                }
            }
        }
        Ok(())
    };
    block(w.child_window(root, b"send_envoy_window")?, &[c"send_colonist", c"abandon_colony", c"siberian_frontier"])?;
    block(w.child_window(root, b"present_envoy_window")?, &[c"cancel_colonist", c"goto_home_province"])?;
    for window in [b"no_colonist_window".as_slice(), b"controller_window"] {
        block(w.child_window(root, window)?, &[c"migrate_tribe_button", c"settle_tribe_button", c"add_tribal_land_button"])?;
    }
    let groups = w.child_window(root, b"select_minority_culture_window")?;
    if groups != 0 && w.m.ptr(groups)? == w.m.at(classes::WINDOW) {
        block(groups, &[c"send_colonist_button", c"cancel_button"])?;
        block(w.child_window(groups, b"select_minority_province_window")?, &[c"cancel_button"])?;
    }
    if let Some(button) = w.button(root, c"close_button")? {
        wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Close));
    }
    host.bind(host.context.viewer.seen_as(), wanted, BTreeMap::new())
}

impl Pass<'_> {
    fn child(&self, root: usize, name: &[u8]) -> Result<usize> {
        if root == 0 {
            return Ok(0);
        }
        let at = self.w.child_window(root, name)?;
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
        self.bind_choice(b, action, caption)
    }
    fn bind_choice(&mut self, b: panels::widgets::Button, action: Action, caption: bool) -> Result<()> {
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
                let intent = match (&c.confirm, command.action) {
                    (Some(prompt), Action::BoostProject { index, start, payment, shift: false }) => {
                        let shift = Action::BoostProject { index, start, payment, shift: true };
                        let Some((other, text)) = self.page.choices.iter().find(|c| c.action == shift).and_then(|c| c.command.as_ref().zip(c.confirm.as_ref()))
                        else {
                            return Err("missing shifted great project boost".into());
                        };
                        Intent::Boost(Box::new([
                            BoostPrompt { command: command.clone(), prompt: prompt.clone() },
                            BoostPrompt { command: other.clone(), prompt: text.clone() },
                        ]))
                    }
                    (Some(prompt), Action::CreateClientState | Action::TradingCity) => {
                        Intent::Setup(command.clone(), prompt.clone(), Box::new(self.page.client_setup.clone()))
                    }
                    (None, Action::Enact(_)) => Intent::Enact(command.clone()),
                    _ => Intent::Order(command.clone(), c.confirm.clone()),
                };
                self.wanted.insert(id, intent);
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
                self.tips.tip(strip.0, &bar.tip);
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
                self.w.frame(target, bar.icon)?;
                self.tips.tip(object, &bar.tip);
            }
        }
        if let Some(b) = self.w.button(root, cancel)? {
            self.w.visible(b.0, bar.is_some())?;
            if let Some(bar) = bar {
                self.choice(root, cancel, bar.action, false)?;
                self.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(bar.cancel_tip.clone(), GameText::empty()));
            }
        }
        Ok(())
    }
    fn development(&mut self, root: usize) -> Result<()> {
        self.values(root, &[(c"tax_base_value", Tax), (c"prod_base_value", Production), (c"mp_base_value", Manpower), (c"development_value", Development)])?;
        if self.page.query.view != View::Colony || !value(self.page, Devastation).is_empty() {
            self.values(root, &[(c"devastation_value", Devastation)])?;
        }
        Ok(())
    }
    fn header(&mut self, top: usize, state: bool) -> Result<()> {
        if top == 0 {
            return Ok(());
        }
        let own = self.page.owner == self.page.actor;
        let data = &self.page.overview;
        for (name, show) in [
            (c"province_banner", own),
            (c"province_banner_foreign", !own),
            (c"have_capital", data.capital),
            (c"have_trade_port", data.trade_port),
            (c"have_parliament", data.seat),
        ] {
            self.icon(top, name, show, None)?;
        }
        for (button, remove) in [(c"add_parliament", false), (c"remove_parliament", true)] {
            let action = Action::Seat(remove);
            if let Some(b) = self.w.button(top, button)? {
                let show = self.page.choices.iter().any(|c| c.action == action);
                if show {
                    self.bind_choice(b, action, false)?;
                    self.w.scripted(b.0, true)?;
                } else {
                    hide_seat_button(self.w, b, data.parliament)?;
                    self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Disabled);
                }
            }
        }
        self.local(top, c"close_button", Local::Close)?;
        self.local(top, c"history", Local::History(!self.page.query.history))?;
        for (name, active, action) in [(c"states_tab_button", true, Local::ToggleState), (c"province_tab_button", false, Local::State(false))] {
            self.local(top, name, action)?;
            if let Some(b) = self.w.button(top, name)? {
                self.caption(b.0, if active { Area } else { Name })?;
                self.w.button_frame(b, if state == active { 1 } else { 2 })?
            }
        }
        self.values(top, &[(c"area_name", Area), (c"region_name", Region)])?;
        for name in [c"area_name", c"region_name"] {
            if let Some(label) = self.w.label(top, name)? {
                self.w.visible(label.0, !state)?;
            }
        }
        self.offer_disabling(top, c"move_capital", data.move_capital, Action::MoveCapital)?;
        self.offer_disabling(top, c"move_trade_port", data.move_port, Action::MovePort)?;
        use eu4_harmony_core_world::domain::dialogs::rename::Place;
        use panels::dialogs::rename::{self, Target};
        for (key, field, place) in [(c"provincename", Name, Place::Province), (c"capitalname", CapitalName, Place::Capital)] {
            let at = self.w.call(top, GuiWindow::FIND_EDIT_BOX, &[top, key.as_ptr() as usize])?;
            let Some(edit) = GuiEditBox::from_addr(at) else { continue };
            let Some((_, name)) = self.page.values.iter().find(|(f, _)| *f == field) else { continue };
            if self.w.m.ptr(at)? != self.w.m.at(classes::EDIT_BOX) {
                continue;
            }
            self.w.check()?;
            if state && edit.focused(self.w.m)? {
                self.w.set(at, GuiEditBox::BLUR, &[at])?;
            }
            self.w.visible(at, !state)?;
            self.w.m.write(at + GuiEditBox::READ_ONLY, &[u8::from(!data.editable)])?;
            if rename::bind(self.w, edit, Target::Place(self.page.province, place), name)? {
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
        self.background(root)?;
        self.header(self.child(root, b"top_section_window")?, local.state)?;
        let state = self.show(root, b"state_window", local.state)?;
        let province = self.show_root(root, b"province_window", true)?;
        host.clear_trade_chart();
        let buildings = self.show_root(root, b"buildings_window", !local.state && local.buildings)?;
        let institutions = self.show(root, b"institutions_window", !local.state && local.institutions)?;
        for window in [state, province, buildings] {
            if window != 0 {
                self.windows.push(HostWindowId::from_addr(window))
            }
        }
        self.details(host, state, buildings, institutions)?;
        self.local(root, c"institution_icon", Local::Institutions)?;
        if let Some(b) = self.w.button(root, c"institution_icon")? {
            self.button_tip(b.0, Institutions);
        }
        self.local(institutions, c"institution_close_button", Local::Institutions)?;
        if state != 0 {
            let sh = &self.page.state_header;
            self.state_background(state)?;
            self.values(
                state,
                &[
                    (c"state_name", StateName),
                    (c"income_label", StateIncomeLabel),
                    (c"income_value", StateIncome),
                    (c"governing_capacity_label", GoverningCapacityLabel),
                    (c"governing_capacity_value", StateCost),
                    (c"current_edict", Edict),
                    (c"current_edict_effect", CurrentEdictEffect),
                ],
            )?;
            self.icon(state, c"edict_overlay", sh.show_edict_overlay, None)?;
            self.icon(state, c"prosperity", sh.show_edict_overlay, Some(sh.prosperity_frame))?;
            self.icon(state, c"prosperity_progress", sh.show_edict_overlay, None)?;
            self.icon(state, c"prosperity_progress_frame", sh.show_edict_overlay, None)?;
            if let Some(strip) = self.w.icon(state, c"prosperity_progress")? {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(self.page.prosperity_percent)])?;
            }
            for name in [c"current_edict", c"current_edict_effect"] {
                if let Some(label) = self.w.label(state, name)? {
                    self.w.scripted(label.0, sh.show_edicts)?;
                }
            }
            if let Some(icon) = self.w.icon(state, c"edict_icon")? {
                if let Some(ed_icon) = sh.edict_icon.as_ref().filter(|_| sh.show_edicts) {
                    self.apply_modifier_icon(host, icon.0, ed_icon)?;
                    self.w.scripted(icon.0, true)?;
                } else {
                    self.w.scripted(icon.0, false)?;
                }
            }
            if let Some(b) = self.w.button(state, c"view_edicts_button")? {
                self.w.scripted(b.0, sh.show_edicts)?;
                if sh.show_edicts && sh.can_view_edicts {
                    self.local(state, c"view_edicts_button", Local::Edicts)?;
                } else {
                    self.w.enabled(b, false)?;
                    if sh.show_edicts {
                        self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Disabled);
                    }
                }
            }
            if let Some(depots) = &sh.supply_depots {
                self.icon(state, c"supply_depots", true, Some(depots.frame))?;
                if let Some(icon) = self.w.icon(state, c"supply_depots")? {
                    self.tips.tip(icon.0, &depots.tip);
                }
            } else {
                self.icon(state, c"supply_depots", false, None)?;
            }
        }
        self.state_buttons(state)?;
        self.top_tips(root, state)?;
        self.history(host, root)?;
        if province == 0 {
            return Ok(());
        }
        self.development(province)?;
        self.settlement_growth(province)?;
        self.overview(host, province)?;
        self.cores(host, province)?;
        self.military_tips(province)?;
        for (name, field) in [
            (c"client_state_button", ClientState),
            (c"tradepost_button", TradePostTip),
            (c"trading_city_button", CityTip),
            (c"select_allied_objective", Objective),
        ] {
            if let Some(b) = self.w.button(province, name)? {
                self.button_tip(b.0, field);
            }
        }
        self.icon_tip(province, c"trade_company_icon", CompanyIcon)?;
        self.icon_tip(province, c"hre_icon", EmpireIcon)?;
        self.society(province, !local.cultures && local.recruit.is_none())?;
        if let Some(loot) = self.w.icon(province, c"loot_progress")? {
            self.w.set(loot.0, SET_PROGRESS, &[loot.0, usize::from(self.page.loot)])?
        }
        let bars = self.show(province, b"progress_bar_window", self.page.overview.progress)?;
        self.progress(bars, self.page.recruitment.as_ref(), true)?;
        self.progress(bars, self.page.construction.as_ref(), false)?;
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
            self.icon(at, c"culture_acceptance_icon", row.acceptance.is_some(), row.acceptance)?;
            self.choice(at, c"change_culture", Action::Convert(row.token), false)?;
        }
        // 0x1371220 caches `men` at +0x1668 and only rewrites `garrison_value`
        // when `men` changes or a new province selection sets +0x16b8.
        if host.garrison_cache != Some(self.page.garrison_raw) {
            host.garrison_cache = Some(self.page.garrison_raw);
            self.label(province, c"garrison_value", value(self.page, Garrison))?;
        }
        if province != 0 && self.page.explanations.iter().any(|(f, _)| *f == Garrison) {
            if let Some(label) = self.w.label(province, c"garrison_value")? {
                self.button_tip(label.0, Garrison);
            }
        }
        self.values(
            province,
            &[
                (c"local_autonomy_value", Autonomy),
                (c"unrest_value", Unrest),
                (c"religion", Religion),
                (c"culture", Culture),
                (c"fort_number", Fort),
                (c"manpower_value", AvailableManpower),
                (c"sailor_value", Sailors),
                (c"supply_value", Supply),
                (c"tradepower_value", TradePower),
                (c"resource_price_value", ResourcePrice),
                (c"tradevalue_value", TradeValue),
                (c"goodsproduced_value", Produced),
            ],
        )?;
        let show_buildings_button = !local.state && (!local.buildings || !local.buildings_button_synced);
        if show_buildings_button {
            self.local(province, c"buildings_button", Local::OpenBuildings)?;
        }
        if let Some(b) = self.w.button(province, c"buildings_button")? {
            self.w.scripted(b.0, show_buildings_button)?;
        }
        if let Some(b) = self.w.button(province, c"tradenode_button")? {
            self.caption(b.0, NodeName)?;
        }
        if let Some(id) = self.page.trade_node.filter(|_| self.page.overview.node_known) {
            self.local(province, c"tradenode_button", Local::TradeNode { id, center: None })?;
        } else if let Some(b) = self.w.button(province, c"tradenode_button")? {
            self.w.enabled(b, false)?;
        }
        self.local(province, c"resource_icon", Local::Goods)?;
        if let Some(button) = self.w.button(province, c"resource_icon")? {
            self.w.button_frame(button, self.page.good_frame)?;
            self.button_tip(button.0, GoodDescription);
        }
        if let Some(b) = self.w.button(province, c"likely_rebel_shield")? {
            if self.page.owner == self.page.actor {
                self.w.set(b.0, GuiElement::INDEX, &[b.0, self.page.province.get() as usize])?;
            }
            self.w.visible(b.0, self.page.rebel_shield.is_some())?;
            if let Some(index) = self.page.rebel_shield {
                self.w.set(b.0, SET_REBEL_FLAG, &[b.0, index as u32 as usize])?;
                self.w.set(b.0, SHOW_REBEL_FLAG, &[b.0])?;
                self.button_tip(b.0, Faction);
            }
        }

        let allies = self.page.choices.iter().filter_map(|c| if let Action::HandOver(tag) = c.action { Some((tag, c)) } else { None }).collect::<Vec<_>>();
        let transfer_visible = self.page.choices.iter().any(|choice| choice.action == Action::Occupation);
        self.offer(province, c"transfer_occupation_button", transfer_visible, Action::Occupation)?;
        if !allies.is_empty() {
            self.local(province, c"transfer_occupation_button", Local::Transfer)?;
        }
        let transfer = self.show(province, b"transfer_occupation_window", !local.state && local.transfer && !allies.is_empty())?;
        if transfer != 0 {
            self.label(transfer, c"transfer_occupation_header", value(self.page, TransferTitle))?;
            self.local(transfer, c"back_button", Local::Transfer)?;
            let keys = allies.iter().map(|(tag, _)| tag.0).collect::<Vec<_>>();
            for (row, (tag, c)) in self.list(host, transfer, b"eligitable_allies", b"allies_selection_entry", &keys)?.into_iter().zip(allies) {
                self.selection_shield(row, c"country_selection_button", tag)?;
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
                (c"tradegoods_production_value", GoodsProduction),
            ],
        )?;
        self.economic_tips(province, goods)?;
        host.trade_chart = self.trade_chart(province)?;
        let occupied = self.page.controller != self.page.owner;
        if let Some(label) = self.w.label(province, c"occupied_by")? {
            self.w.scripted(label.0, occupied)?;
        }
        if occupied {
            self.diplomatic_shield(province, c"occupied_by_shield", self.page.controller)?;
            if let Some(b) = self.w.button(province, c"occupied_by_shield")? {
                self.button_tip(b.0, Controller);
            }
            if let Some(label) = self.w.label(province, c"occupied_by")? {
                self.button_tip(label.0, Controller);
            }
        } else {
            self.button_visible(province, c"occupied_by_shield", false)?;
        }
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
                (c"religion_button", Action::Missionary),
            ],
        )
    }
    fn button_tip(&mut self, at: usize, field: Field) {
        if let Some((_, tip)) = self.page.explanations.iter().find(|(f, _)| *f == field) {
            self.tips.tip(at, tip);
        }
    }
    fn colony(&mut self, root: usize, host: &mut Host) -> Result<()> {
        self.development(root)?;
        for (name, field) in [(c"tax_base_icon", Tax), (c"prod_base_icon", Production), (c"mp_base_icon", Manpower), (c"development_icon", Development)] {
            self.icon_tip(root, name, field)?;
        }
        self.local(root, c"close_button", Local::Close)?;
        self.values(root, &[(c"province_name", Name)])?;
        let settled = self.page.colony.settled;
        let colony = self.show(root, b"colonist_window", settled)?;
        self.values(colony, &[(c"culture_type", Culture), (c"growth_value", Growth), (c"growth_chance_value", Chance)])?;
        if colony != 0 {
            if let Some(strip) = self.w.icon(colony, c"city_progress")? {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(self.page.settlement_percent)])?;
            }
            self.icon_tip(colony, c"city_progress", Population)?;
        }
        self.tribal(root)?;
        let economy = self.child(root, b"economy_window")?;
        if economy != 0 {
            self.icon(economy, c"religion_icon", self.page.overview.religion > 0, Some(self.page.overview.religion))?;
            self.icon_tip(economy, c"religion_icon", Religion)?;
            if let Some(icon) = self.w.icon(economy, c"resource_icon")? {
                self.w.frame(panels::widgets::FrameTarget::Icon(icon), self.page.good_frame)?;
                self.button_tip(icon.0, GoodDescription);
            }
        }
        let natives = self.child(root, b"natives_window")?;
        self.values(natives, &[(c"natives_value", Natives), (c"aggressiveness_value", Aggression), (c"ferocity_value", Ferocity)])?;
        if natives != 0 {
            if let Some(icon) = self.w.icon(natives, c"natives_icon")? {
                if self.page.colony.natives_icon > 0 {
                    self.w.frame(panels::widgets::FrameTarget::Icon(icon), self.page.colony.natives_icon)?;
                }
            }
            if let Some(label) = self.w.label(natives, c"natives_label")? {
                self.button_tip(label.0, Natives);
            }
        }
        self.icon_tip(natives, c"natives_icon", NativesIcon)?;
        self.natives(host, natives)?;
        let working = self.page.colony.progress.is_some();
        let send = self.show(root, b"send_envoy_window", !working)?;
        let recall = self.show(root, b"present_envoy_window", working)?;
        self.envoy_controls(send, recall)?;
        self.values(send, &[(c"time_value", Arrival), (c"chance_value", SettlementChance)])?;
        self.icon_tip(send, c"time_icon", Arrival)?;
        self.icon_tip(send, c"chance_icon", SettlementChance)?;
        self.minorities(root, send, host)?;
        if send != 0 {
            if let Some(button) = self.w.button(send, c"siberian_frontier")? {
                let show = self.page.choices.iter().any(|c| c.action == Action::Frontier);
                self.w.scripted(button.0, show)?;
                if show {
                    self.bind_choice(button, Action::Frontier, false)?;
                }
                self.wanted.entry(DisplayedObjectId::from_addr(button.0)).or_insert(Intent::Disabled);
            }
        }
        self.orders(recall, &[(c"cancel_colonist", Action::RecallColonist)])
    }
    fn siege_shield(&mut self, root: usize, name: &CStr, tag: panels::Tag, rebel: Option<i32>, tip: Field) -> Result<()> {
        if let Some(index) = rebel {
            if let Some(button) = self.w.button(root, name)? {
                self.right_diplomacy(button.0, tag, false)?;
                self.w.enabled(button, true)?;
                self.w.set(button.0, SET_REBEL_FLAG, &[button.0, index as u32 as usize])?;
                self.w.set(button.0, GuiElement::INDEX, &[button.0, index as u32 as usize])?;
                self.w.set(button.0, SHOW_REBEL_FLAG, &[button.0])?;
                self.w.visible(button.0, true)?;
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Disabled);
                self.button_tip(button.0, tip);
            }
            return Ok(());
        }
        self.diplomatic_shield(root, name, tag)?;
        if let Some(button) = self.w.button(root, name)? {
            self.wanted.entry(DisplayedObjectId::from_addr(button.0)).or_insert(Intent::Disabled);
            if self.w.m.u8(button.0 + GuiElement::VISIBLE)? != 0 {
                self.button_tip(button.0, tip);
            }
        }
        Ok(())
    }
    fn siege(&mut self, root: usize) -> Result<()> {
        self.siege_art(root)?;
        self.siege_buttons(root)?;
        self.siege_timer(root)?;
        self.values(
            root,
            &[
                (c"label_siegename", Name),
                (c"fort_def_value", FortDefense),
                (c"regiments_needed", RegimentsNeeded),
                (c"attacker_unit1_value", AttackerInfantry),
                (c"attacker_unit2_value", AttackerCavalry),
                (c"attacker_unit3_value", AttackerArtillery),
                (c"attacker_attrition_value", AttackerAttrition),
                (c"attacker_morale_text", MoraleLabel),
                (c"defender_morale_text", MoraleLabel),
            ],
        )?;
        self.siege_shield(root, c"attacker_shield", self.page.attacker.unwrap_or_default(), self.page.siege.attacker_rebel_shield, AttackerName)?;
        self.siege_shield(root, c"defender_shield", self.page.controller, self.page.siege.defender_rebel_shield, DefenderName)?;
        for (name, percent) in [(c"attacker_morale", self.page.siege.attacker_morale), (c"defender_morale", self.page.siege.defender_morale)] {
            if let Some(strip) = self.w.icon(root, name)? {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(percent)])?;
            }
        }
        for (name, frame) in [(c"unit_type_1", 1), (c"unit_type_2", 2), (c"unit_type_3", 3), (c"defender_status", self.page.siege.defender_status)] {
            if let Some(icon) = self.w.icon(root, name)? {
                self.w.frame(panels::widgets::FrameTarget::Icon(icon), frame)?;
            }
        }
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
            (c"unit_type_1", AttackerInfantry),
            (c"unit_type_2", AttackerCavalry),
            (c"unit_type_3", AttackerArtillery),
        ] {
            self.icon_tip(root, name, field)?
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
        Ok(())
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
        if self.page.trade_company_node {
            self.companies(root, host)?;
        }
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
            self.diplomatic_shield(at, c"shield", r.tag)?;
            if let Some(b) = self.w.button(at, c"shield")? {
                self.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(r.name.clone(), GameText::empty()));
            }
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
                self.label(at, name, format!("{}%", trade_decimal(n.saturating_mul(100), 1)).as_bytes())?;
            }
            let income_digits = if r.indicator == 1 {
                if r.income >= 100_000 {
                    0
                } else if r.income >= 10_000 {
                    1
                } else {
                    2
                }
            } else if r.indicator == 2 {
                2
            } else {
                1
            };
            self.label(at, c"income", trade_decimal(r.income, income_digits).as_bytes())?;
            for (name, n) in [(c"ship_power", r.ships), (c"province_power", r.province), (c"current_power", r.power)] {
                self.label(at, name, trade_decimal(n, 1).as_bytes())?;
            }
        }
        self.w.m.write(host.live.owner + PICKING_MERCHANT, &[u8::from(host.local.picking_merchant.is_some())])?;
        if let Some(collect) = host.local.picking_merchant {
            let merchants = if collect { &self.page.trade_details.collect_merchants } else { &self.page.trade_details.transfer_merchants };
            let envoy_keys = merchants
                .iter()
                .enumerate()
                .map(|(idx, mc)| {
                    let envoy = match mc.action {
                        Action::ReassignMerchant { envoy, .. } => envoy as u32,
                        _ => idx as u32,
                    };
                    (u64::from(envoy) << 1) | 1
                })
                .collect::<Vec<_>>();
            for (at, mc) in self.list(host, root, b"envoy_list", b"envoy_item", &envoy_keys)?.into_iter().zip(merchants) {
                let action = mc.action;
                if let Some(b) = self.w.button(at, c"item")? {
                    let id = DisplayedObjectId::from_addr(b.0);
                    game_string::with_string(self.w.m, mc.caption.as_bytes(), |s| self.w.set(b.0, ROW_CAPTION, &[b.0, s, 0]))?;
                    let choice = self.page.choices.iter().find(|c| c.action == action);
                    self.w.enabled(b, mc.enabled && choice.is_some_and(|c| c.command.is_some()))?;
                    if let Some(c) = choice {
                        if !c.tip.is_empty() || !c.delayed.is_empty() {
                            self.tips.insert(id, HoverContent::new(c.tip.clone(), c.delayed.clone()));
                        }
                        if mc.enabled {
                            if let Some(cmd) = &c.command {
                                self.wanted.insert(id, Intent::ReassignMerchant(cmd.clone()));
                            }
                        }
                    }
                    self.wanted.entry(id).or_insert(Intent::Disabled);
                }
            }
        } else {
            let envoy_keys = (0..self.page.trade_details.envoy_actions.len() as u64).map(|i| i << 1).collect::<Vec<_>>();
            for (at, opt) in self.list(host, root, b"envoy_list", b"envoy_item", &envoy_keys)?.into_iter().zip(&self.page.trade_details.envoy_actions) {
                self.choice(at, c"item", opt.action, false)?;
                if let Some(b) = self.w.button(at, c"item")? {
                    let id = DisplayedObjectId::from_addr(b.0);
                    self.w.enabled(b, opt.enabled)?;
                    game_string::with_string(self.w.m, opt.caption.as_bytes(), |s| self.w.set(b.0, ROW_CAPTION, &[b.0, s, 0]))?;
                    if opt.enabled && !self.wanted.contains_key(&id) && matches!(opt.action, Action::Collect | Action::Transfer) {
                        self.wanted.insert(id, Intent::Local(Local::PickMerchant(opt.action == Action::Collect)));
                    }
                    self.wanted.entry(id).or_insert(Intent::Disabled);
                }
            }
        }
        let policy_keys = self.page.trade_details.policies.iter().map(|p| p.index as u64).collect::<Vec<_>>();
        for (at, policy) in self.list(host, root, b"policy_list", b"policy_list_item", &policy_keys)?.into_iter().zip(&self.page.trade_details.policies) {
            self.choice(at, c"button", Action::Policy(policy.index), false)?;
            if let Some(b) = self.w.button(at, c"button")? {
                if !policy.sprite.is_empty() {
                    self.sprite(b.0, policy.sprite.as_bytes())?;
                }
                self.w.enabled(b, policy.enabled)?;
                self.w.button_frame(b, if policy.active { 1 } else { 2 })?;
                self.wanted.entry(DisplayedObjectId::from_addr(b.0)).or_insert(Intent::Disabled);
            }
        }
        self.trade_details(root, host)
    }
}

fn trade_decimal(value: i32, precision: usize) -> String {
    let absolute = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    let whole = absolute / 1000;
    if precision == 0 {
        return format!("{sign}{whole}");
    }
    let fraction = absolute % 1000 / 10u32.pow(3 - precision as u32);
    format!("{sign}{whole}.{fraction:0precision$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_a_seat_button_disables_it_only_with_an_active_parliament() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn enable(button: usize, enabled: u8) -> usize {
            Memory { base: 0 }.write(button + 8, &[enabled]).unwrap();
            0
        }
        extern "C" fn hide(button: usize) -> usize {
            let m = Memory { base: 0 };
            m.write(button + 9, &[m.u8(button + 8).unwrap()]).unwrap();
            0
        }
        let image = Image::new();
        let m = image.memory();
        image.u64(classes::BUTTON + GuiElement::ENABLE, enable as *const () as u64);
        image.u64(classes::BUTTON + scripted::CTRL_SCRIPT_HIDE_SLOT, hide as *const () as u64);
        let w = WidgetPass::new(m, &|| true);
        for (parliament, initial, expected) in [(false, 1, 1), (false, 0, 0), (true, 1, 0)] {
            let button = Object::new(16).u64(0, m.at(classes::BUTTON) as u64).u8(8, initial).u8(9, 2);
            hide_seat_button(&w, panels::widgets::Button(button.at()), parliament).unwrap();
            assert_eq!(m.u8(button.at() + 9), Ok(expected));
        }
    }
}
