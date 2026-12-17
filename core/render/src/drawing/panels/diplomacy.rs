//! Populate the player's existing diplomacy page without selecting a
//! country. Selection also plays sound, changes maps and tracks a capital.
use super::ui::{diplomacy_target, DiplomacyTarget, RELATIONS_DIRTY};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        campaign::{globals::SPECIAL_COUNTRIES, Tag},
        gui::{
            diplomacy_page::{TAB, TARGET},
            window,
        },
        InGameIdler,
    },
    points::{GameFunction, Point},
};
use std::cell::Cell;

const CLASS: usize = 0x1d3ac40;
const CONTENT: GameFunction<1> = GameFunction::at(0xefd450);
const DETAILS: GameFunction<1> = GameFunction::at(0xefa000);
const LAYOUT: GameFunction<1> = GameFunction::at(0xf0dcb0);
const WINDOW: usize = 0xa0;
const IDLER: usize = 0xb0;
const VIEWER: usize = 0x148;
const TAB_DIRTY: usize = 0x8b0;
const SPECIAL: usize = 0x9bc;
const UPDATE: usize = 0x9be;
const PENDING_TAG_VALID: usize = 0x9c7;
const LIST_DIRTY: usize = 0xde8;
const OPINIONS: i32 = 1;
const FEEDBACK_MAP: i32 = 0x33;

pub(super) const PAGE: super::HiddenPage = super::HiddenPage { index: 4, prepare, reusable };

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xef7bd4, "48 8d 05 65 30 e4 00 48 89 07", "diplomacy page class").uses(&[CLASS]),
        Point::method(CLASS, 0x48, CONTENT.rva(), "refresh diplomacy page contents"),
        Point::method(CLASS, 0x50, DETAILS.rva(), "refresh diplomacy page details"),
        Point::keep(CONTENT, "40 55 53 56 57 41 54 41 55 41 56 41 57", "refresh the selected country's details and tab"),
        Point::keep(DETAILS, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56", "refresh rivals and military and diplomatic values"),
        Point::keep(0xefa2b3, "41 c6 86 b0 08 00 00 00", "consume a diplomacy tab refresh").uses(&[TAB_DIRTY]),
        Point::keep(0xefbe8d, "41 80 be c7 09 00 00 00", "test the diplomacy page's pending country tag").uses(&[PENDING_TAG_VALID]),
        Point::keep(
            0xefa098,
            "3b 05 06 38 44 01 0f 84 85 1f 00 00 3b 05 2e 38 44 01 0f 84 79 1f 00 00 3b 05 26 38 44 01 0f 84 6d 1f 00 00",
            "special diplomacy targets trigger reselection",
        )
        .uses(&SPECIAL_COUNTRIES),
        Point::keep(0xf15e0f, "48 8b f1 48 8b b9 a0 00 00 00", "diplomacy page in RSI during row updates").uses(&[WINDOW]),
        Point::mid_hook(0xf15ed0, "48 8b 18 48 85 db 74 1d", "first diplomatic action row to update", &ACTION_ROWS),
        Point::keep(0xf15ee0, "48 8b 0b 48 8b 01 ff 50 40", "update a diplomatic action row"),
        Point::keep(0xf15ef5, "48 8b be a0 00 00 00 48 8b 07", "continue to opinion rows"),
        Point::keep(LAYOUT, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "show the selected diplomacy tab"),
        Point::keep(0xefd479, "44 88 a1 be 09 00 00 41 8d 54 24 33 48 8b 89 b0 00 00 00 e8 1f cc 7e ff", "refresh diplomacy and invalidate the feedback map")
            .uses(&[UPDATE, IDLER]),
        Point::keep(0xf0dccd, "80 b9 bc 09 00 00 00 0f 85 71 02 00 00 48 8b a9 48 01 00 00 48 c1 ed 20 4c 8b b1 38 01 00 00", "diplomacy layout and countries")
            .uses(&[SPECIAL, VIEWER, TARGET]),
        Point::keep(0xf0dd56, "83 be b8 09 00 00 01", "show opinion controls").uses(&[TAB]),
        Point::keep(0xf0dece, "83 79 2c 33 75 0e", "leave the diplomacy feedback map").uses(&[InGameIdler::MODE]),
        Point::keep(0xf01e09, "c6 81 84 28 00 00 00 c6 86 e8 0d 00 00 00", "consume the country and page relation flags").uses(&[RELATIONS_DIRTY, LIST_DIRTY]),
        Point::keep(0xefc88d, "49 8b 85 a0 00 00 00 80 b8 f5 00 00 00 00", "hide opinion rows on a closed page").uses(&[WINDOW, window::OPEN]),
    ]
}

