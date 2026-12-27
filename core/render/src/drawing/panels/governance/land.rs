use super::{pages::field, *};
use eu4_harmony_core_world::domain::ProvinceId;
use panels::{bindings, internal::ProvinceCycle};
use std::rc::Rc;

// Keep the cursor across changes to the agenda text. Replacing the agenda
// or its targets retires the binding and any press that began on it.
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
        ProvinceCycle::bind(button, self.targets)
    }
}

impl View<'_> {
    fn effects(&mut self, root: usize, prefix: &str, values: &[data::EstateEffect], tip: &data::Tip, icons: bool) -> Result<()> {
        // All visible modifiers in a row share the whole set's tooltip.
        for i in 1..=99 {
            let desc = field(&format!("{prefix}modifier_desc_{i}"))?;
            let icon = field(&format!("{prefix}modifier_icon_{i}"))?;
            let label = self.widgets.label(root, &desc)?;
            let icon = self.widgets.icon(root, &icon)?;
            if label.is_none() && icon.is_none() {
                break;
            }
            let value = values.get(i - 1);
            if let Some(label) = label {
                self.widgets.visible(label.0, value.is_some())?;
                if let Some(t) = value {
                    self.widgets.text(label, t.text.as_bytes())?;
                    self.tips.tip(label.0, tip);
                }
            }
            if let Some(icon) = icon {
                if let Some(effect) = value.filter(|_| icons) {
                    panels::development::icons::texture(&self.widgets, icon.0, effect.texture.as_bytes())?;
                    self.widgets.scripted(icon.0, true)?;
                    self.tips.tip(icon.0, tip);
                } else {
                    self.widgets.scripted(icon.0, false)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn estates(&mut self, idler: usize, page: usize, root: usize, c: &data::Estates) -> Result<()> {
        self.pie(page, c)?;
        self.effects(root, "crown_land_", &c.effects, &c.modifier_tip, c.has_crown_range)?;
        if let Some(title) = self.widgets.label(root, c"agenda_title")? {
            self.tips.tip(title.0, &c.agenda_title);
        }
        if let Some(agenda) = &c.agenda {
            self.label(root, c"agenda_effects", &agenda.reward)?;
            self.icon(root, c"agenda_icon", Some(agenda.icon), &agenda.tip)?;
        } else {
            self.label(root, c"agenda_effects", &GameText::empty())?;
            self.icon(root, c"agenda_icon", None, &GameText::empty())?;
        }
        if let Some(b) = self.widgets.button(root, c"agenda_state")? {
            self.widgets.visible(b.0, c.agenda.is_some())?;
            if let Some(agenda) = &c.agenda {
                self.widgets.enabled(b, true)?;
                self.tips.tip(b.0, &agenda.tip);
                self.bind(b.0, Intent::Agenda(Agenda::new(agenda)));
            }
        }
        let grid = self.special(root, b"crown_land_interactions", false)?;
        let buttons = self.windows(grid, false, b"crown_land_interaction_item", c.interactions.len())?;
        for (row, item) in buttons.into_iter().zip(&c.interactions) {
            self.interaction(row, c"interaction_button", item)?;
        }
        let shares = self.windows(self.widgets.m.ptr(page + rows::SHARE_GRID)?, false, b"estate_dev_share_item", c.estates.len() + 1)?;
        for (i, row) in shares.into_iter().enumerate() {
            if let Some(item) = c.estates.get(i) {
                self.label_pair(row, c"dev_share_text", &item.land, &item.share_tip)?;
                self.icon_pair(row, c"estate_icon", Some(item.icon), &item.share_tip)?;
            } else {
                self.label_pair(row, c"dev_share_text", &c.crown, &c.share_tip)?;
                if let Some(icon) = self.widgets.icon(row, c"estate_icon")? {
                    self.sprite(icon.0, b"GFX_crownland")?;
                    self.tips.tip(icon.0, &c.share_tip);
                }
            }
        }
        let estates = self.windows(self.widgets.m.ptr(page + rows::ESTATE_GRID)?, false, b"estate_item", c.estates.len())?;
        for (row, item) in estates.into_iter().zip(&c.estates) {
            self.label_pair(row, c"name", &item.name, &item.name_tip)?;
            self.icon_pair(row, c"icon", Some(item.icon), &item.name_tip)?;
            for (name, icon, value, tip) in [
                (c"loyalty", c"loyalty_icon", &item.loyalty, &item.loyalty_tip),
                (c"influence", c"influence_icon", &item.influence, &item.influence_tip),
                (c"privileges_count", c"privileges_count_icon", &item.count, &item.count_tip),
            ] {
                self.label_pair(row, name, value, tip)?;
                if let Some(icon) = self.widgets.icon(row, icon)? {
                    self.tips.tip(icon.0, tip);
                }
            }
            self.effects(row, "", &item.effects, &item.modifier_tip, true)?;
            self.granted(row, item, &c.manage)?;
        }
        self.picker(idler, c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use panels::{actions, test_publication_lock, world_executor, SessionId, Viewer};

    #[test]
    fn agenda_focus_survives_text_refresh_but_retires_when_targets_or_agenda_change() {
        use crate::drawing::map::{SHAPES, SHAPE_SIZE};
        use eu4_harmony_core_native::{
            objects::{camera::functions::LOOK_AT_POSITION, campaign::globals},
            test_image::{Image, Object},
        };
        extern "C" fn focus(idler: &mut i32, x: i32, _: i32) -> usize {
            *idler = x;
            0
        }
        let _guard = test_publication_lock();
        world_executor().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
        // Only static map geometry and the camera are present on this thread.
        let image = Image::new();
        let shapes = Object::new(4 * SHAPE_SIZE);
        shapes.set(SHAPE_SIZE, &[1; SHAPE_SIZE]);
        shapes.set(3 * SHAPE_SIZE, &[3; SHAPE_SIZE]);
        let map = Object::new(SHAPES + 16).u64(SHAPES, shapes.at() as u64).u64(SHAPES + 8, (shapes.at() + 4 * SHAPE_SIZE) as u64);
        let m = image.u64(globals::MAP, map.at() as u64).function(LOOK_AT_POSITION.rva(), focus as *const ()).memory();
        let click = |action: &actions::Action| {
            let mut x = 0i32;
            action.apply(m, &raw mut x as usize, world_executor().capture_press(action.lifetime())).unwrap();
            x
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
        assert_eq!(click(&first), 0x0101);
        agenda.tip = GameText::from_bytes(b"updated").unwrap();
        assert_eq!(click(&bind(&agenda)), 0x0303);
        assert_eq!(click(&first), 0x0101);
        agenda.targets.swap(0, 1);
        let reordered = bind(&agenda);
        assert_eq!(click(&first), 0);
        assert_eq!(click(&reordered), 0x0303);
        agenda.key = GameText::from_bytes(b"two").unwrap();
        let replaced = bind(&agenda);
        assert_eq!(click(&reordered), 0);
        assert_eq!(click(&replaced), 0x0303);
        agenda.expires += 1;
        assert_eq!(click(&bind(&agenda)), 0x0303);
        assert_eq!(click(&replaced), 0);
        agenda.targets = Box::default();
        assert_eq!(click(&bind(&agenda)), 0);
        bindings.clear();
        assert!(actions::published(button).is_none());
    }
}
