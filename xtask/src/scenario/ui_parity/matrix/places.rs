use super::*;
use eu4_harmony_remote::{
    colonists::{ColonistOptions, ColonistRequest},
    sieges::{SiegeAction, SiegeRequest},
    stability::StabilityRequest,
};

const COLONISATION: &str = "colonisationpanel";
const MINORITIES: &str = "select_minority_culture_window";
const COMPANY: &str = "TradeCompanyNodeInterface";

impl Tour<'_> {
    // Repeated names such as listbox and NextNodeButton also occur in
    // neighboring windows. Check a row of this particular container.
    fn place_rows(&self, window: &str, list: &str, names: &[&str]) -> Played<()> {
        let rows = self.populated_rows(window, list)?;
        self.require_controls(&rows, names)
    }

    fn place_buildings(&mut self) -> Played<()> {
        if !self.has_window("buildings_window") {
            let point =
                click_control(&self.tree, PROVINCE, &["buildings_button"]).map_err(|why| Stop::Failed(format!("{} buildings_button {why}", self.last_stop)))?;
            self.click(point, Button::Left)?;
        }
        self.require_window("buildings_window")
    }

    fn native_buildings(&mut self) -> Played<()> {
        self.place_buildings()?;
        let panel = if self.has_window("natives_buildings_window_large") { "natives_buildings_window_large" } else { "natives_buildings_window" };
        self.required_stop("1444_paw_native_buildings", panel)?;
        self.require_controls(panel, &["sort_name", "sort_cost", "sort_time"])?;
        self.place_rows(panel, "buildings", &["building_name", "building_cost"])?;

        // Both columns have distinct values. Compare the first row across
        // opposite directions without assuming a particular language.
        for (button, column) in [("sort_name", "building_name"), ("sort_cost", "building_cost")] {
            let first = |tree: &NativeUiTree| {
                controls(tree, &[panel])
                    .find(|(w, c)| w.path.ends_with("/buildings[0]") && c.name == column && c.visible)
                    .and_then(|(_, c)| c.text.clone())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| Stop::Failed(format!("missing first native {column} after {button}")))
            };
            self.open_picker(&format!("1444_paw_{button}"), panel, button, panel)?;
            let before = first(&self.tree)?;
            self.open_picker(&format!("1444_paw_{button}_reverse"), panel, button, panel)?;
            self.game.check(before != first(&self.tree)?, format!("reversing {button} left the same first value"))?;
        }
        // The game has no time comparator.
        self.open_picker("1444_paw_sort_time", panel, "sort_time", panel)?;
        self.place_rows(panel, "buildings", &["building_name", "building_cost"])
    }

    fn upgrade_monument(&mut self) -> Played<()> {
        const PROJECTS: &str = "great_projects_window";
        let id = "1444_fra_monument_upgrading";
        *self.last_stop = id.into();
        self.setup_command("cash 5000")?;
        self.setup_command("manpower 50")?;
        self.province(ProvinceId(183))?;
        self.place_buildings()?;
        self.require_window(PROJECTS)?;
        let row = self.click_enabled_row(PROJECTS, "great_projects_list", "build_upgrade_button")?;
        let progress = format!("{row}/progress_bar_window");
        self.wait_for("monument upgrade or confirmation", |tour| tour.has_window("DefaultConfirm") || tour.open(&[&progress]))?;
        if self.has_window("DefaultConfirm") {
            let agree =
                click_control(&self.tree, &["DefaultConfirm"], &["AgreeButton"]).map_err(|why| Stop::Failed(format!("{id} upgrade confirmation {why}")))?;
            self.click(agree, Button::Left)?;
        }
        self.wait_for("monument progress", |tour| tour.visible(&progress, "great_project_progress"))?;
        self.required_stop(id, PROJECTS)?;
        self.require_window("progress_bar_window")?;
        self.require_controls(&progress, &["great_project_progress", "great_project_cancel"])?;
        self.require_controls(&row, &["use_money_to_boost_button", "use_manpower_to_boost_button"])
    }

    fn special_unit_state(&mut self, country: &str, province: ProvinceId, id: &str, window: &str, controls: &[&str]) -> Played<()> {
        self.switch(country)?;
        *self.last_stop = id.into();
        self.province(province)?;
        if !self.has_window("state_window") {
            self.try_click_control(PROVINCE, &["states_tab_button", "state_tab"])?;
        }
        self.require_window("state_window")?;
        self.required_stop(id, window)?;
        self.require_controls(window, controls)?;
        self.close(PROVINCE)
    }

    pub(super) fn early_places(&mut self) -> Played<()> {
        // Paris has two great projects and dated changes of controller
        // before the start of the campaign.
        self.switch("FRA")?;
        self.province(ProvinceId(183))?;
        self.required_stop("1444_fra_settlement_growth", "province_window")?;
        self.require_controls("province_window", &["settlement_growth_checkbox"])?;
        self.place_buildings()?;
        self.required_stop("1444_fra_monuments", "great_projects_window")?;
        self.place_rows("great_projects_window", "great_projects_list", &["great_project_pic", "name_label"])?;
        self.open_picker("1444_fra_province_history", "top_section_window", "history", "history_window")?;
        self.place_rows("history_window", "history_list", &["year", "date", "description"])?;
        self.close(&["history_window"])?;
        self.upgrade_monument()?;
        self.close(PROVINCE)?;

        // Pawnee owns its capital and holds Skiri as unoccupied tribal land.
        self.switch("PAW")?;
        self.province(ProvinceId(901))?;
        self.native_buildings()?;
        self.close(PROVINCE)?;
        self.province(ProvinceId(2508))?;
        self.require_window(COLONISATION)?;
        self.required_stop("1444_paw_tribal_land", "no_colonist_window")?;
        self.require_controls("no_colonist_window", &["migrate_tribe_button"])?;
        self.close(&[COLONISATION])?;

        // Ankara has a garrison and no field army. Raise the rebels before
        // switching to the defender to avoid a revolt message over the map.
        let province = ProvinceId(326);
        self.setup_command(&format!("revolt {}", province.0))?;
        self.switch("TUR")?;
        let siege: Vec<SiegeAction> = self.game.ask(&SiegeRequest::Options { province })?;
        self.game.check(!siege.is_empty(), "expected an active siege in Ankara")?;
        self.province(province)?;
        let id = "1444_tur_siege";
        if self.has_window("siege") {
            self.required_stop(id, "siege")?;
        } else {
            self.open_picker(id, "province_window", "open_siege_window", "siege")?;
        }
        self.require_window("siege_muslim")?;
        self.require_controls("siege", &["open_province_view", "open_unit_view", "merge_button", "siege_chance_value"])?;
        self.close(&["siege"])?;
        self.special_unit_state("TUR", ProvinceId(149), "1444_tur_state_janissaries", "janissaries_state_view", &["create_janissaries_button"])?;
        self.special_unit_state("MJZ", ProvinceId(2111), "1444_mjz_state_banners", "banners_state_view", &["raise_banners_button", "banner_number"])?;
        self.special_unit_state("ETH", ProvinceId(1224), "1444_eth_state_cawa", "cawa_state_view", &["raise_cawa_button", "cawa_number"])
    }

    pub(super) fn late_places(&mut self) -> Played<()> {
        // Great Britain added Dhaka to its company in 1760. The Ganges
        // Delta has incoming links as well as outgoing ones.
        self.switch("GBR")?;
        self.province(ProvinceId(564))?;
        self.open_picker("1789_gbr_trade_company_node", "province_window", "tradenode_button", COMPANY)?;
        self.require_controls(COMPANY, &["add_trade_to_company_button", "light_ships_in_node", "piracy_shield"])?;
        self.place_rows(COMPANY, "incoming_nodes_listbox", &["NextNodeButton", "NextNodeButton_label"])?;
        self.place_rows(COMPANY, "active_tradecompanies", &["flag"])?;
        self.close(&[COMPANY])?;
        self.close(PROVINCE)?;

        // Britain discovered this coast in 1770 and has a core in Sydney
        // from 1788. Check eligibility before pressing send_colonist, which
        // would send an envoy immediately outside a colonial region.
        let province = ProvinceId(1092);
        let options = ColonistRequest::Options { province };
        let mut colony: ColonistOptions = self.game.ask(&options)?;
        if !colony.send.can {
            let () = self.game.ask(&StabilityRequest::SetNativePolicy { policy: "native_policy_coexist".into() })?;
            colony = self.game.ask(&options)?;
        }
        self.game.check(colony.send.can && colony.expel_from.iter().any(|p| p.choice.can), format!("cannot expel a minority to {province:?}: {colony:?}"))?;
        self.province(province)?;
        self.required_stop("1789_gbr_colonisation", COLONISATION)?;
        self.require_controls("send_envoy_window", &["send_colonist", "abandon_colony"])?;
        self.open_picker("1789_gbr_minority_culture", "send_envoy_window", "send_colonist", MINORITIES)?;
        self.place_rows(MINORITIES, "listbox", &["list_button", "list_item_label"])?;
        let origins = "select_minority_province_window";
        self.open_picker("1789_gbr_minority_province", MINORITIES, "list_button", origins)?;
        self.place_rows(origins, "listbox", &["list_button", "list_item_label", "dev_bonus", "settler_chance"])?;
        let id = "1789_gbr_colonist_present";
        *self.last_stop = id.into();
        self.click_enabled_row(origins, "listbox", "list_button")?;
        let envoy = "present_envoy_window";
        self.wait_for(envoy, |tour| tour.tree.windows.iter().any(|w| w.open && w.name == envoy && matches_window(w, &[COLONISATION])))?;
        self.required_stop(id, envoy)?;
        self.require_controls(envoy, &["colonist_name", "num_of_colonist", "colonist_progress", "cancel_colonist"])?;
        self.game.check(
            controls(&self.tree, &[envoy]).any(|(_, c)| c.name == "goto_home_province"),
            "1789_gbr_colonist_present missing goto_home_province control",
        )?;
        self.close(&[origins])?;
        self.close(&[MINORITIES])?;
        self.close(&[COLONISATION])
    }
}
