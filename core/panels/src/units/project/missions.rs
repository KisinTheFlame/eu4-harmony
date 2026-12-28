use super::*;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::objects::gui::positions;

pub(in crate::units) fn picker(w: &WidgetPass<'_>, windows: &mut BTreeMap<Mission, usize>, menu: Option<Mission>, single: usize) -> Result<usize> {
    windows.retain(|_, popup| w.m.u8(*popup + GuiWindow::DEAD) == Ok(0));
    let kind = menu.map(|v| match v {
        Mission::Templates(_) => windows.keys().copied().find(|k| matches!(k, Mission::Templates(_))).unwrap_or(v),
        Mission::Suppress | Mission::Siege | Mission::Retreat => v,
        _ => Mission::Fleet,
    });
    for (&key, &popup) in windows.iter() {
        let region_dialog = key == Mission::Explore && menu.is_some_and(Mission::selects_region);
        if Some(key) != kind && !region_dialog && w.m.u8(popup + GuiWindow::OPEN)? != 0 {
            w.window(popup, false)?;
            retire(popup);
        }
    }
    let Some(kind) = kind else { return Ok(0) };
    open_picker(w, windows, kind, single)
}

fn fit_template_position(pos: GuiPos, height: i32, viewport: i32) -> GuiPos {
    let [x, y] = pos.xy();
    GuiPos::new(x, y.min(viewport.saturating_sub(height)))
}

fn template_position(w: &WidgetPass, single: usize, popup: usize) -> Result<GuiPos> {
    let origin = regions::window_position(w, single)?;
    let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
    let db = manager.definitions_addr();
    let anchor = game_string::with_string(w.m, b"unit_view_template_list_win_offset", |name| w.call(db, positions::FIND, &[db, name]))?;
    let mut pos = regions::offset(w.m, origin, anchor)?;
    if let Some(scene) = manager.scene(w.m)? {
        if let Some(bg) = w.icon(popup, c"background")? {
            let viewport = (scene.viewport(w.m)? >> 32) as i32;
            let mut size = [0i32; 2];
            w.call(bg.0, panels::widgets::ICON_SIZE, &[bg.0, size.as_mut_ptr() as usize])?;
            pos = fit_template_position(pos, size[1], viewport);
        }
    }
    Ok(pos)
}

pub(super) fn open_picker(w: &WidgetPass<'_>, windows: &mut BTreeMap<Mission, usize>, kind: Mission, single: usize) -> Result<usize> {
    let name: &[u8] = match kind {
        Mission::Explore => b"naval_explore_window",
        Mission::Templates(_) => b"unit_view_template_list_win",
        Mission::Suppress => b"rebel_supression_panel",
        Mission::Siege => b"carpet_siege_panel",
        _ => b"navalmissions",
    };
    let popup = if let Some(&popup) = windows.get(&kind) {
        popup
    } else {
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(0) };
        let at = manager.addr();
        let popup = game_string::with_string(w.m, name, |n| w.call(at, GuiManager::CREATE_WINDOW, &[at, n]))?;
        if popup == 0 {
            return Ok(0);
        }
        windows.insert(kind, popup);
        popup
    };
    w.window(popup, true)?;
    if single != 0 {
        let pos = if name == b"navalmissions" {
            regions::dialog_position(w, single, b"naval_mission_window_position")?
        } else if matches!(kind, Mission::Templates(_)) {
            template_position(w, single, popup)?
        } else {
            return Ok(popup);
        };
        w.set(popup, GuiWindow::SET_POSITION, &[popup, packed(pos)])?;
    }
    Ok(popup)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::units) enum NodeColumn {
    Shield,
    Name,
    #[default]
    Trader,
    Income,
    Power,
}

impl Default for TableSort<NodeColumn> {
    fn default() -> Self {
        Self::new(NodeColumn::Trader, true)
    }
}
fn sorted(sort: TableSort<NodeColumn>, nodes: &[MissionNode]) -> Vec<&MissionNode> {
    sort.sorted(
        nodes,
        |column, a, b| match column {
            NodeColumn::Shield => a.shield_rank.cmp(&b.shield_rank),
            NodeColumn::Name => a.name.cmp(&b.name),
            NodeColumn::Trader => a.trader_rank.cmp(&b.trader_rank),
            NodeColumn::Income => a.income_rank.cmp(&b.income_rank),
            NodeColumn::Power => a.power.cmp(&b.power),
        },
        |_, _| std::cmp::Ordering::Equal,
    )
}
const NODE_SORTS: [(&CStr, NodeColumn); 5] = [
    (c"sort_shield", NodeColumn::Shield),
    (c"sort_name", NodeColumn::Name),
    (c"sort_trader", NodeColumn::Trader),
    (c"sort_income_indicator", NodeColumn::Income),
    (c"sort_current_power", NodeColumn::Power),
];

