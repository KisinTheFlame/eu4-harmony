//! The page visits the old rows before reconciling its country. Constructors
//! can then build rows for a different country. Each walk samples on demand
//! using the country the row itself selected, and retires before the next.
use super::super::data::Provinces;
use super::rows::{Development, Id, StateTotals};
use super::Refresh;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, hooked_memory,
    memory::Memory,
    mid_hook::Replace,
    objects::{gui::functions::GOVERNMENT_CONTROLS, Country, Province, World},
    points::{GameFunction, Point},
};
use std::{cell::Cell, collections::HashMap};

const TAX: GameFunction<4> = GameFunction::at(0xa0d6b0);
const PRODUCTION: GameFunction<4> = GameFunction::at(0xa0dff0);
const MANPOWER: GameFunction<4> = GameFunction::at(0xa0db50);
const ORIGINAL: GameFunction<4> = GameFunction::at(0x2fcfa0);
const CULTURE: usize = 0x58;
const WHOLE: usize = 0x60;
const SHARE: usize = 0x64;
const ACCEPTED: usize = 0xf35c69;
const OTHER: usize = 0xf35c99;
const CREATED: usize = 0xf2e869;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(GOVERNMENT_CONTROLS, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "scope the government row updates", &UPDATE),
        Point::keep(0xf35c60, "48 8b 0b 48 8b 01 ff 50 40", "update an accepted culture row"),
        Point::keep(ACCEPTED, "48 8b 43 10", "next accepted culture row"),
        Point::keep(0xf35c90, "48 8b 0b 48 8b 01 ff 50 40", "update another culture row"),
        Point::keep(OTHER, "48 8b 43 10", "next other culture row"),
        Point::keep(0xf2e864, "e8 97 02 00 00", "update a new culture row"),
        Point::keep(CREATED, "49 8b 4f 40", "return to the culture row constructor"),
        Point::keep(0xf2eb00, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 41 56 41 57 48 8b ec 48 81 ec 80 00 00 00 48 8b f9", "ordinary culture row and frame"),
        Point::keep(0xf2eb51, "48 8b 15 78 ed 40 01 48 c1 e8 20 48 0f bf c8 48 8b 82 18 01 00 00 48 8b 34 c8", "country resolved by the culture row"),
        Point::mid_hook(0xf2eb6b, "4c 8d 47 60 4c 8d 4f 64", "culture development and share", &ROW).uses(&[WHOLE, SHARE]),
        Point::keep(0xf2eb73, "48 8b 57 58 48 8b ce e8 21 e4 3c ff", "native culture row development").uses(&[CULTURE]),
        Point::keep(0xf2eb7f, "48 8b 4f 40 48 8b 01", "bind the culture development label"),
        Point::keep(ORIGINAL, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "development in states for a culture"),
        Point::keep(0x2fcfc7, "4c 8b b1 38 13 00 00 48 63 81 44 13 00 00 49 8d 2c 86", "owned provinces for culture development").uses(&[Country::OWNED, Country::OWNED_COUNT]),
        Point::keep(0x2fcfe2, "49 63 06 48 69 f0 10 2e 00 00 48 8b 05 85 2e 04 02 48 03 b0 a8 1c 00 00 48 83 be e0 02 00 00 00", "development excludes territories").uses(&[Province::SIZE, World::PROVINCES, Province::STATE]),
        Point::keep(0x2fd020, "45 33 c9 41 b0 01 48 8d 94 24 80 00 00 00 48 8b ce e8 7a 06 71 00 48 8b d8 45 33 c9 41 b0 01 48 8d 94 24 90 00 00 00 48 8b ce e8 a1 0f 71 00 8b 1b 03 18 45 33 c9 41 b0 01 48 8d 94 24 98 00 00 00 48 8b ce e8 e7 0a 71 00 03 18", "base values with tribal development and no tooltip"),
        Point::keep(0x2fd0a4, "03 fb 4c 39 a6 40 04 00 00 75 03 41 01 1f 33 d2 49 83 c6 04 4c 3b f5 0f 85 21 ff ff ff 85 ff 74 2b b8 d3 4d 62 10 41 f7 2f c1 fa 06 8b c2 c1 e8 1f 03 d0 41 89 55 00 49 63 07 48 69 c0 e8 03 00 00 48 63 cf 48 99 48 f7 f9 41 89 07", "accumulate and normalize culture development").uses(&[Province::CULTURE]),
        Point::keep(TAX, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "province base tax with optional explanation"),
        Point::keep(PRODUCTION, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "province base production with optional explanation"),
        Point::keep(MANPOWER, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "province base manpower with optional explanation"),
    ]
}

struct Sample {
    country: Country,
    ids: HashMap<usize, Id>,
    totals: StateTotals,
}

