use super::*;
const OFFERS: usize = 0x23f0;
const OFFER_COUNT: usize = 0x23fc;
const ID: usize = 0x10;
static NAME: CheckedCall<2> = CheckedCall::direct(0x12352cf, "e8 dc a9 6c ff", "Mercenary entry name");
static PRICE: CheckedCall<4> = CheckedCall::direct(0x1235cd9, "e8 d2 af 6c ff", "Company hiring price");
static TROOPS: CheckedCall<3> = CheckedCall::direct(0x12358ee, "e8 0d a8 6c ff", "Company regiments and manpower");
static HIRE: CheckedCall<4> = CheckedCall::direct(0x123518c, "e8 5f 9f 6c ff", "Company availability");
static LOCATION: CheckedCall<4> = CheckedCall::direct(0x9ee050, "e8 5b 17 f1 ff", "Company recruitment location");
pub(super) fn points() -> Vec<Point> {
    vec![
        NAME.point(),
        PRICE.point(),
        TROOPS.point(),
        HIRE.point(),
        LOCATION.point(),
        Point::keep(0x4112e9, "0f 84 b8 08 00 00 49 8b 0c 24 48 8b 81 f0 23 00 00 48 63 89 fc 23 00 00", "Country company offers").uses(&[OFFERS, OFFER_COUNT]),
        Point::keep(0x411353, "48 89 50 10", "Company identity").uses(&[ID]),
    ]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompanyId(u64);
impl CompanyId {
    pub(super) fn block(self) -> Block {
        Block::new().word("id", self.0 >> 32).word("type", self.0 as u32)
    }
}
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
fn offers(m: &Memory, c: Country) -> GResult<impl Iterator<Item = usize>> {
    let n = m.u32(c.addr() + OFFER_COUNT)? as usize;
    let start = m.ptr(c.addr() + OFFERS)?;
    if n > 1000 || n != 0 && start == 0 {
        return Err("invalid company list".to_string().into());
    }
    Ok((0..n).map(move |i| start + i * 8))
}
pub(super) fn list(m: &Memory, c: Country) -> GResult<Snapshot> {
    let mut items = Vec::new();
    for entry in offers(m, c)? {
        let at = m.ptr(entry)?;
        if at == 0 {
            continue;
        }
        let id = CompanyId(m.u64(at + ID)?);
        let (_, name) = game_string::written(m, |out| NAME.target().call(m, [at, out]))?;
        let (may, help) = game_string::written(m, |out| HIRE.target().call(m, [at, c.addr(), 1, out]))?;
        let mut price = 0i32;
        PRICE.target().call(m, [at, std::ptr::from_mut(&mut price) as usize, c.addr(), 0])?;
        let mut troops = [0i32; 5];
        TROOPS.target().call(m, [at, troops.as_mut_ptr() as usize, c.addr()])?;
        let [infantry, cavalry, artillery, _, manpower] = troops;
        items.push(Company { id, name: text(name)?, price, infantry, cavalry, artillery, manpower, available: may as u8 != 0, tooltip: text(help)? });
    }
    Ok(Snapshot::Companies(items.into_boxed_slice()))
}
pub(super) fn may_hire(m: &Memory, c: Country, p: Province, id: CompanyId, out: usize) -> GResult<bool> {
    for entry in offers(m, c)? {
        let at = m.ptr(entry)?;
        if at != 0 && m.u64(at + ID)? == id.0 {
            return Ok(LOCATION.target().call(m, [at, c.addr(), p.addr(), out])? as u8 != 0);
        }
    }
    Ok(false)
}
