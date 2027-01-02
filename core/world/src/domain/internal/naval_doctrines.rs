use super::{localized, text, Choice, Entry};
use crate::domain::internal::ChoiceExt;
use crate::{
    commands::{write, Block},
    domain::{development::INNOVATION_ACTIVE, CheckedCall, Tip},
    economy::{
        ensure_paragraph_break, localized as format_text, GameText,
        Value::{Fixed, Integer, Text},
    },
    Ctx, GResult, Tag,
};
pub use eu4_harmony_core_domain::internal::naval_doctrines::Chooser;
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// The naval doctrines' database: its getter, which makes it on first use;
/// a game array of the doctrines.
pub const DOCTRINES: GameFunction<0> = GameFunction::at(0x918190);
/// `(doctrine, tag, reasons or null) -> bool`: whether the country of the
/// tag may select the doctrine, its `can_select`, writing the failing lines
/// into the `std::string` reasons when not null.
pub const CAN_SELECT: GameFunction<3> = GameFunction::at(0x9192c0);
/// `(country, out, doctrine) -> out`: what selecting the doctrine costs the
/// country, i32 thousandths of a ducat: its `cost` for each sailor of the
/// country's navy.
pub const COST: GameFunction<3> = GameFunction::at(0x409c70);
/// `(country, out, null) -> out`: the country's naval force limit, i32
/// thousandths.
pub const FORCE_LIMIT: GameFunction<3> = GameFunction::at(0x348000);
/// The least naval force limit the view opens the list at, a define, i32
/// (`NAVAL_DOCTRINE_MIN_FORCE_LIMIT`).
pub const LEAST_FORCE_LIMIT: usize = 0x233db0c;
/// A doctrine's content key, a `std::string`, which is also its name's
/// localisation key.
pub const KEY: usize = 0x278;
/// A doctrine's cost for each sailor, i32 thousandths of a ducat.
pub const SAILOR_COST: usize = 0x29c;
/// The country's doctrine, a pointer; null while it has none.
pub const DOCTRINE: usize = 0x9a60;
pub const MOST: usize = 1_000;
const ICON: usize = 0x298;
const ADD_EFFECT: usize = 0x200;
const REMOVE_EFFECT: usize = 0x238;
const FIRST: usize = 0x10;
const END: usize = 0x18;
static DLC: CheckedCall<1> = CheckedCall::direct(0xfb1c69, "e8 02 e0 11 ff", "Check access to naval doctrines");
static NAME: CheckedCall<2> = CheckedCall::direct(0xfb8b5f, "e8 0c 01 96 ff", "Naval doctrine name");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0xfb8bb0, "e8 fb 00 96 ff", "Naval doctrine description");
static MODIFIERS: CheckedCall<2> = CheckedCall::direct(0xfb8bd3, "e8 58 02 96 ff", "Naval doctrine modifiers");
static SAILORS: CheckedCall<2> = CheckedCall::direct(0xfbd48c, "e8 7f cb 44 ff", "Sailors used to calculate naval doctrine cost");