thread_local! {
    static HIDDEN_OPINIONS: Cell<Option<usize>> = const { Cell::new(None) };
}

// The detail update walks both lists, including hidden action objects
// from the previous target. Treat only that walk as empty for this page.
// No list nodes or action objects are detached or destroyed here.
mid_hook! {
    ACTION_ROWS(ctx) -> Actions = 0xf15ee0, Opinions = 0xf15ef5 => {
        ctx.rbx = if HIDDEN_OPINIONS.get() == Some(ctx.rsi) && super::check().is_ok() { 0 } else { unsafe { *(ctx.rax as *const usize) } };
        if ctx.rbx == 0 { Exit::Opinions } else { Exit::Actions }
    }
}

fn player_country(m: &Memory, page: usize) -> Result<DiplomacyTarget> {
    if m.ptr(page)? != m.at(CLASS) {
        return Err("unexpected diplomacy page".into());
    }
    let target = diplomacy_target(m, m.ptr(page + IDLER)?)?;
    if Tag(m.u64(page + TARGET)?) != target.tag() {
        return Err("diplomacy page does not target the player".into());
    }
    let window = m.ptr(page + WINDOW)?;
    if window == 0 || m.u8(window + window::DEAD)? != 0 || m.u8(window + window::OPEN)? != 0 || m.u8(page + SPECIAL)? != 0 || target.mode == FEEDBACK_MAP {
        return Err("diplomacy page cannot be prepared in this mode".into());
    }
    // The detail update can consume the tag at +0x9c0 when its country
    // still exists. Leave this transition for the native page opening.
    if m.u8(page + PENDING_TAG_VALID)? != 0 {
        return Err("diplomacy page has a pending country".into());
    }
    Ok(target)
}

fn reusable(m: &Memory, page: usize) -> Result<bool> {
    super::check()?;
    Ok(player_country(m, page).is_ok() && matches!(m.i32(page + TAB)?, 0 | OPINIONS))
}

