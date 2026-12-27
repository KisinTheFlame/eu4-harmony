use super::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionDialog {
    pub title: GameText,
    pub may_explore: Option<bool>,
    pub status_tip: GameText,
    pub rows: Box<[MissionRegion]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionRegion {
    pub kind: Mission,
    pub index: i32,
    pub location: GameText,
    pub tip: GameText,
    pub command: Option<Command>,
}

impl MissionDialog {
    pub fn bytes(&self) -> usize {
        size_of_val(self)
            + self.title.byte_len()
            + self.status_tip.byte_len()
            + size_of_val(&*self.rows)
            + self
                .rows
                .iter()
                .map(|row| row.location.byte_len() + row.tip.byte_len() + row.command.as_ref().map_or(0, |c| size_of_val(&*c.targets) + c.written.byte_len()))
                .sum::<usize>()
    }
}

impl Mission {
    pub fn exploration_type(self) -> Option<i32> {
        match self {
            Circumnavigate => Some(4),
            Coast => Some(3),
            Explore => Some(2),
            _ => None,
        }
    }
}
