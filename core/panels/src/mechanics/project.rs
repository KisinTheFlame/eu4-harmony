pub(super) mod celestial;
pub(super) mod chronicle;
pub(super) mod imperial;
pub(super) mod papal;
pub(super) mod parliament;
mod powers;
pub(super) mod religion;
use super::*;
use crate::reconciler::{packed, ButtonNode, CheckboxNode, Click, HiddenEnablement, IconNode, LabelNode, ListSpec, RowSpec, Scope, TipSpec, Visibility};
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_domain::mechanics::{Council, Era, Field, Tip};
use eu4_harmony_core_native::objects::{gui::classes, GuiElement, GuiListBox, GuiManager};
use std::ffi::{CStr, CString};

pub(super) const SET_BUTTON_SHORTCUT: usize = 0x318;
pub(super) use panels::widgets::SPRITE as SET_MECHANIC_SPRITE;

type Mechanic<'a, 'm> = Scope<'a, 'm, Intent>;

pub(super) fn run(
    w: &WidgetPass,
    idler: usize,
    owner: usize,
    host: &mut Host,
    lease: &PublicationLease<'_>,
    query: &Query,
    data: Option<&Snapshot>,
) -> Result<()> {
    let context = lease.root();
    let mut scope = host.canvas.begin_pass(w, IdlerId::from_addr(idler))?;
    let root = scope.window().addr();
    match query {
        Query::Strip => scope.strip(match data {
            Some(Snapshot::Strip { slots, reforms }) => {
                panels::topbar::government_reforms(w, idler, *reforms)?;
                slots
            }
            _ => &[],
        })?,
        Query::Window(window) => {
            let close = if *window == Window::Ages {
                w.window(root, true)?;
                Local::Dismiss(owner)
            } else {
                Local::Close(view(StripKind::Panel(*window)).ok_or("missing mechanic view")?)
            };
            scope.paint_button(ButtonNode::local(c"close_button", close, TipSpec::Empty), |w, b| {
                if crate::host().read_element_shortcut_key(w.m, DisplayedObjectId::from_addr(b.0))?.is_empty() {
                    eu4_harmony_core_native::game_string::with_string(w.m, b"ESCAPE", |s| w.set(b.0, SET_BUTTON_SHORTCUT, &[b.0, s]))?;
                }
                Ok(())
            })?;
            if let Some(Snapshot::Window(page)) = data {
                if page.window == *window && page.actor == scope.actor() {
                    scope.page(page, &mut host.state)?;
                    w.refresh_scripted_host(root, page.actor, Tag(0x2d2d2d))?;
                }
            }
        }
        Query::Empty | Query::Hints(_) => return Ok(()),
    }
    w.check()?;
    host.canvas.commit_controls(Some(lease.sequence()), |button, intent| register(context, button, intent))
}

fn placed(w: &WidgetPass, object: usize) -> Result<GuiPos> {
    let mut xy = [0i32; 2];
    w.call(object, GuiElement::PLACED, &[object, xy.as_mut_ptr() as usize])?;
    Ok(GuiPos::from_raw(xy))
}

fn revolution_flag_offset(w: &WidgetPass) -> Result<GuiPos> {
    use eu4_harmony_core_native::objects::gui::positions::VALUE;
    let entry = crate::development::rows::template(w, b"revolution_flag_offset")?;
    if entry == 0 {
        return Ok(GuiPos::new(4, 5));
    }
    Ok(GuiPos::new(w.m.i32(entry + VALUE)?, w.m.i32(entry + VALUE + 4)?))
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

impl<'a> From<&'a Slot> for TipSpec<'a> {
    fn from(slot: &'a Slot) -> Self {
        (&slot.main_tooltip, &slot.delayed_tooltip).into()
    }
}
impl<'a> From<&'a Choice> for TipSpec<'a> {
    fn from(choice: &'a Choice) -> Self {
        (&choice.tooltip, &choice.delayed).into()
    }
}

fn field(tips: &[(Field, Tip)], key: Field) -> &Tip {
    static EMPTY: std::sync::LazyLock<Tip> = std::sync::LazyLock::new(Tip::default);
    tips.iter().find(|(name, _)| *name == key).map_or(&*EMPTY, |(_, tip)| tip)
}

fn choice_intent(actor: Tag, choice: &Choice) -> Option<Intent> {
    let command = choice.command.clone()?;
    Some(match &choice.prompt {
        Some(prompt) => Intent::Prompt(actor, command, prompt.clone()),
        None => Intent::Order(actor, command),
    })
}

