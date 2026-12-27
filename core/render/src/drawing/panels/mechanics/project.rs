use super::tooltips::HoverSource;
use crate::drawing::panels::tooltips::TipSet;
pub(super) mod celestial;
pub(super) mod chronicle;
pub(super) mod imperial;
pub(super) mod papal;
pub(super) mod parliament;
mod powers;
pub(super) mod religion;
use super::panels::widgets::FrameTarget;
use super::*;
pub(super) const SET_BUTTON_SHORTCUT: usize = 0x318;
pub(super) use panels::widgets::SPRITE as SET_MECHANIC_SPRITE;
fn sprite(w: &WidgetPass, element: usize, name: &GameText) -> Result<()> {
    if element == 0 || name.is_empty() {
        return Ok(());
    }
    eu4_harmony_core_native::game_string::with_string(w.m, name.as_bytes(), |s| w.set(element, SET_MECHANIC_SPRITE, &[element, s]))
}
use crate::input::GuiPos;
use eu4_harmony_core_native::objects::{gui::classes, GuiElement, GuiListBox, GuiManager};
use eu4_harmony_core_world::domain::mechanics::{Council, Era, Field, Tip};
use std::ffi::{CStr, CString};

pub(super) fn run(
    w: &WidgetPass,
    idler: usize,
    owner: usize,
    host: &mut Host,
    lease: &PublicationLease<'_>,
    query: &Query,
    data: Option<&Snapshot>,
) -> Result<()> {
    let root = host.root.addr();
    host.electoral_shields.clear();
    let mut pass = Pass { w, idler, wanted: BTreeMap::new(), tips: BTreeMap::new(), actor: lease.root().viewer.seen_as() };
    match query {
        Query::Strip => pass.strip(
            root,
            match data {
                Some(Snapshot::Strip { slots, reforms }) => {
                    panels::topbar::government_reforms(w, idler, *reforms)?;
                    slots
                }
                _ => &[],
            },
        )?,
        Query::Window(window) => {
            let close = if *window == Window::Ages {
                w.window(root, true)?;
                Local::Dismiss(owner)
            } else {
                Local::Close(view(StripKind::Panel(*window)).ok_or("missing mechanic view")?)
            };
            pass.local(root, c"close_button", close)?;
            if let Some(b) = w.button(root, c"close_button")? {
                if crate::drawing::tooltip::read_element_shortcut_key(w.m, DisplayedObjectId::from_addr(b.0))?.is_empty() {
                    eu4_harmony_core_native::game_string::with_string(w.m, b"ESCAPE", |s| w.set(b.0, SET_BUTTON_SHORTCUT, &[b.0, s]))?;
                }
            }
            if let Some(Snapshot::Window(page)) = data {
                if page.window == *window && page.actor == pass.actor {
                    pass.page(root, page, host)?;
                    w.refresh_scripted_host(root, page.actor, Tag(0x2d2d2d))?;
                }
            }
        }
        Query::Empty | Query::Hints(_) => return Ok(()),
    }
    w.check()?;
    host.bind(pass.wanted)?;
    if !tooltips::publish_host(host.root, lease.sequence(), pass.tips) {
        return Err("mechanic tooltip capacity".into());
    }
    Ok(())
}

struct Pass<'a> {
    w: &'a WidgetPass<'a>,
    idler: usize,
    actor: Tag,
    wanted: BTreeMap<DisplayedObjectId, Intent>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
}
fn placed(w: &WidgetPass, object: usize) -> Result<GuiPos> {
    let mut xy = [0i32; 2];
    w.call(object, GuiElement::PLACED, &[object, xy.as_mut_ptr() as usize])?;
    Ok(GuiPos::from_raw(xy))
}
fn packed(pos: GuiPos) -> usize {
    let [x, y] = pos.xy();
    x as u32 as usize | ((y as u32 as usize) << 32)
}

fn slot_at(slots: &[Slot], index: usize, has_button: bool) -> Option<&Slot> {
    slots.get(index.checked_sub(1)?).filter(|_| has_button && index <= 8)
}

