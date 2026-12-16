//! Compare the order of day boundaries and the commands they generate.
use super::{
    command_log::{compare, Log, Mode, SEED},
    Build, Game, Parameter, Parameters, Played, Scenario, Stop,
};
use eu4_harmony_remote::{
    menu::MenuRequest,
    session::Session,
    time::{self, Time, TimeRequest},
};
use serde_json::{json, Value};

pub struct SimulationOrder;

const SAVE: &str = "test-regular-1444";

impl Scenario for SimulationOrder {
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
        1
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn saves(&self, _: &Parameters) -> Vec<String> {
        vec![SAVE.into()]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let reference = play(game, Mode::Main, record)?;
        let threaded = play(game, Mode::Simulation, record)?;
        game.check(record["main"]["start"] == record["simulation"]["start"], "the saves started on different dates")?;
        compare(&reference, &threaded)
    }

    fn report(&self, record: &Value) -> Vec<String> {
        ["main", "simulation"]
            .into_iter()
            .filter_map(|mode| {
                record.get(mode).map(|v| format!("On the {mode} thread, seed {SEED}, {} tracked commands, daily ticks at {}.", v["commands"], v["ticks"]))
            })
            .collect()
    }
}

fn play(game: &mut Game, mode: Mode, record: &mut Value) -> Played<Vec<String>> {
    let mark = mode.start(game)?;
    let session: Session = game.ask(&MenuRequest::Load { save: SAVE.into() })?;
    let () = game.ask(&TimeRequest::Pause {})?;
    let start: Time = game.ask(&TimeRequest::Get {})?;
    game.check(start.paused && start.date == session.date, "the save did not start paused")?;
    let advanced = game.advance(2)?;
    let now: Time = game.ask(&TimeRequest::Get {})?;
    game.check(
        advanced.stopped == time::Stop::Date && now.date.0 - session.date.0 == 48 && now.date == advanced.date && now.paused && now.speed == 5,
        format!("expected two consecutive days at speed 5 from {}, got {now:?} ({})", session.date, advanced.reason),
    )?;
    let log = mode.finish(game, mark)?;
    let owner = log.owner;
    let Trace { commands, ticks } = trace(log)?;
    record[mode.name()] = json!({"start":session.date,"end":now.date,"thread":owner,"commands":commands.len(),"ticks":ticks});
    Ok(commands)
}

#[derive(Debug)]
struct Trace {
    commands: Vec<String>,
    ticks: Vec<usize>,
}

fn trace(log: Log) -> Played<Trace> {
    let mut commands = Vec::new();
    let mut seeded = false;
    let mut ticks = Vec::new();
    let mut diplomacy = false;
    let mut choices = false;
    for command in log.commands {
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
            "daily_tick" => {
                if command.tid != log.owner {
                    return Err(Stop::Failed(format!("expected thread {}, got {} for {text}", log.owner, command.tid)));
                }
                ticks.push(commands.len());
            }
            "diplomaticactioncommand" if !ticks.is_empty() => diplomacy = true,
            "select_event_option" if !ticks.is_empty() => choices = true,
            _ => {}
        }
        commands.push(text);
    }
    if !seeded || ticks.len() != 2 || !diplomacy || !choices {
        return Err(Stop::Failed(format!("incomplete command log (seeded={seeded}, daily ticks={ticks:?}, diplomacy={diplomacy}, choices={choices})")));
    }
    Ok(Trace { commands, ticks })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(messages: &[String]) -> Played<Trace> {
        let mut lines = vec!["log tid=8 source=core drawing: simulation thread started (tid 8)".into()];
        lines.extend(messages.iter().map(|message| format!("log tid=8 source=core {message}")));
        trace(Mode::Simulation.read(&lines)?)
    }

    fn example() -> Vec<String> {
        [
            "command #0 id 2 setrandom: setrandom={ tickstamp=99 seed=74681 count=0 }",
            "command #1 id 15 setrandom: setrandom={ tickstamp=101 seed=74681 count=668 }",
            "command #2 id 16 daily_tick: daily_tick={ tickstamp=117 identity=16 }",
            "command #3 id 4988 diplomaticactioncommand: diplomaticactioncommand={ tickstamp=65535 actor=\"SWE\" }",
            "command #4 id 4995 daily_tick: daily_tick={ tickstamp=118 identity=4995 }",
            "command #5 id 4996 diplomaticactioncommand: diplomaticactioncommand={ tickstamp=65535 actor=\"INN\" }",
            "command #6 id 4997 select_event_option: select_event_option={ tickstamp=120 option=5 }",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn the_second_tick_must_stay_on_the_same_side_of_pending_commands() {
        let mut lines = example();
        let reference = read(&lines).unwrap();
        lines[4] = lines[4].replace("tickstamp=118", "tickstamp=110");
        compare(&reference.commands, &read(&lines).unwrap().commands).unwrap();
        lines[4] = lines[5].replace("#5", "#4");
        lines[5] = example()[4].replace("#4", "#5");
        let threaded = read(&lines).unwrap();
        assert_eq!(reference.ticks, [2, 4]);
        assert_eq!(threaded.ticks, [2, 5]);
        assert!(matches!(compare(&reference.commands, &threaded.commands), Err(Stop::Failed(why)) if why.contains("command #4 differs")));
    }

    #[test]
    fn compare_keeps_identities_and_payloads_and_rejects_missing_commands() {
        let reference = read(&example()).unwrap();
        for (index, old, new) in [(4, "identity=4995", "identity=4996"), (6, "option=5", "option=4")] {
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
