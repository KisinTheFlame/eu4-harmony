use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubjectOption {
    pub name: GameText,
    pub description: GameText,
    pub tooltip: GameText,
    pub delayed_tooltip: GameText,
    pub enabled: bool,
    pub command: Option<Command>,
}

impl SubjectOption {
    pub fn bytes(&self) -> usize {
        len(&self.name) + len(&self.description) + len(&self.tooltip) + len(&self.delayed_tooltip) + self.command.as_ref().map_or(0, Command::bytes)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    War { target: Tag, cb: i32 },
    Change { from: GameText, to: GameText },
    Upgrade { key: GameText, rescind: bool },
}

impl Selection {
    pub fn bytes(&self) -> usize {
        match self {
            Self::War { .. } => 0,
            Self::Change { from, to } => len(from) + len(to),
            Self::Upgrade { key, .. } => len(key),
        }
    }

    pub fn interaction(&self) -> &'static str {
        match self {
            Self::War { .. } => "start_colonial_war",
            Self::Change { .. } => "change_colonial_type",
            Self::Upgrade { .. } => "upgrade_subject_type",
        }
    }
}
