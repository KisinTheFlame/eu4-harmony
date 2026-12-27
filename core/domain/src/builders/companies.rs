use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompanyId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Company {
    pub id: CompanyId,
    pub name: GameText,
    pub price: i32,
    pub infantry: i32,
    pub cavalry: i32,
    pub artillery: i32,
    pub manpower: i32,
    pub available: bool,
    pub tooltip: GameText,
}
