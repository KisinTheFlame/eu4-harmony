//! Static layout contract across every projected window, modal dialog and
//! cloned entry template. A control name in another domain, an unrelated
//! template module, a comment or a test fixture cannot satisfy a claim, and
//! placeholder sprites or unlocalized text defaults require an explicit text,
//! sprite or visibility projection rather than a bare button binding.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

struct Target {
    window: &'static str,
    domain: &'static str,
    scope: &'static [&'static str],
}

const fn target(window: &'static str, domain: &'static str) -> Target {
    Target { window, domain, scope: &[] }
}

const fn scoped(window: &'static str, domain: &'static str, scope: &'static [&'static str]) -> Target {
    Target { window, domain, scope }
}

const TARGETS: &[Target] = &[
    // 1. governance (54)
    target("countrygovernmentview", "governance"),
    target("gov_view_reform_select", "governance"),
    target("countrycourtview", "governance"),
    target("countryestatesview", "governance"),
    target("estate_privileges_window", "governance"),
    target("advisor_modifier_item", "governance"),
    target("advisor_selection_entry", "governance"),
    target("countrycourtview_abilitylistitem", "governance"),
    target("countrycourtview_personalityitem", "governance"),
    target("crown_land_interaction_item", "governance"),
    target("estate_dev_share_item", "governance"),
    target("estate_item", "governance"),
    target("estate_privilege_item", "governance"),
    target("estate_privilege_entry", "governance"),
    scoped("gov_view_cultureviewitem", "governance", &["governance/pages.rs"]),
    scoped("gov_view_presentcultureviewitem", "governance", &["governance/pages.rs"]),
    scoped("gov_view_presentculturegroupviewitem", "governance", &["governance/pages.rs"]),
    target("gov_view_modifier_entry", "governance"),
    target("gov_view_modifierviewitem", "governance"),
    target("gov_view_trade_goods_modifier_entry", "governance"),
    target("government_interaction_type", "governance"),
    target("government_mechanic_interactions", "governance"),
    target("government_shared_power", "governance"),
    target("government_view_states_general_mechanic", "governance"),
    target("gov_view_reform_level_entry_1", "governance"),
    target("gov_view_reform_level_entry_2", "governance"),
    target("gov_view_reform_level_entry_3", "governance"),
    target("gov_view_reform_entry", "governance"),
    target("arabic_trade_influence_gov_mech", "governance"),
    target("arabic_trade_influence_interaction_left_button", "governance"),
    target("arabic_trade_influence_interaction_middle_button", "governance"),
    target("arabic_trade_influence_interaction_right_button", "governance"),
    target("blood_gathering_gov_mech", "governance"),
    target("blood_gathering_interaction_button", "governance"),
    target("council_of_ten_gov_mech", "governance"),
    target("council_of_ten_interaction_button", "governance"),
    target("cultural_unity_gov_mech", "governance"),
    target("divine_authority_gov_mech", "governance"),
    target("divine_authority_interaction_button", "governance"),
    target("egyptian_westernization_gov_mech", "governance"),
    target("egyptian_westernization_interaction_button", "governance"),
    target("end_time_gov_mech", "governance"),
    target("hessian_militarization_gov_mech", "governance"),
    target("militarization_gov_mech", "governance"),
    target("ottoman_decadende_gov_mech", "governance"),
    target("parliament_vs_monarchy_gov_mech", "governance"),
    target("prussian_militarization_gov_mech_1_2", "governance"),
    target("prussian_militarization_gov_mech_3_power", "governance"),
    target("prussian_militarization_gov_mech_3_interaction", "governance"),
    target("russian_mechanics_interaction_gui", "governance"),
    target("russian_modernization_gov_mech", "governance"),
    target("three_flames_gov_mech", "governance"),
    target("three_flames_interaction_button", "governance"),
    // 2. development (37)
    target("countryeconomyview", "development"),
    target("countrytechnologyview", "development"),
    target("countryideasview", "development"),
    target("countryeconomyview_listitem", "development"),
    target("countryeconomyview_listitem_slider", "development"),
    target("countryeconomyview_loanrepayitem", "development"),
    target("countryideaview_ideagroupitem", "development"),
    target("countryideaview_ideagroupunlockitem", "development"),
    target("countryideaview_ideagroupunlocklistitem", "development"),
    target("countryideaview_ideaitem", "development"),
    target("countryideaview_selectideaitem", "development"),
    target("countryideaview_uniqueideaitem", "development"),
    target("countrytechnologyview_enable_flag", "development"),
    target("countrytechnologyview_institution", "development"),
    target("countrytechnologyview_requiredinstitution", "development"),
    target("countrytechnologyview_researchacceptedculturesitem", "development"),
    target("countrytechnologyview_researchadministrativeefficiencyitem", "development"),
    target("countrytechnologyview_researchallowedideagroupsitem", "development"),
    target("countrytechnologyview_researchbuildingitem", "development"),
    target("countrytechnologyview_researchcolonialgrowthitem", "development"),
    target("countrytechnologyview_researchcolonialrangeitem", "development"),
    target("countrytechnologyview_researchcombatwidthitem", "development"),
    target("countrytechnologyview_researchdevelopmentefficiencyitem", "development"),
    target("countrytechnologyview_researchfireitem", "development"),
    target("countrytechnologyview_researchlandmoraleitem", "development"),
    target("countrytechnologyview_researchmaneuveritem", "development"),
    target("countrytechnologyview_researchmaxstatessitem", "development"),
    target("countrytechnologyview_researchmiltacitem", "development"),
    target("countrytechnologyview_researchnavalengagementwidthitem", "development"),
    target("countrytechnologyview_researchnavalmaintenanceitem", "development"),
    target("countrytechnologyview_researchnavalmoraleitem", "development"),
    target("countrytechnologyview_researchproductionefficiencyitem", "development"),
    target("countrytechnologyview_researchshockitem", "development"),
    target("countrytechnologyview_researchsupplylimititem", "development"),
    target("countrytechnologyview_researchtradeefficiencyitem", "development"),
    target("countrytechnologyview_researchtraderangeitem", "development"),
    target("countrytechnologyview_researchunititem", "development"),
    // 3. internal (51)
    target("countrymissionsview", "internal"),
    target("countrydecisionsview", "internal"),
    target("countrystabilityview", "internal"),
    target("countryreligionview", "internal"),
    target("countrymilitaryview", "internal"),
    target("countrymissionsview_missions_entry", "internal"),
    target("countrymissionsview_nation_entry", "internal"),
    target("countrydecisionsview_activepolicy", "internal"),
    target("countrydecisionsview_decision_entry", "internal"),
    target("countrydecisionsview_major_decision_entry", "internal"),
    target("countrydecisionsview_pickpolicy", "internal"),
    target("countrydecisionsview_policymodifier", "internal"),
    target("countrydecisionsview_policymodifier_row", "internal"),
    target("countrydecisionsview_possiblepolicy", "internal"),
    target("countrystabilityview_nonactiverevolterlistitem", "internal"),
    target("countrystabilityview_overext_item", "internal"),
    target("cv_governmentrebels_handlerebels_acceptdemands", "internal"),
    target("cv_governmentrebels_handlerebels_buildcore", "internal"),
    target("cv_governmentrebels_handlerebels_changeculture", "internal"),
    target("cv_governmentrebels_handlerebels_harshtreatments", "internal"),
    target("cv_governmentrebels_handlerebels_provokerevolt", "internal"),
    target("cv_governmentrebels_handlerebels_sendmissionary", "internal"),
    target("cv_governmentrebels_handlerebels_stability", "internal"),
    target("demand_entry", "internal"),
    target("disaster_item", "internal"),
    target("ancestor_entry", "internal"),
    target("automated_missionary_button_entry", "internal"),
    target("countryreligionview_aspectitem_protestant", "internal"),
    target("countryreligionview_blessingitem", "internal"),
    target("countryreligionview_cardinalitem", "internal"),
    target("countryreligionview_provincelistitem", "internal"),
    target("countryreligionview_unlockedaspectitem", "internal"),
    target("fervor_power_entry", "internal"),
    target("fetishist_cult_item", "internal"),
    target("guru_new_teachings_list", "internal"),
    target("guru_teaching_entry", "internal"),
    target("harmonized_listbox_item", "internal"),
    target("orthodox_icon_item", "internal"),
    target("personal_deity_item", "internal"),
    target("potential_ancestor_entry", "internal"),
    target("potential_ancestors_list", "internal"),
    target("potential_guru_teaching_entry", "internal"),
    target("religion_modifier_item", "internal"),
    target("religion_select_item", "internal"),
    target("religion_sub_modifier_item", "internal"),
    target("religionlistitem", "internal"),
    target("religionview_incident_entry", "internal"),
    target("religious_school_item", "internal"),
    target("domesticpanel_naval_doctrine_selection_entry", "internal"),
    target("domesticpanel_unit_selection_entry", "internal"),
    target("leader_list_entry", "internal"),
    // 4. foreign (22)
    target("countrydiplomacyview", "foreign"),
    target("countrytradeview", "foreign"),
    target("countrysubjectview", "foreign"),
    target("countryactionentry", "foreign"),
    target("countrydiplomacyview_diplistitem", "foreign"),
    target("countrydiplomacyview_shielditem", "foreign"),
    target("countrydiplomacyview_shielditem_rival", "foreign"),
    target("countrydiplomacyview_shieldprogressitem", "foreign"),
    target("diploactionentry", "foreign"),
    target("diploactionentry_category", "foreign"),
    target("possible_rival_entry", "foreign"),
    target("province_overview_entry", "foreign"),
    target("vassal_selection_entry", "foreign"),
    target("countrytradeview_embargoeitem", "foreign"),
    target("trade_node_item", "foreign"),
    target("envoy_item", "foreign"),
    target("colony_selection_entry", "foreign"),
    target("interaction_icon_item", "foreign"),
    target("interaction_item", "foreign"),
    target("subject_interaction_item", "foreign"),
    target("subject_item", "foreign"),
    target("subject_trade_company_item", "foreign"),
    // 5. provinces (49)
    target("provinceview", "provinces"),
    target("TradeNodeInterface", "provinces"),
    target("siege", "provinces"),
    target("holy_orders_view", "provinces"),
    target("trade_company_investment_view", "provinces"),
    target("ClaimShieldItem", "provinces"),
    target("CoreShieldItem", "provinces"),
    target("PermanentClaimShieldItem", "provinces"),
    target("TerritorialCoreShieldItem", "provinces"),
    target("allied_objective_country", "provinces"),
    target("allies_selection_entry", "provinces"),
    target("banners_state_view", "provinces"),
    target("building_progress_entry", "provinces"),
    target("cawa_state_view", "provinces"),
    target("culture_item", "provinces"),
    target("edicts_window", "provinces"),
    target("foreignviewview_diplistitem", "provinces"),
    target("great_project_entry", "provinces"),
    target("janissaries_state_view", "provinces"),
    target("native_building_entry", "provinces"),
    target("naval_unit", "provinces"),
    target("new_buildings_entry2", "provinces"),
    target("pasha_state_view", "provinces"),
    target("patriarch_state_view", "provinces"),
    target("possible_building_entry", "provinces"),
    target("province_institution_entry", "provinces"),
    target("province_modifier_item", "provinces"),
    target("provinceview_client_state", "provinces"),
    target("queue_entry", "provinces"),
    target("queue_entry_merc", "provinces"),
    target("state_edict_entry", "provinces"),
    target("state_province_entry", "provinces"),
    target("unit", "provinces"),
    target("aggressiveness_window", "provinces"),
    target("expel_colonist_entry", "provinces"),
    target("ferocity_window", "provinces"),
    target("send_colonist_button", "provinces"),
    target("building_icon_overlay", "provinces"),
    target("holy_order_item", "provinces"),
    target("investment_category_item", "provinces"),
    target("investment_category_pair_item", "provinces"),
    target("investment_item", "provinces"),
    target("province_history_entry", "provinces"),
    target("TradeNodeLink", "provinces"),
    target("envoy_item", "provinces"),
    target("policy_list_item", "provinces"),
    target("trade_node_modifer", "provinces"),
    target("trade_power_item", "provinces"),
    target("tradecompanies_item", "provinces"),
    // 6. builders (40)
    target("macro_build_interface", "builders"),
    scoped("flagship_designer", "builders", &["builders/flagship.rs", "builders.rs"]),
    scoped("ledger", "builders", &["builders/ledger.rs", "builders/chart.rs", "builders.rs"]),
    scoped("build_category_entry_land", "builders", &["builders/land.rs", "builders/construction.rs", "builders.rs"]),
    scoped("build_category_entry_land_template", "builders", &["builders/land.rs", "builders/construction.rs", "builders.rs"]),
    scoped("build_category_entry_naval", "builders", &["builders/navy.rs", "builders/construction.rs", "builders.rs"]),
    scoped("build_category_entry_navy_template", "builders", &["builders/navy.rs", "builders/construction.rs", "builders.rs"]),
    target("build_content_entry", "builders"),
    scoped("building_icon_overlay", "builders", &["builders/buildings.rs", "builders.rs"]),
    scoped("building_province_list_entry", "builders", &["builders/construction.rs", "builders/buildings.rs", "builders.rs"]),
    scoped("macro_estates_entry", "builders", &["builders/areas.rs", "builders.rs"]),
    scoped("new_buildings_entry", "builders", &["builders/buildings.rs", "builders.rs"]),
    scoped("window_for_building_icon", "builders", &["builders/buildings.rs", "builders.rs"]),
    scoped("window_for_land_units", "builders", &["builders/land.rs", "builders/construction.rs", "builders/hooks.rs", "builders.rs"]),
    scoped("window_for_naval_units", "builders", &["builders/navy.rs", "builders/construction.rs", "builders/hooks.rs", "builders.rs"]),
    scoped("build_core_entry", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("change_culture_entry", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("development_entry", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("exploit_entry", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("improve_relation_button_diplomat_entry", "builders", &["builders/diplomacy.rs", "builders.rs"]),
    scoped("improve_relation_button_entry", "builders", &["builders/diplomacy.rs", "builders.rs"]),
    scoped("local_autonomy_entry", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("macro_diplo_action_item", "builders", &["builders/diplomacy.rs", "builders.rs"]),
    scoped("macro_diplo_action_type_item", "builders", &["builders/diplomacy.rs", "builders.rs"]),
    scoped("mercenary_company_entry", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("send_missionary_entry", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("states_tab_administration_entry", "builders", &["builders/areas.rs", "builders.rs"]),
    scoped("states_tab_edicts_entry", "builders", &["builders/areas.rs", "builders.rs"]),
    scoped("window_for_army_template", "builders", &["builders/land.rs", "builders/hooks.rs", "builders.rs"]),
    scoped("window_for_navy_template", "builders", &["builders/navy.rs", "builders/hooks.rs", "builders.rs"]),
    scoped("culture_item", "builders", &["builders/construction.rs", "builders.rs"]),
    scoped("flagship_modification_entry", "builders", &["builders/flagship.rs", "builders.rs"]),
    scoped("default_listbox_entry", "builders", &["builders/ledger.rs", "builders.rs"]),
    scoped("filter_list_item", "builders", &["builders/chart.rs", "builders/ledger.rs", "builders.rs"]),
    scoped("ledger_great_project_entry", "builders", &["builders/ledger.rs", "builders.rs"]),
    scoped("ledger_legend_entry", "builders", &["builders/chart.rs", "builders/ledger.rs", "builders.rs"]),
    scoped("ledger_legend_piechart_entry", "builders", &["builders/chart.rs", "builders/ledger.rs", "builders.rs"]),
    scoped("ledger_piechart_entry", "builders", &["builders/chart.rs", "builders/ledger.rs", "builders.rs"]),
    scoped("ledger_title_entry", "builders", &["builders/ledger.rs", "builders.rs"]),
    scoped("ledger_war_entry", "builders", &["builders/ledger.rs", "builders.rs"]),
    // 7. mechanics (50)
    target("ages_view", "mechanics"),
    target("hre_window", "mechanics"),
    target("hre_vote_box", "mechanics"),
    target("celestial_window", "mechanics"),
    target("parliament_window", "mechanics"),
    target("natives_window", "mechanics"),
    target("great_powers", "mechanics"),
    target("default_faction_view", "mechanics"),
    target("papacy_window", "mechanics"),
    target("reforms_window", "mechanics"),
    target("blessings_window", "mechanics"),
    target("back_end", "mechanics"),
    target("modifier_window", "mechanics"),
    target("age_ability_entry", "mechanics"),
    target("age_objectives_entry", "mechanics"),
    target("blessing_entry", "mechanics"),
    target("blessingitem", "mechanics"),
    target("holy_site_entry", "mechanics"),
    target("cardinal_window", "mechanics"),
    target("council_concession_left", "mechanics"),
    target("council_concession_picked", "mechanics"),
    target("council_concession_right", "mechanics"),
    target("council_of_trent_side_list", "mechanics"),
    target("council_support_window", "mechanics"),
    target("golden_bull_entry", "mechanics"),
    target("papacy_action", "mechanics"),
    scoped("celestial_decision_entry", "mechanics", &["mechanics/project/celestial.rs", "mechanics/project.rs"]),
    scoped("celestial_decree_entry", "mechanics", &["mechanics/project/celestial.rs", "mechanics/project.rs"]),
    target("faction_entry", "mechanics"),
    target("federation_advancement_entry", "mechanics"),
    target("CoreShieldItem", "mechanics"),
    target("gp_entry", "mechanics"),
    target("gp_entry_old", "mechanics"),
    target("hegemony_entry", "mechanics"),
    target("hre_elector", "mechanics"),
    target("hre_empty_elector", "mechanics"),
    target("hre_member", "mechanics"),
    target("hre_previous_incident", "mechanics"),
    target("hre_reform_entry", "mechanics"),
    target("hre_reform_entry_emperor", "mechanics"),
    target("incident_option_entry", "mechanics"),
    target("hre_vote_entry", "mechanics"),
    target("king_entry", "mechanics"),
    target("king_entry2", "mechanics"),
    target("king_entry_text", "mechanics"),
    target("modifier_entry", "mechanics"),
    target("new_issue_entry", "mechanics"),
    target("seat_entry", "mechanics"),
    target("religiousreformitem", "mechanics"),
    // 8. units (24)
    scoped("single_unitpanel", "units", &["units/project/cards.rs", "units/project/leaders.rs", "units/project.rs", "units/native.rs"]),
    scoped("multi_unitpanel", "units", &["units/project/cards.rs", "units/project.rs"]),
    scoped("unitpanel", "units", &["units/project/cards.rs", "units/project/leaders.rs", "units/project.rs"]),
    scoped("unit_view_template_list_win", "units", &["units/project/missions.rs", "units/project.rs"]),
    scoped("reorg_window", "units", &["units/project/transfer.rs", "units/project.rs", "units/reorg.rs"]),
    scoped("combat", "units", &["units/project/combat.rs", "units/project.rs", "units/native.rs"]),
    scoped("navalmissions", "units", &["units/project/missions.rs", "units/project.rs"]),
    scoped("naval_explore_window", "units", &["units/project/regions.rs", "units/project/missions.rs", "units/project.rs"]),
    scoped("carpet_siege_panel", "units", &["units/project/regions.rs", "units/project/missions.rs", "units/project.rs"]),
    scoped("rebel_supression_panel", "units", &["units/project/regions.rs", "units/project/missions.rs", "units/project.rs"]),
    scoped("attachable_army_entry", "units", &["units/project/cards.rs", "units/project.rs"]),
    scoped("army_template_list_item", "units", &["units/project/missions.rs", "units/project.rs"]),
    scoped("navy_template_list_item", "units", &["units/project/missions.rs", "units/project.rs"]),
    scoped("area_item", "units", &["units/project/regions.rs", "units/project/missions.rs", "units/project.rs"]),
    scoped("carpet_item", "units", &["units/project/regions.rs", "units/project/missions.rs", "units/project.rs"]),
    scoped("leader_entry", "units", &["units/project/leaders.rs", "units/project.rs"]),
    scoped("subunit_entry", "units", &["units/project/cards.rs", "units/project.rs"]),
    scoped("tradenode_entry", "units", &["units/project/missions.rs", "units/project.rs"]),
    scoped("exploration_entry", "units", &["units/project/regions.rs", "units/project/missions.rs", "units/project.rs"]),
    scoped("reorg_entry", "units", &["units/project/transfer.rs", "units/project.rs"]),
    scoped("reorg_entry_right", "units", &["units/project/transfer.rs", "units/project.rs"]),
    scoped("select_mission_entry", "units", &["units/project/missions.rs", "units/project.rs"]),
    scoped("ship_unit", "units", &["units/project/combat.rs", "units/project.rs"]),
    scoped("combat_modifier", "units", &["units/project/combat.rs", "units/project.rs"]),
    // 9. dialogs (50)
    scoped("peace_view", "dialogs", &["dialogs/peace"]),
    scoped("waroverview", "dialogs", &["dialogs/war"]),
    scoped("goto_box", "dialogs", &["dialogs/finder.rs"]),
    target("ConfirmCreateClientState", "dialogs"),
    target("CustomizeColony", "dialogs"),
    scoped("DeclareWarDialog", "dialogs", &["dialogs/outgoing/declare.rs", "dialogs/outgoing"]),
    scoped("DefaultDiplomacyDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("CallAllyDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("TradeFavorsForTrustDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("GiftDiplomacyDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("SendInsultDiplomacyDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("AppointCardinalDiplomacyDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("SupportRebelsDiplomacyDialogue", "dialogs", &["dialogs/outgoing"]),
    scoped("EnforcePeaceDiplomacyDialogue", "dialogs", &["dialogs/outgoing"]),
    scoped("InterveneDiplomacyDialogue", "dialogs", &["dialogs/outgoing"]),
    scoped("InviteToFederationDiplomacyDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("SellShipsDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("OfferCondottieriDiplomacyDialogue", "dialogs", &["dialogs/outgoing"]),
    scoped("SellProvDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("OfferLoanDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("WarSubsidyDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("TransferTradePowerDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("ShareMapDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("DemandUnlawfulTerritoryDiplomacyDialogue", "dialogs", &["dialogs/outgoing"]),
    scoped("ProvDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("ReturnCoreDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("FabricateClaimDialog", "dialogs", &["dialogs/outgoing"]),
    scoped("FabricateClaimOnStateDialog", "dialogs", &["dialogs/outgoing"]),
    target("SubjectInteractionDialog", "dialogs"),
    scoped("DeclareWarDialog_allyentry", "dialogs", &["dialogs/outgoing/declare.rs"]),
    scoped("DeclareWarDialog_enemyentry", "dialogs", &["dialogs/outgoing/declare.rs"]),
    scoped("DeclareWarDialog_wargoalcbentry", "dialogs", &["dialogs/outgoing/declare.rs"]),
    scoped("DeclareWarDialog_wargoalentry", "dialogs", &["dialogs/outgoing/declare.rs"]),
    scoped("EnemyShieldWindow", "dialogs", &["dialogs/outgoing"]),
    scoped("EnforcePeaceDiplomacyDialogue_enemyentry", "dialogs", &["dialogs/outgoing"]),
    scoped("InterveneDiplomacyDialogue_countryentry", "dialogs", &["dialogs/outgoing"]),
    scoped("InterveneDiplomacyDialogue_warentry", "dialogs", &["dialogs/outgoing"]),
    scoped("SupportRebelsDiplomacyDialogue_rebelentry", "dialogs", &["dialogs/outgoing"]),
    scoped("offer_condottieri_entry", "dialogs", &["dialogs/outgoing"]),
    scoped("sell_province_entry", "dialogs", &["dialogs/outgoing"]),
    scoped("sell_ship_entry", "dialogs", &["dialogs/outgoing"]),
    scoped("fabricateclaim_province_entry", "dialogs", &["dialogs/outgoing"]),
    target("subject_interaction_entry2", "dialogs"),
    scoped("affected_allies_shield_item", "dialogs", &["dialogs/peace"]),
    scoped("affected_enemies_shield_item", "dialogs", &["dialogs/peace"]),
    scoped("peace_entry", "dialogs", &["dialogs/peace"]),
    scoped("province_finder_entry", "dialogs", &["dialogs/finder.rs"]),
    scoped("waroverview_shieldItem", "dialogs", &["dialogs/war"]),
    scoped("waroverview_battleItem", "dialogs", &["dialogs/war"]),
    scoped("waroverview_countryItem", "dialogs", &["dialogs/war"]),
    // 10. map_prompts (6)
    target("DefaultConfirm", "map_prompts"),
    target("ConfirmAndNameLeaderDialog", "map_prompts"),
    target("ClientStateSetup", "map_prompts"),
    target("VassalCreationDialog", "map_prompts"),
    target("SubjectInteractionDialog", "map_prompts"),
    target("subject_interaction_entry2", "map_prompts"),
    // 11. topbar (1)
    target("topbar", "topbar"),
    // 12. outliner (11)
    target("outliner_buildarmy_entry", "outliner"),
    target("outliner_buildcolony_entry", "outliner"),
    target("outliner_buildnavy_entry", "outliner"),
    target("outliner_combat_entry", "outliner"),
    target("outliner_disabled_alert_entry", "outliner"),
    target("outliner_header_entry", "outliner"),
    target("outliner_merchant_entry", "outliner"),
    target("outliner_province_entry", "outliner"),
    target("outliner_siege_entry", "outliner"),
    target("outliner_standard_entry", "outliner"),
    target("outliner_unit_entry", "outliner"),
];

const SUBWINDOW_SCOPES: &[(&str, &str, &[&str])] = &[
    ("macro_build_interface", "land_template_header", &["builders/templates.rs", "builders/construction.rs"]),
    ("macro_build_interface", "navy_template_header", &["builders/templates.rs", "builders/construction.rs"]),
];

#[derive(Clone, Debug, Default)]
struct Control {
    tag: String,
    name: String,
    interactive: bool,
    text: String,
    sprite: String,
    scripted: bool,
}

#[derive(Clone, Debug, Default)]
struct Window {
    name: String,
    background: String,
    controls: Vec<Control>,
    children: Vec<Self>,
}

enum Token<'a> {
    Assign,
    Open,
    Close,
    Value(&'a str),
}

// Both "type = {" and "type {" occur in layout fragments. Keep punctuation
// inside quoted values opaque, including comment and brace characters.
fn tokens(mut input: &str) -> impl Iterator<Item = Token<'_>> {
    std::iter::from_fn(move || loop {
        input = input.trim_start_matches(|c: char| c.is_ascii_whitespace());
        let (&first, _) = input.as_bytes().split_first()?;
        match first {
            b'#' => input = input.split_once('\n').map_or("", |(_, tail)| tail),
            b'=' => {
                input = &input[1..];
                return Some(Token::Assign);
            }
            b'{' | b'}' => {
                input = &input[1..];
                return Some(if first == b'{' { Token::Open } else { Token::Close });
            }
            b'"' => {
                input = &input[1..];
                let mut end = 0;
                while end < input.len() {
                    match input.as_bytes()[end] {
                        b'"' => break,
                        b'\\' if end + 1 < input.len() => end += 2,
                        _ => end += 1,
                    }
                }
                let value = &input[..end];
                input = input.get(end + 1..).unwrap_or_default();
                return Some(Token::Value(value));
            }
            _ => {
                let end = input.as_bytes().iter().position(|b| b.is_ascii_whitespace() || b"{}=\"#".contains(b)).unwrap_or(input.len());
                let (word, rest) = input.split_at(end);
                input = rest;
                return Some(Token::Value(word));
            }
        }
    })
}

#[derive(Default)]
struct RawBlock {
    props: HashMap<String, String>,
    controls: Vec<Control>,
    children: Vec<Window>,
}

// Parse an entire block before assigning it to its owner. Later duplicate
// keys inside the same block overwrite earlier values, matching the game.
fn parse(input: &str) -> Vec<Window> {
    let mut stack = vec![(String::new(), RawBlock::default())];
    let mut key = "";
    let mut assigned = false;
    for token in tokens(input.trim_start_matches('\u{feff}')) {
        match token {
            Token::Assign => assigned = true,
            Token::Value(word) if assigned => {
                if !key.is_empty() {
                    stack.last_mut().unwrap().1.props.insert(key.to_ascii_lowercase(), word.to_owned());
                }
                key = "";
                assigned = false;
            }
            Token::Value(word) => key = word,
            Token::Open => {
                assigned = false;
                stack.push((key.to_ascii_lowercase(), RawBlock::default()));
                key = "";
            }
            Token::Close => {
                assigned = false;
                key = "";
                assert!(stack.len() > 1, "unmatched closing brace");
                let (kind, block) = stack.pop().unwrap();
                let parent = &mut stack.last_mut().unwrap().1;
                let prop = |k: &str| block.props.get(k).cloned().unwrap_or_default();
                let scripted = block.props.get("script_name").or_else(|| block.props.get("script")).is_some_and(|v| !v.trim().is_empty())
                    || block.props.get("scripted").is_some_and(|v| v.trim().eq_ignore_ascii_case("yes"));
                if matches!(kind.as_str(), "windowtype" | "eu3dialogtype" | "containerwindowtype") {
                    parent.children.push(Window { name: prop("name"), background: prop("background"), controls: block.controls, children: block.children });
                } else if matches!(kind.as_str(), "scrollbartype" | "extendedscrollbartype") {
                    // Internal slider/track/up/down parts belong to the native scrollbar widget itself.
                } else if matches!(kind.as_str(), "guibuttontype" | "buttontype" | "checkboxtype" | "shieldtype") {
                    let text = block.props.get("buttontext").or_else(|| block.props.get("text")).cloned().unwrap_or_default();
                    let sprite = block.props.get("quadtexturesprite").or_else(|| block.props.get("spritetype")).cloned().unwrap_or_default();
                    parent.controls.push(Control { tag: kind, name: prop("name"), interactive: true, text, sprite, scripted });
                } else if kind == "icontype" {
                    let sprite = block.props.get("spritetype").or_else(|| block.props.get("quadtexturesprite")).cloned().unwrap_or_default();
                    parent.controls.push(Control { tag: kind, name: prop("name"), interactive: false, text: String::new(), sprite, scripted });
                } else if matches!(kind.as_str(), "instanttextboxtype" | "textboxtype") {
                    parent.controls.push(Control { tag: kind, name: prop("name"), interactive: false, text: prop("text"), sprite: String::new(), scripted });
                } else {
                    parent.controls.extend(block.controls);
                    parent.children.extend(block.children);
                }
            }
        }
    }
    assert_eq!(stack.len(), 1, "unterminated layout block");
    stack.pop().unwrap().1.children
}

fn is_dirty_sprite(sprite: &str) -> bool {
    let lower = sprite.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if matches!(
        lower.as_str(),
        "gfx_idea_unknown"
            | "gfx_idea_empty"
            | "gfx_reform_placeholder"
            | "gfx_fervor_empty"
            | "gfx_golden_bull_empty"
            | "gfx_policy_icon_frame_empty"
            | "gfx_event_event_test"
    ) {
        return true;
    }
    lower.split('_').any(|seg| matches!(seg, "unknown" | "placeholder" | "dummy" | "todo"))
}

fn is_dirty_text(raw: &str, loc_keys: &HashSet<String>) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty() && !loc_keys.contains(trimmed)
}

fn walk_files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut paths: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            walk_files(&path, ext, out);
        } else if path.extension().is_some_and(|s| s.eq_ignore_ascii_case(ext)) {
            out.push(path);
        }
    }
}

fn english_localisation_keys(game: &Path) -> HashSet<String> {
    let mut files = Vec::new();
    walk_files(&game.join("localisation"), "yml", &mut files);
    let mut keys = HashSet::new();
    for path in files {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        if !stem.to_ascii_lowercase().ends_with("_l_english") {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let content = String::from_utf8_lossy(&bytes);
        for raw_line in content.lines() {
            let line = raw_line.trim_start().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, rest)) = line.split_once(':') {
                let key = key.trim();
                if !key.is_empty() && rest.contains('"') {
                    keys.insert(key.to_owned());
                }
            }
        }
    }
    keys
}

#[derive(Clone, Default)]
struct Claims {
    interactive: BTreeSet<String>,
    text: BTreeSet<String>,
    sprite: BTreeSet<String>,
    hidden: BTreeSet<String>,
    scripted_host: bool,
    passive_bg: bool,
    dynamic_buildings: bool,
    published_focus: bool,
    published_button_tips: bool,
}

impl Claims {
    fn merge(&mut self, other: &Self) {
        self.interactive.extend(other.interactive.iter().cloned());
        self.text.extend(other.text.iter().cloned());
        self.sprite.extend(other.sprite.iter().cloned());
        self.hidden.extend(other.hidden.iter().cloned());
        self.scripted_host |= other.scripted_host;
        self.passive_bg |= other.passive_bg;
        self.dynamic_buildings |= other.dynamic_buildings;
        self.published_focus |= other.published_focus;
        self.published_button_tips |= other.published_button_tips;
    }

    fn expand_formats(&mut self) {
        for i in 1..=6 {
            if self.sprite.contains("modifier_icon_{i}") || self.hidden.contains("modifier_icon_{i}") {
                self.sprite.insert(format!("modifier_icon_{i}"));
                self.hidden.insert(format!("modifier_icon_{i}"));
            }
            if self.text.contains("modifier_desc_{i}") {
                self.text.insert(format!("modifier_desc_{i}"));
            }
        }
        for i in 1..=3 {
            if self.sprite.contains("icon_government_desc_{}") || self.hidden.contains("icon_government_desc_{}") {
                self.sprite.insert(format!("icon_government_desc_{i}"));
                self.hidden.insert(format!("icon_government_desc_{i}"));
            }
            if self.text.contains("government_desc_{}") {
                self.text.insert(format!("government_desc_{i}"));
            }
        }
        if self.interactive.contains("{prefix}_sort_name_btn") {
            for prefix in ["accepted", "non_accepted"] {
                self.interactive.insert(format!("{prefix}_sort_name_btn"));
                self.interactive.insert(format!("{prefix}_sort_dev_btn"));
            }
        }
        if self.text.contains("{key}_value") || self.hidden.contains("{key}_value") {
            for key in ["absolutism", "max_absolutism", "revolutionary_zeal", "max_revolutionary_zeal"] {
                self.text.insert(format!("{key}_value"));
                self.hidden.insert(format!("{key}_value"));
                self.hidden.insert(format!("{key}_icon"));
                self.hidden.insert(format!("{key}_label"));
            }
        }
        if self.text.contains("{name}_{suffix}") || self.interactive.contains("{name}_{suffix}") {
            for name in ["infantry", "cavalry", "artillery", "heavy", "light", "galley", "transport", "province"] {
                self.text.insert(format!("{name}_amount"));
                self.interactive.insert(format!("{name}_increase"));
                self.interactive.insert(format!("{name}_decrease"));
            }
        }
        if self.text.contains("{side}{kind}") {
            for side in ["our", "enemy"] {
                for kind in ["inf", "cav", "art", "big", "small", "gal", "trans", "troops_lost", "troops_attrit", "ships_lost"] {
                    self.text.insert(format!("{side}{kind}"));
                }
            }
        }
        if self.text.contains("{prefix}_{key}_value") {
            for prefix in ["monarch", "monarch_heir", "monarch_queen"] {
                for key in ["adm", "dip", "mil"] {
                    let name = format!("{prefix}_{key}_value");
                    self.text.insert(name.clone());
                    self.hidden.insert(name);
                }
            }
        }
        if self.sprite.contains("{key}_icon") {
            for key in ["loyalty", "influence", "landshare", "max_absolutism"] {
                self.sprite.insert(format!("{key}_icon"));
            }
        }
        if self.text.contains("holy_site_name_{index}") {
            for i in 1..=5 {
                self.text.insert(format!("holy_site_name_{i}"));
            }
        }
        if self.text.contains("lu_unit_type_1") || self.hidden.contains("lu_unit_type_1") {
            for prefix in ["lu", "nu"] {
                for i in 1..=4 {
                    for suffix in ["_count", "_value"] {
                        let name = format!("{prefix}_unit_type_{i}{suffix}");
                        self.text.insert(name.clone());
                        self.hidden.insert(name);
                    }
                }
            }
        }
        if self.interactive.iter().any(|s| s.contains("transfer_")) || self.text.iter().any(|s| s.contains("{prefix}_unit_type_")) {
            for prefix in ["land", "naval"] {
                for dir in ["left", "right"] {
                    for i in 1..=4 {
                        self.interactive.insert(format!("{prefix}_transfer_{dir}{i}"));
                    }
                }
            }
            for prefix in ["lu", "nu"] {
                for i in 1..=4 {
                    for suffix in ["", "_left", "_right", "_count", "_value", "_count_left", "_count_right", "_value_left", "_value_right"] {
                        let name = format!("{prefix}_unit_type_{i}{suffix}");
                        self.interactive.insert(name.clone());
                        self.text.insert(name.clone());
                        self.hidden.insert(name);
                    }
                }
            }
        }
    }
}

fn strip_comments_and_tests(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut skip_cfg_test = false;
    let mut brace_depth = 0i32;
    let mut test_mod_depth: Option<i32> = None;
    for raw_line in source.lines() {
        let code = strip_line_comment(raw_line);
        let trimmed = code.trim();
        if let Some(depth) = test_mod_depth {
            brace_depth += brace_delta(trimmed);
            if brace_depth <= depth {
                test_mod_depth = None;
            }
            continue;
        }
        if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[test]") {
            skip_cfg_test = true;
            continue;
        }
        if skip_cfg_test {
            if trimmed.starts_with('#') {
                continue;
            }
            let start_depth = brace_depth;
            brace_depth += brace_delta(trimmed);
            if brace_depth > start_depth {
                test_mod_depth = Some(start_depth);
            }
            skip_cfg_test = false;
            continue;
        }
        if trimmed.starts_with("mod tests") && trimmed.contains('{') {
            let start_depth = brace_depth;
            brace_depth += brace_delta(trimmed);
            if brace_depth > start_depth {
                test_mod_depth = Some(start_depth);
            }
            continue;
        }
        brace_depth += brace_delta(trimmed);
        out.push_str(code);
        out.push('\n');
    }
    out
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_str = !in_str,
            b'\\' if in_str => {
                i += 2;
                continue;
            }
            b'/' if !in_str && bytes.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

fn brace_delta(code: &str) -> i32 {
    let bytes = code.as_bytes();
    let mut in_str = false;
    let mut delta = 0i32;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_str = !in_str,
            b'\\' if in_str => {
                i += 2;
                continue;
            }
            b'{' if !in_str => delta += 1,
            b'}' if !in_str => delta -= 1,
            _ => {}
        }
        i += 1;
    }
    delta
}

#[derive(Clone, Copy, Default)]
struct Ops {
    interactive: bool,
    text: bool,
    sprite: bool,
    hidden: bool,
}

impl Ops {
    fn any(self) -> bool {
        self.interactive || self.text || self.sprite || self.hidden
    }
    fn union(self, other: Self) -> Self {
        Self {
            interactive: self.interactive || other.interactive,
            text: self.text || other.text,
            sprite: self.sprite || other.sprite,
            hidden: self.hidden || other.hidden,
        }
    }
}

fn label_node_writes_text(stmt: &str) -> bool {
    let Some((_, rest)) = stmt.split_once("LabelNode::new(") else { return false };
    let mut depth = 0i32;
    let mut in_str = false;
    let bytes = rest.as_bytes();
    let mut first_comma = None;
    let mut second_comma = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_str = !in_str,
            b'\\' if in_str => {
                i += 2;
                continue;
            }
            b'(' | b'[' | b'{' if !in_str => depth += 1,
            b')' | b']' | b'}' if !in_str => {
                if depth == 0 {
                    second_comma.get_or_insert(i);
                    break;
                }
                depth -= 1;
            }
            b',' if !in_str && depth == 0 => {
                if first_comma.is_none() {
                    first_comma = Some(i + 1);
                } else {
                    second_comma = Some(i);
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let (Some(start), Some(end)) = (first_comma, second_comma) else { return false };
    rest[start..end].trim() != "None"
}

fn classify_statement(stmt: &str) -> Ops {
    let is_button_stmt = [
        "ButtonNode::",
        "CheckboxNode::",
        ".button(",
        ".button_at(",
        ".paint_button(",
        ".button_visible(",
        ".local(",
        ".local_tip(",
        ".action(",
        ".offer(",
        ".open_menu(",
        ".interaction(",
        ".command(",
        ".choice(",
        "choice(",
        "choice_closing(",
        ".selection_shield(",
        ".assign(",
        ".captioned(",
        ".checkbox(",
        ".check(",
        ".checkable(",
        ".button_or_checkbox(",
        ".button_or_shield(",
        "find_button_direct(",
        "FIND_BUTTON",
        "FIND_CHECKBOX",
        "diplomatic_shield(",
        "country_shield(",
        "toggle_build(",
        "IconClicks",
        ".subscribe(",
        "order(",
        "caption(",
    ]
    .iter()
    .any(|p| stmt.contains(p));

    let is_label_node = stmt.contains("LabelNode::new(");

    let has_caption = stmt.contains(".caption(") || stmt.contains("CAPTION") || stmt.contains("caption(") || stmt.contains(".captioned(");
    let has_direct_text = [
        ".label(",
        ".label_tip(",
        ".text(",
        ".values(",
        ".optional_label(",
        ".value(",
        ".metric(",
        ".name(",
        ".rename_at(",
        "SET_EDITOR_TEXT",
        "FIND_TEXT",
        "text_box",
    ]
    .iter()
    .any(|p| stmt.contains(p));

    let has_sprite = [
        ".sprite(",
        ".sprite =",
        ".texture(",
        ".texture =",
        "texture(",
        "sprite_icon(",
        "icons::sprite(",
        "icon_shield(",
        ".shield(",
        ".shield =",
        ".selection_shield(",
        "diplomatic_shield(",
        "country_shield(",
        "SET_REBEL_FLAG",
    ]
    .iter()
    .any(|p| stmt.contains(p));

    let has_hide = [
        ".show(",
        ".visibility",
        ".marker(",
        ".visible(",
        ".scripted(",
        ".optional_label(",
        ".value(",
        "GuiElement::HIDE",
        "CTRL_SCRIPT_HIDE_SLOT",
        "window(child, false)",
    ]
    .iter()
    .any(|p| stmt.contains(p));

    let text = if is_button_stmt && !is_label_node && !has_direct_text {
        has_caption
    } else if is_label_node {
        label_node_writes_text(stmt) || has_direct_text || has_caption
    } else {
        has_direct_text || has_caption
    };

    Ops { interactive: is_button_stmt, text, sprite: has_sprite, hidden: has_hide }
}

fn extract_literals(segment: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = segment.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let prefix = &segment[..i];
            let c_or_b = i > 0 && matches!(bytes[i - 1], b'c' | b'b');
            let fmt = prefix.rfind("format!(").is_some_and(|pos| !prefix[pos..].contains(';'));
            let mut end = i + 1;
            while end < bytes.len() {
                match bytes[end] {
                    b'"' => break,
                    b'\\' if end + 1 < bytes.len() => end += 2,
                    _ => end += 1,
                }
            }
            let lit = &segment[i + 1..end];
            if c_or_b
                || fmt
                || lit.ends_with("_btn")
                || lit.ends_with("_button")
                || lit.ends_with("_checkbox")
                || lit.ends_with("_icon")
                || lit.ends_with("_value")
            {
                out.push(lit.to_owned());
            }
            i = end + 1;
            continue;
        }
        i += 1;
    }
    out
}

fn split_statements(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    let mut start = 0;
    let mut in_str = false;
    let mut paren_depth = 0i32;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_str = !in_str,
            b'\\' if in_str => {
                i += 2;
                continue;
            }
            b'(' | b'[' if !in_str => paren_depth += 1,
            b')' | b']' if !in_str => paren_depth = (paren_depth - 1).max(0),
            b';' | b'{' | b'}' if !in_str && paren_depth == 0 => {
                let seg = code[start..=i].trim();
                if !seg.is_empty() {
                    out.push(seg);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = code[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn parse_rust_claims(path: &Path) -> Claims {
    let raw = fs::read_to_string(path).unwrap_or_default();
    let clean = strip_comments_and_tests(&raw);
    let mut claims = Claims {
        scripted_host: clean.contains("refresh_scripted_host") || clean.contains("scripted::refresh"),
        passive_bg: clean.contains("passive_background") || clean.contains("window_receiver"),
        dynamic_buildings: clean.contains("build_") && clean.contains("_cost"),
        published_focus: clean.contains("focus.button.as_bytes()"),
        published_button_tips: clean.contains("button_tips") || clean.contains("entry.button.as_bytes()"),
        ..Default::default()
    };

    let statements = split_statements(&clean);
    let mut file_ops = Ops::default();
    let mut deferred = Vec::new();
    for stmt in statements {
        let ops = classify_statement(stmt);
        file_ops = file_ops.union(ops);
        let lits = extract_literals(stmt);
        if lits.is_empty() {
            continue;
        }
        if ops.any() {
            apply_ops(&mut claims, &lits, ops);
        } else if !stmt.contains("subwindow(")
            && !stmt.contains(".panel(")
            && !stmt.contains(".rows(")
            && !stmt.contains(".list(")
            && !stmt.contains("page_rows(")
            && !stmt.contains("RowSpec::new(")
            && !stmt.contains("ListSpec::")
        {
            deferred.extend(lits);
        }
    }
    // Pure table literals (such as `const TABS`, array headers of `for` loops,
    // or helper functions returning a `CStr` control key) inherit the widget
    // operations performed in the same file, without ever elevating literals
    // that appeared directly inside a specific widget statement.
    if file_ops.any() && !deferred.is_empty() {
        apply_ops(&mut claims, &deferred, file_ops);
    }
    claims.expand_formats();
    claims
}

fn apply_ops(claims: &mut Claims, lits: &[String], ops: Ops) {
    for lit in lits {
        if ops.interactive {
            claims.interactive.insert(lit.clone());
        }
        if ops.text {
            claims.text.insert(lit.clone());
        }
        if ops.sprite {
            claims.sprite.insert(lit.clone());
        }
        if ops.hidden {
            claims.hidden.insert(lit.clone());
        }
    }
}

struct ClaimCatalog {
    by_file: BTreeMap<String, Claims>,
    by_domain: BTreeMap<String, Claims>,
    shared_country_tabs: Claims,
    published_by_domain: HashMap<String, BTreeSet<String>>,
}

impl ClaimCatalog {
    fn load() -> &'static Self {
        static CATALOG: OnceLock<ClaimCatalog> = OnceLock::new();
        CATALOG.get_or_init(|| {
            let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
            let mut files = Vec::new();
            walk_files(&src, "rs", &mut files);
            let mut by_file = BTreeMap::new();
            for path in files {
                if path.file_stem().is_some_and(|s| s == "tests" || s == "gui_contract_tests") {
                    continue;
                }
                let rel = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
                by_file.insert(rel, parse_rust_claims(&path));
            }
            let mut shared_country_tabs = by_file.get("navigation.rs").cloned().unwrap_or_default();
            for tab in crate::TABS {
                shared_country_tabs.interactive.insert(tab.to_str().unwrap().to_owned());
            }

            // World- and domain-side published control tables (e.g. foreign button_tips / focus,
            // provinces RecruitmentValue::Label, dialogs Overview::counts).
            let mut published_by_domain: HashMap<String, BTreeSet<String>> = HashMap::new();
            for root_dir in [Path::new(env!("CARGO_MANIFEST_DIR")).join("../world/src/domain"), Path::new(env!("CARGO_MANIFEST_DIR")).join("../domain/src")] {
                if !root_dir.is_dir() {
                    continue;
                }
                let mut wfiles = Vec::new();
                walk_files(&root_dir, "rs", &mut wfiles);
                for path in wfiles {
                    let rel = path.strip_prefix(&root_dir).unwrap().to_string_lossy().replace('\\', "/");
                    let dom = rel.split('/').next().unwrap().trim_end_matches(".rs").to_owned();
                    let raw = fs::read_to_string(&path).unwrap_or_default();
                    let clean = strip_comments_and_tests(&raw);
                    let set = published_by_domain.entry(dom).or_default();
                    for lit in extract_all_quoted(&clean) {
                        set.insert(lit);
                    }
                }
            }

            let domains: BTreeSet<&str> = TARGETS.iter().map(|t| t.domain).collect();
            let mut by_domain = BTreeMap::new();
            for domain in domains {
                let mut merged = Claims::default();
                let prefix_file = format!("{domain}.rs");
                let prefix_dir = format!("{domain}/");
                for (rel, fc) in &by_file {
                    if rel == &prefix_file || rel.starts_with(&prefix_dir) {
                        merged.merge(fc);
                    }
                }
                if matches!(domain, "governance" | "development" | "internal" | "foreign") {
                    merged.merge(&shared_country_tabs);
                }
                if domain == "map_prompts" {
                    for (rel, fc) in &by_file {
                        if rel.starts_with("dialogs/") || rel == "dialogs.rs" {
                            merged.merge(fc);
                        }
                    }
                }
                if let Some(wset) = published_by_domain.get(domain) {
                    if merged.published_button_tips || merged.published_focus {
                        merged.interactive.extend(wset.iter().cloned());
                    }
                    if matches!(domain, "provinces" | "dialogs") {
                        merged.text.extend(wset.iter().cloned());
                    }
                }
                merged.expand_formats();
                by_domain.insert(domain.to_owned(), merged);
            }
            Self { by_file, by_domain, shared_country_tabs, published_by_domain }
        })
    }

    fn for_target(&self, target: &Target, owner_subwindow: &str) -> Claims {
        let sub_scope = SUBWINDOW_SCOPES.iter().find(|(top, sub, _)| *top == target.window && *sub == owner_subwindow).map(|(_, _, s)| *s);
        let scope = sub_scope.unwrap_or(target.scope);
        if scope.is_empty() {
            return self.by_domain.get(target.domain).cloned().unwrap_or_default();
        }
        let mut merged = Claims::default();
        for prefix in scope {
            let trimmed = prefix.trim_end_matches('/');
            let file_prefix = format!("{trimmed}.rs");
            let dir_prefix = format!("{trimmed}/");
            for (rel, fc) in &self.by_file {
                if rel == prefix || rel == &file_prefix || rel.starts_with(&dir_prefix) {
                    merged.merge(fc);
                }
            }
        }
        if matches!(target.domain, "governance" | "development" | "internal" | "foreign") {
            merged.merge(&self.shared_country_tabs);
        }
        if matches!(target.window, "waroverview" | "DeclareWarDialog") {
            if let Some(wset) = self.published_by_domain.get("dialogs") {
                merged.text.extend(wset.iter().cloned());
            }
        }
        merged.expand_formats();
        merged
    }
}

fn extract_all_quoted(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let mut end = i + 1;
            while end < bytes.len() {
                match bytes[end] {
                    b'"' => break,
                    b'\\' if end + 1 < bytes.len() => end += 2,
                    _ => end += 1,
                }
            }
            let lit = &code[i + 1..end];
            if !lit.is_empty() && lit.len() <= 64 && lit.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                out.push(lit.to_owned());
            }
            i = end + 1;
            continue;
        }
        i += 1;
    }
    out
}

fn is_exempt_interactive(window: &str, owner: &str, tag: &str, name: &str, window_bg: &str) -> bool {
    if !window_bg.is_empty() && name == window_bg {
        return true;
    }
    matches!(
        (window, owner, tag, name),
        // Dead or offscreen vanilla controls with zero references in eu4.exe.
        ("countryreligionview", "countryreligionview", "guibuttontype", "become_Defender_of_the_Faith")
            | ("countrycourtview_abilitylistitem", "countrycourtview_abilitylistitem", "guibuttontype", "progress_bar_frame")
            | ("back_end", "back_end", "guibuttontype", "Exit")
            // Passive draggable window backdrops with zero click bindings in eu4.exe.
            | ("provinceview", "history_window" | "transfer_occupation_window", "guibuttontype", "background")
            | ("flagship_designer", "flagship_designer", "guibuttontype", "flagship_designer")
            | ("great_powers", "great_powers", "guibuttontype", "great_powers_bg")
            | ("hre_vote_box", "hre_vote_box", "guibuttontype", "hre_vote_box")
            | ("papacy_window", "papacy_window", "guibuttontype", "papacy_bg")
            | ("reorg_window", "reorg_window", "guibuttontype", "reorg_bg")
            | ("waroverview", "waroverview", "guibuttontype", "waroverview_bg")
            | ("goto_box", "goto_box", "guibuttontype", "goto_box")
    )
}

fn is_exempt_dirty_text(window: &str, owner: &str, tag: &str, name: &str) -> bool {
    matches!(
        (window, owner, tag, name),
        // Dead offscreen vanilla text widgets and static ASCII divider rule (0 references in eu4.exe).
        ("countrystabilityview", "cv_governmentrebels_handlerebels", "instanttextboxtype", "rebels_progress")
            | ("back_end", "back_end", "guibuttontype", "Exit")
            | ("back_end", "back_end", "instanttextboxtype", "prestige_value" | "reputation_value" | "country_value")
            | ("king_entry2", "king_entry2", "instanttextboxtype", "underline")
            // Intentional unlocalized static English column headers in vanilla .gui (0 caption writes in eu4.exe).
            | ("papacy_window", "papacy_window", "guibuttontype", "sort_amount")
            | ("countrygovernmentview", "assimilated_cultures_window", "guibuttontype", "non_accepted_sort_bonus_btn")
            | ("provinceview", "state_window", "guibuttontype", "sort_state_province_name")
    )
}

fn satisfies_interactive(claims: &Claims, window: &str, owner: &str, win_bg: &str, ctrl: &Control) -> bool {
    let name = ctrl.name.as_str();
    if name.is_empty() {
        return false;
    }
    if claims.interactive.contains(name)
        || (claims.scripted_host && ctrl.scripted)
        || (claims.passive_bg && !win_bg.is_empty() && name == win_bg)
        || is_exempt_interactive(window, owner, &ctrl.tag, name, win_bg)
    {
        return true;
    }
    if claims.dynamic_buildings && name.starts_with("build_") {
        return true;
    }
    if window == "countrysubjectview"
        && matches!(owner, "subject_military_focus_window" | "selected_subject_window")
        && claims.published_focus
        && matches!(name.strip_prefix("focus_select_button_"), Some("no_focus" | "supportive" | "aggressive" | "passive" | "defensive" | "siege"))
    {
        return true;
    }
    false
}

fn satisfies_dirty_sprite(claims: &Claims, ctrl: &Control) -> bool {
    let name = ctrl.name.as_str();
    claims.sprite.contains(name) || claims.hidden.contains(name) || (claims.scripted_host && ctrl.scripted)
}

fn satisfies_dirty_text(claims: &Claims, window: &str, owner: &str, ctrl: &Control) -> bool {
    let name = ctrl.name.as_str();
    if claims.text.contains(name)
        || claims.hidden.contains(name)
        || (claims.scripted_host && ctrl.scripted)
        || is_exempt_dirty_text(window, owner, &ctrl.tag, name)
    {
        return true;
    }
    if claims.dynamic_buildings && name.ends_with("_cost") {
        return true;
    }
    false
}

impl Window {
    fn check(&self, root_name: &str, root_bg: &str, target: &Target, loc_keys: Option<&HashSet<String>>, missing: &mut Vec<String>) -> usize {
        let owner = if self.name.is_empty() { root_name } else { self.name.as_str() };
        let claims = ClaimCatalog::load().for_target(target, owner);
        let bg = if self.background.is_empty() { root_bg } else { self.background.as_str() };
        for ctrl in &self.controls {
            if ctrl.interactive && !satisfies_interactive(&claims, root_name, owner, bg, ctrl) {
                missing.push(format!("[{}] {} / {} / {} ({}): unclaimed interactive control", target.domain, root_name, owner, ctrl.name, ctrl.tag));
            }
            if is_dirty_sprite(&ctrl.sprite) && !satisfies_dirty_sprite(&claims, ctrl) {
                missing.push(format!(
                    "[{}] {} / {} / {} ({}): dirty default sprite {:?} neither replaced nor hidden",
                    target.domain, root_name, owner, ctrl.name, ctrl.tag, ctrl.sprite
                ));
            }
            if let Some(keys) = loc_keys {
                if is_dirty_text(&ctrl.text, keys) && !satisfies_dirty_text(&claims, root_name, owner, ctrl) {
                    missing.push(format!(
                        "[{}] {} / {} / {} ({}): dirty default text {:?} neither projected nor hidden",
                        target.domain, root_name, owner, ctrl.name, ctrl.tag, ctrl.text
                    ));
                }
            }
        }
        self.controls.len() + self.children.iter().map(|child| child.check(root_name, bg, target, loc_keys, missing)).sum::<usize>()
    }

    fn audit(&self, loc_keys: Option<&HashSet<String>>, counts: &mut BTreeMap<(&'static str, &'static str), usize>, missing: &mut Vec<String>) {
        for target in TARGETS.iter().filter(|t| t.window == self.name) {
            *counts.entry((target.window, target.domain)).or_default() += self.check(target.window, &self.background, target, loc_keys, missing);
        }
    }
}

#[test]
fn fixture_checks_interactive_controls_dirty_sprites_dirty_captions_and_scoped_templates() {
    let loc_keys = HashSet::from([String::from("NAME"), String::from("CV_BUILD_CORE")]);
    let fixture = r#"
        guiTypes = {
            windowType = {
                # guiButtonType = { name = "ignored" }
                guiButtonType { name = "close_button" }
                windowType = {
                    name = "culture"
                    iconType = { name = "not_a_button" text = "} # {" }
                    guiButtonType = { name = "accepted_sort_dev_btn" buttonText = "NAME" buttonFont = "vic_18" }
                }
                name = "countrygovernmentview"
            }
            windowType = { name = "countrymilitaryview"
                checkBoxType = { position = { x = 1 y = 2 } name = "automatic_full_maintenance_checkbox" }
            }
            windowType = { name = "topbar" guiButtonType = { name = "player_shield" } }
            eu3dialogtype = {
                name = "SupportRebelsDiplomacyDialogue"
                backGround = "Background"
                guiButtonType = { name = "Background" quadTextureSprite = "SandboxFloaterBackground" }
                guiButtonType = { name = "AgreeButton" buttonText = "NAME" }
                guiButtonType = { name = "DeclineButton" buttonText = "NAME" }
                instantTextBoxType = { name = "rebel_supporteff_value" text = "100%" }
            }
            windowType = {
                name = "mercenary_company_entry"
                iconType = {
                    name = "modifier_1_icon"
                    spriteType = ""
                    spriteType = "GFX_idea_unknown"
                }
                instantTextBoxType = { name = "maintenance_cost" text = "0" }
            }
            windowType = {
                name = "celestial_decree_entry"
                guiButtonType = { name = "select_button" buttonText = "decree_title" }
            }
        }
    "#;
    let check = |text: &str| {
        let windows = parse(text);
        let mut counts = BTreeMap::new();
        let mut missing = Vec::new();
        for window in windows {
            window.audit(Some(&loc_keys), &mut counts, &mut missing);
        }
        (counts, missing)
    };
    let (counts, missing) = check(fixture);
    assert!(missing.is_empty(), "unexpected fixture failures: {missing:#?}");
    assert_eq!(counts[&("countrymilitaryview", "internal")], 1);
    assert_eq!(counts[&("topbar", "topbar")], 1);
    assert_eq!(counts[&("countrygovernmentview", "governance")], 3);
    assert_eq!(counts[&("SupportRebelsDiplomacyDialogue", "dialogs")], 4);
    assert_eq!(counts[&("mercenary_company_entry", "builders")], 2);
    assert_eq!(counts[&("celestial_decree_entry", "mechanics")], 1);

    // 1. Cross-domain control name cannot satisfy governance.
    let (_, wrong_domain) = check(&fixture.replace("accepted_sort_dev_btn", "take_loan"));
    assert_eq!(wrong_domain.len(), 1);
    assert!(wrong_domain[0].contains("take_loan"));

    // 2. Unclaimed button in an entry template is caught.
    let (_, unclaimed_btn) = check(
        &fixture.replace(r#"name = "celestial_decree_entry""#, r#"name = "celestial_decree_entry" guiButtonType = { name = "unclaimed_regression_btn" }"#),
    );
    assert_eq!(unclaimed_btn.len(), 1);
    assert!(unclaimed_btn[0].contains("unclaimed_regression_btn"));

    // 3. Duplicate-key last-wins catches dirty GFX_idea_unknown on an unprojected icon.
    let (_, dirty_sprite) = check(&fixture.replace(r#"name = "modifier_1_icon""#, r#"name = "unprojected_unknown_icon""#));
    assert_eq!(dirty_sprite.len(), 1);
    assert!(dirty_sprite[0].contains("GFX_idea_unknown"));

    // 4. Bare button binding without .caption(...) cannot mask dirty buttonText.
    let (_, dirty_button_caption) = check(
        &fixture
            .replace(r#"guiButtonType { name = "close_button" }"#, r#"guiButtonType { name = "close_button" buttonText = "unlocalized_button_placeholder" }"#),
    );
    assert_eq!(dirty_button_caption.len(), 1);
    assert!(dirty_button_caption[0].contains("unlocalized_button_placeholder"));

    // 5. Scoped template module prevents sibling files in the same domain from masking dirty text.
    let (_, cross_template_masked) = check(
        &fixture
            .replace(r#"name = "mercenary_company_entry""#, r#"name = "mercenary_company_entry" instantTextBoxType = { name = "cannons_value" text = "76" }"#),
    );
    assert_eq!(cross_template_masked.len(), 1);
    assert!(cross_template_masked[0].contains("cannons_value"));
}

#[test]
fn installed_country_and_hud_windows_account_for_every_interactive_control() {
    let Ok(game) = eu4_harmony_folders::game_dir(None) else { return };
    let interface = game.join("interface");
    if !interface.try_exists().unwrap() {
        return;
    }
    let loc_keys = english_localisation_keys(&game);
    assert!(!loc_keys.is_empty(), "expected English localisation keys in installed game");
    let mut gui_files = Vec::new();
    walk_files(&interface, "gui", &mut gui_files);
    let mut counts = BTreeMap::new();
    let mut missing = Vec::new();
    for path in gui_files {
        let bytes = fs::read(&path).unwrap();
        for window in parse(&String::from_utf8_lossy(&bytes)) {
            window.audit(Some(&loc_keys), &mut counts, &mut missing);
        }
    }
    let mut absent_windows = Vec::new();
    for target in TARGETS {
        if !counts.contains_key(&(target.window, target.domain)) {
            absent_windows.push(format!("[{}] {}", target.domain, target.window));
        }
    }
    assert!(absent_windows.is_empty(), "missing projected window/template definitions in interface/**/*.gui: {absent_windows:#?}");
    eprintln!("audited {} controls across {} projected window/template targets", counts.values().sum::<usize>(), counts.len());
    assert!(missing.is_empty(), "GUI contract violations ({} total): {missing:#?}", missing.len());
}
