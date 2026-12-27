//! Project the terms of an offer without retaining a province, unit or action pointer.
use super::*;
use crate::domain::foreign::diplomacy::{BREAKDOWN_CLEAR, BREAKDOWN_KEY, THREAD_BREAKDOWN};
use eu4_harmony_core_native::{
    containers, game_heap,
    objects::{campaign::globals, Province, Unit},
};

const REGIONS: usize = 0x4f0;
const REGIONS_END: usize = 0x4f8;
const REGION_NAME: usize = 0x30;
const REGION_ID: usize = 0x7c;
const COMPANY: usize = 0x8a8;
const VALID: usize = 8;
const ARMY: usize = 0x80;
const FLEET: usize = 0x88;
const RENTED: usize = 0x90;
const HIRED: usize = 0x98;
const LEADER: usize = 0x50;

const OWNER_VALID: usize = 0x46f;
pub(crate) const PORT_ZONE: usize = 0x1a0;
pub(crate) const SIGHT: usize = 0x2320;
pub(crate) const SIGHT_END: usize = 0x2328;
const EXTRA: usize = 0x48;
const PRICE: usize = 0x233f330;
const MAX_SHARE: usize = 0x233fb48;
const MIN_SHARE: usize = 0x233fb6c;
const INTEREST: usize = 0x233f2c8;
const MAX_INTEREST: usize = 0x233f2ec;
const MIN_INTEREST: usize = 0x233f2f0;
const MAX_MONTHS: usize = 0x233f2c0;
const MIN_MONTHS: usize = 0x233f2c4;

