//! The religion page uses separate descriptions for a tolerance icon and its
//! value. All lists and temporary modifier sets stay on the simulation thread.
use super::*;
use crate::{
    domain::{
        development::{institutions::scaled_sources, modifier_name, texture},
        dialogs::hover::topbar::describe,
        mechanics::curia,
        CheckedCall,
    },
    economy::{
        localized as fill,
        Value::{Fixed, Text},
    },
    modifiers, Country,
};
use eu4_harmony_core_native::{
    containers,
    objects::{
        campaign::functions::{COUNTRY_NAME, RELIGION_TABLE, STATIC_MODIFIERS},
        ModifierSet, NamedModifier, Religion as Faith, RouteOptions,
    },
};

static PAPAL_VALUE: CheckedCall<4> = CheckedCall::direct(0xfe99a6, "e8 95 a2 71 00", "Papal influence with two decimal places");
static PAPAL_EFFECT: CheckedCall<1> = CheckedCall::direct(0xff312d, "e8 6e 5e fe ff", "Papal influence effects");
static REFORM_SCALE: CheckedCall<2> = CheckedCall::direct(0xff306a, "e8 61 73 dc ff", "Reform desire scale");
static CARDINALS: CheckedCall<2> = CheckedCall::direct(0xff0064, "e8 c7 7f dc ff", "Count cardinals for a country");
static CARDINAL_NUMBER: CheckedCall<2> = CheckedCall::direct(0xff0091, "e8 0a 39 71 00", "Format the difference in cardinals");
static CONTROLLER: CheckedCall<2> = CheckedCall::direct(0xff0110, "e8 7b 71 28 ff", "Curia controller of this faith");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0xff41f9, "e8 d2 bb a8 ff", "Religion description");
static CACHED_UNITY: CheckedCall<2> = CheckedCall::direct(0xff09b2, "e8 29 5b 2d ff", "Current religious unity");
static UNITY_EFFECT: CheckedCall<1> = CheckedCall::direct(0xff08d1, "e8 8a 87 fe ff", "Effects of religious unity");
static DISUNITY_EFFECT: CheckedCall<1> = CheckedCall::direct(0xff093c, "e8 0f 86 fe ff", "Effects of religious disunity");
static HARMONIZED: CheckedCall<2> = CheckedCall::direct(0xfef25c, "e8 bf d0 3f ff", "Country harmonized with this religion");
static GROUP_HARMONIZED: CheckedCall<2> = CheckedCall::direct(0xfef273, "e8 48 d1 3f ff", "Country harmonized with this religion group");
static HARMONIZED_LIST: CheckedCall<2> = CheckedCall::direct(0xfeed1d, "e8 1e bc 00 00", "List harmonized faiths");
static YEAR: CheckedCall<1> = CheckedCall::direct(0xfec231, "e8 3a 3b 0e ff", "Year of a religion date");
static TOLERANCE_EFFECT: CheckedCall<2> = CheckedCall::direct(0xfef0de, "e8 8d 9e fe ff", "Additional tolerance modifiers");
pub(super) static NEW_SET: CheckedCall<1> = CheckedCall::direct(0xfef05b, "e8 d0 c7 8f ff", "Construct a tolerance modifier set");
static ASSIGN: CheckedCall<2> = CheckedCall::direct(0xfef077, "e8 64 ae 33 ff", "Assign the tolerance effects");
static COPY: CheckedCall<2> = CheckedCall::direct(0xfeeada, "e8 31 c4 3f ff", "Copy a tolerance modifier set");
static SCALE: CheckedCall<2> = CheckedCall::direct(0xfef099, "e8 82 b8 8f ff", "Scale modifiers by tolerance");
static ADD: CheckedCall<2> = CheckedCall::direct(0xfef0ed, "e8 2e b3 8f ff", "Add the country's tolerance modifiers");
pub(super) static DESCRIBE: CheckedCall<7> = CheckedCall::direct(0xfef118, "e8 83 8c 8f ff", "Describe the combined modifiers");
pub(super) static DESTROY: CheckedCall<1> = CheckedCall::direct(0xfef13d, "e8 6e 53 0a ff", "Destroy a tolerance modifier set");

use eu4_harmony_core_native::objects::country::{Cardinal as NativeCardinal, Curia};
const CARDINAL_BENEFIT: usize = 0x233e050;
pub(super) const NO_COUNTRY: Tag = Tag(RouteOptions::NO_TAG);
pub(super) static SCHOOL_RELATION: CheckedCall<3> = CheckedCall::direct(0xff3ede, "e8 ed 8a db ff", "Religious school relations");
static EXPIRATION: CheckedCall<3> = CheckedCall::direct(0xfe4022, "e8 09 18 70 ff", "Religion modifier expiration date");
const RELIGIOUS: usize = 0x68;
pub(super) const MODIFIER_SPRITE: usize = 0x110;
pub(super) const SCHOOL_PRESENT: usize = 0x88;
pub(super) const SCHOOL_NAME: usize = 0x40;
const TOLERANCE: usize = 0x360;
const INTOLERANCE: usize = 0x370;
const VALID: usize = 0x40;
const UNITY: usize = 0xa8;
const NO_PENALTY: usize = 0xe7;
const MISSIONARY_HERETIC: usize = 0x92;
const MISSIONARY_HEATHEN: usize = 0x93;
const RESISTANCE: i32 = 0x10c;
const TOLERANCE_KINDS: [usize; 3] = [0x7c, 0x7d, 0x7e];
const HERETIC_CAP: usize = 0x1b8;
const HEATHEN_CAP: usize = 0x1b9;

