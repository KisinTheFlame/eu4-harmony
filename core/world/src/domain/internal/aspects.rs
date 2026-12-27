//! Church controls. Keep every slot, including empty ones, separate from
//! the list of definitions whose potential holds for this country.
use super::{denominations as d, *};
use crate::{
    conditions::Scope,
    domain::{development::modifier_lines, dialogs::hover::topbar::describe, CheckedCall, ConfirmPrompt},
    economy::{self, Value},
};
use eu4_harmony_core_native::{
    containers,
    objects::{ChurchAspect, Religion as Faith, RouteOptions},
    points::GameFunction,
};

mod jewish;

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
const MODIFIER_COUNT: usize = 0xbc;
const STABILITY_PENALTY: usize = 0x233e664;
static FORMAT_COST: CheckedCall<4> = CheckedCall::direct(0xfdb908, "e8 f3 18 4e 00", "Church aspect confirmation cost");
static FORMAT_PENALTY: CheckedCall<3> = CheckedCall::direct(0xfdc02b, "e8 b0 27 4e 00", "Church aspect removal stability change");
const VALID: usize = 0x40;
const EVALUATE: usize = 0x30;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0xff8b02, "49 81 c0 90 00 00 00", "Church aspect row suffix").uses(&[Faith::KEY]),
        Point::keep(0xfdb7e2, "41 83 bd bc 00 00 00 00", "Church aspect has no modifier").uses(&[MODIFIER_COUNT]),
        Point::keep(0xfdc018, "8b 15 46 26 36 01", "Stability penalty for removing a church aspect").uses(&[STABILITY_PENALTY]),
        Point::keep(0xfdbbe7, "41 b9 2d 2d 2d 00", "No FROM country in the church aspect confirmation").uses(&[RouteOptions::NO_TAG as usize]),
        FORMAT_COST.point(),
        FORMAT_PENALTY.point(),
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
    ];
    points.extend(jewish::points());
    points
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Church {
    pub kind: Rite,
    pub religion: GameText,
    pub name: GameText,
    pub power: GameText,
    pub power_tip: Tip,
    pub view_tip: Tip,
    pub view_sprite: GameText,
    pub slots: Box<[Slot]>,
    pub candidates: Box<[Aspect]>,
    pub celebrate: Choice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub empty: bool,
    pub available: bool,
    pub texture: GameText,
    pub choice: Choice,
    pub remove: Option<Confirmation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aspect {
    pub id: u64,
    pub category: Option<usize>,
    pub texture: GameText,
    pub description: Tip,
    pub effect: GameText,
    pub pick: Choice,
    pub add: Option<Confirmation>,
}

impl Church {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.religion.byte_len()
            + self.name.byte_len()
            + self.power.byte_len()
            + self.power_tip.bytes()
            + self.view_tip.bytes()
            + self.view_sprite.byte_len()
            + self.celebrate.bytes()
            + std::mem::size_of_val(&*self.slots)
            + self.slots.iter().map(|s| s.texture.byte_len() + s.choice.bytes() + s.remove.as_ref().map_or(0, Confirmation::bytes)).sum::<usize>()
            + std::mem::size_of_val(&*self.candidates)
            + self
                .candidates
                .iter()
                .map(|a| a.texture.byte_len() + a.description.bytes() + a.effect.byte_len() + a.pick.bytes() + a.add.as_ref().map_or(0, Confirmation::bytes))
                .sum::<usize>()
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
    Ok(Tip::new(trim(m, &main)?, trim(m, &delayed)?))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmation {
    pub change: Change,
    pub prompt: ConfirmPrompt,
}

impl Confirmation {
    fn bytes(&self) -> usize {
        self.change.bytes() + self.prompt.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Change {
    religion: GameText,
    key: String,
    operation: Operation,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Operation {
    Add,
    Remove,
    Category { category: usize, replace: Option<Replacement> },
    Celebrate,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Replacement {
    index: usize,
    previous: String,
}

impl Change {
    pub fn remove(&self) -> bool {
        self.operation == Operation::Remove
    }

    pub(super) fn bytes(&self) -> usize {
        self.religion.byte_len()
            + self.key.len()
            + match &self.operation {
                Operation::Category { replace: Some(slot), .. } => slot.previous.len(),
                _ => 0,
            }
    }

    // The confirmation outlives the row. Resolve the key again and repeat
    // the checks from 0xfdc2f0 / 0xfdc0f0 before creating a native order.
    pub(super) fn checked_order(&self, m: &Memory, country: crate::Country, actor: Tag) -> GResult<Option<String>> {
        let Some(faith) = country.state_religion(m)? else { return Ok(None) };
        if faith.key().read(m)? != self.religion.as_bytes() {
            return Ok(None);
        }
        let Some(ChurchSource { church, categorized }) = church_for(m, country, faith)? else { return Ok(None) };
        if categorized {
            return jewish::checked_order(m, self, church, actor, faith);
        }
        let active = d::slots(m, church)?;
        if self.remove() {
            for aspect in active {
                if aspect.key().key(m)? == self.key && d::MAY_CHANGE_ASPECTS.call(m, [church, 0])? as u8 != 0 {
                    return Ok(Some(d::aspect_text(actor, &self.key, d::REMOVE)));
                }
            }
        } else if self.operation == Operation::Add {
            for aspect in d::religion_aspects(m, country, d::RELIGION_ASPECTS)? {
                if aspect.key().key(m)? == self.key
                    && !active.contains(&aspect)
                    && offered(m, aspect, Scope::new(m, actor, 0)?.as_mut())?
                    && d::MAY_ADD_ASPECT.call(m, [church, aspect.addr(), 0])? as u8 != 0
                {
                    return Ok(Some(d::aspect_text(actor, &self.key, d::ADD)));
                }
            }
        }
        Ok(None)
    }
}

struct Terms {
    religion: GameText,
    long: GameText,
    short: GameText,
}

impl Terms {
    fn title(&self, m: &Memory, key: &std::ffi::CStr) -> GResult<GameText> {
        economy::localized(m, key, [(c"ASPECTS_LONG", Value::Text(self.long.as_bytes())), (c"ASPECTS_SHORT", Value::Text(self.short.as_bytes()))])
    }

    fn confirmation(&self, m: &Memory, aspect: ChurchAspect, player: Tag, operation: Operation) -> GResult<Confirmation> {
        use Value::Text;
        let change = Change { religion: self.religion.clone(), key: aspect.key().key(m)?, operation };
        let name = aspect.name().read(m)?;
        let long = (c"ASPECTS_LONG", Text(self.long.as_bytes()));
        let short = (c"ASPECTS_SHORT", Text(self.short.as_bytes()));
        let name = (c"NAME", Text(&name));
        let title;
        let mut body;
        if change.remove() {
            title = self.title(m, c"CONFIRM_REMOVE_ASPECT_TITLE")?;
            body = economy::localized(m, c"CONFIRM_REMOVE_ASPECT_DESC_A", [long, short, name])?.into_bytes();
            let penalty = m.i32(m.at(STABILITY_PENALTY))?;
            if penalty != 0 {
                let cost = game_string::written(m, |out| FORMAT_PENALTY.target().call(m, [out, penalty.wrapping_neg() as usize, 1]))?.1;
                body.extend(economy::localized(m, c"CONFIRM_REMOVE_ASPECT_DESC_B", [(c"COST", Text(&cost))])?.as_bytes());
            }
        } else {
            let effect_only = m.i32(aspect.addr() + MODIFIER_COUNT)? == 0;
            title = self.title(m, if effect_only { c"CONFIRM_NEW_ASPECT_EFFECT_ONLY_TITLE" } else { c"CONFIRM_NEW_ASPECT_TITLE" })?;
            let desc = if effect_only { c"CONFIRM_NEW_ASPECT_EFFECT_ONLY_DESC" } else { c"CONFIRM_NEW_ASPECT_DESC" };
            let amount = aspect.cost(m)?;
            let cost = game_string::written(m, |out| FORMAT_COST.target().call(m, [out, &raw const amount as usize, 0, 1]))?.1;
            body = economy::localized(m, desc, [long, short, name, (c"COST", Text(&cost))])?.into_bytes();
            body.extend_from_slice(b"\n\n");
            body.extend(game_string::written(m, |out| ASPECT_EFFECT.call(m, [aspect.addr(), out, player.0 as usize, RouteOptions::NO_TAG as usize]))?.1);
        }
        Ok(Confirmation { change, prompt: ConfirmPrompt { title, body: text(body)? } })
    }
}

fn slot(m: &Memory, church: usize, player: Tag, aspect: ChurchAspect, empty: bool, terms: &Terms) -> GResult<Slot> {
    let available;
    let choice = if empty {
        let (can, mut why) = game_string::written(m, |out| MAY_FILL.call(m, [church, 0, 0, out]))?;
        available = can as u8 != 0;
        if available {
            why.extend(localized(m, "CHANGE_ASPECT_CAN_ADD")?.as_bytes());
        }
        Choice::new(localized(m, "NO_ASPECT_SELECTED")?, trim(m, &why)?, None)?
    } else {
        let mut lines = describe(m, aspect.modifier_addr(), player)?;
        lines.extend(b"\n\n");
        let (can, why) = game_string::written(m, |out| d::MAY_CHANGE_ASPECTS.call(m, [church, out]))?;
        available = can as u8 != 0;
        if available {
            lines.extend(localized(m, "CHANGE_ASPECT_CAN_REMOVE")?.as_bytes());
        } else {
            lines.extend(why);
        }
        Choice::new(text(aspect.name().read(m)?)?, trim(m, &lines)?, None)?
    };
    let remove = (!empty && available).then(|| terms.confirmation(m, aspect, player, Operation::Remove)).transpose()?;
    Ok(Slot { empty, available, texture: texture(m, aspect)?, choice, remove })
}

fn offered(m: &Memory, aspect: ChurchAspect, scope: &mut Scope<'_>) -> GResult<bool> {
    let at = aspect.addr();
    if m.call(m.vslot(at, VALID)?, &[at])? as u8 == 0 {
        return Ok(false);
    }
    for trigger in containers::array(m, aspect.potential_addr(), containers::MOST)? {
        if m.call(m.vslot(trigger, EVALUATE)?, &[trigger, scope.address()])? as u8 == 0 {
            return Ok(false);
        }
    }
    Ok(true)
}

fn candidates(
    m: &Memory,
    church: usize,
    player: Tag,
    faith: Faith,
    active: &[usize],
    terms: &Terms,
    categories: Option<&jewish::Categories>,
) -> GResult<Box<[Aspect]>> {
    let mut scope = Scope::new(m, player, 0)?;
    // Changing religion can replace the row template while retaining the same
    // positions in the list. Do not reuse the old religion's rows then.
    let identity = u64::from(faith.index(m)? as u32) << 32;
    let definitions = containers::pointers(m, ASPECTS.call(m, [church])?, containers::MOST)?;
    let mut items = Vec::new();
    for (index, at) in definitions.into_iter().enumerate() {
        let Some(aspect) = ChurchAspect::from_addr(at) else { continue };
        let category = if categories.is_some() {
            let Some(category) = jewish::category(m, aspect)? else { continue };
            if active.contains(&at) {
                continue;
            }
            Some(category)
        } else {
            None
        };
        if !offered(m, aspect, &mut scope)? {
            continue;
        }
        let tag = player.0 as usize;
        let name = text(aspect.name().read(m)?)?;
        let effect = text(game_string::written(m, |out| ASPECT_EFFECT.call(m, [at, out, tag, tag]))?.1)?;
        let operation = match categories.zip(category) {
            Some((slots, index)) => slots.operation(m, index)?,
            None => Operation::Add,
        };
        // Even for replacement the disabled row explains the add check (0xfdcff0).
        let replacing = matches!(operation, Operation::Category { replace: Some(_), .. });
        let (can, why) = if replacing && jewish::may_replace(m, church, aspect)? {
            (true, Vec::new())
        } else {
            let (can, why) = game_string::written(m, |out| d::MAY_ADD_ASPECT.call(m, [church, at, out]))?;
            (can as u8 != 0 && !replacing, why)
        };
        let main = if can { economy::localized(m, c"CHANGE_ASPECT_ADD", [(c"NAME", Value::Text(name.as_bytes()))])? } else { trim(m, &why)? };
        let cost = economy::localized(m, c"CHANGE_ASPECT_COST", [(c"COST", Value::Fixed(aspect.cost(m)?))])?;
        let add = (can && !active.contains(&at)).then(|| terms.confirmation(m, aspect, player, operation)).transpose()?;
        items.push(Aspect {
            id: identity | index as u64,
            category,
            texture: texture(m, aspect)?,
            description: Tip::new(name, written(m, DESCRIPTION, at)?),
            effect,
            pick: Choice::new(trim(m, main.as_bytes())?, trim(m, cost.as_bytes())?, None)?,
            add,
        });
    }
    Ok(items.into())
}

struct ChurchSource {
    church: usize,
    categorized: bool,
}

fn church_for(m: &Memory, country: crate::Country, faith: Faith) -> GResult<Option<ChurchSource>> {
    let categorized = jewish::uses_categories(m, faith)?;
    let church = if categorized {
        if !jewish::enabled(m, faith)? {
            return Ok(None);
        }
        country.church(m)?
    } else {
        let Some(church) = d::church(m, country)? else { return Ok(None) };
        church
    };
    Ok((church != 0 && m.call(m.vslot(church, VALID)?, &[church])? as u8 != 0).then_some(ChurchSource { church, categorized }))
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, faith: Faith) -> GResult<Option<Box<Church>>> {
    let Some(ChurchSource { church, categorized }) = church_for(m, ctx.country, faith)? else { return Ok(None) };
    let terms = Terms { religion: text(faith.key().read(m)?)?, long: written(m, LONG, faith.addr())?, short: written(m, SHORT, faith.addr())? };
    let active = containers::pointers(m, church + d::CHURCH_SLOTS, containers::MOST)?;
    let categories = categorized.then(|| jewish::Categories::read(m, &active)).transpose()?;
    let kind;
    let slots;
    let mut view_tip = Tip::default();
    let mut view_sprite = GameText::default();
    let mut celebrate = Choice::default();
    if let Some(categories) = &categories {
        kind = Rite::Jewish;
        slots = categories.slots(m, church, ctx.player, &terms)?;
        celebrate = jewish::festival(m, church, ctx.player, faith, &terms)?;
    } else {
        kind = if terms.religion.as_bytes() == b"anglican" { Rite::Anglican } else { Rite::Aspect };
        let none = m.ptr(m.at(d::NO_ASPECT))?;
        slots = active
            .iter()
            .map(|&at| {
                let aspect = ChurchAspect::from_addr(at).ok_or_else(|| "missing church aspect".to_owned())?;
                slot(m, church, ctx.player, aspect, at == none, &terms)
            })
            .collect::<GResult<_>>()?;
        view_tip = Tip::from(terms.title(m, c"SHOW_ASPECTS")?);
        view_sprite = written(m, VIEW_SPRITE, faith.addr())?;
    }
    Ok(Some(Box::new(Church {
        kind,
        name: written(m, NAME, church)?,
        power: written(m, POWER_LABEL, church)?,
        power_tip: power_tip(m, ctx.country.addr(), church)?,
        view_tip,
        view_sprite,
        slots,
        candidates: candidates(m, church, ctx.player, faith, &active, &terms, categories.as_ref())?,
        religion: terms.religion,
        celebrate,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_uses_the_native_terms_cost_effects_and_optional_stability_loss() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn unused(_: usize) -> usize {
            0
        }
        extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, args: usize, count: usize) -> usize {
            let value = |i| unsafe { game_string::text((args + i * game_string::VALUE + game_string::VALUE_TEXT) as *const u8) };
            let key = unsafe { std::ffi::CStr::from_ptr(key) }.to_bytes();
            let label: &[u8] = match (key, count) {
                (b"CONFIRM_REMOVE_ASPECT_DESC_B", 1) if value(0) == b"-2" => b"-2",
                (_, 2..=4) if value(0) != b"long" || value(1) != b"short" => b"?",
                (b"CONFIRM_REMOVE_ASPECT_TITLE", 2) => b"R",
                (b"CONFIRM_NEW_ASPECT_TITLE", 2) => b"M",
                (b"CONFIRM_NEW_ASPECT_EFFECT_ONLY_TITLE", 2) => b"E",
                (b"CONFIRM_REMOVE_ASPECT_DESC_A", 3) => value(2),
                (b"CONFIRM_NEW_ASPECT_DESC", 4) if value(2) == b"name" && value(3) == b"5" => b"m",
                (b"CONFIRM_NEW_ASPECT_EFFECT_ONLY_DESC", 4) if value(2) == b"name" && value(3) == b"5" => b"e",
                _ => b"?",
            };
            unsafe { game_string::set_inline(out as *mut u8, label) };
            out
        }
        extern "C" fn cost(out: usize, amount: &i32, precision: usize, color: usize) -> usize {
            if *amount == 5000 && precision == 0 && color == 1 {
                unsafe { game_string::set_inline(out as *mut u8, b"5") };
            }
            out
        }
        extern "C" fn penalty(out: usize, amount: i32, color: usize) -> usize {
            if amount == -2 && color == 1 {
                unsafe { game_string::set_inline(out as *mut u8, b"-2") };
            }
            out
        }
        extern "C" fn effect(_: usize, out: usize, actor: usize, from: usize) -> usize {
            if actor == 7 && from == RouteOptions::NO_TAG as usize {
                unsafe { game_string::set_inline(out as *mut u8, b"X") };
            }
            out
        }
        let image = Image::new();
        image
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(game_string::DESTROY_AT.rva(), unused as *const ())
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(FORMAT_COST.target().rva(), cost as *const ())
            .function(FORMAT_PENALTY.target().rva(), penalty as *const ())
            .function(ASPECT_EFFECT.rva(), effect as *const ());
        let terms = Terms {
            religion: GameText::from_bytes(b"custom").unwrap(),
            long: GameText::from_bytes(b"long").unwrap(),
            short: GameText::from_bytes(b"short").unwrap(),
        };
        let item = Object::new(0x360).string(ChurchAspect::KEY, "key").string(ChurchAspect::NAME, "name").i32(ChurchAspect::COST, 5000);
        let aspect = ChurchAspect::from_addr(item.at()).unwrap();
        for (remove, count, penalty, title, body) in
            [(false, 0i32, 0, b"E", b"e\n\nX".as_slice()), (false, 1, 0, b"M", b"m\n\nX"), (true, 1, 0, b"R", b"name"), (true, 1, 2, b"R", b"name-2")]
        {
            item.set(MODIFIER_COUNT, &count.to_le_bytes());
            image.i32(STABILITY_PENALTY, penalty);
            let confirmation = terms.confirmation(image.memory(), aspect, Tag(7), if remove { Operation::Remove } else { Operation::Add }).unwrap();
            assert_eq!(confirmation.prompt.title.as_bytes(), title);
            assert_eq!(confirmation.prompt.body.as_bytes(), body);
            assert_eq!(confirmation.change.remove(), remove);
        }
    }

    #[test]
    fn removal_rechecks_the_current_religion_slot_and_permission() {
        use crate::Country;
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn yes(_: usize) -> usize {
            1
        }
        extern "C" fn no(_: usize, _: usize) -> usize {
            0
        }
        let image = Image::new();
        image.u64(d::NO_ASPECT, 0).function(d::MAY_CHANGE_ASPECTS.rva(), yes as *const ());
        let aspect = Object::new(0x40).string(ChurchAspect::KEY, "a");
        let church = Object::new(0x40).points_to(0, Object::new(0x48).u64(VALID, yes as *const () as u64)).vector(d::CHURCH_SLOTS, &[aspect.at() as u64]);
        let faith = Object::new(0x750).string(Faith::KEY, "custom").vector(d::RELIGION_ASPECTS, &[aspect.at() as u64]);
        let owner = Object::new(0x1000).u64(Country::STATE_RELIGION, faith.at() as u64).u64(Country::CHURCH, church.at() as u64);
        let country = Country::from_addr(owner.at()).unwrap();
        let actor = Tag(0x0100_0001_0041_5246);
        let change = Change { religion: GameText::from_bytes(b"custom").unwrap(), key: "a".into(), operation: Operation::Remove };
        let check = || change.checked_order(image.memory(), country, actor).unwrap();
        assert_eq!(check(), Some(d::aspect_text(actor, "a", d::REMOVE)));
        image.function(d::MAY_CHANGE_ASPECTS.rva(), no as *const ());
        assert!(check().is_none());
        image.function(d::MAY_CHANGE_ASPECTS.rva(), yes as *const ());
        faith.set(Faith::KEY, b"second");
        assert!(check().is_none());
        faith.set(Faith::KEY, b"custom");
        aspect.set(ChurchAspect::KEY, b"b");
        assert!(check().is_none());
    }

    #[test]
    fn church_counts_slot_and_picker_strings_separately() {
        let token = || text(vec![0xa7, b'Y']).unwrap();
        let pair = || Tip::new(token(), token());
        let choice = || Choice::new(token(), token(), Some("add".into())).unwrap();
        let church = Church {
            kind: Rite::Aspect,
            religion: token(),
            name: token(),
            power: token(),
            power_tip: pair(),
            view_tip: pair(),
            view_sprite: token(),
            slots: Box::new([Slot { empty: false, available: true, texture: token(), remove: None, choice: choice() }]),
            candidates: Box::new([Aspect { id: 1, category: None, texture: token(), description: pair(), effect: token(), add: None, pick: choice() }]),
            celebrate: choice(),
        };
        assert_eq!(church.bytes(), size_of::<Church>() + size_of::<Slot>() + size_of::<Aspect>() + 16 + 9 + 15 + 7);
    }
}
