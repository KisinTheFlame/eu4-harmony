use super::*;
use crate::{ProvinceId, Tip};
pub use countries::Candidate;
pub use countries::Picker;
pub use forms::Adjustment;
pub use forms::Controls;
pub use forms::Form;
pub use forms::Input;
pub use forms::Parameters;
pub use forms::Selection;
pub use intervention::Intervention;
pub use intervention::Participant;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Exchange {
    pub favors: i32,
    pub trust: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steps {
    pub cost: i32,
    pub gain: i32,
    pub limit: i32,
}

impl Steps {
    pub fn new(favors: i32, trust: u8, cost: i32, gain: i32) -> Option<Self> {
        let cost = cost.checked_mul(1000)?;
        if cost <= 0 || gain <= 0 {
            return None;
        }
        let room = (100 - i32::from(trust)).max(0);
        let limit = (favors.max(0) / cost).min(room / gain + i32::from(room % gain != 0));
        Some(Self { cost, gain, limit })
    }
    pub fn at(self, count: i32) -> Option<Exchange> {
        if !(0..=self.limit).contains(&count) {
            return None;
        }
        Some(Exchange { favors: self.cost.checked_mul(count)?, trust: self.gain.checked_mul(count)? })
    }
    pub fn change(self, current: Exchange, more: bool) -> Option<Exchange> {
        let count = current.favors / self.cost;
        self.at(if more { count.checked_add(1)? } else { count.checked_sub(1)? })
    }
    pub fn permits(self, choice: Exchange) -> bool {
        choice.favors > 0 && self.at(choice.favors / self.cost) == Some(choice)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Detail {
    Plain,
    Form(Input),
    Gift(i32),
    Claim(Option<ProvinceId>),
    Country(Picker, Option<u64>),
    Cardinal(bool),
    Insult(Option<InsultPick>),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Action {
    pub script: Option<GameText>,
    pub from: u64,
    pub to: u64,
    pub token: u32,
    pub offer: bool,
    pub war: Option<i32>,
    pub confirmed_insult: Option<i32>,
    pub detail: Detail,
    pub land: bool,
    pub faction: Option<u64>,
    pub exchange: Option<Exchange>,
}

impl Action {
    pub fn variable_bytes(&self) -> usize {
        self.script.as_ref().map_or(0, len)
    }
    pub fn federation(&self) -> Option<bool> {
        (self.token == 0x2f0f).then_some(self.offer)
    }
    pub fn sender(&self) -> Tag {
        Tag(self.from)
    }
    pub fn selects_faction(&self) -> bool {
        self.token == REBELS && self.offer
    }
    pub fn is_call(&self) -> bool {
        self.war.is_some()
    }
    pub fn matches(&self, other: &Self) -> bool {
        self.from == other.from
            && self.to == other.to
            && self.token == other.token
            && self.offer == other.offer
            && self.script == other.script
            && self.war == other.war
            && std::mem::discriminant(&self.detail) == std::mem::discriminant(&other.detail)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub province: ProvinceId,
    pub name: GameText,
    pub development: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faction {
    pub id: u64,
    pub crest: u32,
    pub name: GameText,
    pub provinces: GameText,
    pub risk: GameText,
    pub enabled: bool,
    pub select_tip: Tip,
    pub progress: i32,
    pub cost: i32,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub intervention: Option<Box<Intervention>>,
    pub scornful: Option<Box<Scornful>>,
    pub parameters: Option<Box<Parameters>>,
    pub max_gift: i32,
    pub wording: GameText,
    pub insult_id: Option<i32>,
    pub candidates: Box<[Candidate]>,
    pub claims: Box<[Claim]>,
    pub factions: Box<[Faction]>,
    pub rebel_efficiency: GameText,
    pub rebel_efficiency_tip: Tip,
    pub rebel_cost_tip: Tip,
    pub steps: Option<Steps>,
    pub land_choice: bool,
    pub sender_name: GameText,
    pub recipient_name: GameText,
    pub title: GameText,
    pub description: GameText,
    pub allowed: bool,
    pub score: Option<GameText>,
    pub reasons: GameText,
    pub bar_frame: i32,
    pub show_threshold: bool,
    pub refusal: GameText,
}

impl Verdict {
    pub fn variable_bytes(&self) -> usize {
        self.parameters.as_ref().map_or(0, |p| p.bytes())
            + self.intervention.as_ref().map_or(0, |w| w.bytes())
            + self.scornful.as_ref().map_or(0, |s| {
                size_of::<Scornful>()
                    + len(&s.description)
                    + len(&s.toggle_tip)
                    + len(&s.random_tip)
                    + len(&s.back_tip)
                    + len(&s.back_empty_tip)
                    + size_of_val(s.enemies.as_ref())
                    + s.enemies.iter().map(|e| len(&e.name)).sum::<usize>()
            })
            + size_of_val(self.candidates.as_ref())
            + self.candidates.iter().map(|c| len(&c.name) + len(&c.reason)).sum::<usize>()
            + size_of_val(self.claims.as_ref())
            + self.claims.iter().map(|c| len(&c.name)).sum::<usize>()
            + size_of_val(self.factions.as_ref())
            + self.factions.iter().map(|f| len(&f.name) + len(&f.provinces) + len(&f.risk) + f.select_tip.bytes()).sum::<usize>()
            + len(&self.rebel_efficiency)
            + self.rebel_efficiency_tip.bytes()
            + self.rebel_cost_tip.bytes()
            + len(&self.sender_name)
            + len(&self.recipient_name)
            + len(&self.wording)
            + len(&self.title)
            + len(&self.description)
            + self.score.as_ref().map_or(0, len)
            + len(&self.reasons)
            + len(&self.refusal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InsultPick {
    pub first: u32,
    pub seed: u32,
}

impl InsultPick {
    pub fn new(today: u32) -> Self {
        Self { first: today, seed: today }
    }

    // The date stays fixed while the window is open. Skip repeated draws
    // in either direction, bounding the search even for a mod with one insult.
    pub fn change(self, forward: bool, count: usize) -> Self {
        if count < 2 {
            return self;
        }
        let mut seed = self.seed;
        for _ in 0..4096 {
            let Some(next) = (if forward { seed.checked_add(1) } else { seed.checked_sub(1) }).filter(|&n| n >= self.first) else { break };
            seed = next;
            if pick(seed, count) != pick(self.seed, count) {
                return Self { seed, ..self };
            }
        }
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScornfulEnemy {
    pub tag: Tag,
    pub name: GameText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scornful {
    pub count: usize,
    pub description: GameText,
    pub toggle_tip: GameText,
    pub random_tip: GameText,
    pub back_tip: GameText,
    pub back_empty_tip: GameText,
    pub enemies: Box<[ScornfulEnemy]>,
}

pub mod countries;
pub mod forms;
pub mod intervention;

pub const REBELS: u32 = 0x2dde;

// The game draws twice from a private seed. A set with no eligible insults must
// not reach the native division by the number of available entries.
pub fn pick(seed: u32, count: usize) -> Option<usize> {
    let advance = |s: u32| s.wrapping_mul(214013).wrapping_add(2531011);
    let first = advance(seed);
    let second = advance(first);
    let value = ((first >> 16) & 32767) | (((second >> 16) & 32767) << 15);
    (value as usize).checked_rem(count)
}

impl Action {
    pub fn detail(token: u32, offer: bool) -> Detail {
        if let Some(form) = Form::for_action(token, offer) {
            return Detail::Form(Input::new(form));
        }
        Picker::for_token(token).map_or(Detail::Plain, |picker| Detail::Country(picker, None))
    }
}
