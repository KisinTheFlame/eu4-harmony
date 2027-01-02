use super::{pages::field, *};
#[cfg(test)]
use crate::host::PanelBus as _;
use eu4_harmony_core_domain::ProvinceId;
use panels::{bindings, internal::FocusTargets};
use std::rc::Rc;

// Replacing the agenda or its targets retires the binding and any press that began on it.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Agenda {
    key: GameText,
    expires: i32,
    targets: Rc<[ProvinceId]>,
}
impl Agenda {
    fn new(agenda: &data::Agenda) -> Self {
        Self { key: agenda.key.clone(), expires: agenda.expires, targets: Rc::from(&*agenda.targets) }
    }

    pub(super) fn bind(self, button: bindings::Button) -> Result<bindings::Registration> {
        FocusTargets::bind(button, self.targets)
    }
}

pub(super) const ESTATE_GRID: usize = 0x168;
pub(super) const SHARE_GRID: usize = 0x188;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf281a0, "49 89 87 68 01 00 00", "estate grid").uses(&[ESTATE_GRID]),
        Point::keep(0xf27a31, "48 89 86 88 01 00 00", "estate shares grid").uses(&[SHARE_GRID]),
    ]
}

impl View<'_, '_> {
    fn effects(&mut self, prefix: &str, values: &[data::EstateEffect], tip: &data::Tip, icons: bool) -> Result<()> {
        for i in 1..=99 {
            let desc = field(&format!("{prefix}modifier_desc_{i}"))?;
            let icon = field(&format!("{prefix}modifier_icon_{i}"))?;
            let value = values.get(i - 1);
            let label = self.optional_label(&desc, value.map(|v| &v.text), tip)?;
            let effect = value.filter(|_| icons);
            let image = self
                .image(IconNode::new(&icon, effect.map(|_| tip)).texture(effect.map(|v| v.texture.as_bytes())).show(Visibility::Scripted(effect.is_some())))?;
            if !label && !image {
                break;
            }
        }
        Ok(())
    }
    pub(super) fn estates(
        &mut self,
        idler: usize,
        page: usize,
        c: &data::Estates,
        menu: Subpanel<Menu>,
        scrollbars: &mut privileges::PrivilegeScrollbars,
        picker_populated: &mut Option<(HostWindowId, usize, Vec<usize>)>,
    ) -> Result<()> {
        self.effects("crown_land_", &c.effects, &c.modifier_tip, c.has_crown_range)?;
        self.field(LabelNode::new(c"agenda_title", None, &c.agenda_title))?;
        let agenda = c.agenda.as_ref();
        let tip = agenda.map(|a| &a.tip);
        let targets = agenda.map_or(&[][..], |a| &a.targets);
        self.label(c"agenda_effects", agenda.map_or(&GameText::empty(), |a| &a.reward))?;
        self.image(IconNode::new(c"agenda_icon", tip).frame(agenda.map(|a| a.icon)).provinces(targets).show(Visibility::Element(agenda.is_some())))?;
        let click = agenda.map_or(Click::Inactive, |a| Click::Action { enabled: true, intent: Intent::Agenda(Agenda::new(a)) });
        self.button(ButtonNode::new(c"agenda_state", click, tip).provinces(targets).show(Visibility::Element(agenda.is_some())))?;
        let interactions = (0..c.interactions.len()).map(|i| RowSpec::new(i, b"crown_land_interaction_item"));
        self.rows(ListSpec::grid(b"crown_land_interactions"), interactions, |row, i| row.interaction(c"interaction_button", &c.interactions[i]))?;
        self.page_grid(self.memory().ptr(page + SHARE_GRID)?, b"estate_dev_share_item", c.estates.len() + 1, |row, i| {
            if let Some(item) = c.estates.get(i) {
                row.label_tip(c"dev_share_text", &item.land, &item.share_tip)?;
                row.icon(c"estate_icon", Some(item.icon), &item.share_tip)?;
            } else {
                row.label_tip(c"dev_share_text", &c.crown, &c.share_tip)?;
                row.image(IconNode::new(c"estate_icon", &c.share_tip).sprite(b"GFX_crownland"))?;
            }
            Ok(())
        })?;
        let mut active_rows = std::collections::BTreeSet::new();
        self.page_grid(self.memory().ptr(page + ESTATE_GRID)?, b"estate_item", c.estates.len(), |row, i| {
            active_rows.insert(row.window().addr());
            let item = &c.estates[i];
            row.label_tip(c"name", &item.name, &item.name_tip)?;
            row.icon(c"icon", Some(item.icon), &item.name_tip)?;
            for (name, icon, value, tip) in [
                (c"loyalty", c"loyalty_icon", &item.loyalty, &item.loyalty_tip),
                (c"influence", c"influence_icon", &item.influence, &item.influence_tip),
                (c"privileges_count", c"privileges_count_icon", &item.count, &item.count_tip),
            ] {
                row.label_tip(name, value, tip)?;
                row.image(IconNode::new(icon, tip))?;
            }
            row.effects("", &item.effects, &item.modifier_tip, true)?;
            row.granted(item, &c.manage, scrollbars)
        })?;
        scrollbars.retain_active(self.memory(), &active_rows);
        self.picker(idler, c, menu, picker_populated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bindings::BindingSet;
    use panels::{actions, panel_bus, test_publication_lock, SessionId, Viewer};

    #[test]
    fn agenda_focus_survives_text_refresh_but_retires_when_targets_or_agenda_change() {
        use eu4_harmony_core_native::test_image::Image;
        let _guard = test_publication_lock();
        panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        let image = Image::new();
        let m = image.memory();
        let click = |action: &actions::Action| {
            action.apply(m, 1, panel_bus().capture_press(action.lifetime())).unwrap();
            panel_bus().take_focus().map_or(0, |id| id.get())
        };
        let host = HostWindowId::from_addr(1);
        let button = DisplayedObjectId::from_addr(2);
        let mut bindings = BindingSet::<Agenda>::default();
        let mut bind = |agenda: &data::Agenda| {
            bindings.sync(host, BTreeMap::from([(button, Agenda::new(agenda))]), |b, a| a.bind(b)).unwrap();
            actions::Action::from(actions::published(button).unwrap())
        };
        let mut agenda = data::Agenda {
            key: GameText::from_bytes(b"one").unwrap(),
            expires: 99,
            targets: Box::new([1, 3].map(|id| ProvinceId::new(id).unwrap())),
            reward: GameText::empty(),
            tip: GameText::empty(),
            icon: 1,
        };
        let first = bind(&agenda);
        assert_eq!(click(&first), 1);
        assert!(panel_bus().keep_temporary_highlights());
        assert_eq!(panel_bus().highlighted_provinces().iter().map(|id| id.get()).collect::<Vec<_>>(), vec![1, 3]);
        agenda.tip = GameText::from_bytes(b"updated").unwrap();
        assert_eq!(click(&bind(&agenda)), 1);
        assert_eq!(click(&first), 1);
        agenda.targets.swap(0, 1);
        let reordered = bind(&agenda);
        assert_eq!(click(&first), 0);
        assert_eq!(click(&reordered), 3);
        assert_eq!(panel_bus().highlighted_provinces().iter().map(|id| id.get()).collect::<Vec<_>>(), vec![3, 1]);
        agenda.key = GameText::from_bytes(b"two").unwrap();
        let replaced = bind(&agenda);
        assert_eq!(click(&reordered), 0);
        assert_eq!(click(&replaced), 3);
        agenda.expires += 1;
        assert_eq!(click(&bind(&agenda)), 3);
        assert_eq!(click(&replaced), 0);
        agenda.targets = Box::default();
        assert_eq!(click(&bind(&agenda)), 0);
        bindings.clear();
        assert!(actions::published(button).is_none());
    }
}
