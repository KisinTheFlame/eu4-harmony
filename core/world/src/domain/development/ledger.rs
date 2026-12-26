//! Economy row descriptions. Retain the ten largest contributors during
//! pricing, then resolve names and format both columns before publication.
use super::{
    budget::{self, Components, Total},
    economy::decimal,
    *,
};
use crate::{
    domain::{
        foreign::{subjects, trade},
        governance::advisors,
        CheckedCall,
    },
    economy::{
        localized,
        Value::{Fixed, Integer, Text},
        ARMY_UPKEEP_TERMS, FORMAT_MODIFIER_BREAKDOWN,
    },
    Province,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions, ProvinceGeometry},
};

static PRODUCTION_EFFICIENCY: CheckedCall<4> = CheckedCall::direct(0xeb959a, "e8 51 a0 47 ff", "Economy rows: production efficiency");
static TRADE_EFFICIENCY: CheckedCall<3> = CheckedCall::direct(0xeb9791, "e8 4a 9b 47 ff", "Economy rows: trade efficiency");
static PAYS_TARIFFS: CheckedCall<1> = CheckedCall::direct(0xeba107, "e8 d4 10 1e ff", "Economy rows: pays tariffs");
static TARIFF: CheckedCall<3> = CheckedCall::direct(0xeba121, "e8 aa fe 50 ff", "Economy rows: tariff");
static VASSAL_RATE: CheckedCall<2> = CheckedCall::direct(0xeba6a5, "e8 16 c6 40 ff", "Economy rows: vassal rate");
static LIBERTY: CheckedCall<5> = CheckedCall::direct(0xeba6c4, "e8 67 fa 50 ff", "Economy rows: liberty");
static VASSAL_TAX: CheckedCall<2> = CheckedCall::direct(0xeba6ea, "e8 b1 f0 47 ff", "Economy rows: vassal tax");
static RECEIVES_HARBOR_FEES: CheckedCall<2> = CheckedCall::direct(0xebab8d, "e8 9e 0d a8 ff", "Economy rows: receives harbor fees");
static HARBOR_FEE: CheckedCall<2> = CheckedCall::direct(0xebabcd, "e8 7e ae 4c ff", "Economy rows: harbor fee");
static SUBSIDY_AMOUNT: CheckedCall<2> = CheckedCall::direct(0xebaf25, "e8 a6 50 87 ff", "Economy rows: subsidy amount");
static CONDOTTIERI_PAYMENT: CheckedCall<2> = CheckedCall::direct(0xebb695, "e8 16 a0 ba ff", "Economy rows: condottieri payment");
static REPARATION_PAYMENT: CheckedCall<2> = CheckedCall::direct(0xebbf01, "e8 ba dd 49 ff", "Economy rows: reparation payment");
static REPARATION_EXPIRY: CheckedCall<2> = CheckedCall::direct(0xebc096, "e8 b5 98 40 ff", "Economy rows: war reparations end date");
static DATE: CheckedCall<3> = CheckedCall::direct(0xebdc9e, "e8 8d 7b 82 ff", "Economy rows: date");
static HAS_FORT: CheckedCall<1> = CheckedCall::direct(0xebdeb3, "e8 48 22 21 ff", "Economy rows: has fort");
static MOTHBALLED: CheckedCall<1> = CheckedCall::direct(0xebdec3, "e8 b8 65 28 ff", "Economy rows: mothballed");
static FORT_COST: CheckedCall<3> = CheckedCall::direct(0xebdeda, "e8 91 0a b6 ff", "Economy rows: fort cost");
static ADVISOR_COST: CheckedCall<4> = CheckedCall::direct(0xebd2a4, "e8 17 f3 2e ff", "Economy rows: advisor cost");
static COUNTRY_AREAS: CheckedCall<1> = CheckedCall::direct(0xebd7b8, "e8 13 ca 1d ff", "Economy rows: country areas");
static AREA_LINK: CheckedCall<1> = CheckedCall::direct(0xebd837, "e8 e4 d8 1d ff", "Economy rows: area link");
static IS_STATE: CheckedCall<2> = CheckedCall::direct(0xebd84d, "e8 7e 44 53 ff", "Economy rows: is state");
static STATE_COST: CheckedCall<4> = CheckedCall::direct(0xebd867, "e8 a4 3c 53 ff", "Economy rows: state cost");
static AREA_NAME: CheckedCall<1> = CheckedCall::direct(0xebd898, "e8 d3 12 3c ff", "Economy rows: area name");
static YEAR: CheckedCall<1> = CheckedCall::direct(0xebd49a, "e8 d1 28 21 ff", "Economy rows: year");
static KNOWLEDGE_SHARING: CheckedCall<1> = CheckedCall::direct(0xeb86fc, "e8 cf 35 3d ff", "Economy rows: knowledge sharing");
static SUBSIDIES: CheckedCall<2> = CheckedCall::direct(0xeb881d, "e8 1e d3 40 ff", "Economy rows: subsidies");
static FIRST_COUNTRY: CheckedCall<2> = CheckedCall::direct(0xeb8835, "e8 06 14 1e ff", "Economy rows: first country");
static FLEET_BASING: CheckedCall<2> = CheckedCall::direct(0xeb886b, "e8 80 30 a8 ff", "Economy rows: fleet basing");
static SECOND_COUNTRY: CheckedCall<2> = CheckedCall::direct(0xeb88a6, "e8 15 11 3d ff", "Economy rows: second country");
static WAR_REPARATIONS: CheckedCall<2> = CheckedCall::direct(0xeb894a, "e8 c1 10 3d ff", "Economy rows: war reparations");
static CONDOTTIERI: CheckedCall<2> = CheckedCall::direct(0xeb8a3d, "e8 ce 10 3d ff", "Economy rows: condottieri");
static NODE_ENTRY: CheckedCall<2> = CheckedCall::direct(0xebba45, "e8 16 e3 1d ff", "Economy rows: node entry");
static SPOILS: CheckedCall<2> = CheckedCall::direct(0xebba61, "e8 ea 9e 40 ff", "Economy rows: spoils");
static MONTHLY: CheckedCall<1> = CheckedCall::direct(0xebbbec, "e8 ff e6 1d ff", "Economy rows: monthly");
static INCOME: CheckedCall<3> = CheckedCall::direct(0xebbbfe, "e8 0d 31 26 ff", "Economy rows: income");
static EXPENSE: CheckedCall<3> = CheckedCall::direct(0xebe407, "e8 94 bb 1d ff", "Economy rows: expense");
static INTERACTION: CheckedCall<2> = CheckedCall::direct(0xebf0c4, "e8 37 8a 45 ff", "Economy rows: interaction");
static SUBJECT_INCOME: CheckedCall<5> = CheckedCall::direct(0xebf107, "e8 e4 dd 47 ff", "Economy rows: subject income");
static ARMY_MAINTENANCE: CheckedCall<2> = CheckedCall::direct(0xebf38a, "e8 e1 af 1d ff", "Economy rows: army maintenance");
static ACTIVE_COUNTRIES: CheckedCall<1> = CheckedCall::direct(0xeb8772, "e8 49 0e 27 ff", "Economy rows: active countries");

