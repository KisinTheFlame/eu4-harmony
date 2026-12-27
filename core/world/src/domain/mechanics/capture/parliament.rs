//! Parliament strings, conditions and orders are resolved while the simulation
//! owns the debate, script scopes and seats.
use super::*;
use crate::{
    domain::{internal::tooltip::trim, mechanics::parliament::*, ConfirmPrompt},
    economy::{self, Value},
};
use eu4_harmony_core_native::objects::{campaign::functions::FIND_NAMED_ENTRY, RouteOptions};

static EXPAND: CheckedCall<4> = CheckedCall::direct(0x12c3f19, "e8 72 3d 43 ff", "Expand issue names in country scope");
static END_CHANCE: CheckedCall<2> = CheckedCall::direct(0x12c1d32, "e8 c9 6a 6a ff", "Monthly debate end chance");
static NEXT_DEBATE: CheckedCall<2> = CheckedCall::direct(0x12c20c8, "e8 a3 e9 69 ff", "End of the enacted issue");
static ENACTED_EFFECTS: CheckedCall<5> = CheckedCall::direct(0x12c20e1, "e8 9a 5a 6a ff", "Describe the enacted issue through its end date");
static DATE: CheckedCall<3> = CheckedCall::direct(0x12c04d4, "e8 57 53 42 ff", "Parliament tooltip date");
static ON_ACTIONS: CheckedCall<0> = CheckedCall::direct(0x12bff9f, "e8 3c 47 68 ff", "On actions for resetting a debate");
static RESET_EFFECTS: CheckedCall<3> = CheckedCall::direct(0x12c005e, "e8 1d 30 68 ff", "Describe debate reset effects");
static BRIBE_NAME: CheckedCall<3> = CheckedCall::direct(0x12c3493, "e8 98 6f 6a ff", "Parliament bribe button caption");
const ISSUE_SCRIPT: usize = 0xe0;
const ALLOW: usize = 0x2f8;
const EFFECT: usize = 0x78;
const FIRST_EFFECT: usize = 0x88;
const AFTER_EFFECTS: usize = 0x90;
const DESCRIBE: usize = 0x58;

pub(super) fn points() -> Vec<Point> {
    vec![
        EXPAND.point(),
        END_CHANCE.point(),
        NEXT_DEBATE.point(),
        ENACTED_EFFECTS.point(),
        DATE.point(),
        ON_ACTIONS.point(),
        RESET_EFFECTS.point(),
        BRIBE_NAME.point(),
        Point::keep(0x12c43de, "48 8b 88 e0 00 00 00 48 81 c1 f8 02 00 00", "Offered issue conditions").uses(&[ISSUE_SCRIPT, ALLOW]),
        Point::keep(0x12c2f46, "48 8b 81 90 00 00 00 48 2b 81 88 00 00 00", "Bribe effect range").uses(&[AFTER_EFFECTS, FIRST_EFFECT]),
        Point::keep(0x12c2f5e, "48 83 c1 78", "Seat bribe effect block").uses(&[EFFECT]),
        Point::keep(0x12c2f9d, "ff 50 58", "Describe the cost of bribing a seat").uses(&[DESCRIBE]),
    ]
}

fn issue_name(m: &Memory, scope: &mut Scope<'_>, issue: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| EXPAND.target().call(m, [scope.address(), out, issue + ISSUE_KEY, RouteOptions::NO_TAG as usize]))?.1)
}

fn effects(m: &Memory, scope: &mut Scope<'_>, issue: usize, actor: Tag) -> GResult<GameText> {
    text(game_string::written(m, |out| DEBATE_EFFECTS.call(m, [issue, out, actor.0 as usize, scope.address()]))?.1)
}

fn date(m: &Memory, day: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DATE.target().call(m, [&raw const day as usize, out, 0]))?.1)
}

fn percentage(value: i32) -> GResult<GameText> {
    text([b"\xa7Y".as_slice(), value.to_string().as_bytes(), b"%\xa7!"].concat())
}

// The tooltip always explains the eventual chance. The numeric field stays
// at zero through the last day of the minimum duration (0x12c1d25).
fn displayed_end_chance(today: i32, until: i32, chance: i32) -> GResult<GameText> {
    percentage(if today > until { chance } else { 0 })
}

