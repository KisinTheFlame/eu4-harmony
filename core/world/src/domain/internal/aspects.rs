//! Church controls. Keep every slot, including empty ones, separate from
//! the list of definitions whose potential holds for this country.
use super::{denominations as d, *};
use crate::{
    conditions::Scope,
    domain::{development::modifier_lines, dialogs::hover::topbar::describe, CheckedCall},
    economy::{self, Value},
};
use eu4_harmony_core_native::{
    containers,
    objects::{ChurchAspect, Religion as Faith},
    points::GameFunction,
};

const NAME: GameFunction<2> = GameFunction::at(0x7f7d30);
const POWER_LABEL: GameFunction<2> = GameFunction::at(0x7f7e10);
const POWER_GAIN: GameFunction<3> = GameFunction::at(0x7f9ce0);
const POWER_EFFECT: GameFunction<1> = GameFunction::at(0xfd8fc0);
pub(super) const PAPAL_INFLUENCE: GameFunction<4> = GameFunction::at(0x361e10);
const POWER_INDEX: usize = 0xcd;
static BREAKDOWN: CheckedCall<7> = CheckedCall::direct(0xff287b, "e8 20 76 8f ff", "Church power modifier breakdown");
const ASPECTS: GameFunction<1> = GameFunction::at(0x7f8270);
const MAY_FILL: GameFunction<4> = GameFunction::at(0x7f82f0);
const DESCRIPTION: GameFunction<2> = GameFunction::at(0x7f6780);
pub(super) const ASPECT_EFFECT: GameFunction<4> = GameFunction::at(0x7f6970);
const TEXTURE: GameFunction<2> = GameFunction::at(0x7f6c80);
const LONG: GameFunction<2> = GameFunction::at(0xa7e910);
const SHORT: GameFunction<2> = GameFunction::at(0xa7e9f0);
const VIEW_SPRITE: GameFunction<2> = GameFunction::at(0xa7ead0);
const VALID: usize = 0x40;
const EVALUATE: usize = 0x30;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(NAME, "48 89 5c 24 08 57 48 83 ec 20 48 8b 01 48 8b da", "Church name"),
        Point::keep(POWER_LABEL, "48 89 5c 24 08 57 48 83 ec 20 48 8b 01 48 8b da", "Church power label"),
        Point::keep(POWER_GAIN, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54", "Church power gain and explanation"),
        Point::keep(POWER_EFFECT, "48 83 ec 28 48 81 c1 c0 28 00 00 e8 80 47 96 ff", "Church power effects"),
        Point::keep(PAPAL_INFLUENCE, "48 89 5c 24 10 4c 89 4c 24 20 55 56 57 41 54", "Papal influence and explanations"),
        Point::keep(0xff286c, "41 b8 cd 00 00 00", "Church power modifier").uses(&[POWER_INDEX]),
        BREAKDOWN.point(),
        Point::keep(ASPECTS, "40 53 48 83 ec 20 65 48 8b 04 25 58 00 00 00", "Church aspect definitions"),
        Point::keep(MAY_FILL, "48 89 5c 24 10 48 89 74 24 18 55 57 41 55 41 56", "Empty church aspect slot"),
        Point::keep(DESCRIPTION, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20", "Church aspect description"),
        Point::keep(ASPECT_EFFECT, "48 89 5c 24 18 48 89 54 24 10 55 56 57 48 8d 6c", "Church aspect effects for the country"),
        Point::keep(TEXTURE, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10", "Church aspect texture name"),
        Point::keep(LONG, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20", "Religion's long aspect term"),
        Point::keep(SHORT, "40 53 48 83 ec 50 48 8b da 33 c0 89 44 24 20", "Religion's short aspect term"),
        Point::keep(VIEW_SPRITE, "40 53 48 83 ec 20 48 8b da 0f b6 91 16 01 00 00", "View aspects button sprite"),
        Point::keep(0xff87ab, "ff 50 40", "Check the church").uses(&[VALID]),
        Point::keep(0xff8a5d, "ff 50 40", "Check a church aspect").uses(&[VALID]),
        Point::keep(0xff8aa5, "48 8b 9f 88 02 00 00 48 63 87 94 02 00 00", "Church aspect potential")
            .uses(&[ChurchAspect::POTENTIAL + containers::ARRAY_DATA, ChurchAspect::POTENTIAL + containers::ARRAY_COUNT]),
        Point::keep(0xff8acb, "ff 50 30", "Evaluate an aspect's potential").uses(&[EVALUATE]),
        Point::keep(0xfdc883, "48 83 c2 38", "Church aspect name").uses(&[ChurchAspect::NAME]),
        Point::keep(0xfdc8b9, "48 83 c1 58", "Church aspect modifier").uses(&[ChurchAspect::MODIFIER]),
        Point::keep(0xfdc8d9, "ff 50 50", "Format an active church aspect").uses(&[economy::STATIC_MODIFIER_DESCRIBE_SLOT]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Church {
    pub kind: Rite,
    pub name: GameText,
    pub power: GameText,
    pub power_tip: Tip,
    pub view_tip: Tip,
    pub view_sprite: GameText,
    pub slots: Box<[Slot]>,
    pub candidates: Box<[Aspect]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub empty: bool,
    pub available: bool,
    pub texture: GameText,
    pub choice: Choice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aspect {
    pub id: u64,
    pub texture: GameText,
    pub description: Tip,
    pub effect: GameText,
    pub pick: Choice,
}

impl Church {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.name.byte_len()
            + self.power.byte_len()
            + self.power_tip.bytes()
            + self.view_tip.bytes()
            + self.view_sprite.byte_len()
            + std::mem::size_of_val(&*self.slots)
            + self.slots.iter().map(|s| s.texture.byte_len() + s.choice.bytes()).sum::<usize>()
            + std::mem::size_of_val(&*self.candidates)
            + self.candidates.iter().map(|a| a.texture.byte_len() + a.description.bytes() + a.effect.byte_len() + a.pick.bytes()).sum::<usize>()
    }
}

fn written(m: &Memory, function: GameFunction<2>, object: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| function.call(m, [object, out]))?.1)
}

// The game's image builder reads the idler and creates a GUI object. Only
// its name lookup belongs here. The GUI resolves the sprite and creates it.
pub(super) fn texture(m: &Memory, aspect: ChurchAspect) -> GResult<GameText> {
    written(m, TEXTURE, aspect.addr())
}

fn power_tip(m: &Memory, country: usize, church: usize) -> GResult<Tip> {
    let values = crate::modifiers::values(m, country)?;
    let modified = crate::modifiers::value(m, values, POWER_INDEX as i32)? > 0;
    let mut value = 0i32;
    let amount = std::ptr::from_mut(&mut value) as usize;
    let (mut delayed, main) = game_string::written(m, |main| {
        POWER_GAIN.call(m, [church, amount, main])?;
        game_string::written(m, |delayed| {
            if modified {
                let scale = 1000i32;
                BREAKDOWN.target().call(m, [values, delayed, POWER_INDEX, std::ptr::from_ref(&scale) as usize, 0, 0, 0])?;
            }
            PAPAL_INFLUENCE.call(m, [country, amount, main, delayed])
        })
        .map(|(_, lines)| lines)
    })?;
    let effects = modifier_lines(m, POWER_EFFECT.call(m, [country])?, false)?;
    if !effects.is_empty() {
        delayed.push(b'\n');
        delayed.extend(localized(m, "CHURCH_POWER_EFFECT")?.as_bytes());
        delayed.push(b'\n');
        delayed.extend(effects.as_bytes());
    }
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn slot(m: &Memory, church: usize, player: Tag, aspect: ChurchAspect, empty: bool) -> GResult<Slot> {
    let available;
    let choice = if empty {
        let (can, mut why) = game_string::written(m, |out| MAY_FILL.call(m, [church, 0, 0, out]))?;
        available = can as u8 != 0;
        if available {
            why.extend(localized(m, "CHANGE_ASPECT_CAN_ADD")?.as_bytes());
        }
        Choice::new(localized(m, "NO_ASPECT_SELECTED")?, text(why)?, None)?
    } else {
        let mut lines = describe(m, aspect.modifier_addr(), player)?;
        lines.extend(b"\n\n");
        let (can, why) = game_string::written(m, |out| d::MAY_CHANGE_ASPECTS.call(m, [church, out]))?;
        available = can as u8 != 0;
        let order = if available {
            lines.extend(localized(m, "CHANGE_ASPECT_CAN_REMOVE")?.as_bytes());
            Some(d::aspect_text(player, &aspect.key().key(m)?, d::REMOVE))
        } else {
            lines.extend(why);
            None
        };
        Choice::new(text(aspect.name().read(m)?)?, trim(m, &lines)?, order)?
    };
    Ok(Slot { empty, available, texture: texture(m, aspect)?, choice })
}

fn candidates(m: &Memory, church: usize, player: Tag, faith: Faith, active: &[usize]) -> GResult<Box<[Aspect]>> {
    let mut scope = Scope::new(m, player, 0)?;
    // Changing religion can replace the row template while retaining the same
    // positions in the list. Do not reuse the old religion's rows then.
    let identity = u64::from(faith.index(m)? as u32) << 32;
    let definitions = containers::pointers(m, ASPECTS.call(m, [church])?, containers::MOST)?;
    let mut items = Vec::new();
    'candidate: for (index, at) in definitions.into_iter().enumerate() {
        let Some(aspect) = ChurchAspect::from_addr(at) else { continue };
        if m.call(m.vslot(at, VALID)?, &[at])? as u8 == 0 {
            continue;
        }
        for trigger in containers::array(m, aspect.potential_addr(), containers::MOST)? {
            if m.call(m.vslot(trigger, EVALUATE)?, &[trigger, scope.address()])? as u8 == 0 {
                continue 'candidate;
            }
        }
        let tag = player.0 as usize;
        let name = text(aspect.name().read(m)?)?;
        let effect = text(game_string::written(m, |out| ASPECT_EFFECT.call(m, [at, out, tag, tag]))?.1)?;
        let (can, why) = game_string::written(m, |out| d::MAY_ADD_ASPECT.call(m, [church, at, out]))?;
        let main = if can as u8 != 0 { economy::localized(m, c"CHANGE_ASPECT_ADD", [(c"NAME", Value::Text(name.as_bytes()))])? } else { trim(m, &why)? };
        let cost = economy::localized(m, c"CHANGE_ASPECT_COST", [(c"COST", Value::Fixed(aspect.cost(m)?))])?;
        let order = if can as u8 != 0 && !active.contains(&at) { Some(d::aspect_text(player, &aspect.key().key(m)?, d::ADD)) } else { None };
        items.push(Aspect {
            id: identity | index as u64,
            texture: texture(m, aspect)?,
            description: Tip::new(name, written(m, DESCRIPTION, at)?),
            effect,
            pick: Choice::new(trim(m, main.as_bytes())?, trim(m, cost.as_bytes())?, order)?,
        });
    }
    Ok(items.into())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Option<Box<Church>>> {
    let Some(church) = d::church(m, ctx.country)? else { return Ok(None) };
    if m.call(m.vslot(church, VALID)?, &[church])? as u8 == 0 {
        return Ok(None);
    }
    let kind = match d::religion_key(m, faith)?.as_str() {
        "anglican" => Rite::Anglican,
        "hussite" => Rite::Hussite,
        _ => Rite::Aspect,
    };
    let active = containers::pointers(m, church + d::CHURCH_SLOTS, containers::MOST)?;
    let none = m.ptr(m.at(d::NO_ASPECT))?;
    let slots = active
        .iter()
        .map(|&at| {
            let aspect = ChurchAspect::from_addr(at).ok_or_else(|| "missing church aspect".to_owned())?;
            slot(m, church, ctx.player, aspect, at == none)
        })
        .collect::<GResult<_>>()?;
    let long = written(m, LONG, faith.addr())?;
    let short = written(m, SHORT, faith.addr())?;
    let view = economy::localized(m, c"SHOW_ASPECTS", [(c"ASPECTS_LONG", Value::Text(long.as_bytes())), (c"ASPECTS_SHORT", Value::Text(short.as_bytes()))])?;
    Ok(Some(Box::new(Church {
        kind,
        name: written(m, NAME, church)?,
        power: written(m, POWER_LABEL, church)?,
        power_tip: power_tip(m, ctx.country.addr(), church)?,
        view_tip: Tip::from(view),
        view_sprite: written(m, VIEW_SPRITE, faith.addr())?,
        slots,
        candidates: candidates(m, church, ctx.player, faith, &active)?,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn church_counts_slot_and_picker_strings_separately() {
        let token = || text(vec![0xa7, b'Y']).unwrap();
        let pair = || Tip::new(token(), token());
        let choice = || Choice::new(token(), token(), Some("add".into())).unwrap();
        let church = Church {
            kind: Rite::Aspect,
            name: token(),
            power: token(),
            power_tip: pair(),
            view_tip: pair(),
            view_sprite: token(),
            slots: Box::new([Slot { empty: false, available: true, texture: token(), choice: choice() }]),
            candidates: Box::new([Aspect { id: 1, texture: token(), description: pair(), effect: token(), pick: choice() }]),
        };
        assert_eq!(church.bytes(), size_of::<Church>() + size_of::<Slot>() + size_of::<Aspect>() + 14 + 9 + 15);
    }
}
