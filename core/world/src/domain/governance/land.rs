use super::{estates as e, *};
#[cfg(test)]
use crate::domain::ProvinceId;
use crate::{
    conditions,
    domain::{dialogs::hover::topbar, internal::highlights, CheckedCall},
    economy::{localized, Value, STATIC_MODIFIER_DESCRIBE_SLOT},
    modifiers,
};
pub use eu4_harmony_core_domain::governance::land::{Agenda, Estate, EstateEffect, Estates};
#[cfg(test)]
use eu4_harmony_core_domain::governance::Storage;
use eu4_harmony_core_native::{
    containers,
    objects::{
        campaign::{classes, functions::SCOPE_COPY},
        world::scope,
        ModifierSet, ModifierType, StructVec,
    },
    points::GameFunction,
};

const ICON: usize = 0x34;
const COLOR_ID: usize = 0x500;
const COLOR: usize = 0x508;
const FLAG: usize = 0x518;
const CROWN_ID: usize = 0x165;
const LAND_MODIFIERS: usize = 0x2d8;
const LAND_INFLUENCE: usize = 0x8c;
const DESCRIBE_SCALED: usize = 0x58;
const COPY_SET: GameFunction<2> = GameFunction::at(0x1af790);
const SCALE_SET: GameFunction<2> = GameFunction::at(0x8ea920);
const DESTROY_SET: GameFunction<1> = GameFunction::at(0x94370);
const NAME: GameFunction<3> = GameFunction::at(0x7247d0);
const DETAILS: GameFunction<3> = GameFunction::at(0x724bb0);
const INFLUENCE: GameFunction<2> = GameFunction::at(0x718190);
const LOYALTY: GameFunction<2> = GameFunction::at(0x7179b0);
const MAX_PRIVILEGES: GameFunction<3> = GameFunction::at(0x71e9b0);
const AGENDA: GameFunction<3> = GameFunction::at(0x727710);
const AGENDA_HIGHLIGHTS: usize = 0x1a0;
const AGENDA_REWARD: usize = 0x3e0;
const INTERACTION_EFFECT: usize = 0xb0;
// R8 is the acting tag, retained from the caller's country lookup.
const INTERACTION: GameFunction<3> = GameFunction::at(0x7279f0);
static SHARE: CheckedCall<2> = CheckedCall::direct(0xf24e80, "e8 bb ec 7d 00", "exact estate land share");
static LOYALTY_TEXT: CheckedCall<2> = CheckedCall::direct(0xf2b30c, "e8 9f 17 7f ff", "estate loyalty percentage");
static INFLUENCE_TEXT: CheckedCall<3> = CheckedCall::direct(0xf2b2b5, "e8 26 15 7f ff", "estate influence percentage");