const ADVISOR_INCREASE: usize = 0x233da00;
const LOYALIST_SHARE: usize = 0x233e048;
const OFFICER_SHARE: usize = 0x233e04c;
const KNOWLEDGE_DIRECTION: usize = 0x40;
const TAX_CHANGE: usize = 0x1a;
const ADVISOR_MODIFIER: usize = 0x73;
const CULTURE_MODIFIER: usize = 0x137;
const FORT_MODIFIER: usize = 0x3d;
// The year calculation loads the same date as core retention. Resolve the
// operand of the checked LEA to avoid a second copy of that global address.
const START_DATE_LOAD: usize = 0xebd484;
const START_DATE: usize = START_DATE_LOAD + 7 + i32::from_le_bytes([0xc9, 0x4e, 0x10, 1]) as usize;

pub(super) fn points() -> Vec<Point> {
    vec![
        PRODUCTION_EFFICIENCY.point(),
        TRADE_EFFICIENCY.point(),
        PAYS_TARIFFS.point(),
        TARIFF.point(),
        VASSAL_RATE.point(),
        LIBERTY.point(),
        VASSAL_TAX.point(),
        RECEIVES_HARBOR_FEES.point(),
        HARBOR_FEE.point(),
        SUBSIDY_AMOUNT.point(),
        CONDOTTIERI_PAYMENT.point(),
        REPARATION_PAYMENT.point(),
        REPARATION_EXPIRY.point(),
        DATE.point(),
        HAS_FORT.point(),
        MOTHBALLED.point(),
        FORT_COST.point(),
        ADVISOR_COST.point(),
        COUNTRY_AREAS.point(),
        AREA_LINK.point(),
        IS_STATE.point(),
        STATE_COST.point(),
        AREA_NAME.point(),
        YEAR.point(),
        KNOWLEDGE_SHARING.point(),
        SUBSIDIES.point(),
        FIRST_COUNTRY.point(),
        FLEET_BASING.point(),
        SECOND_COUNTRY.point(),
        WAR_REPARATIONS.point(),
        CONDOTTIERI.point(),
        NODE_ENTRY.point(),
        SPOILS.point(),
        MONTHLY.point(),
        INCOME.point(),
        EXPENSE.point(),
        INTERACTION.point(),
        SUBJECT_INCOME.point(),
        ARMY_MAINTENANCE.point(),
        ACTIVE_COUNTRIES.point(),
        Point::keep(START_DATE_LOAD, "48 8d 0d c9 4e 10 01", "Advisor salary start date").uses(&[START_DATE]),
        Point::keep(0xebd4b4usize, "48 63 05 45 05 48 01", "Advisor salary increase per year").uses(&[ADVISOR_INCREASE]),
        Point::keep(0xebf10cusize, "4c 8d 05 35 ef 47 01", "Loyalist support share").uses(&[LOYALIST_SHARE]),
        Point::keep(0xebf3b7usize, "4c 8d 05 8e ec 47 01", "Sending officers share").uses(&[OFFICER_SHARE]),
        Point::keep(0xeb8723usize, "80 78 40 00", "Knowledge sharing direction").uses(&[KNOWLEDGE_DIRECTION]),
        Point::keep(0xeb8cbeusize, "41 b8 1a 00 00 00", "Taxation change").uses(&[TAX_CHANGE]),
        Point::keep(0xebd5bausize, "41 b8 73 00 00 00", "Advisor cost modifier").uses(&[ADVISOR_MODIFIER]),
        Point::keep(0xebd625usize, "41 b8 37 01 00 00", "Advisor culture cost modifier").uses(&[CULTURE_MODIFIER]),
        Point::keep(0xebe267usize, "41 b8 3d 00 00 00", "Fort maintenance modifier").uses(&[FORT_MODIFIER]),
    ]
}

