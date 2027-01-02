use super::*;
use eu4_harmony_core_native::objects::GuiElement;

const MODIFIER_SLOTS: &[(&[u8], i32)] =
    &[(b"dice", 1), (b"shock", 2), (b"fire", 3), (b"terrain", 4), (b"crossing", 5), (b"navy_dice_bonus", 6), (b"dice_bonus", 7), (b"own_territory_bonus", 8)];

fn lookup_anchor(w: &WidgetPass, manager: usize, key: &[u8]) -> Result<Option<Anchor>> {
    let positions = manager + 0xc8;
    let at = game_string::with_string(w.m, key, |name| w.call(positions, 8, &[positions, name]))?;
    if at == 0 {
        return Ok(None);
    }
    Ok(Some(Anchor { x: w.m.i32(at + 0xe0)?, y: w.m.i32(at + 0xe4)? }))
}

impl View<'_, '_> {
    pub(super) fn combat(&mut self, b: &BattleView) -> Result<()> {
        self.button(ButtonNode::new(c"closebutton", Click::Inactive, TipSpec::Empty).keep_receiver())?;
        self.marker(c"combat_may_retreat", !b.may_retreat, &b.retreat_help)?;
        for key in [c"retreat_button", c"retreat"] {
            self.button(ButtonNode::new(
                key,
                click(b.may_retreat, b.may_retreat.then_some(Intent::Local(Local::Menu(Some(Mission::Retreat))))),
                (!b.may_retreat).then_some(&b.retreat_help),
            ))?;
        }
        self.text(c"label_battlename", b.location.as_bytes())?;
        self.field(LabelNode::new(c"phase_name", (!b.naval).then_some(b.phase_name.as_bytes()), TipSpec::Empty).row().show(Element(!b.naval)))?;
        self.image(IconNode::new(c"phase_naval", &b.location).frame(b.naval.then_some(if b.phase == 1 { 2 } else { 1 })).show(Element(b.naval)))?;
        self.marker(c"combat_width", !b.naval, &b.width_help)?;
        self.marker(c"combat_bg", !b.naval, &b.location)?;
        self.marker(c"combat_naval_bg", b.naval, &b.location)?;
        let show_terrain = !b.naval && !b.terrain_sprite.is_empty();
        let mut terrain_icon = IconNode::new(c"combat_terrain", TipSpec::Empty).show(Element(show_terrain));
        terrain_icon.sprite = show_terrain.then_some(b.terrain_sprite.as_bytes());
        self.image(terrain_icon)?;
        self.image(IconNode::new(c"combat_terrain_frame", (!b.naval).then_some(&b.terrain_tip)).show(Element(!b.naval)))?;
        for (key, side) in [(c"flagship_1", &b.attacker), (c"flagship_2", &b.defender)] {
            let flagship = side.troops.iter().find(|s| s.flagship);
            self.marker(key, flagship.is_some(), flagship.map_or(&b.location, |s| &s.name))?;
        }

        let naval_pos = if b.naval {
            let w = self.widgets();
            match GuiManager::current(w.m)? {
                Some(mgr) => lookup_anchor(w, mgr.addr(), b"naval_attacker_position")?,
                None => None,
            }
        } else {
            None
        };
        let naval = self.subwindow(b"naval", Some(b.naval))?.map(|v| v.window());
        for (name, list, s) in [(b"attacker".as_slice(), b"left_side".as_slice(), &b.attacker), (b"defender", b"right_side", &b.defender)] {
            let Some(mut v) = self.subwindow(name, None)? else { continue };
            if name == b"attacker" {
                if let Some(pos) = naval_pos {
                    let side_win = v.window().addr();
                    v.widgets().set(side_win, 0x30, &[side_win, pos.packed()])?;
                }
            }
            v.diplomatic_shield(c"shield", s.country, false, None)?;
            let leader_name = match &s.leader {
                Some(l) => l.name.as_bytes(),
                None if !s.troops.is_empty() => b.no_commander.as_bytes(),
                None => &[],
            };
            let leader_tip = (!s.leader_tip.main.is_empty() || !s.leader_tip.delayed.is_empty()).then_some(&s.leader_tip);
            v.field(LabelNode::new(c"leader_name", Some(leader_name), leader_tip).row())?;
            v.image(IconNode::new(c"leader_icon", leader_tip).frame(s.leader.as_ref().map(|l| l.frame)))?;
            let personality = s.leader.as_ref().and_then(|l| l.personality.as_ref());
            v.image(
                IconNode::new(c"leader_personality", personality.map(|p| &p.tip))
                    .texture(personality.map(|p| p.texture.as_bytes()))
                    .show(Scripted(personality.is_some())),
            )?;
            let t = Totals::of(&s.troops);
            v.text(c"morale_label", b.morale_label.as_bytes())?;
            v.icon(c"morale", Some(s.morale_percent.clamp(0, 100)), TipSpec::Empty)?;
            v.text(c"maxmorale_value", format!("{:.2}", s.max_morale as f64 / 1000.0))?;

            let tactics = (!b.naval).then(|| format!("{:.1}", s.tactics as f64 / 1000.0));
            v.image(IconNode::new(c"militarytactics_icon", TipSpec::Empty).show(Element(!b.naval)))?;
            v.field(LabelNode::new(c"militarytactics_value", tactics.as_deref().map(str::as_bytes), TipSpec::Empty).row().show(Element(!b.naval)))?;

            let disc = (!b.naval).then(|| format!("{:.0}%", s.discipline as f64 / 10.0));
            v.image(IconNode::new(c"dicipline_icon", (!b.naval).then_some(&s.discipline_help)).show(Element(!b.naval)))?;
            v.field(
                LabelNode::new(c"dicipline_value", disc.as_deref().map(str::as_bytes), (!b.naval).then_some(&s.discipline_help)).row().show(Element(!b.naval)),
            )?;

            for (i, (icon, val)) in
                [(c"unit_type_1", c"unit_type_1_value"), (c"unit_type_2", c"unit_type_2_value"), (c"unit_type_3", c"unit_type_3_value")].into_iter().enumerate()
            {
                let amount = (!b.naval).then(|| t.strength[i].to_string());
                v.image(IconNode::new(icon, TipSpec::Empty).frame((!b.naval).then_some(i as i32 + 1)).show(Element(!b.naval)))?;
                v.field(LabelNode::new(val, amount.as_deref().map(str::as_bytes), TipSpec::Empty).row().show(Element(!b.naval)))?;
            }
            v.image(
                IconNode::new(c"combined_arms_bonus", TipSpec::Empty)
                    .frame((!b.naval).then_some(if s.insufficient_support { 2 } else { 1 }))
                    .show(Element(!b.naval)),
            )?;
            v.image(
                IconNode::new(c"combat_nomads_bonus", TipSpec::Empty)
                    .frame(s.nomad_shock.map(|bonus| if bonus { 1 } else { 2 }))
                    .show(Element(!b.naval && s.nomad_shock.is_some())),
            )?;

            let width = b.naval.then(|| s.engagement_width.to_string());
            v.image(IconNode::new(c"engagement_width_icon", TipSpec::Empty).show(Element(b.naval)))?;
            v.field(LabelNode::new(c"engagement_width_value", width.as_deref().map(str::as_bytes), TipSpec::Empty).row().show(Element(b.naval)))?;

            let captured = b.naval.then(|| s.captured_ships.to_string());
            v.image(IconNode::new(c"captured_ships_icon", b.naval.then_some(&s.captured_ships_tip)).show(Element(b.naval)))?;
            v.field(
                LabelNode::new(c"captured_ships", captured.as_deref().map(str::as_bytes), b.naval.then_some(&s.captured_ships_tip))
                    .row()
                    .show(Element(b.naval)),
            )?;

            for (i, (icon, val)) in [
                (c"unit_type_1_naval", c"unit_type_1_value_naval"),
                (c"unit_type_2_naval", c"unit_type_2_value_naval"),
                (c"unit_type_3_naval", c"unit_type_3_value_naval"),
                (c"unit_type_4_naval", c"unit_type_4_value_naval"),
            ]
            .into_iter()
            .enumerate()
            {
                let counts = b.naval.then(|| ship_counts(s.ships[i]));
                v.image(IconNode::new(icon, TipSpec::Empty).frame(b.naval.then_some(i as i32 + 4)).show(Element(b.naval)))?;
                v.field(LabelNode::new(val, counts.as_deref().map(str::as_bytes), TipSpec::Empty).row().show(Element(b.naval)))?;
            }
            v.image(IconNode::new(c"galley_bonus", TipSpec::Empty).frame(b.naval.then_some(if b.inland_sea { 2 } else { 1 })).show(Element(b.naval)))?;

            v.modifiers(s)?;

            if b.naval {
                let Some(naval) = naval else { continue };
                let mut order: Vec<_> = s.formation.back.iter().flatten().copied().collect();
                let engaged: std::collections::BTreeSet<_> = order.iter().copied().collect();
                order.extend((0..s.troops.len()).filter(|i| !engaged.contains(i)));

                self.at_window(naval).list(list, b"ship_unit", order.iter().map(|&i| s.troops[i].id as usize), |ship, i| {
                    let r = &s.troops[order[i]];
                    let state = ship_state(r, r.target.is_some());
                    for key in [c"disengagement_bg", c"demoralized_bg", c"engagement_bg", c"reserve_bg"] {
                        ship.marker(key, key == state, (&r.help, &r.delayed))?;
                    }
                    let morale = (r.morale as i64 * 100 / s.max_morale.max(1) as i64) as i32;
                    ship.icon(c"morale", Some(morale.clamp(0, 100)), TipSpec::Empty)?;
                    ship.icon(c"strength", Some((r.strength / 10).clamp(0, 100)), TipSpec::Empty)?;
                    ship.marker(c"flagship_icon", r.flagship, &r.name)?;
                    ship.text(c"ship_name", r.name.as_bytes())?;
                    ship.text(c"ship_str", format!("{}%", r.strength / 10))?;

                    ship.image(IconNode::new(c"navy_icon", (&r.help, &r.delayed)).frame(Some(r.kind as i32 + 1)))?;
                    Ok(())
                })?;
            } else {
                v.ranks(s, name == b"attacker")?;
            }
        }
        Ok(())
    }

