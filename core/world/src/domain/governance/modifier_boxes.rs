//! Government modifier entries, in the order of the five walks at 0xf35910.
//! Only the simulation builds tooltip receivers. No native entry or modifier
//! pointer crosses into the GUI.
use super::*;
use crate::{
    domain::{development, CheckedCall},
    Country, Province,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::classes, list, ModifierSet, NamedModifier, PtrList},
    points::GameFunction,
};
use std::mem::offset_of;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GovernmentModifier {
    Modifier { texture: GameText, tip: Tip },
    Trade { frame: i32, tip: Tip },
}
impl Storage for GovernmentModifier {
    fn bytes(&self) -> usize {
        match self {
            Self::Modifier { texture, tip } => texture.bytes() + tip.bytes(),
            Self::Trade { tip, .. } => tip.bytes(),
        }
    }
}

const YEAR: i32 = 0x2238;
const GOLDEN: usize = 0x560;
const COASTAL: usize = 0x600;
const COAST_FLAG: u8 = 0x20;
const TRIGGERED: usize = 0x220;
const DISASTER: usize = 0x38;
const RULER_DEATH: usize = 0x48;
const NO_DATE: usize = 0x1fd149c;
const TRADING: usize = 0xb0;
const TRADING_END: usize = 0xb8;
const DEFINITIONS: usize = 0x10;
const DEFINITIONS_END: usize = 0x18;
const GOOD_INDEX: usize = 0x78;
const PRODUCTION: usize = 0x25d0;
const PRODUCTION_STRIDE: usize = 0x38;
pub(in crate::domain) const FILES: usize = 0x23494a0;
const EXISTS: usize = 0x30;
const VALID: usize = 0x90;
const SET_SIZE: usize = 0x178;

const COPY: GameFunction<2> = GameFunction::at(0x3eaf10);
const MODIFIER_TIP: GameFunction<2> = GameFunction::at(0xf2c700);
const TRADE_TIP: GameFunction<2> = GameFunction::at(0xf2cd00);
static SETS: CheckedCall<0> = CheckedCall::direct(0xf36b17, "e8 a4 63 9b ff", "Government static modifier sets");
static SCALE: CheckedCall<2> = CheckedCall::direct(0xf36a32, "e8 e9 3e 9b ff", "Scale the coastal penalty by province count");
static DESTROY: CheckedCall<1> = CheckedCall::direct(0xf337a1, "e8 0a 0d 16 ff", "Release the government's temporary named modifier");
static GOODS: CheckedCall<0> = CheckedCall::direct(0xf36f1e, "e8 dd c0 df ff", "Trade goods in definition order");
static TEXTURE: CheckedCall<2> = CheckedCall::direct(0xf2c534, "e8 c7 33 9c ff", "Named modifier image path");

