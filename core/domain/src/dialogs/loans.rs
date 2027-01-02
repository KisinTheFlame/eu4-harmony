use super::*;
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
    pub const fn token(self) -> u32 {
        match self {
            Self::Repay => 0x289a,
            Self::ExtendBank => 0x2899,
            Self::RefuseCountry => 0x2898,
        }
    }
    pub fn allowed(self, country: bool, affordable: bool) -> bool {
        match self {
            Self::Repay => affordable,
            Self::ExtendBank => !country,
            Self::RefuseCountry => country,
        }
    }
}
