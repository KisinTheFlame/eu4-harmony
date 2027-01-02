//! Use named, required destinations. A pair of identical failed clicks must
//! never count as coverage of the requested mechanic.
mod diplomatic;
mod forces;
mod places;

use super::*;
use eu4_harmony_remote::countries::{Country, CountryRequest, RelationKind};

#[derive(Clone, Copy)]
pub(super) enum Bookmark {
    Poland,
    Reformation,
    FrenchRevolution,
    Republic,
}

impl Bookmark {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Poland => "1576_plc",
            Self::Reformation => "1600_hab",
            Self::FrenchRevolution => "1789_fra",
            Self::Republic => "1792_fra",
        }
    }

    fn request(self) -> MenuRequest {
        let (tag, year, month, day) = match self {
            Self::Poland => (*b"PLC", 1576, 1, 1),
            Self::Reformation => (*b"HAB", 1600, 1, 1),
            Self::FrenchRevolution => (*b"FRA", 1789, 7, 14),
            Self::Republic => (*b"FRA", 1792, 9, 21),
        };
        MenuRequest::Bookmark { country: CountryTag(tag), date: Date::from_ymd(year, month, day).unwrap() }
    }

    pub(super) fn start(self, game: &mut Game) -> Played<Session> {
        let request = self.request();
        let session: Session = game.ask(&request)?;
        let MenuRequest::Bookmark { country, date } = request else { unreachable!() };
        game.check(session.player == Some(country) && !session.observing && session.date == date, format!("{} started as {session:?}", self.label()))?;
        Ok(session)
    }
}

const RELIGION: &str = "countryreligionview";
const SUBJECTS: &str = "countrysubjectview";
const GOVERNMENT: &str = "countrygovernmentview";

struct Faith {
    country: &'static str,
    branch: &'static str,
    picker: Option<(&'static str, &'static str)>,
}

const EARLY_FAITHS: &[Faith] = &[
    Faith { country: "PAP", branch: "catholic_specific_window", picker: None },
    Faith { country: "TUR", branch: "religious_school_window", picker: Some(("invite_scholar_button", "invite_scholar_selection_screen")) },
    Faith { country: "MNG", branch: "confucianism_specific_window", picker: Some(("harmonizing_with_button", "select_harmonize_religion_window")) },
    Faith { country: "MOS", branch: "orthodox_specific_window", picker: Some(("pick_icon_button", "icon_selection_screen")) },
    Faith { country: "ETH", branch: "coptic_specific_window", picker: None },
    Faith { country: "AYU", branch: "buddhist_specific_window", picker: None },
    Faith { country: "VIJ", branch: "personal_deity", picker: Some(("pick_deity", "deity_selection_screen")) },
    Faith { country: "KON", branch: "fetishist_cult", picker: Some(("pick_cult", "cult_selection_screen")) },
    Faith { country: "OIR", branch: RELIGION, picker: Some(("convert_secondary_button", "countryreligionview_convert")) },
    Faith { country: "AZT", branch: RELIGION, picker: None },
    Faith { country: "ASK", branch: "shinto_specific_window", picker: None },
    // Onondaga holds the Iroquois capital in 1444. IRO itself has no provinces yet.
    Faith { country: "ONO", branch: "totemism_ancestor_window", picker: Some(("add_button", "potential_ancestors_list")) },
];

const REFORMATION_FAITHS: &[Faith] = &[
    Faith { country: "SWE", branch: "protestant_specific_window", picker: Some(("view_aspects", "aspect_selection_screen")) },
    Faith { country: "ENG", branch: "anglican_specific_window", picker: Some(("view_aspects", "aspect_selection_screen")) },
    Faith { country: "NED", branch: "fervor_specific_window", picker: None },
    // Semien holds province 2771 from 1520 to 1620. Its vanilla tag is BTI.
    Faith { country: "BTI", branch: "jewish_specific_window", picker: Some(("adm_aspect", "aspect_selection_screen")) },
];

// Cherokee holds Cherokee and Chickamauga until the 1791 Treaty of Fort Holston.
const CHEROKEE: Faith = Faith { country: "CHE", branch: "totemism_ancestor_window", picker: Some(("add_button", "potential_ancestors_list")) };
const SIKH: Faith = Faith { country: "PUN", branch: "sikh_guru_window", picker: Some(("add_button", "guru_new_teachings_list")) };

