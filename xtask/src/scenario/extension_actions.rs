//! `extension-actions`: live extension action and signal loop on the player
//! build.
//!
//! Loads two minimal test mods (`qa-orders` and `qa-orders-peer`) in a real
//! 1444 France campaign and coordinates deterministic lockstep phases through
//! script flags and variables to verify:
//! 1. Extension orders (`route_to`, `move`, `stop`) are refused `not_ready`
//!    while the game is paused;
//! 2. An extension can query and order a lead army that has an attached
//!    follower (`route_by == "this_mod"`), propagating both `move` and `stop`
//!    to the follower while still rejecting orders on the attached follower;
//! 3. `OwnGuard` keeps `on_army_ordered` silent during an extension's own
//!    orders and the engine's recursive follower updates;
//! 4. A peer extension taking over the route flips ownership (`other_mod` <->
//!    `this_mod`) without raising a player `on_army_ordered` signal;
//! 5. A player (remote-control) override revokes the extension's receipt, sets
//!    `route_by == "player_or_game"`, and delivers `on_army_ordered(leader_id)`,
//!    after which both leader and follower arrive together and detach cleanly.
use super::{logs::Mark, text, Build, Game, Parameter, Parameters, Played, Scenario, Stop};
use eu4_harmony_remote::{
    armies::{Army, ArmyKind, ArmyRequest, Blocked},
    menu::MenuRequest,
    provinces::{Neighbor, ProvinceRequest, ProvinceSnapshot},
    script::{FlagState, Scope, ScriptRequest},
    session::Session,
    time::TimeRequest,
    ArmyId, ArmyList, CountryTag, ProvinceId,
};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct ExtensionActions;

const MODS: [&str; 2] = ["qa-orders", "qa-orders-peer"];
const ORDERS_CHECKS: [&str; 5] = ["paused_refused", "ext_move_and_stop", "own_guard_silent", "peer_takeover", "player_override"];
const PEER_CHECKS: [&str; 1] = ["takeover"];
const FLAG_WAIT: Duration = Duration::from_secs(20);

