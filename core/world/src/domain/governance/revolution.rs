//! Publish the Revolution controls together. The target and the legality of
//! either order can change between showing the page and executing the click.
use super::*;
use crate::{
    commands::{movement::SETTING, write, Block},
    domain::{
        development,
        dialogs::hover::topbar::{describe, with_tooltip_aggregate},
        internal::expansion::PROVOKE_DLC,
        mechanics::REVOLUTION,
        CheckedCall,
    },
    economy::{localized, Value, STATIC_MODIFIER_DESCRIBE_SLOT},
};
use eu4_harmony_core_native::objects::campaign::{
    functions::{COUNTRY_NAME, FIND_NAMED_ENTRY, STATIC_MODIFIERS},
    globals::ON_ACTION_MANAGER as ON_ACTIONS,
};

const SPREAD_ACTIVE: usize = 0x28;
const REVOLUTIONARY_DEVELOPMENT: usize = 0xe30;
const TARGET_MODIFIER: usize = 0xbc0;
const SCORE: usize = 0x233de28;
const EMBRACE_CLASS: usize = 0x1c38ff0;
const CLAIM_CLASS: usize = 0x1c39098;
const MEMBERS_CLASS: usize = 0x1c38490;
static REVOLUTIONARY: CheckedCall<1> = CheckedCall::direct(0xf36493, "e8 38 27 49 ff", "Revolutionary government");
static EMBRACE: CheckedCall<3> = CheckedCall::direct(0xf364fb, "e8 40 47 b5 ff", "Can embrace the Revolution");
static SHOW_CLAIM: CheckedCall<2> = CheckedCall::direct(0xf36718, "e8 23 4f b5 ff", "Show claim to the Revolution");
static CAN_CLAIM: CheckedCall<3> = CheckedCall::direct(0xf36729, "e8 a2 4f b5 ff", "Can claim the Revolution");
static SPREAD_TIP: CheckedCall<3> = CheckedCall::direct(0xf3c6c1, "e8 6a 5a 46 00", "Embrace the Revolution tooltip");
static BAR_TIP: CheckedCall<3> = CheckedCall::direct(0xf3c687, "e8 14 58 46 00", "Revolution spread progress tooltip");

pub(super) fn points() -> Vec<Point> {
    vec![
        REVOLUTIONARY.point(),
        EMBRACE.point(),
        SHOW_CLAIM.point(),
        CAN_CLAIM.point(),
        SPREAD_TIP.point(),
        BAR_TIP.point(),
        Point::keep(0xf364b1, "48 8b 91 70 74 00 00 48 8b 0a 48 c1 e9 20 66 44 3b c1", "Revolution manager and target country index").uses(&[REVOLUTION]),
        Point::keep(0xf364cd, "48 8d 0d 70 9a 40 01", "Emperor DLC for revolution spread").uses(&[PROVOKE_DLC]),
        Point::keep(0xf364e8, "80 78 28 00", "Active revolution spread").uses(&[SPREAD_ACTIVE]),
        Point::keep(0xf365c3, "49 63 8d 30 0e 00 00 4d 63 85 1c 0e 00 00", "Revolutionary and total development")
            .uses(&[REVOLUTIONARY_DEVELOPMENT, development::DEVELOPMENT]),
        Point::keep(0x13a21e8, "48 8b 1d 79 9b 08 01", "On actions for embracing the Revolution").uses(&[ON_ACTIONS]),
        Point::keep(0xf3d2fa, "48 8b 88 c0 0b 00 00", "Revolution target static modifier").uses(&[TARGET_MODIFIER]),
        Point::keep(0xf3d321, "ff 50 50", "Describe Revolution target benefits").uses(&[STATIC_MODIFIER_DESCRIBE_SLOT]),
        Point::keep(0xf3d368, "8b 05 ba 0a 40 01", "Revolution target score bonus").uses(&[SCORE]),
        Point::keep(0xf39863, "c7 40 44 49 3a 00 00", "Embrace revolution command token"),
        Point::keep(0xf39933, "c7 40 44 7e 3a 00 00", "Claim revolution target command token"),
        Point::keep(0xf39872, "48 89 48 50 48 8d 0d 73 f7 cf 00", "Embrace revolution command class and country").uses(&[EMBRACE_CLASS]),
        Point::keep(0xf39942, "48 89 48 50 48 8d 0d 4b f7 cf 00", "Claim revolution target command class and country").uses(&[CLAIM_CLASS]),
        Point::method(EMBRACE_CLASS, 0x10, 0xc11a0, "Write embrace revolution command members"),
        Point::method(CLAIM_CLASS, 0x10, 0xc11a0, "Write claim revolution target command members"),
        Point::keep(0xc11b5, "48 8d 05 d4 72 b7 01", "Single country command members class").uses(&[MEMBERS_CLASS]),
        Point::keep(0xc11c9, "ba a9 2a 00 00 48 8d 43 50", "Write members for the country at command offset 0x50"),
        Point::method(MEMBERS_CLASS, 0x10, 0xc8ce0, "Write the single country command member"),
        Point::keep(0xc8ced, "ba e6 00 00 00 48 8b 08", "Write the country under the dummy key"),
        Point::keep(0xc8d10, "e8 7b f0 63 01", "Quote the Revolution command country tag"),
    ]
}

