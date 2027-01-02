//! Land and naval results may contain several flags per side. The first
//! eligible flag chooses the land model. Resolve it before the message copy
//! leaves the simulation thread, including the reads below the model builder.
use super::{game_string, hooked_memory, messages, GameFunction, Memory, Point, Result, World};
use eu4_harmony_core_native::objects::{
    campaign::globals::{COUNTRY_MANAGER, SPECIAL_COUNTRIES, WORLD},
    Country, CountryManager, Province,
};
use eu4_harmony_core_world::{domain::CheckedCall, flags::RELATED, Tag};
use std::{cell::Cell, collections::BTreeMap};

pub(super) const MAX_PARAMETERS: usize = 4096;
const MAX_TAGS: usize = i16::MAX as usize + 1;
pub(super) const HEAD: usize = 0x10;
pub(super) const NEXT: usize = 0x60;
pub(super) const VALUE: usize = 0x20;
const DIRECT: usize = 0x40;
const ALTERNATE: usize = 0x48;
const FACTION: usize = 0x50;
const NUMBER: usize = 0x38;
const KEY: usize = 0x18;
const LOCATION: usize = 0x48;
const TAGS: usize = 0x3a0;
const COUNT: usize = 0x3ac;
const GRAPHICS: usize = 0x34;
const PRIMARY: usize = 0x1890;
const CAVALRY: usize = 0x18c8;
const REGION: usize = 0x560;
const LOCAL: usize = 0x1b8;
const FIRST: usize = 0x80;
const SECOND: usize = 0x88;
pub(super) const PARSE: GameFunction<1> = GameFunction::at(0x1a48fd8);
static COLORS: CheckedCall<2> = CheckedCall::direct(0xde6867, "e8 14 f0 58 ff", "Read combat colors");
const BUILD: GameFunction<8> = GameFunction::at(0xde66a0);
const MISSING: Tag = Tag(0x2d2d2d);

pub(super) struct Combat {
    // Only used for equality with the opaque keys in the copied parameters.
    rebels: BTreeMap<usize, u32>,
    left: Model,
    right: Model,
}

#[derive(Clone, Copy)]
struct Flag {
    tag: Tag,
    alternate: Tag,
    nationalist: bool,
}

#[derive(Clone, Copy)]
struct Model {
    flag: Flag,
    culture: u32,
    colors: [u8; 48],
    cavalry: bool,
    // Session content definitions used by the graphics catalogue.
    primary: usize,
    secondary: usize,
    regional: usize,
    related: Tag,
}

fn rebels(m: &Memory, manager: CountryManager) -> Result<Tag> {
    let base = m.ptr(manager.addr() + TAGS)?;
    let count = m.i32(manager.addr() + COUNT)?.max(0) as usize;
    for i in 0..count.min(MAX_TAGS) {
        let tag = Tag(m.u64(base + i * 8)?);
        if tag.letters() == *b"REB" {
            return Ok(tag);
        }
    }
    Ok(MISSING)
}

fn flag(m: &Memory, manager: CountryManager, entry: usize, faction: usize) -> Result<Option<Flag>> {
    let mut flag = Flag { tag: MISSING, alternate: MISSING, nationalist: false };
    if faction != 0 {
        flag.tag = rebels(m, manager)?;
        flag.alternate = Tag(m.u64(entry + ALTERNATE)?);
        flag.nationalist = flag.alternate.valid() && game_string::read(m, faction + KEY)? == b"nationalist_rebels";
    } else {
        flag.tag = Tag(m.u64(entry + DIRECT)?);
        if !flag.tag.valid() {
            let index = PARSE.call(m, [game_string::text_address(m, entry + VALUE)?])? as i32;
            if index <= 0 {
                return Ok(None);
            }
            let world = World::current(m)?.ok_or("Missing world for combat flag")?;
            let base = world.all_countries_begin(m)?;
            if index as usize >= world.all_countries_end(m)?.saturating_sub(base) / 8 {
                return Ok(None);
            }
            let Some(country) = Country::from_addr(m.ptr(base + 8 * index as usize)?) else { return Ok(None) };
            flag.tag = country.tag(m)?;
        }
    }
    Ok(Some(flag))
}