static COMMANDER: CheckedCall<2> = CheckedCall::direct(0x1287637, "e8 54 e6 5d ff", "condottieri leader label");
static CARGO: CheckedCall<1> = CheckedCall::direct(0x13a5245, "e8 06 e1 56 ff", "fleet sale exclusions");
static NEARBY: CheckedCall<2> = CheckedCall::direct(0x13a7ad9, "e8 12 33 68 ff", "units near the region");
static UNKNOWN: CheckedCall<3> = CheckedCall::direct(0x13a7aef, "e8 ac 2f 68 ff", "unknown provinces in the region");
static BLOCK: CheckedCall<0> = CheckedCall::direct(0x13a33b2, "e8 d9 a0 04 ff", "nation ruining rule");
static CHARTER: CheckedCall<5> = CheckedCall::direct(0x471842, "e8 b9 20 00 00", "charter eligibility");
static OWNERS: CheckedCall<2> = CheckedCall::direct(0x54cf5f, "e8 cc fd ff ff", "owners considered for a threat");
static CLAIM: CheckedCall<3> = CheckedCall::direct(0x54d0b6, "e8 e5 01 00 00", "threatened province and claimant");
static LIMIT: CheckedCall<2> = CheckedCall::direct(0x1289340, "e8 8b bd 0e ff", "condottieri limit");
static NUMBER: CheckedCall<2> = CheckedCall::direct(0x128ac5d, "e8 0e b6 47 00", "format diplomatic numbers");
static COST: CheckedCall<2> = CheckedCall::direct(0x13a01e8, "e8 c3 d3 66 ff", "favors needed for this core");
static BASE_PRICE: CheckedCall<2> = CheckedCall::direct(0x471edc, "e8 ff 0d 00 00", "base charter price");
static TAX: CheckedCall<4> = CheckedCall::direct(0x13a39fd, "e8 ae 9c 66 ff", "sale tax");
static PRODUCTION: CheckedCall<4> = CheckedCall::direct(0x13a3a13, "e8 d8 a5 66 ff", "sale production");
static MANPOWER: CheckedCall<4> = CheckedCall::direct(0x13a3a2a, "e8 21 a1 66 ff", "sale manpower");
mod description;
pub(super) fn points() -> Vec<Point> {
    let mut points = description::points();
    points.extend([
        COMMANDER.point(),
        CARGO.point(),
        NEARBY.point(),
        UNKNOWN.point(),
        BLOCK.point(),
        CHARTER.point(),
        OWNERS.point(),
        CLAIM.point(),
        LIMIT.point(),
        NUMBER.point(),
        COST.point(),
        BASE_PRICE.point(),
        TAX.point(),
        PRODUCTION.point(),
        MANPOWER.point(),
        Point::keep(0x13a7a5c, "48 8b 05 75 84 f9 00 4c 8b b0 f8 04 00 00 4c 2b b0 f0 04 00 00", "region vector").uses(&[globals::MAP, REGIONS, REGIONS_END]),
        Point::keep(0x13a7b13, "49 8d 56 30", "region label").uses(&[REGION_NAME]),
        Point::keep(0x13a7cb1, "8b 51 7c", "region number").uses(&[REGION_ID]),
        Point::keep(0x471801, "48 8b 89 a8 08 00 00 48 8b 01 ff 50 08", "trade company eligibility").uses(&[COMPANY, VALID]),
        Point::keep(0x13a5d7d, "ff 90 88 00 00 00", "fleet test").uses(&[FLEET]),
        Point::keep(0x12892ed, "ff 90 80 00 00 00", "army test").uses(&[ARMY]),
        Point::keep(0x12892fd, "ff 90 90 00 00 00", "army already offered").uses(&[RENTED]),
        Point::keep(0x128930d, "ff 90 98 00 00 00", "army already employed").uses(&[HIRED]),
        Point::keep(0x1289727, "ff 50 50", "valid commander").uses(&[LEADER]),
        Point::keep(0x13a5f0f, "80 b8 6f 04 00 00 00 74 10 48 83 b8 50 05 00 00 00 74 06 8b 91 a0 01 00 00", "port visibility").uses(&[
            OWNER_VALID,
            Province::PORT,
            PORT_ZONE,
        ]),
        Point::keep(0x13a5f28, "49 8b 88 20 23 00 00 49 8b 80 28 23 00 00", "recipient visibility").uses(&[SIGHT, SIGHT_END]),
        Point::keep(0x13a5f45, "66 83 3c 41 00", "positive visibility"),
        Point::keep(0x128aac8, "8b 81 f0 03 00 00 41 89 40 40 8b 81 f8 03 00 00 41 89 40 48 8b 81 f4 03 00 00 41 89 40 44", "loan terms").uses(&[
            DETAILS,
            SECOND_DETAIL,
            EXTRA,
        ]),
        Point::keep(0x12887bd, "0f 11 43 48", "unit pointer and identity").uses(&[EXTRA]),
        Point::keep(0x10816b6, "48 89 42 44", "province claimant").uses(&[SECOND_DETAIL]),
        Point::keep(0x13a635c, "69 0d ca 8f f9 00 10 27 00 00", "sale price limit").uses(&[PRICE]),
        Point::keep(0x13ffd20, "8b 05 22 fe f3 00 4c 8b da 44 8b 0d 3c fe f3 00", "trade power range").uses(&[MAX_SHARE, MIN_SHARE]),
        Point::keep(
            0x128ad6e,
            "0f af 1d 53 45 0b 01 01 9f f4 03 00 00 8b 87 f4 03 00 00 3b 05 65 45 0b 01 7e 0c 8b 05 61 45 0b 01",
            "loan interest change and range",
        )
        .uses(&[INTEREST, MAX_INTEREST, MIN_INTEREST]),
        Point::keep(0x128b1d2, "3b 05 e8 40 0b 01 0f 4f 0d e5 40 0b 01", "loan duration range").uses(&[MAX_MONTHS, MIN_MONTHS]),
        Point::keep(0x1499eae, "45 8b 94 19 70 07 00 00", "subsidy income").uses(&[Country::LAST_INCOME]),
        Point::keep(0x1499f07, "f3 0f 5e 05 dd 79 92 00", "subsidy slider divisor"),
        Point::keep(0x1289aeb, "83 eb 64", "condottieri price step"),
        Point::keep(0x149a6ea, "83 81 b4 02 00 00 0a", "subsidy duration step"),
        Point::keep(0x128ad64, "b9 0a 00 00 00", "large interest step"),
        Point::keep(0x128b1b0, "8b 01 ff 50 38 ba 01 00 00 00 b9 0c 00 00 00 84", "loan duration steps"),
        Point::keep(0x13a7f75, "89 42 40", "selected region").uses(&[DETAILS]),
    ]);
    points
}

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
    duration: i32,
    interest: i32,
    // Only the price actually shown to the sender may be submitted.
    quote: Option<i32>,
}
impl Input {
    pub(super) fn new(form: Form) -> Self {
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
    min_months: i32,
    max_months: i32,
    min_interest: i32,
    max_interest: i32,
    step: i32,
}
fn cycle(value: i32, delta: i32, min: i32, max: i32) -> i32 {
    let next = value.saturating_add(delta);
    if next > max {
        min
    } else if next < min {
        max
    } else {
        next
    }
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
    pub(super) fn bytes(&self) -> usize {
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
    fn row(&mut self, selection: Selection, name: GameText, enabled: bool) {
        self.rows.push(OptionRow { selection, name, enabled, leader: GameText::empty(), counts: Default::default() });
    }
}
pub(super) fn number(m: &Memory, value: i32) -> GResult<GameText> {
    let mut buffer = [0u8; 32];
    NUMBER.target().call(m, [value as usize, buffer.as_mut_ptr() as usize])?;
    text(buffer.into_iter().take_while(|&b| b != 0).collect())
}
fn decimal(m: &Memory, value: i32, places: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| crate::domain::mechanics::SIGNED_BALANCE.call(m, [out, std::ptr::from_ref(&value) as usize, places, 0, 0]))?.1)
}
fn period(m: &Memory, n: i32, key: &std::ffi::CStr) -> GResult<GameText> {
    let mut bytes = number(m, n)?.as_bytes().to_vec();
    bytes.push(b' ');
    bytes.extend(game_string::localized(m, key.as_ptr() as usize)?);
    text(bytes)
}

