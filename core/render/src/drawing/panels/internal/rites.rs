use super::*;
use eu4_harmony_core_world::domain::internal::Religion;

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
        Aspect | Anglican | Hussite => Picker {
            screen: b"aspect_selection_screen",
            list: b"aspect_listbox",
            template: match kind {
                Anglican => b"countryreligionview_aspectitem_anglican",
                Hussite => b"countryreligionview_aspectitem_hussite",
                _ => b"countryreligionview_aspectitem_protestant",
            },
            title: c"aspect_name",
            choose: c"pick_aspect",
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

impl Pass<'_> {
    pub(super) fn faith_controls(&mut self, root: usize, r: &Religion) -> Result<()> {
        use Rite::*;
        for inactive in [b"shinto_specific_window".as_slice(), b"buddhist_specific_window", b"jewish_specific_window", b"totemism_ancestor_window"] {
            self.window(root, inactive, false)?;
        }
        let items = |kind| r.options.iter().find(|o| o.kind == kind).map_or(&[][..], |o| o.items.as_ref());
        let active = |kind| !items(kind).is_empty();
        self.gurus(root, items(Guru), items(Teaching))?;
        let selected = match self.state.selection.popup {
            Some(Local::Rite(kind)) if active(kind) => Some(kind),
            _ => None,
        };
        let aspect = if active(Hussite) { Hussite } else { Aspect };
        let mut harmony = 0;
        for (kind, name, control) in [
            (Deity, b"personal_deity".as_slice(), c"pick_deity"),
            (Cult, b"fetishist_cult", c"pick_cult"),
            (Icon, b"orthodox_specific_window", c"pick_icon_button"),
            (Scholar, b"religious_school_window", c"invite_scholar_button"),
            (Harmonize, b"confucianism_specific_window", c"harmonizing_with_button"),
            (aspect, b"protestant_specific_window", c"view_aspects"),
            (Anglican, b"anglican_specific_window", c"view_aspects"),
        ] {
            let window = self.window(root, name, active(kind))?;
            if window == 0 {
                continue;
            }
            if kind == Harmonize {
                harmony = window
            }
            self.local(window, control, Local::Rite(kind))?;
            let label = match kind {
                Deity => Some(c"deity_name"),
                Cult => Some(c"cult_name"),
                Scholar => Some(c"religious_school_name"),
                _ => None,
            };
            if let Some(name) = label {
                let current = items(kind).iter().find(|e| e.frame == 2);
                self.label(window, name, current.map_or(&GameText::empty(), |e| &e.choice.title))?;
            }
        }
        for (kind, name) in [(Convert, c"convert_button"), (Secondary, c"convert_secondary_button")] {
            if let Some(b) = self.widgets.button(root, name)? {
                self.widgets.enabled(b, active(kind))?;
                if active(kind) {
                    self.bind(b, Action::Local(Local::Rite(kind)))?
                }
            }
        }
        for kind in [Convert, Deity, Cult, Icon, Scholar, Aspect, Harmonize] {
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
            let Some(kind) = selected else { continue };
            let Some(p) = picker(kind) else { continue };
            let back = if matches!(kind, Convert | Secondary | Harmonize) { c"back_button" } else { c"cancel" };
            self.local(popup, back, Local::Back)?;
            self.list(popup, p.list, p.template, items(kind), |pass, row, item| {
                pass.label(row, p.title, &item.choice.title)?;
                pass.command(row, p.choose, &item.choice)
            })?;
        }
        let fervor = self.window(root, b"fervor_specific_window", active(Fervor))?;
        if fervor != 0 {
            let rows = self.group(fervor, c"powers", items(Fervor).iter().map(|e| e.id).collect(), |_| b"fervor_power_entry")?;
            for (row, item) in rows.into_iter().zip(items(Fervor)) {
                self.command(row, c"power", &item.choice)?;
                if let Some(icon) = self.widgets.icon(row, c"power_enabled")? {
                    self.widgets.scripted(icon.0, item.frame == 2)?
                }
            }
        }
        let coptic = self.window(root, b"coptic_specific_window", active(Blessing))?;
        if coptic != 0 {
            let rows = self.group(coptic, c"blessings", items(Blessing).iter().map(|e| e.id).collect(), |_| b"countryreligionview_blessingitem")?;
            for (row, item) in rows.into_iter().zip(items(Blessing)) {
                if let Some(icon) = self.widgets.icon(row, c"blessing_icon")? {
                    self.tip(icon.0, &item.choice)
                }
            }
        }
        Ok(())
    }
}