const RANGE: usize = 0x1b8;
const START: usize = 0x38;
const END: usize = 0x3c;
const MODIFIERS: usize = 0x40;
const LOYAL_THRESHOLD: usize = 0x233f7bc;
const NEUTRAL_THRESHOLD: usize = 0x233f724;
const LOYAL: usize = 0x38;
const NEUTRAL: usize = 0x118;
const DISLOYAL: usize = 0x1f8;
static INFLUENCE_SCALE: CheckedCall<4> = CheckedCall::direct(0xf2b3c0, "e8 4b c5 7e ff", "estate modifier influence scale");
pub(super) static DESCRIPTION: CheckedCall<6> = CheckedCall::direct(0xf2934b, "e8 20 d9 9b ff", "format one crown land modifier");
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf28b5b, "8b 52 34", "estate icon frame").uses(&[ICON]),
        Point::keep(0xf29161, "48 8b 58 08 48 63 40 14 48 69 d0 b8 01 00 00", "crown land ranges").uses(&[RANGE]),
        Point::keep(0xf29178, "39 4b 38 7f 05 39 4b 3c 7f 0f", "crown land bounds").uses(&[START, END]),
        Point::keep(0xf29243, "4c 8d 6b 40 8b de 41 39 5d 64", "crown land modifier set").uses(&[MODIFIERS]),
        Point::keep(0xf2b333, "3b 05 83 44 41 01 7c 07 b9 38 00 00 00", "loyal estate modifier set").uses(&[LOYAL_THRESHOLD, LOYAL]),
        Point::keep(0xf2b342, "b9 f8 01 00 00 41 b8 18 01 00 00 3b 05 d1 43 41 01 41 0f 4d c8", "neutral and disloyal estate modifier sets").uses(&[
            NEUTRAL_THRESHOLD,
            NEUTRAL,
            DISLOYAL,
        ]),
        INFLUENCE_SCALE.point(),
        DESCRIPTION.point(),
        SHARE.point(),
        LOYALTY_TEXT.point(),
        INFLUENCE_TEXT.point(),
        Point::keep(0xf28359, "44 8b 81 00 05 00 00 44 0f b6 89 18 05 00 00", "estate pie color and flag").uses(&[COLOR_ID, FLAG]),
        Point::keep(0xf28388, "0f 10 81 08 05 00 00", "estate pie RGBA").uses(&[COLOR]),
        Point::keep(0xf28475, "c7 44 24 48 65 01 00 00", "crown land pie color").uses(&[CROWN_ID]),
        Point::keep(0xf2506b, "48 8d 93 d8 02 00 00", "estate ownership modifier set").uses(&[LAND_MODIFIERS]),
        Point::keep(0xf25144, "8b 98 8c 00 00 00", "influence from land").uses(&[LAND_INFLUENCE]),
        Point::keep(0xf25293, "ff 50 58", "describe scaled estate modifiers").uses(&[DESCRIBE_SCALED]),
        Point::keep(0xf25085, "4c 8d b6 c0 00 00 00", "end of the base modifier set").uses(&[ModifierSet::BASE_SIZE]),
        Point::keep(COPY_SET, "48 89 4c 24 08 53 48 83 ec 20 48 8b d9 c7 41 08", "copy a modifier set"),
        Point::keep(SCALE_SET, "48 89 5c 24 08 48 89 7c 24 10 80 79 10 00 48 8b", "scale modifier amounts"),
        Point::keep(DESTROY_SET, "40 53 48 83 ec 20 48 8b d9 48 81 c1 a8 00 00 00", "destroy a modifier set"),
        Point::keep(NAME, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48", "estate name"),
        Point::keep(DETAILS, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "estate description"),
        Point::keep(INFLUENCE, "48 8b c4 48 89 58 10 48 89 48 08 55 56 57 41 54", "estate influence tooltip"),
        Point::keep(LOYALTY, "48 89 5c 24 08 48 89 74 24 10 55 57 41 54 41 56", "estate loyalty tooltip"),
        Point::keep(MAX_PRIVILEGES, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "estate privilege limit"),
        Point::keep(AGENDA, "48 89 5c 24 08 48 89 74 24 10 57 48 81 ec 90 00", "active agenda and expiry"),
        Point::keep(0xf2858c, "48 8b 98 c8 21 00 00", "agenda selected for map focus").uses(&[e::ACTIVE_AGENDA]),
        Point::keep(0xf285a4, "83 bf b4 01 00 00 00", "agenda highlight condition count").uses(&[AGENDA_HIGHLIGHTS + containers::ARRAY_COUNT]),
        Point::keep(0xf28609, "4c 8d 87 a0 01 00 00 48 8b ce 48 8d 53 18 e8 c4 27 ef ff", "agenda highlight conditions and retained scope")
            .uses(const { &[AGENDA_HIGHLIGHTS, e::ACTIVE_SCOPE, highlights::MARK.rva()] }),
        Point::keep(0xf29030, "48 8b 0b 48 81 c1 e0 03 00 00", "agenda completion modifier set").uses(&[AGENDA_REWARD]),
        Point::keep(0xf29042, "48 c7 44 24 28 2d 2d 2d 00", "agenda reward without a country").uses(&[Tag::NONE.0 as usize]),
        Point::keep(0xf2905a, "ff 50 50", "agenda reward description").uses(&[STATIC_MODIFIER_DESCRIBE_SLOT]),
        Point::keep(0x7251d7, "48 8d 8f e0 03 00 00 e8 3d 98 9f ff 4c 8d 05 f6 d8 51 01 4c 89 01", "agenda reward modifier class")
            .uses(&[AGENDA_REWARD, classes::MODIFIER_SET]),
        Point::method(classes::MODIFIER_SET, STATIC_MODIFIER_DESCRIBE_SLOT, 0x8e7da0, "describe the agenda reward"),
        Point::keep(INTERACTION, "48 89 5c 24 18 48 89 74 24 20 48 89 54 24 10 55", "crown land interaction results"),
        Point::keep(0xf2732e, "89 45 98", "crown land share in interaction scope"),
        Point::keep(0xf27376, "89 45 9c 89 45 a0", "crown land share copies in interaction scope"),
        Point::keep(0xf273e7, "48 81 c1 b0 00 00 00", "crown land interaction effect block").uses(&[INTERACTION_EFFECT]),
        Point::keep(0xf27422, "ff 50 58", "describe crown land interaction effect").uses(&[DESCRIBE_SCALED]),
    ]
}
// Crown land lists the whole range. Each estate instead fills three slots
// from the visible, nonzero entries in its scaled loyalty set. Keep the
// original position when asking for an icon, even after skipping entries.
fn effects(m: &Memory, set: usize, estate: Option<Tag>) -> GResult<Box<[EstateEffect]>> {
    let modifiers = ModifierSet::from_addr(set).ok_or_else(|| "missing estate modifier set".to_string())?;
    let types = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "missing modifier types".to_string())?;
    let mut result = Vec::new();
    let scale = 1000i32;
    let zero = 0i32;
    let pairs = modifiers.pairs(m)?;
    for position in 0..containers::bounded(modifiers.count(m)?, 4096)? {
        let id = m.i32(pairs + position * ModifierSet::PAIR)?;
        if id == ModifierSet::NONE {
            continue;
        }
        let def = types.get(m, id as usize, 4096)?.ok_or_else(|| "invalid estate modifier type".to_string())?;
        if let Some(tag) = estate {
            if stats::HIDDEN.call(m, [def.addr(), tag.0 as usize])? as u8 != 0 {
                continue;
            }
            let mut value = 0i32;
            advisor_tips::ICON_VALUE.target().call(m, [set, (&raw mut value) as usize, position])?;
            if value == 0 {
                continue;
            }
        }
        let (_, description) =
            game_string::written(m, |out| DESCRIPTION.target().call(m, [set, out, id as usize, (&raw const scale) as usize, (&raw const zero) as usize, 0]))?;
        result.push(EstateEffect { text: text(description)?, texture: modifier_texture(m, set, position)? });
        if estate.is_some() && result.len() == 3 {
            break;
        }
    }
    Ok(result.into_boxed_slice())
}
fn crown_set(m: &Memory, share: i32) -> GResult<Option<usize>> {
    let db = e::CROWN_LAND.call(m, [])?;
    let first = m.ptr(db + containers::ARRAY_DATA)?;
    for i in 0..containers::bounded(m.i32(db + containers::ARRAY_COUNT)?, e::MOST)? {
        let at = first + i * RANGE;
        if (m.i32(at + START)?..m.i32(at + END)?).contains(&share) {
            return Ok(Some(at + MODIFIERS));
        }
    }
    Ok(None)
}