impl Sample {
    fn read(refresh: &Refresh, m: &Memory, country: Country) -> Result<Self> {
        let provinces = Provinces::new(refresh, m)?;
        let first = country.owned(m)?;
        let count = containers::bounded(country.owned_count(m)?, provinces.len())?;
        let mut totals = StateTotals::default();
        let mut ids = HashMap::new();
        for i in 0..count {
            let p = provinces.get(m.i32(first + i * size_of::<i32>())?)?;
            if p.state(m)?.is_none() {
                continue;
            }
            // With no explanation the three getters only write their output.
            let base = |getter: GameFunction<4>| -> Result<i32> {
                let mut value = 0i32;
                let out = std::ptr::addr_of_mut!(value) as usize;
                if getter.call(m, [p.addr(), out, 1, 0])? != out {
                    return Err("unexpected province development result".into());
                }
                refresh.check()?;
                Ok(value)
            };
            let tax = base(TAX)?;
            let production = base(PRODUCTION)?;
            let manpower = base(MANPOWER)?;
            #[cfg(feature = "dev")]
            if tax != p.base_tax(m)? || production != p.base_production(m)? || manpower != p.base_manpower(m)? {
                log_once!("drawing: government culture development includes tribal development");
            }
            let next = Id(ids.len() as u32);
            let culture = *ids.entry(p.culture(m)?.map_or(0, |c| c.addr())).or_insert(next);
            totals.add(culture, tax, production, manpower);
        }
        Ok(Self { country, ids, totals })
    }
}

struct Walk {
    refresh: Refresh,
    constructing: bool,
    sample: Option<Sample>,
}

thread_local! {
    static CURRENT: Cell<Option<Walk>> = const { Cell::new(None) };
}

pub(super) unsafe fn scoped(page: usize, update: unsafe extern "C" fn(usize)) -> Replace {
    let refresh = Refresh::scheduled();
    if CURRENT.take().is_some() {
        return Replace::Original;
    }
    let Some(refresh) = refresh else { return Replace::Original };
    CURRENT.set(Some(Walk { refresh, constructing: false, sample: None }));
    unsafe { update(page) };
    CURRENT.take();
    Replace::Return
}

// New rows may use a different country even within the same page update.
pub(super) fn rebuilding() {
    if CURRENT.take().is_some() {
        CURRENT.set(Refresh::scheduled().map(|refresh| Walk { refresh, constructing: true, sample: None }));
    }
}

replace_hook! {
    UPDATE(ctx) => { unsafe { scoped(ctx.rcx, UPDATE.original()) } }
}

fn row(m: &Memory, caller: usize, country: usize, row: usize) -> Result<Option<Development>> {
    let Some(mut walk) = CURRENT.take() else { return Ok(None) };
    let expected = if walk.constructing { caller == m.at(CREATED) } else { caller == m.at(ACCEPTED) || caller == m.at(OTHER) };
    if !expected || !walk.refresh.valid() {
        return Ok(None);
    }
    if walk.sample.is_none() {
        let country = Country::from_addr(country).ok_or("missing culture row country")?;
        walk.sample = Some(Sample::read(&walk.refresh, m, country)?);
    }
    let sample = walk.sample.as_ref().unwrap();
    if sample.country.addr() != country {
        return Ok(None);
    }
    let culture = m.ptr(row + CULTURE)?;
    let value = sample.totals.row(sample.ids.get(&culture).copied());
    #[cfg(feature = "dev")]
    {
        let mut native = Development::default();
        ORIGINAL.call(m, [country, culture, std::ptr::addr_of_mut!(native.whole) as usize, std::ptr::addr_of_mut!(native.share) as usize])?;
        if value != native {
            return Err(format!("expected {native:?}, got {value:?}"));
        }
        if walk.constructing {
            log_once!("drawing: government culture development matched native on construction");
        } else {
            log_once!("drawing: government culture development matched native on update");
        }
    }
    walk.refresh.check()?;
    CURRENT.set(Some(walk));
    Ok(Some(value))
}

mid_hook! {
    ROW(ctx) -> Native = 0xf2eb73, Bind = 0xf2eb7f => {
        ctx.r8 = ctx.rdi + WHOLE;
        ctx.r9 = ctx.rdi + SHARE;
        let caller = unsafe { *(ctx.frame_addr(0x18) as *const usize) };
        match row(&hooked_memory(), caller, ctx.rsi, ctx.rdi) {
            Ok(Some(value)) => unsafe {
                *(ctx.r8 as *mut i32) = value.whole;
                *(ctx.r9 as *mut i32) = value.share;
                Exit::Bind
            },
            Ok(None) => Exit::Native,
            Err(e) => { log_once!("drawing: government culture development unavailable: {e}"); Exit::Native }
        }
    }
}