values! {
    Revolution {
        spread: Option<RevolutionSpread>,
        claim: Option<Action>,
        target_tip: Tip,
        player_tip: Option<Tip>,
    }
    target: Option<Tag>,
}
values! {
    RevolutionSpread {
        embrace: Action,
        bar: PowerBar,
    }
    revolutionary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolutionOrder {
    Embrace,
    Claim { target: Option<Tag> },
}

impl RevolutionOrder {
    fn written(self, actor: Tag) -> String {
        let key = match self {
            Self::Embrace => "embrace_revolution",
            Self::Claim { .. } => "claim_revolution_target",
        };
        write(key, Block::new().block("members", Block::new().tag("dummy", actor.letters())))
    }
}

fn target(m: &Memory, manager: usize) -> GResult<Option<Tag>> {
    // The first eight bytes are the tag. The tree at +0x10 records countries
    // that may no longer embrace the Revolution.
    let tag = Tag(m.u64(manager)?);
    Ok(tag.normal().then_some(tag))
}

fn active(m: &Memory, manager: usize) -> GResult<bool> {
    Ok(SETTING.call(m, [m.at(PROVOKE_DLC)])? as u8 != 0 && m.u8(manager + SPREAD_ACTIVE)? != 0)
}

pub(super) fn order(m: &Memory, c: &Ctx, order: RevolutionOrder) -> GResult<Option<String>> {
    let Some(manager) = c.world.revolution(m)? else { return Ok(None) };
    let manager = manager.addr();
    let country = c.country.addr();
    let allowed = match order {
        RevolutionOrder::Embrace => active(m, manager)? && EMBRACE.target().call(m, [manager, country, 0])? as u8 != 0,
        RevolutionOrder::Claim { target: displayed } => {
            displayed == target(m, manager)?
                && SHOW_CLAIM.target().call(m, [manager, country])? as u8 != 0
                && CAN_CLAIM.target().call(m, [manager, country, 0])? as u8 != 0
        }
    };
    Ok(allowed.then(|| order.written(c.player)))
}

fn percent(affected: i32, total: i32) -> i32 {
    let ratio = (i64::from(affected) * 1000).checked_div(i64::from(total)).unwrap_or(-1) as i32;
    ratio.wrapping_mul(100) / 1000
}

fn spread(m: &Memory, manager: usize, country: usize) -> GResult<RevolutionSpread> {
    let tooltip = |writer: &CheckedCall<3>| -> GResult<Tip> {
        let (main, delayed) = with_tooltip_aggregate(m, |out| writer.target().call(m, [out, manager, country]).map(|_| ()))?;
        Ok(Tip::new(text(main)?, text(delayed)?))
    };
    let enabled = EMBRACE.target().call(m, [manager, country, 0])? as u8 != 0;
    // The native writer appends EMBRACE_REVOL_HAS_EFFE, but dereferences
    // the lookup result even if a mod removed the on action.
    let scripts = m.ptr(m.at(ON_ACTIONS))?;
    let tip = if scripts != 0 && game_string::with_string(m, b"on_embrace_revolution", |key| FIND_NAMED_ENTRY.call(m, [scripts, key]))? != 0 {
        tooltip(&SPREAD_TIP)?
    } else {
        text(game_string::written(m, |out| EMBRACE.target().call(m, [manager, country, out]))?.1)?.into()
    };
    Ok(RevolutionSpread {
        embrace: Action::new(enabled, tip, Command::Revolution(RevolutionOrder::Embrace)),
        bar: PowerBar { percent: percent(m.i32(country + REVOLUTIONARY_DEVELOPMENT)?, m.i32(country + development::DEVELOPMENT)?), tip: tooltip(&BAR_TIP)? },
        revolutionary: REVOLUTIONARY.target().call(m, [country])? as u8 != 0,
    })
}

fn claim(m: &Memory, manager: usize, country: usize, target: Option<Tag>, info: &GameText) -> GResult<Option<Action>> {
    if SHOW_CLAIM.target().call(m, [manager, country])? as u8 == 0 {
        return Ok(None);
    }
    let enabled = CAN_CLAIM.target().call(m, [manager, country, 0])? as u8 != 0;
    let (_, mut main) = game_string::written(m, |out| {
        game_string::localize_into(m, out, c"CLAIM_REVOLUTION_BUTTON_TITLE".as_ptr() as usize, 0, 0)?;
        CAN_CLAIM.target().call(m, [manager, country, out])
    })?;
    main.push(b'\n');
    main.extend(info.as_bytes());
    Ok(Some(Action::new(enabled, text(main)?, Command::Revolution(RevolutionOrder::Claim { target }))))
}

fn player_tip(m: &Memory, score: i32, effects: &[u8]) -> GResult<Tip> {
    let title = local(m, "TRIGGER_REVOLUTION_TARGET")?;
    let description = localized(m, c"REVOLUTION_TARGET_DESC", [(c"SCORE", Value::Fixed(score))])?;
    let following = local(m, "FOLLOWING_EFFECTS")?;
    Ok(text([b"\xa7Y", title.as_bytes(), b"\xa7!\n", description.as_bytes(), b"\n", following.as_bytes(), b"\n", effects].concat())?.into())
}

// A mod may supply a separate shield and its own heading. Vanilla has only
// the player's target icon and the panel button strip's country tooltip.
fn target_tip(m: &Memory, target: Option<Tag>, info: &GameText) -> GResult<Tip> {
    let heading = if let Some(tag) = target {
        let name = game_string::read(m, COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?)?;
        if game_string::unformatted(m, "CURRENT_REVOLUTION_TARGET")?.is_empty() {
            loc(m, c"REVOLUTION_IS_TAKING_PLACE", &[(c"WHERE", &name)])?
        } else {
            loc(m, c"CURRENT_REVOLUTION_TARGET", &[(c"COUNTRY", &name), (c"TARGET", &name)])?
        }
    } else if game_string::unformatted(m, "NO_REVOLUTION_TARGET_TT")?.is_empty() {
        local(m, "THERE_IS_NOT_A_REVOLUTIONARY_TARGET_IN_THE_WORLD")?
    } else {
        local(m, "NO_REVOLUTION_TARGET_TT")?
    };
    Ok(lines(&[heading.as_bytes(), info.as_bytes()])?.into())
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Revolution> {
    let Some(manager) = c.world.revolution(m)? else {
        return Ok(Revolution { spread: None, claim: None, target_tip: Tip::default(), player_tip: None, target: None });
    };
    let manager = manager.addr();
    let country = c.country.addr();
    let target = target(m, manager)?;
    let score = m.i32(m.at(SCORE))?;
    let modifier = m.ptr(STATIC_MODIFIERS.call(m, [])? + TARGET_MODIFIER)?;
    let effects = describe(m, modifier, Tag::NONE)?;
    let info = localized(m, c"REVOLUTION_TARGET_INFO", [(c"SCORE", Value::Fixed(score)), (c"EFFECT", Value::Text(&effects))])?;
    Ok(Revolution {
        spread: active(m, manager)?.then(|| spread(m, manager, country)).transpose()?,
        claim: claim(m, manager, country, target, &info)?,
        target_tip: target_tip(m, target, &info)?,
        player_tip: target.filter(|t| t.index() == c.player.index()).map(|_| player_tip(m, score, &effects)).transpose()?,
        target,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Country, CountryTable, NativeWorld};
    use eu4_harmony_core_native::test_image::{Image, Object};

    const FRA: Tag = Tag(0x0100_0007_0041_5246);
    const ENG: Tag = Tag(0x0100_0008_0047_4e45);

    extern "C" fn yes() -> usize {
        1
    }

    extern "C" fn no() -> usize {
        0
    }

    extern "C" fn allowed(_: usize, _: usize, out: usize) -> usize {
        usize::from(out == 0)
    }

    #[test]
    fn orders_require_current_eligibility_and_the_displayed_claim_target() {
        let image = Image::new();
        image
            .function(SETTING.rva(), yes as *const ())
            .function(EMBRACE.target().rva(), allowed as *const ())
            .function(SHOW_CLAIM.target().rva(), yes as *const ())
            .function(CAN_CLAIM.target().rva(), allowed as *const ());
        let m = image.memory();
        let world = Object::new(REVOLUTION + 8);
        let manager = Object::new(SPREAD_ACTIVE + 8).u64(0, ENG.0).u8(SPREAD_ACTIVE + 1, 1);
        let country = Object::new(8);
        let table = Object::new(8);
        let c = Ctx {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            player: FRA,
            country: Country::from_addr(country.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
        };
        let embrace = || order(m, &c, RevolutionOrder::Embrace).unwrap();
        let claim = |target| order(m, &c, RevolutionOrder::Claim { target }).unwrap();
        assert!(embrace().is_none() && claim(None).is_none());
        assert_eq!(capture(m, &c).unwrap().bytes(), 0);
        world.set(REVOLUTION, &manager.at().to_le_bytes());
        assert!(embrace().is_none());
        manager.set(SPREAD_ACTIVE, &[1]);
        assert_eq!(embrace().unwrap(), r#"embrace_revolution={ members={ dummy="FRA" } }"#);
        image.function(SETTING.rva(), no as *const ());
        assert!(embrace().is_none());
        image.function(SETTING.rva(), yes as *const ()).function(EMBRACE.target().rva(), no as *const ());
        assert!(embrace().is_none());
        assert_eq!(claim(Some(ENG)).unwrap(), r#"claim_revolution_target={ members={ dummy="FRA" } }"#);
        manager.set(0, &Tag::NONE.0.to_le_bytes());
        assert!(claim(Some(ENG)).is_none());
        assert!(claim(None).is_some());
        image.function(SHOW_CLAIM.target().rva(), no as *const ());
        assert!(claim(None).is_none());
        image.function(SHOW_CLAIM.target().rva(), yes as *const ()).function(CAN_CLAIM.target().rva(), no as *const ());
        assert!(claim(None).is_none());
    }

    #[test]
    fn spread_without_an_on_action_keeps_the_reason_and_both_parts_of_the_bar_tip() {
        extern "C" fn reason(_: usize, _: usize, out: *mut u8) -> usize {
            if out.is_null() {
                return 0;
            }
            unsafe { game_string::set_inline(out, b"reason") };
            1
        }
        extern "C" fn bar(out: *mut u8, _: usize, _: usize) -> usize {
            unsafe {
                game_string::set_inline(out, b"progress");
                game_string::set_inline(out.add(game_string::OBJECT), b"delayed");
            }
            out as usize
        }
        let image = Image::new();
        image
            .u64(ON_ACTIONS, 0)
            .function(EMBRACE.target().rva(), reason as *const ())
            .function(BAR_TIP.target().rva(), bar as *const ())
            .function(REVOLUTIONARY.target().rva(), yes as *const ())
            .function(game_string::DESTROY_AT.rva(), no as *const ());
        let country = Object::new(REVOLUTIONARY_DEVELOPMENT + 4).i32(REVOLUTIONARY_DEVELOPMENT, 3_000_000).i32(development::DEVELOPMENT, 9_000_000);
        let manager = Object::new(8);
        let s = spread(image.memory(), manager.at(), country.at()).unwrap();
        assert!(!s.embrace.enabled);
        assert_eq!(s.embrace.tooltip.as_bytes(), b"reason");
        assert!(s.embrace.delayed.is_empty());
        assert!(s.revolutionary);
        assert_eq!(s.bar.percent, 33);
        assert_eq!(s.bar.tip.main.as_bytes(), b"progress");
        assert_eq!(s.bar.tip.delayed.as_bytes(), b"delayed");
        assert_eq!(s.bytes(), 6 + 8 + 7);
        assert_eq!(percent(1, 0), 0);
    }

    #[test]
    fn claim_appends_to_the_localized_title_even_when_disabled() {
        extern "C" fn title(out: *mut u8, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            if unsafe { std::ffi::CStr::from_ptr(key) } == c"CLAIM_REVOLUTION_BUTTON_TITLE" {
                unsafe { game_string::set_inline(out, b"title\n") };
            }
            out as usize
        }
        extern "C" fn reason(_: usize, _: usize, out: *mut u8) -> usize {
            if out.is_null() {
                return 0;
            }
            if unsafe { game_string::text(out) } == b"title\n" {
                unsafe { game_string::set_inline(out, b"title\nreason") };
            }
            1
        }
        let image = Image::new();
        image
            .function(game_string::LOCALIZE_AT.rva(), title as *const ())
            .function(game_string::DESTROY_AT.rva(), no as *const ())
            .function(SHOW_CLAIM.target().rva(), yes as *const ())
            .function(CAN_CLAIM.target().rva(), reason as *const ());
        let m = image.memory();
        let info = text(b"benefits").unwrap();
        let action = claim(m, 1, 2, Some(ENG), &info).unwrap().unwrap();
        assert_eq!(action.tooltip.as_bytes(), b"title\nreason\nbenefits");
        assert!(!action.enabled);
        assert_eq!(action.command, Command::Revolution(RevolutionOrder::Claim { target: Some(ENG) }));
        assert!(action.confirm.is_none());
        image.function(SHOW_CLAIM.target().rva(), no as *const ());
        assert!(claim(m, 1, 2, Some(ENG), &info).unwrap().is_none());
    }
}
