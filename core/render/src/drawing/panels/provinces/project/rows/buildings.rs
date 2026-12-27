use super::*;
use crate::drawing::panels::provinces::{BuildingColumn, BuildingSort};
use eu4_harmony_core_native::objects::{
    gui::{checkbox, functions, window_gui},
    GuiButton,
};
use eu4_harmony_core_world::domain::provinces::{BuildingSlot, GridOverlay, Plot, PlotKind, Row};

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

fn uncolored_name(bytes: &[u8]) -> &[u8] {
    let bytes = bytes.strip_prefix(b"\xa7Y").unwrap_or(bytes);
    bytes.strip_suffix(b"\xa7!").unwrap_or(bytes)
}

impl BuildingSort {
    fn sort(self, rows: &mut [&Row], slots: &[BuildingSlot]) {
        let indexed = rows.iter().copied().enumerate().collect::<Vec<_>>();
        let mut indices = (0..indexed.len()).collect::<Vec<_>>();
        match self.column {
            Some(BuildingColumn::Name) => {
                let keys = indexed.iter().map(|(_, r)| uncolored_name(r.name.as_bytes()).to_ascii_lowercase()).collect::<Vec<_>>();
                indices.sort_by(
                    |&a, &b| {
                        if self.reversed {
                            keys[b].cmp(&keys[a]).then_with(|| b.cmp(&a))
                        } else {
                            keys[a].cmp(&keys[b]).then_with(|| a.cmp(&b))
                        }
                    },
                );
            }
            Some(BuildingColumn::Cost) => {
                let prices = slots.iter().map(|s| (s.identity, s.base_cost)).collect::<BTreeMap<_, _>>();
                // Both native cost comparisons are strict. The merge takes
                // the right half first on ties in either direction.
                indices.sort_by(|&a, &b| {
                    let left = prices.get(&indexed[a].1.identity).copied().unwrap_or_default();
                    let right = prices.get(&indexed[b].1.identity).copied().unwrap_or_default();
                    let order = if self.reversed { left.cmp(&right) } else { right.cmp(&left) };
                    order.then_with(|| b.cmp(&a))
                });
            }
            // Neither time mode has a comparator in the game's list builder.
            Some(BuildingColumn::Time) | None => return,
        }
        for (dst, idx) in rows.iter_mut().zip(indices) {
            *dst = indexed[idx].1;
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
            for (name, column) in [(c"sort_name", BuildingColumn::Name), (c"sort_cost", BuildingColumn::Cost), (c"sort_time", BuildingColumn::Time)] {
                self.local(natives, name, Local::SortBuildings(column))?;
            }
            self.building_rows(host, natives, true)?;
        }
        self.province_values(if native { natives } else { buildings })?;
        self.projects(host, buildings, scene.addr())?;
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
        let mut rows = self.page.rows.iter().filter(|r| matches!(r.choice, Some(Action::Build(_)))).collect::<Vec<_>>();
        if native {
            host.local.building_sort.sort(&mut rows, &self.page.slots);
        }
        let keys = rows.iter().map(|r| r.identity).collect::<Vec<_>>();
        let list = if native { b"buildings".as_slice() } else { b"list1" };
        let template = if native { b"native_building_entry".as_slice() } else { b"possible_building_entry" };
        for (at, row) in self.list(host, selector, list, template, &keys)?.into_iter().zip(rows) {
            self.label(at, if native { c"building_name" } else { c"name" }, row.name.as_bytes())?;
            self.label(at, if native { c"building_cost" } else { c"cost" }, row.amount.as_bytes())?;
            if native {
                self.label(at, c"building_effect", row.effect.as_bytes())?;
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

    pub(super) fn has_sprite(&self, scene: usize, name: &[u8]) -> Result<bool> {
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

    fn ensure_grid_overlay(&self, manager: GuiManager, root: usize, key: &[u8], toggle_at: usize) -> Result<usize> {
        let m = self.w.m;
        let overlay_name = [b"overlay_".as_slice(), key].concat();
        let existing = self.child(root, &overlay_name)?;
        if existing != 0 {
            if m.u8(existing + GuiWindow::OPEN)? == 0 {
                self.w.window(existing, true)?;
            }
            return Ok(existing);
        }
        let sub = game_string::with_string(m, &overlay_name, |sub_key| {
            game_string::with_string(m, b"building_icon_overlay", |tmpl| {
                self.w.check()?;
                let sub = m.call(m.vslot(manager.addr(), GuiManager::CREATE_WINDOW)?, &[manager.addr(), tmpl])?;
                if sub == 0 {
                    return Err("missing building overlay template".into());
                }
                let attach = self.w.check().and_then(|()| {
                    if m.ptr(sub)? != m.at(classes::WINDOW) {
                        return Err("unexpected building overlay template".into());
                    }
                    m.call(m.vslot(root, GuiWindow::ADD_SUBWINDOW)?, &[root, sub_key, sub])
                });
                if let Err(error) = attach {
                    m.call(m.vslot(sub, GuiWindow::KILL)?, &[sub])?;
                    return Err(error);
                }
                self.w.check()?;
                Ok(sub)
            })
        })?;
        let pos_obj = self.w.call(toggle_at, OVERLAY_POS_SLOT, &[toggle_at])?;
        if pos_obj != 0 {
            let mut scratch = 0u64;
            let out_ptr = self.w.call(pos_obj, POS_READ_SLOT, &[pos_obj, &raw mut scratch as usize])?;
            let packed = if out_ptr != 0 { m.u64(out_ptr)? as usize } else { scratch as usize };
            self.w.set(sub, OVERLAY_POS_SLOT, &[sub, packed])?;
        }
        let gui = sub + GuiWindow::GUI;
        game_string::with_string(m, b"province_view", |s| self.w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, s]))?;
        self.w.window(sub, true)?;
        for name in [c"obsolete", c"built_building"] {
            if let Some(icon) = self.w.icon(sub, name)? {
                self.w.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, 0])?;
            }
        }
        Ok(sub)
    }

