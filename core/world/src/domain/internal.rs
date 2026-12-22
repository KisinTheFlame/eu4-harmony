use crate::{commands::NativeCommand, economy::GameText, Tag, World};
use eu4_harmony_core_native::{memory::Memory, objects::GameSession, points::Point};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Empty,
}

impl Query {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Written(GameText),
}

pub fn points() -> Vec<Point> {
    Vec::new()
}

pub fn evaluate(_m: &Memory, _ctx: &World, _query: &Query) -> crate::GResult<Snapshot> {
    Ok(Snapshot::Empty)
}

pub fn build_command<'m>(m: &'m Memory, _ctx: &World, _session: GameSession, _actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    match command {
        Command::Written(text) => NativeCommand::from_written(m, std::str::from_utf8(text.as_bytes()).ok()?).ok(),
    }
}