pub fn points() -> Vec<Point> {
    vec![
        DLC.point(),
        NAME.point(),
        DESCRIPTION.point(),
        MODIFIERS.point(),
        SAILORS.point(),
        Point::keep(0xfb1c62, "48 8d 0d cf e2 38 01", "Naval doctrine availability").uses(&[INNOVATION_ACTIVE]),
        Point::keep(0xfb1cb7, "8b 91 98 02 00 00 ff c2", "Current naval doctrine icon").uses(&[ICON]),
        Point::keep(0xfbcd9d, "8b 90 98 02 00 00", "Naval doctrine selection icon").uses(&[ICON]),
        Point::keep(0xfbd22e, "48 81 c1 00 02 00 00", "Selecting a naval doctrine").uses(&[ADD_EFFECT]),
        Point::keep(0xfbd34c, "48 81 c1 38 02 00 00", "Removing a naval doctrine").uses(&[REMOVE_EFFECT]),
        Point::keep(0xfbd188, "48 8b 81 18 02 00 00 48 2b 81 10 02 00 00 48 83 f8 08", "Naval doctrine selection effects")
            .uses(&[ADD_EFFECT + FIRST, ADD_EFFECT + END]),
        Point::keep(0xfbd2a6, "48 8b 81 50 02 00 00 48 2b 81 48 02 00 00 48 83 f8 08", "Naval doctrine removal effects")
            .uses(&[REMOVE_EFFECT + FIRST, REMOVE_EFFECT + END]),
        Point::keep(DOCTRINES, "48 83 ec 28 48 8b 05 c5 3b b1 01", "naval doctrines database"),
        // The database's lookup by key compares each doctrine's key.
        Point::keep(0x918246usize, "48 8d 8e 78 02 00 00", "naval doctrine key").uses(&[KEY]),
        Point::keep(CAN_SELECT, "48 8b c4 48 89 58 08 48 89 70 18 55 57 41 56 48 8d 68 88 48 81 ec 60 01 00 00", "naval doctrine can_select"),
        Point::keep(COST, "48 89 5c 24 10 48 89 7c 24 18 4c 89 74 24 20 41 57 48 83 ec 20", "naval doctrine cost"),
        Point::keep(0x409d03usize, "49 63 8f 9c 02 00 00", "naval doctrine sailor cost").uses(&[SAILOR_COST]),
        // The command's check: the doctrine is not the country's own.
        Point::keep(0xc5f9dusize, "49 8b 89 60 9a 00 00", "country's naval doctrine").uses(&[DOCTRINE]),
        Point::keep(FORCE_LIMIT, "48 89 5c 24 08 57 48 83 ec 20 49 8b d8 48 8b fa 48 81 c1 c0 28 00 00", "naval force limit"),
        // The view opens the list at the least force limit, rounded.
        Point::keep(0xfb1c82usize, "e8 79 63 39 ff 48 8b c8 e8 d1 0b 76 00 3b 05 77 be 38 01", "naval doctrine least force limit").uses(&[LEAST_FORCE_LIMIT]),
        // The command's data, written as members: the key, then the tag.
        Point::keep(0xc5f63usize, "48 8b 5f 70", "naval doctrine command's country"),
        Point::keep(0xc15e9usize, "ba a9 2a 00 00", "naval doctrine command's members"),
    ]
}

/// The doctrines of the game's database, in its order.
pub fn doctrines(m: &Memory) -> GResult<Vec<usize>> {
    Ok(containers::array(m, DOCTRINES.call(m, [])?, MOST)?)
}

/// An i32 a function of the game's writes into the place it is given.
pub fn written(m: &Memory, function: GameFunction<3>, country_at: usize, it: usize) -> GResult<i32> {
    let mut out = 0i32;
    function.call(m, [country_at, &mut out as *mut i32 as usize, it])?;
    Ok(out)
}

/// The force limit as the view rounds it, to the nearest whole ship.
pub fn whole(thousandths: i32) -> i32 {
    if thousandths < 0 {
        (thousandths - 500) / 1000
    } else {
        (thousandths + 500) / 1000
    }
}

/// The command choosing a doctrine: the country and the doctrine's key, as
/// the members of a tuple, written last first.
pub fn command(player: Tag, key: &str) -> String {
    write("naval_doctrine", Block::new().block("members", Block::new().tag("dummy", player.letters()).quoted("dummy", key)))
}

fn describe(m: &Memory, at: usize, formatter: &CheckedCall<2>) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| formatter.target().call(m, [at, out]))?.1)
}

fn next_line(bytes: &mut Vec<u8>) {
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
}

