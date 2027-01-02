use super::*;
use crate::ConfirmPrompt;
use crate::ProvinceId;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    AcceptDemands,
    Stability,
    HarshTreatment,
    ProvokeRevolt,
    BuildCore,
    SendMissionary,
    ChangeCulture,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub kind: Kind,
    pub choice: Choice,
    pub label: GameText,
    pub confirmation: Option<ConfirmPrompt>,
    pub province: Option<ProvinceId>,
}

pub fn action_bytes(rows: &[Action]) -> usize {
    std::mem::size_of_val(rows)
        + rows.iter().map(|r| r.label.byte_len() + r.choice.bytes() + r.confirmation.as_ref().map_or(0, ConfirmPrompt::bytes)).sum::<usize>()
}

impl Action {
    pub fn new(kind: Kind, tip: Tip) -> Self {
        Self {
            kind,
            choice: Choice { title: tip.main, detail: tip.delayed, command: None, confirm: None },
            label: GameText::empty(),
            confirmation: None,
            province: None,
        }
    }
}
