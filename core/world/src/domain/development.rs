//! Country page reads. Native handles never enter the publication.
mod budget;
pub use budget::Hovers;
pub(in crate::domain) use budget::{DEVELOPMENT, DLC_CONDOTTIERI, DLC_RANK, MAX_WAR_EXHAUSTION, TRADE_GOOD_IS_GOLD, UNION_RANK};
mod ledger;
mod maintenance;
use super::ConfirmPrompt;
pub use super::Tip;
pub(in crate::domain) use maintenance::{DRILLING, GROWTH_DATE, GROWTH_YEARS};
mod effects;
pub(in crate::domain) use effects::number;
mod unlocks;
pub use effects::{Benefit, Effect};
pub(in crate::domain) use unlocks::unit_text;
pub use unlocks::BuildingUnlock;
pub mod economy;
mod groups;
pub(in crate::domain) use groups::{modifier_lines, modifier_name, religious_idea_prompt, texture, texture_count, DESCRIPTIONS};
pub(in crate::domain) use research::{has_effects, INNOVATION_ACTIVE};
pub mod ideas;
pub mod institutions;
pub mod loans;
mod research;
pub use research::DLC_DISABLED;
pub mod technology;

use crate::{
    commands::{write, Block, NativeCommand},
    economy::{EconomySliders, GameText},
    power, Country, GResult, Tag, World,
};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
pub use eu4_harmony_remote::choices::PowerKind;
use std::ffi::{CStr, CString};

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
    colonies: i32,
    missionaries: i32,
    armies: i32,
    fleets: i32,
    corruption: i32,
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
    pub origin: Option<crate::domain::ProvinceId>,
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

