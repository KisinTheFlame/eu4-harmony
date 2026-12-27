use super::*;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::{
    game_string,
    objects::{GuiButton, GuiElement, GuiSignal},
};
use eu4_harmony_core_world::domain::internal::aspects::{Aspect as AspectRow, Church, Confirmation};
use eu4_harmony_core_world::domain::internal::{GaugeKind, Religion};
use std::ffi::CString;

const REFORMATION_SPACE: usize = 32;

pub(super) fn conversion_position() -> Point {
    Point::keep(
        0xfe1474,
        "48 8d 4f 08 48 8b 01 48 8d 95 88 00 00 00 ff 90 98 00 00 00 83 ad 8c 00 00 00 20 48 8b 07 48 8b 95 88 00 00 00 48 8b cf ff 90 90 00 00 00",
        "Move secondary religion modifiers into the space for the reformation center",
    )
    .uses(&[GuiListBox::ELEMENT, GuiElement::PLACED, REFORMATION_SPACE, GuiListBox::SET_POSITION])
}

pub(super) struct ConversionRow {
    pub(super) modifiers: ManagedList<u64>,
    secondary: bool,
}

struct Picker {
    screen: &'static [u8],
    list: &'static [u8],
    template: &'static [u8],
    title: &'static CStr,
    choose: &'static CStr,
}

fn picker(kind: Rite) -> Option<Picker> {
    use Rite::*;
    Some(match kind {
        Convert | Secondary => Picker {
            screen: b"countryreligionview_convert",
            list: b"religions_listbox",
            template: b"religionlistitem",
            title: c"religion_name",
            choose: c"religion_convert_now",
        },
        Deity => Picker {
            screen: b"deity_selection_screen",
            list: b"deity_listbox",
            template: b"personal_deity_item",
            title: c"deity_item_name",
            choose: c"pick_deity",
        },
        Cult => {
            Picker { screen: b"cult_selection_screen", list: b"cult_listbox", template: b"fetishist_cult_item", title: c"cult_item_name", choose: c"pick_cult" }
        }
        Icon => Picker { screen: b"icon_selection_screen", list: b"icon_listbox", template: b"orthodox_icon_item", title: c"icon_name", choose: c"pick_icon" },
        Scholar => Picker {
            screen: b"invite_scholar_selection_screen",
            list: b"listbox",
            template: b"religious_school_item",
            title: c"school_name",
            choose: c"pick_school",
        },
        Harmonize => Picker {
            screen: b"select_harmonize_religion_window",
            list: b"religion_select_listbox",
            template: b"religion_select_item",
            title: c"religion_name",
            choose: c"button",
        },
        _ => return None,
    })
}

pub(super) struct FaithPickers {
    pub(super) any_open: bool,
    pub(super) exclusive_open: bool,
    pub(super) harmonize_open: bool,
}

