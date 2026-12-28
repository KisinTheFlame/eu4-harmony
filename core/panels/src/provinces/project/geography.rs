use super::*;
use eu4_harmony_core_native::game_heap;

const TERRAIN_NAME: usize = 0x2b8;
pub(super) const SET_TERRAIN: usize = 0x2b0;
use crate::widgets::IMAGE_SIZE;
use eu4_harmony_core_native::objects::GuiScene;
const SET_TEXTURE: usize = 0x2a8;
const RESET_TEXTURE: usize = 0x168;
static LOOKUP: CheckedCall<2> = CheckedCall::direct(0x1347e68, "e8 13 77 19 00", "resolve terrain sprite");
static IMAGE: CheckedCall<5> = CheckedCall::direct(0x1341e8a, "e8 b1 69 21 00", "create province modifier image");
pub(super) fn points() -> Vec<Point> {
    vec![
        LOOKUP.point(),
        Point::keep(0xe37c32, "0f 10 05 97 21 ef 00", "colonisation terrain sprite prefix"),
        Point::keep(0x13471a3, "48 8b 8a 88 04 00 00 48 c1 e9 20", "Province background height").uses(&[GuiScene::VIEWPORT]),
        IMAGE.point(),
        Point::keep(0x1347e93, "ff 92 b8 02 00 00", "current terrain sprite").uses(&[TERRAIN_NAME]),
        Point::keep(0x1347ee7, "4c 8b 81 b0 02 00 00", "change terrain sprite").uses(&[SET_TERRAIN]),
        Point::keep(0x1341e65, "49 8b 87 88 04 00 00", "province modifier viewport").uses(&[GuiScene::VIEWPORT]),
        Point::keep(0x1341daf, "b9 20 02 00 00", "province modifier image allocation").uses(&[IMAGE_SIZE]),
        Point::keep(0x1341eba, "4c 8b 81 a8 02 00 00", "attach province modifier image").uses(&[SET_TEXTURE]),
        Point::keep(0x1341ee1, "4c 8b 81 68 01 00 00", "reset province modifier image").uses(&[RESET_TEXTURE]),
    ]
}
impl Pass<'_, '_> {
    pub(super) fn background(&mut self, root: usize) -> Result<()> {
        let m = self.w.m;
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let Some(scene) = manager.scene(m)? else { return Ok(()) };
        let large = (scene.viewport(m)? >> 32) as i32 > 813;
        let own = self.page.owner == self.page.actor;
        for (name, show) in [
            (c"provinceview_bg", own && !large),
            (c"provinceview_bg_large", own && large),
            (c"provinceview_foreign_bg", !own && !large),
            (c"provinceview_foreign_bg_large", !own && large),
        ] {
            self.icon(root, name, show, None)?;
        }
        Ok(())
    }
    pub(super) fn state_background(&self, state: usize) -> Result<()> {
        if state == 0 {
            return Ok(());
        }
        let m = self.w.m;
        let Some(bg) = self.w.icon(state, c"states_view_bg")? else { return Ok(()) };
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let Some(scene) = manager.scene(m)? else { return Ok(()) };
        let large = (scene.viewport(m)? >> 32) as i32 > 813;
        let own = self.page.owner == self.page.actor;
        let name: &[u8] = match (own, large) {
            (true, true) => b"GFX_provinceview_bg_large_state",
            (false, true) => b"GFX_provinceview_bg_foreign_large_state",
            (true, false) => b"GFX_provinceview_bg_state",
            (false, false) => b"GFX_provinceview_bg_foreign_state",
        };
        if game_string::with_string(m, name, |s| LOOKUP.target().call(m, [scene.addr(), s]))? != 0 {
            self.sprite(bg.0, name)?;
        }
        Ok(())
    }
    pub(super) fn sprite(&self, at: usize, name: &[u8]) -> Result<()> {
        sprite_if_changed(self.w, at, name)
    }
    pub(super) fn fort_sprite(&self, root: usize, built: bool) -> Result<()> {
        let m = self.w.m;
        let (control, prefix) = if built { (c"building_fort", b"GFX_fort".as_slice()) } else { (c"no_building_fort", b"GFX_fort0".as_slice()) };
        let Some(fort) = self.w.icon(root, control)? else { return Ok(()) };
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let Some(scene) = manager.scene(m)? else { return Ok(()) };
        let names = [FortReligion, FortGroup, FortCulture]
            .into_iter()
            .map(|f| value(self.page, f))
            .filter(|s| !s.is_empty())
            .map(|s| [prefix, b"_", s].concat())
            .chain([prefix.to_vec(), b"GFX_building_default".to_vec()]);
        for name in names {
            if game_string::with_string(m, &name, |s| LOOKUP.target().call(m, [scene.addr(), s]))? != 0 {
                self.sprite(fort.0, &name)?;
                break;
            }
        }
        Ok(())
    }
    pub(super) fn building_sprite(&self, button: usize, key: &[u8]) -> Result<()> {
        let w = self.w;
        let m = w.m;
        let graphics = m.ptr(self.scope.idler().addr() + crate::layout::IDLER_MAP)?;
        if graphics == 0 {
            return Ok(());
        }
        let name = [b"GFX_".as_slice(), key].concat();
        let old = w.call(button, TERRAIN_NAME, &[button])?;
        if old == 0 || game_string::read(m, old)? != name {
            game_string::with_string(m, &name, |s| {
                if LOOKUP.target().call(m, [graphics, s])? != 0 {
                    w.set(button, SET_TERRAIN, &[button, s])?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    pub(super) fn geography(&mut self, host: &mut Display, root: usize) -> Result<()> {
        let w = self.w;
        let m = w.m;
        let graphics = m.ptr(self.scope.idler().addr() + crate::layout::IDLER_MAP)?;
        if graphics == 0 {
            return Ok(());
        }
        if let Some(icon) = w.icon(root, c"province_terrain")? {
            let name = value(self.page, TerrainSprite);
            if !name.is_empty() && m.ptr(icon.0)? == m.at(classes::ICON) {
                let suffix = name.strip_prefix(b"GFX_combat_terrain_").or_else(|| name.strip_prefix(b"GFX_terrain_"));
                let colony_name = match (self.page.query.view, suffix) {
                    (View::Colony, Some(suffix)) => {
                        let candidate = [b"GFX_colony_terrain_".as_slice(), suffix].concat();
                        let found = game_string::with_string(m, &candidate, |n| LOOKUP.target().call(m, [graphics, n]))?;
                        (found != 0).then_some(candidate)
                    }
                    _ => None,
                };
                let name = colony_name.as_deref().unwrap_or(name);
                let current = w.call(icon.0, TERRAIN_NAME, &[icon.0])?;
                if current == 0 || game_string::read(m, current)? != name {
                    game_string::with_string(m, name, |n| {
                        if colony_name.is_some() || LOOKUP.target().call(m, [graphics, n])? != 0 {
                            w.set(icon.0, SET_TERRAIN, &[icon.0, n])?
                        }
                        Ok(())
                    })?
                }
            }
            self.icon_tip(root, c"province_terrain", Terrain)?;
        }
        let top = if self.page.query.view == View::Colony { root } else { self.child(root, b"top_section_window")? };
        if top != 0 {
            let strait = self.page.strait;
            let river = self.page.river;
            for (name, show) in [(c"strait_indicator", strait), (c"river_indicator", river && strait), (c"river_indicator_2", river && !strait)] {
                self.icon(top, name, show, None)?;
            }
        }
        let templates = vec![b"province_modifier_item".as_slice(); self.page.modifiers.len()];
        self.overlap(root, c"modifiers", &templates, |pass, entry, i| {
            let modifier = &pass.page.modifiers[i];
            let Some(icon) = w.icon(entry, c"icon")? else { return Ok(()) };
            if m.ptr(icon.0)? != m.at(classes::ICON) {
                return Ok(());
            }
            pass.scope.image_at(icon, IconNode::new(c"icon", &modifier.tip).show(Visibility::Scripted(true)), |w, icon| {
                pass.outputs.apply_modifier_icon(w, host, icon.0, &modifier.icon)?;
                w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(modifier.enabled)])
            })?;
            pass.icon(entry, c"prov_modifier_bg", true, None)
        })
    }
}
impl Outputs {
    pub(super) fn apply_modifier_icon(
        &mut self,
        w: &WidgetPass,
        host: &Display,
        icon_addr: usize,
        modifier_icon: &eu4_harmony_core_domain::provinces::ModifierIcon,
    ) -> Result<()> {
        if w.m.ptr(icon_addr)? != w.m.at(classes::ICON) {
            return Ok(());
        }
        let id = DisplayedObjectId::from_addr(icon_addr);
        if host.images.get(&id) != Some(modifier_icon) {
            match modifier_icon {
                eu4_harmony_core_domain::provinces::ModifierIcon::Texture(path) => {
                    if !path.is_empty() {
                        Self::modifier_texture(w, icon_addr, path.as_bytes())?;
                    }
                }
                eu4_harmony_core_domain::provinces::ModifierIcon::Sprite(name) => {
                    if !name.is_empty() {
                        game_string::with_string(w.m, name.as_bytes(), |s| w.set(icon_addr, SET_TERRAIN, &[icon_addr, s]))?;
                    }
                }
            }
        }
        self.applied_images.insert(id, modifier_icon.clone());
        Ok(())
    }
    fn modifier_texture(w: &WidgetPass, at: usize, path: &[u8]) -> Result<()> {
        let m = w.m;
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let Some(scene) = manager.scene(m)? else { return Ok(()) };
        let scene = scene.addr();
        let viewport = m.u64(scene + GuiScene::VIEWPORT)?;
        let size = (viewport & 0xffff) | ((viewport >> 16) & 0xffff0000);
        let fallback = game_string::with_string(m, b"GFX_idea_unknown", |s| LOOKUP.target().call(m, [scene, s]))?;
        game_string::with_string(m, path, |s| {
            w.check()?;
            let ptr = game_heap::new(m, IMAGE_SIZE)?;
            if ptr == 0 {
                return Err("cannot allocate province modifier image".into());
            }
            let image = match IMAGE.target().call(m, [ptr, size as usize, s, fallback, scene]) {
                Ok(image) => image,
                Err(error) => {
                    game_heap::delete(m, ptr, IMAGE_SIZE)?;
                    return Err(error);
                }
            };
            w.set(at, SET_TEXTURE, &[at, image])?;
            w.set(at, RESET_TEXTURE, &[at, 0])
        })
    }
}
pub(super) fn sprite_if_changed(w: &WidgetPass, at: usize, name: &[u8]) -> Result<()> {
    let old = w.call(at, TERRAIN_NAME, &[at])?;
    if old == 0 || game_string::read(w.m, old)? != name {
        game_string::with_string(w.m, name, |s| w.set(at, SET_TERRAIN, &[at, s]))?;
    }
    Ok(())
}
