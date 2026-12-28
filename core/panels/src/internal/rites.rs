use super::*;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_domain::internal::aspects::{Aspect as AspectRow, Church, Confirmation};
use eu4_harmony_core_domain::internal::{GaugeKind, Religion};
use eu4_harmony_core_native::{
    game_string,
    objects::{GuiButton, GuiElement, GuiSignal},
};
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

use eu4_harmony_core_domain::internal::Options;
impl View<'_, '_> {
    pub(super) fn faith_controls(&mut self, r: &Religion, selection: &mut Selection, faith: &mut Faith) -> Result<FaithPickers> {
        use Rite::*;
        let options = |kind| r.options.iter().find(|o| o.kind == kind);
        let items = |kind| options(kind).map_or(&[][..], |o| o.items.as_ref());
        let active = |kind| !items(kind).is_empty();
        self.gurus(faith, selection.popup, options(Guru), options(Teaching))?;
        let selected = match selection.popup.current() {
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
        let church_picker_open = self.church_controls(faith, selection.popup, r.church.as_deref(), exclusive_selected)?;
        let exclusive_open = church_picker_open || exclusive_selected;
        let mut any_open = exclusive_open;
        let mut harmony = None;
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

            let Some(mut window) = self.subwindow(name, Some(enabled))? else { continue };
            if kind == Harmonize {
                harmony = Some(window.window());
            }
            let Some(group) = options(kind) else { continue };
            let optional = matches!(kind, Deity | Cult);
            let visible = !optional || group.current_frame.is_none();
            let intent = (visible && group.enabled).then_some(Local::Rite(kind).into());
            let mut node = ButtonNode::new(control, click(intent), &group.button);
            if optional {
                node.visibility = Scripted(visible);
                node.keep_receiver = true;
            }
            window.button(node)?;
            let (image, empty, labels) = match kind {
                Harmonize => {
                    for name in [c"harmonizing_with_icon", c"harmonization_progress", c"harmonization_progress_frame"] {
                        window.icon_tip(name, &group.button)?;
                    }
                    continue;
                }
                Scholar => {
                    window.label_tip(c"religious_school_name", &group.current_name, &group.current)?;
                    window.icon_tip(c"religious_school_banner", &group.current)?;
                    continue;
                }
                Deity => (c"deity_icon", c"no_deity_icon", Some([c"deity_name", c"deity_effect"])),
                Cult => (c"cult_icon", c"no_cult_icon", Some([c"cult_name", c"cult_effect"])),
                Icon => (c"current_icon", c"no_current_icon", None),
                _ => continue,
            };
            let current = group.current_frame;
            window.image(IconNode::new(image, current.map(|_| &group.current)).show(Scripted(current.is_some())).frame(current))?;
            window.image(
                IconNode::new(empty, current.is_none().then_some(&group.current))
                    .show(Scripted(current.is_none()))
                    .frame((current.is_none() && kind != Icon).then_some(r.icon)),
            )?;
            if let Some([name, effect]) = labels {
                window.label_tip(name, &group.current_name, &group.current)?;
                window.label_tip(effect, &group.current_effect, &group.current)?;
            }
        }
        for (kind, name) in [(Convert, c"convert_button"), (Secondary, c"convert_secondary_button")] {
            let group = options(kind);
            let action = group.map_or(Click::Inactive, |g| click((g.enabled && active(kind)).then_some(Local::Rite(kind).into())));
            let mut node = ButtonNode::new(name, action, group.map(|g| &g.button));
            if kind == Secondary {
                node.visibility = Scripted(group.is_some());
            }
            self.button(node)?;
        }
        let mut harmonize_open = false;
        for kind in [Convert, Deity, Cult, Icon, Scholar, Harmonize] {
            let Some(p) = picker(kind) else { continue };
            let show = selected.and_then(picker).is_some_and(|x| x.screen == p.screen);
            let parent = if kind == Harmonize {
                let Some(window) = harmony else { continue };
                window
            } else {
                self.window()
            };
            let mut parent = self.at_window(parent);
            let Some(mut popup) = parent.subwindow(p.screen, Some(show))? else { continue };
            if kind == Harmonize {
                let win = popup.window().addr();
                popup.widgets().set(win, GuiWindow::RAISE_NODE, &[win])?;
            }
            any_open = true;
            let Some(group) = selected.and_then(options) else { continue };
            harmonize_open |= group.kind == Harmonize;
            popup.rite_picker(&p, group)?;
        }
        if let Some(mut window) = self.subwindow(b"fervor_specific_window", Some(options(Fervor).is_some() && !exclusive_open))? {
            if let Some(values) = options(Fervor).and_then(|o| o.fervor.as_deref()) {
                window.label_tip(c"fervor_current_change", &values.change, &values.change_tip)?;
                window.label_tip(c"fervor_current_value", &values.value, &values.value_tip)?;
            }
            let powers = items(Fervor);
            window.group(c"powers", powers.iter().map(|e| RowSpec::new(e.id as usize, b"fervor_power_entry")), |row, i| {
                let item = &powers[i];
                row.button(choice(c"power", &item.choice).caption(&item.values[0]))?;
                row.image(IconNode::new(c"power_enabled", &item.choice).show(Scripted(item.frame == 2)))?;
                Ok(())
            })?;
        }
        if let Some((mut window, group)) = self.subwindow(b"coptic_specific_window", Some(active(Blessing) && !exclusive_open))?.zip(options(Blessing)) {
            window.blessings(group, r.icon)?;
        }
        self.shinto(r.shinto.as_deref(), any_open)?;
        self.ancestors(options(Ancestor).and_then(|o| o.ancestors.as_deref()).filter(|_| !any_open), selection, faith)?;
        Ok(FaithPickers { any_open, exclusive_open, harmonize_open })
    }
    fn blessings(&mut self, group: &Options, frame: i32) -> Result<()> {
        let mut previous = None;
        for index in 1usize.. {
            let name = CString::new(format!("holy_site_name_{index}")).unwrap();
            let image = CString::new(format!("holy_site_icon_{index}")).unwrap();
            let root = self.window().addr();
            let Some(label) = self.widgets().label(root, &name)? else { break };
            if previous == Some(label.0) || self.widgets().icon(root, &image)?.is_none() {
                break;
            }
            previous = Some(label.0);
            let site = group.holy_sites.get(index - 1);
            self.field(LabelNode::new(&name, site.map(|s| s.name.as_bytes()), site.map(|s| &s.tip)).show(Element(site.is_some())))?;
            if let Some(site) = site {
                let node = IconNode::new(&image, &site.tip).show(Element(true)).frame(Some(frame));
                self.clickable_icon(node, &CLICKS, site.destination.map(Action::HolySite), IconRole::Link, |w, icon| view::site_color(w, icon.0, site.held))?;
            } else {
                self.image(IconNode::new(&image, TipSpec::Empty).show(Element(false)))?;
            }
        }
        let rows = group.items.iter().map(|e| RowSpec::new(e.id as usize, b"countryreligionview_blessingitem"));
        self.group(c"blessings", rows, |row, i| {
            let item = &group.items[i];
            let path = item.values[0].as_bytes();
            row.paint(IconNode::new(c"blessing_icon", &item.choice).show(Scripted(!path.is_empty())), |w, icon| {
                if !path.is_empty() {
                    panels::development::icons::aspect_texture(w, icon.0, path)?;
                    w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(item.frame == 1)])?;
                }
                Ok(())
            })
            .map(drop)
        })
    }

    fn rite_picker(&mut self, p: &Picker, group: &Options) -> Result<()> {
        use Rite::*;
        let kind = group.kind;
        let back = if matches!(kind, Convert | Secondary | Harmonize) { c"back_button" } else { c"cancel" };
        self.local(back, Local::Back, TipSpec::Empty)?;
        if matches!(kind, Convert | Secondary) {
            self.label(c"title", &group.title)?;
            self.field(LabelNode::new(c"religion_messagetext", None, TipSpec::Empty).show(Scripted(group.items.is_empty())))?;
        }
        self.entries(p.list, p.template, &group.items, |row, item| {
            let index = item.id as u32 as usize;
            let tip = group.row_tips.get(index);
            if kind == Scholar {
                row.label_tip(p.title, &item.values[0], tip)?;
                row.label_tip(c"school_effect", &item.values[1], tip)?;
                row.label(c"school_relation", &item.values[2])?;
                row.image(IconNode::new(c"school_icon", group.icon_tips.get(index)).sprite(item.values[3].as_bytes()))?;
                return row.button(choice_closing(p.choose, &item.choice, AfterConfirm::ClosePopup)).map(drop);
            }
            let visibility = if kind == Cult { RowScripted(tip.is_some()) } else { Visibility::Keep };
            if kind == Cult {
                let helper = tip.is_none();
                row.field(LabelNode::new(c"cult_description_helper", helper.then(|| item.values[0].as_bytes()), TipSpec::Empty).show(RowScripted(helper)))?;
                if helper {
                    for name in [c"cult_item_name", c"cult_item_effect"] {
                        row.field(LabelNode::new(name, None, TipSpec::Empty).show(visibility))?;
                    }
                    row.image(IconNode::new(c"cult_item_icon", TipSpec::Empty).show(visibility))?;
                    row.button(ButtonNode::new(p.choose, Click::Inactive, TipSpec::Empty).show(visibility).hidden(HiddenEnablement::Sync(true)))?;
                    return Ok(());
                }
            }
            let mut button = choice_closing(p.choose, &item.choice, AfterConfirm::ClosePopup).show(visibility);
            if let Some(tip) = tip {
                let (image, effect) = match kind {
                    Deity => (c"deity_item_icon", Some(c"deity_item_effect")),
                    Cult => (c"cult_item_icon", Some(c"cult_item_effect")),
                    Icon => (c"item_icon", Some(c"icon_effect")),
                    Harmonize => (c"icon", None),
                    _ => (c"religion_icon", None),
                };
                row.field(LabelNode::new(p.title, Some(item.values[0].as_bytes()), tip).show(visibility))?;
                row.image(IconNode::new(image, tip).frame(Some(item.frame)).show(visibility))?;
                if let Some(effect) = effect {
                    row.field(LabelNode::new(effect, Some(item.values[1].as_bytes()), tip).show(visibility))?;
                }
                if kind == Harmonize && !item.values[1].is_empty() {
                    button = button.caption(&item.values[1]);
                }
                if let Some(modifiers) = group.conversion_modifiers.get(index) {
                    row.image(IconNode::new(c"reformation_center_icon", TipSpec::Empty).show(Scripted(kind == Convert)))?;
                    row.field(
                        LabelNode::new(c"reformation_center_desc", (kind == Convert).then(|| item.values[1].as_bytes()), TipSpec::Empty)
                            .show(Scripted(kind == Convert)),
                    )?;
                    row.conversion_modifiers(modifiers, kind == Secondary)?;
                }
            } else {
                row.label(p.title, &item.choice.title)?;
            }
            row.button(button).map(drop)
        })
    }
    fn conversion_modifiers(&mut self, items: &[Entry], secondary: bool) -> Result<()> {
        let dy = if secondary { -(REFORMATION_SPACE as i32) } else { 0 };
        let spec = ListSpec::list(b"religion_modifiers_listbox_convert").offset_y(dy);
        let rows = items.iter().map(|item| RowSpec::new(item.id as usize, b"religion_modifier_item"));
        self.initialized_list(
            spec,
            rows,
            |w, i, root| {
                let path = items[i].values[1].as_bytes();
                if !path.is_empty() {
                    if let Some(icon) = w.icon(root.addr(), c"modifier_icon")? {
                        panels::development::icons::texture(w, icon.0, path)?;
                    }
                }
                Ok(())
            },
            |row, i| row.label_tip(c"modifier_bonus", &items[i].values[0], &items[i].choice),
        )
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
                    (page, state.canvas.intent(id)),
                    (6, Some(Action::HolySite(_) | Action::Aspect(_) | Action::Local(Local::Rite(Rite::Aspect | Rite::Anglican) | Local::JewishAspect(_))))
                        | (8, Some(Action::Highlight(_)))
                )
        })
    });
    if !live {
        return;
    }
    let Some(order) = crate::actions::published(id) else { return };
    let action = crate::actions::Action::from(order);
    if !action.is_local_gui() {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let stamp = panels::panel_bus().capture_press(action.lifetime());
    if let Err(error) = action.apply(&m, panels::gui_idler_addr(), stamp) {
        log_once!("drawing: country page icon click failed: {error}");
    }
}

