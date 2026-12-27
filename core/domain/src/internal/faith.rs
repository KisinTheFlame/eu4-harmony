use super::Command;
use super::Tip;
use crate::ConfirmPrompt;
use crate::ProvinceId;
use crate::Tag;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    pub frame: i32,
    pub description: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defender {
    pub holder: Option<Tag>,
    pub capital: Option<ProvinceId>,
    pub tier: Option<Tier>,
    pub claim: Tip,
    pub confirmation: Option<Box<Claim>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub order: Command,
    pub prompt: ConfirmPrompt,
}

impl Defender {
    pub fn bytes(&self) -> usize {
        self.claim.bytes()
            + self.tier.as_ref().map_or(0, |tier| tier.description.bytes())
            + self.confirmation.as_deref().map_or(0, |c| size_of::<Claim>() + c.order.bytes() + c.prompt.bytes())
    }
}
