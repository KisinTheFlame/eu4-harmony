//! Additional breakdowns supplied by the unit tooltip provider.
use super::*;
use eu4_harmony_core_native::objects::ModifierSet;
const BASE: usize = 0x233f010;
static GROWTH: CheckedCall<3> = CheckedCall::direct(0x146b449, "e8 a2 45 49 ff", "Monthly company manpower");
static COMPANY_NAME: CheckedCall<2> = CheckedCall::direct(0x146b4f7, "e8 b4 47 49 ff", "Company name");
static COMPANY_TIP: CheckedCall<10> = CheckedCall::direct(0x146b514, "e8 57 26 00 00", "Company manpower breakdown");
static REGIMENTS: CheckedCall<3> = CheckedCall::direct(0x146b58c, "e8 6f 4b 49 ff", "Company composition");
static MULTIPLY: CheckedCall<3> = CheckedCall::direct(0x146b5b8, "e8 b3 4a c6 fe", "Base manpower by size");
static SIZE_TIP: CheckedCall<6> = CheckedCall::direct(0x146b5f3, "e8 08 27 00 00", "Base company manpower");
static CHANGE: CheckedCall<6> = CheckedCall::direct(0x146b69a, "e8 21 f2 aa ff", "Company manpower modifiers");
static POSITION: CheckedCall<2> = CheckedCall::direct(0x146bf43, "e8 a8 19 8e ff", "Fleet positioning penalty");
static REPAIR_SPEED: CheckedCall<3> = CheckedCall::direct(0x146bfe3, "e8 c8 e1 49 ff", "Repair speed in port");
static PERCENT: CheckedCall<4> = CheckedCall::direct(0x146c00c, "e8 0f 06 05 00", "Repair percentage");
static NEW_SET: CheckedCall<1> = CheckedCall::direct(0x146cd0b, "e8 10 94 47 ff", "Start drill modifier set");
static END_SET: CheckedCall<1> = CheckedCall::direct(0x146cdeb, "e8 80 75 c2 fe", "Release drill modifier set");
static DRILL_SET: CheckedCall<2> = CheckedCall::direct(0x146cd1c, "e8 4f fd 8d ff", "Collect unit drill modifiers");
pub(super) fn points() -> Vec<Point> {
    vec![
        GROWTH.point(),
        COMPANY_NAME.point(),
        COMPANY_TIP.point(),
        REGIMENTS.point(),
        MULTIPLY.point(),
        SIZE_TIP.point(),
        CHANGE.point(),
        POSITION.point(),
        REPAIR_SPEED.point(),
        PERCENT.point(),
        NEW_SET.point(),
        END_SET.point(),
        DRILL_SET.point(),
        Point::keep(0x146b430, "8b 43 5c 39 43 58", "Company manpower and capacity").uses(&[0x58, 0x5c]),
        Point::keep(0x146b47c, "4c 8b 92 e8 00 00 00", "Company manpower change").uses(&[0xe8]),
        Point::keep(0x146b591, "8b 48 0c", "Total company regiments").uses(&[0xc]),
        Point::keep(0x146b5b1, "48 8d 0d 58 3a ed 00", "Base manpower per regiment").uses(&[BASE]),
        Point::keep(0x146b648, "bb a1 00 00 00", "Company manpower modifier").uses(&[0xa1]),
        Point::keep(0x146bfbf, "f6 82 28 02 00 00 40", "Fleet in port").uses(&[0x228]),
        Point::keep(0x146cd21, "83 bd 14 03 00 00 00", "Unit drill modifier count"),
        Point::keep(0x146cd70, "ff 50 58", "Format unit drill modifiers").uses(&[0x58]),
    ]
}

