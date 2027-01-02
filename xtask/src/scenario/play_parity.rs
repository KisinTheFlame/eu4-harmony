//! Dynamic A/B differential parity between the single-thread reference path and
//! the three-thread architecture across live map army micro, movement arrows
//! and 3D unit facing, unpaused war and monthly ticks, peace negotiation,
//! observe-mode country-in-view transitions, and post-return single-player
//! country selection setup.
use super::{
    logs::Mark,
    ui_parity::{
        animations_settled, ask_ui, capture_first_resolved_tree, capture_immediate_tree, capture_settled_tree, capture_visual_roi, center, click_control,
        client_bounds, controls, diff_runs, hover_targets, map_center, map_terrain_candidates, matches_window, move_to, neutral_point, pulsing_masked_rects,
        sample_tooltips, sample_transition, settle_questions, window_subtree_bounds, Capture, Failures, HangRecord, Ledger, Note, Point, Record, Run,
        VisualRoi, THREE_THREAD, UI_STEP, VANILLA,
    },
    visual, Build, Game, Parameter, Parameters, Played, Stop, TypedScenario,
};
use eu4_harmony_logging::CORE;
use eu4_harmony_remote::{
    armies::{Army, ArmyKind, ArmyRequest},
    camera::{Camera, CameraRequest},
    countries::{Country, CountryRequest},
    diplomacy::{DiplomacyRequest, Options as DiploOptions},
    input::{Button, InputRequest, Keys},
    menu::MenuRequest,
    native_ui::{NativeUiTree, ScreenRect},
    provinces::{Neighbor, Province, ProvinceKind, ProvinceRequest},
    questions::{Question, QuestionRequest},
    session::Session,
    time::{Stop as AdvanceStop, Time, TimeRequest},
    CountryTag, Date, ProvinceId,
};
use std::{
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

pub struct PlayParity;

const MOD_NAME: &str = "qa-play-parity";
const EXT_BUTTON: &str = "eu4harmony_qa_play_parity_unit_sync_button";
const EXT_WINDOW: &str = "eu4harmony_qa_play_parity_army_sync";
const HUD_FOCUS: &[&str] = &["topbar", "speed_controls", "menubar", "floating_buttons", "outliner", "alerts"];
const UNIT: &[&str] = &["single_unitpanel", "multi_unitpanel", "unitpanel", "actual"];
const DIPLO: &[&str] = &["countrydiplomacyview"];

impl TypedScenario for PlayParity {
    type Record = Record;

    fn name(&self) -> &'static str {
        "play-parity"
    }

    fn about(&self) -> &'static str {
        "compare map unit micro, movement arrows and 3D facing, live unpaused war and peace negotiation, observe-mode country switches, and post-return setup map rendering between vanilla single-thread and the three-thread architecture"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn minutes(&self) -> u32 {
        5
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![crate::repo().join("xtask/src/scenario/mods").join(MOD_NAME)]
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[
            Parameter {
                name: "enforce",
                default: "true",
                about:
                    "fail when any window, control, Z-order, transition, tooltip, or visual region discrepancy is found between vanilla and three-thread mode",
            },
            Parameter { name: "max_hovers", default: "8", about: "maximum visible controls hovered per stop for tooltip comparison" },
        ]
    }

    fn play_record(&self, game: &mut Game, parameters: &Parameters, record: &mut Record) -> Played<()> {
        let user = game.user()?;
        let mut ledger = Ledger {
            title: Some("Play parity"),
            file_stem: Some("play-parity-ledger"),
            game_dir: game.game_dir().ok().map(Path::to_path_buf),
            enforce: parameters.flag("enforce")?,
            max_hovers: parameters.number("max_hovers")? as usize,
            ..Default::default()
        };
        let mut reference_hints = PlayHints::default();
        let mut result = play_run(game, ("vanilla", VANILLA), ledger.max_hovers, &mut ledger.vanilla, &mut ledger.failures, &mut reference_hints, false);
        if result.is_ok() {
            let mark = Mark::of(&user);
            result =
                play_run(game, ("three_thread", THREE_THREAD), ledger.max_hovers, &mut ledger.three_thread, &mut ledger.failures, &mut reference_hints, true);
            ledger.audit(mark.messages(&user.core_log(), CORE));
        }
        ledger.interrupted_run = result.as_ref().err().map(|why| format!("{why:?}"));
        ledger.discrepancies = diff_runs(&ledger.vanilla, &ledger.three_thread);
        let latest = crate::repo().join("target").join("scenarios").join("play-parity-latest");
        *record = ledger.summary(&latest);
        let kept = ledger.write(&user.logs());
        let stable = ledger.write(&latest);
        kept.and(stable)?;
        result?;
        ledger.check(record)
    }

    fn report_record(&self, r: &Record) -> Vec<String> {
        r.report_lines()
    }
}

/// Deterministic coordinates and target selections recorded on the vanilla
/// reference pass so the three-thread pass issues identical single-shot inputs.
#[derive(Default)]
struct PlayHints {
    move_order: Option<(ProvinceId, Point)>,
    war_open: Option<(CountryTag, ProvinceId, Point)>,
    tim_click: Option<Point>,
    sea_clear: Option<(ProvinceId, Point)>,
}

fn play_run(
    game: &mut Game,
    (mode, options): (&'static str, &str),
    max_hovers: usize,
    run: &mut Run,
    failures: &mut Failures,
    hints: &mut PlayHints,
    replay: bool,
) -> Played<()> {
    game.options(Some(options.into()));
    game.restart_with_seed(Some(111444))?;
    let mut last_stop = String::from("play_01_opening_hud");
    let outcome = (|| -> Played<()> {
        let tur = CountryTag(*b"TUR");
        let started: Session = game.ask(&MenuRequest::Start { country: Some(tur) })?;
        game.check(started.player == Some(tur) && !started.observing, format!("expected Ottomans start, got {started:?}"))?;
        let () = ask_ui(game, &TimeRequest::Pause {})?;
        settle_questions(game)?;
        let tree = capture_settled_tree(game, mode, &last_stop, failures)?;
        let mut driver = Driver {
            game,
            mode,
            run,
            tree,
            max_hovers,
            notes: Vec::new(),
            pending_transitions: Vec::new(),
            pending_visual_rois: Vec::new(),
            failures,
            last_stop: &mut last_stop,
        };
        driver.dismiss_popups()?;
        driver.stop("play_01_opening_hud", HUD_FOCUS)?;

        driver.act1_army_micro(hints, replay)?;
        driver.act2_live_war_and_peace(hints, replay)?;
        driver.act3_observe_tag_and_menu_return(hints, replay)
    })();
    match outcome {
        Ok(()) => {
            game.end();
            Ok(())
        }
        Err(Stop::Hung(reason) | Stop::Crashed(reason)) => {
            failures.process_hangs.push(HangRecord { mode, save: "1444_TUR", stop_id: last_stop, reason });
            game.end();
            Ok(())
        }
        Err(Stop::Failed(reason)) => {
            game.end();
            Err(Stop::Failed(format!("{mode} {last_stop}: {reason}")))
        }
        Err(other) => {
            game.end();
            Err(other)
        }
    }
}

struct Driver<'a> {
    game: &'a mut Game,
    mode: &'static str,
    run: &'a mut Run,
    tree: NativeUiTree,
    max_hovers: usize,
    notes: Vec<Note>,
    pending_transitions: Vec<super::ui_parity::TransitionSample>,
    pending_visual_rois: Vec<VisualRoi>,
    failures: &'a mut Failures,
    last_stop: &'a mut String,
}

