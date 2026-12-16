//! Compare the order of day boundaries and the commands they generate.
//! Loading the same save twice in one EU4 process does not reset its RNG.
use super::{logs::Mark, Build, Game, Parameter, Parameters, Played, Scenario, Stop};
use eu4_harmony_remote::{
    menu::MenuRequest,
    session::Session,
    time::{self, Time, TimeRequest},
};
use serde_json::{json, Value};

pub struct SimulationOrder;

const SAVE: &str = "test-regular-1444";
const SEED: u32 = 74681;
const COMMANDS: &str = r#"[command-log]
enabled = true
types = ["setrandom", "daily_tick", "diplomaticactioncommand", "select_event_option"]
"#;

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
        let reference = play(game, true, record)?;
        let threaded = play(game, false, record)?;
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

fn play(game: &mut Game, main_thread: bool, record: &mut Value) -> Played<Vec<String>> {
    let user = game.user()?;
    let mark = Mark::of(&user);
    let mut options = COMMANDS.to_owned();
    if main_thread {
        options.push_str("[test-switches]\ngame-paths = [\"drawing-thread\"]\n");
    }
    game.options(Some(options));
    game.restart_with_seed(Some(SEED))?;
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
    // time.get can answer before the paused frame executes its event
    // choices. Leave the session normally before ending its process.
    game.return_to_menu()?;
    game.end();
    let lines = mark.since(&user.core_log());
    let mode = if main_thread { "main" } else { "simulation" };
    let expected = if main_thread { "drawing: simulation on the main thread," } else { "drawing: simulation thread started (tid " };
    let core = eu4_harmony_logging::CORE;
    let tid = |line: &str| line.split_once(" tid=")?.1.split_once(' ')?.0.parse::<u32>().ok();
    let owner = lines.iter().find(|line| eu4_harmony_logging::record_message(line, core).is_some_and(|m| m.starts_with(expected))).and_then(|line| tid(line));
    game.check(owner.is_some(), format!("missing {expected}"))?;
    let mut messages = Vec::new();
    for line in &lines {
        if let Some(command) = eu4_harmony_logging::record_message(line, core).filter(|m| m.starts_with("command #")) {
            if command.contains(" daily_tick:") {
                game.check(tid(line) == owner, format!("the {mode} thread did not execute {command}"))?;
            }
            messages.push(command.to_owned());
        }
    }
    let Trace { commands, ticks } = read(&messages)?;
    record[mode] = json!({"start":session.date,"end":now.date,"thread":owner,"commands":commands.len(),"ticks":ticks});
    Ok(commands)
}

#[derive(Debug)]
struct Trace {
    commands: Vec<String>,
    ticks: Vec<usize>,
}

fn read(messages: &[String]) -> Played<Trace> {
    let mut commands = Vec::new();
    let mut seeded = false;
    let mut ticks = Vec::new();
    let mut diplomacy = false;
    let mut choices = false;
    for line in messages.iter().filter_map(|line| line.strip_prefix("command #")) {
        let malformed = || Stop::Failed(format!("unrecognized command in log: {line}"));
        let (index, command) = line.split_once(' ').ok_or_else(malformed)?;
        if index.parse::<usize>().ok() != Some(commands.len()) {
            return Err(Stop::Failed(format!("expected command #{}, got #{index}", commands.len())));
        }
        let (header, body) = command.split_once(": ").ok_or_else(malformed)?;
        match header.rsplit_once(' ').ok_or_else(malformed)?.1 {
            "setrandom" if ticks.is_empty() => {
                if !body.contains(&format!(" seed={SEED} ")) {
                    return Err(Stop::Failed(format!("expected launch seed {SEED}, got {command}")));
                }
                // The load itself consumes draws. Later commands may report
                // a nonzero count by the time the session is ready.
                seeded |= body.split_ascii_whitespace().any(|token| token == "count=0");
            }
            "daily_tick" => ticks.push(commands.len()),
            "diplomaticactioncommand" if !ticks.is_empty() => diplomacy = true,
            "select_event_option" if !ticks.is_empty() => choices = true,
            _ => {}
        }
        // A command can wait for a different number of frames. Keep its
        // identity, sender, full payload and position in the executed stream.
        let (left, right) = command.split_once(" tickstamp=").ok_or_else(malformed)?;
        let (_, rest) = right.split_once(' ').ok_or_else(malformed)?;
        commands.push(format!("{left} {rest}"));
    }
    if !seeded || ticks.len() != 2 || !diplomacy || !choices {
        return Err(Stop::Failed(format!("incomplete command log (seeded={seeded}, daily ticks={ticks:?}, diplomacy={diplomacy}, choices={choices})")));
    }
    Ok(Trace { commands, ticks })
}

fn compare(reference: &[String], threaded: &[String]) -> Played<()> {
    for i in 0..reference.len().max(threaded.len()) {
        if reference.get(i) != threaded.get(i) {
            let at = |commands: &[String]| commands.get(i).map_or("<end>", String::as_str).chars().take(200).collect::<String>();
            return Err(Stop::Failed(format!("command #{i} differs: main thread {}, simulation thread {}", at(reference), at(threaded))));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