fn regions(m: &Memory, a: DiplomaticAction, p: &mut Parameters) -> GResult<()> {
    let map = m.ptr(m.at(globals::MAP))?;
    let start = m.ptr(map + REGIONS)?;
    let n = containers::span(start, m.ptr(map + REGIONS_END)?, 8, crate::MAX_PROVINCES)?;
    let from = a.from(m)?.0 as usize;
    let to = a.to(m)?.0 as usize;
    for i in (0..n).rev() {
        let at = m.ptr(start + i * 8)?;
        if at == 0 || NEARBY.target().call(m, [from, i])? as u8 == 0 || UNKNOWN.target().call(m, [to, from, i])? as i32 <= 0 {
            continue;
        }
        let id = m.i32(at + REGION_ID)?;
        if id >= 0 {
            p.row(Selection::Region(id), text(game_string::read(m, at + REGION_NAME)?)?, true);
        }
    }
    Ok(())
}

fn collect(m: &Memory, call: impl FnOnce(usize) -> Result<usize, String>) -> GResult<Vec<u64>> {
    let mut v = [0usize; 3];
    let result = (|| -> GResult<Vec<u64>> {
        call(v.as_mut_ptr() as usize)?;
        let n = containers::span(v[0], v[1], 8, crate::MAX_PROVINCES)?;
        Ok((0..n).map(|i| m.u64(v[0] + i * 8)).collect::<Result<_, _>>()?)
    })();
    game_heap::free_vector(m, v)?;
    result
}
fn province_name(m: &Memory, province: Province) -> GResult<GameText> {
    let geometry = province.geometry(m)?.ok_or_else(|| "missing province geometry".to_owned())?;
    text(geometry.name().read(m)?)
}

fn province_row(m: &Memory, p: &mut Parameters, province: Province, claimant: Option<Tag>, enabled: bool) -> GResult<()> {
    let Some(id) = ProvinceId::new(province.id(m)? as u32) else { return Ok(()) };
    let mut name = province_name(m, province)?;
    if let Some(tag) = claimant.filter(|_| p.displayed.form != Form::Threat) {
        let label = functions::COUNTRY_NAME.call(m, [std::ptr::from_ref(&tag.0) as usize, 0, 0, 0])?;
        let mut bytes = name.as_bytes().to_vec();
        bytes.push(b' ');
        bytes.extend(game_string::read(m, label)?);
        name = text(bytes)?;
    }
    p.row(Selection::Province { province: id, claimant: claimant.map(|t| t.0) }, name, enabled);
    Ok(())
}

