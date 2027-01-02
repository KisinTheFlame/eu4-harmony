//! Match repeated rows by the names the game offers in the player language.
//! Confirmations are inspected and declined, including after changing a choice.
use super::*;
use eu4_harmony_remote::{
    diplomacy::{AnswerKind, DiplomacyRequest, Options, Outcome},
    input::Direction,
    subjects::{SubjectInteraction, SubjectRequest},
};

const TRADE: &str = "countrytradeview";
const ACTIONS: &str = "diploaction_list[";
const ACTION: &str = "button_diploaction";
const SELECTED: &str = "selected_subject_window";
const SUBJECT_DIALOG: &str = "SubjectInteractionDialog";
const CUSTOMIZE: &str = "CustomizeColony";
const INSULT: &str = "SendInsultDiplomacyDialog";
const ENFORCE: &str = "EnforcePeaceDiplomacyDialogue";
const INTERVENE: &str = "InterveneDiplomacyDialogue";

fn has_caption(row: &NativeWindowEntry, control: &str, caption: &str) -> bool {
    row.controls.iter().any(|c| c.name == control && c.text.as_deref().map(str::trim) == Some(caption.trim()))
}

impl Tour<'_> {
    // The inspector includes clipped rows. Aim the wheel inside a visible
    // sibling and reacquire the geometry after each scroll.
    pub(super) fn reveal_row(&mut self, path: &str, button: &str) -> Played<()> {
        let (list, _) = path.rsplit_once('[').ok_or_else(|| Stop::Failed(format!("not a list row: {path}")))?;
        let siblings = |w: &&NativeWindowEntry| w.path.rsplit_once('[').is_some_and(|(prefix, _)| prefix == list);
        let count = self.tree.windows.iter().filter(siblings).count();
        for _ in 0..=count {
            match click_control(&self.tree, &[path], &[button]) {
                Ok(_) => return Ok(()),
                Err("disabled") => return Err(Stop::Failed(format!("{} disabled {path}/{button}", self.last_stop))),
                _ => {}
            }
            let bounds = client_bounds(&self.tree);
            let mut anchor = None;
            let mut target = None;
            for (i, row) in self.tree.windows.iter().filter(siblings).enumerate() {
                if row.path == path {
                    target = Some(i);
                }
                for c in row.controls.iter().filter(|c| c.name == button && c.visible) {
                    let Some(r) = c.screen_rect.filter(|r| anchor.is_none_or(|(_, h, _)| h < r.h)) else { continue };
                    let Some(point) = center(r, bounds) else { continue };
                    anchor = Some((i, r.h, point));
                }
            }
            let (Some(target), Some((i, _, Point { x, y }))) = (target, anchor) else { break };
            if i == target {
                break;
            }
            let direction = if i < target { Direction::Down } else { Direction::Up };
            let () = ask_ui(self.game, &InputRequest::Scroll { x, y, direction, amount: Some(1), modifiers: None, scale: None })?;
            self.refresh()?;
        }
        Err(Stop::Failed(format!("{} could not reach {path}/{button}", self.last_stop)))
    }

    pub(super) fn pick_colony(&mut self, candidates: &[CountryTag]) -> Played<CountryTag> {
        // Lift the bookmark's declaration restriction without advancing time,
        // and seed a conquest casus belli against Portuguese Brazil on day 0
        // when dynamic monthly CB evaluation has not run yet.
        self.setup_command("cash 10000")?;
        self.setup_command("fast_diplo")?;
        let bahia: Box<eu4_harmony_remote::provinces::ProvinceSnapshot> =
            self.game.ask_as_game(&eu4_harmony_remote::provinces::ProvinceRequest::Get { province: ProvinceId(756) })?;
        let brazil = bahia.owner.ok_or_else(|| Stop::Failed("Bahia has no owner on 1789.7.14".into()))?;
        for &subject in candidates {
            let mut options: Vec<SubjectInteraction> = self.game.ask(&SubjectRequest::Options { subject })?;
            let can = |opts: &[SubjectInteraction], key: &str| opts.iter().any(|o| o.interaction == key && o.choice.can);
            if can(&options, "change_colonial_type") && can(&options, "customize_subject") && can(&options, "upgrade_subject_type") {
                if !can(&options, "start_colonial_war") {
                    self.setup_command(&format!("add_claim 756 {subject}"))?;
                    self.setup_command(&format!("add_cb cb_conquest {brazil} {subject}"))?;
                    options = self.game.ask(&SubjectRequest::Options { subject })?;
                }
                if can(&options, "start_colonial_war") {
                    return Ok(subject);
                }
            }
        }
        Err(Stop::Failed(format!("no colony allows type change, customization, upgrade and colonial war among {candidates:?}")))
    }

    pub(super) fn subject_interactions(&mut self, id: &str, row: &str, colony: Option<CountryTag>) -> Played<()> {
        self.reveal_row(row, "interactions_dropdown_button")?;
        self.open_picker(id, row, "interactions_dropdown_button", SELECTED)?;
        let Some(subject) = colony else { return Ok(()) };
        let options: Vec<SubjectInteraction> = self.game.ask(&SubjectRequest::Options { subject })?;
        self.colonial_dialog(&options, "change_colonial_type", Some("1789_spa_colony_selected"))?;
        self.colonial_dialog(&options, "customize_subject", None)?;
        self.colonial_dialog(&options, "upgrade_subject_type", Some("1789_spa_upgrade_selected"))?;
        self.colonial_dialog(&options, "start_colonial_war", Some("1789_spa_colonial_war_selected"))
    }

    fn colonial_dialog(&mut self, options: &[SubjectInteraction], key: &str, selection: Option<&str>) -> Played<()> {
        let id = format!("1789_spa_{key}");
        *self.last_stop = id.clone();
        let window = if selection.is_some() { SUBJECT_DIALOG } else { CUSTOMIZE };
        let option = options.iter().find(|o| o.interaction == key && o.choice.can).ok_or_else(|| Stop::Failed(format!("{key} unavailable")))?;
        let path = self
            .tree
            .windows
            .iter()
            .find(|w| matches_window(w, &[SELECTED]) && w.path.contains("/list[") && has_caption(w, "name", &option.name))
            .ok_or_else(|| Stop::Failed(format!("missing {key} row")))?
            .path
            .clone();
        self.reveal_row(&path, "interact_button")?;
        self.open_picker(&id, &path, "interact_button", window)?;
        self.require_controls(window, &["AgreeButton", "DeclineButton"])?;
        if let Some(selected) = selection {
            let rows = self.populated_rows(window, "list")?;
            self.require_controls(&rows, &["country_flag", "info_text", "interact_button"])?;
            *self.last_stop = selected.into();
            let row = self.click_enabled_row(window, "list", "interact_button")?;
            self.required_stop(selected, window)?;
            self.game.check(
                controls(&self.tree, &[&row]).any(|(_, c)| c.name == "interact_button" && c.frame == Some(1))
                    && click_control(&self.tree, &[window], &["AgreeButton"]).is_ok(),
                format!("{key} selection did not enable agreement"),
            )?;
        } else {
            self.require_controls(window, &["GotoButton", "state_name", "state_adjective"])?;
            self.displayed_text(window, "state_name")?;
            self.displayed_text(window, "state_adjective")?;
        }
        self.close(&[window])?;
        self.require_window(SELECTED)
    }

    // Category order depends on the two countries. Expand categories in
    // display order and only ever click an action by its localized title.
    fn diplomatic_dialog(&mut self, options: &Options, key: &str, id: &str, dialog: &str) -> Played<()> {
        *self.last_stop = id.into();
        self.require_window(DIPLO[0])?;
        let action = options.actions.iter().find(|a| a.key == key).ok_or_else(|| Stop::Failed(format!("{key} absent for {}", options.country)))?;
        self.game.check(action.choice.can, format!("{key} unavailable for {}: {:?}", options.country, action.choice.reasons))?;
        if !self.open(&[ACTIONS]) {
            self.try_click_control(DIPLO, &["show_diploactions"])?;
        }
        let mut categories = 0;
        loop {
            let rows = self.tree.windows.iter().filter(|w| matches_window(w, &[ACTIONS]));
            if let Some(row) = rows.clone().find(|w| has_caption(w, ACTION, &action.name)) {
                let path = row.path.clone();
                self.reveal_row(&path, ACTION)?;
                self.open_picker(id, &path, ACTION, dialog)?;
                return self.require_controls(dialog, &["AgreeButton", "DeclineButton"]);
            }
            let Some(group) = rows.filter(|w| w.controls.iter().any(|c| c.name == "expand")).nth(categories) else {
                return Err(Stop::Failed(format!("{id}: missing {key} in the diplomatic action list")));
            };
            let path = group.path.clone();
            self.reveal_row(&path, ACTION)?;
            let point = click_control(&self.tree, &[&path], &[ACTION]).map_err(|why| Stop::Failed(format!("{path}: {why}")))?;
            self.click(point, Button::Left)?;
            categories += 1;
        }
    }

    fn embargo(&mut self, country: CountryTag) -> Played<()> {
        let result: Outcome = self.game.ask(&DiplomacyRequest::Embargo { country })?;
        self.game.check(result.answer == AnswerKind::Done, format!("embargo against {country}: {:?}", result.answer))?;
        self.refresh()?;
        self.dismiss_menu()
    }

    pub(super) fn early_diplomatic(&mut self) -> Played<()> {
        // Naxos already transfers half its trade power to Venice in the save.
        // The two embargoes leave a Venetian diplomat free to address the Mamluks.
        self.switch("MAM")?;
        let mamluks = self.displayed_text("topbar", "PlayerNationText")?;
        self.embargo(CountryTag(*b"VEN"))?;
        self.switch("VEN")?;
        self.setup_command("prestige 50")?;
        self.embargo(CountryTag(*b"GEN"))?;
        self.tab("tab_trade")?;
        self.required_stop("1444_ven_trade_shields", TRADE)?;
        for list in ["trade_our_embargoes_list", "trade_embargoes_on_us_list", "transferring_trade_list"] {
            let rows = self.populated_rows(TRADE, list)?;
            self.require_controls(&rows, &["shield"])?;
            self.game.check(!self.visible(TRADE, &list.replace("_list", "_none")), format!("{list} still shows its empty label"))?;
        }
        self.open_picker("1444_ven_mamluks", "trade_embargoes_on_us_list[0]", "shield", DIPLO[0])?;
        self.game.check(self.displayed_text(DIPLO[0], "label_nation")? == mamluks, "embargo shield did not open the Mamluks")?;
        let options: Options = self.game.ask(&DiplomacyRequest::Options { country: CountryTag(*b"MAM") })?;
        self.diplomatic_dialog(&options, "insultaction", "1444_ven_insult", INSULT)?;
        self.require_controls(INSULT, &["scornful", "scornful_button_text", "scornful_effect_text"])?;
        self.game.check(!self.visible(INSULT, "scornful_text"), "insult was already scornful")?;
        self.open_picker("1444_ven_scornful", INSULT, "scornful", INSULT)?;
        self.displayed_text(INSULT, "scornful_text")?;
        self.require_controls(INSULT, &["scornful_enemies_text", "scornful_random", "scornful_back"])?;
        self.require_controls(&self.populated_rows(INSULT, "scornful_enemies")?, &["EnemyShield"])?;
        self.close(&[INSULT])?;
        self.close_country()
    }

    pub(super) fn late_diplomatic(&mut self) -> Played<()> {
        // Portugal has held Goa in a trade company since 1510.
        self.switch("POR")?;
        self.tab("tab_subjects")?;
        self.required_stop("1789_por_trade_companies", SUBJECTS)?;
        let company = self
            .tree
            .windows
            .iter()
            .find(|w| w.path.contains("subjects_listbox[") && w.controls.iter().any(|c| c.name == "subject_company_icon"))
            .ok_or_else(|| Stop::Failed("no Portuguese trade company".into()))?;
        self.require_controls(&company.path, &["flag", "subject_company_icon", "name", "income", "icon_strong_merchant", "promote_investments_button"])?;

        // On July 14 the Ottomans have one war, against Russia and Austria.
        // Use inland Ankara to avoid the strait and fleets at Constantinople.
        self.switch("TUR")?;
        let ottomans = self.displayed_text("topbar", "PlayerNationText")?;
        self.switch("FRA")?;
        // Even before selecting the opponent, enforce peace checks whether
        // France could declare war. Lift the first 30 days' restriction for
        // this visit without advancing the paused bookmark.
        self.setup_command("fast_diplo")?;
        self.right_click_province(ProvinceId(326))?;
        self.game.check(self.displayed_text(DIPLO[0], "label_nation")? == ottomans, "Ankara did not open Ottoman diplomacy")?;
        let options: Options = self.game.ask(&DiplomacyRequest::Options { country: CountryTag(*b"TUR") })?;
        self.diplomatic_dialog(&options, "enforce_peace", "1789_fra_enforce_peace", ENFORCE)?;
        let enemies = self.populated_rows(ENFORCE, "enemieslist")?;
        let opponent = self.displayed_text(&enemies, "name")?;
        self.open_picker("1789_fra_enforce_selected", &enemies, "shield", ENFORCE)?;
        self.require_controls(ENFORCE, &["againstshield"])?;
        self.game.check(self.displayed_text(ENFORCE, "againstname")? == opponent, "wrong enforce peace opponent")?;
        self.close(&[ENFORCE])?;

        self.diplomatic_dialog(&options, "intervene_in_war", "1789_fra_intervene", INTERVENE)?;
        let wars = self.populated_rows(INTERVENE, "warslist")?;
        self.require_controls(&wars, &["shield"])?;
        self.require_controls(INTERVENE, &["warname", "warscorevalue", "wargoal", "wargoal_progress", "wargoal_progress_frame"])?;
        self.displayed_text(INTERVENE, "warname")?;
        for side in ["allieslist", "enemieslist"] {
            self.require_controls(&self.populated_rows(INTERVENE, side)?, &["shield", "name", "leader"])?;
        }
        self.open_picker("1789_fra_intervene_cleared", &wars, "shield", INTERVENE)?;
        self.game.check(!self.visible(INTERVENE, "warname") && !self.open(&["allieslist[", "enemieslist["]), "intervention war was not deselected")?;
        self.close(&[INTERVENE])?;
        self.close_country()?;
        self.setup_command("fast_diplo")
    }
}
