use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShieldKind {
    Core,
    TerritorialCore,
    Claim,
    PermanentClaim,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreShield {
    pub tag: Tag,
    pub kind: ShieldKind,
    pub active: bool,
    pub tip: Tip,
}
