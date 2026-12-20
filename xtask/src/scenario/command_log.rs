//! Compare native commands in fresh processes. Loading again in the same
//! process does not reset EU4's random generator.
use super::{logs::Mark, Game, Played, Stop};
use eu4_harmony_logging::{record_message, CORE};

pub(super) const SEED: u32 = 74681;
const COMMANDS: &str = r#"[command-log]
enabled = true
types = ["setrandom", "daily_tick", "diplomaticactioncommand", "select_event_option"]
"#;

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Main,
    Simulation,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Simulation => "simulation",
        }
    }

    pub fn start(self, game: &mut Game) -> Played<Mark> {
        let mark = Mark::of(&game.user()?);
        let mut options = COMMANDS.to_owned();
        if matches!(self, Self::Main) {
            options.push_str("[test-switches]\ngame-paths = [\"drawing-thread\"]\n");
        }
        game.options(Some(options));
        game.restart_with_seed(Some(SEED))?;
        Ok(mark)
    }

    pub fn finish(self, game: &mut Game, mark: Mark) -> Played<Log> {
        // time.get can answer before the paused frame executes its event
        // choices. Leave the session normally before ending its process.
        let user = game.user()?;
        game.return_to_menu()?;
        game.end();
        self.read(&mark.since(&user.core_log()))
    }

    pub fn read(self, lines: &[String]) -> Played<Log> {
        let expected = match self {
            Self::Main => "drawing: simulation on the main thread,",
            Self::Simulation => "drawing: simulation thread started (tid ",
        };
        let tid = |line: &str| line.split_once(" tid=")?.1.split_once(' ')?.0.parse::<u32>().ok();
        let owner = lines
            .iter()
            .find(|line| record_message(line, CORE).is_some_and(|m| m.starts_with(expected)))
            .and_then(|line| tid(line))
            .ok_or_else(|| Stop::Failed(format!("missing {expected}")))?;
        let mut commands = Vec::new();
        for line in lines {
            let Some(message) = record_message(line, CORE).and_then(|m| m.strip_prefix("command #")) else { continue };
            let malformed = || Stop::Failed(format!("unrecognized command in log: {line}"));
            let (index, command) = message.split_once(' ').ok_or_else(malformed)?;
            if index.parse::<usize>().ok() != Some(commands.len()) {
                return Err(Stop::Failed(format!("expected command #{}, got #{index}", commands.len())));
            }
            let (header, _) = command.split_once(": ").ok_or_else(malformed)?;
            let (_, kind) = header.rsplit_once(' ').ok_or_else(malformed)?;
            // A command can wait for a different number of frames. Keep its
            // identity, sender, full payload and position in the executed stream.
            let (left, right) = command.split_once(" tickstamp=").ok_or_else(malformed)?;
            let (_, rest) = right.split_once(' ').ok_or_else(malformed)?;
            commands.push(Command { tid: tid(line).ok_or_else(malformed)?, kind: kind.to_owned(), text: format!("{left} {rest}") });
        }
        Ok(Log { owner, commands })
    }
}

pub(super) struct Log {
    pub owner: u32,
    pub commands: Vec<Command>,
}

#[derive(Clone)]
pub(super) struct Command {
    pub tid: u32,
    pub kind: String,
    pub text: String,
}

pub(super) fn compare(reference: &[String], threaded: &[String]) -> Played<()> {
    for i in 0..reference.len().max(threaded.len()) {
        if reference.get(i) != threaded.get(i) {
            let at = |commands: &[String]| commands.get(i).map_or("<end>", String::as_str).chars().take(200).collect::<String>();
            return Err(Stop::Failed(format!("command #{i} differs: main thread {}, simulation thread {}", at(reference), at(threaded))));
        }
    }
    Ok(())
}