pub(super) fn node_list(mode: Mission) -> Option<&'static [u8]> {
    match mode {
        Mission::Trade => Some(b"tradenodelist"),
        Mission::Privateer | Mission::Pirates => Some(b"privateernodelist"),
        _ => None,
    }
}

impl View<'_, '_> {
    fn trade_nodes(&mut self, mode: Mission, selection: &Selection, page: &Snapshot) -> Result<()> {
        let list = node_list(mode);
        for (name, column) in NODE_SORTS {
            self.button(
                ButtonNode::local(name, Local::SortNodes(column), (column == NodeColumn::Shield).then_some(&page.node_sort_help)).show(Element(list.is_some())),
            )?;
        }
        self.marker(c"sort_nothing", list.is_some(), TipSpec::Empty)?;
        for name in [b"tradenodelist".as_slice(), b"privateernodelist"] {
            self.list_visible(ListSpec::list(name), list == Some(name))?;
        }
        let Some(list) = list else { return Ok(()) };
        let nodes = sorted(selection.node_order, &page.mission_nodes);
        self.list(list, b"tradenode_entry", nodes.iter().map(|n| menu_key((mode, n.index)) as usize), |row, i| {
            let node = nodes[i];
            row.local(c"goto_tradenode_button", Local::NodeCenter(node.location), TipSpec::Empty)?;
            row.diplomatic_shield(c"shield", node.leader, true, Some(&node.leader_tip))?;
            row.text(c"location", &node.name)?;
            row.field(LabelNode::new(c"current_power", Some(node.power_label.as_bytes()), &node.power_tip).row())?;
            for (name, frame, tip) in
                [(c"trader_mission", Some(node.trader_frame), &node.trader_tip), (c"income_indicator", node.income_frame, &node.income_tip)]
            {
                row.paint(IconNode::new(name, frame.map(|_| tip)).show(RowScripted(frame.is_some())).frame(frame), |w, i| {
                    w.set(i.0, GuiButton::SET_LEFT_CLICK, &[i.0, 0])
                })?;
            }
            let intent = node.command.clone().map(|cmd| Intent::SendFleet(row.actor(), cmd));
            row.button(ButtonNode::new(c"send_merchant", click(intent.is_some(), intent), &node.send_tip))?;
            Ok(())
        })
    }
    pub(in crate::units) fn menu(&mut self, selection: &Selection, pickers: &mut BTreeMap<Mission, usize>, page: &Snapshot) -> Result<()> {
        let Some(mode) = selection.mission else { return Ok(()) };
        if let Mission::Templates(id) = mode {
            self.local(c"close", Local::Menu(None), TipSpec::Empty)?;
            let naval = id.kind == MapUnitKind::Navy;
            let choices: Vec<_> = page
                .actions
                .iter()
                .filter_map(|v| match v.action {
                    Action::Template { index, plan } => Some((index, plan, v)),
                    _ => None,
                })
                .collect();

            let template: &[u8] = if naval { b"navy_template_list_item" } else { b"army_template_list_item" };
            return self.list(b"template_list_box", template, choices.iter().map(|c| c.0), |row, i| {
                let (_, plan, choice) = choices[i];
                row.text(c"unit_name", choice.help.as_bytes())?;
                let labels: &[(&CStr, &str)] = if naval {
                    &[(c"heavy", "big_ship"), (c"light", "light_ship"), (c"galley", "galley"), (c"transport", "transport")]
                } else {
                    &[(c"inf", "infantry"), (c"cav", "cavalry"), (c"art", "artillery")]
                };
                for ((key, icon), count) in labels.iter().zip(plan.counts) {
                    row.text(key, [count.to_string().as_bytes(), b" \xa3", icon.as_bytes(), b"_icon_small\xa3"].concat())?;
                }

                let intent = choice.command.clone().map(|cmd| Intent::Template(row.actor(), cmd));
                row.button(ButtonNode::new(c"build_button", click(choice.enabled, intent), help(choice)))?;
                Ok(())
            });
        }
        let areas = matches!(mode, Mission::Suppress | Mission::Siege);
        let (list, template, button): (&[u8], &[u8], &CStr) = if areas {
            let action = if page.actions.iter().any(|a| a.action == Action::Stop(mode)) { Action::Stop(mode) } else { Action::Apply(mode) };
            self.button(order(self.actor(), c"accept_button", page.actions.iter().find(|v| v.action == action), None))?;
            self.local(c"cancel_button", Local::Menu(None), TipSpec::Empty)?;
            self.text(c"click_map_text", b"")?;
            (b"arealist", if mode == Mission::Siege { b"carpet_item" } else { b"area_item" }, c"button")
        } else {
            self.local(c"close", Local::Menu((!matches!(mode, Mission::Fleet | Mission::Retreat)).then_some(Mission::Fleet)), TipSpec::Empty)?;
            self.list_visible(ListSpec::list(b"mission_listbox"), node_list(mode).is_none() && !mode.selects_region())?;
            if let Some(mut nodes) = self.subwindow(b"tradenodelists", Some(true))? {
                nodes.trade_nodes(mode, selection, page)?;
                if let Some(dialog) = page.mission_dialog.as_deref().filter(|_| mode.selects_region()) {
                    nodes.regions(pickers, dialog)?;
                }
            }
            if node_list(mode).is_some() || mode.selects_region() {
                return Ok(());
            }
            (b"mission_listbox", b"select_mission_entry", c"select_button")
        };
        let choices: Vec<_> = page
            .actions
            .iter()
            .filter_map(|c| {
                Some((
                    match c.action {
                        Action::Retreat { unit, destination } => menu_key((unit, destination)),
                        Action::Pick(m) => menu_key(m),
                        Action::Target(m, n) => menu_key((m, n)),
                        Action::Area(i) => i as u64,
                        _ => return None,
                    },
                    c,
                ))
            })
            .collect();

        self.list(list, template, choices.iter().map(|c| c.0 as usize), |row, i| {
            let choice = choices[i].1;
            let mut name = Vec::new();
            if choice.active {
                name.extend(b"+ ");
            }
            name.extend(choice.help.as_bytes());
            row.text(c"name", name)?;

            match choice.action {
                Action::Area(i) => row.local(button, Local::Area(i), help(choice)),
                Action::Pick(_) | Action::Target(Mission::Fleet, _) => row.fleet_choice(selection, choice),
                _ => row.button(order(row.actor(), button, Some(choice), None)).map(drop),
            }
        })
    }
}
pub(super) fn menu_key(id: impl std::hash::Hash) -> u64 {
    std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default(), id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn template_background_stays_above_the_viewport_bottom() {
        let origin = GuiPos::new(20, 315);
        assert_eq!(fit_template_position(origin, 400, 720), origin);
        assert_eq!(fit_template_position(origin, 435, 720), GuiPos::new(20, 285));
    }
    #[test]
    fn each_naval_mission_shows_only_its_own_list() {
        assert_eq!(node_list(Mission::Trade), Some(b"tradenodelist".as_slice()));
        for mode in [Mission::Pirates, Mission::Privateer] {
            assert_eq!(node_list(mode), Some(b"privateernodelist".as_slice()));
        }
        for mode in [Mission::Fleet, Mission::Explore, Mission::Hunt, Mission::Retreat] {
            assert_eq!(node_list(mode), None);
        }
    }
    #[test]
    fn node_sorting_keeps_the_fleet_and_preserves_ties_and_node_identity() {
        let fleet = MapUnitId { id: 12, kind: MapUnitKind::Navy };
        let mut selection = Selection { cards: vec![fleet], ..Default::default() };
        selection.apply(&Local::Menu(Some(Mission::Trade)));
        let node = |index, name: &[u8], trader_rank, income_rank, shield_rank, power| MissionNode {
            index,
            location: ProvinceId::new(index as u32).unwrap(),
            name: GameText::from_bytes(name).unwrap(),
            trader_rank,
            income_rank,
            shield_rank,
            power,
            leader: None,
            leader_tip: GameText::empty(),
            trader_frame: 1,
            income_frame: None,
            trader_tip: Tip::default(),
            income_tip: Tip::default(),
            power_tip: Tip::default(),
            power_label: GameText::empty(),
            send_tip: GameText::empty(),
            command: None,
        };
        let nodes = [node(4, b"A", 0, 1, 5, 3), node(5, b"C", 3, 0, 6, 2), node(2, b"B", 0, 2, 7, 4)];
        let order = |s: &Selection| sorted(s.node_order, &nodes).iter().map(|n| n.index).collect::<Vec<_>>();
        assert_eq!(order(&selection), [5, 4, 2]);
        for (column, sorted) in [
            (NodeColumn::Trader, [4, 2, 5]),
            (NodeColumn::Shield, [2, 5, 4]),
            (NodeColumn::Name, [5, 2, 4]),
            (NodeColumn::Income, [2, 4, 5]),
            (NodeColumn::Power, [2, 4, 5]),
            (NodeColumn::Power, [5, 4, 2]),
        ] {
            selection.apply(&Local::SortNodes(column));
            assert_eq!(order(&selection), sorted);
            assert_eq!(selection.mission, Some(Mission::Trade));
            assert_eq!(selection.cards, [fleet]);
        }
        selection.apply(&Local::Menu(Some(Mission::Privateer)));
        assert_eq!(order(&selection), [5, 4, 2]);
        assert_eq!(nodes.each_ref().map(|n| n.index), [4, 5, 2]);
    }
}