// The ownership and loyalty sets share the same description method. Scale
// an owned copy first, as the game rounds each modifier before formatting.
fn with_scaled<T>(m: &Memory, set: usize, scale: i32, read: impl FnOnce(usize) -> GResult<T>) -> GResult<T> {
    let mut copy = [0u64; ModifierSet::BASE_SIZE / 8];
    let at = copy.as_mut_ptr() as usize;
    COPY_SET.call(m, [at, set])?;
    let result = SCALE_SET.call(m, [at, (&raw const scale) as usize]).map_err(crate::Fail::from).and_then(|_| read(at));
    DESTROY_SET.call(m, [at])?;
    result
}

fn describe_scaled(m: &Memory, at: usize, tag: Tag) -> GResult<GameText> {
    let unit = 1000i32;
    let (_, description) =
        game_string::written(m, |out| m.call(m.vslot(at, DESCRIBE_SCALED)?, &[at, out, 0, 0, 0, tag.0 as usize, 0, (&raw const unit) as usize]))?;
    text(description)
}

fn ownership(m: &Memory, summary: &[u8]) -> GResult<GameText> {
    loc(m, c"ESTATE_OWNERSHIP_MOD", &[(c"MOD", summary)])
}

fn exact_percent(m: &Memory, land: i32) -> GResult<Vec<u8>> {
    let (_, mut result) = game_string::written(m, |out| SHARE.target().call(m, [out, (&raw const land) as usize]))?;
    result.push(b'%');
    Ok(result)
}