use panels::widgets::IconClicks;
pub(super) static CLICKS: IconClicks = IconClicks::new(slot_clicked);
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
    fn selected(kind: Rite, popup: Subpanel<Local>) -> Option<Self> {
        match (kind, popup.current()) {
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
            if matches!(state.selection.popup.current(), Some(Local::Rite(Rite::Aspect | Rite::Anglican) | Local::JewishAspect(_))) {
                state.selection.apply(Local::Back);
                state.canvas.clear_bindings();
                panels::pass::invalidate_projection();
                crate::host().bump_gui_reuse_epoch();
            }
        }
    });
}

fn aspect_action(action: Option<&Confirmation>, open: Option<Rite>) -> Option<Action> {
    action.map(|c| Action::Aspect(Box::new(c.clone()))).or_else(|| open.map(|kind| Local::Rite(kind).into()))
}

impl View<'_, '_> {
    fn church_controls(&mut self, faith: &mut Faith, popup: Subpanel<Local>, church: Option<&Church>, other_picker: bool) -> Result<bool> {
        let filter = church.and_then(|c| AspectFilter::selected(c.kind, popup));
        let screen = self.subwindow(b"aspect_selection_screen", Some(filter.is_some()))?.map(|s| s.window());
        let shown = church.filter(|_| screen.is_none() && !other_picker).map(|c| c.kind);
        let mut active = None;
        for (kind, name) in
            [(Rite::Aspect, b"protestant_specific_window".as_slice()), (Rite::Anglican, b"anglican_specific_window"), (Rite::Jewish, b"jewish_specific_window")]
        {
            if let Some(window) = self.subwindow(name, Some(shown == Some(kind)))? {
                active = Some(window.window());
            }
        }
        let Some(church) = church else { return Ok(false) };
        if let Some((window, filter)) = screen.zip(filter) {
            self.at_window(window).aspect_picker(faith, church, filter)?;
            return Ok(true);
        }
        let Some(window) = active else { return Ok(false) };
        let mut window = self.at_window(window);
        window.label(c"church_name", &church.name)?;
        window.label_tip(c"church_power_label", &church.power, &church.power_tip)?;
        if church.kind == Rite::Jewish {
            window.jewish_aspects(church)?;
            return Ok(false);
        }
        window.text_tip(c"church_power_value", &church.power_tip)?;
        let mut view = ButtonNode::local(c"view_aspects", Local::Rite(church.kind), &church.view_tip);
        if church.kind != Rite::Anglican {
            view = view.sprite(church.view_sprite.as_bytes());
        }
        window.button(view)?;
        // Recreate the native click sender when a slot changes under a held press.
        let ids = church.slots.iter().enumerate().map(|(index, slot)| {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut id = DefaultHasher::new();
            index.hash(&mut id);
            church.religion.as_bytes().hash(&mut id);
            slot.empty.hash(&mut id);
            slot.remove.as_ref().map(|c| &c.change).hash(&mut id);
            RowSpec::new(index, b"countryreligionview_unlockedaspectitem").slot(id.finish())
        });
        window.group(c"unlocked_aspects", ids, |row, i| {
            let slot = &church.slots[i];
            let action = || aspect_action(slot.remove.as_ref(), slot.empty.then_some(church.kind));
            // A failed icon lookup can return a shared stand-in. Prefer a real button.
            let button = ButtonNode::new(c"aspect_icon", click(action()), &slot.choice).sprite(slot.texture.as_bytes());
            if !row.button(button)? {
                row.clickable_icon(IconNode::new(c"aspect_icon", &slot.choice), &CLICKS, action(), IconRole::Button, |w, icon| {
                    panels::development::icons::aspect_texture(w, icon.0, slot.texture.as_bytes())?;
                    panels::development::icons::tint(w, icon.0, slot.available)
                })?;
            }
            Ok(())
        })?;
        Ok(false)
    }

