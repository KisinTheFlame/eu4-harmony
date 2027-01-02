//! Compare the order of day boundaries and the commands they generate.
use super::{
    command_log::{compare, Log, Mode, SEED},
    gui_tour::{hosts::*, trace as publication, CLOSE, ECONOMY, MAINTENANCE, RAISE, SHIELD, TAX},
    Build, Game, Parameter, Parameters, Played, Stop, TypedScenario,
};
use eu4_harmony_remote::{
    menu::MenuRequest,
    script::Scope,
    session::Session,
    time::{self, Time, TimeRequest},
    CountryTag,
};
use serde::{Deserialize, Serialize};

pub struct SimulationOrder;

const SAVE: &str = "test-regular-1444";

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Record {
    #[serde(skip_serializing_if = "Option::is_none")]
    main: Option<Run>,
    #[serde(skip_serializing_if = "Option::is_none")]
    simulation: Option<Run>,
}

#[derive(Serialize, Deserialize)]
struct Run {
    start: eu4_harmony_remote::Date,
    end: eu4_harmony_remote::Date,
    thread: u32,
    commands: usize,
    ticks: Vec<usize>,
}
impl TypedScenario for SimulationOrder {
    type Record = Record;
    fn name(&self) -> &'static str {
        "simulation-order"
    }

    fn about(&self) -> &'static str {
        "compare commands across two consecutive days at speed 5 on the main and simulation threads"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn minutes(&self) -> u32 {
        3
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn mods(&self, _: &Parameters) -> Vec<std::path::PathBuf> {
        vec![crate::repo().join("xtask/src/scenario/mods/qa-custom-gui")]
    }

    fn saves(&self, _: &Parameters) -> Vec<String> {
        vec![SAVE.into()]
    }

    fn play_record(&self, game: &mut Game, _: &Parameters, record: &mut Record) -> Played<()> {
        let reference = play(game, Mode::Main, &mut record.main)?;
        let threaded = play(game, Mode::Simulation, &mut record.simulation)?;
        let (Some(main), Some(simulation)) = (&record.main, &record.simulation) else { return Err(Stop::Failed("missing thread comparison".into())) };
        game.check(main.start == simulation.start, "the saves started on different dates")?;
        compare(&reference, &threaded)
    }

    fn report_record(&self, record: &Record) -> Vec<String> {
        [("main", &record.main), ("simulation", &record.simulation)]
            .into_iter()
            .filter_map(|(mode, run)| {
                run.as_ref()
                    .map(|v| format!("On the {mode} thread, seed {SEED}, {} tracked commands, daily ticks at {}.", v.commands, serde_json::json!(v.ticks)))
            })
            .collect()
    }
}

fn play(game: &mut Game, mode: Mode, record: &mut Option<Run>) -> Played<Vec<String>> {
    let types = [&["setrandom", "daily_tick", "diplomaticactioncommand", "select_event_option", TAX][..], &MAINTENANCE, &["click_custom_button"]].concat();
    let mark = publication::start(game, mode, Some(&types))?;
    let session: Session = game.ask(&MenuRequest::Load { save: SAVE.into() })?;
    let () = game.ask(&TimeRequest::Pause {})?;
    let start: Time = game.ask(&TimeRequest::Get {})?;
    game.check(start.paused && start.date == session.date, "the save did not start paused")?;
    let england = CountryTag(*b"ENG");
    game.check(
        session.player == Some(england) && !session.observing && session.date.ymd() == (1444, 11, 11),
        format!("expected England on 1444.11.11, got {session:?}"),
    )?;
    settle();
    let setup_commands = mode.read(&mark.since(&game.user()?.core_log()))?.commands.len();
    visit(game, SHIELD)?;
    visit(game, ECONOMY)?;
    visit(game, SLIDER)?;
    visit(game, RAISE)?;
    click(game, ACTION)?;
    expect(game, Scope::Country(england), CLICKS, 1.)?;
    // A click takes several submissions. Keep both days uninterrupted.
    let advanced = game.advance(2)?;
    let now: Time = game.ask(&TimeRequest::Get {})?;
    game.check(
        advanced.stopped == time::Stop::Date && now.date.0 - session.date.0 == 48 && now.date == advanced.date && now.paused && now.speed == 5,
        format!("expected two consecutive days at speed 5 from {}, got {now:?} ({})", session.date, advanced.reason),
    )?;
    visit(game, CLOSE)?;
    click(game, TOP)?;
    expect(game, Scope::Country(england), CLICKS, 2.)?;
    let log = publication::finish(game, mode, mark, 1)?;
    game.check(log.commands.len() >= setup_commands, "command log lost its setup entries")?;
    let owner = log.owner;
    let Trace { commands, ticks } = trace(log, setup_commands)?;
    *record = Some(Run { start: session.date, end: now.date, thread: owner, commands: commands.len(), ticks });
    Ok(commands)
}