fn click(intent: Option<Intent>) -> Click<Intent> {
    match intent {
        Some(intent) => Click::Action { enabled: true, intent },
        None => Click::Decorative { enabled: false },
    }
}

fn choice<'a>(name: &'a CStr, actor: Tag, choice: &'a Choice) -> ButtonNode<'a, Intent> {
    ButtonNode::new(name, click(choice_intent(actor, choice)), choice)
}

fn select(actor: Tag, choice: &Choice, child: HostWindowId, candidate: Option<Tag>) -> Option<Intent> {
    Some(Intent::Select { actor, command: choice.command.clone()?, prompt: choice.prompt.clone(), child, candidate })
}

fn shield<'a>(name: &'a CStr, country: Option<Tag>, tip: impl Into<TipSpec<'a>>) -> ButtonNode<'a, Intent> {
    let binding = country.map_or(Click::Inactive, |tag| Click::Bound(Intent::Local(if tag.normal() { Local::Diplomacy(tag) } else { Local::Noop })));
    ButtonNode::new(name, binding, tip).shield(country, true)
}

fn shown<'a>(name: &'a CStr, show: bool, tip: impl Into<TipSpec<'a>>) -> IconNode<'a> {
    IconNode::new(name, show.then(|| tip.into())).show(Visibility::Element(show))
}

