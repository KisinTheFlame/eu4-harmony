//! Building grid and province rows share the macrobuilder smooth list.
//! Resolve the actual toggle names each time the game replaces its window.
use super::*;
use eu4_harmony_core_domain::builders::{BuildingMenu, BuildingSlot};
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::points::CheckedCall;
use eu4_harmony_core_native::{
    containers,
    objects::{
        gui::{checkbox, classes, functions},
        GuiButton, GuiElement,
    },
};
use panels::{lists, tooltips::TipSet};

static ART: CheckedCall<2> = CheckedCall::direct(0x124e68c, "e8 3f f0 2d 00", "Set a building grid toggle sprite");
pub(super) fn points() -> Vec<Point> {
    vec![
        ART.point(),
        Point::method(classes::TOGGLE, GuiElement::PLACED, 0x152d5a0, "Position of the building toggle"),
        Point::method(classes::TOGGLE, GuiButton::SET_LEFT_CLICK, 0x152d660, "Building toggle accepts a left click"),
        Point::keep(0x124e970, "ff 90 40 01 00 00", "Attach a building overlay").uses(&[GuiWindow::ADD_SUBWINDOW]),
        Point::keep(0x152d5a0, "48 8b 81 20 01 00 00 48 89 02 48 8b c2 c3", "Read a toggle's grid position"),
        Point::keep(0x152d660, "88 91 11 02 00 00 c3", "Set a toggle's left click flag"),
    ]
}

#[derive(Default)]
pub(super) struct Picker {
    list: Option<lists::ManagedSmoothList<(Query, usize)>>,
    grid: Option<usize>,
    art: BTreeMap<usize, GameText>,
}
impl Picker {
    pub(super) fn retire(&mut self, m: &Memory) -> Result<()> {
        self.grid = None;
        self.art.clear();
        if let Some(list) = self.list.take() {
            list.retire(m)?;
        }
        Ok(())
    }

    pub(super) fn rows(&mut self, w: &WidgetPass, list: usize, template: &[u8], query: Query, keys: impl Iterator<Item = usize>) -> Result<Vec<usize>> {
        let keys = keys.map(|key| (query, key)).collect::<Vec<_>>();
        let rows = self.list.get_or_insert_with(|| lists::ManagedSmoothList::new(list)).update(w, template, &keys)?;
        if query != Query::Tab(Tab::Buildings) || self.grid != rows.first().copied() {
            self.grid = None;
            self.art.clear();
        }
        Ok(rows.to_vec())
    }
}

pub(super) fn list(w: &WidgetPass, root: usize) -> Result<usize> {
    let at = lists::smooth(w, root, b"content_list")?;
    if at != 0 {
        lists::smooth_visible(w, at, true)?;
        return Ok(at);
    }
    let at = w.listbox(root, b"content_list")?;
    if at != 0 {
        w.visible(at + GuiListBox::ELEMENT, true)?;
    }
    Ok(at)
}

pub(super) fn header(p: &mut Pass, root: usize, menu: &BuildingMenu) -> Result<()> {
    let header = p.w.subwindow(root, b"building_province_list_header")?;
    for (window, name) in [(root, c"macro_title"), (root, c"selected_building_title"), (header, c"selected_building_title")] {
        if let Some(field) = p.w.row_label(window, name)? {
            p.w.text(field, menu.title.as_bytes())?;
            p.tips.tip(field.0, &menu.tooltip);
        }
    }
    Ok(())
}

fn packed(pos: GuiPos) -> usize {
    let [x, y] = pos.xy();
    x as u32 as usize | ((y as u32 as usize) << 32)
}

fn position(w: &WidgetPass, toggle: usize) -> Result<GuiPos> {
    let mut xy = [0i32; 2];
    w.call(toggle, GuiElement::PLACED, &[toggle, xy.as_mut_ptr() as usize])?;
    Ok(GuiPos::from_raw(xy))
}