fn sum<T>(items: &Vec<T>, extra: impl Fn(&T) -> usize) -> usize {
    items.capacity() * size_of::<T>() + items.iter().map(extra).sum::<usize>()
}
fn bytes(items: &[&GameText]) -> usize {
    items.iter().map(|t| t.byte_len()).sum()
}
fn offer(o: &Offer) -> usize {
    o.tooltip.byte_len()
        + o.delayed.byte_len()
        + o.confirm.as_ref().map_or(0, ConfirmPrompt::bytes)
        + match &o.command {
            Command::Written(t) => t.byte_len(),
            _ => 0,
        }
}
fn group(g: &Group) -> usize {
    bytes(&[&g.count, &g.power_icon, &g.name, &g.cost, &g.bonus, &g.traditions, &g.sprite, &g.bonus_icon, &g.tradition_icons[0], &g.tradition_icons[1]])
        + g.progress_tip.byte_len()
        + g.category_tip.bytes()
        + g.bonus_tip.bytes()
        + g.action.as_ref().map_or(0, offer)
        + sum(&g.ideas, |i| bytes(&[&i.name, &i.tooltip, &i.delayed, &i.texture]) + i.buy.as_ref().map_or(0, offer))
}
fn benefit(b: &Benefit) -> usize {
    bytes(&[&b.value, &b.tooltip])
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

pub fn points() -> Vec<Point> {
    [
        economy::points(),
        loans::points(),
        technology::points(),
        institutions::points(),
        ideas::points(),
        budget::points(),
        ledger::points(),
        maintenance::points(),
        vec![Point::keep(0x10168a2, "ff 50 58", "Describe a country effect").uses(&[DESCRIBE_EFFECT])],
        effects::points(),
        unlocks::points(),
        research::points(),
        groups::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

const DESCRIBE_EFFECT: usize = 0x58;

// Each description owns a fresh country scope. The native formatter consumes
// the prefix and clears temporary event targets before returning.
fn effect_lines(m: &Memory, actor: Tag, effect: usize) -> GResult<GameText> {
    let mut scope = crate::conditions::Scope::new(m, actor, 0)?;
    let method = m.vslot(effect, DESCRIBE_EFFECT)?;
    let mut prefix = game_string::empty();
    let (_, lines) = game_string::written(m, |out| m.call(method, &[effect, out, scope.address(), 1, prefix.as_mut_ptr() as usize, 0, 0]))?;
    text(lines)
}

fn effect_tip(m: &Memory, actor: Tag, effect: usize, key: &CStr) -> GResult<GameText> {
    let lines = effect_lines(m, actor, effect)?;
    if lines.is_empty() {
        return Ok(GameText::empty());
    }
    format_text(m, key, &[(c"EFFECT", lines.as_bytes())])
}

fn text(value: impl AsRef<[u8]>) -> GResult<GameText> {
    GameText::from_bytes(value).map_err(|_| "country page text too long".to_string().into())
}
fn loc(m: &Memory, key: &str) -> GResult<GameText> {
    let key = CString::new(key).map_err(|_| "invalid localisation key".to_string())?;
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
fn format_text(m: &Memory, key: &CStr, values: &[(&CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}
fn lines(items: &[&GameText]) -> GResult<GameText> {
    text(items.iter().map(|t| t.as_bytes()).filter(|b| !b.is_empty()).collect::<Vec<_>>().join(&b'\n'))
}

pub fn evaluate(m: &Memory, ctx: &World, query: &Query) -> GResult<Snapshot> {
    if *query == Query::Empty {
        return Ok(Snapshot::Empty);
    }
    let actor = ctx.player.seen_as();
    let country = crate::country(m, ctx, actor)?;
    match *query {
        Query::Empty => Ok(Snapshot::Empty),
        Query::Economy { preview } => Ok(Snapshot::Economy(Box::new(budget::capture(m, ctx, country, actor, preview)?))),
        Query::Technology => Ok(Snapshot::Technology(Box::new(research::capture(m, ctx, country, actor)?))),
        Query::Institution { index } => Ok(Snapshot::Institution(Box::new(research::institution_tips(m, ctx, country, index)?))),
        Query::Ideas { picker } => Ok(Snapshot::Ideas(Box::new(groups::capture(m, ctx, country, actor, picker)?))),
    }
}

fn write_command(command: &Command, actor: Tag, key: Option<&str>) -> Option<String> {
    let country = || Block::new().tag("country", actor.letters());
    Some(match *command {
        Command::WarTaxes { expected_raised, target_raised } => {
            if expected_raised == target_raised || !actor.normal() {
                return None;
            }
            crate::economy::written_war_taxes(actor, target_raised)
        }
        Command::Written(ref t) => std::str::from_utf8(t.as_bytes()).ok()?.to_owned(),
        Command::Debase(n) if n > 1 => write("debase_currency", country().word("multiples", n)),
        Command::Debase(1) => write("debase_currency", country()),
        Command::Debase(_) => return None,
        Command::TakeLoan => write("take_bank_loan", country()),
        Command::Repay(LoanId { id, kind }) => write("pay_loan", country().block("loan", Block::new().word("id", id).word("type", kind))),
        Command::RepayAll => write("pay_all_loans", country()),
        Command::Bankruptcy => write("go_bankrupt", country()),
        Command::ReduceInflation => power::written(actor.letters(), power::REDUCE_INFLATION, PowerKind::Adm, 0),
        Command::Research { index, kind, .. } => power::written(actor.letters(), power::ADVANCE_TECH, kind, index),
        Command::Embrace(index) => {
            write("embrace_institution_command", Block::new().word("country", actor.index()).word("institutions", index).word("message", "yes"))
        }
        Command::Choose { abandon, .. } => write(if abandon { "abandon_idea_group" } else { "add_idea_group" }, country().quoted("idea_group", key?)),
        Command::Buy { index, kind, special } => power::written(actor.letters(), groups::spending_category(special), kind, index.try_into().ok()?),
    })
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let actor = actor.filter(|a| Some(*a) == ctx.player.acting())?;
    let country = crate::country(m, ctx, actor).ok()?;
    let mut key = None;
    match *command {
        Command::WarTaxes { expected_raised, .. } => {
            if country.war_taxes(m).ok()? != expected_raised {
                return None;
            }
        }
        Command::Debase(n) => {
            if !budget::may_debase(m, ctx, country, n).ok()? {
                return None;
            }
        }
        Command::Repay(id) => {
            let loan = loans::loans_of(m, country).ok()?.into_iter().find(|l| budget::loan_id(m, *l).ok() == Some(id))?;
            if loans::price(m, loan).ok()? > i64::from(country.treasury(m).ok()?) {
                return None;
            }
        }
        Command::Research { index, kind, level } => {
            technology::categories(m, country).ok()?.iter().find(|t| t.index == index && t.kind == kind && t.level == level && level < t.last)?;
        }
        Command::Choose { index, abandon } => {
            let g = ideas::groups(m).ok()?.into_iter().find(|g| groups::index(m, g).ok() == Some(index))?;
            let taken = ideas::taken(m, country).ok()?.iter().any(|(h, _)| *h == Some(g.handle));
            if taken != abandon || g.handle.free(m).ok()? {
                return None;
            }
            if !abandon
                && (ideas::SLOT_FREE.call(m, [country.addr()]).ok()? & 255 == 0
                    || ideas::GROUP_ALLOWED.call(m, [g.handle.addr(), actor.0 as usize]).ok()? & 255 == 0)
            {
                return None;
            }
            key = Some(g.key);
        }
        Command::Buy { index, kind, special } => {
            let at = *eu4_harmony_core_native::containers::pointers(m, ideas::database(m).ok()? + ideas::IDEAS, eu4_harmony_core_native::containers::MOST)
                .ok()?
                .get(index as usize)?;
            if groups::special_idea(m, at).ok()? != special
                || power::cost(m, actor, groups::spending_category(special), kind, index.try_into().ok()?).ok()?
                    > power::points_of(m, country.addr(), kind).ok()?
            {
                return None;
            }
            let taken = ideas::taken(m, country).ok()?;
            if !ideas::groups(m)
                .ok()?
                .iter()
                .any(|g| ideas::power_of(g.category) == kind && taken.iter().any(|(h, n)| *h == Some(g.handle) && g.ideas.get(*n as usize) == Some(&at)))
            {
                return None;
            }
        }
        Command::Embrace(i) => {
            if !research::can_embrace(m, country, i).ok()? {
                return None;
            }
        }
        Command::Bankruptcy => {
            if game_string::written(m, |out| economy::MAY_GO_BANKRUPT.call(m, [country.addr(), out])).ok()?.0 & 255 == 0 {
                return None;
            }
        }
        Command::TakeLoan => {
            if economy::MAY_TAKE_LOAN.call(m, [country.addr(), 0]).ok()? & 255 == 0 || economy::ruin_blocked(m, ctx, country).ok()? {
                return None;
            }
        }
        Command::ReduceInflation => {
            if economy::MAY_REDUCE_INFLATION.call(m, [country.addr(), 0]).ok()? & 255 == 0 {
                return None;
            }
        }
        Command::Written(_) | Command::RepayAll => {}
    }
    NativeCommand::from_written(m, &write_command(command, actor, key.as_deref())?).ok()
}

#[cfg(test)]
mod tests;
