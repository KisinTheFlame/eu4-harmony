use super::*;

impl Tour<'_> {
    fn force_button(&mut self, window: &str, button: &str) -> Played<()> {
        let point = click_control(&self.tree, &[window], &[button]).map_err(|why| Stop::Failed(format!("{}: {window}/{button} {why}", self.last_stop)))?;
        self.click(point, Button::Left)
    }

    pub(super) fn early_forces(&mut self) -> Played<()> {
        const NAMING: &str = "ConfirmAndNameLeaderDialog";
        const DESIGNER: &str = "flagship_designer";
        self.switch("POR")?;
        // Portugal has 98 diplomatic power but only 42 military power in
        // this save. An admiral opens the naming prompt without extra points.
        self.tab("tab_military")?;
        self.open_picker("1444_por_leader_naming", "countrymilitaryview", "button_recruit_admiral", NAMING)?;
        self.require_controls(NAMING, &["random_leader_name_button", "AgreeButton", "DeclineButton"])?;
        self.displayed_text(NAMING, "leader_name_editbox")?;
        self.force_button(NAMING, "DeclineButton")?;
        self.game.check(!self.open(&[NAMING]), "leader confirmation remained open")?;
        self.close_country()?;

        // Portugal already employs 1,950 sailors but starts below the
        // flagship price. Use the empty port of Algarve, away from the fleets.
        self.setup_command("cash 500")?;
        self.province(ProvinceId(230))?;
        self.open_picker("1444_por_shipyard", "provinceview", "build_navy_button", "build_navy_view")?;
        *self.last_stop = "1444_por_flagship_designer".into();
        let bounds = client_bounds(&self.tree);
        let flagship_banner = self
            .tree
            .windows
            .iter()
            .filter(|w| w.open && w.name == "naval_unit" && w.controls.iter().any(|c| c.visible && c.name == "icon_type" && c.frame == Some(10)))
            .flat_map(|w| &w.controls)
            .find(|c| c.visible && c.disabled != Some(true) && c.name == "build_unit_banner")
            .and_then(|c| c.screen_rect)
            .and_then(|r| center(r, bounds))
            .ok_or_else(|| Stop::Failed("1444_por_flagship_designer: missing flagship build_unit_banner".into()))?;
        self.click(flagship_banner, Button::Left)?;
        self.required_stop("1444_por_flagship_designer", DESIGNER)?;
        self.displayed_text(DESIGNER, "flagship_name")?;
        self.require_controls(DESIGNER, &["heavy_checkbox", "light_checkbox", "galley_checkbox", "nr_modifications", "build", "cancel"])?;
        self.require_controls("flagship_designer/modifications[0]", &["button", "modifier"])?;
        self.force_button(DESIGNER, "cancel")?;
        self.game.check(!self.open(&[DESIGNER]), "flagship designer remained open")?;
        self.close(&["build_navy_view"])?;
        self.close(PROVINCE)?;
        self.portuguese_fleets()?;
        self.portuguese_army()
    }

    fn portuguese_army(&mut self) -> Played<()> {
        const REORG: &str = "reorg_window";
        self.select_army()?;
        self.require_window("single_unitpanel")?;
        self.open_picker("1444_por_army_reorganization", "single_unitpanel", "reorganize_units_button", REORG)?;
        self.require_window("army_window")?;
        self.require_controls(REORG, &["lu_unit_type_1_left", "land_transfer_left1", "land_transfer_right1", "sort_type_left", "sort_condition_right"])?;

        // Opening from a single army creates an empty unit. Move one
        // regiment across before checking the rows on both sides.
        let left = self.populated_rows(REORG, "left_list").is_ok();
        let right = self.populated_rows(REORG, "right_list").is_ok();
        if left != right {
            self.click_enabled_row(REORG, if left { "left_list" } else { "right_list" }, "transferbutton")?;
            self.wait_for("regiment transfer", |tour| tour.populated_rows(REORG, if left { "right_list" } else { "left_list" }).is_ok())?;
        }
        self.populated_rows(REORG, "left_list")?;
        self.populated_rows(REORG, "right_list")?;
        self.force_button(REORG, "closebutton")?;
        self.game.check(!self.has_window(REORG), "army reorganization remained open")?;
        if self.open(&["multi_unitpanel"]) {
            self.try_click_control(&["multi_unitpanel"], &["mergeunitbutton"])?;
        }
        self.deselect_units()
    }

    fn portuguese_fleets(&mut self) -> Played<()> {
        use eu4_harmony_remote::{
            armies::{Army, ArmyKind, ArmyRequest},
            leaders::{Leader, LeaderKind, LeaderRequest},
        };

        const LISBON: ProvinceId = ProvinceId(227);
        const REORG: &str = "reorg_window";
        *self.last_stop = "1444_por_fleets".into();
        // The two fleets at Lisbon have distinct sizes. Assign the explorer
        // before selecting them so the reorganization needs no transfers.
        let units: Vec<Army> = self.game.ask(&ArmyRequest::List {})?;
        let mut fleets: Vec<_> = units.iter().filter(|u| u.kind == ArmyKind::Navy && u.province == Some(LISBON)).collect();
        fleets.sort_by_key(|u| u.regiments);
        let [scouts, other] = fleets.as_slice() else { return Err(Stop::Failed("expected two fleets in Lisbon".into())) };
        self.game.check(scouts.regiments < other.regiments && scouts.units.light_ship >= 3, "expected a smaller exploration fleet in Lisbon")?;
        let leaders: Vec<Leader> = self.game.ask(&LeaderRequest::List {})?;
        let explorer = leaders
            .iter()
            .find(|l| l.kind == LeaderKind::Explorer && l.army.is_none())
            .ok_or_else(|| Stop::Failed("missing Portugal's unassigned explorer".into()))?;
        let () = self.game.ask(&LeaderRequest::Assign { leader: explorer.id, army: scouts.id })?;

        // Ctrl limits the selection box to ships, excluding the army in the same port.
        self.look(LISBON, 220)?;
        let (width, height) = client_bounds(&self.tree);
        let () = ask_ui(
            self.game,
            &InputRequest::Drag {
                from_x: width / 3,
                from_y: height / 3,
                to_x: width * 2 / 3,
                to_y: height * 2 / 3,
                button: Some(Button::Left),
                modifiers: Some(Keys::parse("ctrl").map_err(Stop::Failed)?),
                scale: None,
            },
        )?;
        self.refresh()?;
        self.open_picker("1444_por_reorganization", "multi_unitpanel", "reorganizebutton", REORG)?;
        self.require_window("naval_window")?;
        self.require_controls(REORG, &["naval_transfer_left1", "naval_transfer_right1", "sort_type_left", "sort_condition_right"])?;
        let count = |list: &str| {
            self.tree.windows.iter().filter(|w| w.name == REORG).flat_map(|w| &w.containers).find(|c| c.visible && c.name == list).map(|c| c.row_count)
        };
        let left = count("left_list");
        let right = count("right_list");
        let small = Some(scouts.regiments as usize);
        let large = Some(other.regiments as usize);
        let select = if left == small && right == large {
            "select_button_left"
        } else if left == large && right == small {
            "select_button_right"
        } else {
            return Err(Stop::Failed(format!("unexpected fleet sizes in reorganization: {left:?}, {right:?}")));
        };
        self.force_button(REORG, select)?;
        self.game.check(!self.open(&[REORG]), "selecting the exploration fleet did not close reorganization")?;

        // The mission icon frame is its naval mission type. The position in
        // the menu varies with DLC and whether a mission is already running.
        self.open_picker("1444_por_naval_missions", "single_unitpanel", "select_mission_button", "navalmissions")?;
        let row = controls(&self.tree, &["navalmissions"])
            .find(|(w, c)| w.path.contains("mission_listbox[") && c.visible && c.name == "icon" && c.frame == Some(5))
            .map(|(w, _)| w.path.clone())
            .ok_or_else(|| Stop::Failed("missing naval exploration mission".into()))?;
        self.open_picker("1444_por_naval_explore", &row, "select_button", "naval_explore_window")?;
        self.require_controls("naval_explore_window", &["may_explore_status"])?;
        self.require_controls("naval_explore_window/list[0]", &["exploration_type", "location", "send"])?;
        self.force_button("navalmissions", "close")?;
        if self.open(&["navalmissions"]) {
            self.force_button("navalmissions", "close")?;
        }
        self.force_button("multi_unitpanel", "remove_unit_from_selection_button")?;
        self.game.check(!self.open(&["naval_explore_window", "navalmissions", "multi_unitpanel", "single_unitpanel"]), "fleet panels remained open")
    }

    pub(super) fn late_forces(&mut self) -> Played<()> {
        self.switch("FRA")?;
        self.setup_command("cash 2000")?;
        self.open_picker("1789_fra_manufactory_builder", "topbar", "open_build_interface_button", MACRO[0])?;
        if !self.visible(MACRO[0], "build_manufactory") {
            self.force_button(MACRO[0], "buildings_button")?;
        }
        self.require_controls(MACRO[0], &["build_manufactory", "manufactory_cost"])?;
        self.required_stop("1789_fra_manufactory_grid", MACRO[0])?;
        self.open_picker("1789_fra_build_manufactory", MACRO[0], "build_manufactory", "building_province_list_header")?;
        // Only inspect the populated province list. A province click pays
        // for the construction and would affect subsequent stops.
        self.require_controls("macro_build_interface/content_list[0]", &["province_button", "province_name", "building_cost", "improvement_text"])?;
        self.force_button("building_province_list_header", "close_button")?;
        self.close(MACRO)?;
        self.game.check(!self.open(MACRO), "macrobuilder remained open")
    }
}