#[derive(Debug)]
struct Trace {
    commands: Vec<String>,
    ticks: Vec<usize>,
}

fn trace(log: Log, setup_commands: usize) -> Played<Trace> {
    let active = Log { owner: log.owner, commands: log.commands[setup_commands..].to_vec() };
    publication::stream(&active, 2)?;
    let commands: Vec<String> = log.commands.iter().map(|c| c.text.clone()).collect();
    let mut seeded = false;
    let mut ticks = Vec::new();
    let mut proposals = std::collections::BTreeSet::new();
    let mut reply = false;
    let mut maintenance = vec![];
    let mut buttons = vec![];
    let mut taxes = vec![];
    let mut choices = false;
    for (index, command) in log.commands.into_iter().enumerate() {
        let text = command.text;
        match command.kind.as_str() {
            "setrandom" if ticks.is_empty() => {
                if !text.contains(&format!(" seed={SEED} ")) {
                    return Err(Stop::Failed(format!("expected launch seed {SEED}, got {text}")));
                }
                // The load itself consumes draws. Later commands may report
                // a nonzero count by the time the session is ready.
                seeded |= text.split_ascii_whitespace().any(|token| token == "count=0");
            }
            "daily_tick" => ticks.push(index),
            // 0x4e87b0 writes the action state (+0x34) as type before
            // any nested values. An AI reply copies the original actor.
            "diplomaticactioncommand" => {
                let field = |key: &str| text.split_ascii_whitespace().find_map(|s| s.strip_prefix(key));
                if let Some(actor) = field("actor=") {
                    let target = field("recipient=").or_else(|| field("target=")).or_else(|| field("receiver="));
                    let pair = (actor.to_owned(), target.map(str::to_owned));
                    match (ticks.len(), field("type=")) {
                        (1, Some("0")) => {
                            proposals.insert(pair);
                        }
                        (2, Some("1" | "2")) if proposals.contains(&pair) => reply = true,
                        _ => {}
                    }
                }
            }
            "select_event_option" if !ticks.is_empty() => choices = true,
            kind if publication::player_command(&text, "ENG") => match kind {
                TAX => taxes.push(ticks.len()),
                "click_custom_button" if publication::country_button(&text, "ENG", "qa_pub_action", "ENG") => buttons.push(ticks.len()),
                k if MAINTENANCE.contains(&k) && ticks.len() == 2 => maintenance.push(command.kind),
                _ => {}
            },
            _ => {}
        }
    }
    if !seeded || !reply || !choices || buttons != [0, 2] || taxes != [0] || maintenance != MAINTENANCE {
        return Err(Stop::Failed(format!("incomplete command log (seeded={seeded}, ticks={ticks:?}, proposals={}, reply={reply}, choices={choices}, taxes={taxes:?}, buttons={buttons:?}, maintenance={maintenance:?})",proposals.len())));
    }
    Ok(Trace { commands, ticks })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(messages: &[String]) -> Played<Trace> {
        let mut lines = vec!["log tid=8 source=core drawing: simulation thread started (tid 8)".into()];
        lines.extend(messages.iter().map(|message| format!("log tid=8 source=core {message}")));
        trace(Mode::Simulation.read(&lines)?, 0)
    }

    fn example() -> Vec<String> {
        let mut payloads = vec![
            "setrandom={ tickstamp=99 seed=74681 count=0 }".to_string(),
            "setrandom={ tickstamp=101 seed=74681 count=668 }".into(),
            "raise_war_taxes={ tickstamp=110 sender=1 dummy=\"ENG\" dummy=yes }".into(),
            "click_custom_button={ tickstamp=110 sender=1 dummy=\"ENG\" dummy=\"qa_pub_action\" dummy=\"ENG\" dummy=-1 }".into(),
            "daily_tick={ tickstamp=117 identity=16 }".into(),
            "diplomaticactioncommand={ tickstamp=65535 type=0 actor=\"SWE\" recipient=\"DAN\" }".into(),
            "daily_tick={ tickstamp=118 identity=4995 }".into(),
            "diplomaticactioncommand={ tickstamp=65535 type=2 actor=\"SWE\" recipient=\"DAN\" }".into(),
            "select_event_option={ tickstamp=120 option=5 }".into(),
        ];
        payloads.extend(MAINTENANCE.map(|kind| format!("{kind}={{ tickstamp=121 sender=1 country=\"ENG\" }}")));
        payloads.push(payloads[3].clone());
        payloads.into_iter().enumerate().map(|(i, p)| format!("command #{i} id {i} {}: {p}", p.split_once('=').unwrap().0)).collect()
    }

    #[test]
    fn the_second_tick_must_stay_on_the_same_side_of_pending_commands() {
        let mut lines = example();
        let reference = read(&lines).unwrap();
        assert_eq!(reference.ticks, [4, 6]);
        lines[6] = lines[6].replace("tickstamp=118", "tickstamp=110");
        compare(&reference.commands, &read(&lines).unwrap().commands).unwrap();
        lines[6] = lines[7].replace("#7", "#6");
        lines[7] = example()[6].replace("#6", "#7");
        assert!(read(&lines).is_err());
    }

    #[test]
    fn reply_must_match_the_proposal() {
        let mut lines = example();
        lines[7] = lines[7].replace("type=2", "type=1");
        read(&lines).unwrap();
        lines[7] = lines[7].replace("DAN", "ENG");
        assert!(read(&lines).is_err());
    }

    #[test]
    fn compare_keeps_identities_and_payloads_and_rejects_missing_commands() {
        let reference = read(&example()).unwrap();
        for (index, old, new) in [(6, "identity=4995", "identity=4996"), (8, "option=5", "option=4")] {
            let mut lines = example();
            lines[index] = lines[index].replace(old, new);
            assert!(compare(&reference.commands, &read(&lines).unwrap().commands).is_err());
        }
        assert!(compare(&reference.commands[..6], &reference.commands).is_err());
    }

    #[test]
    fn empty_unseeded_truncated_or_unexercised_traces_are_not_a_pass() {
        assert!(read(&[]).is_err());
        for (old, new) in [
            ("#1", "#3"),
            ("type=2", "type=0"),
            ("type=0", "type=1"),
            ("sender=1", "sender=0"),
            ("change_maintenance", "other"),
            ("qa_pub_action", "other"),
            ("raise_war_taxes", "other"),
            ("count=0", "count=5"),
            ("seed=74681 count=668", "seed=1 count=668"),
            ("daily_tick", "other"),
            ("diplomaticactioncommand", "other"),
            ("select_event_option", "other"),
        ] {
            let lines: Vec<_> = example().iter().map(|line| line.replace(old, new)).collect();
            assert!(read(&lines).is_err(), "accepted a log without {old}");
        }
    }
}