pub(super) fn company(m: &Memory, c: Country, u: Unit, company: usize, current: &GameText) -> GResult<Tip> {
    let manpower = m.i32(company + 0x58)?;
    let mut growth = 0i32;
    if manpower < m.i32(company + 0x5c)? {
        GROWTH.target().call(m, [company, &raw mut growth as usize, 0])?;
    }
    let mut change = 0i32;
    let mut zero = 0i32;
    m.call(m.vslot(u.addr(), 0xe8)?, &[u.addr(), &raw mut change as usize, &raw const manpower as usize, &raw mut zero as usize, 0, 0])?;
    let growth = personnel(m, growth)?;
    let change = personnel(m, change)?;
    let (_, mut main) = game_string::written(m, |out| {
        game_string::written(m, |name| {
            COMPANY_NAME.target().call(m, [company, name])?;
            game_string::with_string(m, current.as_bytes(), |now| {
                game_string::with_string(m, change.as_bytes(), |delta| {
                    game_string::with_string(m, growth.as_bytes(), |gain| COMPANY_TIP.target().call(m, [out, 0, 0, name, 0, now, 0, delta, 0, gain]))
                })
            })
        })
    })?;
    let mut composition = [0i32; 5];
    REGIMENTS.target().call(m, [company, composition.as_mut_ptr() as usize, c.addr()])?;
    let count = composition[3];
    let scale = count * 1000;
    let mut base = 0i32;
    MULTIPLY.target().call(m, [m.at(BASE), &raw mut base as usize, &raw const scale as usize])?;
    let amount = personnel(m, base)?;
    main.push(b'\n');
    main.extend(
        game_string::written(m, |out| {
            game_string::with_string(m, amount.as_bytes(), |value| SIZE_TIP.target().call(m, [out, 0, 0, &raw const count as usize, 0, value]))
        })?
        .1,
    );
    let values = crate::modifiers::values(m, c.addr())?;
    let scale = 1000i32;
    let (_, lines) = game_string::written(m, |out| crate::economy::FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, 0xa1, &raw const scale as usize, 0, 0]))?;
    if !lines.is_empty() {
        let delta = crate::modifiers::value(m, values, 0xa1)?;
        main.extend(
            game_string::written(m, |out| {
                game_string::with_string(m, &lines, |s| {
                    CHANGE.target().call(m, [out, c"MERC_COMP_MANPOWER_CHANGE".as_ptr() as usize, 0, &raw const delta as usize, 0, s])
                })
            })?
            .1,
        );
    }
    Ok(Tip::new(text(main)?, text(loc(m, c"MERCENARY_COMPANY_MANPOWER_DELAYED")?)?))
}
pub(super) fn fleet(m: &Memory, u: Unit, mut summary: Vec<u8>) -> GResult<Tip> {
    let at = u.addr();
    if u.aboard().count(m)? > 0 {
        let embarked = ABOARD.target().call(m, [at + Unit::ABOARD, 0x2d2d2d])? as i32;
        summary.extend(format!(" - #{embarked}").as_bytes());
    }
    summary.push(b'\n');
    let mut penalty = 0i32;
    POSITION.target().call(m, [at, &raw mut penalty as usize])?;
    let value = fixed(m, (100000 - penalty).max(1000), 0)?;
    summary.extend(localized(m, c"POS_CAP_TT", [(c"VAL", Text(value.as_bytes()))])?.as_bytes());
    let mut delayed = vec![];
    if let Some(p) = u.location(m)? {
        if let Some(geometry) = p.geometry(m)? {
            if geometry.terrain(m)? & 0x40 != 0 {
                let mut rate = 0i32;
                REPAIR_SPEED.target().call(m, [at, &raw mut rate as usize, p.addr()])?;
                delayed = loc(m, c"REPAIR_SPEED")?;
                delayed.extend(b": ");
                delayed.extend(game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const rate as usize, 2, 1]))?.1);
            }
        }
    }
    Ok(Tip::new(text(summary)?, text(delayed)?))
}
pub(super) fn unit_effects(m: &Memory, u: Unit) -> GResult<Vec<u8>> {
    let mut set = [0u64; ModifierSet::BASE_SIZE / 8];
    let ptr = set.as_mut_ptr() as usize;
    NEW_SET.target().call(m, [ptr])?;
    let result = (|| -> GResult<Vec<u8>> {
        DRILL_SET.target().call(m, [u.addr(), ptr])?;
        if m.i32(ptr + ModifierSet::COUNT)? == 0 {
            return Ok(vec![]);
        }
        let scale = 1000i32;
        Ok(game_string::written(m, |out| m.call(m.vslot(ptr, 0x58)?, &[ptr, out, 0, 2, 0, 0x2d2d2d, 0, &raw const scale as usize]))?.1)
    })();
    END_SET.target().call(m, [ptr])?;
    result
}
