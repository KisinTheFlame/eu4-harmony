use super::*;
use crate::Tag;
values! {
    Revolution {
        spread: Option<RevolutionSpread>,
        claim: Option<Action>,
        target_tip: Tip,
        player_tip: Option<Tip>,
    }
    target: Option<Tag>,
}

values! {
    RevolutionSpread {
        embrace: Action,
        bar: PowerBar,
    }
    revolutionary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolutionOrder {
    Embrace,
    Claim { target: Option<Tag> },
}