fn country(m: &Memory, manager: CountryManager, tag: Tag) -> Result<Country> {
    let index = i32::from(tag.index());
    if index < 0 || index >= manager.count(m)? {
        return Err("Invalid combat country index".into());
    }
    manager.list(m)?.ok_or("Missing combat countries")?.get(m, index as usize)?.ok_or_else(|| "Missing combat country".into())
}

fn culture_source(flag: Flag, special: [i32; 3], owner: Tag) -> Option<Tag> {
    if flag.alternate.valid() {
        Some(flag.alternate)
    } else if i32::from(flag.tag.index()) != special[2] {
        Some(flag.tag)
    } else {
        (owner.valid() && owner.kind() != 7 && !special.contains(&i32::from(owner.index()))).then_some(owner)
    }
}

impl Model {
    fn evaluate(m: &Memory, manager: CountryManager, location: Option<Province>, flag: Option<Flag>) -> Result<Self> {
        let mut model = Self {
            flag: flag.unwrap_or(Flag { tag: MISSING, alternate: MISSING, nationalist: false }),
            colors: [0; 48],
            cavalry: false,
            culture: 0,
            primary: 0,
            secondary: 0,
            regional: 0,
            related: MISSING,
        };
        let Some(flag) = flag else { return Ok(model) };
        let special = [m.i32(m.at(SPECIAL_COUNTRIES[0]))?, m.i32(m.at(SPECIAL_COUNTRIES[1]))?, m.i32(m.at(SPECIAL_COUNTRIES[2]))?];
        let owner = location.map(|p| p.owner(m)).transpose()?.unwrap_or(MISSING);
        if let Some(source) = culture_source(flag, special, owner) {
            let c = country(m, manager, source)?;
            if let Some(t) = c.technology(m)? {
                model.culture = m.u32(t.addr() + GRAPHICS)?;
            }
        }
        let c = country(m, manager, flag.tag)?;
        COLORS.target().call(m, [c.addr(), model.colors.as_mut_ptr() as usize])?;
        model.cavalry = m.u64(c.addr() + CAVALRY)? != 0;
        let idx = i32::from(flag.tag.index());
        if idx == special[0] && flag.alternate.valid() {
            if !flag.nationalist {
                model.primary = m.ptr(country(m, manager, flag.alternate)?.addr() + PRIMARY)?;
            }
        } else if idx == special[2] {
            if let Some(geometry) = location.map(|p| p.geometry(m)).transpose()?.flatten() {
                let local = m.ptr(geometry.addr() + LOCAL)?;
                if local != 0 {
                    model.primary = m.ptr(local + FIRST)?;
                    model.secondary = m.ptr(local + SECOND)?;
                }
            }
        }
        model.related = if flag.tag.kind() == 1 { Tag(m.u64(c.addr() + RELATED)?) } else { flag.tag };
        if model.related.valid() {
            if let Some(capital) = country(m, manager, model.related)?.capital(m)? {
                model.regional = m.ptr(capital.addr() + REGION)?;
            }
        }
        Ok(model)
    }
}

pub(super) fn evaluate(m: &Memory, msg: usize, _viewer: Tag, kind: i32) -> Result<Option<Combat>> {
    if !matches!(kind, 1 | 2) {
        return Ok(None);
    }
    let manager = CountryManager::current(m)?.ok_or("Missing combat country manager")?;
    let mut rebels = BTreeMap::new();
    let mut left = None;
    let mut right = None;
    let mut entry = m.ptr(msg + HEAD)?;
    for _ in 0..MAX_PARAMETERS {
        if entry == 0 {
            let location = Province::from_addr(m.ptr(msg + LOCATION)?);
            return Ok(Some(Combat { rebels, left: Model::evaluate(m, manager, location, left)?, right: Model::evaluate(m, manager, location, right)? }));
        }
        let side = match game_string::read(m, entry)?.as_slice() {
            b"OURFLAG" => Some(&mut left),
            b"ENEMYFLAG" => Some(&mut right),
            _ => None,
        };
        if let Some(side) = side {
            let faction = m.ptr(entry + FACTION)?;
            if faction != 0 {
                rebels.insert(faction, m.u32(faction + NUMBER)?);
            }
            if kind == 1 && side.is_none() {
                *side = flag(m, manager, entry, faction)?;
            }
        }
        entry = m.ptr(entry + NEXT)?;
    }
    Err("Too many combat parameters".into())
}