fn effects(m: &Memory, at: usize, tag: Tag, lines: &mut Vec<u8>) -> GResult<()> {
    let mut scope = crate::conditions::Scope::new(m, tag, 0)?;
    for (offset, key) in [(ADD_EFFECT, "NAVAL_DOCTRINE_EFFECT"), (REMOVE_EFFECT, "REMOVE_NAVAL_DOCTRINE_EFFECT")] {
        let effect = at + offset;
        if m.ptr(effect + END)?.saturating_sub(m.ptr(effect + FIRST)?) < size_of::<usize>() {
            continue;
        }
        ensure_paragraph_break(lines);
        lines.extend(localized(m, key)?.as_bytes());
        next_line(lines);
        // The picker passes an empty prefix by value to each effect.
        let mut prefix = game_string::empty();
        let method = m.vslot(effect, super::tooltip::EFFECT_LINES)?;
        lines.extend(game_string::written(m, |out| m.call(method, &[effect, out, scope.address(), 0, prefix.as_mut_ptr() as usize, 0, 0]))?.1);
    }
    Ok(())
}

fn row(m: &Memory, ctx: &Ctx, at: usize, current: usize, id: u64) -> GResult<Entry> {
    let doc_name = describe(m, at, &NAME)?;
    let doc_mods = describe(m, at, &MODIFIERS)?;
    let mut main = [b"\xa7Y".as_slice(), &doc_name, b"\xa7!\n"].concat();
    main.extend(describe(m, at, &DESCRIPTION)?);
    next_line(&mut main);
    main.extend(&doc_mods);
    effects(m, at, ctx.player, &mut main)?;
    let mut order = None;
    let mut cost = 0i32;
    let mut sailors = 0i32;
    let mut current_name = Vec::new();
    if at == current {
        ensure_paragraph_break(&mut main);
        main.extend(localized(m, "NAVAL_DOCTRINE_CURRENT")?.as_bytes());
    } else {
        let (may, why) = game_string::written(m, |out| CAN_SELECT.call(m, [at, ctx.player.0 as usize, out]))?;
        if may as u8 == 0 {
            ensure_paragraph_break(&mut main);
            main.extend(localized(m, "NAVAL_DOCTRINE_NOT_AVAILABLE")?.as_bytes());
            next_line(&mut main);
            main.extend(why);
        } else {
            cost = written(m, COST, ctx.country.addr(), at)?;
            if cost > 0 {
                SAILORS.target().call(m, [ctx.country.addr(), &raw mut sailors as usize])?;
                ensure_paragraph_break(&mut main);
                main.extend(format_text(m, c"NAVAL_DOCTRINE_COST", [(c"COST", Fixed(cost)), (c"SAILORS", Fixed(sailors))])?.as_bytes());
            }
            if current != 0 {
                current_name = describe(m, current, &NAME)?;
                ensure_paragraph_break(&mut main);
                main.extend(format_text(m, c"NAVAL_DOCTRINE_REMOVE_CURRENT", [(c"DOCTRINE", Text(&current_name))])?.as_bytes());
            }
            if ctx.country.treasury(m)? < cost {
                ensure_paragraph_break(&mut main);
                main.extend(localized(m, "NAVAL_DOCTRINE_CANNOT_AFFORD")?.as_bytes());
            } else {
                order = Some(command(ctx.player, &game_string::key(m, at + KEY)?));
            }
        }
    }
    let enabled = order.is_some();
    let mut choice = Choice::new(text(main)?, GameText::empty(), order)?;
    if enabled {
        let mut body = format_text(m, c"NAVAL_DOCTRINE_CHANGE_DESC", [(c"DOCTRINE", Text(&doc_name))])?.into_bytes();
        if cost > 0 {
            next_line(&mut body);
            body.extend_from_slice(format_text(m, c"NAVAL_DOCTRINE_CHANGE_COST", [(c"COST", Fixed(cost)), (c"SAILORS", Fixed(sailors))])?.as_bytes());
        }
        next_line(&mut body);
        body.extend_from_slice(&doc_mods);
        let mut scope = crate::conditions::Scope::new(m, ctx.player, 0)?;
        let add_block = at + ADD_EFFECT;
        if m.ptr(add_block + END)?.saturating_sub(m.ptr(add_block + FIRST)?) >= size_of::<usize>() {
            let fx = super::tooltip::effect_lines(m, add_block, scope.address())?;
            ensure_paragraph_break(&mut body);
            body.extend_from_slice(localized(m, "NAVAL_DOCTRINE_CHANGE_EFFECT")?.as_bytes());
            next_line(&mut body);
            body.extend_from_slice(fx.as_bytes());
        }
        if current != 0 {
            ensure_paragraph_break(&mut body);
            body.extend_from_slice(format_text(m, c"NAVAL_DOCTRINE_CHANGE_REMOVAL", [(c"DOCTRINE", Text(&current_name))])?.as_bytes());
            let rem_block = current + REMOVE_EFFECT;
            if m.ptr(rem_block + END)?.saturating_sub(m.ptr(rem_block + FIRST)?) >= size_of::<usize>() {
                let fx = super::tooltip::effect_lines(m, rem_block, scope.address())?;
                next_line(&mut body);
                body.extend_from_slice(localized(m, "NAVAL_DOCTRINE_CHANGE_REMOVED_EFFECT")?.as_bytes());
                next_line(&mut body);
                body.extend_from_slice(fx.as_bytes());
            }
        }
        choice = choice.confirmed_country_message(localized(m, "NAVAL_DOCTRINE_CHANGE_TITLE")?, text(body)?);
    }
    Ok(Entry { id, choice, frame: m.i32(at + ICON)?, values: Box::default() })
}