fn attachment(w: &WidgetPass, root: usize, manager: usize, name: &[u8]) -> Result<usize> {
    game_string::with_string(w.m, name, |key| {
        game_string::with_string(w.m, b"building_icon_overlay", |template| {
            w.check()?;
            let overlay = w.m.call(w.m.vslot(manager, GuiManager::CREATE_WINDOW)?, &[manager, template])?;
            if overlay == 0 {
                return Ok(0);
            }
            let attach = w.check().and_then(|()| w.m.call(w.m.vslot(root, GuiWindow::ADD_SUBWINDOW)?, &[root, key, overlay]));
            if let Err(error) = attach {
                w.m.call(w.m.vslot(overlay, GuiWindow::KILL)?, &[overlay])?;
                return Err(error);
            }
            w.check()?;
            Ok(overlay)
        })
    })
}

fn marks(w: &WidgetPass, overlay: usize, slot: &BuildingSlot) -> Result<()> {
    for (name, show) in [
        (c"cannot_select", slot.cannot_select),
        (c"already_built", slot.all_built),
        (c"cannot_afford", slot.cannot_afford),
        (c"obsolete", slot.obsolete),
        (c"built_building", slot.built),
    ] {
        if let Some(icon) = w.icon(overlay, name)? {
            w.scripted(icon.0, show)?;
        }
    }
    Ok(())
}

fn bind(p: &mut Pass, picker: &mut Picker, scene: usize, at: usize, slot: &BuildingSlot) -> Result<()> {
    let w = p.w;
    for sprite in &slot.sprites {
        if game_string::with_string(w.m, sprite.as_bytes(), |s| functions::FIND_SPRITE.call(w.m, [scene, s]))? == 0 {
            continue;
        }
        if picker.art.get(&at) != Some(sprite) {
            game_string::with_string(w.m, sprite.as_bytes(), |s| ART.target().call(w.m, [at, s]))?;
            picker.art.insert(at, sprite.clone());
        }
        break;
    }
    w.set(at, GuiElement::ENABLE, &[at, usize::from(slot.enabled)])?;
    w.set(at, GuiButton::SET_LEFT_CLICK, &[at, usize::from(slot.enabled)])?;
    p.tips.pair(at, &slot.tooltip, &slot.delayed);
    if slot.enabled {
        p.wanted.insert(DisplayedObjectId::from_addr(at), Intent::Local(Local::Building(slot.query, at)));
    }
    Ok(())
}

pub(super) fn select(w: &WidgetPass, host: &Host, at: usize) -> Result<()> {
    if let Some(grid) = host.buildings.grid {
        if let Some(glow) = w.icon(grid, c"current_building")? {
            let [x, y] = position(w, at)?.xy();
            w.set(glow.0, GuiElement::PLACE, &[glow.0, packed(GuiPos::new(x - 5, y - 5))])?;
            w.scripted(glow.0, true)?;
        }
    }
    Ok(())
}