macro_rules! shield {
    ($name:ident, $source:ident, $dest:ident, $done:literal) => {
        mid_hook! {
            $name(ctx) -> Done = $done => {
                let key = ctx.$source;
                let index = messages::active(|p| p.combat.as_ref().map(|c| c.rebels.get(&key).copied().unwrap_or_default()))
                    .flatten().unwrap_or_else(|| hooked_memory().u32(key + NUMBER).unwrap_or_default());
                ctx.$dest = (!index) as usize;
                Exit::Done
            }
        }
    };
}
shield!(OUR_LAND, rcx, r8, 0x8c7a52);
shield!(THEIR_LAND, rcx, r8, 0x8c7eb8);
shield!(OUR_LARGE, rax, r13, 0x8c8413);
shield!(THEIR_LARGE, rax, rsi, 0x8c8d89);
shield!(OUR_NAVY, r14, r8, 0x8ca86e);
shield!(THEIR_NAVY, r15, r8, 0x8cac2d);

macro_rules! side {
    ($name:ident, $side:ident, $dest:ident, $load:ident, $global:ident, $native:literal, $done:literal) => {
        mid_hook! {
            $name(ctx) -> Native = $native, Done = $done => {
                if let Some(tag) = messages::active(|p| p.combat.as_ref().map(|c| c.$side.flag.tag)).flatten() {
                    ctx.$dest = tag.0 as usize;
                    return Exit::Done;
                }
                let m = hooked_memory();
                ctx.$load = m.ptr(m.at($global)).unwrap_or_default();
                Exit::Native
            }
        }
    };
}
side!(OUR_REBELS, left, rsi, rsi, COUNTRY_MANAGER, 0x8c7a7e, 0x8c7afc);
side!(THEIR_REBELS, right, r14, r14, COUNTRY_MANAGER, 0x8c7ee4, 0x8c7f6c);
side!(OUR_COUNTRY, left, rsi, rax, WORLD, 0x8c7d40, 0x8c7d4f);
side!(THEIR_COUNTRY, right, r14, rax, WORLD, 0x8c804e, 0x8c805d);

thread_local! {
    static ACTIVE_MODEL: Cell<Option<Model>> = const { Cell::new(None) };
}

struct Restore(Option<Model>);
impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE_MODEL.set(self.0);
    }
}

// Keep native graphics creation, passing neither a province nor a faction.
// The model selector below receives the corresponding content definitions.
macro_rules! model {
    ($name:ident, $side:ident, $source:ident, $native:literal, $done:literal) => {
        mid_hook! {
            $name(ctx) -> Native = $native, Done = $done => {
                ctx.rdx = ctx.$source;
                ctx.rcx = ctx.rax;
                let Some(model) = messages::active(|p| p.combat.as_ref().map(|c| c.$side)).flatten() else {
                    return Exit::Native;
                };
                let _restore = Restore(ACTIVE_MODEL.replace(Some(model)));
                let args = [ctx.rcx, model.flag.tag.0 as usize, ctx.r8, model.culture as usize, 1, 0, model.flag.alternate.0 as usize, 0];
                if let Err(e) = BUILD.call(&hooked_memory(), args) {
                    log_once!("drawing: combat model unavailable: {e}");
                }
                Exit::Done
            }
        }
    };
}
model!(LEFT, left, rsi, 0x8c85db, 0x8c85e0);
model!(RIGHT, right, r14, 0x8c8fde, 0x8c8fe3);