fn fixed(m: &Memory, key: &CStr, name: &CStr, raw: i32) -> GResult<Vec<u8>> {
    Ok(localized(m, key, [(name, Fixed(raw))])?.into_bytes())
}

fn date(m: &Memory, raw: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DATE.target().call(m, [&raw const raw as usize, out, 0]))?.1)
}
fn number(m: &Memory, call: &CheckedCall<2>, source: usize) -> GResult<i32> {
    let mut n = 0i32;
    call.target().call(m, [source, &raw mut n as usize])?;
    Ok(n)
}
fn modifier(m: &Memory, c: Country, index: usize) -> GResult<Vec<u8>> {
    let scale = if index == budget::TAX_INCOME_MODIFIER { 83i32 } else { 1000 };
    let mode = if index == CULTURE_MODIFIER { 2 } else { 0 };
    let flat = usize::from(index == budget::TAX_INCOME_MODIFIER);
    let values = crate::modifiers::values(m, c.addr())?;
    Ok(game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, index, &raw const scale as usize, mode, flat]))?.1)
}

#[derive(Clone, Copy)]
enum Contributor {
    Province(Province),
    Node(usize),
    Country(Country),
    Reparations(Country, i32),
}
impl Contributor {
    fn name(self, m: &Memory) -> GResult<Vec<u8>> {
        let at = match self {
            Self::Province(p) => p.geometry(m)?.ok_or_else(|| "missing province geometry".to_string())?.addr() + ProvinceGeometry::NAME,
            Self::Node(node) => m.ptr(node + trade::DEFINITION)? + trade::NAME,
            Self::Country(c) | Self::Reparations(c, _) => functions::COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?,
        };
        Ok(game_string::read(m, at)?)
    }
}

#[derive(Default)]
struct Ranking {
    shown: Vec<(Contributor, i32)>,
    other: i32,
    count: i32,
    last: i32,
    total: i32,
}
impl Ranking {
    // The sorted list inserts after equal values. No names are needed for
    // the remainder, even when a country controls thousands of provinces.
    fn add(&mut self, source: Contributor, n: i32) {
        self.total = self.total.wrapping_add(n);
        self.count += 1;
        self.last = n;
        let index = self.shown.partition_point(|(_, amount)| *amount >= n);
        if index < 10 {
            self.shown.insert(index, (source, n));
            if self.shown.len() > 10 {
                self.other = self.other.wrapping_add(self.shown.pop().unwrap().1);
            }
        } else {
            self.other = self.other.wrapping_add(n);
        }
    }
    fn entries(&self, m: &Memory, out: &mut Vec<u8>) -> GResult<()> {
        for &(source, amount) in &self.shown {
            let name = source.name(m)?;
            out.extend(localized(m, c"CV_ECONOMY_PROVINCE", [(c"PROV", Text(&name)), (c"VAL", Fixed(amount))])?.as_bytes());
            out.push(b'\n');
            if let Contributor::Reparations(_, expires) = source {
                out.extend(format_text(m, c"CV_ECONOMY_LOAN_EXPIRE", &[(c"DATE", &date(m, expires)?)])?.as_bytes());
                out.extend(b"\n\n");
            }
        }
        Ok(())
    }
    fn append(&self, m: &Memory, out: &mut Vec<u8>) -> GResult<()> {
        self.entries(m, out)?;
        others(m, out, self.other)
    }
}
fn others(m: &Memory, out: &mut Vec<u8>, n: i32) -> GResult<()> {
    if n > 0 {
        out.extend(fixed(m, c"CV_ECONOMY_OTHERS", c"VAL", n)?);
    }
    Ok(())
}