pub(super) fn chooser(m: &Memory, ctx: &Ctx, limit: i32) -> GResult<Chooser> {
    if DLC.target().call(m, [m.at(INNOVATION_ACTIVE)])? as u8 == 0 {
        return Ok(Chooser::default());
    }
    let current = m.ptr(ctx.country.addr() + DOCTRINE)?;
    let mut main = localized(m, "SELECT_NAVAL_DOCTRINE")?.into_bytes();
    main.push(b'\n');
    let mut delayed = GameText::empty();
    let frame = if current == 0 {
        main.extend(localized(m, "NO_NAVAL_DOCTRINE_SELECTED")?.as_bytes());
        1
    } else {
        main.extend(format_text(m, c"CURRENT_NAVAL_DOCTRINE", [(c"DOCTRINE", Text(&describe(m, current, &NAME)?))])?.as_bytes());
        next_line(&mut main);
        main.extend(describe(m, current, &DESCRIPTION)?);
        delayed = text(describe(m, current, &MODIFIERS)?)?;
        m.i32(current + ICON)?.saturating_add(1)
    };
    let minimum = m.i32(m.at(LEAST_FORCE_LIMIT))?;
    let enabled = limit >= minimum;
    let rows = if enabled {
        doctrines(m)?.into_iter().enumerate().map(|(i, at)| row(m, ctx, at, current, i as u64)).collect::<GResult<Box<[_]>>>()?
    } else {
        main.extend(b"\n\n");
        main.extend(format_text(m, c"NAVAL_DOCTRINE_NOT_ENOUGH_FORCE_LIMIT", [(c"VALUE", Integer(minimum))])?.as_bytes());
        Box::default()
    };
    Ok(Chooser { frame: Some(frame), enabled, tip: Tip::new(text(main)?, delayed), rows })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctrine_sections_preserve_game_text_and_existing_line_breaks() {
        let mut lines = Vec::new();
        next_line(&mut lines);
        assert!(lines.is_empty());
        lines.extend(b"\xa7YName\xa7!");
        next_line(&mut lines);
        next_line(&mut lines);
        assert_eq!(lines, b"\xa7YName\xa7!\n");
        ensure_paragraph_break(&mut lines);
        next_line(&mut lines);
        assert_eq!(lines, b"\xa7YName\xa7!\n\n");
    }
}
