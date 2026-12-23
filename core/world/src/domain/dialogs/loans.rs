//! The simulation resolves the object and verifies membership again at dispatch.
use super::*;
use crate::{
    commands::{self, Block},
    domain::development::loans::{loans_of, ID_TYPE},
};
use eu4_harmony_core_native::objects::{army_rva::FIND_ID, Loan};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LoanKey {
    pub loan_id: u64,
    pub borrower: Tag,
    pub expiry_date: i32,
}
impl Ord for LoanKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.loan_id, self.borrower.0, self.expiry_date).cmp(&(other.loan_id, other.borrower.0, other.expiry_date))
    }
}
impl PartialOrd for LoanKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoanState {
    pub loan_id: u64,
    pub exists: bool,
    pub affordable: bool,
    pub expired: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoanAction {
    Repay,
    ExtendBank,
    RefuseCountry,
}
impl LoanAction {
    const fn token(self) -> u32 {
        match self {
            Self::Repay => 0x289a,
            Self::ExtendBank => 0x2899,
            Self::RefuseCountry => 0x2898,
        }
    }
    fn allowed(self, country: bool, affordable: bool) -> bool {
        match self {
            Self::Repay => affordable,
            Self::ExtendBank => !country,
            Self::RefuseCountry => country,
        }
    }
}
const ACTOR: u32 = 0x289d;
const LOAN: u32 = 0x28ad;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x33efc1, "c7 40 44 9a 28 00 00", "Repay a loan").uses(const { &[LoanAction::Repay.token() as usize] }),
        Point::keep(0x11bcbd5, "c7 40 44 99 28 00 00", "Extend a bank loan").uses(const { &[LoanAction::ExtendBank.token() as usize] }),
        Point::keep(0x33ee81, "c7 40 44 98 28 00 00", "Refuse a country loan").uses(const { &[LoanAction::RefuseCountry.token() as usize] }),
        Point::keep(0x5ddc3d, "ba ad 28 00 00", "Loan object field").uses(&[LOAN as usize]),
        Point::keep(0x5d72e5, "ba 9d 28 00 00", "Borrower field").uses(&[ACTOR as usize]),
        Point::keep(0x11bc6fb, "49 8d 47 10", "Loan object identity").uses(&[ID_TYPE]),
    ]
}

struct Account {
    loans: Vec<Loan>,
    treasury: i32,
}
impl Account {
    fn read(m: &Memory, ctx: &World, actor: Tag) -> GResult<Self> {
        let c = crate::country(m, ctx, actor)?;
        Ok(Self { loans: loans_of(m, c)?, treasury: c.treasury(m)? })
    }
    fn find(&self, m: &Memory, id: u64) -> GResult<Option<Loan>> {
        // Only pass IDs from the borrower's list to the native type dispatch.
        for &loan in &self.loans {
            if m.u64(loan.addr() + ID_TYPE)? == id {
                let found = FIND_ID.call(m, [&id as *const u64 as usize])?;
                return Ok((found == loan.addr()).then_some(loan));
            }
        }
        Ok(None)
    }
}
fn affordable(treasury: i32, amount: i32) -> bool {
    treasury / 1000 >= amount
}
fn evaluate(key: LoanKey, today: i32, treasury: i32, amount: Option<i32>) -> LoanState {
    LoanState { loan_id: key.loan_id, exists: amount.is_some(), affordable: amount.is_some_and(|a| affordable(treasury, a)), expired: key.expiry_date < today }
}
pub(super) fn read(m: &Memory, ctx: &World, keys: &[LoanKey]) -> GResult<Box<[LoanState]>> {
    let today = ctx.world.date(m)?;
    let actor = ctx.player.acting();
    let account = actor.map(|tag| Account::read(m, ctx, tag)).transpose()?;
    keys.iter()
        .map(|&key| {
            let Some(a) = account.as_ref().filter(|_| Some(key.borrower) == actor) else { return Ok(evaluate(key, today, 0, None)) };
            let amount = a.find(m, key.loan_id)?.map(|l| l.amount(m)).transpose()?;
            Ok(evaluate(key, today, a.treasury, amount))
        })
        .collect()
}

fn written(actor: Tag, id: u64, action: LoanAction, name: impl Fn(u32) -> Option<String>) -> Option<String> {
    let body = Block::new().tag(&name(ACTOR)?, actor.letters()).id(&name(LOAN)?, id);
    Some(commands::write(&name(action.token())?, body))
}
pub(super) fn build<'m>(m: &'m Memory, ctx: &World, actor: Tag, id: u64, action: LoanAction) -> Option<NativeCommand<'m>> {
    let account = Account::read(m, ctx, actor).ok()?;
    let loan = account.find(m, id).ok()??;
    if !action.allowed(loan.lender(m).ok()?.valid(), affordable(account.treasury, loan.amount(m).ok()?)) {
        return None;
    }
    NativeCommand::from_written(m, &written(actor, id, action, |token| commands::type_name(m, token))?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: LoanKey = LoanKey { loan_id: (73 << 32) | 12, borrower: Tag(0x0100_0001_0041_5246), expiry_date: 10 };
    #[test]
    fn repayment_fields_and_action_types() {
        for (action, token) in [(LoanAction::Repay, 0x289a), (LoanAction::ExtendBank, 0x2899), (LoanAction::RefuseCountry, 0x2898)] {
            let value = written(KEY.borrower, KEY.loan_id, action, |n| {
                Some(
                    match n {
                        0x289d => "country",
                        0x28ad => "loan",
                        _ if n == token => "order",
                        _ => return None,
                    }
                    .into(),
                )
            })
            .unwrap();
            assert_eq!(value.replace(' ', ""), r#"order={country="FRA"loan={id=73type=12}}"#);
        }
        assert!(!LoanAction::Repay.allowed(false, false));
        assert!(!LoanAction::ExtendBank.allowed(true, true));
        assert!(!LoanAction::RefuseCountry.allowed(false, true));
    }
    #[test]
    fn only_expire_after_the_deadline_and_count_whole_ducats() {
        assert!(!evaluate(KEY, 9, 10000, None).exists);
        assert!(!evaluate(KEY, 9, 9999, Some(10)).affordable);
        assert_eq!(evaluate(KEY, 10, 10000, Some(10)), LoanState { loan_id: KEY.loan_id, exists: true, affordable: true, expired: false });
        assert!(evaluate(KEY, 11, 10000, Some(10)).expired);
    }
}
