//! `campaign`: player-centric 1444.11.11 campaign verification on the player
//! build.
//!
//! Verifies that a real EU4 campaign with Harmony enabled starts with accurate
//! vanilla data, responds accurately to player actions across economy,
//! advisors, buildings, recruiting, army movement, diplomacy, war and signals,
//! advances cleanly across monthly ticks, and keeps rendering live across
//! state transitions (guarding against frozen-picture regressions after
//! declaring war or changing view).
use super::{
    snapshot::{self, DEFAULT_COUNTRIES, DEFAULT_PROVINCES},
    text, visual, Build, Game, Parameter, Parameters, Played, Scenario, Stop,
};
use eu4_harmony_remote::{
    advisors::{AdvisorOption, AdvisorRequest, HiredAdvisor},
    armies::{Army, ArmyKind, ArmyRequest, Blocked},
    buildings::{BuildingOptions, BuildingRequest},
    camera::{Camera, CameraRequest},
    countries::{Country, CountryRequest},
    diplomacy::{CallAllies, DiplomacyRequest, Outcome, WarGoal},
    economy::{EconomyAction, EconomyOption, EconomyRequest},
    menu::MenuRequest,
    peace::{PeaceRequest, TermOption},
    provinces::{Neighbor, Province, ProvinceKind, ProvinceRequest, ProvinceSnapshot},
    recruiting::{Recruit, RecruitRequest, UnitKind},
    session::Session,
    signals::{Signal, Signals, SignalsRequest},
    time::TimeRequest,
    ArmyId, ArmyList, CountryTag, ProvinceId,
};
use serde_json::{json, Value};
use std::time::Duration;

pub struct Campaign;

