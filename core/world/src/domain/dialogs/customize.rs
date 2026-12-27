//! Country customization. The GUI edits indices and text from an owned
//! publication. Only the simulation reads the catalog or constructs commands.
use super::{country_name, functions, game_string, text, Country, GResult, GameText, Memory, NativeCommand, Point, Tag, World};
use crate::{
    commands::names,
    domain::{foreign::subjects, CheckedCall, ProvinceId},
    fail, flags, ShieldFlagColor, Status,
};
use eu4_harmony_core_native::{containers, objects::map};

use eu4_harmony_core_native::objects::campaign::globals::{FLAG_PATTERN_CATALOG as CATALOG, SEED, SEEDED as FIXED_SEED};
const MAP_COLORS: usize = 8;
const FLAG_COLORS: usize = 0x20;
const COLOR_SIZE: usize = 0x28;
const REGISTERED: usize = 0x38;
const NODE_FLAG: usize = 0x28;
const COUNTRY_COLOR: usize = 0x24e8;
const RETRIES: usize = 20;
static ADJECTIVE: CheckedCall<1> = CheckedCall::direct(0xe2c368, "e8 93 d2 45 ff", "initial adjective in country customization");
static TRADE_COMPANY: CheckedCall<1> = CheckedCall::direct(0xe2bf9a, "e8 21 0f 98 ff", "choose the trade company description");
static PATTERNS: CheckedCall<1> = CheckedCall::direct(0xe2c8f6, "e8 a5 68 62 ff", "count all flag patterns across the atlases");