    fn modifiers(&mut self, side: &Side) -> Result<()> {
        let w = self.widgets();
        let window = self.window().addr();
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
        let manager = manager.addr();
        let start = lookup_anchor(w, manager, b"modifier_start")?;
        let step = lookup_anchor(w, manager, b"modifier_offset")?;
        let gui = window + GuiWindow::GUI;
        for &(key, _) in MODIFIER_SLOTS {
            if side.modifiers.iter().any(|m| m.key.as_bytes() == key) {
                continue;
            }
            let elem = game_string::with_string(w.m, key, |s| w.call(gui, window_gui::FIND_ELEMENT, &[gui, s]))?;
            if elem != 0 {
                w.set(elem, GuiElement::HIDE, &[elem])?;
            }
        }
        let mut active_idx = 0usize;
        for item in &side.modifiers {
            let Some(&(key, frame)) = MODIFIER_SLOTS.iter().find(|(k, _)| *k == item.key.as_bytes()) else { continue };
            let mut elem = game_string::with_string(w.m, key, |s| w.call(gui, window_gui::FIND_ELEMENT, &[gui, s]))?;
            if elem == 0 {
                let child = game_string::with_string(w.m, b"combat_modifier", |s| w.call(manager, 0x48, &[manager, s]))?;
                if child == 0 {
                    continue;
                }
                elem = child + GuiWindow::GUI;
                game_string::with_string(w.m, key, |s| w.set(window, 0x148, &[window, s, elem]))?;
            }
            let child = elem - GuiWindow::GUI;
            if let (Some(start), Some(step)) = (start, step) {
                w.set(child, 0x260, &[child, start.step(step, active_idx)])?;
            }
            w.set(elem, GuiElement::SHOW, &[elem])?;
            if let Some(child_win) = GuiWindow::from_addr(child) {
                let mut mv = self.at_window(child_win);
                mv.image(IconNode::new(c"modifier_icon", &item.tip).frame(Some(frame)))?;
                mv.text(c"modifier_value", item.value.to_string())?;
            }
            active_idx += 1;
        }
        Ok(())
    }