fn strip_kind(kind: StripKind) -> i32 {
    match kind {
        StripKind::Panel(Window::Papacy) => 1,
        StripKind::Factions(_) | StripKind::Panel(Window::Factions) => 2,
        StripKind::Panel(Window::Empire) => 3,
        StripKind::Panel(Window::Natives) => 4,
        StripKind::Panel(Window::ReligiousReforms) | StripKind::ReligiousReforms => 5,
        StripKind::Panel(Window::Parliament) => 6,
        StripKind::Panel(Window::Blessings) | StripKind::Blessings => 7,
        StripKind::Panel(Window::Celestial) => 8,
        StripKind::Revolution { .. } => 9,
        StripKind::Panel(Window::Ages | Window::GreatPowers | Window::TriggeredModifiers | Window::CountryHistory) => 0,
    }
}

impl HoverSource for Slot {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.main_tooltip.clone(), self.delayed_tooltip.clone())
    }
}
impl HoverSource for Choice {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.tooltip.clone(), self.delayed.clone())
    }
}
fn field(tips: &[(Field, Tip)], key: Field) -> &Tip {
    static EMPTY: std::sync::LazyLock<Tip> = std::sync::LazyLock::new(Tip::default);
    tips.iter().find(|(name, _)| *name == key).map_or(&*EMPTY, |(_, tip)| tip)
}