fn chances(m: &Memory, today: i32, p: &mut Page, at: usize, issue: usize, seats: &[usize]) -> GResult<()> {
    let win = WIN.call(m, [at])? as i32;
    p.value = percentage(win)?;
    let mut backing = 0;
    for &seat in seats {
        backing += usize::from(m.u8(seat + SEAT_BACKS)? != 0);
    }
    let win_tip = format_text(
        m,
        c"PARLIAMENT_BACKING_PROG",
        &[(c"CHANCE", win.to_string().as_bytes()), (c"CURR", backing.to_string().as_bytes()), (c"TOTAL", seats.len().max(1).to_string().as_bytes())],
    )?;
    p.tips.push((Field::DebateWin, win_tip.into()));

    let mut until = 0i32;
    END.call(m, [at, &raw mut until as usize])?;
    let chance = END_CHANCE.target().call(m, [issue, p.actor.0 as usize])? as i32;
    p.secondary = displayed_end_chance(today, until, chance)?;
    let end_tip = economy::localized(
        m,
        c"PARLIAMENT_DEBATE_UNTIL",
        [
            (c"DATE", Value::Text(&date(m, until)?)),
            (c"CHANCE", Value::Integer(chance)),
            (c"PRESTIGE", Value::Text(m.i32(m.at(DEBATE_PRESTIGE))?.wrapping_neg().to_string().as_bytes())),
        ],
    )?;
    p.tips.push((Field::DebateEnd, text([b"\n".as_slice(), end_tip.as_bytes()].concat())?.into()));
    Ok(())
}

fn reset_effects(m: &Memory, actor: Tag) -> GResult<Vec<u8>> {
    let db = ON_ACTIONS.target().call(m, [])?;
    if db == 0 {
        return Ok(vec![]);
    }
    let script = game_string::with_string(m, b"on_parliament_debate_reset", |key| FIND_NAMED_ENTRY.call(m, [db, key]))?;
    if script == 0 {
        return Ok(vec![]);
    }
    Ok(game_string::written(m, |out| RESET_EFFECTS.target().call(m, [script, out, actor.0 as usize]))?.1)
}

fn reset_help(m: &Memory, effects: &[u8]) -> GResult<GameText> {
    if effects.is_empty() {
        return localized(m, "RESET_DEBATE_DELAYED");
    }
    let mut delayed = localized(m, "RESET_DEBATE_DELAYED_EFFECT")?.into_bytes();
    if !delayed.is_empty() && !delayed.ends_with(b"\n") {
        delayed.push(b'\n');
    }
    delayed.extend(effects);
    text(delayed)
}

fn reset(m: &Memory, p: &mut Page, at: usize, identity: &str, name: &GameText) -> GResult<()> {
    let (allowed, reason) = game_string::written(m, |out| CAN_RESET.call(m, [at, out]))?;
    p.can_reset = p.debating && allowed as u8 != 0;
    let main = localized(m, "RESET_DEBATE")?;
    let choice = if p.can_reset {
        let effects = reset_effects(m, p.actor)?;
        let tip = Tip::new(main, reset_help(m, &effects)?);
        let mut choice = p.choice(identity, true, tip, written_reset(p.actor))?;
        choice.prompt = Some(ConfirmPrompt {
            title: localized(m, "CONFIRM_RESET_DEBATE")?,
            body: economy::localized(m, c"CONFIRM_RESET_DEBATE_DESC", [(c"ISSUE", Value::Text(name.as_bytes())), (c"EFFECTS", Value::Text(&effects))])?,
        });
        choice
    } else {
        Choice { tooltip: main, delayed: text(reason)?, ..Choice::default() }
    };
    p.actions.push((Action::ResetDebate, choice));
    Ok(())
}

