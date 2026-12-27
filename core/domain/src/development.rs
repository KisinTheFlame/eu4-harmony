use super::ConfirmPrompt;
pub use super::Tip;
use crate::economy::EconomySliders;
use crate::economy::GameText;
pub use budget::Hovers;
pub use effects::Benefit;
pub use effects::Effect;
pub use eu4_harmony_remote::choices::PowerKind;

pub use unlocks::BuildingUnlock;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Empty,
    Economy { preview: Option<Preview> },
    Technology,
    Institution { index: i32 },
    Ideas { picker: bool },
}

/// Demand keys use the exact thousandths sampled by the pricing hooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Preview {
    pub colonies: i32,
    pub missionaries: i32,
    pub armies: i32,
    pub fleets: i32,
    pub corruption: i32,
}

impl From<EconomySliders> for Preview {
    fn from(s: EconomySliders) -> Self {
        Self { colonies: s.colonies.raw(), missionaries: s.missionaries.raw(), armies: s.armies.raw(), fleets: s.fleets.raw(), corruption: s.corruption.raw() }
    }
}

impl Query {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Economy(Box<Budget>),
    Technology(Box<Research>),
    Institution(Box<InstitutionTips>),
    Ideas(Box<Ideas>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub confirm: Option<ConfirmPrompt>,
    pub delayed: GameText,
    pub enabled: bool,
    pub tooltip: GameText,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Amount {
    pub secondary: GameText,
    pub name: GameText,
    pub value: GameText,
    pub slider_tip: Tip,
    pub tooltip: Tip,
    pub secondary_tooltip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarTaxes {
    pub raised: bool,
    pub eligible: bool,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Budget {
    pub war_taxes: WarTaxes,
    pub war_exhaustion: GameText,
    pub income: Vec<Amount>,
    pub expenses: Vec<Amount>,
    pub income_total: GameText,
    pub expense_total: GameText,
    pub balance: GameText,
    pub treasury: GameText,
    pub loan_size: GameText,
    pub inflation: GameText,
    pub inflation_history: Vec<i32>,
    pub inflation_trend: i32,
    pub hovers: Hovers,
    pub development: GameText,
    pub autonomy: GameText,
    pub mercantilism: GameText,
    pub take: Offer,
    pub debase: Option<Debasement>,
    pub reduce: Offer,
    pub bankrupt: Offer,
    pub repay: GameText,
    pub repay_title: GameText,
    pub repay_all: Offer,
    pub loans: Vec<Loan>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Debasement {
    pub ordinary: Offer,
    pub shifted: Option<Offer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loan {
    pub id: LoanId,
    pub lender: GameText,
    pub amount: GameText,
    pub expiry: GameText,
    pub pay: Offer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LoanId {
    pub id: u32,
    pub kind: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Research {
    pub innovation_tip: Tip,
    pub show_institutions: GameText,
    pub progress_label: GameText,
    pub spread_tip: GameText,
    pub embrace_cost_tip: GameText,
    pub spread: GameText,
    pub embrace_cost: GameText,
    pub group: GameText,
    pub penalty: GameText,
    pub totals: Vec<Benefit>,
    pub units: Vec<unlocks::CurrentUnit>,
    pub innovation: Option<GameText>,
    pub tables: Vec<Table>,
    pub institutions: Vec<Institution>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub history: effects::History,
    pub time_icon_tip: Tip,
    pub time_value_tip: Tip,
    pub current_tip: GameText,
    pub progress_tip: GameText,
    pub index: i32,
    pub key: String,
    pub name: GameText,
    pub level: GameText,
    pub next: GameText,
    pub cost: GameText,
    pub progress: i32,
    pub research: Option<Offer>,
    pub time: GameText,
    pub requirements: Vec<Requirement>,
    pub benefits: Vec<Benefit>,
    pub units: Vec<GameText>,
    pub buildings: Vec<BuildingUnlock>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub index: i32,
    pub sprite: GameText,
    pub frame: i32,
    pub tooltip: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Institution {
    pub tab_tip: GameText,
    pub desc: GameText,
    pub share_tip: Tip,
    pub origin: Option<crate::ProvinceId>,
    pub origin_name: GameText,
    pub origin_discovered: bool,
    pub origin_tip: GameText,
    pub when: GameText,
    pub bonus: GameText,
    pub sprite: GameText,
    pub index: i32,
    pub name: GameText,
    pub appeared: bool,
    pub embraced: bool,
    pub progress: i32,
    pub cost: GameText,
    pub embrace: Offer,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstitutionTips {
    pub spread: GameText,
    pub origin: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub header: GameText,
    pub label: GameText,
    pub tooltip: GameText,
    pub available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ideas {
    pub progress_tip: GameText,
    pub national_tip: Tip,
    pub national: Option<Group>,
    pub groups: Vec<Group>,
    pub choices: Vec<Group>,
    pub slots: Vec<Slot>,
    pub progress: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub progress: i32,
    pub progress_tip: GameText,
    pub category_tip: Tip,
    pub bonus_tip: Tip,
    pub count: GameText,
    pub power_icon: GameText,
    pub sprite: GameText,
    pub tradition_icons: [GameText; 2],
    pub bonus_icon: GameText,
    pub index: i32,
    pub name: GameText,
    pub kind: PowerKind,
    pub unlocked: usize,
    pub ideas: Vec<Idea>,
    pub cost: GameText,
    pub bonus: GameText,
    pub traditions: GameText,
    pub action: Option<Offer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Idea {
    pub delayed: GameText,
    pub texture: GameText,
    pub index: u32,
    pub name: GameText,
    pub tooltip: GameText,
    pub buy: Option<Offer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    WarTaxes { expected_raised: bool, target_raised: bool },
    Written(GameText),
    TakeLoan,
    Debase(i32),
    Repay(LoanId),
    RepayAll,
    Bankruptcy,
    ReduceInflation,
    Research { index: i32, kind: PowerKind, level: i32 },
    Embrace(i32),
    Choose { index: i32, abandon: bool },
    Buy { index: u32, kind: PowerKind, special: bool },
}

pub fn bytes(items: &[&GameText]) -> usize {
    items.iter().map(|t| t.byte_len()).sum()
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Economy(b) => {
                let amount = |a: &Amount| bytes(&[&a.name, &a.value, &a.secondary]) + a.tooltip.bytes() + a.secondary_tooltip.bytes() + a.slider_tip.bytes();
                size_of::<Budget>()
                    + sum(&b.income, amount)
                    + sum(&b.expenses, amount)
                    + bytes(&[
                        &b.income_total,
                        &b.expense_total,
                        &b.balance,
                        &b.treasury,
                        &b.loan_size,
                        &b.inflation,
                        &b.development,
                        &b.autonomy,
                        &b.war_exhaustion,
                        &b.mercantilism,
                        &b.repay,
                        &b.repay_title,
                    ])
                    + b.inflation_history.capacity() * size_of::<i32>()
                    + b.hovers.bytes()
                    + b.war_taxes.tip.bytes()
                    + offer(&b.take)
                    + b.debase.as_ref().map_or(0, |d| offer(&d.ordinary) + d.shifted.as_ref().map_or(0, offer))
                    + offer(&b.reduce)
                    + offer(&b.bankrupt)
                    + offer(&b.repay_all)
                    + sum(&b.loans, |l| bytes(&[&l.lender, &l.amount, &l.expiry]) + offer(&l.pay))
            }
            Self::Institution(t) => size_of::<InstitutionTips>() + bytes(&[&t.spread, &t.origin]),
            Self::Technology(t) => {
                size_of::<Research>()
                    + t.innovation_tip.bytes()
                    + bytes(&[&t.group, &t.penalty, &t.spread, &t.embrace_cost, &t.show_institutions, &t.progress_label, &t.spread_tip, &t.embrace_cost_tip])
                    + t.innovation.as_ref().map_or(0, GameText::byte_len)
                    + sum(&t.totals, benefit)
                    + sum(&t.units, |u| u.name.byte_len() + u.tooltip.bytes())
                    + sum(&t.tables, |r| {
                        r.key.capacity()
                            + bytes(&[&r.name, &r.level, &r.next, &r.cost, &r.time, &r.current_tip, &r.progress_tip])
                            + r.history.variable_bytes()
                            + r.time_icon_tip.bytes()
                            + r.time_value_tip.bytes()
                            + sum(&r.benefits, benefit)
                            + sum(&r.units, GameText::byte_len)
                            + sum(&r.buildings, |b| bytes(&[&b.tooltip, &b.sprite]))
                            + sum(&r.requirements, |i| bytes(&[&i.sprite, &i.tooltip]))
                            + r.research.as_ref().map_or(0, offer)
                    })
                    + sum(&t.institutions, |i| {
                        bytes(&[&i.name, &i.cost, &i.origin_name, &i.origin_tip, &i.sprite, &i.when, &i.bonus, &i.tab_tip, &i.desc])
                            + i.share_tip.bytes()
                            + offer(&i.embrace)
                    })
            }
            Self::Ideas(i) => {
                size_of::<Ideas>()
                    + i.progress_tip.byte_len()
                    + i.national_tip.bytes()
                    + sum(&i.slots, |s| bytes(&[&s.label, &s.tooltip, &s.header]))
                    + i.national.as_ref().map_or(0, group)
                    + sum(&i.groups, group)
                    + sum(&i.choices, group)
            }
        }
    }
}

pub mod budget;
pub mod effects;

pub mod unlocks;

pub fn sum<T>(items: &Vec<T>, extra: impl Fn(&T) -> usize) -> usize {
    items.capacity() * size_of::<T>() + items.iter().map(extra).sum::<usize>()
}

pub fn offer(o: &Offer) -> usize {
    o.tooltip.byte_len()
        + o.delayed.byte_len()
        + o.confirm.as_ref().map_or(0, ConfirmPrompt::bytes)
        + match &o.command {
            Command::Written(t) => t.byte_len(),
            _ => 0,
        }
}

pub fn group(g: &Group) -> usize {
    bytes(&[&g.count, &g.power_icon, &g.name, &g.cost, &g.bonus, &g.traditions, &g.sprite, &g.bonus_icon, &g.tradition_icons[0], &g.tradition_icons[1]])
        + g.progress_tip.byte_len()
        + g.category_tip.bytes()
        + g.bonus_tip.bytes()
        + g.action.as_ref().map_or(0, offer)
        + sum(&g.ideas, |i| bytes(&[&i.name, &i.tooltip, &i.delayed, &i.texture]) + i.buy.as_ref().map_or(0, offer))
}

pub fn benefit(b: &Benefit) -> usize {
    bytes(&[&b.value, &b.tooltip])
}