fn threat_owners(m: &Memory, a: DiplomaticAction) -> GResult<Vec<Tag>> {
    // 0x54cd30 initializes a game array, unlike the unlawful territory vector.
    let mut array = [0usize; 3];
    let at = array.as_mut_ptr() as usize;
    OWNERS.target().call(m, [a.addr(), at])?;
    let owners = containers::array(m, at, 32768);
    if array[1] != 0 {
        game_heap::delete(m, array[1], (array[2] as u32 as usize) * 8)?;
    }
    Ok(owners?.into_iter().map(|tag| Tag(tag as u64)).collect())
}

fn provinces(m: &Memory, ctx: &Ctx, recipient: Country, a: DiplomaticAction, p: &mut Parameters) -> GResult<()> {
    let form = p.displayed.form;
    if form == Form::Unlawful {
        let candidates = collect(m, |out| crate::domain::foreign::UNLAWFUL.target().call(m, [recipient.addr(), out, ctx.country.addr()]))?;
        for ptr in candidates {
            if let Some(province) = Province::from_addr(ptr as usize) {
                province_row(m, p, province, None, true)?;
            }
        }
        return Ok(());
    }
    let owners = match form {
        Form::Threat => threat_owners(m, a)?,
        Form::Province => vec![ctx.player],
        _ => vec![a.to(m)?],
    };
    let mut claimants = vec![ctx.player];
    if matches!(form, Form::Threat | Form::Core) {
        claimants.extend(ctx.country.subjects().read(m, 32768)?);
    }
    let favors = if form == Form::Core {
        recipient.relations().get(m, ctx.player.index() as usize, 32768)?.map(|r| r.favors(m)).transpose()?.unwrap_or_default()
    } else {
        0
    };
    let block = form == Form::Province && BLOCK.target().call(m, [])? as u8 != 0;
    let map = crate::province_array(m, ctx.world)?;
    for tag in owners {
        let country = crate::country(m, ctx, tag)?;
        let owned = country.owned(m)?;
        let count = containers::bounded(country.owned_count(m)?, crate::MAX_PROVINCES)?;
        for i in 0..count {
            let Some(province) = map.get(m.u32(owned + 4 * i)? as usize) else { continue };
            if province.owner(m)? != tag {
                continue;
            }
            if form == Form::Threat {
                for &claimant in &claimants {
                    if CLAIM.target().call(m, [a.addr(), province.addr(), claimant.0 as usize])? as u8 != 0 {
                        province_row(m, p, province, Some(claimant), true)?;
                    }
                }
                continue;
            }
            if province.controller(m)? != tag {
                continue;
            }
            if form == Form::Core {
                let cores = province.cores().read(m, 32768)?;
                let mut price = 0i32;
                COST.target().call(m, [province.addr(), std::ptr::from_mut(&mut price) as usize])?;
                for &claimant in &claimants {
                    if claimant != tag && cores.contains(&claimant) {
                        province_row(m, p, province, Some(claimant), price <= favors)?;
                    }
                }
                continue;
            }
            if country.capital(m)? == Some(province) {
                continue;
            }
            let enabled = if form == Form::Charter {
                let Some(g) = province.geometry(m)? else { continue };
                let company = m.ptr(province.addr() + COMPANY)?;
                if g.terrain(m)? & 0x40 == 0 || company == 0 || m.call(m.vslot(company, VALID)?, &[company])? as u8 == 0 {
                    continue;
                }
                CHARTER.target().call(m, [ctx.country.addr(), country.addr(), province.addr(), 0, 0])? as u8 != 0
            } else {
                !block || !province.cores().read(m, 32768)?.contains(&ctx.player)
            };
            province_row(m, p, province, None, enabled)?;
        }
    }
    Ok(())
}

