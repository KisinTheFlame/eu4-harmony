pub mod movement;
pub use movement::{ConfirmedTransport, UnitMove};
/// Strongly typed identifier of an open event question awaiting the player's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuestionId(i32);

impl QuestionId {
    pub const fn new(raw: i32) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

/// The index in the definition, including options hidden from the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventOptionIndex(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventNumber(pub u32);

/// The signed seed captured when the decision row was built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecisionSeed(pub i32);
