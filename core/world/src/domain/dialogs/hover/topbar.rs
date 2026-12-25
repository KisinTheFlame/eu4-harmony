//! Native country formatters run with the world on the simulation thread.
use super::*;
use crate::{
    domain::{bar, mechanics},
    economy::{FORMAT_MODIFIER_BREAKDOWN, STATIC_MODIFIER_DESCRIBE_SLOT},
    envoys::{self, Kind},
    modifiers,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::objects::{CountryModifiers, RouteOptions};
use std::ffi::CStr;

pub(in crate::domain) const CASH_TOOLTIP: GameFunction<2> = GameFunction::at(0x333750);
pub(in crate::domain) const MANPOWER_TOOLTIP: GameFunction<2> = GameFunction::at(0x335a40);
pub(in crate::domain) const SAILORS_TOOLTIP: GameFunction<2> = GameFunction::at(0x334350);
const PRESTIGE_TOOLTIP: GameFunction<2> = GameFunction::at(0x336d00);
const CORRUPTION_TOOLTIP: GameFunction<2> = GameFunction::at(0x325120);
const POWER_GAIN_TOOLTIP: GameFunction<3> = GameFunction::at(0x37f830);
pub(in crate::domain) const LEGITIMACY: GameFunction<3> = GameFunction::at(0xb86de0);
const LEGITIMACY_DETAILS: GameFunction<3> = GameFunction::at(0xb874f0);
pub(in crate::domain) const UNITY: GameFunction<3> = GameFunction::at(0xb88230);
const UNITY_DETAILS: GameFunction<3> = GameFunction::at(0xb88710);
pub(in crate::domain) const TRADITION: GameFunction<3> = GameFunction::at(0xb877f0);
const TRADITION_DETAILS: GameFunction<3> = GameFunction::at(0xb87cd0);
pub(in crate::domain) const DEVOTION: GameFunction<3> = GameFunction::at(0xb87d00);
const DEVOTION_DETAILS: GameFunction<3> = GameFunction::at(0xb87fd0);
pub(in crate::domain) const MERITOCRACY: GameFunction<3> = GameFunction::at(0xb88a70);
const MERITOCRACY_DETAILS: GameFunction<3> = GameFunction::at(0xb88d30);
const PROJECTION: GameFunction<3> = GameFunction::at(0x3cf480);
const SCORE_FACTORS: GameFunction<3> = GameFunction::at(0x3bfb30);
const SCORE_DETAILS: GameFunction<2> = GameFunction::at(0x3bf630);
const ENVOY_TOTAL: GameFunction<6> = GameFunction::at(0xb88fe0);
const ENVOY_STATUS: GameFunction<2> = GameFunction::at(0x6ff650);
const GREAT_POWER: GameFunction<4> = GameFunction::at(0x7cf8b0);
pub(in crate::domain) const REFORM_PROGRESS: GameFunction<2> = GameFunction::at(0x40c090);

const PROJECTION_MODIFIER: usize = 0x4268;
const PROJECTION_BONUS: usize = 0xb90;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(CASH_TOOLTIP, "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", "Treasury tooltip"),
        Point::keep(MANPOWER_TOOLTIP, "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", "Manpower tooltip"),
        Point::keep(SAILORS_TOOLTIP, "48 8b c4 48 89 50 10 48 89 48 08 55 53 56 57 41", "Sailors tooltip"),
        Point::keep(PRESTIGE_TOOLTIP, "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", "Prestige tooltip"),
        Point::keep(CORRUPTION_TOOLTIP, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "Corruption tooltip"),
        Point::keep(POWER_GAIN_TOOLTIP, "48 89 5c 24 20 48 89 54 24 10 55 56 57 41 54 41", "Monthly power tooltip"),
        Point::keep(LEGITIMACY, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 54 41", "Legitimacy tooltip"),
        Point::keep(LEGITIMACY_DETAILS, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "Legitimacy details tooltip"),
        Point::keep(UNITY, "48 89 5c 24 08 48 89 74 24 18 55 57 41 56 48 8d", "Horde unity tooltip"),
        Point::keep(UNITY_DETAILS, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 55", "Horde unity details tooltip"),
        Point::keep(TRADITION, "44 88 44 24 18 48 89 4c 24 08 55 53 56 57 41 54", "Republican tradition tooltip"),
        Point::keep(TRADITION_DETAILS, "40 53 48 83 ec 20 45 33 c9 48 8d 15 80 4f 16 01", "Republican tradition details tooltip"),
        Point::keep(DEVOTION, "48 89 5c 24 20 44 88 44 24 18 48 89 4c 24 08 55", "Devotion tooltip"),
        Point::keep(DEVOTION_DETAILS, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "Devotion details tooltip"),
        Point::keep(MERITOCRACY, "48 89 4c 24 08 55 53 56 57 41 56 48 8d 6c 24 f0", "Meritocracy tooltip"),
        Point::keep(MERITOCRACY_DETAILS, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 48", "Meritocracy details tooltip"),
        Point::keep(PROJECTION, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 54 41", "Power projection tooltip"),
        Point::keep(SCORE_FACTORS, "4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Score factors tooltip"),
        Point::keep(SCORE_DETAILS, "48 89 5c 24 18 48 89 54 24 10 57 48 81 ec 90 00", "Score details tooltip"),
        Point::keep(ENVOY_TOTAL, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 48", "Envoy availability tooltip"),
        Point::keep(ENVOY_STATUS, "40 53 48 83 ec 20 41 b8 2d 2d 2d 00 48 8b da e8", "Envoy assignment tooltip"),
        Point::keep(GREAT_POWER, "48 89 5c 24 08 44 88 4c 24 20 4c 89 44 24 18 55", "Great power ranking tooltip"),
        Point::keep(REFORM_PROGRESS, "48 89 5c 24 18 48 89 74 24 20 48 89 54 24 10 55", "Government reform progress tooltip"),
        Point::keep(0xb7c8f0, "48 05 88 04 00 00", "Stability modifier").uses(&[CountryModifiers::STABILITY]),
        Point::keep(0xb7c910, "48 05 08 06 00 00", "Positive stability modifier").uses(&[CountryModifiers::POSITIVE_STABILITY]),
        Point::keep(0xb7c930, "48 05 c8 06 00 00", "Negative stability modifier").uses(&[CountryModifiers::NEGATIVE_STABILITY]),
        Point::keep(0xb7c950, "48 05 68 42 00 00", "Power projection modifier").uses(&[PROJECTION_MODIFIER]),
        Point::keep(0xb83015, "48 8d 88 90 0b 00 00", "Power projection threshold modifier").uses(&[PROJECTION_BONUS]),
    ]
}

// Corruption replaces the first live string and appends to the second.
// The other formatters construct both strings in place.
#[repr(C, align(16))]
struct TooltipAggregate {
    main: [usize; game_string::OBJECT / 8],
    delayed: [usize; game_string::OBJECT / 8],
    flags: u32,
    tail: [u8; 12],
}
impl Default for TooltipAggregate {
    fn default() -> Self {
        Self { main: game_string::empty(), delayed: game_string::empty(), flags: 0x0100_0001, tail: [0; 12] }
    }
}
pub(in crate::domain) fn with_tooltip_aggregate(m: &Memory, f: impl FnOnce(usize) -> Result<()>) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut tooltip = TooltipAggregate::default();
    let addr = std::ptr::from_mut(&mut tooltip) as usize;
    let second = addr + game_string::OBJECT;
    let result = f(addr).and_then(|()| Ok((game_string::read(m, addr)?, game_string::read(m, second)?)));
    let first_destroy = game_string::destroy_checked(m, addr);
    let second_destroy = game_string::destroy_checked(m, second);
    first_destroy?;
    second_destroy?;
    result
}

pub(in crate::domain) fn describe(m: &Memory, at: usize, tag: Tag) -> Result<Vec<u8>> {
    let method = m.vslot(at, STATIC_MODIFIER_DESCRIBE_SLOT)?;
    Ok(game_string::written(m, |out| m.call(method, &[at, out, 0, 0, 0, tag.0 as usize, 0]))?.1)
}

fn stability(m: &Memory, c: Country, tag: Tag) -> GResult<Snapshot> {
    let mut main = game_string::unformatted(m, "STAB_IRO")?;
    main.extend(game_string::unformatted(m, "STAB_DRO")?);
    let mut delayed = Vec::new();
    let value = c.stability(m)?;
    if value != 0 {
        let mods = modifiers::of_country(m, c.addr())?;
        delayed.extend(game_string::unformatted(m, "STAB_CURRENT_EFFECTS")?);
        delayed.push(b'\n');
        delayed.extend(describe(m, mods + CountryModifiers::STABILITY, tag)?);
        if !delayed.ends_with(b"\n") {
            delayed.push(b'\n');
        }
        let offset = if value > 0 { CountryModifiers::POSITIVE_STABILITY } else { CountryModifiers::NEGATIVE_STABILITY };
        delayed.extend(describe(m, mods + offset, tag)?);
    }
    answer(main, delayed)
}

fn projection(m: &Memory, c: Country) -> GResult<Snapshot> {
    let mut raw = 0i32;
    let mut title = game_string::unformatted(m, "POWER_PROJ_IRO")?;
    title.push(b'\n');
    let (_, main) = game_string::written(m, |out| {
        game_string::append_checked(m, out, &title)?;
        PROJECTION.call(m, [c.addr(), std::ptr::from_mut(&mut raw) as usize, out])
    })?;
    let mut delayed = game_string::unformatted(m, "POWER_PROJ_DRO")?;
    let none = Tag(RouteOptions::NO_TAG);
    if raw > 0 {
        let mods = modifiers::of_country(m, c.addr())?;
        delayed.push(b'\n');
        delayed.extend(describe(m, mods + PROJECTION_MODIFIER, none)?);
        delayed.push(b'\n');
    }
    let threshold = |key: &CStr, param: &CStr, value: &[u8]| game_string::localized_with(m, key.as_ptr() as usize, &[(param, value)]);
    if raw < 25_000 {
        delayed.push(b'\n');
        delayed.extend(threshold(c"EXTRA_BONUS_GOOD_SMALL", c"MAX", b"25")?);
    } else {
        delayed.extend(threshold(c"EXTRA_BONUS_GOOD_SMALL_FACT", c"VAL", b"25")?);
    }
    let db = functions::STATIC_MODIFIERS.call(m, [])?;
    if db != 0 {
        let bonus = m.ptr(db + PROJECTION_BONUS)?;
        if bonus != 0 {
            delayed.extend(describe(m, bonus, none)?);
        }
    }
    delayed.push(b'\n');
    if raw < 50_000 {
        delayed.push(b'\n');
        delayed.extend(threshold(c"EXTRA_BONUS_GOOD", c"MAX", b"50")?);
    } else {
        delayed.extend(threshold(c"EXTRA_BONUS_GOOD_FACT", c"VAL", b"50")?);
        delayed.push(b'\n');
        delayed.extend(threshold(c"POWERPROJ_GOOD", c"MAX", b"50")?);
    }
    delayed.extend_from_slice(b"\n\n");
    delayed.extend(game_string::unformatted(m, "POWERPROJ_HOWTO_GAIN")?);
    answer(main, delayed)
}

fn envoy(m: &Memory, c: Country, kind: Kind) -> GResult<Snapshot> {
    let (key, id) = match kind {
        Kind::Colonist => (c"SETTLER_IRO", 0x1f),
        Kind::Missionary => (c"MISSIONARY_IRO", 0x20),
        Kind::Merchant => (c"MERCHANT_IRO", 0x21),
        Kind::Diplomat => (c"DIPLOMAT_IRO", 0x22),
    };
    let count = envoys::count(m, c, kind)?;
    let (_, main) = game_string::written(m, |out| {
        ENVOY_TOTAL.call(
            m,
            [
                out,
                key.as_ptr() as usize,
                c"CURRENT".as_ptr() as usize,
                std::ptr::from_ref(&count.free) as usize,
                c"TOTAL".as_ptr() as usize,
                std::ptr::from_ref(&count.total) as usize,
            ],
        )
    })?;
    let all = envoys::all(m, c.addr(), kind)?;
    if kind == Kind::Colonist && all.is_empty() {
        return answer(main, game_string::unformatted(m, "NO_SETTLER_IRO")?);
    }
    let values = modifiers::values(m, c.addr())?;
    let scale = 1000i32;
    let (_, mut delayed) = game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, id, std::ptr::from_ref(&scale) as usize, 0, 0]))?;
    if kind != Kind::Merchant {
        delayed.extend_from_slice(b"------------\n");
        for envoy in all {
            delayed.extend(game_string::written(m, |out| ENVOY_STATUS.call(m, [envoy, out]))?.1);
            delayed.push(b'\n');
        }
    }
    answer(main, delayed)
}