fn picker(m: &Memory, p: &mut Page, at: usize, name: &[u8], next: i32) -> GResult<()> {
    p.can_start = CAN_START.call(m, [at])? as u8 != 0;
    if !p.can_start {
        let blocked = format_text(m, c"NEXT_DEBATE_ALLOWED", &[(c"NAME", name), (c"DATE", &date(m, next)?)])?;
        p.tips.push((Field::StartDebate, blocked.into()));
        return Ok(());
    }
    let delayed = economy::localized(
        m,
        c"START_DEBATE_TOOLTIP_DELAYED",
        [(c"YEARS", Value::Integer(m.i32(m.at(DEBATE_YEARS))?)), (c"PRESTIGE", Value::Integer(m.i32(m.at(DEBATE_PRESTIGE))?))],
    )?;
    p.tips.push((Field::StartDebate, Tip::new(localized(m, "START_DEBATE_TOOLTIP")?, delayed)));
    p.parliament.picker_title = format_text(m, c"PARL_ISSUE_TITLE", &[(c"NAME", name)])?;
    for (i, entry) in offered(m, at)?.into_iter().enumerate() {
        let key = game_string::key(m, entry + ISSUE_KEY)?;
        let script = m.ptr(entry + ISSUE_SCRIPT)?;
        if script == 0 {
            continue;
        }
        let mut scope = Scope::new(m, p.actor, 0)?;
        let mut row = Row::new(Group::Issues, i as u64, issue_name(m, &mut scope, entry)?);
        row.detail = effects(m, &mut scope, entry, p.actor)?;
        let mut scope = Scope::new(m, p.actor, 0)?;
        let may = scope.holds(script + ALLOW)?;
        let mut scope = Scope::new(m, p.actor, 0)?;
        let help = trim(m, &scope.formatted_lines(script + ALLOW)?)?;
        row.choice = p.choice(&key, may, help, written_debate(p.actor, &key))?;
        p.rows.push(row);
    }
    Ok(())
}

fn bribe_effects(m: &Memory, script: usize, actor: Tag, id: u32) -> GResult<GameText> {
    if m.ptr(script + FIRST_EFFECT)? == m.ptr(script + AFTER_EFFECTS)? {
        return Ok(GameText::empty());
    }
    let (_from, mut scope) = Scope::with_province_from(m, actor, id)?;
    let effect = script + EFFECT;
    let describe = m.vslot(effect, DESCRIBE)?;
    let mut prefix = game_string::empty();
    let (_, lines) = game_string::written(m, |out| m.call(describe, &[effect, out, scope.address(), 0, prefix.as_mut_ptr() as usize, 0, 0]))?;
    text([trim(m, &lines)?.as_bytes(), b"\n"].concat())
}

fn seat(m: &Memory, p: &mut Page, at: usize, debate: &str) -> GResult<()> {
    let Some(province) = Province::from_addr(m.ptr(at + SEAT_PROVINCE)?) else { return Ok(()) };
    let id = province.id(m)? as u32;
    let name = match province.geometry(m)? {
        Some(g) => text(game_string::read(m, g.addr() + ProvinceGeometry::NAME)?)?,
        None => number(id)?,
    };
    let mut row = Row::new(Group::Seats, u64::from(id), name);
    row.applicable = p.debating;
    row.selected = m.u8(at + SEAT_BACKS)? != 0;
    let status = localized(m, if row.selected { "SEAT_PRO_ISSUE" } else { "SEAT_AGAINST_ISSUE" })?;
    row.tips.push((Field::SeatBacking, status.clone().into()));
    if row.applicable {
        let bribe = seat_bribe(m, at)?;
        if bribe != 0 {
            row.value = text(game_string::written(m, |out| BRIBE_NAME.target().call(m, [bribe, out, p.actor.0 as usize]))?.1)?;
        }
        if row.selected {
            row.choice.tooltip = status;
        } else if bribe != 0 {
            let key = game_string::key(m, bribe + BRIBE_KEY)?;
            let script = m.ptr(bribe + BRIBE_SCRIPT)?;
            if script != 0 {
                let (_from, mut scope) = Scope::with_province_from(m, p.actor, id)?;
                let may = scope.holds(script)?;
                let main = economy::localized(m, c"SEAT_BRIBE2", [(c"NAME", Value::Text(row.name.as_bytes()))])?;
                let tip = Tip::new(main, bribe_effects(m, script, p.actor, id)?);
                row.choice = p.choice(&format!("{debate}/{key}"), may, tip, written_bribe(p.actor, id))?;
            }
        }
    }
    p.rows.push(row);
    Ok(())
}

