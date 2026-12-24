use super::panels::widgets::FrameTarget;
use super::*;
pub(super) const SET_BUTTON_SHORTCUT: usize = 0x318;
pub(super) const SET_MECHANIC_SPRITE: usize = 0x2b0;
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
    let mut pass = Pass { w, idler, wanted: BTreeMap::new(), tips: BTreeMap::new(), actor: lease.root().viewer.seen_as() };
    match query {
        Query::Strip => pass.strip(
            root,
            match data {
                Some(Snapshot::Strip(slots)) => slots,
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
        Query::Empty => return Ok(()),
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
        StripKind::ReligiousReforms => 5,
        StripKind::Panel(Window::Parliament) => 6,
        StripKind::Blessings => 7,
        StripKind::Panel(Window::Celestial) => 8,
        StripKind::Revolution(_) => 9,
        StripKind::Panel(Window::Ages | Window::GreatPowers) => 0,
    }
}

trait Help {
    fn hover(&self) -> HoverContent;
}
impl Help for Slot {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.main_tooltip.clone(), self.delayed_tooltip.clone())
    }
}
impl Help for GameText {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.clone(), GameText::empty())
    }
}
impl Help for Tip {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.main.clone(), self.delayed.clone())
    }
}
impl Help for Choice {
    fn hover(&self) -> HoverContent {
        HoverContent::new(self.tooltip.clone(), self.delayed.clone())
    }
}
fn field(tips: &[(Field, Tip)], key: Field) -> &Tip {
    static EMPTY: std::sync::LazyLock<Tip> = std::sync::LazyLock::new(Tip::default);
    tips.iter().find(|(name, _)| *name == key).map_or(&*EMPTY, |(_, tip)| tip)
}