/// The normal frame owns the world throughout these calls. The constructor
/// seeds the target but leaves the viewer and tab for the first selection.
/// Only borrow scalar fields. In particular the relation list owns its
/// rebuilt widgets and the page owns its new tooltip strings.
fn prepare(m: &Memory, page: usize) -> Result<()> {
    super::check()?;
    let country = player_country(m, page)?;
    let idler = m.ptr(page + IDLER)?;
    let player = country.tag();
    let root = m.ptr(page + WINDOW)?;
    let viewer = m.u64(page + VIEWER)?;
    let tab = m.i32(page + TAB)?;
    if !matches!(tab, 0 | OPINIONS) {
        return Err("diplomacy feedback is active".into());
    }
    let update = m.u8(page + UPDATE)?;
    let tab_dirty = m.u8(page + TAB_DIRTY)?;
    let list = m.u8(page + LIST_DIRTY)?;

    // The native detail pass can select a new country if the viewer or
    // target has changed. Recheck its preconditions after each callback.
    let verify = || -> Result<()> {
        super::check()?;
        if !country.same_player(&player_country(m, page)?)
            || m.ptr(page + WINDOW)? != root
            || m.u64(page + VIEWER)? != player.0
            || m.i32(page + TAB)? != OPINIONS
        {
            return Err("diplomacy selection changed during refresh".into());
        }
        Ok(())
    };
    let result = (|| -> Result<()> {
        m.write(page + VIEWER, &player.0.to_le_bytes())?;
        m.write(page + TAB, &OPINIONS.to_le_bytes())?;
        CONTENT.call(m, [page])?;
        verify()?;
        let previous = HIDDEN_OPINIONS.replace(Some(page));
        let details = DETAILS.call(m, [page]);
        HIDDEN_OPINIONS.set(previous);
        details?;
        verify()?;
        // The list refresh hides itself when the root is closed. Restore
        // the opinions layout after population without opening the root.
        LAYOUT.call(m, [page])?;
        verify()
    })();

    // Native faults return through the SEH guard. If a callback retired
    // this world, neither pointer is valid for restoration. Otherwise
    // attempt every restore, preserving any newly raised dirty flags.
    country.check_restoration(m)?;
    if m.ptr(page)? != m.at(CLASS) || m.ptr(page + IDLER)? != idler || m.ptr(page + WINDOW)? != root || m.u8(root + window::DEAD)? != 0 {
        return Err("diplomacy objects retired during refresh".into());
    }
    let restore = |address, old| if old != 0 && m.u8(address)? == 0 { m.write(address, &[old]) } else { Ok(()) };
    m.write(page + VIEWER, &viewer.to_le_bytes())
        .and(m.write(page + TAB, &tab.to_le_bytes()))
        .and(restore(page + UPDATE, update))
        .and(restore(page + TAB_DIRTY, tab_dirty))
        .and(restore(page + LIST_DIRTY, list))
        .and(country.restore(m))
        .and(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::{campaign::globals, Country, CountryManager, World},
        test_image::{Image, Object},
    };

    const PLAYER: u64 = 0x0100_0001_0041_5246;

    #[test]
    fn only_prepare_the_players_hidden_list_and_preserve_selection_even_on_failure() {
        extern "C" fn content(page: *mut u8) {
            // The test page records the inputs seen by the refresh.
            unsafe {
                if page.add(VIEWER).cast::<u64>().read_unaligned() == PLAYER && page.add(TAB).cast::<i32>().read_unaligned() == OPINIONS {
                    *page.add(8) = 1;
                }
                *page.add(UPDATE) = 0;
                *page.add(LIST_DIRTY) = 0;
                let country = page.add(16).cast::<*mut u8>().read_unaligned();
                *country.add(RELATIONS_DIRTY) = 0;
            }
        }
        extern "C" fn interrupt(page: *mut u8) {
            content(page);
            drop(crate::drawing::ui::suspend());
        }
        extern "C" fn retire(page: *mut u8) {
            interrupt(page);
            crate::drawing::ui::reset();
        }
        extern "C" fn layout(page: *mut u8) {
            unsafe { *page.add(8) *= 2 };
        }
        extern "C" fn details(page: *mut u8) {
            if HIDDEN_OPINIONS.get() == Some(page as usize) {
                unsafe {
                    *page.add(TAB_DIRTY) = 0;
                    *page.add(8) += 2;
                }
            }
        }
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let idler = Object::new(InGameIdler::MODE + 4);
        let world = Object::new(World::CLEARING + 1).u64(World::PLAYER, PLAYER).u64(World::MAP_MANAGER, idler.at() as u64);
        let country = Object::new(RELATIONS_DIRTY + 1).u64(Country::TAG, PLAYER).i32(Country::OWNED_COUNT, 1).u8(RELATIONS_DIRTY, 2);
        let table = Object::new(16).u64(8, country.at() as u64);
        let manager = Object::new(CountryManager::COUNT + 4).u64(CountryManager::LIST, table.at() as u64).i32(CountryManager::COUNT, 2);
        image.u64(globals::WORLD, world.at() as u64).u64(globals::COUNTRY_MANAGER, manager.at() as u64).function(CONTENT.rva(), content as *const ());
        image.function(DETAILS.rva(), details as *const ());
        for special in SPECIAL_COUNTRIES {
            image.i32(special, 0);
        }
        let window = Object::new(window::OPEN + 1);
        let page = Object::new(LIST_DIRTY + 1)
            .u64(0, m.at(CLASS) as u64)
            .u64(16, country.at() as u64)
            .u64(IDLER, idler.at() as u64)
            .u64(WINDOW, window.at() as u64)
            .u64(TARGET, PLAYER ^ 1)
            .u64(VIEWER, 17)
            .u8(TAB_DIRTY, 1)
            .u8(LIST_DIRTY, 1)
            .u8(UPDATE, 1);

        assert!(prepare(m, page.at()).is_err());
        let _owner = super::super::ui::test_owner(m, idler.at());
        let _scope = super::super::ui::prepare(1).unwrap();
        let run = || prepare(m, page.at());
        assert!(!reusable(m, page.at()).unwrap());
        assert!(run().is_err()); // Same index, different tag.
        page.set(TARGET, &PLAYER.to_le_bytes());
        page.set(PENDING_TAG_VALID, &[1]);
        assert!(run().is_err());
        page.set(PENDING_TAG_VALID, &[0]);
        image.i32(SPECIAL_COUNTRIES[0], 1);
        assert!(run().is_err());
        image.i32(SPECIAL_COUNTRIES[0], 0);
        window.set(window::OPEN, &[1]);
        assert!(run().is_err());
        window.set(window::OPEN, &[0]);
        idler.set(InGameIdler::MODE, &FEEDBACK_MAP.to_le_bytes());
        assert!(run().is_err());
        idler.set(InGameIdler::MODE, &0i32.to_le_bytes());
        assert!(reusable(m, page.at()).unwrap());
        page.set(TAB, &2i32.to_le_bytes());
        assert!(!reusable(m, page.at()).unwrap());
        page.set(TAB, &0i32.to_le_bytes());
        assert_eq!(m.u8(page.at() + 8).unwrap(), 0);
        let check = |order| {
            assert!(HIDDEN_OPINIONS.get().is_none());
            assert_eq!(m.u8(page.at() + 8).unwrap(), order);
            assert_eq!(m.u64(page.at() + VIEWER).unwrap(), 17);
            assert_eq!(m.i32(page.at() + TAB).unwrap(), 0);
            assert_eq!(m.u8(page.at() + TAB_DIRTY).unwrap(), 1);
            assert_eq!(m.u8(page.at() + UPDATE).unwrap(), 1);
            assert_eq!(m.u8(page.at() + LIST_DIRTY).unwrap(), 1);
            assert_eq!(m.u8(country.at() + RELATIONS_DIRTY).unwrap(), 2);
        };
        // The image has no layout function yet. Its protected page faults
        // inside the same SEH guard used for the real page.
        assert!(run().is_err());
        check(3);
        image.function(LAYOUT.rva(), layout as *const ());
        run().unwrap();
        check(6);

        // A reentrant frame can revoke the walk without changing any
        // objects. Restore the borrowed fields but never run details.
        image.function(CONTENT.rva(), interrupt as *const ());
        assert!(run().is_err());
        check(1);
        assert!(super::super::check().is_err());
        assert!(run().is_err());
        drop(_scope);

        // On a real reset, even an unchanged address no longer names
        // an object to which the interrupted frame can write.
        let _next = super::super::ui::prepare(1).unwrap();
        image.function(CONTENT.rva(), retire as *const ());
        assert!(run().is_err());
        assert_eq!(m.u64(page.at() + VIEWER).unwrap(), PLAYER);
        assert_eq!(m.i32(page.at() + TAB).unwrap(), OPINIONS);
        assert_eq!(m.u8(country.at() + RELATIONS_DIRTY).unwrap(), 0);
        assert!(super::super::check().is_err());
    }
}