impl Pass<'_> {
    pub(super) fn faith_controls(&mut self, root: usize, r: &Religion) -> Result<FaithPickers> {
        use Rite::*;
        let options = |kind| r.options.iter().find(|o| o.kind == kind);
        let items = |kind| options(kind).map_or(&[][..], |o| o.items.as_ref());
        let active = |kind| !items(kind).is_empty();
        self.gurus(root, options(Guru), options(Teaching))?;
        let selected = match self.state.selection.popup {
            Some(Local::Rite(kind)) => options(kind).and_then(|group| {
                let openable = match kind {
                    Convert | Secondary => group.enabled && !group.items.is_empty(),
                    Deity | Cult => group.enabled && group.current_frame.is_none(),
                    _ => group.enabled,
                };
                openable.then_some(kind)
            }),
            _ => None,
        };
        let exclusive_selected = matches!(selected, Some(Deity | Cult | Icon | Scholar));
        let church_picker_open = self.church_controls(root, r.church.as_deref(), exclusive_selected)?;
        let exclusive_open = church_picker_open || exclusive_selected;
        let mut any_open = exclusive_open;
        let mut harmony = 0;
        for (kind, name, control) in [
            (Deity, b"personal_deity".as_slice(), c"pick_deity"),
            (Cult, b"fetishist_cult", c"pick_cult"),
            (Icon, b"orthodox_specific_window", c"pick_icon_button"),
            (Scholar, b"religious_school_window", c"invite_scholar_button"),
            (Harmonize, b"confucianism_specific_window", c"harmonizing_with_button"),
        ] {
            let enabled = match kind {
                Icon => r.gauge.as_ref().is_some_and(|g| g.kind == GaugeKind::Authority) && !exclusive_open,
                Harmonize => r.gauge.as_ref().is_some_and(|g| g.kind == GaugeKind::Harmony),
                Scholar => options(Scholar).is_some(),
                Deity | Cult => options(kind).is_some() && !exclusive_open,
                _ => false,
            };
            let window = self.window(root, name, enabled)?;
            if window == 0 {
                continue;
            }
            if kind == Harmonize {
                harmony = window
            }
            let Some(group) = options(kind) else { continue };
            if let Some(button) = self.widgets.button(window, control)? {
                let visible = !matches!(kind, Deity | Cult) || group.current_frame.is_none();
                if matches!(kind, Deity | Cult) {
                    self.widgets.scripted(button.0, visible)?;
                }
                self.widgets.enabled(button, visible && group.enabled)?;
                if visible && group.enabled {
                    self.bind(button, Action::Local(Local::Rite(kind)));
                }
                self.tips.tip(button.0, &group.button);
            }
            if kind == Harmonize {
                for name in [c"harmonizing_with_icon", c"harmonization_progress", c"harmonization_progress_frame"] {
                    self.icon_tip(window, name, &group.button)?;
                }
                continue;
            }
            if kind == Scholar {
                self.label(window, c"religious_school_name", &group.current_name)?;
                self.label_tip(window, c"religious_school_name", &group.current)?;
                self.icon_tip(window, c"religious_school_banner", &group.current)?;
                continue;
            }
            let (image, empty, labels) = match kind {
                Deity => (c"deity_icon", c"no_deity_icon", Some([c"deity_name", c"deity_effect"])),
                Cult => (c"cult_icon", c"no_cult_icon", Some([c"cult_name", c"cult_effect"])),
                Icon => (c"current_icon", c"no_current_icon", None),
                _ => continue,
            };
            let has_current = group.current_frame.is_some();
            for (name, show, frame) in [(image, has_current, group.current_frame.unwrap_or(1)), (empty, !has_current, r.icon)] {
                if let Some(icon) = self.widgets.icon(window, name)? {
                    self.widgets.scripted(icon.0, show)?;
                    if show {
                        if name == image || kind != Icon {
                            self.widgets.frame(FrameTarget::Icon(icon), frame)?;
                        }
                        self.tips.tip(icon.0, &group.current);
                    }
                }
            }
            if let Some(labels) = labels {
                for (label, value) in labels.into_iter().zip([&group.current_name, &group.current_effect]) {
                    self.label(window, label, value)?;
                    self.label_tip(window, label, &group.current)?;
                }
            }
        }
        for (kind, name) in [(Convert, c"convert_button"), (Secondary, c"convert_secondary_button")] {
            if let Some(b) = self.widgets.button(root, name)? {
                if kind == Secondary {
                    self.widgets.scripted(b.0, options(kind).is_some())?;
                }
                let Some(group) = options(kind) else { continue };
                self.tips.tip(b.0, &group.button);
                let enabled = group.enabled && active(kind);
                self.widgets.enabled(b, enabled)?;
                if enabled {
                    self.bind(b, Action::Local(Local::Rite(kind)));
                }
            }
        }
        let mut harmonize_open = false;
        for kind in [Convert, Deity, Cult, Icon, Scholar, Harmonize] {
            let parent = if kind == Harmonize { harmony } else { root };
            if parent == 0 {
                continue;
            }
            let Some(p) = picker(kind) else { continue };
            let show = selected.and_then(picker).is_some_and(|x| x.screen == p.screen);
            let popup = self.window(parent, p.screen, show)?;
            if popup == 0 {
                continue;
            }
            any_open = true;
            let Some(kind) = selected else { continue };
            if kind == Harmonize {
                harmonize_open = true;
            }
            let Some(p) = picker(kind) else { continue };
            let back = if matches!(kind, Convert | Secondary | Harmonize) { c"back_button" } else { c"cancel" };
            self.local(popup, back, Local::Back)?;
            let Some(group) = options(kind) else { continue };
            if matches!(kind, Convert | Secondary) {
                self.label(popup, c"title", &group.title)?;
                if let Some(message) = self.widgets.label(popup, c"religion_messagetext")? {
                    self.widgets.scripted(message.0, group.items.is_empty())?;
                }
                // Each child list belongs to the corresponding conversion row.
                // Retire children before the outer list discards their owners.
                for mut row in self.state.faith_rows.split_off(&group.items.len()).into_values() {
                    row.modifiers.retire(self.widgets.m)?;
                }
            }
            self.list(popup, p.list, p.template, items(kind), |pass, row, item| {
                let row_index = item.id as u32 as usize;
                if kind == Scholar {
                    pass.label(row, p.title, &item.values[0])?;
                    pass.label(row, c"school_effect", &item.values[1])?;
                    pass.label(row, c"school_relation", &item.values[2])?;
                    if let Some(tip) = group.row_tips.get(row_index) {
                        pass.label_tip(row, p.title, tip)?;
                        pass.label_tip(row, c"school_effect", tip)?;
                    }
                    if let Some(icon) = pass.widgets.icon(row, c"school_icon")? {
                        if !item.values[3].is_empty() {
                            pass.sprite(icon.0, item.values[3].as_bytes())?;
                        }
                        if let Some(tip) = group.icon_tips.get(row_index) {
                            pass.tips.tip(icon.0, tip);
                        }
                    }
                    return pass.command(row, p.choose, &item.choice);
                }
                if kind == Cult {
                    let is_helper = group.row_tips.get(row_index).is_none();
                    if let Some(helper) = pass.widgets.label(row, c"cult_description_helper")? {
                        pass.widgets.row_scripted(row, helper.0, is_helper)?;
                        if is_helper {
                            pass.widgets.text(helper, item.values[0].as_bytes())?;
                        }
                    }
                    for name in [c"cult_item_name", c"cult_item_effect"] {
                        if let Some(label) = pass.widgets.label(row, name)? {
                            pass.widgets.row_scripted(row, label.0, !is_helper)?;
                        }
                    }
                    if let Some(icon) = pass.widgets.icon(row, c"cult_item_icon")? {
                        pass.widgets.row_scripted(row, icon.0, !is_helper)?;
                    }
                    if let Some(button) = pass.widgets.button(row, p.choose)? {
                        pass.widgets.row_scripted(row, button.0, !is_helper)?;
                        if is_helper {
                            pass.widgets.enabled(button, true)?;
                        }
                    }
                    if is_helper {
                        return Ok(());
                    }
                }
                if let Some(tip) = group.row_tips.get(row_index) {
                    let (image, effect) = match kind {
                        Deity => (c"deity_item_icon", Some(c"deity_item_effect")),
                        Cult => (c"cult_item_icon", Some(c"cult_item_effect")),
                        Icon => (c"item_icon", Some(c"icon_effect")),
                        Harmonize => (c"icon", None),
                        _ => (c"religion_icon", None),
                    };
                    pass.label(row, p.title, &item.values[0])?;
                    pass.label_tip(row, p.title, tip)?;
                    if let Some(icon) = pass.widgets.icon(row, image)? {
                        pass.widgets.frame(FrameTarget::Icon(icon), item.frame)?;
                        pass.tips.tip(icon.0, tip);
                    }
                    if let Some(effect) = effect {
                        pass.label(row, effect, &item.values[1])?;
                        pass.label_tip(row, effect, tip)?;
                    }
                    if kind == Harmonize && !item.values[1].is_empty() {
                        if let Some(button) = pass.widgets.button(row, p.choose)? {
                            pass.caption(button, &item.values[1])?;
                        }
                    }
                    if let Some(modifiers) = group.conversion_modifiers.get(row_index) {
                        if let Some(icon) = pass.widgets.icon(row, c"reformation_center_icon")? {
                            pass.widgets.scripted(icon.0, kind == Convert)?;
                        }
                        if let Some(label) = pass.widgets.label(row, c"reformation_center_desc")? {
                            pass.widgets.scripted(label.0, kind == Convert)?;
                            if kind == Convert {
                                pass.widgets.text(label, item.values[1].as_bytes())?;
                            }
                        }
                        pass.conversion_modifiers(row, row_index, modifiers, kind == Secondary)?;
                    }
                } else {
                    pass.label(row, p.title, &item.choice.title)?;
                }
                pass.command(row, p.choose, &item.choice)
            })?;
        }
        let fervor = self.window(root, b"fervor_specific_window", options(Fervor).is_some() && !exclusive_open)?;
        if fervor != 0 {
            if let Some(values) = options(Fervor).and_then(|o| o.fervor.as_deref()) {
                self.label(fervor, c"fervor_current_change", &values.change)?;
                self.label_tip(fervor, c"fervor_current_change", &values.change_tip)?;
                self.label(fervor, c"fervor_current_value", &values.value)?;
                self.label_tip(fervor, c"fervor_current_value", &values.value_tip)?;
            }
            let rows = self.group(fervor, c"powers", items(Fervor).iter().map(|e| e.id).collect(), |_| b"fervor_power_entry")?;
            for (row, item) in rows.into_iter().zip(items(Fervor)) {
                self.command(row, c"power", &item.choice)?;
                if let Some(button) = self.widgets.button(row, c"power")? {
                    self.caption(button, &item.values[0])?;
                }
                if let Some(icon) = self.widgets.icon(row, c"power_enabled")? {
                    self.tips.tip(icon.0, &item.choice);
                    self.widgets.scripted(icon.0, item.frame == 2)?
                }
            }
        }
        let coptic = self.window(root, b"coptic_specific_window", active(Blessing) && !exclusive_open)?;
        if coptic != 0 {
            if let Some(group) = options(Blessing) {
                let mut previous = 0;
                for index in 1usize.. {
                    let name = CString::new(format!("holy_site_name_{index}")).unwrap();
                    let image = CString::new(format!("holy_site_icon_{index}")).unwrap();
                    let Some(label) = self.widgets.label(coptic, &name)? else { break };
                    if previous == label.0 {
                        break;
                    }
                    previous = label.0;
                    let Some(icon) = self.widgets.icon(coptic, &image)? else { break };
                    let site = group.holy_sites.get(index - 1);
                    self.widgets.visible(label.0, site.is_some())?;
                    self.widgets.visible(icon.0, site.is_some())?;
                    if let Some(site) = site {
                        self.widgets.frame(FrameTarget::Icon(icon), r.icon)?;
                        controls::site_color(&self.widgets, icon.0, site.held)?;
                        self.widgets.text(label, site.name.as_bytes())?;
                        self.tips.tip(label.0, &site.tip);
                        self.tips.tip(icon.0, &site.tip);
                        self.widgets.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, usize::from(site.destination.is_some())])?;
                        if let Some(id) = site.destination {
                            listen_to_slot(&self.widgets, icon.0)?;
                            self.bind(Button(icon.0), Action::HolySite(id));
                        }
                    }
                }
            }
            let rows = self.group(coptic, c"blessings", items(Blessing).iter().map(|e| e.id).collect(), |_| b"countryreligionview_blessingitem")?;
            for (row, item) in rows.into_iter().zip(items(Blessing)) {
                if let Some(icon) = self.widgets.icon(row, c"blessing_icon")? {
                    let path = item.values[0].as_bytes();
                    self.widgets.scripted(icon.0, !path.is_empty())?;
                    if !path.is_empty() {
                        panels::development::icons::aspect_texture(&self.widgets, icon.0, path)?;
                        self.widgets.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(item.frame == 1)])?;
                    }
                    self.tips.tip(icon.0, &item.choice)
                }
            }
        }
        self.shinto(root, r.shinto.as_deref(), any_open)?;
        self.ancestors(root, options(Ancestor).and_then(|o| o.ancestors.as_deref()).filter(|_| !any_open))?;
        Ok(FaithPickers { any_open, exclusive_open, harmonize_open })
    }

    fn conversion_modifiers(&mut self, row: usize, index: usize, items: &[Entry], secondary: bool) -> Result<()> {
        let w = &self.widgets;
        let Some(list) = GuiListBox::from_addr(w.listbox(row, b"religion_modifiers_listbox_convert")?) else { return Ok(()) };
        let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
        let view = self.state.faith_rows.entry(index).or_insert_with(|| ConversionRow { modifiers: ManagedList::new(list), secondary: false });
        // Rows survive a switch between the two pickers. Apply the game's
        // displacement once per switch, relative to the live layout.
        if view.secondary != secondary {
            let element = list.addr() + GuiListBox::ELEMENT;
            let mut position = [0i32; 2];
            w.call(element, GuiElement::PLACED, &[element, position.as_mut_ptr() as usize])?;
            let [x, y] = crate::input::GuiPos::from_raw(position).xy();
            let delta = if secondary { -(REFORMATION_SPACE as i32) } else { REFORMATION_SPACE as i32 };
            let packed = x as u32 as usize | ((y.saturating_add(delta) as u32 as usize) << 32);
            w.set(list.addr(), GuiListBox::SET_POSITION, &[list.addr(), packed])?;
            view.secondary = secondary;
        }
        let keys: Vec<_> = items.iter().map(|item| item.id).collect();
        let roots: Vec<_> = view
            .modifiers
            .update_with_template(
                w,
                manager,
                &keys,
                |_| b"religion_modifier_item",
                |i, root| {
                    let path = items[i].values[1].as_bytes();
                    if path.is_empty() {
                        return Ok(());
                    }
                    if let Some(icon) = w.icon(root, c"modifier_icon")? {
                        panels::development::icons::texture(w, icon.0, path)?;
                    }
                    Ok(())
                },
            )?
            .iter()
            .map(|row| row.root.addr())
            .collect();
        for (root, item) in roots.into_iter().zip(items) {
            if let Some(label) = self.widgets.label(root, c"modifier_bonus")? {
                self.widgets.text(label, item.values[0].as_bytes())?;
                self.tips.tip(label.0, &item.choice);
            }
        }
        Ok(())
    }
}