#[derive(Default)]
struct Forts {
    paid: i32,
    mothballed: i32,
    foreign: i32,
    delayed: Vec<u8>,
}
impl Forts {
    fn add(&mut self, m: &Memory, p: Province) -> GResult<()> {
        if HAS_FORT.target().call(m, [p.addr()])? as u8 == 0 {
            return Ok(());
        }
        let mut cost = 0i32;
        FORT_COST.target().call(m, [p.addr(), &raw mut cost as usize, 0])?;
        if MOTHBALLED.target().call(m, [p.addr()])? as u8 != 0 {
            if p.owner(m)?.index() != p.controller(m)?.index() {
                self.foreign += 1;
                return Ok(());
            }
            self.mothballed += 1;
            cost /= 2;
            self.paid += 1;
            if cost <= 0 {
                return Ok(());
            }
        } else {
            self.paid += 1;
        }
        self.delayed.extend(Contributor::Province(p).name(m)?);
        self.delayed.extend(b": ");
        self.delayed.extend(decimal(m, cost, 2)?);
        self.delayed.extend(b"\xa4\n");
        Ok(())
    }
    fn tip(&self, m: &Memory, c: Country) -> GResult<Tip> {
        let mut main =
            format_text(m, c"FORT_MAINTENANCE_ECO_IRO", &[(c"PAID", self.paid.to_string().as_bytes()), (c"MOTH", self.mothballed.to_string().as_bytes())])?
                .into_bytes();
        if self.foreign > 0 {
            main.push(b' ');
            main.extend(format_text(m, c"FORT_MAINTENANCE_ECO_IRO_2", &[(c"MOTH", self.foreign.to_string().as_bytes())])?.as_bytes());
        }
        let mut delayed = self.delayed.clone();
        let mods = modifier(m, c, FORT_MODIFIER)?;
        if !mods.is_empty() {
            delayed.push(b'\n');
            delayed.extend(format_text(m, c"LAND_MAINT_IRO", &[(c"TXT", &mods)])?.as_bytes());
        }
        Ok(Tip::new(text(main)?, text(delayed)?))
    }
}

#[derive(Default)]
pub(super) struct Sources {
    pub(super) flat_tax: i32,
    tax: Ranking,
    production: Ranking,
    trade: Ranking,
    gold: Ranking,
    tariffs: Ranking,
    vassals: Ranking,
    spoils: Ranking,
    fees: Flow,
    subsidies: Flow,
    reparations: Flow,
    knowledge: Flow,
    condottieri: Flow,
    loyalists: Ranking,
    officers: Ranking,
    forts: Forts,
}
#[derive(Default)]
struct Flow {
    received: Ranking,
    paid: Ranking,
}

fn monthly(m: &Memory, c: Country, call: &CheckedCall<3>, index: usize) -> GResult<i32> {
    let data = MONTHLY.target().call(m, [c.addr()])?;
    let mut value = 0i32;
    call.target().call(m, [data, &raw mut value as usize, index])?;
    Ok(value)
}
fn tariff(m: &Memory, c: Country, receiving: bool) -> GResult<i32> {
    let mut n = 0i32;
    TARIFF.target().call(m, [c.addr(), &raw mut n as usize, usize::from(receiving)])?;
    Ok(n)
}
fn record_tag(m: &Memory, record: usize, which: &CheckedCall<2>) -> GResult<Tag> {
    let mut value = 0u64;
    which.target().call(m, [record, &raw mut value as usize])?;
    Ok(Tag(value))
}
fn scaled(m: &Memory, n: i32, share: usize) -> GResult<i32> {
    Ok((i64::from(n) * i64::from(m.i32(m.at(share))?) / 1000) as i32)
}

