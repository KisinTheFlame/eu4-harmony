use super::*;
use crate::foreign::acts;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Form {
    Ships,
    Condottieri,
    Province,
    Charter,
    Loan,
    Subsidies,
    Trade,
    Share,
    Steal,
    Unlawful,
    Threat,
    Core,
}

impl Form {
    pub fn for_action(token: u32, offer: bool) -> Option<Self> {
        Some(match token {
            0x33b9 if offer => Self::Condottieri,
            0x2a29 => Self::Province,
            0x3866 => Self::Charter,
            0x2a24 => Self::Loan,
            0x2a25 if offer => Self::Subsidies,
            0x2e09 if offer => Self::Trade,
            0x2e0b => Self::Unlawful,
            0x3307 => Self::Threat,
            0x3bcc => Self::Core,
            _ => return acts::picker(token),
        })
    }
    pub fn template(self) -> &'static [u8] {
        match self {
            Self::Ships => b"SellShipsDialog",
            Self::Condottieri => b"OfferCondottieriDiplomacyDialogue",
            Self::Province | Self::Charter => b"SellProvDialog",
            Self::Loan => b"OfferLoanDialog",
            Self::Subsidies => b"WarSubsidyDialog",
            Self::Trade => b"TransferTradePowerDialog",
            Self::Share | Self::Steal => b"ShareMapDialog",
            Self::Unlawful => b"DemandUnlawfulTerritoryDiplomacyDialogue",
            Self::Threat => b"ProvDialog",
            Self::Core => b"ReturnCoreDialog",
        }
    }
    pub fn slider(self) -> Option<&'static [u8]> {
        match self {
            Self::Trade => Some(b"trade_power_slider"),
            Self::Province | Self::Charter | Self::Ships | Self::Condottieri | Self::Loan | Self::Subsidies => Some(b"money_slider"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Selection {
    Province { province: ProvinceId, claimant: Option<u64> },
    Region(i32),
    Unit(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Input {
    pub form: Form,
    pub selected: Option<Selection>,
    pub slider: Option<u8>,
    pub duration: i32,
    pub interest: i32,
    // Only the price actually shown to the sender may be submitted.
    pub quote: Option<i32>,
}

impl Input {
    pub fn new(form: Form) -> Self {
        Self { form, selected: None, slider: None, duration: if form == Form::Subsidies { 10 } else { 12 }, interest: 1000, quote: None }
    }
    pub fn select(self, selected: Selection) -> Self {
        Self { selected: Some(selected), slider: if matches!(self.form, Form::Condottieri | Form::Ships) { None } else { self.slider }, quote: None, ..self }
    }
    pub fn slide(self, value: u8) -> Self {
        Self { slider: Some(value), quote: None, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Adjustment {
    Duration(bool),
    Interest(bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    pub min_months: i32,
    pub max_months: i32,
    pub min_interest: i32,
    pub max_interest: i32,
    pub step: i32,
}

impl Controls {
    pub fn adjust(self, mut input: Input, change: Adjustment, large: bool) -> Input {
        match (input.form, change) {
            (Form::Loan, Adjustment::Duration(more)) => {
                let delta = if large { 12 } else { 1 };
                input.duration = cycle(input.duration, if more { delta } else { -delta }, self.min_months, self.max_months);
            }
            (Form::Loan, Adjustment::Interest(more)) => {
                let delta = self.step.saturating_mul(if large { 10 } else { 1 });
                input.interest = cycle(input.interest, if more { delta } else { delta.saturating_neg() }, self.min_interest, self.max_interest);
            }
            (Form::Subsidies, Adjustment::Duration(more)) => {
                input.duration = match (more, large) {
                    (true, true) => 400,
                    (false, true) => 10,
                    (true, false) => (input.duration + 10).min(400),
                    (false, false) => (input.duration - 10).max(10),
                };
            }
            _ => return input,
        }
        input.quote = None;
        input
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionRow {
    pub selection: Selection,
    pub name: GameText,
    pub enabled: bool,
    pub counts: [GameText; 4],
    pub leader: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameters {
    pub rows: Vec<OptionRow>,
    pub controls: Controls,
    pub displayed: Input,
    pub amount: GameText,
    pub duration: GameText,
    pub interest: GameText,
    pub available: GameText,
    pub available_label: GameText,
    pub monthly: GameText,
    pub description: GameText,
    pub ready: bool,
}

impl Parameters {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(self.rows.as_slice())
            + self.rows.iter().map(|r| len(&r.name) + len(&r.leader) + r.counts.iter().map(len).sum::<usize>()).sum::<usize>()
            + len(&self.amount)
            + len(&self.duration)
            + len(&self.interest)
            + len(&self.available)
            + len(&self.available_label)
            + len(&self.monthly)
            + len(&self.description)
    }
    pub fn row(&mut self, selection: Selection, name: GameText, enabled: bool) {
        self.rows.push(OptionRow { selection, name, enabled, leader: GameText::empty(), counts: Default::default() });
    }
}

pub fn cycle(value: i32, delta: i32, min: i32, max: i32) -> i32 {
    let next = value.saturating_add(delta);
    if next > max {
        min
    } else if next < min {
        max
    } else {
        next
    }
}