impl Scenario for ExtensionActions {
    fn name(&self) -> &'static str {
        "extension-actions"
    }

    fn about(&self) -> &'static str {
        "live extension action and signal loop: paused refusal, lead-army with follower move/stop, OwnGuard suppression, multi-extension route_by handoff, and player override"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Player
    }

    fn minutes(&self) -> u32 {
        2
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        MODS.iter().map(|m| crate::repo().join("xtask/src/scenario/mods").join(m)).collect()
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let fra = CountryTag(*b"FRA");
        let scope = Scope::Country(fra);
        let user = game.user()?;
        let orders_mark = Mark::of_extension(&user, MODS[0]);
        let peer_mark = Mark::of_extension(&user, MODS[1]);

        let began: Session = game.ask(&MenuRequest::Start { country: Some(fra) })?;
        let () = game.ask(&TimeRequest::Pause {})?;

        let (leader_id, origin, dest_a, dest_b) = pick_army_and_neighbors(game, fra)?;
        let follower_id: ArmyId = game.ask(&ArmyRequest::Split { army: leader_id })?;
        let () = game.ask(&ArmyRequest::Attach { army: follower_id, target: leader_id })?;

        let () = game.ask_as_game(&ScriptRequest::SetVariable { scope, name: "qa_ord_origin".into(), value: f64::from(origin.0) })?;
        let () = game.ask_as_game(&ScriptRequest::SetVariable { scope, name: "qa_ord_dest_a".into(), value: f64::from(dest_a.0) })?;
        let () = game.ask_as_game(&ScriptRequest::SetVariable { scope, name: "qa_ord_dest_b".into(), value: f64::from(dest_b.0) })?;

        // Phase 1: paused refusal for extension route_to / move / stop.
        let () = game.ask_as_game(&ScriptRequest::SetFlag { scope, name: "qa_ord_p1_go".into() })?;
        wait_flag(game, scope, "qa_ord_p1_done", FLAG_WAIT)?;

        // Phase 2: running extension orders lead army with attached follower,
        // verifies follower move/stop propagation and route_by == "this_mod".
        let () = game.ask(&TimeRequest::SetSpeed { speed: 1 })?;
        let () = game.ask(&TimeRequest::Resume {})?;
        let () = game.ask_as_game(&ScriptRequest::SetFlag { scope, name: "qa_ord_p2_go".into() })?;
        wait_flag(game, scope, "qa_ord_p2_done", FLAG_WAIT)?;
        let () = game.ask(&TimeRequest::Pause {})?;

        // Advance 2 days so any queued native hooks flush to extensions, then
        // confirm OwnGuard kept on_army_ordered silent and route_by stayed "this_mod".
        let _ = game.run(2)?;
        let () = game.ask_as_game(&ScriptRequest::SetFlag { scope, name: "qa_ord_p2_verify".into() })?;
        wait_flag(game, scope, "qa_ord_p2_verified", FLAG_WAIT)?;

        // Phase 3: peer extension takes over leader's route to dest_b.
        let () = game.ask(&TimeRequest::SetSpeed { speed: 1 })?;
        let () = game.ask(&TimeRequest::Resume {})?;
        let () = game.ask_as_game(&ScriptRequest::SetFlag { scope, name: "qa_ord_peer_go".into() })?;
        wait_flag(game, scope, "qa_ord_peer_done", FLAG_WAIT)?;
        let () = game.ask(&TimeRequest::Pause {})?;

        let _ = game.run(1)?;
        let () = game.ask_as_game(&ScriptRequest::SetFlag { scope, name: "qa_ord_p3_go".into() })?;
        wait_flag(game, scope, "qa_ord_p3_done", FLAG_WAIT)?;

        // Phase 4: player (remote control) overrides route back to dest_a,
        // revoking extension receipt and delivering on_army_ordered(leader_id).
        let () = game.ask(&ArmyRequest::Move { army: leader_id, province: dest_a, transports: None })?;
        let _ = game.run(1)?;
        let () = game.ask_as_game(&ScriptRequest::SetFlag { scope, name: "qa_ord_p4_go".into() })?;
        wait_flag(game, scope, "qa_ord_p4_done", FLAG_WAIT)?;

        // Phase 5: both leader and follower arrive together at dest_a, clear route/route_by,
        // and detach + merge cleanly.
        let arrived_date = game.run(30)?;
        let leader_after: Army = game.ask(&ArmyRequest::Get { army: leader_id })?;
        let follower_after: Army = game.ask(&ArmyRequest::Get { army: follower_id })?;
        game.check(
            leader_after.province == Some(dest_a) && leader_after.route.is_empty() && leader_after.route_by.is_none(),
            format!(
                "leader {} did not arrive cleanly at {} (prov={:?}, route={:?}, route_by={:?})",
                leader_id.0, dest_a.0, leader_after.province, leader_after.route, leader_after.route_by
            ),
        )?;
        game.check(
            follower_after.province == Some(dest_a) && follower_after.route.is_empty(),
            format!(
                "follower {} did not arrive cleanly at {} with leader {} (prov={:?}, route={:?})",
                follower_id.0, dest_a.0, leader_id.0, follower_after.province, follower_after.route
            ),
        )?;
        let () = game.ask(&ArmyRequest::Detach { army: follower_id })?;
        let detached: Army = game.ask(&ArmyRequest::Get { army: follower_id })?;
        game.check(
            !detached.blocked.contains(&Blocked::Attached),
            format!("follower {} stayed Blocked::Attached after detach: {:?}", follower_id.0, detached.blocked),
        )?;
        let () = game.ask(&ArmyRequest::Merge { armies: ArmyList(vec![leader_id, follower_id]) })?;

        game.return_to_menu()?;

        let orders_lines = orders_mark.extension_messages(&user, MODS[0]);
        let peer_lines = peer_mark.extension_messages(&user, MODS[1]);
        let missing_orders: Vec<&str> = ORDERS_CHECKS.iter().copied().filter(|c| !orders_lines.iter().any(|l| l == &format!("qa-orders ok {c}"))).collect();
        let failed_orders: Vec<&String> = orders_lines.iter().filter(|l| l.starts_with("qa-orders FAIL")).collect();
        let missing_peer: Vec<&str> = PEER_CHECKS.iter().copied().filter(|c| !peer_lines.iter().any(|l| l == &format!("qa-orders-peer ok {c}"))).collect();
        let failed_peer: Vec<&String> = peer_lines.iter().filter(|l| l.starts_with("qa-orders-peer FAIL")).collect();
        let stopped = |lines: &[String]| lines.iter().any(|l| l.starts_with("stopped:"));

        *record = json!({
            "began": began.date.to_string(),
            "arrived_date": arrived_date.to_string(),
            "origin": origin.0,
            "dest_a": dest_a.0,
            "dest_b": dest_b.0,
            "orders_passed": ORDERS_CHECKS.len() - missing_orders.len(),
            "orders_missing": missing_orders,
            "orders_failed": failed_orders,
            "orders_stopped": stopped(&orders_lines),
            "peer_passed": PEER_CHECKS.len() - missing_peer.len(),
            "peer_missing": missing_peer,
            "peer_failed": failed_peer,
            "peer_stopped": stopped(&peer_lines),
            "logs": {
                "qa-orders": orders_lines,
                "qa-orders-peer": peer_lines,
            },
        });

        game.check(
            missing_orders.is_empty() && failed_orders.is_empty() && !stopped(&orders_lines),
            format!("qa-orders missing={missing_orders:?}, failed={failed_orders:?}, stopped={}; logs={orders_lines:?}", stopped(&orders_lines)),
        )?;
        game.check(
            missing_peer.is_empty() && failed_peer.is_empty() && !stopped(&peer_lines),
            format!("qa-orders-peer missing={missing_peer:?}, failed={failed_peer:?}, stopped={}; logs={peer_lines:?}", stopped(&peer_lines)),
        )?;
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### Live extension actions and signals".into(),
            String::new(),
            format!(
                "FRA campaign {} -> {}: origin {}, dest_a {}, dest_b {}.",
                text(&record["began"]),
                text(&record["arrived_date"]),
                text(&record["origin"]),
                text(&record["dest_a"]),
                text(&record["dest_b"]),
            ),
            format!(
                "Checks passed: qa-orders {}/{} (failed {}, stopped={}), qa-orders-peer {}/{} (failed {}, stopped={}).",
                text(&record["orders_passed"]),
                ORDERS_CHECKS.len(),
                record["orders_failed"].as_array().map_or(0, Vec::len),
                text(&record["orders_stopped"]),
                text(&record["peer_passed"]),
                PEER_CHECKS.len(),
                record["peer_failed"].as_array().map_or(0, Vec::len),
                text(&record["peer_stopped"]),
            ),
        ]
    }
}