    fn ranks(&mut self, side: &Side, attacker: bool) -> Result<()> {
        let w = self.widgets();
        let window = self.window().addr();
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
        let manager = manager.addr();
        let start = lookup_anchor(w, manager, if attacker { b"counter_start" } else { b"counter_start2" })?;
        let step = lookup_anchor(w, manager, if attacker { b"counter_offset" } else { b"counter_offset2" })?;

        let gui = window + GuiWindow::GUI;
        for (rank, cells) in [("front", &side.formation.front), ("back", &side.formation.back)] {
            for (column, (key, troop)) in deployment(rank, cells, &side.troops).enumerate() {
                let mut at = game_string::with_string(w.m, key.as_bytes(), |s| w.call(gui, window_gui::FIND_ELEMENT, &[gui, s]))?;
                if at == 0 && troop.is_some() {
                    let (Some(start), Some(step)) = (start, step) else { continue };
                    at = game_string::with_string(w.m, b"counter", |s| w.call(manager, 0x88, &[manager, s]))?;
                    if at == 0 {
                        continue;
                    }
                    POSITION_COUNTER.target().call(w.m, [at, start.cell(step, column, rank == "back")])?;
                    game_string::with_string(w.m, key.as_bytes(), |s| w.set(window, 0x148, &[window, s, at]))?;
                }
                if at == 0 {
                    continue;
                }
                let node =
                    IconNode::new(c"counter", troop.map(|r| (&r.help, &r.delayed))).show(Element(troop.is_some())).frame(troop.map(|r| r.kind as i32 + 1));
                self.image_at(Icon(at), node, |_, _| Ok(()))?;
            }
        }
        Ok(())
    }
}