impl Pass<'_> {
    fn tip(&mut self, element: usize, help: &impl Help) {
        let content = help.hover();
        if element != 0 && !content.is_empty() {
            self.tips.insert(DisplayedObjectId::from_addr(element), content);
        }
    }
    fn label(&mut self, root: usize, name: &CStr, text: &GameText, tip: &impl Help) -> Result<()> {
        if let Some(label) = self.w.label(root, name)? {
            self.w.text(label, text.as_bytes())?;
            self.tip(label.0, tip)
        }
        Ok(())
    }
    fn icon(&mut self, root: usize, name: &CStr, show: bool, tip: &impl Help) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            self.w.visible(icon.0, show)?;
            if show {
                self.tip(icon.0, tip)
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
    fn choice_with_help(&mut self, root: usize, name: &CStr, c: &Choice, tip: &impl Help) -> Result<()> {
        if let Some(b) = self.w.button(root, name)? {
            self.tip(b.0, tip);
            self.w.enabled(b, c.command.is_some())?;
            if let Some(command) = &c.command {
                self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Order(self.actor, command.clone()));
            }
        }
        Ok(())
    }
    fn shield(&mut self, root: usize, name: &CStr, country: Option<Tag>, tooltip: &impl Help) -> Result<()> {
        if let Some(b) = self.w.button(root, name)? {
            if let Some(tag) = country {
                if self.w.country_shield(self.idler, b, tag, false)? {
                    self.tip(b.0, tooltip);
                    return Ok(());
                }
            }
            self.w.visible(b.0, false)?;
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
                    self.tip(field.0, s)
                }
            }
            let Some(button) = button else { continue };
            self.w.visible(button.0, slot.is_some())?;
            let kind = slot.map_or(0, |s| strip_kind(s.kind));
            let shortcut = ["", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"][kind as usize];
            eu4_harmony_core_native::game_string::with_string(self.w.m, shortcut.as_bytes(), |s| self.w.set(button.0, SET_BUTTON_SHORTCUT, &[button.0, s]))?;
            self.w.m.write(button.0 + KIND, &kind.to_ne_bytes())?;
            let Some(s) = slot else { continue };
            self.w.button_frame(button, s.frame)?;
            if let StripKind::Revolution(tag) = s.kind {
                revolution = Some(tag);
            }
            self.tip(button.0, s);
            if let Some(v) = view(s.kind) {
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Toggle(v)));
            }
            if s.kind == StripKind::Panel(Window::Empire) {
                if let Some(icon) = glow {
                    self.w.set(icon.0, GuiElement::PLACE, &[icon.0, packed(placed(self.w, button.0)?)])?;
                    self.tip(icon.0, s);
                    lit = s.glow;
                }
            }
        }
        if let Some(icon) = glow {
            self.w.visible(icon.0, lit)?
        }
        self.icon(root, c"revolution_flag", revolution.is_some(), &GameText::empty())?;
        self.shield(root, c"revolution_flag", revolution, &GameText::empty())?;
        eu4_harmony_core_native::objects::campaign::functions::STRIP_LAYOUT.call(self.w.m, [self.idler])?;
        Ok(())
    }
    fn page(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let empty = GameText::empty();
        let tip = |name| field(&p.tips, name);
        let ruler = p.ruler.or_else(|| {
            let title = tip(Field::Ruler);
            (!title.main.is_empty() || !title.delayed.is_empty()).then_some(Tag(eu4_harmony_core_native::objects::RouteOptions::NO_TAG))
        });
        for (action, choice) in &p.actions {
            self.choice(
                root,
                match action {
                    Action::GoldenEra => c"golden_age",
                    Action::OfficialLeague => c"join_league_button",
                    Action::HereticLeague => c"join_heretic_league_button",
                    Action::Revoke => c"revoke_reform",
                    Action::Invest => c"invest_button",
                    Action::Council => c"ecumenical_council_button",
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
                                    self.tip(icon.0, help);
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
                        self.tip(label.0, tip(Field::GoldenEra));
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
                self.label(root, c"influence_value", &p.value, &p.breakdown)?;
                self.label(root, c"influence_growth", &p.growth, &p.breakdown)?;
                if p.window == Window::Celestial {
                    self.label(root, c"emperor_label", &p.title, &empty)?;
                    self.icon(root, c"benefits_icon", true, tip(Field::Benefits))?;
                    self.icon(root, c"diplomatic_actions_icon", true, tip(Field::DiplomaticActions))?;
                    self.list(h, root, p, Group::Tributaries, b"tributary_shield_box", b"CoreShieldItem")?;
                    self.label(root, c"meritocracy_value", &p.secondary, &empty)?;
                    self.list(h, root, p, Group::Reforms, b"decisions_listbox", b"celestial_decision_entry")?;
                    self.list(h, root, p, Group::Decrees, b"decree_listbox", b"celestial_decree_entry")?;
                } else {
                    self.empire(root, p, h)?;
                }
            }
            Window::Factions => self.list(h, root, p, Group::Factions, b"factions_listbox", b"faction_entry")?,
            Window::GreatPowers => {
                for (name, key) in [
                    (c"great_power_rank_sort", Field::Rank),
                    (c"great_power_name_sort", Field::Name),
                    (c"great_power_rating_sort", Field::Rating),
                    (c"great_power_development_sort", Field::Development),
                    (c"great_power_tech_cost_sort", Field::Tech),
                ] {
                    if let Some(icon) = self.w.icon(root, name)? {
                        self.tip(icon.0, tip(key));
                    }
                }
                if let Some(label) = self.w.label(root, c"great_power_name_label")? {
                    self.tip(label.0, tip(Field::Name));
                }
                self.list(h, root, p, Group::Ranking, b"gp_list", b"gp_entry")?;
            }
            Window::Papacy => {
                self.shield(root, c"controller_shield", ruler, tip(Field::Ruler))?;
                if let Some(b) = self.w.button(root, c"pick_golden_bull_button")? {
                    self.tip(b.0, tip(Field::PickBull));
                }
                self.label(root, c"influence_value", &p.value, &empty)?;
                self.label(root, c"curia_treasury_value", &p.secondary, &empty)?;
                self.label(root, c"reform_desire_value", &p.growth, &empty)?;
                for (state, list) in [
                    (Council::Absent, b"active_cardinal_list".as_slice()),
                    (Council::Active, b"active_cardinal_list_with_council"),
                    (Council::Finished, b"active_cardinal_list_with_finished_council"),
                ] {
                    let at = self.w.listbox(root, list)?;
                    if at != 0 {
                        self.w.visible(at, p.council == state)?;
                        if p.council == state {
                            self.list(h, root, p, Group::Cardinals, list, b"cardinal_window")?
                        }
                    }
                }
                let active = p.rows.iter().find(|r| r.group == Group::Bulls && r.selected);
                self.label(root, c"picked_bull_label", active.map_or(&empty, |r| &r.name), &empty)?;
                if let Some(icon) = self.w.icon(root, c"picked_golden_bull_icon")? {
                    self.w.visible(icon.0, active.is_some())?;
                    if let Some(row) = active {
                        sprite(self.w, icon.0, &row.sprite)?;
                        self.tip(icon.0, &row.choice);
                    }
                }
                self.child(h, root, p, Group::Bulls)?;
                self.grid(h, root, b"action_gridbox", b"papacy_action", p.rows.iter().filter(|r| r.group == Group::Actions))?;
            }
            Window::Parliament => {
                self.label(root, c"current_issue", &p.title, &p.description)?;
                self.label(root, c"current_issue_effect", &p.description, &empty)?;
                self.label(root, c"chance_to_win", &p.value, &empty)?;
                self.label(root, c"chance_to_end", &p.secondary, &empty)?;
                self.label(root, c"num_seats", &p.growth, &empty)?;
                self.list(h, root, p, Group::Seats, b"seats_listbox", b"seat_entry")?;
                self.child(h, root, p, Group::Issues)?;
            }
            Window::Natives => {
                let advances = self.w.subwindow(root, b"federation_advancement")?;
                if advances != 0 {
                    self.icon(advances, c"unified_federation_icon", p.unified, &empty)?;
                    self.icon(advances, c"advancement_icon", !p.unified, &empty)?;
                    for (name, show) in [(c"unified_federation_text", p.unified), (c"advancements", !p.unified)] {
                        if let Some(label) = self.w.label(advances, name)? {
                            self.w.scripted(label.0, show)?;
                        }
                    }
                    self.grid(h, advances, b"gridbox", b"federation_advancement_entry", p.rows.iter().filter(|r| r.group == Group::Advancements))?;
                }
                let fed = self.w.subwindow(root, b"federation")?;
                if fed != 0 {
                    let absent = p.ruler.is_none();
                    for (name, show) in [(c"unified_federation_text", p.unified), (c"no_federation_text", absent && !p.unified), (c"federation", absent)] {
                        if let Some(label) = self.w.label(fed, name)? {
                            self.w.scripted(label.0, show)?;
                        }
                    }
                    self.overlap(h, fed, p, Group::Federation, c"federation_members_box", b"CoreShieldItem")?;
                    self.label(fed, c"federation_name", &p.title, &p.breakdown)?;
                    self.icon(fed, c"cohesion_progress", p.ruler.is_some(), &p.value)?;
                    if let Some(bar) = self.w.icon(fed, c"cohesion_progress")? {
                        self.w.frame(FrameTarget::Icon(bar), i32::from(p.cohesion))?;
                    }
                    self.icon(fed, c"cohesion_progress_frame", p.ruler.is_some(), &p.value)?;
                    self.shield(fed, c"federation_leader", p.ruler, &p.title)?;
                }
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
        let available = (issues || p.can_pick_bull) && p.rows.iter().any(|r| r.group == group) && !p.rows.iter().any(|r| r.group == group && r.selected);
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
        if issues {
            self.local(child, c"back", Local::Child { parent, name, show: false })?;
        } else if let Some(row) = p.rows.iter().find(|r| r.group == group) {
            self.label(child, c"bull_cost", &row.value, &row.choice)?;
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
                if let Some(b) = self.w.button(at, c"reform_button")? {
                    sprite(self.w, b.0, &row.sprite)?
                }
                self.choice(at, c"reform_button", &row.choice)?;
                self.choice_with_help(at, c"reform_checkbox", &row.choice, field(&row.tips, Field::ReformToggle))?;
                self.icon(at, c"reform_selected_frame", row.selected, &row.choice)?;
                if template == b"hre_reform_entry" {
                    self.label(at, c"name", &row.name, &row.choice)?
                }
            } else {
                self.row(at, row)?
            }
        }
        Ok(())
    }
    fn empire(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        for (name, key, show, enabled) in [
            (c"join_button", Field::Join, !p.is_member, p.can_change_membership),
            (c"leave_button", Field::Leave, p.is_member, p.can_change_membership),
            (c"add_all_button", Field::AddAll, true, p.can_add),
            (c"dismantel_button", Field::Dismantle, true, p.can_dismantle),
        ] {
            if let Some(b) = self.w.button(root, name)? {
                self.w.visible(b.0, show)?;
                if show {
                    self.w.enabled(b, enabled)?;
                    self.tip(b.0, field(&p.tips, key));
                }
            }
        }
        for (name, action) in [(c"join_league_button", Action::OfficialLeague), (c"join_heretic_league_button", Action::HereticLeague)] {
            if let Some(button) = self.w.button(root, name)? {
                self.w.visible(button.0, p.actions.iter().any(|(a, _)| *a == action))?;
            }
        }
        self.grid(h, root, b"hre_electors", b"hre_elector", p.rows.iter().filter(|r| r.group == Group::Electors))?;
        for (name, group) in [
            (b"hre_members".as_slice(), Group::Members),
            (b"hre_free_cities", Group::FreeCities),
            (b"hre_league", Group::League),
            (b"hre_heretic_league", Group::Heretics),
        ] {
            if let Some(wrapper) = grid::wrapper(self.w, root, name)? {
                self.grid(h, wrapper, b"gridbox", b"hre_member", p.rows.iter().filter(|r| r.group == group))?;
            }
        }
        let mut branches = BTreeMap::<&[u8], Vec<&Row>>::new();
        for r in p.rows.iter().filter(|r| r.group == Group::Reforms) {
            let branch = if r.branch.is_empty() { b"nodlc".as_slice() } else { r.branch.as_bytes() };
            branches.entry(branch).or_default().push(r);
        }
        let advanced = branches.keys().any(|&b| b != b"nodlc");
        for (name, show) in [(b"emepror_feature_window".as_slice(), advanced), (b"feature_window", !advanced)] {
            let child = self.w.subwindow(root, name)?;
            if child == 0 {
                continue;
            }
            self.w.window(child, show)?;
            if !show {
                continue;
            }
            if advanced {
                self.label(child, c"incident_label", &p.description, &p.secondary)?;
                if let Some(label) = self.w.label(child, c"no_incidents_label")? {
                    self.w.visible(label.0, p.description.is_empty())?
                }
                self.overlap(h, child, p, Group::Incidents, c"incident_options", b"incident_option_entry")?;
            }
            let template = if advanced { b"hre_reform_entry_emperor".as_slice() } else { b"hre_reform_entry" };
            for (&branch, rows) in &branches {
                let grid = [b"reform_container_".as_slice(), branch].concat();
                self.grid(h, child, &grid, template, rows.iter().copied())?;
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
            self.row(at, row)?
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
            self.row(live.root.addr(), row)?;
        }
        Ok(())
    }
    fn row(&mut self, root: usize, row: &Row) -> Result<()> {
        let empty = GameText::empty();
        let help = &row.choice;
        let tip = |name| field(&row.tips, name);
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
                    self.tip(bar.0, help);
                }
                self.icon(root, c"progress_overlay", !row.selected, help)?;
                if let Some(icon) = self.w.icon(root, c"icon")? {
                    self.w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected)])?;
                    self.tip(icon.0, help);
                }
            }
            Group::Abilities => {
                self.choice(root, c"button", &row.choice)?;
                self.icon(root, c"can_unlock", row.choice.command.is_some(), help)?;
                self.icon(root, c"cannot_unlock", !row.selected && row.choice.command.is_none(), help)?;
                self.icon(root, c"icon", true, help)?;
            }
            Group::Advancements => {
                if let Some(icon) = self.w.icon(root, c"icon")? {
                    sprite(self.w, icon.0, &row.sprite)?;
                    self.w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected)])?;
                    self.tip(icon.0, help);
                }
                self.choice(root, c"button", &row.choice)?;
            }
            Group::Ranking => {
                self.shield(root, c"shield", row.country, help)?;
                self.label(root, c"name", &row.name, help)?;
                self.label(root, c"rank", &row.rank, &empty)?;
                self.label(root, c"rating", &row.value, tip(Field::Rating))?;
                self.label(root, c"development", &row.detail, tip(Field::Development))?;
                self.label(root, c"tech", &row.tech, tip(Field::Tech))?;
            }
            Group::Issues => {
                self.label(root, c"name", &row.name, help)?;
                self.choice(root, c"select_button", &row.choice)?
            }
            Group::Seats => {
                self.label(root, c"province", &row.name, help)?;
                self.icon(root, c"seat_banner", row.selected, help)?;
                self.choice(root, c"bribe_button", &row.choice)?;
            }
            Group::Factions => {
                self.label(root, c"faction_value", &row.value, help)?;
                self.label(root, c"faction_info", &row.name, help)?;
                self.choice(root, c"faction_boost", &row.choice)?;
            }
            Group::Decrees => {
                self.choice(root, c"select_button", &row.choice)?;
                self.icon(root, c"decree_button_seal", row.selected, help)?;
                self.icon(root, c"decree_button_check", row.selected, help)?;
            }
            Group::Reforms => {
                self.label(root, c"title", &row.name, help)?;
                self.choice(root, c"select_button", &row.choice)?;
                self.icon(root, c"enacted_decision", row.selected, tip(Field::Enacted))?;
            }
            Group::Incidents => {
                self.choice(root, c"select_button", &row.choice)?;
                self.choice(root, c"checkbox", &row.choice)?;
                if let Some(b) = self.w.button(root, c"checkbox")? {
                    self.w.button_frame(b, 1 + i32::from(row.selected))?
                }
                self.label(root, c"support", &row.value, help)?;
            }
            Group::Tributaries | Group::Federation => self.shield(root, c"CoreShieldButton", row.country, &row.name)?,
            Group::Actions => self.choice(root, c"action_button", &row.choice)?,
            Group::Electors => {
                self.shield(root, c"elector_shield", row.country, &row.name)?;
                self.shield(root, c"elector_vote_shield", row.target, help)?;
                self.label(root, c"relation", &row.value, help)?;
            }
            Group::Cardinals => {
                self.shield(root, c"cardinal_vote_shield", row.country, help)?;
                self.label(root, c"number_of_cardinals", &row.rank, tip(Field::Count))?;
                self.label(root, c"influence", &row.value, tip(Field::Influence))?;
                self.label(root, c"invested", &row.detail, tip(Field::Invested))?;
                self.label(root, c"chance_of_pope", &row.tech, tip(Field::Chance))?;
            }
            Group::League | Group::Heretics | Group::Members | Group::FreeCities => self.shield(root, c"member_shield", row.country, &row.name)?,
            Group::Bulls => {
                self.label(root, c"bull_name", &row.name, help)?;
                self.choice(root, c"bull_button", &row.choice)?;
            }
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
        assert_eq!(strip_kind(StripKind::Revolution(Tag(0))), 9);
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