fn share_label(m: &Memory, land: i32) -> GResult<GameText> {
    localized(m, c"DEV_SHARE_VAL", [(c"VAL", Value::Fixed(land))])
}

fn share_tip(m: &Memory, tag: Tag, def: usize, entry: usize, name: &GameText, land: i32) -> GResult<Tip> {
    let main = loc(m, c"ESTATE_CONTROLS", &[(c"ESTATE", name.as_bytes()), (c"PERCENT", &exact_percent(m, land)?)])?;
    let influence =
        localized(m, c"ESTATE_OWNERSHIP_INFLUENCE", [(c"ESTATE", Value::Text(name.as_bytes())), (c"VALUE", Value::Fixed(m.i32(entry + LAND_INFLUENCE)?))])?;
    let summary = with_scaled(m, def + LAND_MODIFIERS, land / 100, |at| describe_scaled(m, at, tag))?;
    let detail = ownership(m, summary.as_bytes())?;
    Ok(Tip::new(main, text([influence.as_bytes(), detail.as_bytes()].concat())?))
}

fn slice(m: &Memory, def: usize, land: i32) -> GResult<Slice> {
    let mut color = [0u32; 4];
    for (index, channel) in color.iter_mut().enumerate() {
        *channel = m.u32(def + COLOR + index * size_of::<u32>())?;
    }
    Ok(Slice { weight: land / 1000, id: m.i32(def + COLOR_ID)?, color, flag: m.u8(def + FLAG)? })
}