impl Pass<'_> {
    fn label(&mut self, root: usize, name: &CStr, text: &GameText, tip: &impl HoverSource) -> Result<()> {
        if let Some(label) = self.w.label(root, name)? {
            self.w.text(label, text.as_bytes())?;
            self.tips.tip(label.0, tip)
        }
        Ok(())
    }
    fn icon(&mut self, root: usize, name: &CStr, show: bool, tip: &impl HoverSource) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            self.w.visible(icon.0, show)?;
            if show {
                self.tips.tip(icon.0, tip)
            }
        }
        Ok(())
    }
    fn local(&mut self, root: usize, name: &CStr, action: Local) -> Result<()> {
        if let Some(button) = self.w.button(root, name)? {
            self.w.enabled(button, true)?;
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(action));
        }
        Ok(())
    }
    fn choice(&mut self, root: usize, name: &CStr, c: &Choice) -> Result<()> {
        self.choice_with_help(root, name, c, c)
    }
    fn choice_with_help(&mut self, root: usize, name: &CStr, c: &Choice, tip: &impl HoverSource) -> Result<()> {
        if let Some(b) = self.w.button(root, name)? {
            self.tips.tip(b.0, tip);
            self.w.enabled(b, c.command.is_some())?;
            self.bind_choice(b.0, c, None);
        }
        Ok(())
    }
    fn bind_choice(&mut self, button: usize, c: &Choice, hide: Option<usize>) {
        let Some(command) = &c.command else { return };
        let intent = match hide.filter(|&child| child != 0) {
            Some(child) => Intent::Select { child, actor: self.actor, command: command.clone(), prompt: c.prompt.clone() },
            None => match &c.prompt {
                Some(prompt) => Intent::Prompt(self.actor, command.clone(), prompt.clone()),
                None => Intent::Order(self.actor, command.clone()),
            },
        };
        self.wanted.insert(DisplayedObjectId::from_addr(button), intent);
    }
    fn shield(&mut self, root: usize, name: &CStr, country: Option<Tag>, tooltip: &impl HoverSource) -> Result<()> {
        if let Some(b) = self.w.button(root, name)? {
            if let Some(tag) = country {
                if self.w.country_shield(self.idler, b, tag, true)? {
                    self.tips.tip(b.0, tooltip);
                    self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Local(if tag.normal() { Local::Diplomacy(tag) } else { Local::Noop }));
                    return Ok(());
                }
            }
            self.w.visible(b.0, false)?;
        }
        Ok(())
    }

    fn row_shield(&mut self, root: usize, name: &CStr, country: Option<Tag>, tooltip: &impl HoverSource) -> Result<()> {
        if let Some(button) = self.w.button(root, name)? {
            if let Some(tag) = country {
                if self.w.row_country_shield(self.idler, root, button, tag, true)? {
                    self.tips.tip(button.0, tooltip);
                    self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(if tag.normal() { Local::Diplomacy(tag) } else { Local::Noop }));
                    return Ok(());
                }
            }
            self.w.row_scripted(root, button.0, false)?;
        }
        Ok(())
    }

    fn strip(&mut self, root: usize, slots: &[Slot]) -> Result<()> {
        let glow = self.w.icon(root, c"hre_strip_glow")?;
        let mut lit = false;
        let mut revolution = None;
        for index in 1..=8 {
            // Every slot is already anchored by the effective definition.
            // Move only the shared overlay to the active button's resolved
            // position, preserving nonuniform and right-oriented layouts.
            let name = CString::new(format!("f_button_{index}")).unwrap();
            let bg = CString::new(format!("menubar_floating_bg_{index}")).unwrap();
            let number = CString::new(format!("floating_number_{index}")).unwrap();
            let button = self.w.button(root, &name)?;
            let slot = slot_at(slots, index, button.is_some());
            if let Some(icon) = self.w.icon(root, &bg)? {
                self.w.visible(icon.0, slot.is_some())?
            }
            if let Some(field) = self.w.label(root, &number)? {
                let value = slot.filter(|s| !s.number.is_empty());
                self.w.visible(field.0, value.is_some())?;
                if let Some(s) = value {
                    self.w.text(field, s.number.as_bytes())?;
                    self.tips.tip(field.0, s)
                }
            }
            let Some(button) = button else { continue };
            self.w.visible(button.0, slot.is_some())?;
            let kind = slot.map_or(0, |s| strip_kind(s.kind));
            self.w.m.write(button.0 + KIND, &kind.to_ne_bytes())?;
            let Some(s) = slot else { continue };
            let shortcut = ["", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"][kind as usize];
            if !shortcut.is_empty() {
                eu4_harmony_core_native::game_string::with_string(self.w.m, shortcut.as_bytes(), |s| {
                    self.w.set(button.0, SET_BUTTON_SHORTCUT, &[button.0, s])
                })?;
            }
            self.w.button_frame(button, s.frame)?;
            self.tips.tip(button.0, s);
            if let StripKind::Revolution { target, center } = s.kind {
                revolution = Some((target, center, s));
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Revolution { target, center }));
            } else if let Some(v) = view(s.kind) {
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Toggle(v)));
            }
            if s.kind == StripKind::Panel(Window::Empire) {
                if let Some(icon) = glow {
                    self.w.set(icon.0, GuiElement::PLACE, &[icon.0, packed(placed(self.w, button.0)?)])?;
                    self.tips.tip(icon.0, s);
                    lit = s.glow;
                }
            }
        }
        if let Some(icon) = glow {
            self.w.visible(icon.0, lit)?
        }
        self.icon(root, c"revolution_flag", revolution.is_some(), &GameText::empty())?;
        if let Some((target, center, slot)) = revolution {
            self.shield(root, c"revolution_flag", Some(target), slot)?;
            if let Some(flag_btn) = self.w.button(root, c"revolution_flag")? {
                self.w.enabled(flag_btn, true)?;
                self.wanted.insert(DisplayedObjectId::from_addr(flag_btn.0), Intent::Local(Local::Revolution { target, center }));
            }
        } else {
            self.shield(root, c"revolution_flag", None, &GameText::empty())?;
        }
        eu4_harmony_core_native::objects::campaign::functions::STRIP_LAYOUT.call(self.w.m, [self.idler])?;
        Ok(())
    }
    fn page(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let empty = GameText::empty();
        let tip = |name| field(&p.tips, name);
        let ruler = p.ruler.or_else(|| {
            let title = tip(Field::Ruler);
            (!title.is_empty()).then_some(Tag(eu4_harmony_core_native::objects::RouteOptions::NO_TAG))
        });
        for (action, choice) in &p.actions {
            self.choice(
                root,
                match action {
                    Action::ResetDebate => c"reset_button",
                    Action::GoldenEra => c"golden_age",
                    Action::OfficialLeague => c"join_league_button",
                    Action::HereticLeague => c"join_heretic_league_button",
                    Action::JoinEmpire => c"join_button",
                    Action::LeaveEmpire => c"leave_button",
                    Action::AddAll => c"add_all_button",
                    Action::Dismantle => c"dismantel_button",
                    Action::Invest => c"invest_button",
                    Action::AppointCardinal => c"appoint_cardinal_button",
                    Action::Council => c"ecumenical_council_button",
                    Action::ReformReligion => c"reform_religion",
                    Action::Indulgence => c"buy_indulgence_button",
                },
                choice,
            )?;
        }
        match p.window {
            Window::Ages => {
                if !p.age_key.is_empty() {
                    if let Some(icon) = self.w.icon(root, c"picture")? {
                        let name = GameText::from_bytes([b"GFX_".as_slice(), p.age_key.as_bytes()].concat()).map_err(|_| "age sprite name too long")?;
                        sprite(self.w, icon.0, &name)?;
                    }
                }
                self.label(root, c"title", &p.title, &empty)?;
                for (icon, _) in &p.age_icons {
                    let Some(name) = icon.as_bytes().strip_prefix(b"icon_") else { continue };
                    let child = self.w.subwindow(root, name)?;
                    if child != 0 {
                        let active = p.age_key.as_bytes() == name;
                        self.w.window(child, active)?;
                        if active {
                            for (name, help) in &p.age_icons {
                                let name = CString::new(name.as_bytes()).map_err(|_| "invalid age icon name")?;
                                if let Some(icon) = self.w.icon(child, &name)? {
                                    self.tips.tip(icon.0, help);
                                }
                            }
                        }
                    }
                }
                if let Some(b) = self.w.button(root, c"golden_age")? {
                    self.w.visible(b.0, p.era == Era::Available)?
                }
                self.icon(root, c"in_golden_age_banner", p.era == Era::Active, &empty)?;
                self.icon(root, c"after_golden_age_banner", p.era == Era::Past, &empty)?;
                if let Some(label) = self.w.label(root, c"in_or_after_golden_age_text")? {
                    self.w.visible(label.0, p.era != Era::Available)?;
                    if p.era != Era::Available {
                        self.w.text(label, p.secondary.as_bytes())?;
                        self.tips.tip(label.0, tip(Field::GoldenEra));
                    }
                }
                self.icon(root, c"icon_absolutism", true, tip(Field::Absolutism))?;
                self.icon(root, c"icon_religious", true, tip(Field::ReligiousConflict))?;
                self.label(root, c"desc", &p.description, &empty)?;
                self.label(root, c"splendor", &p.value, &p.breakdown)?;
                self.list(h, root, p, Group::Objectives, b"objectives", b"age_objectives_entry")?;
                self.list(h, root, p, Group::Abilities, b"abilities", b"age_ability_entry")?;
            }
            Window::Empire | Window::Celestial => {
                self.shield(root, c"emperor_shield", ruler, tip(Field::Ruler))?;
                self.label(root, c"influence_value", &p.value, tip(Field::Influence))?;
                self.label(root, c"influence_growth", &p.growth, &p.breakdown)?;
                if p.window == Window::Celestial {
                    self.celestial(root, p, h)?;
                } else {
                    self.empire(root, p, h)?;
                }
            }
            Window::Factions => self.list(h, root, p, Group::Factions, b"factions_listbox", b"faction_entry")?,
            Window::GreatPowers | Window::Natives => self.powers(root, p, h)?,
            Window::Papacy => self.papal(root, p, h)?,
            Window::Blessings | Window::ReligiousReforms => self.religion(root, p, h)?,
            Window::TriggeredModifiers => self.triggered_modifiers(root, p, h)?,
            Window::CountryHistory => self.country_history(root, p, h)?,
            Window::Parliament => {
                self.label(root, c"title", &p.breakdown, &empty)?;
                for name in [c"chance_to_end", c"chance_to_end_label", c"chance_to_win", c"chance_to_win_label", c"current_issue", c"current_issue_effect"] {
                    if let Some(label) = self.w.label(root, name)? {
                        self.w.scripted(label.0, p.debating)?;
                    }
                }
                for name in [c"enacted_modifiers_effect", c"enacted_modifiers_label"] {
                    if let Some(label) = self.w.label(root, name)? {
                        self.w.scripted(label.0, p.enacted)?;
                    }
                }
                for (name, show) in [(c"present_debate_slot", p.debating), (c"previous_debate_slot", p.enacted)] {
                    if let Some(icon) = self.w.icon(root, name)? {
                        self.w.scripted(icon.0, show)?;
                    }
                }
                if let Some(b) = self.w.button(root, c"start_issue")? {
                    self.w.scripted(b.0, !p.debating)?;
                    self.tips.tip(b.0, tip(Field::StartDebate));
                }
                self.label(root, c"current_issue", &p.title, &empty)?;
                self.label(root, c"current_issue_effect", &p.description, &empty)?;
                self.label(root, c"enacted_modifiers_label", &p.parliament.enacted_title, &empty)?;
                self.label(root, c"enacted_modifiers_effect", &p.parliament.enacted_effect, &empty)?;
                self.label(root, c"chance_to_win", &p.value, tip(Field::DebateWin))?;
                self.label(root, c"chance_to_end", &p.secondary, tip(Field::DebateEnd))?;
                for (name, help) in [(c"chance_to_win_label", Field::DebateWin), (c"chance_to_end_label", Field::DebateEnd)] {
                    if let Some(label) = self.w.label(root, name)? {
                        self.tips.tip(label.0, tip(help));
                    }
                }
                self.label(root, c"num_seats", &p.growth, &empty)?;
                self.list(h, root, p, Group::Seats, b"seats_listbox", b"seat_entry")?;
                self.child(h, root, p, Group::Issues)?;
            }
        }
        Ok(())
    }
    fn child(&mut self, h: &mut Host, parent: usize, p: &Page, group: Group) -> Result<()> {
        let issues = group == Group::Issues;
        let name: &'static [u8] = if issues { b"select_new_issue_window" } else { b"golden_bulls_window" };
        let child = self.w.subwindow(parent, name)?;
        if child == 0 {
            return Ok(());
        }
        let available = if issues {
            p.can_start
        } else {
            p.can_pick_bull && p.rows.iter().any(|r| r.group == group) && !p.rows.iter().any(|r| r.group == group && r.selected)
        };
        let trigger = if issues { c"start_issue" } else { c"pick_golden_bull_button" };
        if available {
            let show = issues || self.w.m.u8(child + GuiWindow::OPEN)? == 0;
            self.local(parent, trigger, Local::Child { parent, name, show })?;
        } else {
            if let Some(b) = self.w.button(parent, trigger)? {
                self.w.enabled(b, false)?
            }
            self.w.window(child, false)?;
        }
        if self.w.m.u8(child + GuiWindow::OPEN)? == 0 {
            return Ok(());
        }
        if issues {
            self.label(child, c"title", &p.parliament.picker_title, &GameText::empty())?;
            self.local(child, c"back", Local::Child { parent, name, show: false })?;
        } else if let Some(row) = p.rows.iter().find(|r| r.group == group) {
            self.label(child, c"bull_cost", &row.value, &GameText::empty())?;
        }
        if issues {
            self.list(h, child, p, group, b"list", b"new_issue_entry")
        } else {
            self.list(h, child, p, group, b"bull_list", b"golden_bull_entry")
        }
    }
    fn grid<'a>(&mut self, h: &mut Host, root: usize, name: &[u8], template: &[u8], rows: impl Iterator<Item = &'a Row>) -> Result<()> {
        let grid = self.w.grid(root, name)?;
        if grid == 0 {
            return Ok(());
        }
        let rows = rows.collect::<Vec<_>>();
        let keys = rows.iter().map(|r| r.key).collect();
        let live = h.grids.entry(grid).or_default().update(self.w, grid, template, keys)?;
        for (at, row) in live.into_iter().zip(rows) {
            if at == 0 {
                continue;
            }
            if row.group == Group::Reforms {
                self.reform_entry(at, row)?;
            } else {
                self.row(root, at, row)?
            }
        }
        Ok(())
    }
    fn overlap(&mut self, h: &mut Host, root: usize, p: &Page, group: Group, name: &CStr, template: &[u8]) -> Result<()> {
        let at = self.w.overlapping_box(root, name)?;
        if at == 0 {
            return Ok(());
        }
        let rows = || p.rows.iter().filter(|r| r.group == group);
        let keys = rows().map(|r| r.key).collect();
        let live = h.overlaps.entry(at).or_default().update(self.w, at, template, keys)?;
        for (at, row) in live.into_iter().zip(rows()) {
            self.row(root, at, row)?
        }
        Ok(())
    }
    fn list(&mut self, h: &mut Host, root: usize, p: &Page, group: Group, name: &[u8], template: &[u8]) -> Result<()> {
        let w = self.w;
        let at = w.listbox(root, name)?;
        if at == 0 || w.m.ptr(at)? != w.m.at(classes::LIST_BOX) {
            return Ok(());
        }
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
        let list = h.lists.entry(at).or_insert_with(|| ManagedList::new(GuiListBox::from_addr(at).unwrap()));
        let rows = || p.rows.iter().filter(|r| r.group == group);
        let keys = rows().map(|r| r.key).collect::<Vec<_>>();
        for (live, row) in list.update(w, manager, template, &keys)?.iter().zip(rows()) {
            self.row(root, live.root.addr(), row)?;
        }
        Ok(())
    }
    fn row(&mut self, parent: usize, root: usize, row: &Row) -> Result<()> {
        let empty = GameText::empty();
        let help = &row.choice;
        if matches!(row.group, Group::Objectives | Group::Abilities) {
            if let Some(icon) = self.w.icon(root, c"icon")? {
                sprite(self.w, icon.0, &row.sprite)?
            }
            if row.group == Group::Abilities {
                if let Some(button) = self.w.button(root, c"button")? {
                    sprite(self.w, button.0, &row.sprite)?
                }
            }
        }
        match row.group {
            Group::Objectives => {
                self.label(root, c"name", &row.name, &empty)?;
                self.label(root, c"desc", &row.detail, &empty)?;
                self.label(root, c"progress_text", &row.value, &empty)?;
                if let Some(bar) = self.w.icon(root, c"progress")? {
                    self.w.frame(FrameTarget::Icon(bar), i32::from(row.progress))?;
                    self.tips.tip(bar.0, help);
                }
                self.icon(root, c"progress_overlay", true, help)?;
                if let Some(icon) = self.w.icon(root, c"icon")? {
                    self.w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected)])?;
                    self.tips.tip(icon.0, help);
                }
            }
            Group::Abilities => {
                let available = row.choice.command.is_some();
                if let Some(b) = self.w.button(root, c"button")? {
                    self.w.row_scripted(root, b.0, !row.selected)?;
                    if row.selected {
                        self.w.enabled(b, true)?;
                    } else {
                        self.choice(root, c"button", help)?;
                    }
                }
                for (name, show) in [(c"can_unlock", available), (c"cannot_unlock", row.applicable && !row.selected && !available)] {
                    if let Some(icon) = self.w.icon(root, name)? {
                        self.w.row_scripted(root, icon.0, show)?;
                        if show {
                            self.tips.tip(icon.0, help);
                        }
                    }
                }
                if let Some(icon) = self.w.icon(root, c"icon")? {
                    self.w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected)])?;
                    self.tips.tip(icon.0, help);
                }
            }
            Group::Issues => self.issue_row(parent, root, row)?,
            Group::Seats => self.seat_row(root, row)?,
            Group::Factions => {
                let tip = |key| field(&row.tips, key);
                self.label(root, c"faction_label", &row.name, &empty)?;
                self.label(root, c"faction_info", &row.detail, &empty)?;
                self.label(root, c"faction_value", &row.value, tip(Field::Influence))?;
                for (name, prefix) in [(c"faction_icon", b"GFX_faction_".as_slice()), (c"faction_bg", b"GFX_faction_bg_")] {
                    if let Some(icon) = self.w.icon(root, name)? {
                        let key = GameText::from_bytes([prefix, row.sprite.as_bytes()].concat()).map_err(|_| "faction sprite name too long")?;
                        sprite(self.w, icon.0, &key)?;
                        if name == c"faction_icon" {
                            self.tips.tip(icon.0, tip(Field::FactionIcon));
                        }
                    }
                }
                if let Some(circle) = self.w.icon(root, c"faction_circle")? {
                    self.w.frame(FrameTarget::Icon(circle), if row.selected { 2 } else { 1 })?;
                }
                if let Some(arrow) = self.w.icon(root, c"faction_arrow")? {
                    self.w.frame(FrameTarget::Icon(arrow), i32::from(row.progress))?;
                    self.tips.tip(arrow.0, tip(Field::FactionChange));
                }
                self.choice(root, c"faction_boost", &row.choice)?;
            }
            Group::Ranking | Group::Hegemons | Group::Federation | Group::Advancements | Group::TribalDevelopment => self.powers_row(root, row)?,
            Group::Bulls => self.bull_row(parent, root, row)?,
            Group::Cardinals | Group::Actions | Group::Concessions | Group::CouncilPosition(_) | Group::CouncilSupport(_) | Group::CouncilConcessions(_) => {
                self.papal_row(root, row)?
            }
            Group::Reforms | Group::Tributaries | Group::Decrees => self.celestial_row(root, row)?,
            Group::Incidents | Group::PastIncidents | Group::Members | Group::Electors | Group::FreeCities | Group::League | Group::Heretics => {
                self.empire_row(root, row)?
            }
            Group::Blessings | Group::AvailableBlessings | Group::HolySites | Group::ReligiousReforms => self.religion_row(parent, root, row)?,
            Group::TriggeredModifiers | Group::CountryHistory => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_delayed_only_tip_survives_projection_without_a_command() {
        let delayed = GameText::from_bytes(b"detail").unwrap();
        let choice = Choice { delayed: delayed.clone(), ..Choice::default() };
        let tips = [(Field::ReformToggle, Tip::new(GameText::empty(), delayed))];
        assert!(!choice.hover().is_empty());
        assert_eq!(field(&tips, Field::ReformToggle).hover(), choice.hover());
        assert!(field(&tips, Field::Enacted).hover().is_empty());
    }

    #[test]
    fn native_and_religious_reform_buttons_use_distinct_shortcuts() {
        assert_eq!(strip_kind(StripKind::Panel(Window::Natives)), 4);
        assert_eq!(strip_kind(StripKind::ReligiousReforms), 5);
        assert_eq!(strip_kind(StripKind::Panel(Window::Parliament)), 6);
        assert_eq!(strip_kind(StripKind::Revolution { target: Tag(0), center: None }), 9);
    }

    #[test]
    fn the_glow_follows_the_empire_to_its_new_anchor() {
        let new = |w| Slot {
            kind: StripKind::Panel(w),
            frame: 1,
            number: GameText::empty(),
            main_tooltip: GameText::empty(),
            delayed_tooltip: GameText::empty(),
            glow: w == Window::Empire,
        };
        let mut slots = vec![new(Window::Papacy), new(Window::Empire)];
        assert!(slot_at(&slots, 2, true).unwrap().glow);
        assert!(!slot_at(&slots, 1, true).unwrap().glow);
        slots.remove(0);
        assert!(slot_at(&slots, 1, true).unwrap().glow);
        assert!(slot_at(&slots, 1, false).is_none());
        assert!(slot_at(&slots, 2, true).is_none());
        assert!(slot_at(&slots, 0, true).is_none());
        assert!(slot_at(&vec![new(Window::Papacy); 9], 9, true).is_none());
    }
    #[test]
    fn negative_right_anchored_coordinates_keep_their_sign_bits() {
        let position = GuiPos::from_raw([-935, -46]);
        let packed = packed(position);
        assert_eq!(packed as i32, -935);
        assert_eq!((packed >> 32) as i32, -46);
    }
}
