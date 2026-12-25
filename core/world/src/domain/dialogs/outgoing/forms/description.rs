//! Localisation values taken from the selected action and its current candidate.
use super::*;
use std::ffi::CStr;
const MONTHS: usize = 0x233fba8;
const GAIN: usize = 0x233fba0;
const LOSE: usize = 0x233fba4;
pub(super) const NAVY: usize = 0x78;
static MONTHLY: CheckedCall<2> = CheckedCall::direct(0x5a235e, "e8 cd fd ff ff", "monthly condottieri payment");
static UPFRONT: CheckedCall<2> = CheckedCall::direct(0x1289de4, "e8 67 85 31 ff", "advance condottieri payment");
static COMPOSITION: CheckedCall<2> = CheckedCall::direct(0x13a6cd5, "e8 e6 5a 56 ff", "fleet composition");
static MAP_COST: CheckedCall<3> = CheckedCall::direct(0x13a827d, "e8 8e 23 14 ff", "map theft cost");
static COLORED: CheckedCall<4> = CheckedCall::direct(0x13a8230, "e8 cb 4f 11 00", "map prestige change");
static ADJECTIVE: CheckedCall<1> = CheckedCall::direct(0x13a8303, "e8 f8 12 ee fe", "country adjective");

pub(super) fn points() -> Vec<Point> {
    vec![
        MONTHLY.point(),
        UPFRONT.point(),
        COMPOSITION.point(),
        MAP_COST.point(),
        COLORED.point(),
        ADJECTIVE.point(),
        Point::keep(0x1289f12, "8b 05 90 5c 0b 01", "advance payment months").uses(&[MONTHS]),
        Point::keep(0x13a6ccb, "ff 52 78", "fleet for composition").uses(&[NAVY]),
        Point::keep(0x13a8239, "69 0d 5d 79 f9 00 e8 03 00 00", "prestige gained").uses(&[GAIN]),
        Point::keep(0x13a820c, "69 0d 8e 79 f9 00 e8 03 00 00", "prestige lost").uses(&[LOSE]),
    ]
}
fn local(m: &Memory, key: &CStr, values: &[(&CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}
fn name(m: &Memory, tag: Tag) -> GResult<Vec<u8>> {
    Ok(game_string::read(m, functions::COUNTRY_NAME.call(m, [std::ptr::from_ref(&tag.0) as usize, 0, 0, 0])?)?)
}
fn fixed(m: &Memory, call: &CheckedCall<2>, object: usize) -> GResult<i32> {
    let mut value = 0i32;
    call.target().call(m, [object, std::ptr::from_mut(&mut value) as usize])?;
    Ok(value)
}
fn colored(m: &Memory, value: i32, places: usize, signed: bool) -> GResult<GameText> {
    text(game_string::written(m, |out| COLORED.target().call(m, [out, std::ptr::from_ref(&value) as usize, places, usize::from(signed)]))?.1)
}
pub(super) fn offer(m: &Memory, ctx: &Ctx, recipient: Country, a: DiplomaticAction, p: &mut Parameters, value: i32) -> GResult<GameText> {
    let Some(selected) = p.displayed.selected else { return Ok(GameText::empty()) };
    let Some(row) = p.rows.iter().find(|r| r.selection == selected) else { return Ok(GameText::empty()) };
    let target = a.to(m)?;
    let recipient_name = name(m, target)?;
    let to = (c"RECIPIENT", recipient_name.as_slice());
    match selected {
        Selection::Province { province, claimant } => {
            let Some(province) = crate::province_array(m, ctx.world)?.get(province.get() as usize) else { return Ok(GameText::empty()) };
            let label = province_name(m, province)?;
            let prov = (c"PROV", label.as_bytes());
            match p.displayed.form {
                Form::Province => local(m, c"SELLPROV_OFFDESC", &[to, prov, (c"PRICE", p.amount.as_bytes())]),
                Form::Charter => {
                    let base = BASE_PRICE.target().call(m, [ctx.country.addr(), 0])? as i32;
                    local(m, c"CHARTERCOMPANY_OFFDESC", &[to, prov, (c"BASE", number(m, base)?.as_bytes()), (c"GAIN", number(m, value)?.as_bytes())])
                }
                Form::Unlawful => local(m, c"DEMANDUNLAWFULTERRITORY_DERIVEDDESC", &[prov]),
                Form::Threat => local(m, c"THREATENWAR_DESC", &[prov, (c"THEM", &recipient_name)]),
                Form::Core => {
                    let cost = number(m, fixed(m, &COST, province.addr())? / 1000)?;
                    let favors = (c"FAVOURS", cost.as_bytes());
                    if let Some(tag) = claimant.filter(|&t| t != ctx.player.0) {
                        local(m, c"RETURN_CORE_COUNTRY_OFFDESC", &[to, prov, favors, (c"TAG", &name(m, Tag(tag))?)])
                    } else {
                        local(m, c"RETURN_CORE_OFFDESC", &[to, prov, favors])
                    }
                }
                _ => Ok(GameText::empty()),
            }
        }
        Selection::Unit(_) if p.displayed.form == Form::Ships => {
            let unit = m.ptr(a.addr() + EXTRA)?;
            let navy = m.call(m.vslot(unit, NAVY)?, &[unit])?;
            let composition = game_string::written(m, |out| COMPOSITION.target().call(m, [navy, out]))?.1;
            local(m, c"SELLSHIPS_OFFDESC", &[to, (c"FLEETNAME", row.name.as_bytes()), (c"COMPOSITION", &composition), (c"PRICE", p.amount.as_bytes())])
        }
        Selection::Unit(_) => {
            let monthly = fixed(m, &MONTHLY, a.addr())?;
            let upfront = fixed(m, &UPFRONT, a.addr())?;
            p.monthly = decimal(m, monthly, 2)?;
            local(
                m,
                c"OFFERCONDOTTIERI_OFFDESC",
                &[
                    to,
                    (c"ARMY", row.name.as_bytes()),
                    (c"PRICE", p.monthly.as_bytes()),
                    (c"MONTHS", number(m, m.i32(m.at(MONTHS))?)?.as_bytes()),
                    (c"UPFRONT_PRICE", decimal(m, upfront, 2)?.as_bytes()),
                ],
            )
        }
        Selection::Region(id) => {
            let count = UNKNOWN.target().call(m, [target.0 as usize, ctx.player.0 as usize, id as usize])? as i32;
            let count = number(m, count)?;
            let region = (c"REGION", row.name.as_bytes());
            let provinces = (c"NUM_PROVS", count.as_bytes());
            if p.displayed.form == Form::Share {
                let prestige = |at| colored(m, m.i32(m.at(at))?.saturating_mul(1000), 1, true);
                local(m, c"SHAREMAP_OFFDESC", &[region, provinces, (c"LOSE", prestige(LOSE)?.as_bytes()), (c"GAIN", prestige(GAIN)?.as_bytes())])
            } else {
                let mut cost = 0i32;
                MAP_COST.target().call(m, [a.addr(), std::ptr::from_mut(&mut cost) as usize, 0])?;
                let adjective = game_string::read(m, ADJECTIVE.target().call(m, [recipient.addr() + Country::TAG])?)?;
                local(
                    m,
                    c"STEALMAP_OFFDESC",
                    &[region, provinces, (c"ACTOR", &name(m, ctx.player)?), (c"RECIPIENT_ADJ", &adjective), (c"COST", colored(m, cost, 2, false)?.as_bytes())],
                )
            }
        }
    }
}