fn pick_army_and_neighbors(game: &mut Game, owner: CountryTag) -> Played<(ArmyId, ProvinceId, ProvinceId, ProvinceId)> {
    let armies: Vec<Army> = game.ask(&ArmyRequest::List {})?;
    for army in armies.iter().filter(|a| a.kind == ArmyKind::Army && a.blocked.is_empty() && a.regiments >= 2) {
        let Some(origin) = army.province else { continue };
        let solo_here = armies.iter().filter(|other| other.kind == ArmyKind::Army && other.province == Some(origin)).count() == 1;
        if !solo_here {
            continue;
        }
        let neighbors: Vec<Neighbor> = game.ask(&ProvinceRequest::Neighbors { province: origin })?;
        let mut own_neighbors = Vec::new();
        for n in neighbors {
            if let Ok(ps) = game.try_ask::<ProvinceSnapshot>(&ProvinceRequest::Get { province: n.province }, Duration::from_secs(15))? {
                if ps.owner == Some(owner) {
                    own_neighbors.push(n.province);
                    if own_neighbors.len() == 2 {
                        return Ok((army.id, origin, own_neighbors[0], own_neighbors[1]));
                    }
                }
            }
        }
    }
    Err(Stop::Failed(format!("{owner} has no solo idle land army with >= 2 regiments and two owned land neighbors")))
}

fn wait_flag(game: &mut Game, scope: Scope, name: &str, timeout: Duration) -> Played<()> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let state: FlagState = game.ask_as_game(&ScriptRequest::Flag { scope, name: name.into() })?;
        if state.set {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(Stop::Failed(format!("timed out waiting for script flag {name:?}")))
}