impl Driver<'_> {
    fn refresh(&mut self) -> Played<()> {
        self.tree = capture_settled_tree(self.game, self.mode, self.last_stop, self.failures)?;
        Ok(())
    }

    fn open(&self, windows: &[&str]) -> bool {
        self.tree.windows.iter().any(|w| w.open && matches_window(w, windows))
    }

    fn has_window(&self, name: &str) -> bool {
        self.tree.windows.iter().any(|w| w.open && (w.name == name || w.path.rsplit('/').next() == Some(name)))
    }

    fn wait_for(&mut self, what: &str, mut pred: impl FnMut(&mut Self) -> bool) -> Played<()> {
        let deadline = Instant::now() + UI_STEP;
        while !pred(self) {
            if Instant::now() >= deadline {
                return Err(Stop::Failed(format!("{} timed out waiting for {what}", self.last_stop)));
            }
            self.refresh()?;
        }
        Ok(())
    }

    fn key(&mut self, keys: &str) -> Played<()> {
        let () = ask_ui(self.game, &InputRequest::Key { keys: Keys::parse(keys).map_err(Stop::Failed)?, repeat: None })?;
        self.refresh()
    }

    fn click(&mut self, Point { x, y }: Point, button: Button) -> Played<()> {
        let () = ask_ui(self.game, &InputRequest::Click { x, y, button: Some(button), count: None, modifiers: None, scale: None })?;
        self.refresh()
    }

    fn ctrl_click(&mut self, Point { x, y }: Point, button: Button) -> Played<()> {
        let modifiers = Some(Keys::parse("ctrl").map_err(Stop::Failed)?);
        let () = ask_ui(self.game, &InputRequest::Click { x, y, button: Some(button), count: None, modifiers, scale: None })?;
        self.refresh()
    }

    fn look(&mut self, province: ProvinceId, height: u32) -> Played<()> {
        let _: Camera = ask_ui(self.game, &CameraRequest::LookAt { province: Some(province), x: None, y: None, glide: Some(false) })?;
        let _: Camera = ask_ui(self.game, &CameraRequest::Zoom { height })?;
        self.refresh()
    }

    fn dismiss_popups(&mut self) -> Played<()> {
        for _ in 0..48 {
            let bounds = client_bounds(&self.tree);
            let modal = self
                .tree
                .windows
                .iter()
                .filter(|w| w.open && w.relation == "root")
                .filter_map(|w| {
                    let (buttons, allow_esc, allow_enter): (&[&str], bool, bool) = match w.name.as_str() {
                        "startup_screen" | "startupscreen" | "country_history" | "country_history_window" => {
                            (&["close_button", "closebutton", "close"], true, false)
                        }
                        "DefaultPopup"
                        | "DefaultInfoDialog"
                        | "ShieldedInformationDialog"
                        | "EndOfLandCombatPopup"
                        | "EndOfLandCombatCompactPopup"
                        | "EndOfNavalCombatPopup"
                        | "EndOfWarPopup" => (&["AgreeButton", "CenterOK", "OKButton", "close_button", "close"], false, true),
                        "menu" | "menu_panel" => (&["menu_resume_button", "back_button", "close_button"], true, false),
                        _ => return None,
                    };
                    let pt = buttons.iter().find_map(|&name| {
                        w.controls
                            .iter()
                            .find(|c| c.visible && c.disabled != Some(true) && c.name == name)
                            .and_then(|c| c.screen_rect)
                            .and_then(|r| center(r, bounds))
                    });
                    Some((w.draw_rank.unwrap_or(0), w.name.clone(), pt, allow_esc, allow_enter))
                })
                .max_by_key(|(rank, _, _, _, _)| *rank);
            let Some((_, name, pt, allow_esc, allow_enter)) = modal else { break };
            let before = self.tree.windows.iter().filter(|w| w.open && w.name == name).count();
            if let Some(pt) = pt {
                self.click(pt, Button::Left)?;
                if self.tree.windows.iter().filter(|w| w.open && w.name == name).count() < before {
                    continue;
                }
            }
            if allow_enter {
                self.key("return")?;
            } else if allow_esc {
                self.key("escape")?;
            } else {
                break;
            }
            if self.tree.windows.iter().filter(|w| w.open && w.name == name).count() >= before {
                break;
            }
        }
        Ok(())
    }

    fn close(&mut self, windows: &[&str]) -> Played<()> {
        if self.open(windows) {
            let names = ["DeclineButton", "CancelButton", "cancel", "close_button", "closebutton", "close", "eu4h_close", "back_button"];
            if let Ok(pt) = click_control(&self.tree, windows, &names) {
                self.click(pt, Button::Left)?;
            }
            if self.open(windows) {
                self.key("escape")?;
            }
            self.dismiss_popups()?;
        }
        Ok(())
    }

    fn deselect_units(&mut self) -> Played<()> {
        for _ in 0..4 {
            if !self.open(UNIT) {
                break;
            }
            if let Ok(pt) = click_control(&self.tree, &["multi_unitpanel"], &["deselect_all", "remove_unit_from_selection_button"]) {
                self.click(pt, Button::Left)?;
            } else {
                self.key("escape")?;
            }
            self.dismiss_popups()?;
        }
        Ok(())
    }

    fn ui_masks(&self) -> Vec<ScreenRect> {
        ui_control_masks(&self.tree)
    }

    fn record_map_center_roi(&mut self, name: &str, channel_threshold: u32, max_diff_ratio: f64) -> Played<()> {
        let (cw, ch) = client_bounds(&self.tree);
        let rect = ScreenRect { x: (cw * 3 / 8) as i32, y: (ch * 2 / 8) as i32, w: (cw * 2 / 8) as i32, h: (ch * 3 / 8) as i32 };
        let roi = capture_visual_roi(self.game, &self.tree, name, rect, self.ui_masks(), channel_threshold, max_diff_ratio)?;
        self.pending_visual_rois.push(roi);
        Ok(())
    }

    fn record_window_roi(&mut self, name: &str, windows: &[&str], channel_threshold: u32, max_diff_ratio: f64) -> Played<()> {
        let rect = self
            .tree
            .windows
            .iter()
            .filter(|w| w.open && matches_window(w, windows))
            .filter_map(|w| window_subtree_bounds(&self.tree.windows, &w.path))
            .reduce(|a, b| {
                let left = a.x.min(b.x);
                let top = a.y.min(b.y);
                let right = (a.x + a.w).max(b.x + b.w);
                let bottom = (a.y + a.h).max(b.y + b.h);
                ScreenRect { x: left, y: top, w: right - left, h: bottom - top }
            });
        if let Some(rect) = rect {
            let roi = capture_visual_roi(self.game, &self.tree, name, rect, Vec::new(), channel_threshold, max_diff_ratio)?;
            self.pending_visual_rois.push(roi);
        }
        Ok(())
    }

    fn stop(&mut self, id: &str, focus: &[&str]) -> Played<()> {
        *self.last_stop = id.into();
        let clock: Time = ask_ui(self.game, &TimeRequest::Get {})?;
        self.game.check(clock.paused, format!("expected paused clock at {id}, got {clock:?}"))?;
        let session = self.game.session()?;
        let player = session.player;
        let targets = hover_targets(&self.tree, focus, self.max_hovers);
        let tooltips = sample_tooltips(self.game, targets)?;
        move_to(self.game, neutral_point(&self.tree))?;
        let capture = Capture {
            player,
            date: clock.date,
            navigation: std::mem::take(&mut self.notes),
            settled_timed_out: !self.tree.settled || !animations_settled(&self.tree),
            transitions: std::mem::take(&mut self.pending_transitions),
            visual_rois: std::mem::take(&mut self.pending_visual_rois),
            tree: self.tree.clone(),
            tooltips,
        };
        self.game.check(self.run.insert(id.into(), capture).is_none(), format!("duplicate play-parity stop {id}"))
    }

    fn advance_to_date(&mut self, goal: Date) -> Played<()> {
        for _ in 0..240 {
            let () = ask_ui(self.game, &TimeRequest::Pause {})?;
            settle_questions(self.game)?;
            let now: Time = ask_ui(self.game, &TimeRequest::Get {})?;
            let remaining = (goal.0 - now.date.0).div_euclid(24);
            if remaining <= 0 {
                self.game.check(now.date == goal, format!("overshot target date {goal}: landed on {}", now.date))?;
                self.refresh()?;
                self.dismiss_popups()?;
                settle_questions(self.game)?;
                return self.refresh();
            }
            let advanced = self.game.advance(remaining as u32)?;
            match advanced.stopped {
                AdvanceStop::Date | AdvanceStop::Paused => {}
                AdvanceStop::Question => {
                    let questions: Vec<Question> = ask_ui(self.game, &QuestionRequest::List {})?;
                    for q in questions {
                        if let Some(first) = q.options.first() {
                            let _ = self.game.try_ask::<()>(&QuestionRequest::Answer { question: q.id, option: first.option }, UI_STEP)?;
                        }
                    }
                }
                AdvanceStop::Session | AdvanceStop::MainMenu => {
                    return Err(Stop::Failed(format!("unexpected session stop while advancing to {goal}: {}", advanced.reason)));
                }
            }
        }
        Err(Stop::Failed(format!("failed to reach target date {goal}")))
    }

    fn find_unit_badge_center(&self) -> Option<Point> {
        let bounds = client_bounds(&self.tree);
        let center_pt = map_center(&self.tree);
        self.tree
            .windows
            .iter()
            .filter(|w| w.open && w.name == "unit_mapicon")
            .filter_map(|w| {
                let pt = w
                    .controls
                    .iter()
                    .filter(|c| c.visible && matches!(c.name.as_str(), "unit_panel_bg" | "unit_strength" | "shield"))
                    .find_map(|c| c.screen_rect.and_then(|r| center(r, bounds)))
                    .or_else(|| window_subtree_bounds(&self.tree.windows, &w.path).and_then(|r| center(r, bounds)))?;
                let dist_sq = (pt.x as i64 - center_pt.x as i64).pow(2) + (pt.y as i64 - center_pt.y as i64).pow(2);
                Some((dist_sq, pt))
            })
            .min_by_key(|(d, _)| *d)
            .map(|(_, pt)| pt)
    }

    fn act1_army_micro(&mut self, hints: &mut PlayHints, replay: bool) -> Played<()> {
        let armies: Vec<Army> = ask_ui(self.game, &ArmyRequest::List {})?;
        let mover = armies
            .iter()
            .find(|a| a.kind == ArmyKind::Army && a.province.is_some() && a.regiments >= 2)
            .cloned()
            .ok_or_else(|| Stop::Failed("Ottomans have no starting land army with >= 2 regiments".into()))?;
        let army_prov = mover.province.unwrap();

        // 1a. Direct single left-click on the map army counter/badge (must NOT enter marquee drag mode).
        self.look(army_prov, 150)?;
        let badge_pt = self.find_unit_badge_center().ok_or_else(|| Stop::Failed(format!("no visible unit_mapicon badge at province {}", army_prov.0)))?;
        let () =
            ask_ui(self.game, &InputRequest::Click { x: badge_pt.x, y: badge_pt.y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
        let immediate_badge = capture_first_resolved_tree(self.game)?;
        self.pending_transitions.extend(sample_transition(&immediate_badge, "badge_click_select", &["single_unitpanel", "provinceview"]));
        self.refresh()?;
        self.game.check(
            self.has_window("single_unitpanel") && !self.has_window("provinceview"),
            "direct left-click on unit_mapicon badge did not cleanly select single_unitpanel",
        )?;
        self.stop("play_02_badge_click_select", &["single_unitpanel"])?;

        // 1b. Split army -> verify Harmony extension window (`eu4harmony_qa_play_parity_army_sync`) count updates ->
        // marquee drag-select both halves -> merge them back -> verify extension count returns to baseline.
        let sync_btn = click_control(&self.tree, &["single_unitpanel"], &[EXT_BUTTON, "unit_sync_button"])
            .map_err(|w| Stop::Failed(format!("spliced {EXT_BUTTON} on single_unitpanel: {w}")))?;
        self.click(sync_btn, Button::Left)?;
        self.wait_for("extension army_sync window", |d| d.open(&[EXT_WINDOW]))?;
        self.stop("play_03_ext_sync_before_split", &["single_unitpanel", EXT_WINDOW])?;

        let before_count = controls(&self.tree, &[EXT_WINDOW]).find(|(_, c)| c.name == "w_count").and_then(|(_, c)| c.text.clone()).unwrap_or_default();
        let split_btn = click_control(&self.tree, &["multi_unitpanel", "actual", "single_unitpanel"], &["newunitbutton02"])
            .map_err(|w| Stop::Failed(format!("unitpanel split button: {w}")))?;
        self.click(split_btn, Button::Left)?;
        self.wait_for("army split + extension count sync", |d| {
            d.has_window("single_unitpanel")
                && controls(&d.tree, &[EXT_WINDOW]).find(|(_, c)| c.name == "w_count").and_then(|(_, c)| c.text.as_deref()) != Some(before_count.as_str())
        })?;
        self.stop("play_04_army_split_synced", &["single_unitpanel", EXT_WINDOW])?;

        // 1c. Marquee drag-select both split armies on the map, then merge them back via `mergebutton`.
        self.look(army_prov, 170)?;
        let (cw, ch) = client_bounds(&self.tree);
        let (cx, cy) = (cw / 2, ch / 2);
        let () = ask_ui(
            self.game,
            &InputRequest::Drag {
                from_x: cx.saturating_sub(cw / 10),
                from_y: cy.saturating_sub(ch / 10),
                to_x: cx + cw / 10,
                to_y: cy + ch / 10,
                button: Some(Button::Left),
                modifiers: None,
                scale: None,
            },
        )?;
        self.refresh()?;
        self.game.check(
            !self.has_window("single_unitpanel") && self.tree.windows.iter().any(|w| w.open && w.path.contains("multi_unitpanel/unitlist[1]")),
            "marquee drag-selection did not select both split armies into multi_unitpanel",
        )?;
        self.stop("play_05_marquee_multi_select", &["multi_unitpanel", EXT_WINDOW])?;

        let merge_btn = click_control(&self.tree, &["multi_unitpanel"], &["mergebutton", "mergeunitbutton"])
            .map_err(|w| Stop::Failed(format!("multi_unitpanel merge button: {w}")))?;
        self.click(merge_btn, Button::Left)?;
        self.wait_for("army merge + extension count sync", |d| {
            d.has_window("single_unitpanel")
                && !d.tree.windows.iter().any(|w| w.open && w.path.contains("multi_unitpanel/unitlist[1]"))
                && controls(&d.tree, &[EXT_WINDOW]).find(|(_, c)| c.name == "w_count").and_then(|(_, c)| c.text.as_deref()) == Some(before_count.as_str())
        })?;
        self.stop("play_06_army_merged_synced", &["single_unitpanel", EXT_WINDOW])?;
        self.close(&[EXT_WINDOW])?;
        self.game.check(self.has_window("single_unitpanel"), "closing extension window unexpectedly deselected single_unitpanel")?;

        // 1d. Right-click movement order: center camera on an adjacent walkable province so both the
        // selected army and destination sit inside the central map ROI, then compare immediate post-order
        // frame + settled frame (movement arrow without 1-frame flicker + 3D unit model facing).
        let selected_army = ask_ui::<Vec<Army>>(self.game, &ArmyRequest::List {})?
            .into_iter()
            .find(|a| a.kind == ArmyKind::Army && a.province == Some(army_prov))
            .ok_or_else(|| Stop::Failed("selected army missing before movement order".into()))?;

        let arrow_rect = ScreenRect { x: (cw / 4) as i32, y: (ch / 4) as i32, w: (cw / 2) as i32, h: (ch / 2) as i32 };
        let attempts: Vec<(ProvinceId, Vec<Point>)> = if replay {
            let (prov, pt) = hints.move_order.ok_or_else(|| Stop::Failed("missing recorded vanilla move_order".into()))?;
            self.look(prov, 130)?;
            vec![(prov, vec![pt])]
        } else {
            let mut neighbors: Vec<Neighbor> = ask_ui(self.game, &ProvinceRequest::Neighbors { province: army_prov })?;
            neighbors.sort_by_key(|n| (n.strait, n.province != ProvinceId(4705), n.province != ProvinceId(1764), n.province != ProvinceId(2750), n.province.0));
            let mut tries = Vec::new();
            for n in neighbors {
                if let Ok(route) = self.game.try_ask::<Vec<ProvinceId>>(&ArmyRequest::RouteTo { army: selected_army.id, province: n.province }, UI_STEP)? {
                    if !route.is_empty() {
                        self.look(n.province, 130)?;
                        let pts: Vec<Point> = map_terrain_candidates(&self.tree).into_iter().take(5).collect();
                        tries.push((n.province, pts));
                    }
                }
            }
            tries
        };

        let mut moved = None;
        'outer: for (dest_prov, candidates) in attempts {
            self.look(dest_prov, 130)?;
            for target_pt in candidates {
                if !self.has_window("single_unitpanel") {
                    self.look(army_prov, 130)?;
                    let badge = self.find_unit_badge_center().ok_or_else(|| Stop::Failed("lost unit badge before movement retry".into()))?;
                    self.click(badge, Button::Left)?;
                    self.look(dest_prov, 130)?;
                }
                move_to(self.game, neutral_point(&self.tree))?;
                sleep(Duration::from_millis(60));
                let pre_move_frame = visual::capture(self.game, None)?;
                let () = ask_ui(
                    self.game,
                    &InputRequest::Click { x: target_pt.x, y: target_pt.y, button: Some(Button::Right), count: None, modifiers: None, scale: None },
                )?;
                let immediate_move_tree = capture_immediate_tree(self.game)?;
                let immediate_move_frame = visual::capture(self.game, None)?;
                self.refresh()?;
                let ordered_army: Army = ask_ui(self.game, &ArmyRequest::Get { army: selected_army.id })?;
                if !ordered_army.route.is_empty() {
                    if !replay {
                        hints.move_order = Some((dest_prov, target_pt));
                    }
                    moved = Some((target_pt, pre_move_frame, immediate_move_tree, immediate_move_frame));
                    break 'outer;
                }
            }
        }
        let (_target_pt, pre_move_frame, immediate_move_tree, immediate_move_frame) = moved.ok_or_else(|| {
            let roots: Vec<&str> =
                self.tree.windows.iter().filter(|w| w.open && w.relation == "root" && !w.name.ends_with("_mapicon")).map(|w| w.name.as_str()).collect();
            Stop::Failed(format!("right-clicking neighbor provinces did not assign a movement route to army {} (open roots: {roots:?})", selected_army.id.0))
        })?;
        self.pending_transitions.extend(sample_transition(&immediate_move_tree, "army_move_order", &["single_unitpanel"]));

        // Assert movement arrow / 3D rotation rendered immediately without a blank/missing first frame.
        let immediate_delta = pre_move_frame
            .region_diff_ratio(
                &immediate_move_frame,
                arrow_rect.x as u32,
                arrow_rect.y as u32,
                (arrow_rect.x + arrow_rect.w) as u32,
                (arrow_rect.y + arrow_rect.h) as u32,
                40,
            )
            .unwrap_or(0.0);
        self.game.check(
            immediate_delta >= 0.0005,
            format!("movement arrow / 3D unit rotation did not render on immediate post-order frame (delta={immediate_delta:.5})"),
        )?;
        let immediate_masks = ui_control_masks(&immediate_move_tree);
        self.pending_visual_rois.push(VisualRoi {
            name: "army_move_immediate_arrow_and_facing".into(),
            rect: arrow_rect,
            channel_threshold: 95,
            max_diff_ratio: 0.06,
            masked_rects: immediate_masks,
            frame: immediate_move_frame,
        });

        let settled_roi = capture_visual_roi(self.game, &self.tree, "army_move_settled_arrow_and_facing", arrow_rect, self.ui_masks(), 95, 0.06)?;
        self.pending_visual_rois.push(settled_roi);
        self.stop("play_07_movement_arrow_and_facing", &["single_unitpanel"])?;

        // Stop the army before Act 2 so war positioning starts cleanly.
        let () = ask_ui(self.game, &ArmyRequest::Stop { army: selected_army.id })?;
        self.deselect_units()
    }

    fn act2_live_war_and_peace(&mut self, hints: &mut PlayHints, replay: bool) -> Played<()> {
        // 2a. Advance across Dec 1 monthly tick and past the 30-day war-declaration gate to 1444.12.12.
        let dec_12 = Date::from_ymd(1444, 12, 12).unwrap();
        self.advance_to_date(dec_12)?;
        self.stop("play_08_after_first_month_tick", HUD_FOCUS)?;

        // 2b. Pick deterministic war target and open DeclareWarDialog via the red Declare War UI button.
        self.close(&["provinceview", "colonisationpanel", "siege"])?;
        self.deselect_units()?;
        let (enemy_tag, enemy_prov) = if replay {
            let (tag, prov, pt) = hints.war_open.ok_or_else(|| Stop::Failed("missing recorded vanilla war_open".into()))?;
            self.look(prov, 130)?;
            self.click(pt, Button::Right)?;
            self.game.check(self.open(DIPLO), format!("replay right-click at {pt:?} on province {} did not open countrydiplomacyview", prov.0))?;
            (tag, prov)
        } else {
            let all_provs: Vec<Province> = ask_ui(self.game, &ProvinceRequest::List { provinces: None })?;
            let preferred = [ProvinceId(325), ProvinceId(324), ProvinceId(151), ProvinceId(4175), ProvinceId(330)];
            let mut opened = None;
            'war_search: for raw in [*b"CND", *b"KAR", *b"BYZ", *b"ALB", *b"TRE"] {
                let tag = CountryTag(raw);
                let Ok(opts) = self.game.try_ask::<DiploOptions>(&DiplomacyRequest::Options { country: tag }, UI_STEP)? else { continue };
                let Some(declare_caption) = opts.actions.iter().find(|a| a.key == "declarewar" && a.choice.can).map(|a| a.name.clone()) else {
                    continue;
                };
                let mut tag_provs: Vec<ProvinceId> = all_provs.iter().filter(|p| p.kind == ProvinceKind::Land && p.owner == Some(tag)).map(|p| p.id).collect();
                tag_provs.sort_by_key(|id| (preferred.iter().position(|p| p == id).unwrap_or(99), id.0));
                for prov in tag_provs.into_iter().take(4) {
                    self.close(DIPLO)?;
                    self.look(prov, 130)?;
                    for pt in map_terrain_candidates(&self.tree).into_iter().take(6) {
                        self.click(pt, Button::Right)?;
                        let shown = controls(&self.tree, DIPLO).find(|(_, c)| c.name == "label_nation").and_then(|(_, c)| c.text.as_deref());
                        if self.open(DIPLO) && shown.is_some_and(|s| !s.trim().is_empty() && s.trim() != "Ottomans") {
                            if !self.open(&["diploaction_list["]) {
                                if let Ok(show_pt) = click_control(&self.tree, DIPLO, &["show_diploactions"]) {
                                    self.click(show_pt, Button::Left)?;
                                }
                            }
                            let can_declare = self.tree.windows.iter().any(|w| {
                                w.open
                                    && w.path.contains("diploaction_list[")
                                    && w.controls.iter().any(|c| {
                                        c.name == "button_diploaction"
                                            && c.disabled != Some(true)
                                            && c.text.as_deref().is_some_and(|t| t.trim() == declare_caption.trim())
                                    })
                            });
                            if can_declare {
                                hints.war_open = Some((tag, prov, pt));
                                opened = Some((tag, prov));
                                break 'war_search;
                            }
                        }
                        self.deselect_units()?;
                    }
                }
            }
            opened.ok_or_else(|| Stop::Failed("could not open countrydiplomacyview on any eligible Ottoman war target on 1444.12.12".into()))?
        };
        if !self.open(&["diploaction_list["]) {
            if let Ok(pt) = click_control(&self.tree, DIPLO, &["show_diploactions"]) {
                self.click(pt, Button::Left)?;
            }
        }
        let declare_opts: DiploOptions = ask_ui(self.game, &DiplomacyRequest::Options { country: enemy_tag })?;
        let declare_caption = declare_opts.actions.iter().find(|a| a.key == "declarewar").map(|a| a.name.clone()).unwrap_or_else(|| "Declare War".into());
        let war_row = self
            .tree
            .windows
            .iter()
            .find(|w| {
                w.open
                    && w.path.contains("diploaction_list[")
                    && w.controls.iter().any(|c| c.name == "button_diploaction" && c.text.as_deref().is_some_and(|t| t.trim() == declare_caption.trim()))
            })
            .map(|w| w.path.clone())
            .ok_or_else(|| Stop::Failed(format!("missing {declare_caption:?} row in diploaction_list for {enemy_tag}")))?;
        let war_btn_pt = click_control(&self.tree, &[&war_row], &["button_diploaction"]).map_err(|w| Stop::Failed(format!("Declare War button: {w}")))?;
        self.click(war_btn_pt, Button::Left)?;
        self.wait_for("DeclareWarDialog", |d| d.has_window("DeclareWarDialog"))?;
        self.record_window_roi("declare_war_dialog", &["DeclareWarDialog"], 60, 0.03)?;
        self.stop("play_09_declare_war_dialog", &["DeclareWarDialog"])?;

        // Select first enabled war-goal banner if AgreeButton is still disabled, then confirm war declaration.
        if click_control(&self.tree, &["DeclareWarDialog"], &["AgreeButton"]).is_err() {
            if let Some(banner_pt) = self
                .tree
                .windows
                .iter()
                .filter(|w| w.open && w.name == "DeclareWarDialog_wargoalentry")
                .find_map(|w| click_control(&self.tree, &[&w.path], &["banner"]).ok())
            {
                self.click(banner_pt, Button::Left)?;
            }
        }
        let agree_war =
            click_control(&self.tree, &["DeclareWarDialog"], &["AgreeButton"]).map_err(|w| Stop::Failed(format!("DeclareWarDialog AgreeButton: {w}")))?;
        self.click(agree_war, Button::Left)?;
        if self.has_window("DefaultConfirm") {
            self.key("c")?;
        }
        let tur = CountryTag(*b"TUR");
        self.wait_for("Ottoman war active", |d| {
            d.game.try_ask::<Country>(&CountryRequest::Get { country: tur }, UI_STEP).ok().and_then(Result::ok).is_some_and(|c| !c.wars.is_empty())
        })?;
        self.close(DIPLO)?;
        self.dismiss_popups()?;
        self.stop("play_10_war_declared_hud", HUD_FOCUS)?;

        // 2c. March an Ottoman army onto enemy territory, interact with read-only country tabs while
        // unpaused time advances live, then deterministically synchronize at 1445.2.15 (crossing Jan & Feb ticks).
        let armies_now: Vec<Army> = ask_ui(self.game, &ArmyRequest::List {})?;
        for army in armies_now.iter().filter(|a| a.kind == ArmyKind::Army && a.blocked.is_empty()) {
            if let Ok(route) = self.game.try_ask::<Vec<ProvinceId>>(&ArmyRequest::RouteTo { army: army.id, province: enemy_prov }, UI_STEP)? {
                if !route.is_empty() {
                    let _ = self.game.try_ask::<()>(&ArmyRequest::Move { army: army.id, province: enemy_prov, transports: None }, UI_STEP)?;
                    break;
                }
            }
        }

        // Prime `CURRENT` to `countrycourtview` (a read-only page) deterministically while paused at
        // `1444.12.12` so clicking `player_shield` during unpaused time advancement opens `Court`
        // rather than `Economy` (`CEconomyView::Show` mutates world economy pricing on whichever day it opens).
        let shield_paused = click_control(&self.tree, &["topbar"], &["player_shield"]).map_err(|w| Stop::Failed(format!("topbar player_shield: {w}")))?;
        self.click(shield_paused, Button::Left)?;
        self.wait_for("countryview_tabs", |d| d.open(&["countryview_tabs", "countryview"]))?;
        let court_tab =
            click_control(&self.tree, &["countryview_tabs", "countryview"], &["tab_court"]).map_err(|w| Stop::Failed(format!("countryview tab_court: {w}")))?;
        self.click(court_tab, Button::Left)?;
        self.wait_for("countrycourtview", |d| d.has_window("countrycourtview"))?;
        self.close(&["countrycourtview", "countryview_tabs", "countryview"])?;
        settle_questions(self.game)?;
        self.refresh()?;

        // Advance deterministically across Jan & Feb ticks (`1444.12.12 -> 1445.2.15`, 65 days) at
        // frame-deterministic `speed: Some(5)` on a second pipe connection while concurrently opening,
        // switching, and closing read-only country tabs on the live GUI.
        let feb_15 = Date::from_ymd(1445, 2, 15).unwrap();
        let now_before_live: Time = ask_ui(self.game, &TimeRequest::Get {})?;
        let live_days = ((feb_15.0 - now_before_live.date.0).div_euclid(24)).max(1) as u32;
        let pipe_name = crate::claim::pipe_of(self.game.owner()?).map_err(|e| Stop::Failed(e.to_string()))?;
        let advance_line =
            serde_json::to_string(&eu4_harmony_remote::request_json(&TimeRequest::Advance { days: live_days, speed: Some(5) })).expect("Advance is JSON");
        let bg_advance = std::thread::spawn(move || -> Result<(), String> {
            let deadline = std::time::Instant::now() + Duration::from_secs(60);
            let mut client =
                eu4_harmony_client::pipe::connect(&pipe_name, eu4_harmony_client::pipe::GAME, deadline).map_err(|e| format!("bg pipe connect: {e:?}"))?;
            let reply = client.ask(&advance_line, Some(deadline)).map_err(|e| format!("bg advance ask: {e:?}"))?;
            let _ = eu4_harmony_client::pipe::answer_of(&reply)?;
            Ok(())
        });
        sleep(Duration::from_millis(60));
        let mut live_tabs_opened = 0usize;
        if let Ok(shield) = click_control(&self.tree, &["topbar"], &["player_shield"]) {
            let () =
                ask_ui(self.game, &InputRequest::Click { x: shield.x, y: shield.y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
            let slide_deadline = Instant::now() + Duration::from_secs(3);
            let mut live_tree = loop {
                sleep(Duration::from_millis(35));
                let tree = capture_immediate_tree(self.game)?;
                let opened = tree.windows.iter().any(|w| w.open && w.name == "countrycourtview");
                if opened && animations_settled(&tree) {
                    live_tabs_opened += 1;
                    break tree;
                }
                if Instant::now() >= slide_deadline {
                    break tree;
                }
            };
            for (tab, page) in [("tab_technology", "countrytechnologyview"), ("tab_ideas", "countryideasview"), ("tab_missions", "countrymissionsview")] {
                if let Ok(pt) = click_control(&live_tree, &["countryview_tabs", "countryview"], &[tab]) {
                    let () =
                        ask_ui(self.game, &InputRequest::Click { x: pt.x, y: pt.y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
                    let tab_deadline = Instant::now() + Duration::from_secs(2);
                    live_tree = loop {
                        sleep(Duration::from_millis(30));
                        let tree = capture_immediate_tree(self.game)?;
                        if tree.windows.iter().any(|w| w.open && w.name == page) && animations_settled(&tree) {
                            live_tabs_opened += 1;
                            break tree;
                        }
                        if Instant::now() >= tab_deadline {
                            break tree;
                        }
                    };
                }
            }
            if let Ok(close_pt) = click_control(
                &live_tree,
                &["countrymissionsview", "countryideasview", "countrytechnologyview", "countrycourtview", "countryview"],
                &["close_button"],
            ) {
                let () = ask_ui(
                    self.game,
                    &InputRequest::Click { x: close_pt.x, y: close_pt.y, button: Some(Button::Left), count: None, modifiers: None, scale: None },
                )?;
            }
        }
        bg_advance.join().map_err(|_| Stop::Failed("background unpaused advance thread panicked".into()))?.map_err(Stop::Failed)?;
        self.game.check(
            live_tabs_opened == 4,
            format!("expected all 4 live unpaused country tabs (court -> technology -> ideas -> missions) to open cleanly, got {live_tabs_opened}/4"),
        )?;
        self.refresh()?;
        self.close(&["countryview_tabs", "countrymissionsview", "countryideasview", "countrytechnologyview", "countrycourtview"])?;
        self.dismiss_popups()?;

        self.advance_to_date(feb_15)?;

        // 2d. Open war overview & `peace_view` (Sue for Peace), toggle treaty terms, diff UI tree, close.
        let war_shields = &["menubar", "WarOverviewButtonWindow", "waroverview_shieldItem"];
        let war_buttons = &["button_war_overview_item", "war_overview_button", "war_shield"];
        let war_pt = click_control(&self.tree, war_shields, war_buttons).map_err(|w| Stop::Failed(format!("war overview shield button: {w}")))?;
        self.click(war_pt, Button::Left)?;
        self.wait_for("waroverview", |d| d.has_window("waroverview"))?;
        self.stop("play_11_live_war_overview", &["waroverview"])?;

        let peace_pt = click_control(&self.tree, &["waroverview"], &["goto_peace_view", "sue_for_peace", "peace_tab"])
            .map_err(|w| Stop::Failed(format!("waroverview sue_for_peace button: {w}")))?;
        self.click(peace_pt, Button::Left)?;
        self.wait_for("peace_view", |d| d.has_window("peace_view"))?;
        self.stop("play_12_peace_view_open", &["peace_view"])?;

        // Switch to treaties category or increment ducats and toggle an available treaty term.
        if let Ok(treaties_tab) = click_control(&self.tree, &["peace_view"], &["treaties", "peace_icon_treaties"]) {
            self.click(treaties_tab, Button::Left)?;
        }
        if let Some(term_pt) = self
            .tree
            .windows
            .iter()
            .filter(|w| w.open && w.path.contains("peace_view/peace_list["))
            .find_map(|w| click_control(&self.tree, &[&w.path], &["select"]).ok())
            .or_else(|| click_control(&self.tree, &["peace_view"], &["inccash"]).ok())
        {
            self.click(term_pt, Button::Left)?;
        }
        self.stop("play_13_peace_term_toggled", &["peace_view"])?;
        self.close(&["peace_view"])?;
        self.close(&["waroverview"])
    }

    fn act3_observe_tag_and_menu_return(&mut self, hints: &mut PlayHints, replay: bool) -> Played<()> {
        // 3a. Enter global observe mode.
        let obs = self.game.observe_with_no_country()?;
        self.game.check(obs.observing && obs.player.is_none(), format!("expected global observe mode, got {obs:?}"))?;
        let () = ask_ui(self.game, &TimeRequest::Pause {})?;
        self.refresh()?;
        self.dismiss_popups()?;
        self.look(ProvinceId(446), 130)?;
        self.stop("play_14_observe_global", HUD_FOCUS)?;

        // 3b. Ctrl+left-click Herat (`446`, Timurids) to put `TIM` in view, verify unit movement works
        // in `TIM`'s name, then Ctrl+left-click an open sea tile to return to global observe mode.
        let tim = CountryTag(*b"TIM");
        let tim_candidates = if replay {
            vec![hints.tim_click.ok_or_else(|| Stop::Failed("missing recorded vanilla tim_click".into()))?]
        } else {
            map_terrain_candidates(&self.tree).into_iter().take(8).collect()
        };
        let mut selected_tim = false;
        for pt in tim_candidates {
            self.ctrl_click(pt, Button::Left)?;
            let deadline = Instant::now() + Duration::from_secs(4);
            while Instant::now() < deadline {
                if self.game.session()?.player == Some(tim) {
                    if !replay {
                        hints.tim_click = Some(pt);
                    }
                    selected_tim = true;
                    break;
                }
                sleep(Duration::from_millis(40));
            }
            if selected_tim {
                break;
            }
        }
        self.game.check(selected_tim, "Ctrl+left-click on Herat (446) did not put TIM in view in observe mode")?;
        self.refresh()?;

        let tim_armies: Vec<Army> = ask_ui(self.game, &ArmyRequest::List {})?;
        let tim_mover = tim_armies
            .iter()
            .find(|a| a.kind == ArmyKind::Army && a.province.is_some() && a.blocked.is_empty())
            .cloned()
            .ok_or_else(|| Stop::Failed("TIM has no idle land army while in view".into()))?;
        let tim_neighbors: Vec<Neighbor> = ask_ui(self.game, &ProvinceRequest::Neighbors { province: tim_mover.province.unwrap() })?;
        let mut ordered_in_view = false;
        for n in tim_neighbors {
            if self.game.try_ask::<()>(&ArmyRequest::Move { army: tim_mover.id, province: n.province, transports: None }, UI_STEP)?.is_ok() {
                let updated: Army = ask_ui(self.game, &ArmyRequest::Get { army: tim_mover.id })?;
                if !updated.route.is_empty() {
                    ordered_in_view = true;
                    break;
                }
            }
        }
        self.game.check(ordered_in_view, "unit movement order failed while TIM was country in view in observe mode")?;
        self.refresh()?;
        self.stop("play_15_observe_tim_in_view", HUD_FOCUS)?;

        // Ctrl+left-click an open sea tile (`1312` Ionian Sea / `1319` Aegean Sea / `1335` Persian Gulf)
        // must clear country in view back to global observe mode.
        let sea_attempts: Vec<(ProvinceId, Vec<Point>)> = if replay {
            let (prov, pt) = hints.sea_clear.ok_or_else(|| Stop::Failed("missing recorded vanilla sea_clear".into()))?;
            self.look(prov, 120)?;
            vec![(prov, vec![pt])]
        } else {
            let mut tries = Vec::new();
            for prov in [ProvinceId(1312), ProvinceId(1319), ProvinceId(1335)] {
                self.look(prov, 120)?;
                let pts: Vec<Point> = map_terrain_candidates(&self.tree).into_iter().take(5).collect();
                tries.push((prov, pts));
            }
            tries
        };
        let mut cleared_sea = false;
        'sea_search: for (sea_prov, pts) in sea_attempts {
            self.look(sea_prov, 120)?;
            for pt in pts {
                self.ctrl_click(pt, Button::Left)?;
                let clear_deadline = Instant::now() + Duration::from_secs(4);
                while Instant::now() < clear_deadline {
                    let s = self.game.session()?;
                    if s.observing && s.player.is_none() {
                        if !replay {
                            hints.sea_clear = Some((sea_prov, pt));
                        }
                        cleared_sea = true;
                        break 'sea_search;
                    }
                    sleep(Duration::from_millis(40));
                }
            }
        }
        let after_sea = self.game.session()?;
        self.game.check(
            cleared_sea && after_sea.observing && after_sea.player.is_none(),
            format!("Ctrl+left-clicking sea province did not clear country in view: {after_sea:?}"),
        )?;
        self.refresh()?;
        self.stop("play_16_observe_sea_ctrl_cleared", HUD_FOCUS)?;

        // 3c. `tag HAB` -> `observe`: diff BOTH NativeUiTree AND map screenshot Frame ROIs (Europe + Persia)
        // against VANILLA (catching FoW tearing, stale country in view, border highlight mismatch, or broken 3D country names).
        self.game.console("tag HAB")?;
        let () = ask_ui(self.game, &TimeRequest::Pause {})?;
        // Vanilla `CAlertManager::Update` (`0xdf5860`) sweeps only one inactive alert slot per
        // rendered frame (`114` slots total) after switching from 0-alert global observe mode.
        sleep(Duration::from_millis(2200));
        settle_questions(self.game)?;
        self.refresh()?;
        self.dismiss_popups()?;
        let hab_session = self.game.session()?;
        self.game.check(
            !hab_session.observing && hab_session.player == Some(CountryTag(*b"HAB")),
            format!("expected played country HAB after `tag HAB`, got {hab_session:?}"),
        )?;
        self.look(ProvinceId(134), 850)?;
        self.record_map_center_roi("tag_hab_europe_map", 85, 0.035)?;
        self.stop("play_17_tag_hab_europe", HUD_FOCUS)?;

        // Run raw `observe` console command directly (no manual LeaveView!) to verify no stale country in view resurrects.
        self.game.console("observe")?;
        let () = ask_ui(self.game, &TimeRequest::Pause {})?;
        let obs_after_hab = self.game.session()?;
        self.game.check(
            obs_after_hab.observing && obs_after_hab.player.is_none(),
            format!("`observe` after `tag HAB` left stale country in view: {obs_after_hab:?}"),
        )?;
        self.refresh()?;
        self.dismiss_popups()?;
        self.look(ProvinceId(134), 850)?;
        self.record_map_center_roi("observe_after_hab_europe_map", 85, 0.035)?;
        self.stop("play_18_observe_after_hab_europe", HUD_FOCUS)?;

        self.look(ProvinceId(446), 850)?;
        self.record_map_center_roi("observe_after_hab_persia_map", 85, 0.035)?;
        self.stop("play_19_observe_after_hab_persia", HUD_FOCUS)?;

        // 3d. Return to Main Menu -> enter Single Player country selection setup -> diff NativeUiTree and map Frame.
        *self.last_stop = "play_20_post_return_singleplayer_setup".into();
        self.game.return_to_menu()?;
        let menu_deadline = Instant::now() + UI_STEP;
        let sp_button = loop {
            let tree = capture_immediate_tree(self.game)?;
            if tree.settled && animations_settled(&tree) {
                if let Ok(pt) = click_control(&tree, &["mainmenu", "mainmenu_panel_bottom"], &["single_player_button"]) {
                    self.tree = tree;
                    break pt;
                }
            }
            if Instant::now() >= menu_deadline {
                return Err(Stop::Failed("timed out waiting for single_player_button on returned Main Menu".into()));
            }
            sleep(Duration::from_millis(60));
        };
        let () =
            ask_ui(self.game, &InputRequest::Click { x: sp_button.x, y: sp_button.y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
        let setup_deadline = Instant::now() + UI_STEP;
        loop {
            let tree = capture_immediate_tree(self.game)?;
            let in_setup = controls(&tree, &[]).any(|(_, c)| c.visible && matches!(c.name.as_str(), "play_button" | "back_button" | "nation_designer_button"))
                && !controls(&tree, &["mainmenu_panel_bottom"]).any(|(_, c)| c.visible && c.name == "single_player_button");
            if in_setup && tree.settled && animations_settled(&tree) {
                self.tree = tree;
                break;
            }
            if Instant::now() >= setup_deadline {
                return Err(Stop::Failed("timed out waiting for Single Player country selection setup after return to Main Menu".into()));
            }
            sleep(Duration::from_millis(80));
        }
        // Wait for CFrontEnd's globe-to-Europe camera glide and 3D map label fade-in to settle.
        self.tree = capture_settled_tree(self.game, self.mode, self.last_stop, self.failures)?;
        move_to(self.game, neutral_point(&self.tree))?;
        sleep(Duration::from_millis(400));
        let (cw, ch) = client_bounds(&self.tree);
        let center_rect = ScreenRect { x: (cw * 3 / 8) as i32, y: (ch * 2 / 8) as i32, w: (cw * 2 / 8) as i32, h: (ch * 3 / 8) as i32 };
        let masks = self.ui_masks();
        let glide_deadline = Instant::now() + Duration::from_secs(6);
        let mut prev_frame = visual::capture(self.game, None)?;
        let mut stable_pairs = 0u32;
        while Instant::now() < glide_deadline {
            sleep(Duration::from_millis(180));
            let curr_frame = visual::capture(self.game, None)?;
            if super::ui_parity::masked_region_diff_ratio(&prev_frame, &curr_frame, center_rect, &masks, 24).is_some_and(|r| r <= 0.004) {
                stable_pairs += 1;
                if stable_pairs >= 2 {
                    break;
                }
            } else {
                stable_pairs = 0;
            }
            prev_frame = curr_frame;
        }
        self.tree = capture_settled_tree(self.game, self.mode, self.last_stop, self.failures)?;
        self.record_map_center_roi("post_return_singleplayer_setup_map_names", 80, 0.035)?;
        move_to(self.game, Point { x: 2, y: 2 })?;
        let setup_capture = Capture {
            player: None,
            date: Date::from_ymd(1444, 11, 11).unwrap(),
            navigation: std::mem::take(&mut self.notes),
            settled_timed_out: !self.tree.settled || !animations_settled(&self.tree),
            transitions: std::mem::take(&mut self.pending_transitions),
            visual_rois: std::mem::take(&mut self.pending_visual_rois),
            tree: self.tree.clone(),
            tooltips: Vec::new(),
        };
        self.game.check(
            self.run.insert("play_20_post_return_singleplayer_setup".into(), setup_capture).is_none(),
            "duplicate stop play_20_post_return_singleplayer_setup",
        )
    }
}

fn ui_control_masks(tree: &NativeUiTree) -> Vec<ScreenRect> {
    let (cw, ch) = client_bounds(tree);
    let max_overlay_area = (cw as i64) * (ch as i64) * 4 / 5;
    let mut masks = pulsing_masked_rects(tree, 3);
    for w in tree.windows.iter().filter(|w| w.open && !w.name.ends_with("_mapicon") && !w.path.contains("_mapicon/")) {
        for r in w.controls.iter().filter(|c| c.visible).filter_map(|c| c.screen_rect) {
            let area = (r.w.max(0) as i64) * (r.h.max(0) as i64);
            if area > 0 && area < max_overlay_area {
                masks.push(ScreenRect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 });
            }
        }
    }
    masks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::find;

    #[test]
    fn play_parity_is_registered_on_dev_build_with_extension_sync_mod() {
        let scenario = find("play-parity").expect("play-parity registered in scenario::all()");
        let params = Parameters::default();
        assert_eq!(scenario.build(&params), Build::Dev);
        let mods = scenario.mods(&params);
        assert_eq!(mods.len(), 1);
        assert!(mods[0].join("descriptor.mod").is_file(), "missing descriptor.mod in {:?}", mods[0]);
        assert!(mods[0].join("eu4-harmony/manifest.toml").is_file(), "missing manifest.toml in {:?}", mods[0]);
        assert!(mods[0].join("eu4-harmony/lua/main.lua").is_file(), "missing main.lua in {:?}", mods[0]);
    }
}