    fn grid(&mut self, host: &mut Host, selector: usize, scene: usize) -> Result<bool> {
        let Some(manager) = GuiManager::current(self.w.m)? else { return Ok(false) };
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
        if self.page.grid_buildings.is_empty() {
            return Ok(false);
        }
        // The manufactory control represents the building for this trade good.
        // A mod can add types without extending the grid. In that case the
        // variable-length list keeps every published choice reachable.
        let mut by_key = BTreeMap::new();
        for gb in &self.page.grid_buildings {
            let key = gb.toggle_key.as_bytes();
            if !toggles.contains_key(key) || by_key.insert(key, gb).is_some() {
                return Ok(false);
            }
        }
        let mut art = BTreeMap::new();
        for (key, at) in toggles {
            let key = key.as_slice();
            let gb = by_key.get(key).copied();
            let cost = std::ffi::CString::new([key, b"_cost"].concat()).map_err(|e| e.to_string())?;
            self.w.visible(at, gb.is_some())?;
            if let Some(label) = self.w.label(root.addr(), &cost)? {
                self.w.visible(label.0, gb.is_some())?;
                if let Some(gb) = gb {
                    self.w.text(label, gb.cost.as_bytes())?;
                }
            }
            let Some(gb) = gb else {
                let overlay_name = [b"overlay_".as_slice(), key].concat();
                let ov = self.child(root.addr(), &overlay_name)?;
                if ov != 0 {
                    self.w.window(ov, false)?;
                }
                self.w.set(at, GuiElement::ENABLE, &[at, 0])?;
                continue;
            };
            let id = DisplayedObjectId::from_addr(at);
            let name = if gb.gold_manufactory { b"GFX_manufactory".to_vec() } else { self.grid_sprite(scene, gb.sprite_key.as_bytes())? };
            if host.building_art.get(&id) != Some(&name) {
                game_string::with_string(m, &name, |s| TOGGLE_SPRITE.target().call(m, [at, s]))?;
            }
            art.insert(id, name);
            self.w.set(at, GuiElement::ENABLE, &[at, usize::from(gb.enabled)])?;
            self.w.set(at, GuiButton::SET_LEFT_CLICK, &[at, usize::from(gb.left_click)])?;
            self.tips.tip(at, &gb.tip);
            let intent = gb
                .action
                .and_then(|cmd| self.page.choices.iter().find(|c| c.action == cmd))
                .and_then(|c| c.command.as_ref())
                .map_or(Intent::Disabled, |command| Intent::Construct(command.clone()));
            self.wanted.insert(id, intent);
            let overlay = self.ensure_grid_overlay(manager, root.addr(), key, at)?;
            let (already_built, cannot_select, obsolete, built_building, cannot_afford) = match gb.overlay {
                GridOverlay::None => (false, false, false, false, false),
                GridOverlay::AlreadyBuilt => (true, false, false, false, false),
                GridOverlay::CannotSelect => (false, true, false, false, false),
                GridOverlay::CannotAfford => (false, false, false, false, true),
                GridOverlay::Obsolete { cannot_afford } => (false, false, true, false, cannot_afford),
                GridOverlay::Built => (false, false, false, true, false),
                GridOverlay::GoldManufactory { can_select, can_afford } => (false, !can_select, false, false, !can_afford),
            };
            for (icon_name, show) in [
                (c"already_built", already_built),
                (c"cannot_select", cannot_select),
                (c"obsolete", obsolete),
                (c"built_building", built_building),
                (c"cannot_afford", cannot_afford),
            ] {
                self.icon(overlay, icon_name, show, None)?;
            }
        }
        host.building_art = art;
        Ok(!host.building_art.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::economy::GameText;

    #[test]
    fn native_sort_uses_names_and_base_prices_and_never_reorders_time_modes() {
        let row = |identity, name: &[u8]| Row {
            identity,
            name: GameText::from_bytes(name).unwrap(),
            amount: GameText::empty(),
            effect: GameText::empty(),
            progress: 0,
            choice: None,
        };
        let source = [row(1, b"\xa7Yb\xa7!"), row(2, b"\xa7YC\xa7!"), row(3, b"\xa7Ya\xa7!")];
        let mut slots = [10, 30, 20]
            .into_iter()
            .enumerate()
            .map(|(i, base_cost)| BuildingSlot { identity: i as u64 + 1, base_cost, key: GameText::empty(), manufactory: false })
            .collect::<Vec<_>>();
        let mut sort = BuildingSort::default();
        let mut initial = source.each_ref();
        sort.sort(&mut initial, &slots);
        assert_eq!(initial.map(|r| r.identity), [3, 1, 2]);
        for (column, expected) in [
            (BuildingColumn::Name, [2, 1, 3]),
            (BuildingColumn::Name, [3, 1, 2]),
            (BuildingColumn::Cost, [2, 3, 1]),
            (BuildingColumn::Cost, [1, 3, 2]),
            (BuildingColumn::Time, [1, 2, 3]),
            (BuildingColumn::Time, [1, 2, 3]),
        ] {
            sort.select(column);
            let mut rows = source.each_ref();
            sort.sort(&mut rows, &slots);
            assert_eq!(rows.map(|r| r.identity), expected);
        }
        let ties = [row(1, b"\xa7Ya\xa7!"), row(2, b"\xa7YA\xa7!"), row(3, b"\xa7Yb\xa7!")];
        let mut tie_sort = BuildingSort::default();
        let mut forward_ties = ties.each_ref();
        tie_sort.sort(&mut forward_ties, &slots);
        assert_eq!(forward_ties.map(|r| r.identity), [1, 2, 3]);
        tie_sort.select(BuildingColumn::Name);
        let mut reverse_ties = ties.each_ref();
        tie_sort.sort(&mut reverse_ties, &slots);
        assert_eq!(reverse_ties.map(|r| r.identity), [3, 2, 1]);
        slots[0].base_cost = 30;
        for expected in [[2, 1, 3], [3, 2, 1]] {
            sort.select(BuildingColumn::Cost);
            let mut rows = source.each_ref();
            sort.sort(&mut rows, &slots);
            assert_eq!(rows.map(|r| r.identity), expected);
        }
    }

    #[test]
    fn building_choices_require_both_a_request_and_permission_at_either_height() {
        for (height, size) in [(813, Selector::Small), (814, Selector::Large)] {
            assert_eq!(Selector::for_province(height, true, true), size);
            assert_eq!(Selector::for_province(height, false, true), Selector::Closed);
            assert_eq!(Selector::for_province(height, true, false), Selector::Closed);
        }
    }
}