pub(super) fn points() -> Vec<Point> {
    vec![
        SETS.point(),
        SCALE.point(),
        DESTROY.point(),
        GOODS.point(),
        TEXTURE.point(),
        Point::keep(0xf368aa, "69 05 ac 78 40 01 38 22 00 00 41 03 83 00 0e 00 00", "Golden Era duration and starting date").uses(&[
            development::GROWTH_YEARS,
            YEAR as usize,
            development::GROWTH_DATE,
        ]),
        Point::keep(0xf36b2d, "4c 8b 80 60 05 00 00", "Golden Era modifier").uses(&[GOLDEN]),
        Point::keep(0xf368de, "49 8b 83 b0 14 00 00 0f b6 88 58 09 00 00", "Check the capital's province flags").uses(&[Country::CAPITAL, Province::HIDDEN]),
        Point::keep(0xf36953, "41 f6 82 58 09 00 00 20", "Province flag required for the coastal penalty").uses(&[Province::HIDDEN, COAST_FLAG as usize]),
        Point::keep(0xf36961, "49 8b 82 98 04 00 00 4d 8b 82 90 04 00 00", "Core tags for the penalty").uses(&[Province::CORES]),
        Point::keep(0xf36996, "49 8b 82 68 04 00 00", "Owner for the penalty").uses(&[Province::OWNER]),
        Point::keep(0xf369f2, "4c 8b b8 00 06 00 00", "Non-core province modifier").uses(&[COASTAL]),
        Point::keep(0xf369ff, "ff 90 90 00 00 00", "Check the penalty definition").uses(&[VALID]),
        Point::method(classes::MODIFIER_SET, VALID, 0x8f440, "Valid named modifier"),
        Point::keep(
            COPY,
            "48 89 5c 24 10 48 89 4c 24 08 57 48 83 ec 20 48 8b da 48 8b f9 e8 c6 31 e0 ff",
            "Copy a complete named modifier including its image and name",
        ),
        Point::keep(0x1b22a9, "ba 78 01 00 00", "Full named modifier size").uses(&[SET_SIZE]),
        Point::keep(0xf36cb2, "48 8b 98 20 02 00 00", "Triggered modifier list").uses(&[TRIGGERED]),
        Point::keep(0xf36cd0, "48 8b 3b 48 8b 5b 10", "Triggered modifier and next node").uses(&[list::NEXT]),
        Point::keep(0xf36de9, "48 8b 98 f0 01 00 00", "Active named modifier list").uses(&[Country::NAMED_MODIFIERS]),
        Point::keep(0xf36e38, "80 7f 4b 00", "Omit hidden modifiers").uses(&[NamedModifier::HIDDEN]),
        Point::keep(0xf36e50, "48 8b 57 38 44 0f b6 47 48 8b 4f 44", "Disaster, death and date expiration").uses(&[
            DISASTER,
            RULER_DEATH,
            NamedModifier::EXPIRES,
        ]),
        Point::keep(0xf36e73, "4c 8b 47 30", "Active modifier definition").uses(&[NamedModifier::SET]),
        Point::keep(0xf36d27, "4c 8d 0d 6e a7 09 01", "Undated triggered modifier").uses(&[NO_DATE]),
        Point::keep(0xf36f31, "48 8b 8a b8 00 00 00 48 2b 8a b0 00 00 00", "Country trading bonus flags").uses(&[TRADING_END, TRADING]),
        Point::keep(0xd33051, "48 89 7b 10 48 89 7b 18", "Trade goods definition vector").uses(&[DEFINITIONS, DEFINITIONS_END]),
        Point::keep(0xf36f65, "49 8b 40 10 4e 8b 3c e0", "Trading bonus definition by good").uses(&[DEFINITIONS]),
        Point::keep(0xf37054, "8b 51 78", "Trade good frame").uses(&[GOOD_INDEX]),
        Point::keep(0xf2cfb9, "49 8b 8a d0 25 00 00 49 63 c0 48 6b d0 38 48 03 51 08", "Production denominator in the trade tooltip").uses(&[
            PRODUCTION,
            PRODUCTION_STRIDE,
            containers::ARRAY_DATA,
        ]),
        Point::keep(0xf2c53a, "48 8b 0d 5f cf 41 01", "File lookup for modifier images").uses(&[FILES]),
        Point::keep(0xf2c548, "ff 50 30", "Check a named modifier image before falling back").uses(&[EXISTS]),
        Point::keep(MODIFIER_TIP, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48 89 54 24 10 55 41 56 41 57", "Government modifier tooltip"),
        Point::keep(TRADE_TIP, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 48 89 54 24 10 55 41 54 41 55 41 56 41 57", "Trading bonus tooltip"),
        Point::keep(0xf36b06, "b9 68 00 00 00", "Modifier tooltip receiver size").uses(&[size_of::<Receiver>()]),
        Point::keep(0xf2c513, "49 89 7e 50 8b 06 41 89 46 58 0f b6 45 40 41 88 46 5c 48 8b 45 48 49 89 46 60", "Modifier tooltip receiver fields").uses(&[
            offset_of!(Receiver, definition),
            offset_of!(Receiver, expires),
            offset_of!(Receiver, ruler_death),
            offset_of!(Receiver, disaster),
        ]),
        Point::keep(0xf3702e, "4c 89 7f 50", "Trade tooltip receiver definition").uses(&[offset_of!(Receiver, definition)]),
    ]
}

// Both formatters read only this tail. The trade formatter stops at the
// definition. Neither invokes the entry's virtual methods or touches a window.
#[repr(C)]
struct Receiver {
    unused: [usize; 10],
    definition: usize,
    expires: i32,
    ruler_death: u8,
    disaster: usize,
}
impl Receiver {
    fn new(definition: usize, expires: i32) -> Self {
        Self { unused: [0; 10], definition, expires, ruler_death: 0, disaster: 0 }
    }
    fn tip(&self, m: &Memory, formatter: GameFunction<2>) -> GResult<Tip> {
        government::tooltip(m, |out| formatter.call(m, [std::ptr::from_ref(self) as usize, out]))
    }
    fn entry(&self, m: &Memory) -> GResult<GovernmentModifier> {
        let set = self.definition;
        let texture = game_string::with_output(m, |out| -> GResult<_> {
            TEXTURE.target().call(m, [set, out])?;
            let files = m.ptr(m.at(FILES))?;
            if files != 0 && m.call(m.vslot(files, EXISTS)?, &[files, out])? as u8 != 0 {
                text(game_string::read(m, out)?)
            } else {
                development::texture(m, set, 0)
            }
        })?;
        Ok(GovernmentModifier::Modifier { texture, tip: self.tip(m, MODIFIER_TIP)? })
    }
}

fn coastal_count(m: &Memory, c: &Ctx) -> GResult<i32> {
    let Some(capital) = c.country.capital(m)? else { return Ok(0) };
    if capital.hidden(m)? & COAST_FLAG == 0 {
        return Ok(0);
    }
    let map = crate::province_array(m, c.world)?;
    let ids = c.country.owned(m)?;
    let mut count = 0;
    for i in 0..containers::bounded(c.country.owned_count(m)?, crate::MAX_PROVINCES)? {
        let Some(p) = map.get(m.u32(ids + 4 * i)? as usize) else { continue };
        if p.hidden(m)? & COAST_FLAG != 0
            && p.owner(m)?.index() == c.player.index()
            && !p.cores().read(m, 32768)?.iter().any(|tag| tag.index() == c.player.index())
        {
            count += 1;
        }
    }
    Ok(count)
}

fn penalty(m: &Memory, set: usize, count: i32, expires: i32) -> GResult<GovernmentModifier> {
    // The base set alone lacks the virtual name and delayed description.
    // Its inline pairs also require the copy to stay at a stable address.
    let mut storage = [0u64; SET_SIZE / 8];
    let copy = storage.as_mut_ptr() as usize;
    COPY.call(m, [copy, set])?;
    let scale = count * 1000;
    let entry = SCALE.target().call(m, [copy, &raw const scale as usize]).map_err(crate::Fail::from).and_then(|_| Receiver::new(copy, expires).entry(m));
    DESTROY.target().call(m, [copy])?;
    entry
}

fn trading(m: &Memory, c: &Ctx, entries: &mut Vec<GovernmentModifier>) -> GResult<()> {
    let flags = m.ptr(c.country.addr() + TRADING)?;
    let len = containers::span(flags, m.ptr(c.country.addr() + TRADING_END)?, 1, containers::MOST)?;
    if len <= 1 {
        return Ok(());
    }
    let goods = GOODS.target().call(m, [])?;
    let first = m.ptr(goods + DEFINITIONS)?;
    let count = containers::span(first, m.ptr(goods + DEFINITIONS_END)?, 8, containers::MOST)?;
    for i in 1..len.min(count) {
        if m.u8(flags + i)? != 1 {
            continue;
        }
        let good = m.ptr(first + 8 * i)?;
        if good == 0 {
            continue;
        }
        let frame = m.i32(good + GOOD_INDEX)?;
        if frame < 0 || frame as usize >= count {
            continue;
        }
        // The native formatter divides by world production without a zero
        // check. Keep the icon during a reset without formatting that share.
        let production = m.ptr(c.world.addr() + PRODUCTION)?;
        let totals = if production == 0 { 0 } else { m.ptr(production + containers::ARRAY_DATA)? };
        let tip =
            if totals == 0 || m.i32(totals + PRODUCTION_STRIDE * frame as usize)? == 0 { Tip::default() } else { Receiver::new(good, 0).tip(m, TRADE_TIP)? };
        entries.push(GovernmentModifier::Trade { frame, tip });
    }
    Ok(())
}

pub(super) fn capture(m: &Memory, c: &Ctx) -> GResult<Box<[GovernmentModifier]>> {
    let mut entries = Vec::new();
    let sets = SETS.target().call(m, [])?;
    let permanent = m.i32(m.at(NO_DATE))?;
    let end = m.i32(c.country.addr() + development::GROWTH_DATE)?.wrapping_add(m.i32(m.at(development::GROWTH_YEARS))?.wrapping_mul(YEAR));
    if c.date <= end {
        let set = m.ptr(sets + GOLDEN)?;
        if set != 0 {
            entries.push(Receiver::new(set, end).entry(m)?);
        }
    }
    let count = coastal_count(m, c)?;
    if count > 0 {
        let set = m.ptr(sets + COASTAL)?;
        if set != 0 && m.call(m.vslot(set, VALID)?, &[set])? as u8 != 0 {
            entries.push(penalty(m, set, count, permanent)?);
        }
    }
    // Both lists chain through node + 0x10. Their payload types differ.
    let triggered = PtrList::<ModifierSet>::from_addr(c.country.addr() + TRIGGERED).ok_or_else(|| "invalid triggered modifier list".to_string())?;
    for set in triggered.read(m, containers::MOST)? {
        entries.push(Receiver::new(set.addr(), permanent).entry(m)?);
    }
    for item in c.country.named_modifiers().read(m, containers::MOST)? {
        if item.hidden(m)? {
            continue;
        }
        let Some(set) = item.set(m)? else { continue };
        let mut row = Receiver::new(set.addr(), item.expires(m)?);
        row.ruler_death = m.u8(item.addr() + RULER_DEATH)?;
        row.disaster = m.ptr(item.addr() + DISASTER)?;
        entries.push(row.entry(m)?);
    }
    trading(m, c, &mut entries)?;
    Ok(entries.into_boxed_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CountryTable, NativeWorld};
    use eu4_harmony_core_native::{
        objects::{campaign::globals, Map},
        test_image::{Image, Object},
    };
    use std::cell::Cell;

    thread_local! {
        static DATABASE: Cell<usize> = const { Cell::new(0) };
    }
    extern "C" fn database() -> usize {
        DATABASE.get()
    }
    extern "C" fn yes(_: usize) -> usize {
        1
    }
    extern "C" fn copy(out: &mut usize, source: &usize) -> usize {
        *out = *source;
        0
    }
    extern "C" fn scale(out: &mut usize, amount: &i32) -> usize {
        *out = (*amount / 1000) as usize;
        0
    }
    extern "C" fn texture(set: &usize, out: *mut u8) -> usize {
        unsafe { game_string::set_inline(out, &[*set as u8]) }
        out as usize
    }
    extern "C" fn tip(row: &Receiver, out: *mut u8) -> usize {
        unsafe {
            game_string::set_inline(out, &[row.expires as u8]);
            game_string::set_inline(out.add(game_string::OBJECT), &[row.ruler_death, row.disaster as u8]);
        }
        out as usize
    }

    #[test]
    fn refresh_includes_both_ends_of_the_golden_era_and_keeps_the_five_pass_order() {
        let image = Image::new();
        let m = image.memory();
        let tag = Tag(0x0100_0007_0041_5246);
        let p = Province::SIZE;
        let provinces = Object::new(4 * p)
            .u8(p + Province::HIDDEN, COAST_FLAG)
            .u64(p + Province::OWNER, tag.0)
            .u8(2 * p + Province::HIDDEN, COAST_FLAG)
            .u64(2 * p + Province::OWNER, tag.0)
            .u8(3 * p + Province::HIDDEN, COAST_FLAG)
            .u64(3 * p + Province::OWNER, tag.0)
            .vector(3 * p + Province::CORES, &[tag.0]);
        let first = provinces.at() as u64;
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first).u64(Map::PROVINCES + 8, first + (4 * p) as u64);
        let world = Object::new(PRODUCTION + 8)
            .u64(NativeWorld::PROVINCES, first)
            .points_to(PRODUCTION, Object::new(24).points_to(containers::ARRAY_DATA, Object::new(3 * PRODUCTION_STRIDE).i32(2 * PRODUCTION_STRIDE, 100)));
        let named = |hidden| {
            Object::new(0x50)
                .u8(NamedModifier::HIDDEN, hidden)
                .points_to(NamedModifier::SET, Object::new(8).u64(0, 4))
                .i32(NamedModifier::EXPIRES, 88)
                .u8(RULER_DEATH, 1)
                .u64(DISASTER, 7)
        };
        let flags = [1u8, 2, 1];
        let country = Object::new(Country::CAPITAL + 8)
            .u64(Country::CAPITAL, first + p as u64)
            .points_to(Country::OWNED, Object::new(12).i32(0, 1).i32(4, 2).i32(8, 3))
            .i32(Country::OWNED_COUNT, 3)
            .i32(development::GROWTH_DATE, 9)
            .list(TRIGGERED, vec![(Object::new(8).u64(0, 3), false)])
            .list(Country::NAMED_MODIFIERS, vec![(named(1), false), (named(0), false)])
            .u64(TRADING, flags.as_ptr_range().start as u64)
            .u64(TRADING_END, flags.as_ptr_range().end as u64);
        let good = Object::new(GOOD_INDEX + 4).i32(GOOD_INDEX, 2);
        let penalty = Object::new(8).points_to(0, Object::new(VALID + 8).u64(VALID, yes as *const () as u64));
        let db =
            Object::new(COASTAL + 8).points_to(GOLDEN, Object::new(8).u64(0, 1)).u64(COASTAL, penalty.at() as u64).vector(DEFINITIONS, &[good.at() as u64; 3]);
        DATABASE.set(db.at());
        let files = Object::new(8).points_to(0, Object::new(EXISTS + 8).u64(EXISTS, yes as *const () as u64));
        image
            .u64(globals::MAP, map.at() as u64)
            .u64(FILES, files.at() as u64)
            .i32(NO_DATE, 31)
            .i32(development::GROWTH_YEARS, 1)
            .function(SETS.target().rva(), database as *const ())
            .function(GOODS.target().rva(), database as *const ())
            .function(COPY.rva(), copy as *const ())
            .function(SCALE.target().rva(), scale as *const ())
            .function(DESTROY.target().rva(), yes as *const ())
            .function(TEXTURE.target().rva(), texture as *const ())
            .function(MODIFIER_TIP.rva(), tip as *const ())
            .function(TRADE_TIP.rva(), tip as *const ())
            .function(game_string::DESTROY_AT.rva(), yes as *const ());
        let mut c = Ctx {
            country: Country::from_addr(country.at()).unwrap(),
            world: NativeWorld::from_addr(world.at()).unwrap(),
            countries: CountryTable::from_addr(1).unwrap(),
            player: tag,
            date: 9,
        };
        let rows = capture(m, &c).unwrap();
        let keys: Vec<_> = rows
            .iter()
            .filter_map(|item| match item {
                GovernmentModifier::Modifier { texture, .. } => Some(texture.as_bytes()[0]),
                _ => None,
            })
            .collect();
        assert_eq!(keys, [1, 2, 3, 4]);
        let GovernmentModifier::Modifier { tip, .. } = &rows[3] else { panic!() };
        assert_eq!(tip.main.as_bytes(), &[88]);
        assert_eq!(tip.delayed.as_bytes(), &[1, 7]);
        assert!(matches!(&rows[4..], [GovernmentModifier::Trade { frame: 2, tip }] if !tip.is_empty()));
        c.date += YEAR;
        assert_eq!(capture(m, &c).unwrap(), rows);
        c.date += 1;
        assert_eq!(&*capture(m, &c).unwrap(), &rows[1..]);
        provinces.set(p + Province::HIDDEN, &[0]);
        assert_eq!(&*capture(m, &c).unwrap(), &rows[2..]);
        DATABASE.set(0);
    }
}