fn ship_counts(ships: ShipDeployment) -> String {
    format!("{} / {} / {}", ships.engaged, ships.reserve, ships.disengaged)
}

fn deployment<'a>(rank: &'a str, cells: &'a [Option<usize>], troops: &'a [Subunit]) -> impl Iterator<Item = (String, Option<&'a Subunit>)> {
    cells.iter().skip(1).enumerate().map(move |(column, cell)| (format!("{rank}_{column}"), cell.and_then(|i| troops.get(i))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ship_categories_show_all_three_states() {
        assert_eq!(ship_counts(ShipDeployment { engaged: 7, reserve: 2, disengaged: 1 }), "7 / 2 / 1");
    }
    #[test]
    fn counters_keep_holes_and_ignore_retired_regiments() {
        let rows = [Subunit { id: 23, ..Default::default() }];
        for rank in ["front", "back"] {
            let cells = [None, None, Some(0), Some(1)];
            let projected: Vec<_> = deployment(rank, &cells, &rows).map(|(name, row)| (name, row.map(|r| r.id))).collect();
            assert_eq!(projected, [(format!("{rank}_0"), None), (format!("{rank}_1"), Some(23)), (format!("{rank}_2"), None)]);
        }
    }
    #[test]
    fn army_and_fleet_counters_separate_count_from_strength() {
        let troops =
            [Subunit { kind: 1, strength: 745, morale: 137, ..Default::default() }, Subunit { kind: 1, strength: 355, morale: 159, ..Default::default() }];
        let army = Totals::of(&troops);
        assert_eq!(army.strength[1], 1100);
        assert_eq!(army.counts[1], 2);
        assert_eq!(army.morale, 148);
        let fleet = Totals::of(&[Subunit { kind: 6, strength: 978, ..Default::default() }]);
        assert_eq!(fleet.counts, [0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(Totals::of(&[]), Totals::default());
    }
}

fn ship_state(ship: &Subunit, engaged: bool) -> &'static CStr {
    if ship.disengaged {
        c"disengagement_bg"
    } else if engaged && ship.morale <= 0 {
        c"demoralized_bg"
    } else if engaged {
        c"engagement_bg"
    } else {
        c"reserve_bg"
    }
}
#[test]
fn ship_row_has_one_background() {
    let mut ship = Subunit { morale: 100, ..Default::default() };
    assert_eq!(ship_state(&ship, false), c"reserve_bg");
    assert_eq!(ship_state(&ship, true), c"engagement_bg");
    ship.morale = 0;
    assert_eq!(ship_state(&ship, true), c"demoralized_bg");
    ship.disengaged = true;
    assert_eq!(ship_state(&ship, false), c"disengagement_bg");
}

#[derive(Clone, Copy)]
struct Anchor {
    x: i32,
    y: i32,
}
impl Anchor {
    fn packed(self) -> usize {
        self.x as u32 as usize | ((self.y as u32 as usize) << 32)
    }
    fn step(self, step: Self, index: usize) -> usize {
        let x = self.x.saturating_add(step.x.saturating_mul(index as i32));
        let y = self.y.saturating_add(step.y.saturating_mul(index as i32));
        Self { x, y }.packed()
    }
    fn cell(self, step: Self, column: usize, back: bool) -> usize {
        let x = self.x.saturating_add(step.x.saturating_mul(column as i32));
        let y = self.y.saturating_add(if back { step.y } else { 0 });
        Self { x, y }.packed()
    }
}
#[test]
fn deployment_follows_signed_template_offsets() {
    let start = Anchor { x: 30, y: 12 };
    let step = Anchor { x: 5, y: -4 };
    assert_eq!(start.cell(step, 2, true), 40 | (8 << 32));
    assert_eq!(start.cell(step, 3, false), 45 | (12 << 32));
}
