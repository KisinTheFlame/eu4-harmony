use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Piety,
    Authority,
    Karma,
    Harmony,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Harmonization {
    pub yearly: GameText,
    pub frame: i32,
    pub progress: i32,
    pub rows: Box<[Entry]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gauge {
    pub kind: Kind,
    pub position: i32,
    pub value: GameText,
    pub low: Tip,
    pub high: Tip,
    pub current: Tip,
    pub effects: GameText,
    pub harmony: Harmonization,
}

impl Gauge {
    pub fn new(kind: Kind, position: i32, value: GameText, current: Tip) -> Self {
        Self { kind, position, value, current, low: Tip::default(), high: Tip::default(), effects: GameText::empty(), harmony: Default::default() }
    }
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.value.byte_len()
            + self.low.bytes()
            + self.high.bytes()
            + self.current.bytes()
            + self.effects.byte_len()
            + self.harmony.yearly.byte_len()
            + entries(&self.harmony.rows)
    }
}
