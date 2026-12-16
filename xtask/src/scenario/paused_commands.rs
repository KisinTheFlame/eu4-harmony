//! Event choices use the native event window's command sender. Closing the
//! window acknowledges the answer before its command necessarily executes.
use super::{
    command_log::{compare, Log, Mode},
    Build, Game, Parameter, Parameters, Played, Scenario, Stop,
};
use eu4_harmony_remote::{
    countries::{Country, CountryRequest},
    menu::MenuRequest,
    questions::{Question, QuestionRequest},
    session::Session,
    time::{Time, TimeRequest},
    Code, CountryTag, Date,
};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct PausedCommands;

const PLAYER: CountryTag = CountryTag(*b"TUR");
const EVENT: &str = "qa_drawing_crossings.2";

impl Scenario for PausedCommands {
    fn name(&self) -> &'static str {
        "paused-commands"
    }

    fn about(&self) -> &'static str {
        "compare the order, thread and effects of native event choices while paused"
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

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![crate::repo().join("xtask/src/scenario/mods/qa-drawing-crossings")]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let reference = play(game, Mode::Main, record)?;
        let threaded = play(game, Mode::Simulation, record)?;
        game.check(record["main"]["date"] == record["simulation"]["date"], "the campaigns started on different dates")?;
        game.check(record["main"]["prestige"] == record["simulation"]["prestige"], "prestige differed between the two campaigns")?;
        compare(&reference, &threaded)
    }

    fn report(&self, record: &Value) -> Vec<String> {
        ["main", "simulation"]
            .into_iter()
            .filter_map(|mode| {
                record.get(mode).map(|v| {
                    format!(
                        "On the {mode} thread ({}), paused on {}, answered questions {} in order. Prestige readings were {}.",
                        v["thread"], v["date"], v["questions"], v["prestige"]
                    )
                })
            })
            .collect()
    }
}

fn play(game: &mut Game, mode: Mode, record: &mut Value) -> Played<Vec<String>> {
    let mark = mode.start(game)?;
    let session: Session = game.ask(&MenuRequest::Start { country: Some(PLAYER) })?;
    let () = game.ask(&TimeRequest::Pause {})?;
    paused(game, session.date)?;
    let before = prestige(game)?;
    for _ in 0..2 {
        game.console(&format!("event {EVENT}"))?;
    }
    let questions: Vec<Question> = game.ask(&QuestionRequest::List {})?;
    let pending: Vec<_> = questions.iter().filter(|q| q.event == EVENT).collect();
    let [first, second] = pending.as_slice() else {
        return Err(Stop::Failed(format!("expected two {EVENT} questions, got {questions:?}")));
    };
    game.check(first.id != second.id, format!("both windows have question {}", first.id))?;
    // Both choices have the same effect. Distinguish them by the pending
    // event IDs and submit the newer question first.
    let order = [second.id, first.id];
    let mut observed = vec![before];
    for question in order {
        let answer = QuestionRequest::Answer { question, option: 0 };
        let () = game.ask(&answer)?;
        let repeated = game.try_ask::<()>(&answer, Duration::from_secs(10))?;
        game.check(matches!(&repeated, Err(e) if e.code == Code::NotFound), format!("repeated answer to {question}: {repeated:?}"))?;
        let expected = before + observed.len() as f64;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let value = prestige(game)?;
            if (value - expected).abs() < 0.0001 {
                observed.push(value);
                break;
            }
            game.check(value < expected && Instant::now() < deadline, format!("after question {question}, expected prestige {expected}, got {value}"))?;
        }
        paused(game, session.date)?;
    }
    let log = mode.finish(game, mark)?;
    let owner = log.owner;
    let commands = choices(log, order)?;
    record[mode.name()] = json!({"date":session.date, "thread":owner, "questions":order, "prestige":observed, "commands":commands});
    Ok(commands)
}

fn paused(game: &mut Game, date: Date) -> Played<()> {
    let now: Time = game.ask(&TimeRequest::Get {})?;
    game.check(now.paused && now.date == date, format!("expected a pause on {date}, got {now:?}"))
}