impl Tour<'_> {
    fn switch(&mut self, tag: &str) -> Played<()> {
        *self.last_stop = format!("{}_tag_{tag}", self.date);
        self.close_country()?;
        if self.game.session()?.player != CountryTag::parse(tag) && !self.tag(tag)? {
            return Err(Stop::Failed(format!("could not play {tag} on {}", self.date)));
        }
        Ok(())
    }

    pub(super) fn setup_command(&mut self, command: &str) -> Played<()> {
        self.game.console(command)?;
        settle_questions(self.game)?;
        self.refresh()?;
        self.dismiss_menu()
    }

    pub(super) fn displayed_text(&self, window: &str, name: &str) -> Played<String> {
        controls(&self.tree, &[window])
            .find_map(|(_, c)| (c.name == name && c.visible).then_some(c.text.as_deref()).flatten().filter(|s| !s.trim().is_empty()))
            .map(str::to_owned)
            .ok_or_else(|| Stop::Failed(format!("{} missing text in {window}/{name}", self.last_stop)))
    }

    pub(super) fn populated_rows(&self, window: &str, list: &str) -> Played<String> {
        self.tree
            .windows
            .iter()
            .find(|w| {
                w.open
                    && (w.name == window || w.path.rsplit('/').next() == Some(window))
                    && w.containers.iter().any(|c| c.name == list && c.visible && c.row_count > 0)
            })
            .map(|w| format!("{}/{list}[", w.path))
            .ok_or_else(|| Stop::Failed(format!("{} missing rows in {window}/{list}", self.last_stop)))
    }

    pub(super) fn click_enabled_row(&mut self, window: &str, list: &str, button: &str) -> Played<String> {
        let rows = self.populated_rows(window, list)?;
        let row = self
            .tree
            .windows
            .iter()
            .filter(|w| w.path.strip_prefix(&rows).is_some_and(|suffix| !suffix.contains('/')))
            .filter(|w| !w.controls.iter().any(|c| c.visible && matches!(c.name.as_str(), "decree_button_seal" | "decree_button_check")))
            .filter_map(|w| w.controls.iter().find(|c| c.name == button && c.disabled != Some(true)).map(|c| (w, c)))
            .min_by_key(|(w, c)| !(w.open && c.visible))
            .map(|(w, _)| w.path.clone())
            .ok_or_else(|| Stop::Failed(format!("{} no enabled {button} in {window}/{list}", self.last_stop)))?;
        self.reveal_row(&row, button)?;
        let point = click_control(&self.tree, &[&row], &[button]).map_err(|why| Stop::Failed(format!("{row}/{button} {why}")))?;
        self.click(point, Button::Left)?;
        Ok(row)
    }

    // A command can settle after the click even while the date is paused.
    pub(super) fn wait_for(&mut self, expected: &str, ready: impl Fn(&Self) -> bool) -> Played<()> {
        let deadline = Instant::now() + UI_STEP;
        while !ready(self) {
            if Instant::now() >= deadline {
                return Err(Stop::Failed(format!("{} timed out waiting for {expected}", self.last_stop)));
            }
            self.refresh()?;
        }
        Ok(())
    }

    pub(super) fn has_window(&self, name: &str) -> bool {
        self.tree.windows.iter().any(|w| w.open && (w.name == name || w.path.rsplit('/').next() == Some(name)))
    }

    pub(super) fn require_window(&self, name: &str) -> Played<()> {
        self.game.check(self.has_window(name), format!("{} did not open {name}", self.last_stop))
    }

    fn visible(&self, window: &str, name: &str) -> bool {
        controls(&self.tree, &[window]).any(|(_, c)| c.visible && c.name == name)
    }

    fn require_controls(&self, window: &str, names: &[&str]) -> Played<()> {
        for name in names {
            self.game.check(self.visible(window, name), format!("{} missing {window}/{name}", self.last_stop))?;
        }
        Ok(())
    }

    fn required_stop(&mut self, id: &str, window: &str) -> Played<()> {
        *self.last_stop = id.into();
        self.require_window(window)?;
        self.stop(id, &[window])
    }

    pub(super) fn open_picker(&mut self, id: &str, source: &str, button: &str, window: &str) -> Played<()> {
        *self.last_stop = id.into();
        let point = click_control(&self.tree, &[source], &[button]).map_err(|why| Stop::Failed(format!("{id}: {source}/{button} {why}")))?;
        self.click(point, Button::Left)?;
        self.wait_for(window, |tour| tour.has_window(window))?;
        self.required_stop(id, window)
    }

    pub(super) fn panel(&mut self, id: &str, frame: i32, window: &str) -> Played<()> {
        let slots = self.slots();
        let button = slots
            .iter()
            .find(|(_, f)| **f == Some(frame))
            .map(|(name, _)| name)
            .ok_or_else(|| Stop::Failed(format!("{id}: no strip frame {frame} among {slots:?}")))?;
        *self.last_stop = id.into();
        let point = click_control(&self.tree, STRIP, &[button]).map_err(|why| Stop::Failed(format!("{id}: {button} {why}")))?;
        self.click(point, Button::Left)?;
        self.required_stop(id, window)
    }

    fn faith(&mut self, faith: &Faith) -> Played<()> {
        let tag = faith.country;
        self.switch(tag)?;
        let id = format!("{}_{}_faith", self.date.ymd().0, tag.to_ascii_lowercase());
        if tag == "ENG" {
            // The history files give England Protestantism at this date.
            self.setup_command("change_religion ENG anglican")?;
        }
        self.tab("tab_religion")?;
        self.require_window(RELIGION)?;
        self.required_stop(&id, faith.branch)?;
        match tag {
            "ASK" => {
                self.require_controls(faith.branch, &["isolationism_value", "possible_incidents_label", "active_incidents_label", "past_incidents_label"])?
            }
            "AYU" => self.require_controls(faith.branch, &["current_karma", "current_karma_value"])?,
            "BTI" => self.require_controls(faith.branch, &["adm_aspect", "dip_aspect", "mil_aspect", "celebrate"])?,
            "NED" => self.require_controls(faith.branch, &["fervor_current_value", "power"])?,
            "ETH" => {
                self.require_controls(faith.branch, &["holy_site_icon_1", "holy_site_icon_2", "holy_site_icon_3", "holy_site_icon_4", "holy_site_icon_5"])?
            }
            "MNG" => self.require_controls(faith.branch, &["current_harmony_value"])?,
            "MOS" => self.require_controls(faith.branch, &["current_patriarch_authority_value"])?,
            "TUR" => self.require_controls(faith.branch, &["religious_school_name"])?,
            "PUN" => self.require_window("teachings")?,
            "CHE" | "ONO" => {
                let ten = self
                    .tree
                    .windows
                    .iter()
                    .any(|w| matches_window(w, &[faith.branch]) && w.containers.iter().any(|c| c.name == "gridbox" && c.visible && c.row_count == 10));
                self.game.check(ten, "expected ten Totemist ancestor slots")?;
                if click_control(&self.tree, &[faith.branch], &["add_button"]).is_err() {
                    // A fresh start can have no deceased ruler to choose.
                    self.close_country()?;
                    self.setup_command(&format!("die {tag}"))?;
                    self.tab("tab_religion")?;
                    self.required_stop(&format!("{id}_succession"), faith.branch)?;
                }
            }
            _ => {}
        }
        if let Some((button, picker)) = faith.picker {
            self.open_picker(&format!("{id}_picker"), faith.branch, button, picker)?;
            self.close(&[picker])?;
        }
        self.close_country()?;
        match tag {
            "PAP" => {
                self.panel("1444_pap_curia", 1, "papacy_window")?;
                self.require_controls("papacy_window", &["appoint_cardinal_button", "ecumenical_council_button"])?;
                self.open_picker("1444_pap_bulls", "papacy_window", "pick_golden_bull_button", "golden_bulls_window")?;
                self.close(&["golden_bulls_window"])?;
                self.close(&["papacy_window"])?;
            }
            "ETH" => {
                self.panel("1444_eth_holy_sites", 7, "blessings_window")?;
                self.open_picker("1444_eth_blessing_picker", "blessings_window", "blessing_button", "blessing_selection")?;
                self.close(&["blessing_selection"])?;
                self.close(&["blessings_window"])?;
            }
            "AZT" => {
                self.panel("1444_azt_reforms", 5, "reforms_window")?;
                self.close(&["reforms_window"])?;
            }
            _ => {}
        }
        Ok(())
    }

    fn government(&mut self, tag: &str) -> Played<()> {
        self.switch(tag)?;
        let prefix = format!("{}_{}", self.date.ymd().0, tag.to_ascii_lowercase());
        self.tab("tab_court")?;
        self.required_stop(&format!("{prefix}_court"), "countrycourtview")?;
        if matches!(tag, "POL" | "PLC") {
            self.require_controls("countrycourtview", &["support_heir_button"])?;
            let foreign = controls(&self.tree, &["countrycourtview"])
                .any(|(_, c)| c.name == "monarch_heir_name" && c.text.as_ref().is_some_and(|text| text.contains(" - @")));
            self.game.check(foreign, "elective monarchy heir lacks the supporting country's flag")?;
        }
        self.tab("tab_gov")?;
        self.required_stop(&format!("{prefix}_government"), GOVERNMENT)?;
        if tag == "NED" {
            let row = "government_view_states_general_mechanic";
            self.require_controls(row, &["statists", "monarchists", "current_value", "current_value_icon"])?;
            self.required_stop("1600_ned_states_general", row)?;
        }
        self.close_country()
    }

    pub(super) fn early_matrix(&mut self) -> Played<()> {
        for faith in EARLY_FAITHS {
            self.faith(faith)?;
        }
        for tag in ["TUR", "ASK", "MNG", "VEN", "OIR"] {
            self.government(tag)?;
            match tag {
                "MNG" => {
                    self.panel("1444_mng_celestial", 8, "celestial_window")?;
                    self.close(&["celestial_window"])?;
                }
                "VEN" => {
                    self.panel("1444_ven_factions", 2, "merchant_republic_faction_view")?;
                    self.close(&["merchant_republic_faction_view"])?;
                }
                "OIR" => {
                    self.province(ProvinceId(718))?;
                    self.required_stop("1444_oir_raze", "provinceview")?;
                    self.require_controls("provinceview", &["raze_button"])?;
                    self.close(PROVINCE)?;
                }
                _ => {}
            }
        }
        self.switch("HAB")?;
        self.panel("1444_hab_emperor", 3, "hre_window")?;
        self.close(&["hre_window"])?;
        self.switch("BRA")?;
        self.panel("1444_bra_elector", 3, "hre_window")?;
        self.open_picker("1444_bra_vote", "hre_window", "vote_button", "hre_vote_box")?;
        self.close(&["hre_vote_box"])?;
        self.close(&["hre_window"])?;
        for (lord, kind) in [("BYZ", "vassal"), ("MNG", "tributary_state"), ("ASK", "daimyo_vassal"), ("DAN", "personal_union")] {
            self.subject_pair(lord, kind)?;
        }
        self.early_forces()?;
        self.early_diplomatic()?;
        self.early_places()
    }

    pub(super) fn bookmark_matrix(&mut self, bookmark: Bookmark) -> Played<()> {
        match bookmark {
            Bookmark::Poland => {
                self.setup_command("prestige 50")?;
                self.tab("tab_court")?;
                let has_sponsor = controls(&self.tree, &["countrycourtview"])
                    .any(|(_, c)| c.name == "monarch_heir_name" && c.text.as_ref().is_some_and(|text| text.contains(" - @")));
                self.close_country()?;
                if !has_sponsor {
                    let _: eu4_harmony_remote::time::Advanced = ask_ui(self.game, &TimeRequest::Advance { days: 1, speed: None })?;
                    let () = ask_ui(self.game, &TimeRequest::Pause {})?;
                    self.date = ask_ui::<Time>(self.game, &TimeRequest::Get {})?.date;
                    settle_questions(self.game)?;
                    self.refresh()?;
                    self.dismiss_menu()?;
                }
                self.government("PLC")
            }
            Bookmark::Reformation => {
                self.setup_command("event religious_leagues.5")?;
                self.panel("1600_hab_leagues", 3, "hre_window")?;
                self.require_controls("hre_window", &["hre_bg_extended", "join_league_button", "join_heretic_league_button"])?;
                self.close(&["hre_window"])?;
                self.switch("PAP")?;
                self.panel("1600_pap_council", 1, "papacy_window")?;
                let council = ["council_of_trent_window", "council_of_trent_finished_window"];
                if !self.open(&council) {
                    self.close(&["papacy_window"])?;
                    self.setup_command("event flavor_pap.7")?;
                    self.panel("1600_pap_trent", 1, "papacy_window")?;
                }
                self.game.check(self.open(&council), "Council of Trent panel is absent")?;
                self.close(&["papacy_window"])?;
                for faith in REFORMATION_FAITHS {
                    self.faith(faith)?;
                }
                self.government("NED")?;
                self.subject_pair("TUR", "march")
            }
            Bookmark::FrenchRevolution => {
                self.france(false)?;
                self.faith(&SIKH)?;
                self.faith(&CHEROKEE)?;
                self.subject_pair("SPA", "colony")?;
                self.late_forces()?;
                self.late_places()?;
                self.late_diplomatic()?;
                self.create_client_state()
            }
            Bookmark::Republic => self.france(true),
        }
    }

    // Run last in this bookmark. Accepting the setup transfers Champagne
    // to a new country and the resulting customization cannot be canceled.
    fn create_client_state(&mut self) -> Played<()> {
        self.switch("FRA")?;
        self.province(ProvinceId(186))?;
        *self.last_stop = "1789_fra_client_setup".into();
        let point = click_control(&self.tree, PROVINCE, &["client_state_button"]).map_err(|why| Stop::Failed(format!("client state button {why}")))?;
        self.click(point, Button::Left)?;
        if self.has_window("client_state_selection") {
            self.required_stop("1789_fra_client_picker", "client_state_selection")?;
            let point = click_control(&self.tree, &["client_state_selection"], &["client_creation_shield"])
                .map_err(|why| Stop::Failed(format!("new client state shield {why}")))?;
            self.click(point, Button::Left)?;
        }
        let setup = "ClientStateSetup";
        self.required_stop("1789_fra_client_setup", setup)?;
        self.require_controls(setup, &["client_state_name", "AgreeButton", "monarchy_checkbox", "republic_checkbox"])?;
        self.displayed_text(setup, "client_state_name")?;
        let confirm = "ConfirmCreateClientState";
        *self.last_stop = "1789_fra_client_confirmation".into();
        let agree = click_control(&self.tree, &[setup], &["AgreeButton"]).map_err(|why| Stop::Failed(format!("client setup agreement {why}")))?;
        self.click(agree, Button::Left)?;
        // Country creation is an ordered command. Its dialog needs a new
        // publication for the created country, even with time paused.
        let deadline = Instant::now() + UI_STEP;
        while !self.open(&[confirm]) && Instant::now() < deadline {
            self.refresh()?;
        }
        self.required_stop("1789_fra_client_confirmation", confirm)?;
        self.require_controls(confirm, &["state_name", "state_adjective", "random_flag", "symbol_right", "AgreeButton"])?;
        self.displayed_text(confirm, "state_name")?;
        self.displayed_text(confirm, "state_adjective")?;
        let accept = click_control(&self.tree, &[confirm], &["AgreeButton"]).map_err(|why| Stop::Failed(format!("client customization agreement {why}")))?;
        self.click(accept, Button::Left)?;
        self.game.check(!self.open(&[confirm]), "client customization did not close")
    }

    fn france(&mut self, republic: bool) -> Played<()> {
        let prefix = if republic { "1792_fra" } else { "1789_fra" };
        self.stop(&format!("{prefix}_hud"), HUD_FOCUS)?;
        self.tab("tab_gov")?;
        self.required_stop(&format!("{prefix}_revolution"), GOVERNMENT)?;
        // Both buttons exist throughout the revolution. A country that already
        // is the target has no claim to make. Compare hidden states as well.
        for name in ["revolution_spread_button", "claim_revolution_button"] {
            self.game.check(controls(&self.tree, &[GOVERNMENT]).any(|(_, c)| c.kind == "button" && c.name == name), format!("{prefix} missing {name}"))?;
        }
        if republic {
            self.require_controls(GOVERNMENT, &["revolutionary_zeal_value", "revolution_target_icon"])?;
        }
        self.tab("tab_military")?;
        self.required_stop(&format!("{prefix}_units"), "countrymilitaryview")?;
        self.close_country()?;
        self.province(ProvinceId(186))?;
        self.required_stop(&format!("{prefix}_client_state"), "provinceview")?;
        self.require_controls("provinceview", &["client_state_button"])?;
        if republic && click_control(&self.tree, PROVINCE, &["client_state_button"]).is_ok() {
            self.popup(&format!("{prefix}_client_picker"), PROVINCE, &["client_state_button"])?;
        }
        self.close(PROVINCE)?;
        self.open_picker(&format!("{prefix}_builder"), "topbar", "open_build_interface_button", "macro_build_interface")?;
        for (name, button) in [("land", "land_units_button"), ("ships", "navy_units_button"), ("buildings", "buildings_button")] {
            let selected =
                |tree: &NativeUiTree| controls(tree, MACRO).any(|(_, c)| c.visible && c.name == button && c.kind == "checkbox" && c.frame == Some(1));
            let id = format!("{prefix}_{name}");
            if !selected(&self.tree) {
                self.open_picker(&id, MACRO[0], button, MACRO[0])?;
            } else {
                self.required_stop(&id, MACRO[0])?;
            }
            self.game.check(selected(&self.tree), format!("{id} did not select {button}"))?;
        }
        self.close(MACRO)
    }

    fn subjects_of(&mut self, country: CountryTag, kind: &str) -> Played<Vec<CountryTag>> {
        let state: Country = self.game.ask_as_game(&CountryRequest::Get { country })?;
        let mut candidates = state
            .relations
            .iter()
            .filter(|r| {
                r.kind == RelationKind::Subject
                    && r.subject_type
                        .as_deref()
                        .is_some_and(|key| key == kind || (kind == "colony" && matches!(key, "crown_colony" | "private_enterprise" | "self_governing_colony")))
            })
            .map(|r| r.country)
            .collect::<Vec<_>>();
        candidates.sort_by_key(|tag| tag.0);
        Ok(candidates)
    }

    fn subject_pair(&mut self, lord: &str, kind: &str) -> Played<()> {
        let prefix = format!("{}_{}", self.date.ymd().0, kind);
        self.switch(lord)?;
        let country = CountryTag::parse(lord).unwrap();
        let candidates = self.subjects_of(country, kind)?;
        let subject = if kind == "colony" {
            self.pick_colony(&candidates)?
        } else {
            *candidates.first().ok_or_else(|| Stop::Failed(format!("{lord} has no {kind} on {}", self.date)))?
        };
        self.switch(&subject.to_string())?;
        let other: Country = self.game.ask_as_game(&CountryRequest::Get { country: subject })?;
        self.game.check(
            other.relations.iter().any(|r| r.kind == RelationKind::Overlord && r.country == country),
            format!("{subject} does not report {lord} as overlord"),
        )?;
        self.tab("tab_subjects")?;
        if !self.visible(SUBJECTS, "subject_overlay_bg") {
            self.try_click_control(&[SUBJECTS], &["toggle_overlord"])?;
        }
        self.required_stop(&format!("{prefix}_subject"), SUBJECTS)?;
        self.require_controls(SUBJECTS, &["subject_overlay_bg", "liberty_desire_value"])?;
        self.close_country()?;
        // The top bar always names the player. The diplomacy list also
        // contains one country_name for every unrelated country.
        let name = self.displayed_text("topbar", "PlayerNationText")?;
        self.switch(lord)?;
        self.tab("tab_subjects")?;
        self.required_stop(&format!("{prefix}_overlord"), SUBJECTS)?;
        let row = self.subject_row(&name)?;
        self.subject_interactions(&format!("{prefix}_interactions"), &row, (kind == "colony").then_some(subject))?;
        self.close(&["selected_subject_window"])?;
        self.close_country()?;
        if kind == "colony" {
            // Restore the toggle before the later French diplomacy stops.
            self.setup_command("fast_diplo")?;
        }
        Ok(())
    }

    fn subject_row(&self, name: &str) -> Played<String> {
        self.tree
            .windows
            .iter()
            .find(|w| {
                w.path.contains("subjects_listbox[")
                    && w.controls.iter().any(|c| c.name == "interactions_dropdown_button")
                    && w.controls.iter().any(|c| c.name == "name" && c.text.as_deref() == Some(name))
            })
            .map(|w| w.path.clone())
            .ok_or_else(|| Stop::Failed(format!("missing subject row for {name}")))
    }
}