fn visible_fleet(m: &Memory, recipient: Country, unit: Unit) -> GResult<bool> {
    let Some(location) = unit.location(m)? else { return Ok(false) };
    let Some(geometry) = location.geometry(m)? else { return Ok(false) };
    let zone = if geometry.terrain(m)? & 8 != 0 && m.u8(location.addr() + OWNER_VALID)? != 0 && location.port(m)? != 0 {
        m.u32(geometry.addr() + PORT_ZONE)?
    } else {
        location.id(m)? as u32
    } as usize;
    let start = m.ptr(recipient.addr() + SIGHT)?;
    let n = containers::span(start, m.ptr(recipient.addr() + SIGHT_END)?, 2, crate::MAX_PROVINCES + 1)?;
    Ok(zone < n && m.u16(start + zone * 2)? as i16 > 0)
}

fn units(m: &Memory, ctx: &Ctx, recipient: Country, p: &mut Parameters) -> GResult<Option<Unit>> {
    let army = p.displayed.form == Form::Condottieri;
    let limit = if army { LIMIT.target().call(m, [ctx.country.addr(), 0])? as i32 } else { 0 };
    let mut remaining = limit;
    let mut candidates = Vec::new();
    for unit in ctx.country.units().read(m, crate::MAX_UNITS)? {
        let test = |offset| -> GResult<bool> { Ok(m.call(m.vslot(unit.addr(), offset)?, &[unit.addr()])? as u8 != 0) };
        if !test(if army { ARMY } else { FLEET })? || (!army && !visible_fleet(m, recipient, unit)?) {
            continue;
        }
        let regiments = unit.regiments().read(m, crate::MAX_UNITS)?;
        let mut enabled = true;
        let mut commander = GameText::empty();
        if army {
            if test(RENTED)? || test(HIRED)? {
                remaining -= regiments.len() as i32;
                enabled = false;
            }
            if let Some(leader) = unit.leader(m)? {
                if m.call(m.vslot(leader.addr(), LEADER)?, &[leader.addr()])? as u8 != 0 {
                    commander = text(game_string::written(m, |out| COMMANDER.target().call(m, [leader.addr(), out]))?.1)?;
                    if leader.royal_ruler(m)? != 0 || leader.royal_heir(m)? != 0 {
                        enabled = false;
                    }
                }
            }
            if commander.is_empty() {
                commander = text(game_string::localized(m, c"NO_LEADER".as_ptr() as usize)?)?;
            }
        } else {
            let navy = m.call(m.vslot(unit.addr(), description::NAVY)?, &[unit.addr()])?;
            enabled = navy != 0 && CARGO.target().call(m, [navy])? == 0;
        }
        let mut counts = [0; 4];
        let mut strength = 0i64;
        for regiment in &regiments {
            strength += i64::from(regiment.strength(m)?);
            if let Some(t) = regiment.r#type(m)? {
                let index = t.kind(m)? - if army { 0 } else { 3 };
                if let Some(n) = counts.get_mut(index as usize) {
                    *n += 1;
                }
            }
        }
        candidates.push((strength, unit, enabled, regiments.len(), counts, commander));
    }
    candidates.sort_by_key(|row| row.0);
    if army {
        p.available_label = text(game_string::localized(m, c"CONDOTTIERI_NUM_AVAILABLE".as_ptr() as usize)?)?;
        p.available = text([number(m, limit - remaining)?.as_bytes(), b"/", number(m, limit)?.as_bytes()].concat())?;
    }
    let mut selected = None;
    for (_, unit, enabled, count, counts, leader) in candidates {
        let enabled = enabled && (!army || count as i32 <= remaining);
        let selection = Selection::Unit(unit.id(m)?);
        if enabled && p.displayed.selected == Some(selection) {
            selected = Some(unit);
        }
        let name = text(game_string::read(m, m.call(m.vslot(unit.addr(), Unit::DISPLAY_NAME)?, &[unit.addr()])?)?)?;
        let [a, b, c, d] = counts;
        let counts = [number(m, a)?, number(m, b)?, number(m, c)?, number(m, d)?];
        p.rows.push(OptionRow { selection, name, enabled, counts, leader });
    }
    Ok(selected)
}