mid_hook! {
    STYLE(ctx) -> Native = 0xde53e1, Nationalist = 0xde542f, Resolve = 0xde549d => {
        ctx.rsi = hooked_memory().u32(ctx.rsp() + 0x90).unwrap_or_default() as usize;
        let Some(model) = ACTIVE_MODEL.get() else { return Exit::Native };
        ctx.r15 = model.primary;
        ctx.r14 = model.secondary;
        if model.flag.nationalist { Exit::Nationalist } else { Exit::Resolve }
    }
}
mid_hook! {
    REGIONAL(ctx) -> Native = 0xde5528, Resolve = 0xde5580 => {
        let model = ACTIVE_MODEL.get();
        if let Some(model) = model {
            ctx.rbx = model.related.0 as usize;
            ctx.rdi = model.regional;
        }
        let _ = hooked_memory().write(ctx.rsp() + 0x70, &ctx.rbx.to_le_bytes());
        if model.is_some() { Exit::Resolve } else { Exit::Native }
    }
}
mid_hook! {
    PALETTE(ctx) -> Native = 0xde6850, Apply = 0xde686c => {
        let m = hooked_memory();
        if let Some(model) = ACTIVE_MODEL.get() {
            if let Err(e) = m.write(ctx.frame_addr(-0x30), &model.colors) {
                log_once!("drawing: combat colors unavailable: {e}");
            }
            return Exit::Apply;
        }
        ctx.rax = m.ptr(m.at(COUNTRY_MANAGER)).unwrap_or_default();
        Exit::Native
    }
}
mid_hook! {
    SCALE(ctx) -> Native = 0xde69df, Cavalry = 0xde69fb, Usual = 0xde6a03 => {
        if let Some(model) = ACTIVE_MODEL.get() {
            return if model.cavalry { Exit::Cavalry } else { Exit::Usual }
        }
        let m = hooked_memory();
        ctx.rax = m.ptr(m.at(COUNTRY_MANAGER)).unwrap_or_default();
        Exit::Native
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook(0x8c7a4b, "44 8b 41 38 41 f7 d0", "Land battle left rebel shield", &OUR_LAND).uses(&[NUMBER]),
        Point::mid_hook(0x8c7eb1, "44 8b 41 38 41 f7 d0", "Land battle right rebel shield", &THEIR_LAND).uses(&[NUMBER]),
        Point::mid_hook(0x8c840c, "44 8b 68 38 41 f7 d5", "Left rebel banner", &OUR_LARGE).uses(&[NUMBER]),
        Point::mid_hook(0x8c8d84, "8b 70 38 f7 d6", "Right rebel banner", &THEIR_LARGE).uses(&[NUMBER]),
        Point::mid_hook(0x8ca867, "45 8b 46 38 41 f7 d0", "Naval battle left rebel shield", &OUR_NAVY).uses(&[NUMBER]),
        Point::mid_hook(0x8cac26, "45 8b 47 38 41 f7 d0", "Naval battle right rebel shield", &THEIR_NAVY).uses(&[NUMBER]),
        Point::mid_hook(0x8c7a77, "48 8b 35 52 5e a7 01", "Left rebel model tag", &OUR_REBELS).uses(&[COUNTRY_MANAGER]),
        Point::mid_hook(0x8c7edd, "4c 8b 35 ec 59 a7 01", "Right rebel model tag", &THEIR_REBELS).uses(&[COUNTRY_MANAGER]),
        Point::mid_hook(0x8c7d39, "48 8b 05 38 81 a7 01", "Left combat country", &OUR_COUNTRY).uses(&[WORLD]),
        Point::mid_hook(0x8c8047, "48 8b 05 2a 7e a7 01", "Right combat country", &THEIR_COUNTRY).uses(&[WORLD]),
        Point::mid_hook(0x8c85d5, "48 8b d6 48 8b c8", "Left land battle model", &LEFT),
        Point::mid_hook(0x8c8fd8, "49 8b d6 48 8b c8", "Right land battle model", &RIGHT),
        Point::mid_hook(0xde53da, "8b b4 24 90 00 00 00", "Combat model style", &STYLE).uses(&[0x90]),
        Point::mid_hook(0xde5523, "48 89 5c 24 70", "Combat model regional selection", &REGIONAL).uses(&[0x70]),
        Point::mid_hook(0xde6849, "48 8b 05 80 70 55 01", "Combat model colors", &PALETTE).uses(&[COUNTRY_MANAGER]),
        Point::mid_hook(0xde69d8, "48 8b 05 f1 6e 55 01", "Combat cavalry scale", &SCALE).uses(&[COUNTRY_MANAGER]),
        Point::keep(0x8c7a52, "c6 44 24 28 01", "Set left shield options"),
        Point::keep(0x8c7eb8, "c6 44 24 28 01", "Set right shield options"),
        Point::keep(0x8c8413, "48 8b bd e0 0a 00 00", "Set left rebel banner"),
        Point::keep(0x8c8d89, "48 8b 07", "Set right rebel banner"),
        Point::keep(0x8ca86e, "48 8b cb", "Set left naval shield"),
        Point::keep(0x8cac2d, "48 8b cb", "Set right naval shield"),
        Point::keep(0x8c7a7e, "48 85 f6", "Check left country manager"),
        Point::keep(0x8c7ee4, "4d 85 f6", "Check right country manager"),
        Point::keep(0x8c7d40, "48 8b 80 e8 1c 00 00 48 8b 34 d8 48 8b 76 20", "Left tag from the country vector")
            .uses(&[World::ALL_COUNTRIES_BEGIN, Country::TAG]),
        Point::keep(0x8c804e, "48 8b 80 e8 1c 00 00 4c 8b 34 d8 4d 8b 76 20", "Right tag from the country vector")
            .uses(&[World::ALL_COUNTRIES_BEGIN, Country::TAG]),
        Point::keep(0x8c7afc, "48 8b 47 50 48 89 45 c8 4c 8b 7f 48", "Left rebel identity").uses(&[FACTION, ALTERNATE]),
        Point::keep(0x8c7f6c, "48 8b 47 50 48 89 45 d0 4c 8b 67 48", "Right rebel identity").uses(&[FACTION, ALTERNATE]),
        Point::keep(0x8c7d4f, "32 c0 88 85 f0 0a 00 00", "Finish the first left flag"),
        Point::keep(0x8c805d, "c6 85 e8 0a 00 00 00", "Finish the first right flag"),
        Point::keep(0x8c85db, "e8 c0 df 51 00", "Build the left model"),
        Point::keep(0x8c8fde, "e8 bd d5 51 00", "Build the right model"),
        Point::keep(0x8c85e0, "49 8b 8d b8 01 00 00", "Finish the left model"),
        Point::keep(0x8c8fe3, "49 8b 8d b8 01 00 00", "Finish the right model"),
        Point::keep(0xde65a0, "48 89 5c 24 08 57 48 83 ec 40", "Choose land model culture"),
        Point::keep(BUILD, "48 8b c4 48 89 58 18 48 89 70 20", "Build a land model"),
        Point::keep(0xde69fb, "f3 0f 10 35 b1 ab fd 00", "Alternate cavalry scale").uses(&[0x1dc15b4]),
        Point::keep(0xde6a03, "48 8b 5e 08", "Apply cavalry scale").uses(&[8]),
        Point::keep(0xde686c, "48 8d 55 d0", "Apply combat colors").uses(&[(-0x30isize) as usize]),
        Point::keep(0xde53e1, "3b 0d bd 84 55 01", "Rebel model country").uses(&[SPECIAL_COUNTRIES[0]]),
        Point::keep(0xde542f, "e8 dc 51 36 00", "Nationalist rebel model"),
        Point::keep(0xde549d, "8b 05 1d bc 1e 01", "Apply model override").uses(&[0x1fd10c0]),
        Point::keep(0xde5580, "48 c1 eb 38", "Check model country validity"),
        Point::keep(0xde5528, "80 7c 24 7e 01", "Check model country type").uses(&[0x7e]),
        Point::keep(0xde6850, "48 c1 e9 20 48 0f bf c9 48 8b 80 18 01 00 00", "Read country for combat colors").uses(&[CountryManager::LIST]),
        Point::keep(0xde69df, "48 c1 e9 20 48 0f bf c9 48 8b 80 18 01 00 00", "Read country for cavalry scale").uses(&[CountryManager::LIST]),
        Point::keep(0x598dda, "48 8b 52 10", "Combat parameters").uses(&[HEAD]),
        Point::keep(0x598de3, "48 8b 5a 60", "Next combat parameter").uses(&[NEXT]),
        Point::keep(0x598e17, "48 8b 45 48", "Combat province").uses(&[LOCATION]),
        Point::keep(0x8c79fa, "48 8d 4f 20", "Combat flag index text").uses(&[VALUE]),
        Point::keep(0x5b2a37, "48 8b 46 40 48 89 47 40 48 8b 46 48 48 89 47 48 48 8b 46 50 48 89 47 50", "Copy both combat tags and the rebel identity")
            .uses(&[DIRECT, ALTERNATE, FACTION]),
        Point::keep(0x8c7aa4, "4c 63 be ac 03 00 00", "Combat tag bucket count").uses(&[COUNT]),
        Point::keep(0x8c7ab0, "48 8b 86 a0 03 00 00", "Combat tag bucket entries").uses(&[TAGS]),
        Point::keep(PARSE, "48 83 ec 38 48 83 64 24 28 00", "Read combat flag number"),
        Point::keep(0xde65e8, "44 8b 0d ed 72 55 01", "Combat model with local style").uses(&[SPECIAL_COUNTRIES[2]]),
        Point::keep(0xde65ff, "4d 8b 83 68 04 00 00", "Local style from province owner").uses(&[Province::OWNER]),
        Point::keep(0xde6625, "3b 0d 79 72 55 01 74 3b 3b 0d a5 72 55 01 74 33 41 3b c9 74 2e", "Exclude special countries from local style")
            .uses(&[SPECIAL_COUNTRIES[0], SPECIAL_COUNTRIES[1]]),
        Point::keep(0xde664b, "48 8b 0d 7e 72 55 01 4c 8b 81 18 01 00 00 4b 8b 0c c8", "Country for combat model")
            .uses(&[COUNTRY_MANAGER, CountryManager::LIST]),
        Point::keep(0xde665d, "4c 8b 81 40 24 00 00 45 8b 50 34", "Graphical culture for combat model").uses(&[Country::TECHNOLOGY, GRAPHICS]),
        Point::keep(0xde5411, "48 83 c1 18", "Combat rebel key").uses(&[KEY]),
        Point::keep(0xde5469, "4c 8b b9 90 18 00 00", "Rebel model definition").uses(&[PRIMARY]),
        Point::keep(0xde547f, "49 8b 40 28 48 8b 88 b8 01 00 00 48 85 c9 74 0e 4c 8b b9 80 00 00 00 4c 8b b1 88 00 00 00", "Local model definitions").uses(&[
            Province::GEOMETRY,
            LOCAL,
            FIRST,
            SECOND,
        ]),
        Point::keep(0xde5549, "48 8b 9b c0 0b 00 00", "Related combat country").uses(&[RELATED]),
        Point::keep(0xde5572, "48 8b 81 b0 14 00 00 48 8b b8 60 05 00 00", "Regional model definition").uses(&[Country::CAPITAL, REGION]),
        Point::keep(0xde69f2, "4c 39 a1 c8 18 00 00", "Alternate cavalry scale predicate").uses(&[CAVALRY]),
        COLORS.point(),
        Point::keep(0xde685f, "48 8d 55 d0 48 8b 0c c8", "Write land model colors").uses(&[(-0x30isize) as usize]),
        Point::keep(0xde5434, "0f bf 94 24 9c 00 00 00", "Alternate model tag index").uses(&[0x9c]),
        Point::keep(0xde668d, "e8 0e 00 00 00", "Build combat model with chosen culture"),
        Point::keep(0xde67dc, "e8 bf eb ff ff", "Select combat model definition"),
    ]
}

#[test]
fn alternate_tag_precedes_local_style_and_special_owners_are_excluded() {
    let special = [1, 2, 3];
    let mut flag = Flag { tag: Tag(0x0100_0003_0041_4141), alternate: MISSING, nationalist: false };
    let owner = Tag(0x0100_0004_0042_4242);
    assert_eq!(culture_source(flag, special, owner), Some(owner));
    assert_eq!(culture_source(flag, special, flag.tag), None);
    assert_eq!(culture_source(flag, special, MISSING), None);
    flag.alternate = Tag(0x0100_0005_0043_4343);
    assert_eq!(culture_source(flag, special, owner), Some(flag.alternate));
}
