use super::*;

impl View<'_, '_> {
    pub(super) fn combat(&mut self, b: &BattleView) -> Result<()> {
        self.marker(c"combat_may_retreat", !b.may_retreat, &b.retreat_help)?;
        for key in [c"retreat_button", c"retreat"] {
            self.button(ButtonNode::new(
                key,
                click(b.may_retreat, b.may_retreat.then_some(Intent::Local(Local::Menu(Some(Mission::Retreat))))),
                (!b.may_retreat).then_some(&b.retreat_help),
            ))?;
        }
        self.text(c"label_battlename", b.location.as_bytes())?;
        self.text(c"phase_name", b.phase_name.as_bytes())?;
        self.marker(c"combat_width", !b.naval, &b.width_help)?;
        self.marker(c"combat_bg", !b.naval, &b.location)?;
        self.marker(c"combat_naval_bg", b.naval, &b.location)?;
        self.marker(c"phase_naval", b.naval, &b.location)?;
        for (key, side) in [(c"flagship_1", &b.attacker), (c"flagship_2", &b.defender)] {
            let flagship = side.troops.iter().find(|s| s.flagship);
            self.marker(key, flagship.is_some(), flagship.map_or(&b.location, |s| &s.name))?;
        }

        let naval = self.subwindow(b"naval", Some(b.naval))?.map(|v| v.window());
        for (name, list, s) in [(b"attacker".as_slice(), b"left_side".as_slice(), &b.attacker), (b"defender", b"right_side", &b.defender)] {
            let Some(mut v) = self.subwindow(name, None)? else { continue };
            v.diplomatic_shield(c"shield", s.country, false, None)?;
            v.text(c"leader_name", s.leader.as_ref().map_or(&[][..], |l| l.name.as_bytes()))?;
            let t = Totals::of(&s.troops);
            v.text(c"morale_label", b.morale_label.as_bytes())?;

            v.icon(c"morale", Some(s.morale_percent.clamp(0, 100)), TipSpec::Empty)?;
            if !b.naval {
                v.text(c"maxmorale_value", format!("{:.2}", s.max_morale as f64 / 1000.0))?;
                v.text(c"militarytactics_value", format!("{:.1}", s.tactics as f64 / 1000.0))?;

                v.field(LabelNode::new(c"dicipline_value", Some(format!("{:.0}%", s.discipline as f64 / 10.0).as_bytes()), &s.discipline_help))?;
            }
            v.text(c"modifier_value", s.roll.to_string())?;
            v.field(
                LabelNode::new(c"engagement_width_value", b.naval.then_some(s.engagement_width.to_string().as_bytes()), TipSpec::Empty).show(Element(b.naval)),
            )?;
            if b.naval {
                for (i, key) in
                    [c"unit_type_1_value_naval", c"unit_type_2_value_naval", c"unit_type_3_value_naval", c"unit_type_4_value_naval"].into_iter().enumerate()
                {
                    v.text(key, ship_counts(s.ships[i]))?;
                }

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
                for (i, key) in [c"unit_type_1_value", c"unit_type_2_value", c"unit_type_3_value"].into_iter().enumerate() {
                    v.text(key, t.strength[i].to_string())?;
                }
                v.ranks(s, name == b"attacker")?;
            }
        }
        Ok(())
    }

    fn ranks(&mut self, side: &Side, attacker: bool) -> Result<()> {
        let w = self.widgets();
        let window = self.window().addr();
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
        let manager = manager.addr();
        let anchor = |key: &[u8]| -> Result<Option<Anchor>> {
            let positions = manager + 0xc8;
            let at = game_string::with_string(w.m, key, |name| w.call(positions, 8, &[positions, name]))?;
            if at == 0 {
                return Ok(None);
            }
            Ok(Some(Anchor { x: w.m.i32(at + 0xe0)?, y: w.m.i32(at + 0xe4)? }))
        };
        let start = anchor(if attacker { b"counter_start" } else { b"counter_start2" })?;
        let step = anchor(if attacker { b"counter_offset" } else { b"counter_offset2" })?;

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
    fn cell(self, step: Self, column: usize, back: bool) -> usize {
        let x = self.x.saturating_add(step.x.saturating_mul(column as i32));
        let y = self.y.saturating_add(if back { step.y } else { 0 });
        x as u32 as usize | ((y as u32 as usize) << 32)
    }
}
#[test]
fn deployment_follows_signed_template_offsets() {
    let start = Anchor { x: 30, y: 12 };
    let step = Anchor { x: 5, y: -4 };
    assert_eq!(start.cell(step, 2, true), 40 | (8 << 32));
    assert_eq!(start.cell(step, 3, false), 45 | (12 << 32));
}