fn income(m: &Memory, country: Country, subsidies: bool) -> GResult<i32> {
    let mut total = 0i32;
    for i in 0..18 {
        if matches!(i, 9..=14 | 17) || subsidies && i == 7 {
            continue;
        }
        total = total.saturating_add(country.last_income().get(m, i)?);
    }
    Ok(total.max(0))
}

fn sale_limit(m: &Memory, province: Province, price: i32) -> GResult<i32> {
    let mut total = 0i64;
    for getter in [&TAX, &PRODUCTION, &MANPOWER] {
        let mut value = 0i32;
        getter.target().call(m, [province.addr(), std::ptr::from_mut(&mut value) as usize, 1, 0])?;
        total += i64::from(value);
    }
    Ok((total * i64::from(price) / 1000).clamp(0, i64::from(i32::MAX)) as i32)
}

fn share(slider: u8, min: i32, max: i32) -> i32 {
    (min + ((max - min) * i32::from(slider) + 50) / 100) * 10
}
fn fleet_price(slider: u8, price: i32) -> i32 {
    ((i64::from(slider) * i64::from(price) + 5) / 10) as i32
}
fn subsidy(slider: u8, revenue: i32) -> i32 {
    ((f32::from(slider) / 200.0) * (revenue as f32 / 1000.0) * 1000.0 + 0.5) as i32
}