pub(super) fn points() -> Vec<Point> {
    vec![
        EXPIRATION.point(),
        Point::keep(0xfe7cfe, "ff 50 68", "Show this added modifier on the religion page").uses(&[RELIGIOUS]),
        Point::keep(0x11e9d0, "0f b6 81 c0 00 00 00 c3", "Read the religious flag on a named modifier"),
        Point::keep(0xfe3b30, "48 81 c2 10 01 00 00", "Religion modifier sprite override").uses(&[MODIFIER_SPRITE]),
        SCHOOL_RELATION.point(),
        Point::keep(0xff3dfc, "ff 92 88 00 00 00", "Country has a religious school").uses(&[SCHOOL_PRESENT]),
        Point::keep(0xff3e4a, "ff 50 40", "Religious school name key").uses(&[SCHOOL_NAME]),
        PAPAL_VALUE.point(),
        PAPAL_EFFECT.point(),
        REFORM_SCALE.point(),
        Point::keep(0xfe4149, "8b 0d 01 9f 35 01", "Yearly influence per cardinal").uses(&[CARDINAL_BENEFIT]),
        Point::keep(0xfe9cae, "44 8b 56 54", "Active cardinal count").uses(&[Curia::CARDINALS + containers::ARRAY_COUNT]),
        Point::keep(0xfe9cc3, "48 8b 46 48", "Active cardinal array").uses(&[Curia::CARDINALS + containers::ARRAY_DATA]),
        Point::keep(0xfe9ccf, "49 8b 41 20", "Active cardinal home").uses(&[NativeCardinal::PROVINCE]),
        Point::keep(0xfe9cfa, "41 39 41 10", "Active cardinal identity").uses(&[NativeCardinal::ID]),
        CARDINALS.point(),
        CARDINAL_NUMBER.point(),
        CONTROLLER.point(),
        DESCRIPTION.point(),
        CACHED_UNITY.point(),
        UNITY_EFFECT.point(),
        DISUNITY_EFFECT.point(),
        HARMONIZED.point(),
        GROUP_HARMONIZED.point(),
        HARMONIZED_LIST.point(),
        YEAR.point(),
        TOLERANCE_EFFECT.point(),
        NEW_SET.point(),
        ASSIGN.point(),
        COPY.point(),
        SCALE.point(),
        ADD.point(),
        DESCRIBE.point(),
        DESTROY.point(),
        Point::keep(0xfeef92, "48 8d 88 60 03 00 00", "Tolerance effects").uses(&[TOLERANCE]),
        Point::keep(0xfeefa6, "48 8d 88 70 03 00 00", "Intolerance effects").uses(&[INTOLERANCE]),
        Point::keep(0xfef775, "ff 50 40", "Valid religion for tolerance").uses(&[VALID]),
        Point::keep(0xff080f, "41 b8 a8 00 00 00", "Religious unity modifier").uses(&[UNITY]),
        Point::keep(0xff0a34, "ba e7 00 00 00", "No religious unity penalty").uses(&[NO_PENALTY]),
        Point::keep(0xff4664, "c7 44 24 68 92 00 00 00", "Missionary strength against heretics").uses(&[MISSIONARY_HERETIC]),
        Point::keep(0xff4741, "c7 45 30 93 00 00 00", "Missionary strength against heathens").uses(&[MISSIONARY_HEATHEN]),
        Point::keep(0xff44fe, "c7 45 30 0c 01 00 00", "Reform resistance").uses(&[RESISTANCE as usize]),
        Point::keep(0xfeef50, "45 8d 47 7c", "Tolerance of the true faith").uses(&[TOLERANCE_KINDS[0]]),
        Point::keep(0xfef406, "45 8d 47 7d", "Tolerance of heretics").uses(&[TOLERANCE_KINDS[1]]),
        Point::keep(0xfef95f, "45 8d 47 7e", "Tolerance of heathens").uses(&[TOLERANCE_KINDS[2]]),
        Point::keep(0xfef499, "41 b8 b8 01 00 00", "Heretic tolerance limit").uses(&[HERETIC_CAP]),
        Point::keep(0xfef9f0, "41 b8 b9 01 00 00", "Heathen tolerance limit").uses(&[HEATHEN_CAP]),
        Point::keep(0xffa99d, "8b 46 14", "Number of harmonized faiths").uses(&[containers::ARRAY_COUNT]),
        Point::keep(0xffa9d9, "48 8b 56 08", "Array of harmonized faiths").uses(&[containers::ARRAY_DATA]),
        Point::keep(0xfec22a, "48 8d 8b 08 01 00 00", "First date for a tolerance icon").uses(&[Faith::DISCOVERY_DATE]),
        Point::keep(0xfec23b, "48 8d 8b 0c 01 00 00", "Second date for a tolerance icon").uses(&[Faith::ENABLING_DATE]),
        Point::keep(0xfec258, "48 8b 80 c0 20 00 00", "Counts by religion for tolerance icons").uses(&[Country::RELIGION_COUNTS]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secondary {
    pub name: GameText,
    pub frame: i32,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cardinal {
    pub id: u64,
    pub tip: Tip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubModifier {
    pub slot: u64,
    pub sprite: GameText,
    pub texture: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub conversion: [GameText; 2],
    pub modifiers: Box<[Entry]>,
    pub sub_modifiers: Box<[SubModifier]>,
    pub subject_conversion: bool,
    pub cardinals: Box<[Cardinal]>,
    pub sort: [Tip; 4],
    pub current: Tip,
    pub secondary: Option<Secondary>,
    pub unity: i32,
    pub unity_icon: Tip,
    pub unity_value: Tip,
    pub strength: Tip,
    pub tolerance: Tip,
    pub frames: [i32; 3],
    pub icons: [Tip; 3],
    pub values: [Tip; 3],
    pub controller: Option<Tag>,
    pub controller_tip: Tip,
    pub influence: Tip,
    pub open_papacy: Tip,
    pub no_cardinals: Option<Tip>,
    pub desire: Tip,
    pub desire_label: GameText,
    pub resistance: Tip,
    pub resistance_label: GameText,
}

impl Header {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.conversion.iter().map(GameText::byte_len).sum::<usize>()
            + self.sort.iter().map(Tip::bytes).sum::<usize>()
            + entries(&self.modifiers)
            + size_of_val(&*self.sub_modifiers)
            + self.sub_modifiers.iter().map(|s| s.sprite.byte_len() + s.texture.byte_len() + s.tip.bytes()).sum::<usize>()
            + size_of_val(&*self.cardinals)
            + self.cardinals.iter().map(|c| c.tip.bytes()).sum::<usize>()
            + self.current.bytes()
            + self.secondary.as_ref().map_or(0, |s| s.name.byte_len() + s.tip.bytes())
            + self.unity_icon.bytes()
            + self.unity_value.bytes()
            + self.strength.bytes()
            + self.tolerance.bytes()
            + self.icons.iter().chain(&self.values).map(Tip::bytes).sum::<usize>()
            + self.controller_tip.bytes()
            + self.resistance.bytes()
            + self.resistance_label.byte_len()
            + self.influence.bytes()
            + self.open_papacy.bytes()
            + self.no_cardinals.as_ref().map_or(0, Tip::bytes)
            + self.desire.bytes()
            + self.desire_label.byte_len()
    }
}

pub(super) fn heading(name: &[u8]) -> Vec<u8> {
    [b"\xa7Y", name, b"\xa7!\n"].concat()
}

fn country_name(m: &Memory, tag: Tag) -> GResult<Vec<u8>> {
    Ok(game_string::read(m, COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?)?)
}

pub(super) fn influence(m: &Memory, ctx: &Ctx) -> GResult<GameText> {
    let amount = ctx.country.papal_influence(m)?;
    text(game_string::written(m, |out| PAPAL_VALUE.target().call(m, [out, &raw const amount as usize, 2, 0]))?.1)
}

pub(super) fn strength_label(m: &Memory, values: usize, index: i32) -> GResult<GameText> {
    fill(m, c"MISSIONARY_STRENGTH", [(c"VAL", Fixed(modifiers::value(m, values, index)?))])
}

fn sources(m: &Memory, values: usize, index: usize, title: &str) -> GResult<Vec<u8>> {
    let mut main = heading(localized(m, title)?.as_bytes());
    main.extend(scaled_sources(m, values, index, false)?.into_bytes());
    Ok(main)
}

fn strength(m: &Memory, values: usize) -> GResult<Tip> {
    let main = sources(m, values, conversion::STRENGTH as usize, "GLOBAL_MISSIONARY_STRENGTH")?;
    let mut delayed = Vec::new();
    // Both branches assign to the same delayed string. Heathen strength
    // replaces heretic strength when both have sources.
    for (index, key) in
        [(MISSIONARY_HERETIC, "MODIFIER_GLOBAL_HERETIC_MISSIONARY_STRENGTH"), (MISSIONARY_HEATHEN, "MODIFIER_GLOBAL_HEATHEN_MISSIONARY_STRENGTH")]
    {
        let detail = scaled_sources(m, values, index, false)?;
        if !detail.is_empty() {
            delayed = heading(localized(m, key)?.as_bytes());
            delayed.extend(detail.into_bytes());
        }
    }
    Ok(Tip::new(text(main)?, text(delayed)?))
}

impl Header {
    fn papacy(&mut self, m: &Memory, ctx: &Ctx, values: usize, db: usize) -> GResult<()> {
        let Some(curia::PapacyContext { curia: at, .. }) = curia::papacy(m, ctx.country)? else { return Ok(()) };
        self.resistance_label = strength_label(m, values, RESISTANCE)?;
        let mut resistance = sources(m, values, RESISTANCE as usize, "MODIFIER_RELIGIOUS_CONVERSION_RESISTANCE")?;
        trim_trailing_newlines(&mut resistance);
        self.resistance = Tip::new(text(resistance)?, localized(m, "MODIFIER_RELIGIOUS_CONVERSION_RESISTANCE_DRO")?);
        if at == 0 || m.u8(at + curia::CURIA_ACTIVE)? == 0 {
            return Ok(());
        }
        let country = ctx.country.addr();
        let mut amount = 0i32;
        let (mut delayed, mut main) = game_string::written(m, |main| {
            game_string::written(m, |delayed| aspects::PAPAL_INFLUENCE.call(m, [country, &raw mut amount as usize, main, delayed])).map(|(_, lines)| lines)
        })?;
        let effects = describe(m, PAPAL_EFFECT.target().call(m, [country])?, NO_COUNTRY)?;
        if !effects.is_empty() {
            delayed.push(b'\n');
            delayed.extend(localized(m, "PAPAL_INFLUENCE_EFFECT")?.into_bytes());
            delayed.push(b'\n');
            delayed.extend(effects);
        }
        trim_trailing_newlines(&mut main);
        trim_trailing_newlines(&mut delayed);
        self.influence = Tip::new(text(main)?, text(delayed)?);
        let desire = m.i32(at + curia::DESIRE)?.wrapping_mul(100);
        let color = if desire < 25000 {
            b'W'
        } else if desire < 50000 {
            b'Y'
        } else {
            b'R'
        };
        let mut value = vec![0xa7, color];
        value.extend(game_string::written(m, |out| PAPAL_VALUE.target().call(m, [out, &raw const desire as usize, 0, 0]))?.1);
        value.extend_from_slice(b"%\xa7!");
        self.desire_label = text(value)?;
        self.desire.main = localized(m, "REFORM_DESIRE_TOOLTIP")?;
        let mut scale = 0i32;
        REFORM_SCALE.target().call(m, [at, &raw mut scale as usize])?;
        if scale > 1000 {
            self.desire.delayed = fill(m, c"REFORM_DESIRE_SCALE_TOOLTIP", [(c"SCALE", Fixed(scale - 1000))])?;
        }
        let mut raw = 0u64;
        CONTROLLER.target().call(m, [at, &raw mut raw as usize])?;
        let ours = CARDINALS.target().call(m, [at, ctx.player.0 as usize])? as i32;
        let mut cardinals = Vec::new();
        let benefit = balance(m, m.i32(m.at(CARDINAL_BENEFIT))?, 2)?;
        let curia = Curia::from_addr(at).ok_or_else(|| "missing curia".to_owned())?;
        for card in curia.cardinals().read(m, 4096)? {
            let Some(p) = card.province(m)? else { continue };
            if p.owner(m)?.index() != ctx.player.index() {
                continue;
            }
            let name = province_name(m, p)?;
            let tip = fill(m, c"CARDINAL_NEW", [(c"HOME", Text(name.as_bytes())), (c"BENEFIT", Text(benefit.as_bytes()))])?;
            cardinals.push(Cardinal { id: card.id(m)?, tip: tip.into() });
        }
        self.cardinals = cardinals.into();
        if self.cardinals.is_empty() {
            self.no_cardinals = Some(Tip::from(localized(m, "NO_ACTIVE_CARDINALS")?));
        }
        let theirs = CARDINALS.target().call(m, [at, raw as usize])? as i32;
        let num = game_string::written(m, |out| CARDINAL_NUMBER.target().call(m, [out, (1 - ours + theirs) as usize]))?.1;
        self.open_papacy = Tip::from(fill(m, c"OPEN_PAPACY", [(c"NUM", Text(&num))])?);
        let tag = Tag(raw);
        if tag.valid() {
            self.controller = Some(tag);
            self.controller_tip.main = fill(m, c"PAPACY_CONTROLLER", [(c"NAME", Text(&country_name(m, tag)?))])?;
            let set = m.ptr(db + curia::CONTROLLER_MODIFIER)?;
            if set != 0 && m.call(m.vslot(set, curia::HAS_BENEFITS)?, &[set])? as u8 != 0 {
                let mut delayed = localized(m, "CURIA_BENEFIT")?.into_bytes();
                delayed.extend(describe(m, set, NO_COUNTRY)?);
                self.controller_tip.delayed = text(delayed)?;
            }
        }
        Ok(())
    }

    fn unity(&mut self, m: &Memory, ctx: &Ctx, name: &[u8], values: usize) -> GResult<()> {
        let c = ctx.country.addr();
        let mut main = localized(m, "RELIGIUS_UNITY_LABEL_D")?.into_bytes();
        if modifiers::value(m, values, UNITY as i32)? != 0 {
            main.push(b'\n');
            main.extend(scaled_sources(m, values, UNITY, false)?.into_bytes());
        }
        let mut effects = describe(m, UNITY_EFFECT.target().call(m, [c])?, NO_COUNTRY)?;
        effects.push(b'\n');
        effects.extend(describe(m, DISUNITY_EFFECT.target().call(m, [c])?, NO_COUNTRY)?);
        self.unity_icon = Tip::new(text(main)?, text(effects.clone())?);
        let mut current = 0i32;
        CACHED_UNITY.target().call(m, [c, &raw mut current as usize])?;
        let lead = if current == 1000 {
            fill(m, c"RELIG_PERFECT", [(c"RELIGION", Text(name)), (c"COUNTRY", Text(&country_name(m, ctx.player)?))])?
        } else if modifiers::has(m, c, NO_PENALTY)? {
            localized(m, "NO_RELIGIOUS_UNITY_PENALTY")?
        } else {
            fill(m, c"RELIG_PROBLEMS", [(c"RELIGION", Text(name))])?
        };
        let (_, main) = game_string::written(m, |out| {
            game_string::append_checked(m, out, lead.as_bytes())?;
            conversion::UNITY.call(m, [c, &raw mut self.unity as usize, 0, out])
        })?;
        let mut delayed = localized(m, "RELIG_UNITY_EFFECT")?.into_bytes();
        delayed.push(b'\n');
        delayed.extend(effects);
        self.unity_value = Tip::new(text(main)?, text(delayed)?);
        Ok(())
    }

    fn religion(&mut self, m: &Memory, faith: Faith, name: &[u8], secondary: Option<Faith>) -> GResult<()> {
        let mut main = heading(name);
        let mut delayed = Vec::new();
        if let Some(other) = secondary {
            let other_name = other.name().read(m)?;
            let mut lines = describe(m, other.secondary_modifiers().addr(), NO_COUNTRY)?;
            lines.push(b'\n');
            lines.extend(describe(m, other.province_modifiers().addr(), NO_COUNTRY)?);
            let mut second = fill(m, c"SECONDARY_RELIGION_NAME", [(c"NAME", Text(&other_name))])?.into_bytes();
            second.push(b'\n');
            second.extend_from_slice(&lines);
            main.extend(fill(m, c"SECONDARY_RELIGION_BONUS", [(c"NAME", Text(&other_name))])?.into_bytes());
            main.push(b'\n');
            main.extend(lines);
            main.extend_from_slice(b"\n\n");
            main.extend(game_string::written(m, |out| DESCRIPTION.target().call(m, [other.addr(), out]))?.1);
            delayed.extend(fill(m, c"SECONDARY_RELIGION_PRIMARY_BONUS", [(c"NAME", Text(name))])?.into_bytes());
            delayed.push(b'\n');
            self.secondary = Some(Secondary {
                frame: other.icon(m)?,
                name: text(other_name)?,
                tip: Tip::new(text(second)?, fill(m, c"SECONDARY_RELIGION_DESC", [(c"NAME", Text(name))])?),
            });
        }
        let primary = if secondary.is_some() { &mut delayed } else { &mut main };
        primary.extend(describe(m, faith.country_modifiers().addr(), NO_COUNTRY)?);
        primary.push(b'\n');
        primary.extend(describe(m, faith.province_modifiers().addr(), NO_COUNTRY)?);
        primary.extend_from_slice(b"\n\n");
        primary.extend(game_string::written(m, |out| DESCRIPTION.target().call(m, [faith.addr(), out]))?.1);
        self.current = Tip::new(text(main)?, text(delayed)?);
        Ok(())
    }
}

// A country uses its own extra modifiers after scaling. The general
// explanation uses only the two definitions and negates intolerance.
pub(super) fn scaled(m: &Memory, source: usize, factor: i32, extra: Option<usize>) -> GResult<Vec<u8>> {
    let mut storage = [0u64; (ModifierSet::NAME + game_string::OBJECT) / 8];
    let set = storage.as_mut_ptr() as usize;
    if extra.is_some() {
        NEW_SET.target().call(m, [set])?;
    } else {
        COPY.target().call(m, [set, source])?;
    }
    let result = (|| -> GResult<Vec<u8>> {
        if extra.is_some() {
            ASSIGN.target().call(m, [set, source])?;
        }
        SCALE.target().call(m, [set, &raw const factor as usize])?;
        if let Some(addition) = extra {
            ADD.target().call(m, [set, addition])?;
        }
        Ok(game_string::written(m, |out| DESCRIBE.target().call(m, [set, out, 0, 0, 0, NO_COUNTRY.0 as usize, 0]))?.1)
    })();
    DESTROY.target().call(m, [set])?;
    result
}

fn tolerance_heading(m: &Memory, db: usize) -> GResult<Tip> {
    let mut delayed = localized(m, "TOLERANCE_EFFECTS_DESC")?.into_bytes();
    delayed.push(b'\n');
    delayed.extend(describe(m, m.ptr(db + TOLERANCE)?, NO_COUNTRY)?);
    if !delayed.ends_with(b"\n") {
        delayed.push(b'\n');
    }
    delayed.push(b'\n');
    delayed.extend(localized(m, "INTOLERANCE_EFFECTS_DESC")?.into_bytes());
    delayed.push(b'\n');
    delayed.extend(scaled(m, m.ptr(db + INTOLERANCE)?, -1000, None)?);
    Ok(Tip::new(localized(m, "TOLERANCE_DESC")?, text(delayed)?))
}

fn tolerance_value(m: &Memory, ctx: &Ctx, values: usize, db: usize, kind: usize, value: i32) -> GResult<Tip> {
    let key = ["MODIFIER_TOLERANCE_OWN", "MODIFIER_TOLERANCE_HERETIC", "MODIFIER_TOLERANCE_HEATHEN"][kind];
    let mut main = heading(localized(m, key)?.as_bytes());
    let lines = scaled_sources(m, values, TOLERANCE_KINDS[kind], false)?;
    main.extend(trim(m, lines.as_bytes())?.into_bytes());
    if kind != 0 {
        let (cap, key) = if kind == 1 { (HERETIC_CAP, c"MAX_TOLERANCE_HERETICS") } else { (HEATHEN_CAP, c"MAX_TOLERANCE_HEATHENS") };
        main.extend_from_slice(b"\n\n");
        main.extend(fill(m, key, [(c"MAX", Fixed(modifiers::value(m, values, cap as i32)?))])?.into_bytes());
    }
    let set = m.ptr(db + if value >= 0 { TOLERANCE } else { INTOLERANCE })?;
    let extra = TOLERANCE_EFFECT.target().call(m, [ctx.country.addr(), kind])?;
    let mut delayed = localized(m, "FOLLOWING_EFFECTS")?.into_bytes();
    delayed.push(b'\n');
    delayed.extend(scaled(m, set, value, Some(extra))?);
    Ok(Tip::new(text(main)?, text(delayed)?))
}

// The true faith rounds to the nearest tenth before choosing a color.
// The other two values retain their sign and truncate the fractional part.
pub(super) fn own_label(value: i32) -> GResult<GameText> {
    label((value + 50 * value.signum()) / 100 * 100)
}

pub(super) fn label(value: i32) -> GResult<GameText> {
    let color = if value < -1000 {
        b'R'
    } else if value < 2000 {
        b'Y'
    } else {
        b'G'
    };
    let mut bytes = vec![0xa7, color];
    if value < 0 {
        bytes.push(b'-');
    }
    let magnitude = value.unsigned_abs();
    bytes.extend(format!("{}.{}", magnitude / 1000, magnitude / 100 % 10).bytes());
    text(bytes)
}

fn valid(m: &Memory, faith: Faith) -> GResult<bool> {
    Ok(m.call(m.vslot(faith.addr(), VALID)?, &[faith.addr()])? as u8 != 0)
}

fn own_icon(m: &Memory, name: &[u8], secondary: Option<Faith>, harmonized: &[usize]) -> GResult<GameText> {
    if let Some(other) = secondary {
        return fill(m, c"TOLERANCE_OWN_AND_SYNCRETIC", [(c"FAITH", Text(name)), (c"SYNCRETIC", Text(&other.name().read(m)?))]);
    }
    if !harmonized.is_empty() {
        // The list formatter only reads the game's array data and count.
        let mut array = [0usize; 3];
        array[containers::ARRAY_DATA / 8] = harmonized.as_ptr() as usize;
        array[containers::ARRAY_COUNT / 8] = (harmonized.len() << 32) | harmonized.len();
        let lines = game_string::written(m, |out| HARMONIZED_LIST.target().call(m, [out, array.as_ptr() as usize]))?.1;
        if !lines.is_empty() {
            let key = if harmonized.len() == 1 { c"TOLERANCE_OWN_AND_HARMONIZED_SINGLE" } else { c"TOLERANCE_OWN_AND_HARMONIZED" };
            return fill(m, key, [(c"FAITH", Text(name)), (c"HARMONIZEDLIST", Text(&lines))]);
        }
    }
    fill(m, c"TOLERANCE_OWN", [(c"FAITH", Text(name))])
}

fn tolerance_list(mut heading: Vec<u8>, names: &[u8]) -> GResult<Tip> {
    heading.extend_from_slice(b":\xa7Y");
    heading.extend_from_slice(names);
    heading.extend_from_slice(b"\xa7!");
    Ok(Tip::from(text(heading)?))
}

impl Header {
    fn icons(&mut self, m: &Memory, ctx: &Ctx, faith: Faith, name: &[u8], secondary: Option<Faith>) -> GResult<()> {
        let group = |r: Faith| m.ptr(r.addr() + denominations::RELIGION_GROUP);
        let own = group(faith)?;
        let other = ctx.country.secondary_religion(m)?.map(group).transpose()?;
        let harmony = secondary.is_none() && denominations::HAS_HARMONY.call(m, [faith.addr()])? as u8 != 0;
        let mut harmonized = Vec::new();
        let heretic = localized(m, "TOLERANCE_HERETIC")?.into_bytes();
        let heathen = localized(m, "TOLERANCE_HEATHEN")?.into_bytes();
        let mut heretic_names = Vec::new();
        let mut heathen_names = Vec::new();
        let counts = ctx.country.religion_counts(m)?;
        let mut best = [-1; 3];
        self.frames = [faith.icon(m)?, 1, 1];
        let db = RELIGION_TABLE.call(m, [])?;
        for at in containers::pointers(m, db + rites::ALL, containers::MOST)? {
            let Some(r) = Faith::from_addr(at) else { continue };
            let g = group(r)?;
            let exists = valid(m, r)?;
            // The icon frame uses the most represented faith even if the
            // country has since harmonized with it.
            if exists
                && r != faith
                && counts != 0
                && (YEAR.target().call(m, [at + Faith::DISCOVERY_DATE])? as i32 <= 1 || YEAR.target().call(m, [at + Faith::ENABLING_DATE])? as i32 > 1)
            {
                let index = r.index(m)?;
                if (0..=containers::MOST as i32).contains(&index) {
                    let count = m.i32(counts + index as usize * 4)?;
                    let kind = if g == own { 1 } else { 2 };
                    if count > best[kind] {
                        best[kind] = count;
                        self.frames[kind] = r.icon(m)?;
                    }
                }
            }
            let c = ctx.country.addr();
            if HARMONIZED.target().call(m, [c, at])? as u8 != 0 || (g != 0 && GROUP_HARMONIZED.target().call(m, [c, g])? as u8 != 0) {
                if harmony {
                    harmonized.push(at);
                }
                continue;
            }
            if rites::AVAILABLE.call(m, [at])? as u8 == 0 {
                continue;
            }
            let list = if g == own && r != faith && Some(r) != secondary {
                &mut heretic_names
            } else if exists && g != own && Some(g) != other {
                &mut heathen_names
            } else {
                continue;
            };
            list.push(b'\n');
            list.extend(r.name().read(m)?);
        }
        self.icons =
            [Tip::from(own_icon(m, name, secondary, &harmonized)?), tolerance_list(heretic, &heretic_names)?, tolerance_list(heathen, &heathen_names)?];
        Ok(())
    }
}

pub(super) fn school(m: &Memory, country: Country) -> GResult<Tip> {
    let at = country.school(m)?;
    if at == 0 || m.call(m.vslot(at, SCHOOL_PRESENT)?, &[at])? as u8 == 0 {
        return Ok(localized(m, "RELIGION_VIEW_NO_SCHOOL_TOOLTIP")?.into());
    }
    let name = m.call(m.vslot(at, SCHOOL_NAME)?, &[at])?;
    let name = localized(m, &game_string::key(m, name)?)?;
    let key = game_string::key(m, at + denominations::SCHOOL_KEY)?;
    let desc = localized(m, &format!("{key}_desc"))?;
    let relation = game_string::written(m, |out| SCHOOL_RELATION.target().call(m, [at, out, at]))?.1;
    let mut delayed = fill(m, c"RELIGION_VIEW_BANNER_DELAYED", [(c"RELATION", Text(&relation))])?.into_bytes();
    trim_trailing_newlines(&mut delayed);
    Ok(Tip::new(fill(m, c"RELIGION_VIEW_BANNER_INSTANT", [(c"NAME", Text(name.as_bytes())), (c"DESC", Text(desc.as_bytes()))])?, text(delayed)?))
}

fn trim_trailing_newlines(bytes: &mut Vec<u8>) {
    while bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
}

// The lower list shows entire sets added to the country's own set, in
// addition order. Only the upper list switches to the secondary faith.
fn sub_modifiers(m: &Memory, country: Country, modifiers: usize) -> GResult<Box<[SubModifier]>> {
    let own = ModifierSet::from_addr(modifiers).ok_or_else(|| "missing country modifiers".to_owned())?;
    let mut rows = Vec::new();
    let mut named = Vec::new();
    for set in own.added().read(m, containers::MOST)? {
        let at = set.addr();
        if m.call(m.vslot(at, RELIGIOUS)?, &[at])? as u8 == 0 {
            continue;
        }
        let sprite = text(game_string::read(m, at + MODIFIER_SPRITE)?)?;
        let texture = if sprite.is_empty() { texture(m, at, 0)? } else { GameText::empty() };
        let mut effects = describe(m, at, NO_COUNTRY)?;
        if rows.is_empty() {
            named = country.named_modifiers().read(m, containers::MOST)?;
        }
        for entry in &named {
            if entry.set(m)? != Some(set) {
                continue;
            }
            let expires = entry.expires(m)?;
            if expires > NamedModifier::NEVER {
                let date = game_string::written(m, |out| EXPIRATION.target().call(m, [&raw const expires as usize, out, 0]))?.1;
                effects.push(b'\n');
                effects.extend(fill(m, c"EXPIRES_ON", [(c"DATE", Text(&date))])?.into_bytes());
            }
            break;
        }
        rows.push(SubModifier { slot: rows.len() as u64, sprite, texture, tip: Tip::new(modifier_name(m, at)?, text(effects)?) });
    }
    Ok(rows.into_boxed_slice())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, faith: Faith, modifiers: usize, values: [i32; 3]) -> GResult<Box<Header>> {
    let db = STATIC_MODIFIERS.call(m, [])?;
    let mut h = Box::<Header>::default();
    h.conversion = [localized(m, "CONVERT")?, localized(m, "HARMONIZE")?];
    for (tip, key) in h.sort.iter_mut().zip(["SORT_NAME", "SORT_RELIGION", "SORT_TIME", "SORT_UNITY"]) {
        *tip = localized(m, key)?.into();
    }
    let name = faith.name().read(m)?;
    let secondary = match ctx.country.secondary_religion(m)? {
        Some(other) if valid(m, other)? => Some(other),
        _ => None,
    };
    h.modifiers = rites::details::conversion_modifiers(m, NO_COUNTRY, secondary.unwrap_or(faith), secondary.is_some())?;
    h.sub_modifiers = sub_modifiers(m, ctx.country, modifiers)?;
    h.subject_conversion = forts::drilling(m)?;
    h.religion(m, faith, &name, secondary)?;
    h.papacy(m, ctx, modifiers, db)?;
    h.unity(m, ctx, &name, modifiers)?;
    h.strength = strength(m, modifiers)?;
    h.tolerance = tolerance_heading(m, db)?;
    h.icons(m, ctx, faith, &name, secondary)?;
    for (kind, value) in values.into_iter().enumerate() {
        h.values[kind] = tolerance_value(m, ctx, modifiers, db, kind, value)?;
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn religion_page_keeps_added_set_order_and_the_first_matching_expiration() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        extern "C" fn unused(_: usize) -> usize {
            0
        }
        extern "C" fn religious(_: usize) -> usize {
            1
        }
        extern "C" fn title(at: usize) -> usize {
            at + 0x18
        }
        extern "C" fn describe(_: usize, out: usize, _: usize, _: usize, _: usize, tag: usize, _: usize) -> usize {
            if tag == NO_COUNTRY.0 as usize {
                unsafe { game_string::set_inline(out as *mut u8, b"effects") };
            }
            out
        }
        extern "C" fn date(raw: &i32, out: usize, _: usize) -> usize {
            if *raw == NamedModifier::NEVER + 2 {
                unsafe { game_string::set_inline(out as *mut u8, b"day") };
            }
            out
        }
        extern "C" fn localize(out: usize, key: *const std::ffi::c_char, args: usize, count: usize) -> usize {
            if count == 1 && unsafe { std::ffi::CStr::from_ptr(key) } == c"EXPIRES_ON" {
                let value = unsafe { game_string::text((args + game_string::VALUE_TEXT) as *const u8) };
                if value == b"day" {
                    unsafe { game_string::set_inline(out as *mut u8, b"until day") };
                }
            }
            out
        }
        let image = Image::new();
        image
            .function(game_string::DESTROY_AT.rva(), unused as *const ())
            .function(game_string::VALUE_NEW.rva(), unused as *const ())
            .function(game_string::VALUE_DESTROY.rva(), unused as *const ())
            .function(EXPIRATION.target().rva(), date as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ());
        let make = |name, sprite, predicate: *const ()| {
            let table = Object::new(RELIGIOUS + 8)
                .u64(RELIGIOUS, predicate as u64)
                .u64(0x40, title as *const () as u64)
                .u64(crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT, describe as *const () as u64);
            Object::new(MODIFIER_SPRITE + game_string::OBJECT).points_to(0, table).string(0x18, name).string(MODIFIER_SPRITE, sprite)
        };
        let a = make("first", "GFX_first", religious as *const ());
        let b = make("second", "", religious as *const ());
        let other = make("hidden", "unused", unused as *const ());
        let own = Object::new(0x50).vector(ModifierSet::ADDED, &[a.at() as u64, other.at() as u64, b.at() as u64]);
        let named = |set: &Object, day| {
            let item = Object::new(0x50).u64(NamedModifier::SET, set.at() as u64).i32(NamedModifier::EXPIRES, day);
            (item, false)
        };
        let country = Object::new(Country::NAMED_MODIFIERS + 24)
            .list(Country::NAMED_MODIFIERS, vec![named(&b, NamedModifier::NEVER), named(&a, NamedModifier::NEVER + 2), named(&b, NamedModifier::NEVER + 2)]);
        let rows = sub_modifiers(image.memory(), Country::from_addr(country.at()).unwrap(), own.at()).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tip.main.as_bytes(), b"first");
        assert_eq!(rows[0].tip.delayed.as_bytes(), b"effects\nuntil day");
        assert_eq!(rows[0].sprite.as_bytes(), b"GFX_first");
        assert_eq!(rows[1].tip.main.as_bytes(), b"second");
        assert_eq!(rows[1].tip.delayed.as_bytes(), b"effects");
        assert!(rows[1].sprite.is_empty() && rows[1].texture.is_empty());
    }

    #[test]
    fn tolerance_lists_close_yellow_even_without_a_religion() {
        for heading in [b"TOLERANCE_HERETIC", b"TOLERANCE_HEATHEN"] {
            for names in [b"".as_slice(), b"\nA\nB"] {
                let tip = tolerance_list(heading.to_vec(), names).unwrap();
                assert_eq!(tip.main.as_bytes(), [heading.as_slice(), b":\xa7Y", names, b"\xa7!"].concat());
            }
        }
    }

    #[test]
    fn tolerance_uses_game_text_colors_and_the_native_rounding_boundary() {
        assert_eq!(heading(b"Latin\xe9"), b"\xa7YLatin\xe9\xa7!\n");
        let mut resistance = heading(b"Resistance to Reformation");
        trim_trailing_newlines(&mut resistance);
        assert_eq!(resistance, b"\xa7YResistance to Reformation\xa7!");
        let mut delayed = b"Each year you gain \xa7G+1.49\xa7! Papal Influence.\n\n".to_vec();
        trim_trailing_newlines(&mut delayed);
        assert_eq!(delayed, b"Each year you gain \xa7G+1.49\xa7! Papal Influence.");
        assert_eq!(own_label(1950).unwrap().as_bytes(), b"\xa7G2.0");
        assert_eq!(own_label(-1049).unwrap().as_bytes(), b"\xa7Y-1.0");
        assert_eq!(label(-1049).unwrap().as_bytes(), b"\xa7R-1.0");
        assert_eq!(label(-25).unwrap().as_bytes(), b"\xa7Y-0.0");
    }

    #[test]
    fn header_accounts_for_both_strings_and_optional_faith() {
        let pair = Tip::new(number(12).unwrap(), number(345).unwrap());
        let h = Header {
            conversion: [number(1).unwrap(), number(23).unwrap()],
            sub_modifiers: Box::new([SubModifier { slot: 0, sprite: number(123).unwrap(), texture: GameText::empty(), tip: pair.clone() }]),
            secondary: Some(Secondary { name: number(12).unwrap(), frame: 1, tip: pair.clone() }),
            icons: std::array::from_fn(|_| pair.clone()),
            values: std::array::from_fn(|_| pair.clone()),
            no_cardinals: Some(pair.clone()),
            controller_tip: pair,
            ..Header::default()
        };
        assert_eq!(h.bytes(), size_of::<Header>() + size_of::<SubModifier>() + 10 * 5 + 2 + 3 + 3);
    }
}