    fn aspect_picker(&mut self, faith: &mut Faith, church: &Church, filter: AspectFilter) -> Result<()> {
        let w = self.widgets();
        let db = GuiManager::current(w.m)?.ok_or("missing GUI manager")?.definitions_addr();
        let template = template(&church.religion, |name| game_string::with_string(w.m, name, |key| w.call(db, FIND_DEFINITION, &[db, key])))?;
        let list = b"aspect_listbox";
        if faith.church_template.as_ref() != Some(&template) {
            self.retire_list(list)?;
            faith.church_template = Some(template);
        }
        let anglican = church.kind == Rite::Anglican;
        for (name, show) in [(c"protestant_aspects_bg", !anglican), (c"anglican_aspects_bg", anglican)] {
            self.image(IconNode::new(name, TipSpec::Empty).show(Scripted(show)))?;
        }
        self.local(c"cancel", Local::Back, TipSpec::Empty)?;
        let Some(template) = faith.church_template.as_ref().filter(|t| t.definition != 0) else { return Ok(()) };
        let rows = filter.rows(&church.candidates);
        self.list(list, &template.name, rows.iter().map(|r| r.id as usize), |row, i| {
            let aspect = rows[i];
            for name in [c"aspect_name", c"title"] {
                let mut field = LabelNode::new(name, Some(aspect.description.main.as_bytes()), &aspect.description);
                field.row = true;
                if row.field(field)? {
                    break;
                }
            }
            row.label_tip(c"aspect_effect", &aspect.effect, &aspect.description)?;
            row.paint(IconNode::new(c"aspect_icon", &aspect.description), |w, icon| {
                panels::development::icons::aspect_texture(w, icon.0, aspect.texture.as_bytes())
            })?;
            row.button(ButtonNode::new(c"pick_aspect", click(aspect_action(aspect.add.as_ref(), None)), &aspect.pick)).map(drop)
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
            CLICKS.subscribe(&w, panels::widgets::Icon(icon.at())).unwrap();
        }
        assert_eq!(SUBSCRIBED.load(Ordering::Relaxed), 2);
        let invalid = Object::new(0x1f0).u64(GuiButton::SIGNAL, m.at(classes::ICON) as u64);
        assert!(CLICKS.subscribe(&w, panels::widgets::Icon(invalid.at())).is_err());
    }
}
