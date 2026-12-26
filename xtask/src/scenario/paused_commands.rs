//! Event choices use the native event window's command sender. Closing the
//! window acknowledges the answer before its command necessarily executes.
use super::{
    command_log::{compare, Log, Mode},
    days_between,
    gui_tour::{check_taxes, hosts::*, trace, Click, CLOSE, ECONOMY, FRANCE, MAINTENANCE, MISSIONS_TAB, RAISE, SHIELD, TAX},
    visual, Build, Game, Parameter, Parameters, Played, Stop, TypedScenario,
};
use eu4_harmony_remote::{
    countries::{Country, CountryRequest},
    menu::{MenuRequest, Save},
    questions::{Question, QuestionRequest},
    script::Scope,
    session::{Session, SessionRequest},
    time::{Time, TimeRequest},
    Code, CountryTag, Date,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct PausedCommands;
#[derive(PartialEq, Serialize, Deserialize)]
struct SavedState {
    date: Date,
    player: Option<CountryTag>,
    clicks: f64,
    actor: f64,
    prestige: f64,
}

const PLAYER: CountryTag = CountryTag(*b"TUR");
const EVENT: &str = "qa_drawing_crossings.2";

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Record {
    #[serde(skip_serializing_if = "Option::is_none")]
    main: Option<Run>,
    #[serde(skip_serializing_if = "Option::is_none")]
    simulation: Option<Run>,
}

#[derive(Serialize, Deserialize)]
struct Run {
    date: Date,
    thread: u32,
    questions: [u32; 2],
    prestige: Vec<f64>,
    commands: usize,
    state: SavedState,
}
impl TypedScenario for PausedCommands {
    type Record = Record;
    fn name(&self) -> &'static str {
        "paused-commands"
    }

    fn about(&self) -> &'static str {
        "compare the order, thread and effects of event choices and paused interface commands across a day, device reset, viewer changes and an in-game load"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn minutes(&self) -> u32 {
        4
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![crate::repo().join("xtask/src/scenario/mods/qa-drawing-crossings"), crate::repo().join("xtask/src/scenario/mods/qa-custom-gui")]
    }

    fn play_record(&self, game: &mut Game, _: &Parameters, record: &mut Record) -> Played<()> {
        let reference = play(game, Mode::Main, &mut record.main)?;
        let threaded = play(game, Mode::Simulation, &mut record.simulation)?;
        let (Some(main), Some(simulation)) = (&record.main, &record.simulation) else { return Err(Stop::Failed("missing thread comparison".into())) };
        game.check(main.date == simulation.date, "the sessions started on different dates")?;
        game.check(main.prestige == simulation.prestige, "prestige differed between the two sessions")?;
        game.check(main.state == simulation.state, "paused state differs across sessions")?;
        compare(&reference, &threaded)
    }

    fn report_record(&self, record: &Record) -> Vec<String> {
        [("main", &record.main), ("simulation", &record.simulation)]
            .into_iter()
            .filter_map(|(mode, run)| {
                run.as_ref().map(|v| {
                    format!(
                        "On the {mode} thread ({}), paused on {}, answered questions {} in order. Prestige readings were {}.",
                        v.thread,
                        v.date,
                        serde_json::json!(v.questions),
                        serde_json::json!(v.prestige)
                    )
                })
            })
            .collect()
    }
}