fn power(m: &Memory, c: Country, kind: usize) -> GResult<Snapshot> {
    let (_, main) = game_string::written(m, |out| POWER_GAIN_TOOLTIP.call(m, [c.addr(), out, kind]))?;
    let cap = bar::POWER_CAP.target().call(m, [c.addr(), kind])? as i32;
    answer(main, game_string::localized_with(m, c"MAX_POWER_STORE".as_ptr() as usize, &[(c"MAX", cap.to_string().as_bytes())])?)
}

pub(super) fn read(m: &Memory, ctx: &World, name: &str) -> GResult<Option<Snapshot>> {
    let tag = ctx.player.seen_as();
    if name == "current_age_button" {
        let (main, delayed) = mechanics::current_age_tooltip(m, ctx)?;
        return answer(main, delayed).map(Some);
    }
    if name == "player_shield" {
        let main = game_string::unformatted(m, "OPEN_COUNTRY_VIEW")?;
        let delayed = if tag.normal() {
            let c = crate::country(m, ctx, tag)?;
            game_string::written(m, |out| RANK_TEXT.target().call(m, [c.addr(), out, 1]))?.1
        } else {
            vec![]
        };
        return answer(main, delayed).map(Some);
    }
    let resolve_country = || -> GResult<Country> {
        if tag.valid() && tag.index() >= 0 {
            crate::country(m, ctx, tag)
        } else {
            ctx.countries.get(m, 0)?.ok_or_else(|| "missing dummy country".to_string().into())
        }
    };
    let field = match name {
        "PlayerNationText" if tag.normal() => return answer(country_name(m, ctx, tag)?.into_bytes(), vec![]).map(Some),
        "great_power_button" if tag.normal() => {
            let mut main = game_string::unformatted(m, "OPEN_GP_VIEW")?;
            let at = m.ptr(ctx.world.addr() + mechanics::POWERS)?;
            if at != 0 {
                main.push(b'\n');
                main.extend(game_string::written(m, |out| GREAT_POWER.call(m, [at, out, tag.0 as usize, 1]))?.1);
            }
            return answer(main, vec![]).map(Some);
        }
        "government_reforms_button" if tag.normal() => {
            let c = crate::country(m, ctx, tag)?;
            let mut delayed = game_string::unformatted(m, "GOTO_GOVERNMENT_REFORM_VIEW_DESC")?;
            delayed.extend_from_slice(b"\n\n");
            delayed.extend(game_string::written(m, |out| REFORM_PROGRESS.call(m, [c.addr(), out]))?.1);
            return answer(game_string::unformatted(m, "GOTO_GOVERNMENT_REFORM_VIEW")?, delayed).map(Some);
        }
        "text_score_rank" => {
            let c = resolve_country()?;
            let mut score = 0i32;
            bar::SCORE.target().call(m, [c.addr(), std::ptr::from_mut(&mut score) as usize])?;
            let main = if score > 0 { game_string::unformatted(m, "SCORE_RANK_IRO")? } else { vec![] };
            return answer(main, vec![]).map(Some);
        }
        _ => match name.strip_prefix("icon_").or_else(|| name.strip_prefix("text_")) {
            Some(field) => field,
            None => return Ok(None),
        },
    };
    let aggregate = |f: GameFunction<2>| -> GResult<Snapshot> {
        let c = resolve_country()?;
        let (main, delayed) = with_tooltip_aggregate(m, |out| f.call(m, [c.addr(), out]).map(|_| ()))?;
        answer(main, delayed)
    };
    let pair = |first, second| {
        let get = |f: GameFunction<3>| game_string::written(m, |out| f.call(m, [out, tag.0 as usize, 0])).map(|(_, bytes)| bytes);
        answer(get(first)?, get(second)?)
    };
    let tip = match field {
        "gold" => aggregate(CASH_TOOLTIP),
        "manpower" => aggregate(MANPOWER_TOOLTIP),
        "sailors" => aggregate(SAILORS_TOOLTIP),
        "prestige" => aggregate(PRESTIGE_TOOLTIP),
        "corruption" => aggregate(CORRUPTION_TOOLTIP),
        "stability" => {
            let c = resolve_country()?;
            stability(m, c, c.tag(m)?)
        }
        "powerprojection" => projection(m, resolve_country()?),
        "score" => {
            let c = resolve_country()?.addr();
            let mut scratch = 0i32;
            let (_, mut main) = game_string::written(m, |out| SCORE_FACTORS.call(m, [c, std::ptr::from_mut(&mut scratch) as usize, out]))?;
            main.push(b'\n');
            main.extend(game_string::written(m, |out| SCORE_DETAILS.call(m, [c, out]))?.1);
            answer(main, vec![])
        }
        _ if !tag.normal() => return Ok(None),
        "leg" => pair(LEGITIMACY, LEGITIMACY_DETAILS),
        "unity" => pair(UNITY, UNITY_DETAILS),
        "rep" => pair(TRADITION, TRADITION_DETAILS),
        "dev" => pair(DEVOTION, DEVOTION_DETAILS),
        "meritocracy" => pair(MERITOCRACY, MERITOCRACY_DETAILS),
        "ADM" => power(m, resolve_country()?, 0),
        "DIP" => power(m, resolve_country()?, 1),
        "MIL" => power(m, resolve_country()?, 2),
        "missionary" => envoy(m, resolve_country()?, Kind::Missionary),
        "diplomat" => envoy(m, resolve_country()?, Kind::Diplomat),
        "merchant" => envoy(m, resolve_country()?, Kind::Merchant),
        "settler" => envoy(m, resolve_country()?, Kind::Colonist),
        _ => return Ok(None),
    };
    tip.map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_strings_are_destroyed_when_the_formatter_fails() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn destroy(_at: usize) -> usize {
            CALLS.fetch_add(1, Ordering::Relaxed);
            0
        }
        let image = eu4_harmony_core_native::test_image::Image::new();
        image.function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let err = with_tooltip_aggregate(image.memory(), |_| Err("formatter failed".into())).unwrap_err();
        assert_eq!(err, "formatter failed");
        assert_eq!(CALLS.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn aggregate_starts_with_two_live_inline_strings() {
        let tip = TooltipAggregate::default();
        assert_eq!(size_of::<TooltipAggregate>(), 0x50);
        assert_eq!(align_of::<TooltipAggregate>(), 16);
        assert_eq!(std::mem::offset_of!(TooltipAggregate, delayed), 0x20);
        assert_eq!(std::mem::offset_of!(TooltipAggregate, flags), 0x40);
        assert_eq!(tip.main, [0, 0, 0, 15]);
        assert_eq!(tip.delayed, tip.main);
        assert_eq!(tip.flags, 0x0100_0001);
        assert_eq!(tip.tail, [0; 12]);
    }
}