pub(super) fn grid(p: &mut Pass, host: &mut Host, list: usize, menu: &BuildingMenu) -> Result<()> {
    let w = p.w;
    let m = w.m;
    let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
    let Some(scene) = manager.scene(m)? else { return Ok(()) };
    if menu.native {
        // Reserve key zero for the grid template even when the government
        // changes without a change to the active tab.
        let rows = host.rows(w, list, b"window_for_building_icon", 1..=menu.slots.len())?;
        for (root, slot) in rows.into_iter().zip(&menu.slots) {
            if let Some(button) = w.checkbox(root, b"build_button", false)? {
                bind(p, &mut host.buildings, scene.addr(), button.0, slot)?;
            }
            marks(w, root, slot)?;
            if let Some(icon) = w.icon(root, c"selected")? {
                w.scripted(icon.0, false)?;
            }
        }
        return Ok(());
    }
    let live = host.rows(w, list, b"new_buildings_entry", std::iter::once(0))?;
    let Some(root) = live.first().copied().and_then(GuiWindow::from_addr) else { return Ok(()) };
    let index = root.toggle_index_addr();
    if m.ptr(index)? != m.at(classes::WINDOW_TRIE) {
        return Ok(());
    }
    host.buildings.grid = Some(root.addr());
    if let Some(glow) = w.icon(root.addr(), c"current_building")? {
        w.scripted(glow.0, false)?;
    }
    for node in containers::chain(m, root.toggle_names(m)?, checkbox::NAME_NEXT, 4096)? {
        let name = game_string::read(m, node)?;
        let Some(key) = name.strip_prefix(b"build_") else { continue };
        let at = functions::TRIE_FIND.call(m, [index, node])?;
        if at == 0 || m.ptr(at)? != m.at(classes::TOGGLE) {
            continue;
        }
        let slot = menu.slots.iter().find(|s| s.key.as_bytes() == key);
        let cost = CString::new([key, b"_cost"].concat()).map_err(|e| e.to_string())?;
        if let Some(label) = w.row_label(root.addr(), &cost)? {
            w.scripted(label.0, slot.is_some())?;
            if let Some(slot) = slot {
                w.text(label, slot.price.as_bytes())?;
            }
        }
        let overlay_name = [b"overlay_".as_slice(), key].concat();
        let mut overlay = w.subwindow(root.addr(), &overlay_name)?;
        m.write(at + checkbox::HIDDEN, &[u8::from(slot.is_none())])?;
        w.visible(at, slot.is_some())?;
        let Some(slot) = slot else {
            w.enabled(Button(at), false)?;
            w.set(at, GuiButton::SET_LEFT_CLICK, &[at, 0])?;
            if overlay != 0 {
                w.window(overlay, false)?;
            }
            continue;
        };
        bind(p, &mut host.buildings, scene.addr(), at, slot)?;
        if overlay == 0 {
            overlay = attachment(w, root.addr(), manager.addr(), &overlay_name)?;
        }
        if overlay != 0 {
            w.set(overlay, GuiWindow::SET_POSITION, &[overlay, packed(position(w, at)?)])?;
            w.window(overlay, true)?;
            marks(w, overlay, slot)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn a_reused_toggle_only_accepts_clicks_while_bound() {
        extern "C" fn enable(at: usize, enabled: usize) {
            Memory { base: 0 }.write(at + 8, &[enabled as u8]).unwrap();
        }
        extern "C" fn accept(at: usize, left: usize) {
            Memory { base: 0 }.write(at + 9, &[left as u8]).unwrap();
        }
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::TOGGLE + GuiElement::ENABLE, enable as *const () as u64)
            .u64(classes::TOGGLE + GuiButton::SET_LEFT_CLICK, accept as *const () as u64);
        let toggle = Object::new(16).u64(0, m.at(classes::TOGGLE) as u64);
        let at = toggle.at();
        let w = WidgetPass::new(m, &|| true);
        let mut picker = Picker::default();
        for (query, enabled) in [(Query::Manufactory, true), (Query::Building(4), false), (Query::Building(5), true)] {
            let slot = BuildingSlot {
                query,
                enabled,
                key: GameText::empty(),
                sprites: Box::default(),
                price: GameText::empty(),
                tooltip: GameText::empty(),
                delayed: GameText::empty(),
                cannot_select: false,
                cannot_afford: false,
                obsolete: false,
                all_built: false,
                built: !enabled,
            };
            let mut p = Pass { w: &w, actor: Tag(1), wanted: BTreeMap::new(), tips: BTreeMap::new() };
            bind(&mut p, &mut picker, 0, at, &slot).unwrap();
            assert_eq!(m.u8(at + 8), Ok(u8::from(enabled)));
            assert_eq!(m.u8(at + 9), Ok(u8::from(enabled)));
            assert_eq!(p.wanted.remove(&DisplayedObjectId::from_addr(at)), enabled.then_some(Intent::Local(Local::Building(query, at))));
        }
    }
}
