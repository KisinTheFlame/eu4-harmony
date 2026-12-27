use super::{expansion::PROVOKE_DLC, localized, text, Command, GameText, Tip};
use crate::{
    commands::{write, Block},
    domain::{CheckedCall, ConfirmPrompt, ProvinceId},
    economy::STATIC_MODIFIER_DESCRIBE_SLOT,
    Country, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{
    campaign::functions::{COUNTRY_NAME, STATIC_MODIFIERS},
    Religion, ReligionState, ReligionStates, RouteOptions, World,
};
use eu4_harmony_core_native::points::{GameFunction, Point};

/// The religion view supplies 1 and a string for the reasons. The command
/// check passes no string.
pub const MAY_CLAIM: GameFunction<3> = GameFunction::at(0x300b40);
/// What claiming it costs, a define in whole ducats, i32.
pub const COST: usize = 0x233e274;
static HAS_EMPEROR: CheckedCall<1> = CheckedCall::direct(0xff11f0, "e8 7b ea 0d ff", "Emperor defender rules");
const TIER: GameFunction<1> = GameFunction::at(0x5c1d00);
const TIER_DESCRIPTION: GameFunction<3> = GameFunction::at(0x5c0c70);
const TIER_FRAME: usize = 0x28;
const TIER_MODIFIER: usize = 0x30;
const SHARED_MODIFIER: usize = 0x1a8;
const DEFENDER_MODIFIER: usize = 0x630;
static IS_EMPTY: CheckedCall<1> = CheckedCall::direct(0xff1276, "e8 b5 68 27 ff", "Check shared defender modifier");
const CLAIM_COST: GameFunction<2> = GameFunction::at(0x301660);
const CLAIM_DESCRIPTION: GameFunction<4> = GameFunction::at(0xffa6c0);
const CLAIM_MONTHS: usize = 0x233e27c;

pub fn points() -> Vec<Point> {
    vec![
        HAS_EMPEROR.point(),
        Point::keep(0xff11e9, "48 8d 0d 54 ed 34 01", "Emperor DLC in the religion view").uses(&[PROVOKE_DLC]),
        Point::keep(TIER, "40 53 48 83 ec 20 48 8b 01 48 8b d9 ff 50 40", "Find the defender tier by number of countries"),
        Point::keep(TIER_DESCRIPTION, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54", "Defender tier tooltip"),
        Point::keep(0xfeb6a2, "8b 58 28", "Defender tier icon frame").uses(&[TIER_FRAME]),
        Point::keep(0xff1211, "48 8d 4b 30 48 8b 11", "Defender tier modifier").uses(&[TIER_MODIFIER]),
        Point::keep(0xff126f, "48 8d 8b a8 01 00 00", "Shared defender modifier").uses(&[SHARED_MODIFIER]),
        Point::keep(0xff0f04, "48 8d 88 30 06 00 00", "Defender modifier without Emperor").uses(&[DEFENDER_MODIFIER]),
        IS_EMPTY.point(),
        Point::keep(CLAIM_COST, "69 05 0a cc 03 02 e8 03 00 00 89 02 48 8b c2 c3", "Defender claim cost in thousandths").uses(&[COST]),
        Point::keep(CLAIM_DESCRIPTION, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 57", "Format the defender claim cost and months"),
        Point::keep(0xffa743, "8b 05 33 3b 34 01", "Defender claim months").uses(&[CLAIM_MONTHS]),
        Point::keep(MAY_CLAIM, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 88 54 24 10 55 41 54 41 55 41 56 41 57", "may claim defender of the faith"),
        // The check: the cost in thousandths against the treasury.
        Point::keep(0x300e73usize, "69 1d f7 d3 03 02 e8 03 00 00 41 39 9f b0 0b 00 00", "defender of the faith cost").uses(&[COST, Country::TREASURY]),
        // The check: the country's religion, its record among the world's,
        // and whether the record's defender is valid.
        Point::keep(
            0x3012c1usize,
            "49 8b 9f 30 0f 00 00 45 32 f6 48 8b 03 48 8b cb ff 50 40 84 c0 74 23 48 8b 05 99 eb 03 02 48 8b 88 a8 25 00 00 8b 43 70 ff c8 48 98 48 8d 1c 80 48 c1 e3 04 48 03 59 30 eb 07 48 8b 1d be 7a 15 02 80 7b 3b 00",
            "religion's defender",
        )
        .uses(&[Country::STATE_RELIGION, World::RELIGION_STATES, Religion::INDEX, ReligionStates::DATA, ReligionState::DEFENDER + 7]),
        // The claimdefender command's check asks it with no text.
        Point::keep(0xaacbf0usize, "48 8b 41 50 45 33 c0 48 c1 e8 20", "claimdefender command check"),
    ]
}

/// The country that defends the player's religion; none while none does,
/// or the player's religion is none.
pub fn defender_of(m: &Memory, ctx: &Ctx) -> GResult<Option<Tag>> {
    let Some(faith) = ctx.country.state_religion(m)? else {
        return Ok(None);
    };
    let index = faith.index(m)?;
    if index <= 0 {
        return Ok(None);
    }
    let Some(religion_states) = ctx.world.religion_states(m)? else {
        return Ok(None);
    };
    let Some(state) = religion_states.get(m, index as usize - 1)? else {
        return Ok(None);
    };
    let tag = state.defender(m)?;
    Ok(tag.valid().then_some(tag))
}

/// The command claiming it: the country alone.
pub fn command(player: Tag) -> String {
    write("claimdefender", Block::new().tag("country", player.letters()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    pub frame: i32,
    pub description: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defender {
    pub holder: Option<Tag>,
    pub capital: Option<ProvinceId>,
    pub tier: Option<Tier>,
    pub claim: Tip,
    pub confirmation: Option<Box<Claim>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub order: Command,
    pub prompt: ConfirmPrompt,
}

impl Defender {
    pub(super) fn bytes(&self) -> usize {
        self.claim.bytes()
            + self.tier.as_ref().map_or(0, |tier| tier.description.bytes())
            + self.confirmation.as_deref().map_or(0, |c| size_of::<Claim>() + c.order.bytes() + c.prompt.bytes())
    }
}

pub(super) fn capital(m: &Memory, ctx: &Ctx, tag: Option<Tag>) -> GResult<Option<ProvinceId>> {
    let Some(tag) = tag.filter(|t| t.normal()) else { return Ok(None) };
    let Some(province) = crate::country(m, ctx, tag)?.capital(m)? else { return Ok(None) };
    Ok(ProvinceId::new(province.id(m)? as u32))
}

fn claim_description(m: &Memory, country: Country) -> GResult<Vec<u8>> {
    let mut value = 0i32;
    CLAIM_COST.call(m, [country.addr(), &raw mut value as usize])?;
    // The specialized formatter reads MONTHS directly from the define.
    Ok(game_string::written(m, |out| CLAIM_DESCRIPTION.call(m, [out, 0, 0, &raw const value as usize]))?.1)
}

fn benefits(m: &Memory, tier: Option<usize>) -> GResult<Vec<u8>> {
    let at = match tier {
        Some(0) => return Ok(Vec::new()),
        Some(tier) => tier + TIER_MODIFIER,
        None => m.ptr(STATIC_MODIFIERS.call(m, [])? + DEFENDER_MODIFIER)?,
    };
    let mut lines = crate::domain::dialogs::hover::topbar::describe(m, at, Tag(RouteOptions::NO_TAG))?;
    if let Some(tier) = tier {
        let shared = tier + SHARED_MODIFIER;
        if IS_EMPTY.target().call(m, [shared])? as u8 == 0 {
            let method = m.vslot(shared, STATIC_MODIFIER_DESCRIBE_SLOT)?;
            let (_, effect) = game_string::written(m, |out| m.call(method, &[shared, out, 0, 1, 0, RouteOptions::NO_TAG as usize, 0]))?;
            lines.extend_from_slice(b"\n\n");
            lines.extend(game_string::localized_with(m, c"DEFENDER_OF_FAITH_SHARED_EFFECT".as_ptr() as usize, &[(c"EFFECT", &effect)])?);
        }
    }
    Ok(lines)
}

fn shield_reasons(why: &[u8], tenure: &[u8]) -> Vec<u8> {
    [b"\xa7R".as_slice(), why, b"\xa7!\n", tenure].concat()
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, religion: Religion, name: &GameText) -> GResult<Defender> {
    let holder = defender_of(m, ctx)?;
    let emperor = HAS_EMPEROR.target().call(m, [m.at(PROVOKE_DLC)])? as u8 != 0;
    let level = emperor.then(|| TIER.call(m, [religion.addr()])).transpose()?;
    let tier = match level {
        None => None,
        Some(0) => Some(Tier { frame: 0, description: Tip::from(GameText::empty()) }),
        Some(at) => Some(Tier {
            frame: m.i32(at + TIER_FRAME)?,
            description: Tip::from(text(game_string::written(m, |out| TIER_DESCRIPTION.call(m, [at, out, ctx.player.0 as usize]))?.1)?),
        }),
    };
    let (can, why) = game_string::written(m, |out| MAY_CLAIM.call(m, [ctx.country.addr(), 1, out]))?;
    let can = can as u8 != 0;
    let cost = if can { claim_description(m, ctx.country)? } else { Vec::new() };
    let confirmation = if can {
        let mut body = game_string::localized(m, c"CONFIRMDOFDESC".as_ptr() as usize)?;
        body.extend(b"\n\n");
        body.extend_from_slice(&cost);
        Some(Box::new(Claim {
            order: Command::ClaimDefender { religion: religion.index(m)?, holder },
            prompt: ConfirmPrompt { title: localized(m, "CONFIRMDOF")?, body: text(body)? },
        }))
    } else {
        None
    };
    let claim = if let Some(tag) = holder {
        let country = game_string::read(m, COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?)?;
        let mut main = game_string::localized_with(m, c"CURRENT_DEFENDER".as_ptr() as usize, &[(c"COUNTRY", &country), (c"RELIGION", name.as_bytes())])?;
        let mut delayed = if can {
            main.push(b'\n');
            main.extend(game_string::localized(m, c"CAN_CLAIM_DOF".as_ptr() as usize)?);
            cost
        } else {
            let tenure = game_string::localized_with(m, c"CURRENT_DEFENDER_TIP".as_ptr() as usize, &[(c"COUNTRY", &country)])?;
            shield_reasons(&why, &tenure)
        };
        delayed.push(b'\n');
        delayed.extend(benefits(m, level)?);
        Tip::new(text(main)?, text(delayed)?)
    } else if can {
        Tip::new(text(cost)?, text(benefits(m, level)?)?)
    } else {
        let mut main = game_string::localized(m, c"CANT_CLAIM_DEFENDER".as_ptr() as usize)?;
        main.push(b'\n');
        main.extend(why);
        Tip::from(super::trim(m, &main)?)
    };
    Ok(Defender { holder, tier, claim, confirmation, capital: capital(m, ctx, holder)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shield_keeps_the_final_reason_line_inside_the_color_and_counts_the_tier() {
        let delayed = shield_reasons(b"one\ntwo\n", b"tenure");
        assert_eq!(delayed, b"\xa7Rone\ntwo\n\xa7!\ntenure");
        let holder = Defender {
            holder: Some(Tag(1)),
            tier: Some(Tier { frame: 3, description: Tip::from(text(b"tier".to_vec()).unwrap()) }),
            capital: None,
            confirmation: None,
            claim: Tip::new(text(b"holder".to_vec()).unwrap(), text(delayed).unwrap()),
        };
        assert_eq!(holder.bytes(), 4 + 6 + 19);
    }
}