pub(super) fn read(m: &Memory, ctx: &World, c: Country, p: &mut Page) -> GResult<()> {
    let at = m.ptr(c.addr() + PARLIAMENT)?;
    if at == 0 {
        p.actions.push((Action::ResetDebate, Choice::default()));
        return Ok(());
    }
    let seats = containers::array(m, at + SEATS, 4096)?;
    let name = game_string::written(m, |out| strip::PARLIAMENT_NAME.call(m, [at, out]))?.1;
    p.growth = format_text(m, c"PARL_NUM_SEATS", &[(c"NAME", &name), (c"NUM", seats.len().to_string().as_bytes())])?;
    let adjective = game_string::read(m, POSSESSIVE.call(m, [&raw const p.actor.0 as usize])?)?;
    p.breakdown = format_text(m, c"PARL_TITLE_TEXT", &[(c"NAME", &name), (c"ADJ", &adjective)])?;

    let mut next = 0i32;
    NEXT_DEBATE.target().call(m, [at, &raw mut next as usize])?;
    let enacted = m.ptr(at + ENACTED)?;
    p.enacted = enacted != 0;
    if p.enacted {
        let mut scope = Scope::new(m, p.actor, 0)?;
        let title = issue_name(m, &mut scope, enacted)?;
        p.parliament.enacted_title = format_text(m, c"PARLIAMENT_ENACTED_ISSUE_TITLE", &[(c"NAME", title.as_bytes())])?;
        p.parliament.enacted_effect =
            text(game_string::written(m, |out| ENACTED_EFFECTS.target().call(m, [enacted, out, p.actor.0 as usize, scope.address(), next as usize]))?.1)?;
    }

    let mut identity = String::new();
    let mut title = GameText::empty();
    if let Some(key) = debating(m, at)? {
        p.debating = true;
        let debate = m.ptr(at + DEBATE)?;
        identity = format!("{key}/{}", m.i32(debate + DEBATE_START)?);
        let issue = m.ptr(debate + DEBATE_ISSUE)?;
        let mut scope = Scope::new(m, p.actor, 0)?;
        title = issue_name(m, &mut scope, issue)?;
        p.title = format_text(m, c"PARLIAMENT_CURRENT_ISSUE_TITLE", &[(c"NAME", title.as_bytes())])?;
        p.description = effects(m, &mut scope, issue, p.actor)?;
        chances(m, ctx.date, p, at, issue, &seats)?;
    } else if m.ptr(at + DEBATE)? == 0 {
        picker(m, p, at, &name, next)?;
    }
    reset(m, p, at, &identity, &title)?;
    for seat_at in seats {
        seat(m, p, seat_at, &identity)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    const FRA: Tag = Tag(0x0100_0001_0041_5246);

    #[test]
    fn debate_chance_stays_zero_through_the_minimum_duration() {
        assert_eq!(displayed_end_chance(99, 100, 12).unwrap().as_bytes(), b"\xa7Y0%\xa7!");
        assert_eq!(displayed_end_chance(100, 100, 12).unwrap().as_bytes(), b"\xa7Y0%\xa7!");
        assert_eq!(displayed_end_chance(101, 100, 12).unwrap().as_bytes(), b"\xa7Y12%\xa7!");
        assert_eq!(percentage(100).unwrap().as_bytes(), b"\xa7Y100%\xa7!");
    }

    extern "C" fn localize(out: *mut u8, key: *const std::ffi::c_char, args: usize, count: usize) -> usize {
        // The game lookup takes a terminated key and a contiguous value array.
        let value: &[u8] = match unsafe { CStr::from_ptr(key) }.to_bytes() {
            b"RESET_DEBATE" => b"reset".as_slice(),
            b"RESET_DEBATE_DELAYED" => b"again",
            b"RESET_DEBATE_DELAYED_EFFECT" => b"cost",
            b"SEAT_PRO_ISSUE" => b"pro",
            b"SEAT_AGAINST_ISSUE" => b"against",
            b"SEAT_BRIBE2" if count == 1 => unsafe { game_string::text((args + game_string::VALUE_TEXT) as *const u8) },
            b"CONFIRM_RESET_DEBATE" => b"confirm",
            b"CONFIRM_RESET_DEBATE_DESC" if count == 2 => {
                let first = args + game_string::VALUE_TEXT;
                if unsafe { game_string::text(first as *const u8) } == b"trade"
                    && unsafe { game_string::text((first + game_string::VALUE) as *const u8) }.is_empty()
                {
                    b"trade?"
                } else {
                    b""
                }
            }
            _ => b"",
        };
        unsafe { game_string::set_inline(out, value) };
        out as usize
    }

    extern "C" fn allow(at: usize, out: *mut u8) -> usize {
        if at == 0 {
            unsafe { game_string::set_inline(out, b"cooldown") };
        }
        at
    }

    extern "C" fn empty() -> usize {
        0
    }

    fn image() -> Image {
        let image = Image::new();
        image
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), empty as *const ())
            .function(game_string::VALUE_NEW.rva(), empty as *const ())
            .function(game_string::VALUE_DESTROY.rva(), empty as *const ());
        image
    }

    #[test]
    fn a_seat_keeps_its_bribe_caption_after_supporting_the_issue_but_loses_the_order() {
        extern "C" fn caption(_: usize, out: *mut u8, actor: usize) -> usize {
            if actor == FRA.0 as usize {
                unsafe { game_string::set_inline(out, b"caption") };
            }
            out as usize
        }
        extern "C" fn yes() -> usize {
            1
        }
        let image = image();
        let bribe = Object::new(BRIBE).string(BRIBE_KEY, "tax").points_to(BRIBE_SCRIPT, Object::new(AFTER_EFFECTS + 8));
        image
            .u64(BRIBES + containers::ARRAY_DATA, bribe.at() as u64)
            .i32(BRIBES + containers::ARRAY_COUNT, 1)
            .function(BRIBE_NAME.target().rva(), caption as *const ())
            .function(conditions::SCOPE.rva(), empty as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), empty as *const ())
            .function(conditions::EVALUATE.rva(), yes as *const ());
        let province = Object::new(Province::GEOMETRY + 8)
            .i32(Province::ID, 183)
            .points_to(Province::GEOMETRY, Object::new(ProvinceGeometry::NAME + game_string::OBJECT).string(ProvinceGeometry::NAME, "Paris"));
        let at = Object::new(SEAT_BACKS + 1).points_to(SEAT_PROVINCE, province).points_to(SEAT_BRIBE, bribe);
        let mut p = Page::new(Window::Parliament, FRA);
        seat(image.memory(), &mut p, at.at(), "").unwrap();
        p.debating = true;
        seat(image.memory(), &mut p, at.at(), "trade/1").unwrap();
        at.set(SEAT_BACKS, &[1]);
        seat(image.memory(), &mut p, at.at(), "trade/1").unwrap();
        let [idle, opposed, supporting] = p.rows.as_slice() else { panic!("missing seats") };
        assert!(!idle.applicable);
        assert!(opposed.applicable && !opposed.selected && opposed.choice.command.is_some());
        assert_eq!(opposed.choice.tooltip.as_bytes(), b"Paris");
        assert_eq!(opposed.tips[0].1.main.as_bytes(), b"against");
        assert!(supporting.applicable && supporting.selected && supporting.choice.command.is_none());
        assert_eq!(supporting.choice.tooltip.as_bytes(), b"pro");
        assert_eq!(supporting.value, opposed.value);
        assert_eq!(supporting.value.as_bytes(), b"caption");
    }

    #[test]
    fn reset_requires_a_current_debate_and_confirming_the_same_issue_and_start_date() {
        let image = image();
        image.function(CAN_RESET.rva(), allow as *const ()).function(ON_ACTIONS.target().rva(), empty as *const ());
        let m = image.memory();
        assert_eq!(reset_help(m, b"\xa7R-1\xa7!").unwrap().as_bytes(), b"cost\n\xa7R-1\xa7!");
        let make = |debating, allowed: bool, identity: &str| {
            let mut p = Page::new(Window::Parliament, FRA);
            p.debating = debating;
            reset(m, &mut p, usize::from(allowed), identity, &text("trade").unwrap()).unwrap();
            p
        };
        let page = make(true, true, "trade/1");
        let [(Action::ResetDebate, choice)] = page.actions.as_slice() else { panic!("missing reset") };
        let order = choice.command.as_ref().unwrap();
        assert_eq!(order.written.as_bytes(), br#"reset_debate_command={ country="FRA" }"#);
        let prompt = choice.prompt.as_ref().unwrap();
        assert_eq!(prompt.title.as_bytes(), b"confirm");
        assert_eq!(prompt.body.as_bytes(), b"trade?");
        assert_eq!(choice.delayed.as_bytes(), b"again");
        assert!(order.current(&page));
        assert!(!order.current(&make(true, true, "trade/2")));
        assert!(!order.current(&make(true, true, "tax/1")));
        for disabled in [make(false, true, "trade/1"), make(true, false, "trade/1")] {
            assert!(!disabled.can_reset);
            assert!(disabled.actions[0].1.prompt.is_none());
            assert!(!order.current(&disabled));
        }
        assert_eq!(make(true, false, "trade/1").actions[0].1.delayed.as_bytes(), b"cooldown");
    }
}