fn set(m: &Memory, a: DiplomaticAction, value: i32) -> GResult<()> {
    Ok(m.write(a.addr() + DETAILS, &value.to_le_bytes())?)
}
fn accepts(m: &Memory, a: DiplomaticAction, value: i32) -> GResult<bool> {
    set(m, a, value)?;
    if a.kind_token(m)? == 0x33b9 {
        for method in [DiplomaticAction::OFFERED, DiplomaticAction::ALLOWED] {
            if m.call(a.vslot(m, method)?, &[a.addr(), 0, 0])? as u8 == 0 {
                return Ok(false);
            }
        }
    }
    let mut scratch = [0usize; 4];
    let list = THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), scratch.as_mut_ptr() as usize])?;
    BREAKDOWN_CLEAR.call(m, [list])?;
    let result = m.call(a.vslot(m, DiplomaticAction::ACCEPTANCE)?, &[a.addr(), list, 0]);
    BREAKDOWN_CLEAR.call(m, [list])?;
    Ok(result? as i32 > 0)
}
fn largest(mut accepts: impl FnMut(u8) -> GResult<bool>) -> GResult<u8> {
    let (mut lo, mut hi) = (0u8, 100u8);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if accepts(mid)? {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    Ok(lo)
}

fn terms(m: &Memory, ctx: &Ctx, recipient: Country, a: DiplomaticAction, p: &mut Parameters) -> GResult<Option<i32>> {
    let input = p.displayed;
    let slider = input.slider.unwrap_or(0);
    if slider > 100 {
        return Ok(None);
    }
    let value = match input.form {
        Form::Loan => {
            let controls = Controls {
                min_months: m.i32(m.at(MIN_MONTHS))?,
                max_months: m.i32(m.at(MAX_MONTHS))?,
                min_interest: m.i32(m.at(MIN_INTEREST))?,
                max_interest: m.i32(m.at(MAX_INTEREST))?,
                step: m.i32(m.at(INTEREST))?,
            };
            p.controls = controls;
            p.duration = period(m, input.duration, c"MONTHS")?;
            p.interest = text([decimal(m, input.interest, 2)?.as_bytes(), b" %"].concat())?;
            if !(controls.min_months..=controls.max_months).contains(&input.duration)
                || !(controls.min_interest..=controls.max_interest).contains(&input.interest)
            {
                return Ok(None);
            }
            m.write(a.addr() + SECOND_DETAIL, &input.interest.to_le_bytes())?;
            m.write(a.addr() + EXTRA, &input.duration.to_le_bytes())?;
            let amount = (f32::from(slider) / 100.0 * (ctx.country.treasury(m)?.max(0) as f32 / 1000.0)) as i32;
            p.amount = number(m, amount)?;
            if amount == 0 {
                return Ok(None);
            }
            amount
        }
        Form::Subsidies => {
            let amount = subsidy(slider, income(m, ctx.country, true)?);
            p.duration = period(m, input.duration, c"YEARS")?;
            p.amount = decimal(m, amount, 2)?;
            if !(10..=400).contains(&input.duration) || input.duration % 10 != 0 || amount < 100 {
                return Ok(None);
            }
            m.write(a.addr() + SECOND_DETAIL, &input.duration.to_le_bytes())?;
            amount
        }
        Form::Trade => {
            let min = m.i32(m.at(MIN_SHARE))?.clamp(0, 100);
            let max = m.i32(m.at(MAX_SHARE))?.clamp(min, 100);
            let slider = match input.slider {
                Some(v) => v,
                None => largest(|v| accepts(m, a, share(v, min, max)))?,
            };
            p.displayed.slider = Some(slider);
            let amount = share(slider, min, max);
            p.amount = text([number(m, amount / 10)?.as_bytes(), b"%"].concat())?;
            if amount == 0 {
                return Ok(None);
            }
            amount
        }
        Form::Ships | Form::Condottieri => {
            let Some(unit) = units(m, ctx, recipient, p)? else { return Ok(None) };
            let mut identity = [0u8; 16];
            identity[..8].copy_from_slice(&unit.addr().to_le_bytes());
            identity[8..].copy_from_slice(&unit.id(m)?.to_le_bytes());
            m.write(a.addr() + EXTRA, &identity)?;
            if input.form == Form::Ships {
                let price = m.i32(m.at(PRICE))?.max(0);
                let slider = match input.slider {
                    Some(v) => v,
                    None => largest(|v| accepts(m, a, fleet_price(v, price)))?,
                };
                p.displayed.slider = Some(slider);
                let amount = fleet_price(slider, price);
                p.amount = number(m, amount)?;
                amount
            } else {
                let slider = if let Some(value) = input.slider {
                    value
                } else {
                    let mut value = 50;
                    while value > 0 && !accepts(m, a, i32::from(value) * 100)? {
                        value -= 1;
                    }
                    value
                };
                p.displayed.slider = Some(slider);
                let amount = i32::from(slider) * 100;
                p.amount = text([decimal(m, amount, 1)?.as_bytes(), b"x"].concat())?;
                amount
            }
        }
        Form::Share | Form::Steal => {
            regions(m, a, p)?;
            let Some(Selection::Region(id)) = input.selected else { return Ok(None) };
            id
        }
        Form::Province | Form::Charter | Form::Unlawful | Form::Threat | Form::Core => {
            provinces(m, ctx, recipient, a, p)?;
            let Some(Selection::Province { province, claimant }) = input.selected else { return Ok(None) };
            if !p.rows.iter().any(|r| Some(r.selection) == input.selected && r.enabled) {
                return Ok(None);
            }
            let id = province.get() as i32;
            if matches!(input.form, Form::Province | Form::Charter) {
                let (max, base) = if input.form == Form::Province {
                    let Some(province) = crate::province_array(m, ctx.world)?.get(id as usize) else { return Ok(None) };
                    (sale_limit(m, province, m.i32(m.at(PRICE))?)?, 0)
                } else {
                    let revenue = income(m, recipient, false)?.max(1000);
                    (revenue.saturating_mul(180) / 1000, BASE_PRICE.target().call(m, [ctx.country.addr(), 0])? as i32)
                };
                let amount = (f32::from(slider) / 100.0 * max as f32) as i32;
                p.amount = number(m, amount.saturating_add(base))?;
                m.write(a.addr() + SECOND_DETAIL, &id.to_le_bytes())?;
                amount
            } else {
                if let Some(tag) = claimant {
                    m.write(a.addr() + SECOND_DETAIL, &tag.to_le_bytes())?;
                }
                id
            }
        }
    };
    Ok(Some(value))
}

pub(super) fn prepare(m: &Memory, ctx: &Ctx, recipient: Country, a: DiplomaticAction, input: Input, post: bool) -> GResult<Parameters> {
    let mut p = Parameters {
        rows: Vec::new(),
        controls: Controls::default(),
        displayed: input,
        amount: GameText::empty(),
        duration: GameText::empty(),
        interest: GameText::empty(),
        available: GameText::empty(),
        available_label: GameText::empty(),
        monthly: GameText::empty(),
        description: GameText::empty(),
        ready: false,
    };
    let value = terms(m, ctx, recipient, a, &mut p)?;
    if !matches!(input.form, Form::Condottieri | Form::Ships) {
        p.rows.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()).then(a.selection.cmp(&b.selection)));
    }
    if !post && input.selected.is_none() {
        let prompt = match input.form {
            Form::Ships => Some(c"SELLSHIPS_NO_SELECTED"),
            Form::Condottieri => Some(c"OFFERCONDOTTIERI_NO_SELECTED"),
            Form::Charter => Some(c"SELECT_CHARTER_PROVINCE"),
            Form::Province => Some(c"SELL_PROV_OWN"),
            Form::Core => Some(c"RETURN_CORE_OWN"),
            _ => None,
        };
        if let Some(key) = prompt {
            p.description = text(game_string::localized(m, key.as_ptr() as usize)?)?;
        }
    }
    if let Some(value) = value {
        let selected = match input.form {
            Form::Trade | Form::Loan | Form::Subsidies => input.selected.is_none(),
            _ => p.rows.iter().any(|r| Some(r.selection) == input.selected && r.enabled),
        };
        if selected && (!post || input.quote == Some(value)) {
            set(m, a, value)?;
            p.displayed.quote = Some(value);
            p.ready = true;
            if !post {
                p.description = description::offer(m, ctx, recipient, a, &mut p, value)?;
            }
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loan_buttons_wrap_at_the_define_limits() {
        let c = Controls { min_months: 1, max_months: 24, min_interest: 500, max_interest: 2000, step: 100 };
        let mut i = Input::new(Form::Loan);
        assert_eq!(i.duration, 12);
        assert_eq!(i.interest, 1000);
        i = c.adjust(i, Adjustment::Duration(true), true);
        assert_eq!(i.duration, 24);
        assert_eq!(c.adjust(i, Adjustment::Duration(true), false).duration, 1);
        i = c.adjust(i, Adjustment::Interest(true), true);
        assert_eq!(i.interest, 2000);
        i = c.adjust(i, Adjustment::Interest(true), false);
        assert_eq!(i.interest, 500);
        assert_eq!(c.adjust(i, Adjustment::Interest(false), false).interest, 2000);
    }
    #[test]
    fn subsidy_uses_half_income_and_clamps_duration() {
        let c = Controls::default();
        let mut i = Input::new(Form::Subsidies);
        assert_eq!(subsidy(100, 25301), 12651);
        i = c.adjust(i, Adjustment::Duration(true), false);
        assert_eq!(i.duration, 20);
        i = c.adjust(i, Adjustment::Duration(true), true);
        assert_eq!(i.duration, 400);
        assert_eq!(c.adjust(i, Adjustment::Duration(true), false), i);
        assert_eq!(c.adjust(i, Adjustment::Duration(false), true).duration, 10);
    }
    #[test]
    fn reuse_of_a_province_or_unit_never_carries_a_quote() {
        let province = ProvinceId::new(123).unwrap();
        let mut i = Input::new(Form::Core).select(Selection::Province { province, claimant: Some(1) });
        i.quote = Some(123);
        let j = i.select(Selection::Province { province, claimant: Some(2) });
        assert_ne!(i.selected, j.selected);
        assert_eq!(j.quote, None);
        let mut ships = Input::new(Form::Ships).select(Selection::Unit(1)).slide(50);
        ships.quote = Some(500);
        assert_eq!(ships.select(Selection::Unit(2)).slider, None);
        assert_eq!(ships.slide(51).quote, None);
    }
    #[test]
    fn accepted_share_and_fleet_price_use_distinct_scales() {
        assert_eq!(share(50, 10, 60), 350);
        assert_eq!(share(51, 10, 60), 360);
        assert_eq!(largest(|s| Ok(share(s, 10, 60) <= 350)).unwrap(), 50);
        assert_eq!(fleet_price(50, 100), 500);
        assert_eq!(fleet_price(100, 100), 1000);
    }
}