impl Sources {
    pub(super) fn apply_income(&self, income: &mut [i32; 17]) {
        income[0] = self.flat_tax.wrapping_add(self.tax.total);
        income[2] = self.production.total;
        income[4] = self.trade.total;
        income[6] = self.gold.total;
    }
    pub(super) fn tax(&mut self, p: Province, amount: i32) {
        self.tax.add(Contributor::Province(p), amount);
    }
    pub(super) fn trade(&mut self, node: usize, amount: i32) {
        self.trade.add(Contributor::Node(node), amount);
    }
    pub(super) fn spoils(&mut self, m: &Memory, node: usize, tag: usize) -> GResult<()> {
        let entry = NODE_ENTRY.target().call(m, [node, tag])?;
        if entry != 0 {
            let n = number(m, &SPOILS, entry)?;
            if n > 0 {
                self.spoils.add(Contributor::Node(node), n);
            }
        }
        Ok(())
    }
    pub(super) fn production(&mut self, m: &Memory, p: Province, amount: i32, gold: bool) -> GResult<()> {
        let rows = if gold { &mut self.gold } else { &mut self.production };
        rows.add(Contributor::Province(p), amount);
        self.forts.add(m, p)
    }
    fn subject(&mut self, m: &Memory, c: Country) -> GResult<()> {
        let kind = functions::SUBJECT_TYPE.call(m, [c.addr()])?;
        let source = Contributor::Country(c);
        if kind != 0 {
            if PAYS_TARIFFS.target().call(m, [kind])? as u8 != 0 {
                self.tariffs.add(source, tariff(m, c, true)?);
            }
            if number(m, &VASSAL_RATE, kind)? != 0 {
                let mut liberty = 0i32;
                LIBERTY.target().call(m, [c.addr(), &raw mut liberty as usize, 0, 0, 0])?;
                if liberty < m.i32(m.at(subjects::HIGH_LIBERTY_DESIRE))? {
                    self.vassals.add(source, number(m, &VASSAL_TAX, c.addr())?);
                }
            }
        }
        if INTERACTION.target().call(m, [c.addr(), 2])? as u8 != 0 {
            let mut income = 0i32;
            SUBJECT_INCOME.target().call(m, [c.addr(), &raw mut income as usize, 0, 1, 0])?;
            self.loyalists.add(source, scaled(m, income, LOYALIST_SHARE)?);
        }
        if INTERACTION.target().call(m, [c.addr(), 5])? as u8 != 0 {
            let setting = number(m, &ARMY_MAINTENANCE, c.addr())?;
            let mut terms = [0i32; 15];
            ARMY_UPKEEP_TERMS.call(m, [c.addr(), terms.as_mut_ptr() as usize, &raw const setting as usize, 0, 0])?;
            self.officers.add(source, scaled(m, terms.into_iter().fold(0i32, i32::wrapping_add), OFFICER_SHARE)?);
        }
        Ok(())
    }
    pub(super) fn transfers(&mut self, m: &Memory, ctx: &World, c: Country, condottieri: bool, knowledge: bool) -> GResult<()> {
        for tag in crate::direct_subjects(m, c)? {
            self.subject(m, crate::country(m, ctx, tag)?)?;
        }
        let tag = c.tag(m)?;
        let diplomacy = c.diplomacy().addr();
        if knowledge {
            let r = KNOWLEDGE_SHARING.target().call(m, [diplomacy])?;
            if r != 0 {
                let first = record_tag(m, r, &FIRST_COUNTRY)?;
                let giving = first.index() == tag.index();
                let other = if giving { record_tag(m, r, &SECOND_COUNTRY)? } else { first };
                let from = crate::country(m, ctx, other)?;
                if giving && m.u8(r + KNOWLEDGE_DIRECTION)? == 0 {
                    let amount = monthly(m, c, &INCOME, 0x10)?;
                    if amount > 0 {
                        self.knowledge.received.add(Contributor::Country(from), amount);
                    }
                } else if KNOWLEDGE_SHARING.target().call(m, [from.diplomacy().addr()])? != 0 {
                    self.knowledge.paid.add(Contributor::Country(from), monthly(m, c, &EXPENSE, 0x1e)?);
                }
            }
        }
        let active = ACTIVE_COUNTRIES.target().call(m, [ctx.world.addr()])?;
        for at in containers::pointers(m, active, crate::MAX_COUNTRY_TAG_SLOTS)? {
            let Some(other) = Country::from_addr(at) else { continue };
            let peer = other.tag(m)?;
            if !peer.valid() {
                continue;
            }
            let reverse = other.diplomacy().addr();
            let source = Contributor::Country(other);
            let r = SUBSIDIES.target().call(m, [diplomacy, peer.0 as usize])?;
            if r != 0 {
                let amount = number(m, &SUBSIDY_AMOUNT, r)?;
                if amount > 0 {
                    let paying = record_tag(m, r, &FIRST_COUNTRY)?.index() == tag.index();
                    let list = if paying { &mut self.subsidies.paid } else { &mut self.subsidies.received };
                    list.add(source, amount);
                }
            }
            let r = FLEET_BASING.target().call(m, [diplomacy, peer.0 as usize])?;
            if r != 0 && record_tag(m, r, &FIRST_COUNTRY)?.index() == tag.index() {
                self.fees.paid.add(source, number(m, &HARBOR_FEE, at)?);
            }
            let r = FLEET_BASING.target().call(m, [reverse, tag.0 as usize])?;
            if r != 0 && record_tag(m, r, &SECOND_COUNTRY)?.index() == tag.index() && RECEIVES_HARBOR_FEES.target().call(m, [diplomacy, peer.0 as usize])? != 0
            {
                self.fees.received.add(source, number(m, &HARBOR_FEE, c.addr())?);
            }
            for (payer, recipient, paying) in [(c, peer, true), (other, tag, false)] {
                let d = payer.diplomacy().addr();
                let r = WAR_REPARATIONS.target().call(m, [d, recipient.0 as usize])?;
                if r != 0 && record_tag(m, r, &FIRST_COUNTRY)?.index() == payer.tag(m)?.index() {
                    let amount = number(m, &REPARATION_PAYMENT, payer.addr())?;
                    if amount > 0 {
                        let list = if paying { &mut self.reparations.paid } else { &mut self.reparations.received };
                        list.add(Contributor::Reparations(other, number(m, &REPARATION_EXPIRY, r)?), amount);
                    }
                }
                if condottieri {
                    let r = CONDOTTIERI.target().call(m, [d, recipient.0 as usize])?;
                    if r != 0 && record_tag(m, r, &FIRST_COUNTRY)?.index() == payer.tag(m)?.index() {
                        let amount = number(m, &CONDOTTIERI_PAYMENT, r)?;
                        if paying && amount > 0 {
                            self.condottieri.received.add(source, amount);
                        }
                        if !paying {
                            self.condottieri.paid.add(source, amount);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn efficiency(m: &Memory, c: Country, label: &str, index: usize) -> GResult<Tip> {
    let mut description = loc(m, label)?.into_bytes();
    description.push(b'\n');
    if matches!(label, "TRADE_EFFICIENCY" | "PRODUCTION_EFFICIENCY") {
        let mut amount = 0i32;
        description = game_string::written(m, |out| {
            game_string::append_checked(m, out, &description)?;
            if label == "TRADE_EFFICIENCY" {
                TRADE_EFFICIENCY.target().call(m, [c.addr(), &raw mut amount as usize, out])
            } else {
                PRODUCTION_EFFICIENCY.target().call(m, [c.addr(), &raw mut amount as usize, out, 0])
            }
        })?
        .1;
    } else {
        description.extend(modifier(m, c, index)?);
    }
    Ok(Tip::from(text(description)?))
}

fn income_tip(m: &Memory, c: Country, key: &str, s: &Sources) -> GResult<Tip> {
    let mut out = Vec::new();
    let (list, empty) = match key {
        "INCOMETAX" => {
            if s.flat_tax != 0 {
                out.extend(modifier(m, c, budget::TAX_INCOME_MODIFIER)?);
            }
            s.tax.append(m, &mut out)?;
            return Ok(Tip::from(text(out)?));
        }
        "INCOMEPROD" => {
            s.production.entries(m, &mut out)?;
            // The original production loop adds its last sampled province
            // once per omitted row, unlike the other income rows.
            others(m, &mut out, s.production.last.wrapping_mul((s.production.count - 10).max(0)))?;
            return Ok(Tip::from(text(out)?));
        }
        "INCOMETRADE" => (&s.trade, ""),
        "INCOMEGOLD" => (&s.gold, "NO_GOLD_PRODUCING_PROVINCES"),
        "INCOMETARRIFFS" => (&s.tariffs, "SUBJECT_NO_COLONIES"),
        "INCOMEVASSAL" => (&s.vassals, "SUBJECT_NO_VASSALS"),
        "INCOMEHARBORFEES" => (&s.fees.received, "NO_INCOMEHARBORFLEET_D"),
        "WARSUBSIDIES_ECOVIEW" => (&s.subsidies.received, "NO_SUBSIDES"),
        "SPOILS_OF_WAR_ECOVIEW" => {
            s.spoils.entries(m, &mut out)?;
            let mut total = s.spoils.total;
            for (index, label) in [(0x11, c"CV_FROM_BLOCKADING"), (0x12, c"CV_FROM_LOOTING")] {
                let value = monthly(m, c, &INCOME, index)?;
                if value != 0 {
                    total = total.wrapping_add(value);
                    out.extend(fixed(m, label, c"VAL", value)?);
                    if !out.ends_with(b"\n") {
                        out.push(b'\n');
                    }
                }
            }
            others(m, &mut out, s.spoils.other)?;
            return Ok(Tip::from(if total == 0 { loc(m, "NO_SPOILS")? } else { text(out)? }));
        }
        "WAR_REPARATIONS_ECOVIEW" => (&s.reparations.received, "NO_WAR_REPARATIONS"),
        "CONDOTTIERI" => (&s.condottieri.received, "NO_CONDOTTIERI"),
        "KNOWLEDGE_SHARING_ECOVIEW" => (&s.knowledge.received, "NO_KNOWLEDGE_SHARING"),
        _ => return Err(format!("unknown income row {key}").into()),
    };
    let none = if key == "INCOMEVASSAL" { list.count == 0 } else { list.total == 0 };
    if none && !empty.is_empty() {
        return Ok(Tip::from(loc(m, empty)?));
    }
    list.append(m, &mut out)?;
    Ok(Tip::from(text(out)?))
}

fn advisor_tip(m: &Memory, ctx: &World, c: Country) -> GResult<Tip> {
    let mut salaries = Vec::new();
    let tag = c.tag(m)?;
    for index in 0..3 {
        let advisor = m.ptr(c.addr() + advisors::SEATS + index * 8)?;
        if advisors::real(m, advisor)? {
            let mut salary = 0i32;
            ADVISOR_COST.target().call(m, [advisor, &raw mut salary as usize, tag.0 as usize, 0])?;
            salaries.push((advisor, salary));
        }
    }
    salaries.sort_by_key(|&(_, amount)| std::cmp::Reverse(amount));
    let mut main = Vec::new();
    for (advisor, salary) in salaries {
        let skill = m.i32(advisor + advisors::advisor::SKILL)?;
        let name = game_string::read(m, advisor + advisors::advisor::NAME)?;
        main.extend(localized(m, c"ECONOMY_ADVISOR_COST", [(c"SKILL", Integer(skill)), (c"NAME", Text(&name)), (c"COST", Fixed(salary))])?.as_bytes());
        main.push(b'\n');
    }
    if main.is_empty() {
        main.extend(loc(m, "ECONOMY_ADVISOR_NO_COST")?.as_bytes());
    }
    let mut delayed = loc(m, "ECONOMY_ADVISOR_COST_MODIFIER")?.into_bytes();
    delayed.push(b'\n');
    let year = |at| YEAR.target().call(m, [at]).map(|n| n as i32);
    let years = year(ctx.world.date_addr())?.wrapping_sub(year(m.at(START_DATE))?);
    let rate = m.i32(m.at(ADVISOR_INCREASE))?;
    delayed.extend(
        localized(m, c"ECONOMY_ADVISOR_COST_MODIFIER_YEAR", [(c"VAL", Fixed(years.wrapping_mul(rate))), (c"YEARLY", Fixed(rate.wrapping_mul(100)))])?
            .as_bytes(),
    );
    delayed.push(b'\n');
    delayed.extend(modifier(m, c, ADVISOR_MODIFIER)?);
    let culture = modifier(m, c, CULTURE_MODIFIER)?;
    if culture.len() > 2 {
        delayed.extend(loc(m, "ECONOMY_ADVISOR_COST_CULTURE")?.as_bytes());
        delayed.extend(culture);
    }
    Ok(Tip::new(text(main)?, text(delayed)?))
}
fn state_tip(m: &Memory, c: Country) -> GResult<Tip> {
    let mut main = Vec::new();
    let areas = COUNTRY_AREAS.target().call(m, [c.addr()])?;
    for state in containers::pointers(m, areas, crate::MAX_PROVINCES)? {
        let linked = AREA_LINK.target().call(m, [state])?;
        let area = AREA_LINK.target().call(m, [linked])?;
        if IS_STATE.target().call(m, [c.addr(), area])? as u8 == 0 {
            continue;
        }
        let mut cost = 0i32;
        STATE_COST.target().call(m, [c.addr(), &raw mut cost as usize, area, 0])?;
        main.extend(game_string::read(m, AREA_NAME.target().call(m, [area])?)?);
        main.extend(b": \xa7Y");
        main.extend(decimal(m, cost, 2)?);
        main.extend(b"\xa7!\xa4\n");
    }
    let mut delayed = loc(m, "ECONOMY_STATE_MAINTENANCE_DRO")?.into_bytes();
    delayed.push(b'\n');
    Ok(Tip::new(text(main)?, text(delayed)?))
}
fn interest_tip(m: &Memory, c: Country, interest: i32) -> GResult<Tip> {
    let loans = loans::loans_of(m, c)?;
    let mut first = i32::MAX;
    for loan in &loans {
        first = first.min(loan.due(m)?);
    }
    if loans.is_empty() {
        return Ok(Tip::from(loc(m, "ECONOMY_NO_LOANS")?));
    }
    let date = date(m, first)?;
    Ok(Tip::from(localized(m, c"ECONOMY_LOAN_DESC", [(c"AMOUNT", Integer(loans.len() as i32)), (c"INTEREST", Fixed(interest)), (c"DATE", Text(&date))])?))
}
fn heading(m: &Memory, out: &mut Vec<u8>, key: &str) -> GResult<()> {
    if key != "WARSUBSIDIES_ECOVIEW" {
        out.push(b'\n');
    }
    out.extend(b"\xa7Y");
    out.extend(loc(m, key)?.as_bytes());
    out.extend(b"\xa7!\n");
    Ok(())
}
fn section(m: &Memory, out: &mut Vec<u8>, key: &str, list: &Ranking, none: &str) -> GResult<()> {
    heading(m, out, key)?;
    list.append(m, out)?;
    if list.total == 0 {
        out.extend(loc(m, none)?.as_bytes());
        out.push(b'\n');
    }
    Ok(())
}
fn diplomatic_tip(m: &Memory, c: Country, parts: &Components) -> GResult<Tip> {
    let s = &parts.sources;
    let mut out = Vec::new();
    for (index, label) in [(0x22, c"EV_EXP_LOOTING"), (0x21, c"EV_EXP_BLOCKADE")] {
        let amount = monthly(m, c, &EXPENSE, index)?;
        if amount != 0 {
            out.extend(fixed(m, label, c"VAL", amount)?);
            out.push(b'\n');
        }
    }
    section(m, &mut out, "WARSUBSIDIES_ECOVIEW", &s.subsidies.paid, "NO_EXPENSESSUBSIDES_D")?;
    let kind = functions::SUBJECT_TYPE.call(m, [c.addr()])?;
    heading(m, &mut out, "EXPENSEVASSAL")?;
    if kind != 0 && number(m, &VASSAL_RATE, kind)? != 0 {
        out.extend(fixed(m, c"TO_OUR_OVERLORD", c"VALUE", number(m, &VASSAL_TAX, c.addr())?)?);
    } else {
        out.extend(loc(m, "NO_OVERLORD")?.as_bytes());
    }
    out.push(b'\n');
    heading(m, &mut out, "EXPENSETARIFFS")?;
    if kind != 0 && PAYS_TARIFFS.target().call(m, [kind])? as u8 != 0 {
        out.extend(fixed(m, c"TO_OUR_OVERLORD", c"VALUE", tariff(m, c, false)?)?);
    } else {
        out.extend(loc(m, "NO_OVERLORD_T")?.as_bytes());
    }
    out.push(b'\n');
    section(m, &mut out, "WAR_REPARATIONS", &s.reparations.paid, "NO_EXPENSESWARREPARATIONS_D")?;
    section(m, &mut out, "SUPPORT_LOYALISTS", &s.loyalists, "NO_EXPENSE_SUPPORT_LOYALISTS")?;
    section(m, &mut out, "SEND_OFFICERS", &s.officers, "NO_EXPENSE_SEND_OFFICERS")?;
    if parts.knowledge_sharing {
        section(m, &mut out, "KNOWLEDGE_SHARING", &s.knowledge.paid, "NO_KNOWLEDGE_SHARING_FEES")?;
    }
    if parts.condottieri {
        section(m, &mut out, "EXPENSE_CONDOTTIERI", &s.condottieri.paid, "NO_CONDOTTIERI_FEES")?;
    }
    if s.fees.paid.count > 0 {
        section(m, &mut out, "EXPENSEHARBORFEES", &s.fees.paid, "NO_EXPENSESFLEET_D")?;
    }
    Ok(Tip::from(text(out)?))
}

pub(super) fn amount(
    m: &Memory,
    ctx: &World,
    c: Country,
    (key, raw): (&str, i32),
    income: bool,
    parts: &Components,
    settings: EconomySliders,
) -> GResult<Amount> {
    let (kind, tooltip) = if income {
        (Total::Income, income_tip(m, c, key, &parts.sources)?)
    } else {
        match key {
            "EXPENSECOURT" => (Total::RowExpense, advisor_tip(m, ctx, c)?),
            "EXPENSE_STATE_MAINTENANCE" => (Total::RowExpense, state_tip(m, c)?),
            "EXPENSEINTEREST" => (Total::RowExpense, interest_tip(m, c, raw)?),
            "EXPENSEDIPLOMATIC" => (Total::RowExpense, diplomatic_tip(m, c, parts)?),
            "EXPENSEFORTM" => (Total::RowExpense, parts.sources.forts.tip(m, c)?),
            _ => (Total::Expenses, maintenance::tip(m, ctx, c, key, raw, settings)?),
        }
    };
    let rate = match key {
        "INCOMETAX" => Some(("CV_INCOME_TAXCHANGE", parts.income[1], TAX_CHANGE)),
        "INCOMEPROD" => Some(("PRODUCTION_EFFICIENCY", parts.income[3], 0)),
        "INCOMETRADE" => Some(("TRADE_EFFICIENCY", parts.income[5], 0)),
        "INCOMETARRIFFS" => Some(("TARRIFFS_EFFICIENCY", parts.income[8], budget::GLOBAL_TARIFFS_MODIFIER)),
        "INCOMEVASSAL" => Some(("INCOMEVASSALTAXEFF", parts.vassal_rate, budget::VASSAL_INCOME_MODIFIER)),
        _ => None,
    };
    let (secondary, secondary_tooltip) = if let Some((label, percent, index)) = rate {
        (text([b"(".as_slice(), &decimal(m, percent, 1)?, b"%)"].concat())?, efficiency(m, c, label, index)?)
    } else {
        (GameText::empty(), Tip::default())
    };
    let slider_tip = match kind {
        Total::Expenses if key == "COLONIESMAINTENANCE" => Tip::from(tooltip.main.clone()),
        Total::Expenses => tooltip.clone(),
        _ => Tip::default(),
    };
    Ok(Amount { secondary, name: loc(m, key)?, value: budget::total_text(kind, raw)?, slider_tip, tooltip, secondary_tooltip })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_equal_amounts_and_accumulate_only_displaced_rows() {
        let mut ranking = Ranking::default();
        for index in 0..12 {
            ranking.add(Contributor::Node(index), 10);
        }
        ranking.add(Contributor::Node(12), 20);
        assert_eq!(ranking.total, 140);
        assert_eq!(ranking.other, 30);
        assert_eq!(ranking.shown.len(), 10);
        assert!(matches!(ranking.shown[0], (Contributor::Node(12), 20)));
        assert!(matches!(ranking.shown[9], (Contributor::Node(8), 10)));
    }
}
