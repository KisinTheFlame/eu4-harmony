use super::{estates as e, *};
use crate::{conditions, domain::CheckedCall, modifiers, thousandths};
use eu4_harmony_core_native::containers;

const PRIVILEGE_SPRITE: usize = 0x38;
const ICON: usize = 0x34;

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
// The picker formats benefits and penalties against a copy of the
// country scope. Do not execute the separate on-grant/on-revoke effects.
static PRIVILEGE_MODIFIERS: CheckedCall<5> = CheckedCall::direct(0x1096214, "e8 e7 4a 69 ff", "privilege modifiers for the picker");
static DESCRIPTION: CheckedCall<6> = CheckedCall::direct(0xf2934b, "e8 20 d9 9b ff", "format one crown land modifier");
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
        PRIVILEGE_MODIFIERS.point(),
        Point::keep(0xf25d7f, "48 83 c2 38 ff 90 b0 02 00 00", "estate privilege sprite").uses(&[PRIVILEGE_SPRITE]),
    ]
}
fn effects(m: &Memory, set: usize, scale: i32) -> GResult<Box<[GameText]>> {
    let mut result = Vec::new();
    let zero = 0i32;
    for (id, value) in modifiers::pairs(m, set)? {
        if i64::from(value) * i64::from(scale) / 1000 == 0 {
            continue;
        }
        let (_, description) =
            game_string::written(m, |out| DESCRIPTION.target().call(m, [set, out, id as usize, (&raw const scale) as usize, (&raw const zero) as usize, 0]))?;
        result.push(text(description)?);
    }
    Ok(result.into_boxed_slice())
}
fn crown_effects(m: &Memory, share: i32) -> GResult<Box<[GameText]>> {
    let db = e::CROWN_LAND.call(m, [])?;
    let first = m.ptr(db + containers::ARRAY_DATA)?;
    for i in 0..containers::bounded(m.i32(db + containers::ARRAY_COUNT)?, e::MOST)? {
        let at = first + i * RANGE;
        if (m.i32(at + START)?..m.i32(at + END)?).contains(&share) {
            return effects(m, at + MODIFIERS, 1000);
        }
    }
    Ok(Box::new([]))
}

fn percent(value: i32) -> GResult<GameText> {
    text(format!("{:.1}%", thousandths(value)))
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Estates> {
    let mut estates = Vec::new();
    let tag = c.player.0;
    let mut remaining = 100_000i32;
    for entry in e::entries(m, c.country)? {
        let def = entry.estate(m)?;
        let id = e::estate_index(m, def)?;
        let name = local(m, &game_string::key(m, def + e::ESTATE_KEY)?)?;
        let granted = entry.granted().ptr_values(m, e::MOST)?;
        let mut privileges = Vec::new();
        for at in containers::array(m, def + e::ESTATE_PRIVILEGES, e::MOST)? {
            let has = granted.contains(&at);
            if !has && !conditions::holds(m, at + e::IS_VALID, c.player, 0)? {
                continue;
            }
            let index = e::privilege_index(m, at)?;
            let key = CString::new(game_string::key(m, at + e::PRIVILEGE_KEY)?).map_err(|_| "invalid privilege key".to_string())?;
            let label = text(game_string::localized_with(m, key.as_ptr() as usize, &[(c"ESTATE_NAME", name.as_bytes())])?)?;
            let cmd = e::written(if has { "revoke_privilege" } else { "grant_privilege" }, c.player, id, index);
            let mut scope = conditions::Scope::new(m, c.player, 0)?;
            let (_, summary) = game_string::written(m, |out| PRIVILEGE_MODIFIERS.target().call(m, [at, out, scope.address(), entry.addr(), 0]))?;
            let effects = text(summary)?;
            let description = lines(&[label.as_bytes(), effects.as_bytes()])?;
            let action = check(
                m,
                |out| {
                    if has {
                        e::CAN_REVOKE.call(m, [entry.addr(), tag as usize, at, 0, out])
                    } else {
                        e::CAN_GRANT.call(m, [entry.addr(), (&raw const tag) as usize, at, out])
                    }
                },
                &description,
                cmd,
            )?;
            let sprite = text(game_string::read(m, at + PRIVILEGE_SPRITE)?)?;
            privileges.push(Privilege { id: index, sprite, effects, name: label, granted: has, action });
        }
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
        estates.push(Estate {
            effects: effects(m, def + offset, scale)?,
            id,
            icon: m.i32(def + ICON)?,
            name,
            loyalty: percent(loyalty)?,
            land: percent(land)?,
            influence: percent(e::influence(m, c.country, entry)?)?,
            count: text(granted.len().to_string())?,
            privileges: privileges.into_boxed_slice(),
        });
    }
    let mut interactions = Vec::new();
    for (index, at) in e::interactions(m)?.into_iter().enumerate() {
        let key = game_string::key(m, at + e::INTERACTION_KEY)?;
        let name = local(m, &key)?;
        let action = check(m, |out| e::CAN_INTERACT.call(m, [c.country.addr(), at, out]), &name, e::written_interaction(c.player, index))?;
        interactions.push(Interaction { name, action, sprite: text(format!("GFX_{key}"))?, template: GameText::empty(), bar: None })
    }
    let active = m.ptr(c.country.addr() + e::ACTIVE_AGENDA)?;
    let mut requirements = GameText::empty();
    let mut agenda_icon = None;
    let agenda = if active == 0 {
        GameText::empty()
    } else {
        let def = m.ptr(active + e::ACTIVE_DEFINITION)?;
        let estate = m.ptr(active + e::ACTIVE_ESTATE)?;
        if def == 0 || estate == 0 {
            return Err("missing active agenda definition or estate".to_string().into());
        }
        agenda_icon = Some(m.i32(estate + ICON)?);
        let mut scope = conditions::Scope::copy(m, active + e::ACTIVE_SCOPE)?;
        requirements = text(scope.formatted_lines(def + e::AGENDA_REQUIREMENTS)?)?;
        local(m, &game_string::key(m, def + e::AGENDA_KEY)?)?
    };
    Ok(Estates {
        effects: crown_effects(m, remaining)?,
        crown: percent(remaining)?,
        agenda,
        agenda_icon,
        requirements,
        interactions: interactions.into_boxed_slice(),
        estates: estates.into_boxed_slice(),
    })
}
