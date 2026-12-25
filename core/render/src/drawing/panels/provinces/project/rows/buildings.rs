use super::*;
use eu4_harmony_core_native::objects::{
    gui::{checkbox, functions, window_gui},
    GuiButton,
};
use eu4_harmony_core_world::domain::provinces::{Plot, PlotKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selector {
    Closed,
    Small,
    Large,
}

impl Selector {
    const LARGE_HEIGHT: i32 = 814;

    fn for_province(height: i32, requested: bool, buildable: bool) -> Self {
        if !requested || !buildable {
            Self::Closed
        } else if height >= Self::LARGE_HEIGHT {
            Self::Large
        } else {
            Self::Small
        }
    }
}

impl Pass<'_> {
    pub(super) fn buildings(&mut self, host: &mut Host, buildings: usize) -> Result<()> {
        if buildings == 0 {
            return Ok(());
        }
        let m = self.w.m;
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let Some(scene) = manager.scene(m)? else { return Ok(()) };
        let height = (scene.viewport(m)? >> 32) as i32;
        let large = height >= Selector::LARGE_HEIGHT;
        let native = self.page.native_buildings;
        let small_native = self.show(buildings, b"natives_buildings_window", native && !large)?;
        let large_native = self.show(buildings, b"natives_buildings_window_large", native && large)?;
        let natives = if large { large_native } else { small_native };
        let general = self.show(buildings, b"general_buildings_window", !native)?;
        if general != 0 {
            let windows = host.plots.update(self.w, manager, general, &self.page.plots)?;
            for (&at, plot) in windows.iter().zip(&self.page.plots) {
                self.plot(at, scene.addr(), plot)?;
            }
            self.trade_center(host, general)?;
        } else {
            host.plots.retire(self.w, host.live.root.addr())?;
        }
        if native {
            self.show(buildings, b"province_values_window", false)?;
            self.building_rows(host, natives, true)?;
        }
        self.province_values(if native { natives } else { buildings })?;
        self.projects(host, buildings)?;
        let selected = Selector::for_province(height, host.local.building_list, self.page.buildable);
        let small = self.show(buildings, b"select_building", selected == Selector::Small)?;
        let tall = self.show(buildings, b"select_building_large", selected == Selector::Large)?;
        let selector = match selected {
            Selector::Closed => 0,
            Selector::Small => small,
            Selector::Large => tall,
        };
        host.local.building_list = selector != 0;
        if let Some(close) = self.w.button(buildings, c"building_close_button")? {
            self.w.scripted(close.0, selector == 0)?;
        }
        if selector == 0 {
            host.building_art.clear();
            return self.local(buildings, c"building_close_button", Local::Buildings);
        }
        self.local(selector, c"back_button", Local::BuildingList(false))?;
        self.local(selector, c"close_button", Local::BuildingList(false))?;
        if host.row_selector == Some(selector) || !self.grid(host, selector, scene.addr())? {
            host.row_selector = Some(selector);
            host.building_art.clear();
            self.building_rows(host, selector, false)?;
        }
        Ok(())
    }

    fn plot_tip(&mut self, at: usize, plot: &Plot) {
        self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(plot.tip.main.clone(), plot.tip.delayed.clone()));
    }

    fn plot(&mut self, root: usize, scene: usize, plot: &Plot) -> Result<()> {
        let w = self.w;
        let constructing = matches!(plot.kind, PlotKind::Constructing { .. });
        let selectable = self.page.buildable && self.page.empty_enabled;
        if let Some(b) = w.button(root, c"building")? {
            for sprite in &plot.sprites {
                if self.has_sprite(scene, sprite.as_bytes())? {
                    self.sprite(b.0, sprite.as_bytes())?;
                    break;
                }
            }
            if matches!(plot.kind, PlotKind::Locked { .. }) {
                self.sprite(b.0, b"GFX_locked_building_slot")?;
            }
            w.visible(b.0, true)?;
            w.set(b.0, GuiButton::SET_LEFT_CLICK, &[b.0, 1])?;
            match plot.kind {
                PlotKind::Empty if selectable => {
                    w.set(b.0, GuiElement::ENABLE_INPUT, &[b.0])?;
                    self.local(root, c"building", Local::BuildingList(true))?;
                }
                PlotKind::Locked { available, .. } if selectable => {
                    w.set(b.0, GuiElement::ENABLE_INPUT, &[b.0])?;
                    w.enabled(b, available)?;
                    if available {
                        self.local(root, c"building", Local::BuildingList(true))?;
                    }
                }
                PlotKind::Constructing { cancel, .. } => {
                    w.set(b.0, GuiElement::ENABLE_INPUT, &[b.0])?;
                    if let Some(cmd) = cancel {
                        self.choice(root, c"building", cmd, false)?;
                    } else {
                        w.enabled(b, false)?;
                    }
                }
                PlotKind::Built { upgrade, .. } => {
                    w.set(b.0, GuiElement::ENABLE_INPUT, &[b.0])?;
                    if let Some(cmd) = upgrade {
                        self.choice(root, c"building", cmd, false)?;
                    } else {
                        w.enabled(b, true)?;
                        w.set(b.0, GuiButton::SET_LEFT_CLICK, &[b.0, 0])?;
                    }
                }
                _ => w.set(b.0, GuiElement::DISABLE_INPUT, &[b.0])?,
            }
            w.set(b.0, GuiButton::SET_CONSTRUCTING, &[b.0, usize::from(constructing)])?;
            self.plot_tip(b.0, plot);
        }
        if let Some(b) = w.button(root, c"building_canbuild")? {
            let show = match plot.kind {
                PlotKind::Built { upgrade: Some(cmd), .. } => self.page.choices.iter().any(|c| c.action == cmd && c.command.is_some()),
                PlotKind::Empty => selectable,
                PlotKind::Locked { available, .. } => available && selectable,
                _ => false,
            };
            w.scripted(b.0, show)?;
            if show {
                if let PlotKind::Built { upgrade: Some(cmd), .. } = plot.kind {
                    self.choice(root, c"building_canbuild", cmd, false)?;
                } else {
                    self.local(root, c"building_canbuild", Local::BuildingList(true))?;
                }
                self.plot_tip(b.0, plot);
            }
        }
        if let Some(b) = w.button(root, c"building_destroy")? {
            if let PlotKind::Built { destroy: Some(cmd), .. } = plot.kind {
                w.scripted(b.0, true)?;
                self.choice(root, c"building_destroy", cmd, false)?;
            } else {
                w.scripted(b.0, false)?;
            }
        }
        if let Some(status) = w.icon(root, c"building_status")? {
            if constructing {
                w.frame(FrameTarget::Icon(status), 3)?;
            }
            w.visible(status.0, false)?;
        }
        for name in [c"building_progress", c"building_currentlybuilding"] {
            if let Some(icon) = w.icon(root, name)? {
                w.visible(icon.0, constructing)?;
                if let PlotKind::Constructing { percent, .. } = plot.kind {
                    if name == c"building_progress" {
                        w.set(icon.0, SET_PROGRESS, &[icon.0, usize::from(percent)])?;
                    }
                    self.plot_tip(icon.0, plot);
                }
            }
        }
        if let Some(label) = w.label(root, c"required_development")? {
            w.scripted(label.0, matches!(plot.kind, PlotKind::Locked { .. }))?;
            if let PlotKind::Locked { required, .. } = plot.kind {
                w.text(label, required.to_string().as_bytes())?;
                self.plot_tip(label.0, plot);
            }
        }
        Ok(())
    }

    fn build_choice(&mut self, at: usize, cmd: Action) -> Result<()> {
        let choice = self.page.choices.iter().find(|c| c.action == cmd);
        let enabled = choice.is_some_and(|c| c.command.is_some());
        self.w.set(at, GuiElement::ENABLE, &[at, usize::from(enabled)])?;
        if let Some(choice) = choice {
            let id = DisplayedObjectId::from_addr(at);
            self.tips.insert(id, HoverContent::new(choice.tip.clone(), choice.delayed.clone()));
            if let Some(command) = &choice.command {
                self.wanted.insert(id, Intent::Construct(command.clone()));
            }
        }
        Ok(())
    }

    fn building_rows(&mut self, host: &mut Host, selector: usize, native: bool) -> Result<()> {
        let rows = self.page.rows.iter().filter(|r| matches!(r.choice, Some(Action::Build(_))));
        let keys = rows.clone().map(|r| r.identity).collect::<Vec<_>>();
        let list = if native { b"buildings".as_slice() } else { b"list1" };
        let template = if native { b"native_building_entry".as_slice() } else { b"possible_building_entry" };
        for (at, row) in self.list(host, selector, list, template, &keys)?.into_iter().zip(rows) {
            self.label(at, if native { c"building_name" } else { c"name" }, row.name.as_bytes())?;
            self.label(at, if native { c"building_cost" } else { c"cost" }, row.amount.as_bytes())?;
            if native {
                self.label(at, c"building_effect", b"")?;
                for name in [c"building_status", c"building_progress", c"building_currentlybuilding"] {
                    self.icon(at, name, false, None)?;
                }
                for name in [c"building_destroy", c"building_canbuild"] {
                    self.button_visible(at, name, false)?;
                }
            }
            if let (Some(cmd), Some(b)) = (row.choice, self.w.button(at, c"building")?) {
                if let Some(slot) = self.page.slots.iter().find(|slot| slot.identity == row.identity) {
                    self.building_sprite(b.0, slot.key.as_bytes())?;
                }
                if native {
                    self.choice(at, c"building", cmd, false)?;
                } else {
                    self.build_choice(b.0, cmd)?;
                }
            }
        }
        Ok(())
    }

    fn has_sprite(&self, scene: usize, name: &[u8]) -> Result<bool> {
        let m = self.w.m;
        Ok(game_string::with_string(m, name, |s| functions::FIND_SPRITE.call(m, [scene, s]))? != 0)
    }

    fn grid_sprite(&self, scene: usize, key: &[u8]) -> Result<Vec<u8>> {
        let base = [b"GFX_".as_slice(), key].concat();
        for suffix in [FortReligion, FortGroup, FortCulture].map(|field| value(self.page, field)) {
            if !suffix.is_empty() {
                let name = [base.as_slice(), b"_", suffix].concat();
                if self.has_sprite(scene, &name)? {
                    return Ok(name);
                }
            }
        }
        Ok(if self.has_sprite(scene, &base)? { base } else { b"GFX_building_default".to_vec() })
    }

    fn grid(&mut self, host: &mut Host, selector: usize, scene: usize) -> Result<bool> {
        let windows = self.list(host, selector, b"list1", b"new_buildings_entry2", &[u64::MAX])?;
        let Some(root) = windows.first().copied().and_then(GuiWindow::from_addr) else { return Ok(false) };
        let m = self.w.m;
        let index = root.toggle_index_addr();
        if m.ptr(index)? != m.at(classes::WINDOW_TRIE) {
            return Ok(false);
        }
        let gui = root.addr() + GuiWindow::GUI;
        game_string::with_string(m, b"province_view", |s| self.w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, s]))?;
        let mut toggles = BTreeMap::new();
        for node in containers::chain(m, root.toggle_names(m)?, checkbox::NAME_NEXT, 4096)? {
            let name = game_string::read(m, node)?;
            let Some(key) = name.strip_prefix(b"build_") else { continue };
            let at = functions::TRIE_FIND.call(m, [index, node])?;
            if at == 0 || m.ptr(at)? != m.at(classes::TOGGLE) {
                continue;
            }
            toggles.insert(key.to_vec(), at);
        }
        // The manufactory control represents the building for this trade good.
        // A mod can add types without extending the grid. In that case the
        // variable-length list keeps every published choice reachable.
        let mut choices = BTreeMap::new();
        for row in self.page.rows.iter().filter(|r| matches!(r.choice, Some(Action::Build(_)))) {
            let Some(slot) = self.page.slots.iter().find(|s| s.identity == row.identity) else { return Ok(false) };
            let key = if slot.manufactory && toggles.contains_key(b"manufactory".as_slice()) { b"manufactory".as_slice() } else { slot.key.as_bytes() };
            if !toggles.contains_key(key) || choices.insert(key, (row, slot)).is_some() {
                return Ok(false);
            }
        }
        let mut art = BTreeMap::new();
        for (key, at) in toggles {
            let key = key.as_slice();
            let row = choices.get(key).copied();
            let cost = std::ffi::CString::new([key, b"_cost"].concat()).map_err(|e| e.to_string())?;
            self.w.visible(at, row.is_some())?;
            if let Some(label) = self.w.label(root.addr(), &cost)? {
                self.w.visible(label.0, row.is_some())?;
                if let Some((row, _)) = row {
                    self.w.text(label, row.amount.as_bytes())?;
                }
            }
            let Some((cmd, slot)) = row.and_then(|(r, slot)| r.choice.map(|cmd| (cmd, slot))) else {
                self.w.set(at, GuiElement::ENABLE, &[at, 0])?;
                continue;
            };
            let id = DisplayedObjectId::from_addr(at);
            let name = self.grid_sprite(scene, slot.key.as_bytes())?;
            if host.building_art.get(&id) != Some(&name) {
                game_string::with_string(m, &name, |s| TOGGLE_SPRITE.target().call(m, [at, s]))?;
            }
            art.insert(id, name);
            self.build_choice(at, cmd)?;
        }
        host.building_art = art;
        Ok(!host.building_art.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::Selector;

    #[test]
    fn building_choices_require_both_a_request_and_permission_at_either_height() {
        for (height, size) in [(813, Selector::Small), (814, Selector::Large)] {
            assert_eq!(Selector::for_province(height, true, true), size);
            assert_eq!(Selector::for_province(height, false, true), Selector::Closed);
            assert_eq!(Selector::for_province(height, true, false), Selector::Closed);
        }
    }
}