impl<'m> Mechanic<'_, 'm> {
    fn host_id(&self) -> HostWindowId {
        HostWindowId::from_addr(self.window().addr())
    }

    fn strip(&mut self, slots: &[Slot]) -> Result<()> {
        let w = self.widgets();
        let mut glow = IconNode::new(c"hre_strip_glow", TipSpec::Empty).show(Visibility::Element(false));
        let mut revolution = None;
        for index in 1..=8 {
            // Move only the shared glow and revolution flag to their live button anchors.
            let name = CString::new(format!("f_button_{index}")).unwrap();
            let bg = CString::new(format!("menubar_floating_bg_{index}")).unwrap();
            let number = CString::new(format!("floating_number_{index}")).unwrap();
            let button = w.button(self.window().addr(), &name)?;
            let slot = slot_at(slots, index, button.is_some());
            self.image(shown(&bg, slot.is_some(), TipSpec::Empty))?;
            let value = slot.filter(|s| !s.number.is_empty());
            self.optional_label(&number, value.map(|s| &s.number), value)?;
            let Some(button) = button else { continue };
            let kind = slot.map_or(0, |s| strip_kind(s.kind));
            let mut rev_slot = None;
            let action = slot.and_then(|s| match s.kind {
                StripKind::Revolution { target, center } => {
                    rev_slot = Some((target, center, s));
                    Some(Local::Revolution { target, center })
                }
                kind => view(kind).map(Local::Toggle),
            });
            let binding = action.map_or(Click::Inactive, |action| Click::Bound(Intent::Local(action)));
            let mut node = ButtonNode::new(&name, binding, slot).show(Visibility::Element(slot.is_some()));
            node.frame = slot.map(|s| s.frame);
            self.button_at(button, node, |w, b| {
                w.m.write(b.0 + KIND, &kind.to_ne_bytes())?;
                let shortcut = ["", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"][kind as usize];
                if !shortcut.is_empty() {
                    eu4_harmony_core_native::game_string::with_string(w.m, shortcut.as_bytes(), |s| w.set(b.0, SET_BUTTON_SHORTCUT, &[b.0, s]))?;
                }
                Ok(())
            })?;
            if let Some((target, center, s)) = rev_slot {
                let [ax, ay] = placed(w, button.0)?.xy();
                let [ox, oy] = revolution_flag_offset(w)?.xy();
                revolution = Some((target, center, s, GuiPos::new(ax.wrapping_add(ox), ay.wrapping_add(oy))));
            }
            if let Some(s) = slot.filter(|s| s.kind == StripKind::Panel(Window::Empire)) {
                glow = IconNode::new(c"hre_strip_glow", s).show(Visibility::Element(s.glow));
                glow.position = Some(placed(w, button.0)?);
            }
        }
        self.image(glow)?;
        let mut rev_icon = shown(c"revolution_flag", revolution.is_some(), TipSpec::Empty);
        if let Some((_, _, _, pos)) = revolution {
            rev_icon.position = Some(pos);
        }
        self.image(rev_icon)?;
        if let Some((target, center, slot, pos)) = revolution {
            self.paint_button(ButtonNode::local(c"revolution_flag", Local::Revolution { target, center }, slot).country_button(target), |w, b| {
                w.set(b.0, GuiElement::PLACE, &[b.0, packed(pos)])
            })?;
        } else {
            self.button(shield(c"revolution_flag", None, TipSpec::Empty))?;
        }
        eu4_harmony_core_native::objects::campaign::functions::STRIP_LAYOUT.call(w.m, [self.idler().addr()])?;
        Ok(())
    }

    fn page(&mut self, p: &Page, state: &mut State) -> Result<()> {
        let tip = |name| field(&p.tips, name);
        for (action, option) in &p.actions {
            let name = match action {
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
            };
            self.button(choice(name, p.actor, option))?;
        }
        match p.window {
            Window::Ages => self.ages(p),
            Window::Empire | Window::Celestial => {
                let ruler = p.ruler.or_else(|| (!tip(Field::Ruler).is_empty()).then_some(Tag(eu4_harmony_core_native::objects::RouteOptions::NO_TAG)));
                self.button(shield(c"emperor_shield", ruler, tip(Field::Ruler)))?;
                self.label_tip(c"influence_value", &p.value, tip(Field::Influence))?;
                self.label_tip(c"influence_growth", &p.growth, &p.breakdown)?;
                if p.window == Window::Celestial {
                    self.celestial(p)
                } else {
                    self.empire(p, state.vote_sort)
                }
            }
            Window::Factions => self.entries(p, Group::Factions, ListSpec::list(b"factions_listbox"), b"faction_entry"),
            Window::GreatPowers | Window::Natives => self.powers(p),
            Window::Papacy => self.papal(p, state.cardinal_sort),
            Window::Blessings | Window::ReligiousReforms => self.religion(p),
            Window::TriggeredModifiers => self.triggered_modifiers(p, &mut state.textures),
            Window::CountryHistory => self.country_history(p),
            Window::Parliament => self.parliament(p),
        }
    }

    fn ages(&mut self, p: &Page) -> Result<()> {
        let tip = |name| field(&p.tips, name);
        if !p.age_key.is_empty() {
            let key = GameText::from_bytes([b"GFX_".as_slice(), p.age_key.as_bytes()].concat()).map_err(|_| "age sprite name too long")?;
            self.image(IconNode::new(c"picture", TipSpec::Empty).sprite(key.as_bytes()))?;
        }
        self.label(c"title", &p.title)?;
        for (icon, _) in &p.age_icons {
            let Some(name) = icon.as_bytes().strip_prefix(b"icon_") else { continue };
            if let Some(mut child) = self.subwindow(name, Some(p.age_key.as_bytes() == name))? {
                for (name, help) in &p.age_icons {
                    let name = CString::new(name.as_bytes()).map_err(|_| "invalid age icon name")?;
                    child.image(IconNode::new(&name, help))?;
                }
            }
        }
        self.button(ButtonNode::new(c"golden_age", Click::Inactive, TipSpec::Empty).show(Visibility::Element(p.era == Era::Available)))?;
        self.image(shown(c"in_golden_age_banner", p.era == Era::Active, TipSpec::Empty))?;
        self.image(shown(c"after_golden_age_banner", p.era == Era::Past, TipSpec::Empty))?;
        self.optional_label(c"in_or_after_golden_age_text", (p.era != Era::Available).then_some(&p.secondary), tip(Field::GoldenEra))?;
        self.image(shown(c"icon_absolutism", true, tip(Field::Absolutism)))?;
        self.image(shown(c"icon_religious", true, tip(Field::ReligiousConflict)))?;
        self.label(c"desc", &p.description)?;
        self.label_tip(c"splendor", &p.value, &p.breakdown)?;
        self.entries(p, Group::Objectives, ListSpec::list(b"objectives"), b"age_objectives_entry")?;
        self.entries(p, Group::Abilities, ListSpec::list(b"abilities"), b"age_ability_entry")
    }

    // The native window also closes on Escape. Read its open state when
    // computing the next action so we never reopen it on a later publication.
    fn picker(&mut self, name: &'static [u8], trigger: &CStr, available: bool, toggle: bool) -> Result<Option<Mechanic<'_, 'm>>> {
        let parent = self.host_id();
        let w = self.widgets();
        let Some(child) = GuiWindow::from_addr(w.subwindow(parent.addr(), name)?) else { return Ok(None) };
        let id = HostWindowId::from_addr(child.addr());
        let open = w.m.u8(id.addr() + GuiWindow::OPEN)? != 0;
        let mut next = if open && toggle { Subpanel::Open(id) } else { Subpanel::Closed };
        next.toggle(id);
        self.button(ButtonNode::new(trigger, click(available.then_some(Intent::Local(Local::Child { parent, name, next }))), TipSpec::Empty))?;
        if !available {
            w.window(id.addr(), false)?;
        }
        Ok((available && open).then(|| self.at_window(child)))
    }

    fn entries(&mut self, p: &Page, group: Group, list: ListSpec, template: &[u8]) -> Result<()> {
        let rows: Vec<_> = p.rows.iter().filter(|r| r.group == group).collect();
        let parent = self.host_id();
        self.rows(list, rows.iter().map(|r| RowSpec::new(r.key as usize, template)), |scope, i| {
            let row = rows[i];
            match group {
                Group::Objectives | Group::Abilities => scope.age_row(row),
                Group::Issues => scope.issue_row(parent, row),
                Group::Seats => scope.seat_row(row),
                Group::Factions => scope.faction(row),
                Group::Ranking | Group::Hegemons | Group::Federation | Group::Advancements => scope.powers_row(row),
                Group::Bulls => scope.bull_row(parent, row),
                Group::Actions | Group::Concessions | Group::CouncilSupport(_) | Group::CouncilConcessions(_) => scope.papal_row(row),
                Group::Reforms | Group::Decrees => scope.celestial_row(row),
                Group::Incidents | Group::PastIncidents | Group::Members | Group::FreeCities | Group::League | Group::Heretics => scope.empire_row(row),
                Group::Blessings | Group::AvailableBlessings | Group::HolySites | Group::ReligiousReforms => scope.religion_row(parent, row),
                _ => unreachable!(),
            }
        })
    }

    fn age_row(&mut self, row: &Row) -> Result<()> {
        let help = &row.choice;
        self.paint(IconNode::new(c"icon", help).sprite(row.sprite.as_bytes()), |w, icon| {
            w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(row.selected)])
        })?;
        if row.group == Group::Objectives {
            self.label(c"name", &row.name)?;
            self.label(c"desc", &row.detail)?;
            self.label(c"progress_text", &row.value)?;
            self.image(IconNode::new(c"progress", help).frame(Some(i32::from(row.progress))))?;
            self.image(shown(c"progress_overlay", true, help))?;
        } else {
            let available = help.command.is_some();
            self.button(
                choice(c"button", self.actor(), help)
                    .sprite(row.sprite.as_bytes())
                    .show(Visibility::RowScripted(!row.selected))
                    .hidden(HiddenEnablement::Sync(true)),
            )?;
            for (name, show) in [(c"can_unlock", available), (c"cannot_unlock", row.applicable && !row.selected && !available)] {
                self.image(IconNode::new(name, show.then_some(help)).show(Visibility::RowScripted(show)))?;
            }
        }
        Ok(())
    }

    fn faction(&mut self, row: &Row) -> Result<()> {
        let tip = |key| field(&row.tips, key);
        self.label(c"faction_label", &row.name)?;
        self.label(c"faction_info", &row.detail)?;
        self.label_tip(c"faction_value", &row.value, tip(Field::Influence))?;
        for (name, prefix) in [(c"faction_icon", b"GFX_faction_".as_slice()), (c"faction_bg", b"GFX_faction_bg_")] {
            let key = GameText::from_bytes([prefix, row.sprite.as_bytes()].concat()).map_err(|_| "faction sprite name too long")?;
            self.image(IconNode::new(name, (name == c"faction_icon").then(|| tip(Field::FactionIcon))).sprite(key.as_bytes()))?;
        }
        self.image(IconNode::new(c"faction_circle", TipSpec::Empty).frame(Some(1 + i32::from(row.selected))))?;
        self.image(IconNode::new(c"faction_arrow", tip(Field::FactionChange)).frame(Some(i32::from(row.progress))))?;
        self.button(choice(c"faction_boost", self.actor(), &row.choice))?;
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
        let TipSpec::Pair(main, delayed) = TipSpec::from(&choice) else { panic!() };
        let tip = field(&tips, Field::ReformToggle);
        assert!(!tip.is_empty());
        assert_eq!((&tip.main, &tip.delayed), (main, delayed));
        assert!(field(&tips, Field::Enacted).is_empty());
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
