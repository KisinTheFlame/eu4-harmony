use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GovernmentModifier {
    Modifier { texture: GameText, tip: Tip },
    Trade { frame: i32, tip: Tip },
}

impl Storage for GovernmentModifier {
    fn bytes(&self) -> usize {
        match self {
            Self::Modifier { texture, tip } => texture.bytes() + tip.bytes(),
            Self::Trade { tip, .. } => tip.bytes(),
        }
    }
}