impl Scenario for Campaign {
    fn name(&self) -> &'static str {
        "campaign"
    }

    fn about(&self) -> &'static str {
        "player-centric 1444 campaign loop: opening data sanity, economy/advisors/buildings/recruiting/movement/monthly ticks, war declaration + signals, and visual liveness"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Player
    }

    fn minutes(&self) -> u32 {
        3
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let fra = CountryTag(*b"FRA");
        let paris = ProvinceId(183);

        let began: Session = game.ask(&MenuRequest::Start { country: Some(fra) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        *record = json!({});

        // 1. 1444.11.11 opening data sanity across representative countries,
        // provinces, HRE, Celestial Empire, institutions, missions & advisors.
        let opening = snapshot::capture(game, &DEFAULT_COUNTRIES, &DEFAULT_PROVINCES)?;
        let sanity = snapshot::check_1444_fra_sanity(&opening);
        record["opening_date"] = json!(opening.deterministic.date);
        record["opening_sanity_issues"] = json!(sanity);
        game.check(sanity.is_empty(), format!("1444.11.11 opening data sanity failed: {sanity:?}"))?;

        // Initial visual liveness: non-blank frame + camera jump changes pixels.
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(paris), x: None, y: None, glide: Some(false) })?;
        std::thread::sleep(Duration::from_millis(250));
        let frame_paris = visual::capture(game, Some(25))?;
        let stats_paris = frame_paris.assert_not_blank(game, "1444 opening frame at Paris")?;
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(151)), x: None, y: None, glide: Some(false) })?;
        std::thread::sleep(Duration::from_millis(250));
        let frame_const = visual::capture(game, Some(25))?;
        frame_const.assert_not_blank(game, "1444 frame at Constantinople")?;
        let opening_diff = visual::assert_frames_changed(game, &frame_paris, &frame_const, 0.05, "camera jump Paris -> Constantinople")?;
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(paris), x: None, y: None, glide: Some(false) })?;

        // Subscribe to signals so day/month/war notifications are recorded.
        let sig_start: Signals = game.ask(&SignalsRequest::Read { since: Some(0), wait_ms: None, process: None, kinds: None, countries: None })?;
        let sig_cursor = sig_start.last;
        let sig_process = sig_start.process;

        // 2. Economy & advisor semantic loop.
        let before_loan: Country = game.ask(&CountryRequest::Get { country: fra })?;
        let econ_opts: Vec<EconomyOption> = game.ask(&EconomyRequest::Options {})?;
        let take_loan = econ_opts
            .iter()
            .find(|o| o.action == EconomyAction::TakeLoan && o.choice.can)
            .ok_or_else(|| Stop::Failed("FRA cannot take a bank loan on 1444.11.11".into()))?;
        let () = game.ask(&EconomyRequest::TakeLoan {})?;
        let after_loan: Country = game.ask(&CountryRequest::Get { country: fra })?;
        let loans_before = before_loan.loans.map_or(0, |l| l.count);
        let loans_after = after_loan.loans.map_or(0, |l| l.count);
        let treasury_before = before_loan.treasury.unwrap_or(0.0);
        let treasury_after = after_loan.treasury.unwrap_or(0.0);
        game.check(loans_after == loans_before + 1, format!("take_loan did not increment loans ({loans_before} -> {loans_after})"))?;
        game.check(
            treasury_after > treasury_before + 1.0,
            format!("take_loan did not credit treasury ({treasury_before:.1} -> {treasury_after:.1}, offer={take_loan:?})"),
        )?;

        let adv_opts: Vec<AdvisorOption> = game.ask(&AdvisorRequest::Options {})?;
        let pick_adv = adv_opts.iter().find(|a| a.choice.can).ok_or_else(|| Stop::Failed("FRA has no hireable advisor after taking a loan".into()))?;
        let () = game.ask(&AdvisorRequest::Hire { advisor: pick_adv.advisor.id })?;
        let hired: Vec<HiredAdvisor> = game.ask(&AdvisorRequest::List {})?;
        game.check(hired.iter().any(|a| a.advisor.id == pick_adv.advisor.id), format!("hired advisor {} not found in advisor.list", pick_adv.advisor.id))?;

        // 3. Building & recruiting semantic loop in Paris (183).
        let bopts: BuildingOptions = game.ask(&BuildingRequest::Options { province: paris })?;
        let buildable = bopts.options.iter().find(|o| o.action == "build" && o.choice.can).map(|o| o.building.clone());
        let mut built_building = None;
        if let Some(building) = buildable {
            let () = game.ask(&BuildingRequest::Build { province: paris, building: building.clone() })?;
            let after_build: BuildingOptions = game.ask(&BuildingRequest::Options { province: paris })?;
            game.check(
                after_build.constructing.as_ref().is_some_and(|c| c.building == building),
                format!("building.build {building} did not start construction in Paris: {:?}", after_build.constructing),
            )?;
            built_building = Some(building);
        }

        let ropts: Vec<Recruit> = game.ask(&RecruitRequest::Options { province: paris })?;
        let can_inf = ropts.iter().any(|r| r.kind == UnitKind::Infantry && r.allowed);
        game.check(can_inf, format!("FRA cannot recruit infantry in Paris: {ropts:?}"))?;
        let () = game.ask(&RecruitRequest::Order { province: paris, kind: UnitKind::Infantry })?;
        // Advance 1 day so queued recruit order executes.
        game.run(1)?;
        let paris_snap: ProvinceSnapshot = game.ask(&ProvinceRequest::Get { province: paris })?;
        let has_construction = paris_snap.constructions.as_ref().is_some_and(|c| !c.is_empty());
        game.check(has_construction, "expected Paris constructions queue to be nonempty after building/recruiting")?;

        // 4. Army movement + attached-follower semantic loop & monthly tick sanity.
        let armies: Vec<Army> = game.ask(&ArmyRequest::List {})?;
        let mover = armies
            .iter()
            .find(|a| a.kind == ArmyKind::Army && a.province.is_some() && a.blocked.is_empty() && a.regiments >= 2)
            .cloned()
            .ok_or_else(|| Stop::Failed("FRA has no idle land army with >= 2 regiments to split and move".into()))?;
        let start_prov = mover.province.expect("checked above");
        let neighbors: Vec<Neighbor> = game.ask(&ProvinceRequest::Neighbors { province: start_prov })?;
        let mut move_dest = None;
        for n in neighbors {
            if let Ok(ps) = game.try_ask::<ProvinceSnapshot>(&ProvinceRequest::Get { province: n.province }, Duration::from_secs(15))? {
                if ps.owner == Some(fra) {
                    move_dest = Some(n.province);
                    break;
                }
            }
        }
        let move_dest = move_dest.ok_or_else(|| Stop::Failed(format!("no FRA-owned neighbor found from province {}", start_prov.0)))?;
        let follower_id: ArmyId = game.ask(&ArmyRequest::Split { army: mover.id })?;
        let () = game.ask(&ArmyRequest::Attach { army: follower_id, target: mover.id })?;
        let leader_attached: Army = game.ask(&ArmyRequest::Get { army: mover.id })?;
        let follower_attached: Army = game.ask(&ArmyRequest::Get { army: follower_id })?;
        game.check(
            leader_attached.blocked.is_empty(),
            format!("lead army {} was blocked after follower {} attached: {:?}", mover.id.0, follower_id.0, leader_attached.blocked),
        )?;
        game.check(
            follower_attached.blocked.contains(&Blocked::Attached),
            format!("attached follower {} missing Blocked::Attached: {:?}", follower_id.0, follower_attached.blocked),
        )?;
        let follower_move = game.try_ask::<()>(&ArmyRequest::Move { army: follower_id, province: move_dest, transports: None }, Duration::from_secs(15))?;
        game.check(follower_move.is_err(), format!("attached follower {} unexpectedly accepted army.move", follower_id.0))?;
        let leader_route: Vec<ProvinceId> = game.ask(&ArmyRequest::RouteTo { army: mover.id, province: move_dest })?;
        game.check(!leader_route.is_empty(), format!("army.route_to {} -> {} with follower returned empty route", start_prov.0, move_dest.0))?;

        let () = game.ask(&ArmyRequest::Move { army: mover.id, province: move_dest, transports: None })?;
        let moving: Army = game.ask(&ArmyRequest::Get { army: mover.id })?;
        let follower_moving: Army = game.ask(&ArmyRequest::Get { army: follower_id })?;
        game.check(!moving.route.is_empty(), format!("army.move {} -> {} left leader route empty", start_prov.0, move_dest.0))?;
        game.check(
            !follower_moving.route.is_empty(),
            format!("army.move {} -> {} did not propagate route to follower {}", start_prov.0, move_dest.0, follower_id.0),
        )?;

        let () = game.ask(&ArmyRequest::Stop { army: mover.id })?;
        let leader_stopped: Army = game.ask(&ArmyRequest::Get { army: mover.id })?;
        let follower_stopped: Army = game.ask(&ArmyRequest::Get { army: follower_id })?;
        game.check(leader_stopped.route.is_empty(), format!("army.stop {} left leader route non-empty: {:?}", mover.id.0, leader_stopped.route))?;
        game.check(
            follower_stopped.route.is_empty(),
            format!("army.stop {} left follower {} route non-empty: {:?}", mover.id.0, follower_id.0, follower_stopped.route),
        )?;

        let () = game.ask(&ArmyRequest::Move { army: mover.id, province: move_dest, transports: None })?;
        let power_before_month = after_loan.power.ok_or_else(|| Stop::Failed("FRA power missing".into()))?;
        // Advance 35 days from 1444.11.12 -> ~1444.12.17 (crosses Dec 1 monthly tick
        // AND Dec 11 first-month war-declaration unlock AND completes short move).
        let after_month_date = game.run(35)?;
        let moved: Army = game.ask(&ArmyRequest::Get { army: mover.id })?;
        let follower_moved: Army = game.ask(&ArmyRequest::Get { army: follower_id })?;
        game.check(
            moved.province == Some(move_dest),
            format!("army {} did not arrive at {} after 35 days (at {:?}, route={:?})", mover.id.0, move_dest.0, moved.province, moved.route),
        )?;
        game.check(
            follower_moved.province == Some(move_dest),
            format!(
                "attached follower {} did not arrive at {} with leader {} after 35 days (at {:?}, route={:?})",
                follower_id.0, move_dest.0, mover.id.0, follower_moved.province, follower_moved.route
            ),
        )?;
        let () = game.ask(&ArmyRequest::Detach { army: follower_id })?;
        let follower_detached: Army = game.ask(&ArmyRequest::Get { army: follower_id })?;
        game.check(
            !follower_detached.blocked.contains(&Blocked::Attached),
            format!("follower {} stayed Blocked::Attached after detach: {:?}", follower_id.0, follower_detached.blocked),
        )?;
        let () = game.ask(&ArmyRequest::Merge { armies: ArmyList(vec![mover.id, follower_id]) })?;
        let after_month: Country = game.ask(&CountryRequest::Get { country: fra })?;
        let power_after_month = after_month.power.ok_or_else(|| Stop::Failed("FRA power missing after monthly tick".into()))?;
        game.check(
            power_after_month.adm > power_before_month.adm && power_after_month.dip > power_before_month.dip && power_after_month.mil > power_before_month.mil,
            format!("monarch power did not grow across monthly tick: {power_before_month:?} -> {power_after_month:?}"),
        )?;

        // 5. War declaration, troop march into enemy territory, peace terms &
        // visual liveness (guards against 0.1.3 post-war frozen picture).
        let (target_tag, goal) = pick_war_target(game)?;
        let frame_pre_war = visual::capture(game, Some(25))?;
        let war_outcome: Outcome = game.ask(&DiplomacyRequest::DeclareWar {
            country: target_tag,
            casus_belli: goal.casus_belli.clone(),
            war_goal: goal.war_goal.clone(),
            province: goal.province,
            target: goal.target,
            call_allies: Some(CallAllies::None),
        })?;
        let at_war: Country = game.ask(&CountryRequest::Get { country: fra })?;
        game.check(!at_war.wars.is_empty(), format!("FRA not listed at war after declaring on {target_tag} (outcome={war_outcome:?})"))?;

        // Check visual liveness right after war declaration.
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(168)), x: None, y: None, glide: Some(false) })?;
        std::thread::sleep(Duration::from_millis(250));
        let frame_post_war = visual::capture(game, Some(25))?;
        frame_post_war.assert_not_blank(game, "post-war frame")?;
        let war_visual_diff = visual::assert_frames_changed(game, &frame_pre_war, &frame_post_war, 0.03, "post-war rendering liveness")?;

        // March FRA land armies toward an enemy land province and advance 60 days.
        let all_provs: Vec<Province> = game.ask(&ProvinceRequest::List { provinces: None })?;
        let enemy_provs: Vec<ProvinceId> = all_provs.iter().filter(|p| p.kind == ProvinceKind::Land && p.owner == Some(target_tag)).map(|p| p.id).collect();
        let current_armies: Vec<Army> = game.ask(&ArmyRequest::List {})?;
        let mut marched = false;
        'march: for army in current_armies.iter().filter(|a| a.kind == ArmyKind::Army && a.blocked.is_empty()) {
            for &ep in &enemy_provs {
                if let Ok(route) = game.try_ask::<Vec<ProvinceId>>(&ArmyRequest::RouteTo { army: army.id, province: ep }, Duration::from_secs(15))? {
                    if !route.is_empty() && route.len() <= 6 {
                        let () = game.ask(&ArmyRequest::Move { army: army.id, province: ep, transports: None })?;
                        marched = true;
                        break 'march;
                    }
                }
            }
        }
        game.run(60)?;
        let terms: Vec<TermOption> = game.ask(&PeaceRequest::TermOptions { country: target_tag, offer: None })?;
        game.check(!terms.is_empty(), format!("peace.terms returned empty list while at war with {target_tag}"))?;

        // Verify signals delivered day + month + war activity cleanly.
        let sig_end: Signals =
            game.ask(&SignalsRequest::Read { since: Some(sig_cursor), wait_ms: None, process: Some(sig_process), kinds: None, countries: None })?;
        let day_signals = sig_end.signals.iter().filter(|s| matches!(s.signal, Signal::Day { .. })).count();
        let month_signals = sig_end.signals.iter().filter(|s| matches!(s.signal, Signal::Month { .. })).count();
        let war_signals = sig_end.signals.iter().filter(|s| matches!(s.signal, Signal::WarDeclared { .. })).count();
        game.check(day_signals >= 60, format!("expected >=60 day signals, got {day_signals}"))?;
        game.check(month_signals >= 2, format!("expected >=2 month signals, got {month_signals}"))?;
        game.check(war_signals >= 1, format!("expected >=1 war signal after declaring on {target_tag}, got {war_signals}"))?;

        *record = json!({
            "began": began.date.to_string(),
            "after_month_date": after_month_date.to_string(),
            "opening_luma": (stats_paris.mean_luma * 10.0).round() / 10.0,
            "opening_camera_diff": (opening_diff * 1000.0).round() / 1000.0,
            "loan_treasury_delta": ((treasury_after - treasury_before) * 10.0).round() / 10.0,
            "hired_advisor": pick_adv.advisor.kind,
            "built_building": built_building,
            "moved_army_from": start_prov.0,
            "moved_army_to": move_dest.0,
            "war_target": target_tag.to_string(),
            "war_cb": goal.casus_belli,
            "marched_into_enemy": marched,
            "peace_terms_count": terms.len(),
            "war_visual_diff": (war_visual_diff * 1000.0).round() / 1000.0,
            "signals": { "day": day_signals, "month": month_signals, "war": war_signals },
        });

        game.return_to_menu()
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### 1444 player campaign loop".into(),
            String::new(),
            format!(
                "Opening sanity passed on {} (Paris luma {}, camera diff {}).",
                text(&record["began"]),
                text(&record["opening_luma"]),
                text(&record["opening_camera_diff"])
            ),
            format!(
                "Economy/actions: loan +{} ducats, hired advisor `{}`, building {:?}, army moved {} -> {}, monthly tick date {}.",
                text(&record["loan_treasury_delta"]),
                text(&record["hired_advisor"]),
                record["built_building"].as_str(),
                text(&record["moved_army_from"]),
                text(&record["moved_army_to"]),
                text(&record["after_month_date"])
            ),
            format!(
                "War & signals: declared on {} (CB `{}`), marched={}, peace terms {}, post-war frame diff {}, signals (day={}, month={}, war={}).",
                text(&record["war_target"]),
                text(&record["war_cb"]),
                text(&record["marched_into_enemy"]),
                text(&record["peace_terms_count"]),
                text(&record["war_visual_diff"]),
                text(&record["signals"]["day"]),
                text(&record["signals"]["month"]),
                text(&record["signals"]["war"]),
            ),
        ]
    }
}

/// Picks a deterministic 1444 war target for France (`ENG` preferred for its
/// Reconquest CB, falling back to `PRO` or `BRI`).
fn pick_war_target(game: &mut Game) -> Played<(CountryTag, WarGoal)> {
    for candidate in [*b"ENG", *b"PRO", *b"BRI"] {
        let tag = CountryTag(candidate);
        if let Ok(goals) = game.try_ask::<Vec<WarGoal>>(&DiplomacyRequest::WarGoals { country: tag }, Duration::from_secs(15))? {
            if let Some(best) = goals.iter().find(|g| g.casus_belli != "none").or_else(|| goals.first()) {
                return Ok((tag, best.clone()));
            }
        }
    }
    Err(Stop::Failed("no war goal available for FRA against ENG, PRO, or BRI".into()))
}