fn prestige(game: &mut Game) -> Played<f64> {
    let country: Country = game.ask_within(&CountryRequest::Get { country: PLAYER }, Duration::from_secs(10))?;
    Ok(country.prestige)
}

fn choices(log: Log, order: [u32; 2]) -> Played<Vec<String>> {
    let mut answers = Vec::new();
    for command in log.commands {
        let text = command.text;
        if command.kind == "daily_tick" {
            return Err(Stop::Failed(format!("daily tick while paused: {text}")));
        }
        if command.kind != "select_event_option" {
            continue;
        }
        // AI countries also choose event options at campaign start. Match
        // our pending IDs even if a duplicate lost its console scope flag.
        let pending = text.strip_suffix(" }").and_then(|s| s.rsplit_once(" id=")?.1.parse::<u32>().ok());
        let console = text.contains(" console_command=yes ");
        if !console && !pending.is_some_and(|id| order.contains(&id)) {
            continue;
        }
        if command.tid != log.owner {
            return Err(Stop::Failed(format!("expected thread {}, got {} for {text}", log.owner, command.tid)));
        }
        // The nested event ID names the event definition. The outer tail
        // identifies this particular pending event, even for identical choices.
        if !console || !text.contains(&format!(" option=0 scope={{ country=\"{PLAYER}\" ")) || pending.is_none() || order.get(answers.len()).copied() != pending
        {
            return Err(Stop::Failed(format!("expected questions {order:?} in order, unexpected command after {} answers: {text}", answers.len())));
        }
        answers.push(text);
    }
    if answers.len() != order.len() {
        return Err(Stop::Failed(format!("expected questions {order:?} in order, got {answers:?}")));
    }
    Ok(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<String> {
        let answer = |index: u32, pending: u32| {
            let id = index + 25;
            format!(
                "log tid=8 source=core command #{index} id {id} select_event_option: select_event_option={{ tickstamp=2240 identity={id} sender=1 \
                 event={{ id=37300002 type=53 }} option=0 scope={{ country=\"TUR\" seed=42 random=42 console_command=yes }} id={pending} }}"
            )
        };
        vec![
            "log tid=8 source=core drawing: simulation thread started (tid 8)".into(),
            "log tid=3 source=core command #0 id 25 select_event_option: select_event_option={ tickstamp=92 option=1 scope={ country=\"GOT\" } id=10 }".into(),
            answer(1, 12),
            answer(2, 11),
        ]
    }

    fn read(lines: &[String]) -> Played<Vec<String>> {
        choices(Mode::Simulation.read(lines)?, [12, 11])
    }

    #[test]
    fn compare_uses_native_payloads_without_frame_timing_or_ai_choices() {
        let answers = read(&sample()).unwrap();
        assert_eq!(answers.len(), 2);
        let mut lines = sample();
        lines[2] = lines[2].replace("tickstamp=2240", "tickstamp=55");
        compare(&answers, &read(&lines).unwrap()).unwrap();
        for field in ["sender=1", "seed=42", "identity=26", "id=37300002"] {
            let mut lines = sample();
            lines[2] = lines[2].replace(field, &format!("{field}9"));
            assert!(compare(&answers, &read(&lines).unwrap()).is_err(), "ignored {field}");
        }
    }

    #[test]
    fn missing_repeated_misrouted_reordered_and_unpaused_answers_fail() {
        assert!(read(&sample()[..3]).is_err());
        assert!(choices(Mode::Simulation.read(&sample()).unwrap(), [11, 12]).is_err());
        for (from, to) in [("tid=8", "tid=3"), ("id=12", "id=11"), ("option=0", "option=1"), ("TUR", "BOH")] {
            let mut lines = sample();
            lines[2] = lines[2].replace(from, to);
            assert!(read(&lines).is_err(), "accepted {from} changed to {to}");
        }
        let mut lines = sample();
        lines.push(lines[3].replace("#2", "#3"));
        assert!(read(&lines).is_err());
        lines[4] = "log tid=8 source=core command #3 id 28 daily_tick: daily_tick={ tickstamp=2241 identity=28 }".into();
        assert!(read(&lines).is_err());
    }
}