// The GUI's shortcut dispatcher only sees buttons. The shipped unlocked
// aspect and decision info rows use iconType and the icon's own signal.
// One immutable receiver can outlive every row. The sender, never a saved
// native pointer, identifies the current publication at the time of the click.
#[called_by_game]
extern "system" fn slot_clicked(_: usize, sender: usize) {
    if !panels::on_gui_thread() || !panels::uses_ordered_inputs() {
        return;
    }
    let id = DisplayedObjectId::from_addr(sender);
    let live = VISITED.with_borrow(|pages| {
        pages.iter().any(|(&page, state)| {
            state.visible
                && panels::ordered_root().is_some_and(|root| state.context.same_context(&root))
                && matches!(
                    (page, state.bindings.intent(id)),
                    (6, Some(Action::HolySite(_) | Action::Aspect(_) | Action::Local(Local::Rite(Rite::Aspect | Rite::Anglican) | Local::JewishAspect(_))))
                        | (8, Some(Action::Cycle(_)))
                )
        })
    });
    if !live {
        return;
    }
    let Some(order) = crate::drawing::actions::published(id) else { return };
    let action = crate::drawing::actions::Action::from(order);
    if !action.is_local_gui() {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let stamp = panels::world_executor().capture_press(action.lifetime());
    if let Err(error) = action.apply(&m, panels::gui_idler_addr(), stamp) {
        log_once!("drawing: country page icon click failed: {error}");
    }
}

pub(super) fn listen_to_slot(w: &WidgetPass, icon: usize) -> Result<()> {
    use panels::widgets::{Icon, IconClicks};
    static CLICKS: IconClicks = IconClicks::new(slot_clicked);
    CLICKS.subscribe(w, Icon(icon))
}

pub(super) fn slot_signal() -> Point {
    Point::keep(0xfdc6db, "48 8d 88 c8 00 00 00 48 8b 01 48 8d 57 58 ff 50 08", "Subscribe to the unlocked church aspect icon")
        .uses(&[GuiButton::SIGNAL, GuiSignal::SUBSCRIBE])
}

const FIND_DEFINITION: usize = 8;

pub(super) fn definition_lookup() -> Point {
    Point::keep(0x14e9040, "48 81 c1 c8 00 00 00 48 8b 01 ff 50 08", "Look up a church aspect row before constructing it")
        .uses(&[GuiManager::DEFINITIONS, FIND_DEFINITION])
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Template {
    religion: GameText,
    name: Vec<u8>,
    definition: usize,
}

fn template(religion: &GameText, mut lookup: impl FnMut(&[u8]) -> Result<usize>) -> Result<Template> {
    let mut name = [b"countryreligionview_aspectitem_".as_slice(), religion.as_bytes()].concat();
    let mut definition = lookup(&name)?;
    if definition == 0 && religion.as_bytes() != b"protestant" {
        name = b"countryreligionview_aspectitem_protestant".to_vec();
        definition = lookup(&name)?;
    }
    Ok(Template { religion: religion.clone(), name, definition })
}

mod jewish;
pub(super) use jewish::points as jewish_points;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AspectFilter {
    All,
    Category(usize),
}

impl AspectFilter {
    fn selected(kind: Rite, popup: Option<Local>) -> Option<Self> {
        match (kind, popup) {
            (Rite::Jewish, Some(Local::JewishAspect(category))) if category < jewish::BUTTONS.len() => Some(Self::Category(category)),
            (Rite::Aspect | Rite::Anglican, Some(Local::Rite(selected))) if kind == selected => Some(Self::All),
            _ => None,
        }
    }

    fn rows(self, candidates: &[AspectRow]) -> Vec<&AspectRow> {
        candidates
            .iter()
            .filter(|row| match self {
                Self::All => true,
                Self::Category(category) => row.category == Some(category),
            })
            .collect()
    }
}

pub(super) fn close_picker(_: &Memory, _: usize) {
    VISITED.with_borrow_mut(|pages| {
        if let Some(state) = pages.get_mut(&6) {
            if matches!(state.selection.popup, Some(Local::Rite(Rite::Aspect | Rite::Anglican) | Local::JewishAspect(_))) {
                state.selection.apply(Local::Back);
                state.bindings.clear();
                panels::pass::invalidate_projection();
                panels::staged::bump_gui_reuse_epoch();
            }
        }
    });
}

impl RowKey for &AspectRow {
    fn key(&self) -> u64 {
        self.id
    }
}

impl Pass<'_> {
    fn aspect_action(&mut self, button: Button, action: Option<&Confirmation>, open: Option<Rite>) -> Result<()> {
        let enabled = action.is_some() || open.is_some();
        self.widgets.enabled(button, enabled)?;
        if let Some(confirmation) = action {
            self.bind(button, Action::Aspect(Box::new(confirmation.clone())));
        } else if let Some(kind) = open {
            self.bind(button, Action::Local(Local::Rite(kind)));
        }
        Ok(())
    }

    fn church_controls(&mut self, root: usize, church: Option<&Church>, other_picker: bool) -> Result<bool> {
        let filter = church.and_then(|c| AspectFilter::selected(c.kind, self.state.selection.popup));
        let screen = self.window(root, b"aspect_selection_screen", filter.is_some())?;
        let shown = church.filter(|_| screen == 0 && !other_picker).map(|c| c.kind);
        let mut window = 0;
        for (kind, name) in
            [(Rite::Aspect, b"protestant_specific_window".as_slice()), (Rite::Anglican, b"anglican_specific_window"), (Rite::Jewish, b"jewish_specific_window")]
        {
            let at = self.window(root, name, shown == Some(kind))?;
            if at != 0 {
                window = at;
            }
        }
        let Some(church) = church else { return Ok(false) };
        if let Some(filter) = filter.filter(|_| screen != 0) {
            self.aspect_picker(screen, church, filter)?;
            return Ok(true);
        }
        if window == 0 {
            return Ok(false);
        }
        self.label(window, c"church_name", &church.name)?;
        self.label(window, c"church_power_label", &church.power)?;
        self.label_tip(window, c"church_power_label", &church.power_tip)?;
        if church.kind == Rite::Jewish {
            self.jewish_aspects(window, church)?;
            return Ok(false);
        }
        self.label_tip(window, c"church_power_value", &church.power_tip)?;
        if let Some(button) = self.widgets.button(window, c"view_aspects")? {
            if church.kind != Rite::Anglican {
                self.sprite(button.0, church.view_sprite.as_bytes())?;
            }
            self.widgets.enabled(button, true)?;
            self.tips.tip(button.0, &church.view_tip);
            self.bind(button, Action::Local(Local::Rite(church.kind)));
        }
        // Recreate the native click sender when a slot changes under a held press.
        let ids = church
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut id = DefaultHasher::new();
                index.hash(&mut id);
                church.religion.as_bytes().hash(&mut id);
                slot.empty.hash(&mut id);
                slot.remove.as_ref().map(|c| &c.change).hash(&mut id);
                id.finish()
            })
            .collect();
        let rows = self.group(window, c"unlocked_aspects", ids, |_| b"countryreligionview_unlockedaspectitem")?;
        for (row, slot) in rows.into_iter().zip(&church.slots) {
            // A failed icon lookup can return a shared stand-in. Ask the
            // optional button lookup first for definitions with a button.
            if let Some(button) = self.widgets.button(row, c"aspect_icon")? {
                self.sprite(button.0, slot.texture.as_bytes())?;
                self.tips.tip(button.0, &slot.choice);
                self.aspect_action(button, slot.remove.as_ref(), slot.empty.then_some(church.kind))?;
            } else if let Some(icon) = self.widgets.icon(row, c"aspect_icon")? {
                panels::development::icons::aspect_texture(&self.widgets, icon.0, slot.texture.as_bytes())?;
                panels::development::icons::tint(&self.widgets, icon.0, slot.available)?;
                self.tips.tip(icon.0, &slot.choice);
                listen_to_slot(&self.widgets, icon.0)?;
                self.widgets.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, usize::from(slot.empty || slot.remove.is_some())])?;
                self.aspect_action(Button(icon.0), slot.remove.as_ref(), slot.empty.then_some(church.kind))?;
            }
        }
        Ok(false)
    }

    fn aspect_picker(&mut self, screen: usize, church: &Church, filter: AspectFilter) -> Result<()> {
        let manager = GuiManager::current(self.widgets.m)?.ok_or("missing GUI manager")?;
        let db = manager.definitions_addr();
        let template =
            template(&church.religion, |name| game_string::with_string(self.widgets.m, name, |key| self.widgets.call(db, FIND_DEFINITION, &[db, key])))?;
        let list = b"aspect_listbox";
        let row = (template.definition != 0).then(|| template.name.clone());
        if self.state.church_template.as_ref() != Some(&template) {
            let addr = self.widgets.listbox(screen, list)?;
            self.state.bindings.clear();
            if let Some(view) = self.state.lists.get_mut(&addr) {
                view.retire(self.widgets.m)?;
            }
            self.state.church_template = Some(template);
        }
        let anglican = church.kind == Rite::Anglican;
        for (name, show) in [(c"protestant_aspects_bg", !anglican), (c"anglican_aspects_bg", anglican)] {
            if let Some(icon) = self.widgets.icon(screen, name)? {
                self.widgets.scripted(icon.0, show)?;
            }
        }
        self.local(screen, c"cancel", Local::Back)?;
        let Some(template) = row else { return Ok(()) };
        self.list(screen, list, &template, &filter.rows(&church.candidates), |pass, row, aspect| {
            for name in [c"aspect_name", c"title"] {
                if let Some(label) = pass.widgets.row_label(row, name)? {
                    pass.widgets.text(label, aspect.description.main.as_bytes())?;
                    pass.tips.tip(label.0, &aspect.description);
                    break;
                }
            }
            pass.label(row, c"aspect_effect", &aspect.effect)?;
            pass.label_tip(row, c"aspect_effect", &aspect.description)?;
            if let Some(icon) = pass.widgets.icon(row, c"aspect_icon")? {
                panels::development::icons::aspect_texture(&pass.widgets, icon.0, aspect.texture.as_bytes())?;
                pass.tips.tip(icon.0, &aspect.description);
            }
            if let Some(button) = pass.widgets.button(row, c"pick_aspect")? {
                pass.tips.tip(button.0, &aspect.pick);
                pass.aspect_action(button, aspect.add.as_ref(), None)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn church_rows_use_the_effective_definition_and_keep_the_religion_on_fallback() {
        let base = b"countryreligionview_aspectitem_protestant";
        for key in ["protestant", "anglican", "hussite", "jewish", "third_faith"] {
            let religion = GameText::from_bytes(key.as_bytes()).unwrap();
            let expected = format!("countryreligionview_aspectitem_{key}");
            let exact = template(&religion, |name| {
                assert_eq!(name, expected.as_bytes());
                Ok(1)
            })
            .unwrap();
            assert_eq!(exact.name, expected.as_bytes());
            let fallback = template(&religion, |name| Ok(usize::from(name == base))).unwrap();
            assert_eq!(fallback.name, base);
            assert_eq!(fallback.religion, religion);
            assert_ne!(exact, template(&religion, |_| Ok(2)).unwrap());
        }
    }

    #[test]
    fn slot_listener_accepts_icon_and_button_signals_and_rejects_other_vtables() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SUBSCRIBED: AtomicUsize = AtomicUsize::new(0);
        #[called_by_game]
        extern "C" fn subscribe(_signal: usize, _receiver: usize) {
            SUBSCRIBED.fetch_add(1, Ordering::Relaxed);
        }
        let image = Image::new();
        let m = image.memory();
        for class in [classes::ICON_SIGNAL, classes::SIGNAL] {
            image.u64(class + GuiSignal::SUBSCRIBE, subscribe as *const () as usize as u64);
        }
        let w = WidgetPass::new(m, &|| true);
        SUBSCRIBED.store(0, Ordering::Relaxed);
        for class in [classes::ICON_SIGNAL, classes::SIGNAL] {
            let icon = Object::new(0x1f0).u64(GuiButton::SIGNAL, m.at(class) as u64);
            listen_to_slot(&w, icon.at()).unwrap();
        }
        assert_eq!(SUBSCRIBED.load(Ordering::Relaxed), 2);
        let invalid = Object::new(0x1f0).u64(GuiButton::SIGNAL, m.at(classes::ICON) as u64);
        assert!(listen_to_slot(&w, invalid.at()).is_err());
    }
}