fn meter(m: &Memory, entry: usize, write: GameFunction<2>) -> GResult<Tip> {
    let (main, delayed) = topbar::with_tooltip_aggregate(m, |out| write.call(m, [entry, out]).map(|_| ()))?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn interactions(m: &Memory, c: &Ctx, remaining: i32) -> GResult<Box<[Interaction]>> {
    let mut interactions = Vec::new();
    for (index, at) in e::interactions(m)?.into_iter().enumerate() {
        let key = game_string::key(m, at + e::INTERACTION_KEY)?;
        let name = local(m, &key)?;
        let (_, results) = game_string::written(m, |out| INTERACTION.call(m, [at, out, c.player.0 as usize]))?;
        // The eligibility check appends its reasons to this same string.
        let (can, main) = game_string::written(m, |out| {
            game_string::append_checked(m, out, &[b"\xa7Y", name.as_bytes(), b"\xa7!\n", &results, b"\n"].concat())?;
            e::CAN_INTERACT.call(m, [c.country.addr(), at, out])
        })?;
        let allowed = can as u8 != 0;
        let mut action = action(allowed, text(main)?, e::written_interaction(c.player, index))?;
        if allowed {
            let mut scope = conditions::Scope::new(m, c.player, 0)?;
            scope.set_crown_land_share(remaining);
            let scope_at = scope.address();
            let effect = at + INTERACTION_EFFECT;
            let describe = m.vslot(effect, DESCRIBE_SCALED)?;
            let (_, effect_bytes) =
                game_string::with_string(m, b"", |indent| game_string::written(m, |out| m.call(describe, &[effect, out, scope_at, 0, indent, 0, 0])))?;
            let title = loc(m, c"CONFIRM_CROWN_LAND_INTERACTION", &[(c"TITLE", name.as_bytes())])?;
            let body = loc(m, c"CONFIRM_CROWN_LAND_INTERACTION_DESC", &[(c"NAME", name.as_bytes()), (c"EFFECT", &effect_bytes)])?;
            action = action.confirmed_country_message(title, body);
        }
        interactions.push(Interaction { name, action, sprite: text(format!("GFX_{key}"))?, template: GameText::empty(), bar: None, center: false })
    }
    Ok(interactions.into_boxed_slice())
}

// Formatting the agenda resets the scope's cursors. Leave the live scope
// untouched, including when evaluating the province conditions separately.
fn agenda_tip(m: &Memory, active: usize) -> GResult<GameText> {
    let mut copy = [0u64; (e::ACTIVE_SCOPE + scope::SIZE) / 8];
    for offset in [e::ACTIVE_DEFINITION, e::ACTIVE_EXPIRES, e::ACTIVE_ESTATE] {
        copy[offset / 8] = m.u64(active + offset)?;
    }
    let at = copy.as_mut_ptr() as usize;
    SCOPE_COPY.call(m, [at + e::ACTIVE_SCOPE, active + e::ACTIVE_SCOPE])?;
    let result = game_string::written(m, |out| AGENDA.call(m, [at, out, 1]));
    conditions::SCOPE_DESTROY.call(m, [at + e::ACTIVE_SCOPE])?;
    text(result?.1)
}

fn agenda(m: &Memory, c: &Ctx) -> GResult<Option<Agenda>> {
    let active = m.ptr(c.country.addr() + e::ACTIVE_AGENDA)?;
    if active == 0 {
        return Ok(None);
    }
    let def = m.ptr(active + e::ACTIVE_DEFINITION)?;
    let estate = m.ptr(active + e::ACTIVE_ESTATE)?;
    if def == 0 || estate == 0 {
        return Err("missing active agenda definition or estate".to_string().into());
    }
    // The native page describes the reward even when there is no map
    // target. Requirements belong to the hover built by the agenda itself.
    Ok(Some(Agenda {
        key: text(game_string::read(m, def + e::AGENDA_KEY)?)?,
        expires: m.i32(active + e::ACTIVE_EXPIRES)?,
        icon: m.i32(estate + ICON)?,
        reward: text(topbar::describe(m, def + AGENDA_REWARD, Tag::NONE)?)?,
        tip: agenda_tip(m, active)?,
        targets: highlights::scoped(m, c, active + e::ACTIVE_SCOPE, def + AGENDA_HIGHLIGHTS)?,
    }))
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Estates> {
    let mut estates = Vec::new();
    let tag = c.player.0 as usize;
    let mut remaining = 100_000i32;
    for entry in e::entries(m, c.country)? {
        let def = entry.estate(m)?;
        let id = e::estate_index(m, def)?;
        let name = text(game_string::written(m, |out| NAME.call(m, [(&raw const def) as usize, out, tag]))?.1)?;
        let details = text(game_string::written(m, |out| DETAILS.call(m, [(&raw const def) as usize, out, tag]))?.1)?;
        let granted = entry.granted().ptr_values(m, e::MOST)?;
        let privileges = privileges::capture(m, c, entry, &name, id, &granted)?;
        let (limit, delayed) = game_string::written(m, |out| MAX_PRIVILEGES.call(m, [entry.addr(), tag, out]))?;
        let count = localized(m, c"PRIVILEGES_COUNT", [(c"NUM", Value::Integer(granted.len() as i32)), (c"MAX", Value::Integer(limit as i32))])?;
        let count_main = localized(
            m,
            c"PRIVILEGES_COUNT_DESC",
            [(c"ESTATE", Value::Text(name.as_bytes())), (c"NUM", Value::Integer(granted.len() as i32)), (c"MAX", Value::Integer(limit as i32))],
        )?;
        let land = entry.land(m)?;
        remaining = remaining.saturating_sub(land);
        let loyalty = entry.loyalty(m)?;
        let offset = if loyalty >= m.i32(m.at(LOYAL_THRESHOLD))? {
            LOYAL
        } else if loyalty >= m.i32(m.at(NEUTRAL_THRESHOLD))? {
            NEUTRAL
        } else {
            DISLOYAL
        };
        let mut scale = 0i32;
        let zero = 0i32;
        INFLUENCE_SCALE.target().call(m, [entry.addr(), (&raw mut scale) as usize, modifiers::values(m, c.country.addr())?, (&raw const zero) as usize])?;
        let (effects, modifier_tip) =
            with_scaled(m, def + offset, scale, |at| Ok((effects(m, at, Some(c.player))?, describe_scaled(m, at, c.player)?.into())))?;
        estates.push(Estate {
            effects,
            modifier_tip,
            id,
            icon: m.i32(def + ICON)?,
            slice: slice(m, def, land)?,
            name_tip: Tip::new(name.clone(), details),
            share_tip: share_tip(m, c.player, def, entry.addr(), &name, land)?,
            picker_subtitle: loc(m, c"PRIVILEGE_PICKER_SUB_TITLE", &[(c"ESTATE", name.as_bytes())])?,
            name,
            loyalty: text(game_string::written(m, |out| LOYALTY_TEXT.target().call(m, [entry.addr(), out]))?.1)?,
            loyalty_tip: meter(m, entry.addr(), LOYALTY)?,
            land: share_label(m, land)?,
            influence: text(game_string::written(m, |out| INFLUENCE_TEXT.target().call(m, [entry.addr(), out, tag]))?.1)?,
            influence_tip: meter(m, entry.addr(), INFLUENCE)?,
            count,
            count_tip: Tip::new(count_main, text(delayed)?),
            privileges,
        });
    }
    let set = crown_set(m, remaining)?;
    let main = loc(m, c"CROWN_CONTROLS", &[(c"PERCENT", &exact_percent(m, remaining)?)])?;
    let delayed;
    let summary;
    let effects: Box<[EstateEffect]> = if let Some(set) = set {
        summary = text(topbar::describe(m, set, c.player)?)?;
        delayed = ownership(m, summary.as_bytes())?;
        effects(m, set, None)?
    } else {
        delayed = GameText::empty();
        summary = local(m, "CROWN_LAND_NO_EFFECT_TOOLTIP")?;
        Box::new([EstateEffect { text: local(m, "CROWN_LAND_NO_EFFECT")?, texture: GameText::empty() }])
    };
    Ok(Estates {
        effects,
        has_crown_range: set.is_some(),
        modifier_tip: Tip::new(summary, local(m, "CROWN_LAND_LEVEL_DESC")?),
        crown: share_label(m, remaining)?,
        share_tip: Tip::new(main, delayed),
        slice: Slice { weight: remaining / 1000, id: CROWN_ID as i32, color: [1f32.to_bits(); 4], flag: 1 },
        manage: local(m, "MANAGE_ESTATE_PRIVILEGES")?,
        picker_title: local(m, "PRIVILEGE_PICKER_TITLE")?,
        agenda: agenda(m, c)?,
        agenda_title: local(m, "AGENDA_EXPLANATION_TOOLTIP")?,
        interactions: interactions(m, c, remaining)?,
        estates: estates.into_boxed_slice(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn agenda_uses_the_native_reward_and_evaluates_targets_on_a_private_scope() {
        use crate::{Country, CountryTable, NativeWorld, Province};
        use eu4_harmony_core_native::objects::{campaign::globals, Map};
        extern "C" fn copy(out: &mut u64, from: &u64) -> usize {
            *out = *from;
            0
        }
        extern "C" fn describe(_: usize, out: usize, a: usize, b: usize, c: usize, tag: usize, d: usize) -> usize {
            if [a, b, c, d] == [0; 4] && tag == Tag::NONE.0 as usize {
                unsafe { game_string::set_inline(out as *mut u8, b"\xa7G+5%\xa7!") };
            }
            out
        }
        extern "C" fn tip(active: usize, out: usize, accepted: usize) -> usize {
            let scope = unsafe { &mut *((active + e::ACTIVE_SCOPE) as *mut u64) };
            if *scope == 7 && accepted == 1 {
                unsafe { game_string::set_inline(out as *mut u8, b"details") };
            }
            *scope = 9;
            out
        }
        extern "C" fn mark(flags: usize, scope: &mut u64, trigger: &u64) -> usize {
            if *scope == 7 && *trigger == 8 && unsafe { *((flags + containers::ARRAY_COUNT) as *const i32) } == 4 {
                let bytes = unsafe { *((flags + containers::ARRAY_DATA) as *const *mut u8) };
                unsafe { std::ptr::copy_nonoverlapping([0u8, 4, 2, 4].as_ptr(), bytes, 4) };
            }
            *scope = 10;
            0
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        let m = image.memory();
        let first = 0x10000;
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first).u64(Map::PROVINCES + 8, first + (4 * Province::SIZE) as u64);
        let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first);
        image
            .u64(globals::MAP, map.at() as u64)
            .function(SCOPE_COPY.rva(), copy as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), destroy as *const ())
            .function(AGENDA.rva(), tip as *const ())
            .function(highlights::MARK.rva(), mark as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let class = Object::new(STATIC_MODIFIER_DESCRIBE_SLOT + 8).u64(STATIC_MODIFIER_DESCRIBE_SLOT, describe as *const () as u64);
        let def = Object::new(AGENDA_REWARD + 8).string(e::AGENDA_KEY, "task").points_to(AGENDA_REWARD, class).u64(AGENDA_HIGHLIGHTS, 8);
        let active = Object::new(e::ACTIVE_SCOPE + scope::SIZE)
            .u64(e::ACTIVE_DEFINITION, def.at() as u64)
            .i32(e::ACTIVE_EXPIRES, 99)
            .points_to(e::ACTIVE_ESTATE, Object::new(ICON + 4).i32(ICON, 5))
            .u64(e::ACTIVE_SCOPE, 7);
        let country = Object::new(e::ACTIVE_AGENDA + 8);
        let ctx = Ctx {
            player: Tag::NONE,
            world: NativeWorld::from_addr(world.at()).unwrap(),
            country: Country::from_addr(country.at()).unwrap(),
            countries: CountryTable::from_addr(1).unwrap(),
            date: 0,
        };
        assert!(agenda(m, &ctx).unwrap().is_none());
        country.set(e::ACTIVE_AGENDA, &active.at().to_ne_bytes());
        let empty = agenda(m, &ctx).unwrap().unwrap();
        assert!(empty.targets.is_empty());
        assert_eq!(empty.key.as_bytes(), b"task");
        assert_eq!(empty.reward.as_bytes(), b"\xa7G+5%\xa7!");
        assert_eq!(empty.tip.as_bytes(), b"details");
        assert_eq!((empty.icon, empty.expires), (5, 99));
        let count = AGENDA_HIGHLIGHTS + containers::ARRAY_COUNT;
        def.set(count, &1i32.to_ne_bytes());
        let page = agenda(m, &ctx).unwrap().unwrap();
        assert_eq!(*page.targets, [1, 3].map(|id| ProvinceId::new(id).unwrap()));
        assert_eq!(page.bytes(), empty.bytes() + 2 * size_of::<ProvinceId>());
        assert_eq!(m.u64(active.at() + e::ACTIVE_SCOPE).unwrap(), 7);
        def.set(count, &(-1i32).to_ne_bytes());
        assert!(agenda(m, &ctx).is_err());
    }

    #[test]
    fn loyalty_filters_hidden_and_zero_entries_without_renumbering_icons() {
        extern "C" fn hidden(def: usize, tag: u64) -> usize {
            let id = unsafe { *((def + ModifierType::INDEX) as *const i32) };
            usize::from(Tag(tag).valid() && id == 1)
        }
        extern "C" fn value(_: usize, out: &mut i32, position: usize) -> usize {
            *out = match position {
                0 => 50,
                1 => 0,
                _ => -50,
            };
            out as *mut i32 as usize
        }
        extern "C" fn key(out: usize, _: usize, value: &i32) -> usize {
            let name: &[u8] = if *value < 0 { b"negative" } else { b"positive" };
            unsafe { game_string::set_inline(out as *mut u8, name) };
            out
        }
        extern "C" fn line(_: usize, out: usize, id: usize, scale: &i32, _: usize, _: usize) -> usize {
            if id == 0 && *scale == 1000 {
                unsafe { game_string::set_inline(out as *mut u8, b"-0.05") };
            }
            out
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        let types = Object::new(3 * ModifierType::SIZE).i32(ModifierType::SIZE + ModifierType::INDEX, 1);
        image
            .u64(ModifierType::TYPES, types.at() as u64)
            .u64(ModifierType::TYPES + 8, (types.at() + 3 * ModifierType::SIZE) as u64)
            .function(stats::HIDDEN.rva(), hidden as *const ())
            .function(advisor_tips::ICON_VALUE.target().rva(), value as *const ())
            .function(advisor_tips::ICON_KEY.target().rva(), key as *const ())
            .function(DESCRIPTION.target().rva(), line as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let pairs = Object::new(3 * ModifierSet::PAIR).i32(0, 1).i32(ModifierSet::PAIR, 2);
        let set = Object::new(ModifierSet::BASE_SIZE).points_to(ModifierSet::PAIRS, pairs).i32(ModifierSet::COUNT, 3);
        let rows = effects(image.memory(), set.at(), Some(Tag(0x0100_0007_0041_5246))).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text.as_bytes(), b"-0.05");
        assert_eq!(rows[0].texture.as_bytes(), b"gfx/interface/ideas_EU4/negative.dds");
        assert_eq!(effects(image.memory(), set.at(), None).unwrap().len(), 3);
    }

    #[test]
    fn pie_weights_truncate_but_the_share_tooltip_keeps_thousandths() {
        extern "C" fn number(out: usize, value: &i32) -> usize {
            if *value == 25_227 {
                unsafe { game_string::set_inline(out as *mut u8, b"25.227") };
            }
            out
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(SHARE.target().rva(), number as *const ()).function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let def = Object::new(FLAG + 1).i32(COLOR_ID, 10).u8(FLAG, 1);
        let rgba = [0.25f32, 0.5, 0.75, 1.0].map(f32::to_bits);
        for (n, channel) in rgba.iter().enumerate() {
            def.set(COLOR + n * 4, &channel.to_le_bytes());
        }
        let share = 25_227;
        assert_eq!(slice(image.memory(), def.at(), share).unwrap(), Slice { weight: 25, id: 10, color: rgba, flag: 1 });
        assert_eq!(exact_percent(image.memory(), share).unwrap(), b"25.227%");
    }
}