fn play(game: &mut Game, mode: Mode, record: &mut Option<Run>) -> Played<Vec<String>> {
    let mark = trace::start(game, mode, Some(&[]))?;
    let session: Session = game.ask(&MenuRequest::Start { country: Some(PLAYER) })?;
    let () = game.ask(&TimeRequest::Pause {})?;
    let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
    paused(game, session.date)?;
    key(game, "escape")?;
    let opening: Vec<Question> = game.ask(&QuestionRequest::List {})?;
    for q in opening {
        if let Some(option) = q.options.first() {
            let () = game.ask(&QuestionRequest::Answer { question: q.id, option: option.option })?;
        }
    }
    settle();
    let path = game.user()?.core_log();
    // Main-menu setup and the initial unpaused session-entry frame run before
    // the paused session is established, as in gui-tour.
    let prefix = mode.read(&mark.since(&path))?.commands.len();
    let session_slice = |mut log: Log, game: &Game| -> Played<Log> {
        game.check(log.commands.len() >= prefix, "command log lost its initial entries")?;
        log.commands.drain(..prefix);
        Ok(log)
    };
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
    visit(game, SHIELD)?;
    visit(game, ECONOMY)?;
    hover(game, RAISE)?;
    hover(game, ACTION)?;
    click(game, RAISE)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while let Err(err) = check_taxes(game, true) {
        if Instant::now() >= deadline {
            return Err(err);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    paused(game, session.date)?;
    visit(game, SLIDER)?;
    click(game, ACTION)?;
    expect(game, TUR, CLICKS, 1.)?;
    paused(game, session.date)?;
    visit(game, MISSIONS_TAB)?;
    hover(game, MISSION_ACTION)?;
    click(game, MISSION_ACTION)?;
    expect(game, TUR, CLICKS, 2.)?;
    visit(game, CLOSE)?;
    paused(game, session.date)?;
    let paused_mark = session_slice(mode.read(&mark.since(&path))?, game)?;
    trace::stream(&paused_mark, 0)?;
    check_inputs(&paused_mark)?;
    let mut compared = choices(paused_mark, order)?;

    let day_two = game.advance(1)?.date;
    game.check(days_between(session.date, day_two) == 1, "expected a single day")?;
    paused(game, day_two)?;
    save(game, day_two)?;
    game.console("fullscreen")?;
    game.console("fullscreen")?;
    visual::capture(game, Some(25))?.assert_not_blank(game, "device reset")?;
    hover(game, TOP)?;
    click(game, TOP)?;
    expect(game, TUR, CLICKS, 3.)?;
    paused(game, day_two)?;
    switch_viewers(game, mode)?;
    paused(game, day_two)?;
    let pre_load = session_slice(mode.read(&mark.since(&path))?, game)?;
    let pre_load_raw_len = prefix + pre_load.commands.len();
    let pre_load_commands = trace::stream(&pre_load, 1)?;

    let loaded: Session = game.ask(&MenuRequest::Load { save: "autosave".into() })?;
    let () = game.ask(&TimeRequest::Pause {})?;
    settle();
    let post_load_prefix = mode.read(&mark.since(&path))?.commands.len();
    game.check(post_load_prefix >= pre_load_raw_len, "command log lost entries across in-game load")?;
    game.check(
        loaded.date == day_two && loaded.player == Some(PLAYER) && !loaded.observing && loaded.number != session.number,
        format!("unexpected in-game load: {loaded:?}"),
    )?;
    expect(game, TUR, CLICKS, 2.)?;
    expect(game, Scope::Country(FRANCE), CLICKS, 0.)?;
    // Both modes share the game's own behavior: the load leaves its modal
    // in-game menu open, and the top bar takes no click until it closes.
    click(game, TOP)?;
    settle();
    expect(game, TUR, CLICKS, 2.)?;
    close_menu_after_load(game)?;
    click(game, TOP)?;
    expect(game, TUR, CLICKS, 3.)?;
    paused(game, day_two)?;
    settle();
    let state = SavedState {
        date: loaded.date,
        player: loaded.player,
        clicks: variable(game, TUR, CLICKS)?,
        actor: variable(game, TUR, "qa_pub_actor_clicks")?,
        prestige: prestige(game)?,
    };
    // Capture the in-session stream before menu.return rebuilds the front-end map on the main thread.
    let post_load_raw = mode.read(&mark.since(&path))?;
    let _ = trace::finish(game, mode, mark, 6)?;
    game.check(post_load_raw.commands.len() >= post_load_prefix, "command log lost post-load entries")?;
    let post_load = Log { owner: post_load_raw.owner, commands: post_load_raw.commands[post_load_prefix..].to_vec() };
    let post_load_commands = trace::stream(&post_load, 0)?;
    let mut combined = pre_load;
    combined.commands.extend(post_load.commands);
    game.check(expected_actors(&combined), "unexpected button actor, target or extra execution across viewer changes and in-game load")?;
    for c in &combined.commands {
        let kind = c.kind.as_str();
        if (MAINTENANCE.contains(&kind) || kind == TAX || kind == "click_custom_button")
            && (trace::player_command(&c.text, "TUR") || trace::player_command(&c.text, "FRA"))
        {
            let Some(payload) = c.text.strip_prefix("sender=").or_else(|| c.text.split_once(" sender=").map(|(_, p)| p)) else {
                return Err(Stop::Failed(format!("missing sender in interface command: {}", c.text)));
            };
            compared.push(format!("{kind} sender={payload}"));
        }
    }
    *record = Some(Run {
        date: session.date,
        thread: combined.owner,
        questions: order,
        prestige: observed,
        commands: pre_load_commands.len() + post_load_commands.len(),
        state,
    });
    Ok(compared)
}

const TUR: Scope = Scope::Country(PLAYER);

fn expected_actors(stream: &Log) -> bool {
    let mut buttons = stream.commands.iter().filter(|c| c.kind == "click_custom_button" && c.text.contains("qa_pub_action"));
    let actors = ["TUR", "TUR", "TUR", "FRA", "FRA", "TUR"];
    actors.into_iter().all(|actor| buttons.next().is_some_and(|c| trace::country_button(&c.text, actor, "qa_pub_action", actor))) && buttons.next().is_none()
}

fn check_inputs(log: &Log) -> Played<()> {
    let mut inputs = vec![];
    for c in &log.commands {
        let kind = c.kind.as_str();
        if trace::player_command(&c.text, "TUR")
            && (MAINTENANCE.contains(&kind) || kind == TAX || kind == "click_custom_button" && trace::country_button(&c.text, "TUR", "qa_pub_action", "TUR"))
        {
            inputs.push(kind);
        }
    }
    if inputs.iter().filter(|&&k| k == TAX).count() != 1
        || inputs.iter().filter(|&&k| k == "click_custom_button").count() != 2
        || !MAINTENANCE.iter().all(|k| inputs.contains(k))
    {
        return Err(Stop::Failed(format!("unexpected paused commands: {inputs:?}")));
    }
    Ok(())
}

fn hover(game: &mut Game, point: Click) -> Played<()> {
    move_to(game, NEUTRAL)?;
    settle();
    let base = visual::capture(game, None)?;
    move_to(game, point)?;
    settle();
    let shown = visual::capture(game, None)?;
    shown.assert_not_blank(game, "paused hover")?;
    let diff = base.region_diff_ratio(&shown, point.x - 30, point.y + 17, point.x + 350, point.y + 180, 75);
    game.check(diff.is_some_and(|v| v > 0.02), format!("no tooltip at {}, {}: {diff:?}", point.x, point.y))
}

fn save(game: &mut Game, date: Date) -> Played<()> {
    let asked = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs().saturating_sub(1);
    game.console("autosave")?;
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut last = None;
    loop {
        let saves: Vec<Save> = game.ask(&MenuRequest::Saves {})?;
        let matches: Vec<_> = saves.iter().filter(|s| s.name == "autosave" && s.modified >= asked).collect();
        game.check(matches.len() <= 1, "duplicate autosave")?;
        let size = matches.first().filter(|s| s.bytes > 0 && s.date == Some(date) && s.player == Some(PLAYER)).map(|s| s.bytes);
        if size.is_some() && size == last {
            return Ok(());
        }
        last = size;
        game.check(Instant::now() < deadline, "missing or unstable autosave")?;
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn switch_viewers(game: &mut Game, mode: Mode) -> Played<()> {
    let view = |game: &mut Game, country: CountryTag| -> Played<()> {
        let now: Session = game.ask(&SessionRequest::View { country })?;
        game.check(now.observing && now.player == Some(country), format!("expected {country} in view, got {now:?}"))?;
        settle();
        Ok(())
    };
    let release = |game: &mut Game, french_clicks: f64| -> Played<()> {
        press(game, TOP, false)?;
        settle();
        expect(game, TUR, CLICKS, 3.)?;
        expect(game, Scope::Country(FRANCE), CLICKS, french_clicks)
    };
    game.console("observe")?;
    view(game, PLAYER)?;
    view(game, FRANCE)?;
    click(game, TOP)?;
    expect(game, Scope::Country(FRANCE), CLICKS, 1.)?;
    expect(game, TUR, CLICKS, 3.)?;

    if matches!(mode, Mode::Simulation) {
        std::thread::sleep(Duration::from_millis(550));
        press(game, TOP, true)?;
    }
    let left: Session = game.ask(&SessionRequest::LeaveView {})?;
    game.check(left.observing && left.player.is_none(), "expected observe mode without a country in view")?;
    settle();
    if matches!(mode, Mode::Simulation) {
        release(game, 1.)?;
    }
    view(game, PLAYER)?;
    if matches!(mode, Mode::Simulation) {
        // Even a round trip to the same country invalidates the old press.
        press(game, TOP, true)?;
        view(game, FRANCE)?;
        view(game, PLAYER)?;
        release(game, 1.)?;
    }

    let tag = |game: &mut Game, country: CountryTag| -> Played<()> {
        game.console(&format!("tag {country}"))?;
        settle();
        let now = game.session()?;
        game.check(!now.observing && now.player == Some(country), format!("expected to play {country}, got {now:?}"))
    };
    tag(game, FRANCE)?;
    click(game, TOP)?;
    expect(game, Scope::Country(FRANCE), CLICKS, 2.)?;
    expect(game, TUR, CLICKS, 3.)?;
    tag(game, PLAYER)?;
    if matches!(mode, Mode::Simulation) {
        press(game, TOP, true)?;
        tag(game, FRANCE)?;
        tag(game, PLAYER)?;
        release(game, 2.)?;
    }
    Ok(())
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
        // AI countries also choose event options when a session starts. Match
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
    fn both_french_clicks_must_reach_france_before_the_saved_session_returns() {
        use super::super::command_log::Command;
        let button = |actor: &str| Command {
            tid: 7,
            kind: "click_custom_button".into(),
            text: format!(r#"sender=1 members={{ dummy="{actor}" dummy="qa_pub_action" dummy="{actor}" dummy=-1 }}"#),
        };
        let mut stream = Log { owner: 7, commands: ["TUR", "TUR", "TUR", "FRA", "FRA", "TUR"].into_iter().map(button).collect() };
        assert!(expected_actors(&stream));
        stream.commands.push(button("TUR"));
        assert!(!expected_actors(&stream));
        stream.commands.pop();
        stream.commands.swap(2, 3);
        assert!(!expected_actors(&stream));
        stream.commands.swap(2, 3);
        stream.commands[3].text = stream.commands[3].text.replacen("FRA", "TUR", 1);
        assert!(!expected_actors(&stream));
        stream.commands.remove(3);
        assert!(!expected_actors(&stream));
    }

    #[test]
    fn paused_inputs_require_two_player_targets_and_every_maintenance_setting() {
        use super::super::command_log::Command;
        let make = |kind: &str| Command { tid: 7, kind: kind.into(), text: "sender=1 country=\"TUR\"".into() };
        let button = || Command {
            tid: 7,
            kind: "click_custom_button".into(),
            text: r#"sender=1 members={ dummy="TUR" dummy="qa_pub_action" dummy="TUR" dummy=-1 }"#.into(),
        };
        let mut commands = vec![make(TAX), button()];
        commands.extend(MAINTENANCE.map(make));
        commands.push(button());
        let mut log = Log { owner: 7, commands };
        check_inputs(&log).unwrap();
        for i in 0..log.commands.len() {
            let old = std::mem::replace(&mut log.commands[i], make("unrelated"));
            assert!(check_inputs(&log).is_err());
            log.commands[i] = old;
        }
        log.commands.push(button());
        assert!(check_inputs(&log).is_err());
        log.commands.pop();
        log.commands[1].text = log.commands[1].text.replacen("TUR", "FRA", 1);
        assert!(check_inputs(&log).is_err());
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