pub fn points() -> Vec<Point> {
    vec![
        ADJECTIVE.point(),
        TRADE_COMPANY.point(),
        PATTERNS.point(),
        Point::keep(0x482cb8, "4d 8d 8f e8 24 00 00 4d 8d 87 60 25 00 00", "country color and flag at window creation").uses(&[COUNTRY_COLOR, flags::USUAL]),
        Point::keep(0xe2c5a6, "48 8b 0d 5b 13 51 01", "catalog for the flag uniqueness check").uses(&[CATALOG]),
        Point::keep(0xe2c865, "41 f7 3e", "emblem count at the start of the catalog"),
        Point::keep(0xe2c7b0, "49 8b 4e 10 49 2b 4e 08 48 c1 f9 03 48 ba cd cc cc cc cc cc cc cc 48 0f af ca", "map palette in units of 40 bytes")
            .uses(&[MAP_COLORS, MAP_COLORS + 8]),
        Point::keep(0xe2c769, "49 8b 76 28 49 2b 76 20 48 c1 fe 03 48 b8 cd cc cc cc cc cc cc cc 48 0f af f0", "flag palette in units of 40 bytes")
            .uses(&[FLAG_COLORS, FLAG_COLORS + 8]),
        Point::keep(0x453569, "48 8b 41 38", "registered country designs").uses(&[REGISTERED]),
        Point::keep(0x453580, "48 8d 4b 28", "flag in a registration").uses(&[NODE_FLAG]),
        Point::keep(0x453590, "39 7b 20", "skip the edited country's own registration").uses(&[map::VALUE]),
        Point::keep(
            0x451f13,
            "48 8b 43 20 48 8b 54 24 40 8b 7b 10 89 7c 24 30 8b 48 08 48 8b 44 24 48 89 4a 08",
            "ignore map color and third flag color when comparing designs",
        )
        .uses(&[flags::COLOR_INDICES, 0x10, 8]),
        Point::keep(0x451f31, "4c 8b 43 28 48 8b 4b 20", "bounds of the registered color indices").uses(&[flags::COLOR_INDICES + 8, flags::COLOR_INDICES]),
        Point::keep(0x451f57, "39 7b 10 75 16 8b 44 24 34 39 43 14 75 0d 8b 44 24 38 39 43 18", "compare pattern and emblem").uses(&[0x10, 0x14, 0x18]),
        Point::keep(0xe2cce0, "80 3d d9 b4 52 01 00 74 08 8b 15 d5 b4 52 01", "fixed seed for the local flag generator").uses(&[FIXED_SEED, SEED]),
        Point::keep(0xe2cdf6, "83 f8 14", "flag reroll limit").uses(&[RETRIES]),
        Point::keep(0x14c6fd0, "42 8b 4c 83 fc c1 f9 1e 42 33 4c 83 fc 69 c1 65 89 07 6c 03 c2 ff c2 42 89 04 83", "seed recurrence for a local roll"),
        Point::keep(0x14c71c6, "41 ba 8d 01 00 00 4c 8b c9 41 bb 70 02 00 00", "generator offset and length").uses(&[397, 624]),
        Point::keep(
            0x14c7235,
            "8b d1 d1 fa 33 14 83 41 89 11 81 e1 01 00 00 80 7d 07 ff c9 83 c9 fe ff c1 83 f9 01 75 09 81 f2 df b0 08 99 41 89 11",
            "signed twist and remainder in a local roll",
        ),
        Point::keep(
            0x14c7276,
            "44 8b 04 83 41 8b c8 c1 f9 0b b8 d3 20 0d d2 44 33 c1 41 8b c8 81 e1 ad 58 3a ff c1 e1 07 44 33 c1 41 8b c8 81 e1 8c df ff ff c1 e1 0f 44 33 c1",
            "temper the random draw",
        ),
        Point::keep(0x14c72bf, "41 8b c0 c1 f8 12 89 8b c0 09 00 00 41 33 c0", "final signed shift in a local roll"),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Query {
    pub target: Tag,
    pub is_new: bool,
    pub flag: Option<Flag>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub name: GameText,
    pub adjective: GameText,
    pub title: GameText,
    pub description: GameText,
    pub capital: Option<ProvinceId>,
    pub flag: Flag,
    pub catalog: Catalog,
    pub unique: bool,
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        self.name.byte_len() + self.adjective.byte_len() + self.title.byte_len() + self.description.byte_len() + size_of_val(self.catalog.taken.as_ref())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub target: Tag,
    pub is_new: bool,
    pub name: GameText,
    pub adjective: GameText,
    pub flag: Flag,
    pub preview_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Flag {
    pub(crate) kind: u32,
    pub(crate) map: i32,
    pub(crate) pattern: i32,
    pub(crate) emblem: i32,
    pub(crate) colors: [i32; 3],
    // Previews change the live color. Decline needs the color at opening.
    pub(crate) original: ShieldFlagColor,
}

impl Default for Flag {
    fn default() -> Self {
        Self { kind: 0x165, map: -1, pattern: -1, emblem: 0, colors: [0; 3], original: ShieldFlagColor::DEFAULT }
    }
}

impl Flag {
    fn read(m: &Memory, at: usize, original: ShieldFlagColor) -> GResult<Self> {
        let first = m.ptr(at + flags::COLOR_INDICES)?;
        let end = m.ptr(at + flags::COLOR_INDICES + 8)?;
        if containers::span(first, end, 4, 3)? != 3 {
            return fail(Status::NotReady, "incomplete custom flag");
        }
        Ok(Self {
            kind: m.u32(at + 8)?,
            map: m.i32(at + 0x10)?,
            pattern: m.i32(at + 0x14)?,
            emblem: m.i32(at + 0x18)?,
            colors: [m.i32(first)?, m.i32(first + 4)?, m.i32(first + 8)?],
            original,
        })
    }

    fn key(self) -> Design {
        Design { pattern: self.pattern, emblem: self.emblem, first: self.colors[0], second: self.colors[1] }
    }

    fn field(&mut self, index: usize) -> Option<&mut i32> {
        match index {
            0 => Some(&mut self.map),
            1 => Some(&mut self.emblem),
            2 => Some(&mut self.pattern),
            3..=5 => Some(&mut self.colors[index - 3]),
            _ => None,
        }
    }
}

// 0x451ed0 replaces the candidate's map and third color with the registered
// values before comparing. They therefore cannot distinguish two flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Design {
    pattern: i32,
    emblem: i32,
    first: i32,
    second: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    maps: i32,
    emblems: i32,
    patterns: i32,
    colors: i32,
    fixed_seed: Option<i32>,
    taken: Box<[Design]>,
}

impl Catalog {
    fn read(m: &Memory, at: usize, target: Tag) -> GResult<Self> {
        let palette = |offset| containers::span(m.ptr(at + offset)?, m.ptr(at + offset + 8)?, COLOR_SIZE, containers::MOST);
        let mut taken = Vec::new();
        for node in containers::map(m, m.ptr(at + REGISTERED)?, i16::MAX as usize + 1)? {
            if m.i32(node + map::VALUE)? != i32::from(target.index()) {
                taken.push(Flag::read(m, node + NODE_FLAG, ShieldFlagColor::DEFAULT)?.key());
            }
        }
        taken.sort_unstable();
        Ok(Self {
            maps: palette(MAP_COLORS)? as i32,
            emblems: m.i32(at)?.max(0),
            patterns: (PATTERNS.target().call(m, [at])? as i32).max(0),
            colors: palette(FLAG_COLORS)? as i32,
            fixed_seed: (m.u8(m.at(FIXED_SEED))? != 0).then(|| m.i32(m.at(SEED))).transpose()?,
            taken: taken.into_boxed_slice(),
        })
    }

    fn count(&self, index: usize) -> i32 {
        match index {
            0 => self.maps,
            1 => self.emblems,
            2 => self.patterns,
            3..=5 => self.colors,
            _ => 0,
        }
    }

    pub fn unique(&self, flag: Flag) -> bool {
        self.taken.binary_search(&flag.key()).is_err()
    }

    pub fn counter(&self, mut flag: Flag, index: usize) -> Vec<u8> {
        let Some(&mut value) = flag.field(index) else { return Vec::new() };
        let shown = if index == 0 { value.max(0) } else { value };
        format!("{}/{}", i64::from(shown) + 1, self.count(index)).into_bytes()
    }

    pub fn step(&self, mut flag: Flag, index: usize, right: bool) -> Flag {
        let count = self.count(index);
        if count == 0 {
            return flag;
        }
        let Some(value) = flag.field(index) else { return flag };
        *value = if right {
            value.saturating_add(1).rem_euclid(count)
        } else if *value <= 0 {
            count - 1
        } else {
            *value - 1
        };
        flag.map = flag.map.max(0);
        flag
    }

    pub fn random(&self, mut flag: Flag, seed: u64) -> Flag {
        let mut draw = draws(self.fixed_seed.unwrap_or(seed as i32));
        for _ in 0..=RETRIES {
            // The map color is independent of random_flag.
            for index in [2, 3, 4, 5, 1] {
                let count = self.count(index);
                if count > 0 {
                    *flag.field(index).unwrap() = draw() % count;
                }
            }
            if self.unique(flag) {
                break;
            }
        }
        flag
    }
}

// The window creates a private generator. At most 105 draws are needed,
// all from the first twist before the offset wraps. Use the game's signed
// shifts and remainder without touching the world's random sequence.
fn draws(seed: i32) -> impl FnMut() -> i32 {
    const DRAWS: usize = (RETRIES + 1) * 5;
    const OFFSET: usize = 397;
    const _: () = assert!(OFFSET + DRAWS <= 624);
    let mut state = [seed; OFFSET + DRAWS];
    for i in 1..state.len() {
        let last = state[i - 1];
        state[i] = (last ^ (last >> 30)).wrapping_mul(0x6c078965).wrapping_add(i as i32);
    }
    let mut i = 0;
    move || {
        let word = (state[i] & i32::MIN) | (state[i + 1] & i32::MAX);
        let mut value = (word >> 1) ^ state[i + OFFSET];
        i += 1;
        if word % 2 == 1 {
            value ^= 0x9908b0dfu32 as i32;
        }
        value ^= value >> 11;
        value ^= (value & 0xff3a58adu32 as i32) << 7;
        value ^= (value & 0xffffdf8cu32 as i32) << 15;
        value ^ (value >> 18)
    }
}

fn catalog(m: &Memory) -> GResult<usize> {
    let at = m.ptr(m.at(CATALOG))?;
    if at == 0 {
        return fail(Status::NotReady, "no custom flag catalog");
    }
    Ok(at)
}

fn editable(m: &Memory, ctx: &World, target: Tag, is_new: bool) -> GResult<Country> {
    let country = crate::country(m, ctx, target)?;
    let Some(actor) = ctx.player.acting() else { return fail(Status::NoCountry, "no country in view") };
    let overlord = country.overlord(m)?;
    // Creation checks the creator before queuing the window. An existing
    // subject must still allow the interaction when the player answers.
    if !target.normal() || target == actor || ((overlord.normal() || !is_new) && overlord != actor) {
        return fail(Status::Rejected, "country no longer belongs to this player");
    }
    if !is_new {
        let interaction = subjects::INTERACTIONS.iter().find(|i| i.key == "customize_subject").ok_or_else(|| "missing customization interaction".to_owned())?;
        if !subjects::offered_to(m, actor, country, subjects::object(m, interaction)?)? {
            return fail(Status::Rejected, "subject type no longer permits customization");
        }
    }
    Ok(country)
}

fn adjective(m: &Memory, country: Country) -> GResult<GameText> {
    text(game_string::read(m, ADJECTIVE.target().call(m, [country.addr() + Country::TAG])?)?)
}

pub fn read(m: &Memory, ctx: &World, query: Query) -> GResult<Snapshot> {
    let Query { target, is_new, flag } = query;
    let country = editable(m, ctx, target, is_new)?;
    let name = country_name(m, ctx, target)?;
    let adjective = adjective(m, country)?;
    let colony = target.kind() == 1;
    let title = if is_new && !colony { c"CS_NEW_CREATED" } else { c"CS_EDIT_TITLE" };
    let description = if colony {
        c"CS_EDIT_COLONY_DESC"
    } else if !is_new {
        c"CS_EDIT_STATE_DESC"
    } else {
        let reforms = functions::REFORMS.call(m, [country.addr()])?;
        if TRADE_COMPANY.target().call(m, [reforms])? as u8 != 0 {
            c"CS_NEW_TC_DESC"
        } else {
            c"CS_NEW_STATE_DESC"
        }
    };
    let title = text(game_string::localized_with(m, title.as_ptr() as usize, &[(c"COUNTRY", name.as_bytes())])?)?;
    let description = text(game_string::localized(m, description.as_ptr() as usize)?)?;
    let capital = country.capital(m)?.map(|p| p.id(m)).transpose()?.and_then(|id| ProvinceId::new(id as u32));
    let flag = match flag {
        Some(proposed) if !colony => proposed,
        _ => Flag::read(m, country.addr() + flags::USUAL, ShieldFlagColor::read(m, country.addr() + COUNTRY_COLOR)?)?,
    };
    let at = catalog(m)?;
    let catalog = if colony { Catalog::default() } else { Catalog::read(m, at, target)? };
    let unique = names::unique(m, at, target, &flag)?;
    Ok(Snapshot { name, adjective, title, description, capital, flag, catalog, unique })
}

pub fn trimmed(text: &GameText) -> Option<&[u8]> {
    let bytes = text.as_bytes();
    let keep = |b: &u8| !matches!(b, b'\n' | b'\t' | b'\r' | b' ');
    let first = bytes.iter().position(keep)?;
    let last = bytes.iter().rposition(keep)?;
    (!bytes.contains(&0)).then_some(&bytes[first..=last])
}

pub fn build<'m>(m: &'m Memory, ctx: &World, actor: Tag, change: &Change) -> Option<NativeCommand<'m>> {
    if ctx.player.acting() != Some(actor) {
        return None;
    }
    let target = change.target;
    let country = editable(m, ctx, target, change.is_new).ok()?;
    let flag = &change.flag;
    if target.kind() == 1 {
        let current = Flag::read(m, country.addr() + flags::USUAL, ShieldFlagColor::read(m, country.addr() + COUNTRY_COLOR).ok()?).ok()?;
        if *flag != current {
            return None;
        }
    }
    if change.preview_only {
        // Decline sends the original flag through this same path, even when
        // another country has since registered a matching design.
        let name = country_name(m, ctx, target).ok()?;
        let adj = adjective(m, country).ok()?;
        return names::customize(m, target, name.as_bytes(), adj.as_bytes(), flag, true).ok();
    }
    let noun = trimmed(&change.name)?;
    let adj = trimmed(&change.adjective)?;
    if !names::unique(m, catalog(m).ok()?, target, flag).ok()? {
        return None;
    }
    names::customize(m, target, noun, adj, flag, false).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    fn catalog_for_test() -> Catalog {
        Catalog { maps: 5, emblems: 23, patterns: 17, colors: 7, ..Catalog::default() }
    }

    #[test]
    fn all_six_counters_wrap_in_both_directions() {
        let catalog = catalog_for_test();
        let flag = Flag { map: 0, pattern: 0, ..Flag::default() };
        for (index, count) in [5, 23, 17, 7, 7, 7].into_iter().enumerate() {
            let last = catalog.step(flag, index, false);
            assert_eq!(catalog.counter(last, index), format!("{count}/{count}").as_bytes());
            assert_eq!(catalog.step(last, index, true), flag);
            assert_eq!(catalog.step(catalog.step(flag, index, true), index, false), flag);
            assert_eq!(Catalog::default().step(flag, index, true), flag);
        }
        let unset = Flag::default();
        assert_eq!(catalog.counter(unset, 0), b"1/5");
        assert_eq!(catalog.counter(unset, 2), b"0/17");
        assert_eq!(catalog.step(unset, 0, false).map, 4);
        assert_eq!(catalog.step(unset, 2, true), flag);
    }

    #[test]
    fn random_uses_a_private_generator_and_retries_shared_designs() {
        let mut catalog = catalog_for_test();
        let flag = Flag { map: 3, ..Flag::default() };
        let first = Flag { pattern: 15, colors: [4, 0, 4], emblem: 0, ..flag };
        assert_eq!(catalog.random(flag, 42), first);
        catalog.fixed_seed = Some(42);
        catalog.taken = Box::new([first.key()]);
        assert!(!catalog.unique(Flag { map: 4, colors: [4, 0, 6], ..first }));
        assert!(catalog.unique(Flag { colors: [4, 1, 4], ..first }));
        assert_eq!(catalog.random(flag, 0), Flag { pattern: 2, colors: [0, 4, 5], emblem: 0, ..flag });
        let only = Catalog { maps: 1, patterns: 1, colors: 1, emblems: 1, taken: Box::new([Flag { pattern: 0, ..flag }.key()]), ..Catalog::default() };
        assert!(!only.unique(only.random(flag, 42)));
    }

    #[test]
    fn the_owned_catalog_skips_self_and_rejects_short_color_vectors() {
        extern "C" fn patterns(_: usize) -> i32 {
            17
        }
        let image = Image::new();
        image.i32(FIXED_SEED, 1).i32(SEED, 42).function(PATTERNS.target().rva(), patterns as *const ());
        let m = image.memory();
        let colors = [2i32, 3, 4];
        let first = colors.as_ptr() as u64;
        let node = Object::new(NODE_FLAG + 0x38)
            .i32(map::VALUE, 1)
            .i32(NODE_FLAG + 0x14, 2)
            .i32(NODE_FLAG + 0x18, 3)
            .u64(NODE_FLAG + flags::COLOR_INDICES, first)
            .u64(NODE_FLAG + flags::COLOR_INDICES + 8, first + 12);
        let at = Object::new(0x48)
            .i32(0, 23)
            .vector(MAP_COLORS, &[0; 25])
            .vector(FLAG_COLORS, &[0; 35])
            .points_to(REGISTERED, Object::new(map::NODE_SIZE).u64(map::PARENT, node.at() as u64));
        let owner = Tag(0x0102_0001_0031_304b);
        let other = Tag(0x0102_0002_0032_304b);
        let mut expected = Catalog { fixed_seed: Some(42), ..catalog_for_test() };
        assert_eq!(Catalog::read(m, at.at(), owner).unwrap(), expected);
        expected.taken = Box::new([Design { pattern: 2, emblem: 3, first: 2, second: 3 }]);
        assert_eq!(Catalog::read(m, at.at(), other).unwrap(), expected);
        node.set(NODE_FLAG + flags::COLOR_INDICES + 8, &(first + 8).to_le_bytes());
        assert!(Catalog::read(m, at.at(), other).is_err());
    }

    #[test]
    fn trim_the_games_four_bytes_and_reject_embedded_nuls() {
        let input = |bytes: &[u8]| GameText::from_bytes(bytes).unwrap();
        assert_eq!(trimmed(&input(b"\n \r\t\xe9 x\t ")), Some(b"\xe9 x".as_slice()));
        assert_eq!(trimmed(&input(b"\x0c")), Some(b"\x0c".as_slice()));
        assert_eq!(trimmed(&input(b" \r\n\t")), None);
        assert_eq!(trimmed(&input(b"a\0b")), None);
    }
}
