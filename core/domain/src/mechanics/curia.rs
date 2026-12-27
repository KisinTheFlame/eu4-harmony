use crate::Tag;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PapacyState {
    pub emperor: bool,
    pub papal_state: bool,
    pub crusade: Option<Tag>,
    pub tithe_frame: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Side {
    Conciliatory = 1,
    Harsh = 2,
}

/// Sort on native values before the display rounds the election odds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardinalValues {
    pub count: i32,
    pub chance: i32,
    pub influence: i32,
    pub invested: i32,
}

/// The player's papacy and its curia, while its religion has a papacy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PapacyContext {
    pub papacy: usize,
    pub curia: usize,
}
