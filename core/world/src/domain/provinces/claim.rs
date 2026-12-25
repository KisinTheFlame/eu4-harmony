use super::*;
use crate::{
    commands,
    domain::{
        foreign::diplomacy::{Panel, COMMAND_DESTROY},
        CheckedCall,
    },
    Country,
};
use eu4_harmony_core_native::objects::{campaign::functions::SUBJECT_TYPE, CountryRelation, DiplomaticAction};

const CLAIM: usize = 0x1c7dfd8;
const SUBJECT_CLAIMS: usize = 0x15d;
static DIRECT: CheckedCall<2> = CheckedCall::direct(0x1361249, "e8 f2 8d 05 ff", "Use direct spy network");
static RESOLVE: CheckedCall<3> = CheckedCall::direct(0x136127e, "e8 1d 8d 05 ff", "Effective spy network target");
static COST: CheckedCall<3> = CheckedCall::direct(0x13612ca, "e8 41 93 18 ff", "Fabricate claim cost");
static ALLOWED: CheckedCall<3> = CheckedCall::direct(0x1361333, "e8 18 4f 21 ff", "Claim requirements");
static MAKE: CheckedCall<2> = CheckedCall::direct(0x10cb999, "e8 92 df 41 ff", "Copy diplomatic proposal into command");
static YEARS: CheckedCall<1> = CheckedCall::direct(0x1366ca8, "e8 33 27 09 ff", "Claim duration");
pub(super) static ADJECTIVE: CheckedCall<1> = CheckedCall::direct(0x1366fb6, "e8 45 26 f2 fe", "Country adjective");
static CLAIMABLE: CheckedCall<4> = CheckedCall::direct(0x1366ce7, "e8 b4 bb 6b ff", "Claim eligibility");
pub(super) fn points() -> Vec<Point> {
    vec![
        DIRECT.point(),
        RESOLVE.point(),
        COST.point(),
        ALLOWED.point(),
        MAKE.point(),
        YEARS.point(),
        ADJECTIVE.point(),
        CLAIMABLE.point(),

        Point::keep(0x13611eb, "48 8d 05 e6 cd 91 00", "Claim class").uses(&[CLAIM]),
        Point::keep(
            0x13611b3,
            "c7 44 24 28 65 01 00 00 48 89 7c 24 30 48 89 7c 24 38 48 89 4c 24 40 89 44 24 48 89 44 24 4c c7 44 24 50 ff ff ff ff 33 c0 89 44 24 54 66 c7 44 24 58 01 00 89 44 24 5c",
            "Claim participants and dates",
        ).uses(&[
            0x20 + DiplomaticAction::FROM,
            0x20 + DiplomaticAction::ACTOR,
            0x20 + DiplomaticAction::TO,
            0x20 + DiplomaticAction::MADE,
            0x20 + DiplomaticAction::SENT,
            0x20 + DiplomaticAction::PLAN,
            0x20 + DiplomaticAction::STATE,
            0x20 + DiplomaticAction::OFFER,
            0x20 + DiplomaticAction::ID,
        ]),
        Point::keep(0x136129e, "0f bf 4c c8 18", "Spy network strength").uses(&[CountryRelation::NETWORK]),
        Point::keep(0x1366d4a, "80 b8 5d 01 00 00 00", "Claims for subjects").uses(&[SUBJECT_CLAIMS]),
    ]
}
fn written(m: &Memory, proposal: DiplomaticAction) -> GResult<String> {
    let mut command = 0usize;
    MAKE.target().call(m, [proposal.addr(), &raw mut command as usize])?;
    if command == 0 {
        return Err("missing diplomatic command".to_string().into());
    }
    let result = commands::text(m, command);
    COMMAND_DESTROY.call(m, [command, 1])?;
    result
}
pub(super) fn cancel(m: &Memory, ctx: &Ctx, page: &mut Page, integrating: bool, tip: Tip) -> GResult<()> {
    let (token, title, desc) =
        if integrating { (0x2a9c, c"CANCEL_INTEGRATETITLE", c"CANCEL_INTEGRATENEWDESC") } else { (0x293f, c"CANCEL_ANNEXTITLE", c"CANCEL_ANNEXNEWDESC") };
    let panel = Panel::list(m, ctx, page.owner)?;
    for &proposal in &panel.actions {
        if proposal.kind_token(m)? == token && !proposal.offer(m)? {
            proposal.set_made(m, ctx.date)?;
            let title = text(game_string::localized(m, title.as_ptr() as usize)?)?;
            let body = text(game_string::localized(m, desc.as_ptr() as usize)?)?;
            let command = written(m, proposal)?;
            return page.offer(Action::StopIntegration(integrating), tip, Some(command), Some(ConfirmPrompt { title, body }));
        }
    }
    page.offer(Action::StopIntegration(integrating), tip, None, None)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, owner: Country, page: &mut Page) -> GResult<()> {
    let actor = ctx.country.addr();
    let overlord = owner.overlord(m)?;
    let mut target = page.owner;
    if overlord.valid() && DIRECT.target().call(m, [actor, owner.addr()])? as u8 == 0 {
        let mut resolved = 0u64;
        RESOLVE.target().call(m, [crate::country(m, ctx, overlord)?.addr(), &raw mut resolved as usize, actor])?;
        target = Tag(resolved);
    }
    let Some(relation) = ctx.country.relations().get(m, target.index() as usize, 32768)? else { return Ok(()) };
    let network = i32::from(m.u16(relation.addr() + CountryRelation::NETWORK)? as i16) / 100;
    // The two dates, plan, response, offer and ID use the game's stack layout.
    // The province pointer belongs only to this call.
    let date = ctx.date as u32 as u64;
    let mut data = [
        m.at(CLAIM) as u64,
        u64::from(DiplomaticAction::TYPE_ACTION),
        page.actor.0,
        page.actor.0,
        page.owner.0,
        date | date << 32,
        u64::from(u32::MAX),
        1,
        p.addr() as u64,
    ];
    let at = data.as_mut_ptr() as usize;
    let mut cost = 0i32;
    COST.target().call(m, [at, &raw mut cost as usize, 0])?;
    let price = (cost + if cost < 0 { -500 } else { 500 }) / 1000;
    let (allowed, why) = game_string::written(m, |out| ALLOWED.target().call(m, [at, out, 0]))?;
    if allowed as u8 == 0 || network < price || page.claims.contains(&page.actor) {
        return page.choice_pair(Action::Claim, [], why, None);
    }
    let proposal = DiplomaticAction::from_addr(at).unwrap();
    let command = written(m, proposal)?;
    let title = game_string::localized(m, c"CONFIRMFABRICATECLAIM".as_ptr() as usize)?;
    let mut body = game_string::localized_with(m, c"CONFIRMFABRICATECLAIMDESC".as_ptr() as usize, &[(c"PROV", details::province_name(page))])?;
    body.push(b'\n');
    let years = YEARS.target().call(m, [actor])? as i32;
    let adjective = game_string::read(m, ADJECTIVE.target().call(m, [&raw const page.owner.0 as usize])?)?;
    let mut subject = Vec::new();
    if CLAIMABLE.target().call(m, [p.addr(), page.actor.0 as usize, 0, 0])? as u8 == 0
        && crate::modifiers::value(m, crate::modifiers::values(m, actor)?, 0xed)? != 0
    {
        for tag in ctx.country.subjects().read(m, 32768)? {
            let kind = SUBJECT_TYPE.call(m, [crate::country(m, ctx, tag)?.addr()])?;
            if kind != 0 && m.u8(kind + SUBJECT_CLAIMS)? != 0 && CLAIMABLE.target().call(m, [p.addr(), tag.0 as usize, 0, 1])? as u8 != 0 {
                subject = details::country_name(m, tag)?;
                subject.extend(b" @");
                subject.extend(tag.letters());
                break;
            }
        }
    }
    let key = if subject.is_empty() { c"FABRICATE_CLAIM_SELECT_DESC" } else { c"FABRICATE_CLAIM_FOR_VASSAL_SELECT_DESC" };
    body.extend(game_string::localized_with(
        m,
        key.as_ptr() as usize,
        &[
            (c"PROV", details::province_name(page)),
            (c"ADJ", &adjective),
            (c"COST", price.to_string().as_bytes()),
            (c"YEARS", years.to_string().as_bytes()),
            (c"SUBJECT", &subject),
        ],
    )?);
    let (_, reason) = game_string::written(m, |out| COST.target().call(m, [at, &raw mut cost as usize, out]))?;
    body.extend(reason);
    page.offer(Action::Claim, Tip::new(GameText::empty(), text(why)?), Some(command), Some(ConfirmPrompt { title: text(title)?, body: text(body)? }))
}
