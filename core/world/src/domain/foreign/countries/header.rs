//! The country at the top of the diplomacy page. The simulation owns the
//! calculation, the native text temporaries and the two directions of opinion.
use super::super::{dependencies::values::FORMAT_FIXED, len, relations, text};
use super::{GameText, IMPROVE, REPUTATION, SCORE, SLOTS};
use crate::domain::{
    development::institutions::scaled_sources,
    dialogs::{formatting::Values, war::append_literal},
    CheckedCall,
};
use crate::{
    commands::movement::SETTING,
    domain::{
        bar::GLOW_TAG,
        development::DRILLING,
        governance::{self, cultures::SLOTS_MAX},
        mechanics::SIGNED_BALANCE,
        HRE,
    },
    flags::WORLD_OPTIONS,
    modifiers, Country, Ctx, GResult, Tag, MAX_UNITS,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions, CountryManager, CountryRelation, Person, Technology},
    points::{GameFunction, Point},
};

const RANK_TITLE: GameFunction<1> = GameFunction::at(0x317a60);
const RULER_TITLE: GameFunction<2> = GameFunction::at(0x315ab0);
const FULL_NAME: GameFunction<2> = GameFunction::at(functions::PERSON_FULL_NAME);
pub(in crate::domain) const SHORT_NAME: GameFunction<2> = GameFunction::at(0xa4b230);
const OMIT_TITLE: GameFunction<2> = GameFunction::at(0xa4c180);
const IN_UNION: GameFunction<2> = GameFunction::at(0x3d7b10);
const HIDE_AI: GameFunction<2> = GameFunction::at(0x75cb10);
const PERSONALITY: GameFunction<2> = GameFunction::at(0x18fe70);
const ATTITUDE: GameFunction<2> = GameFunction::at(0xa67200);
const IDEAS: GameFunction<1> = GameFunction::at(0x332750);
const CORRUPTION: GameFunction<2> = GameFunction::at(0x325070);
pub(in crate::domain) const PERCENTAGE: GameFunction<5> = GameFunction::at(0x14bbe90);
const CAN_SEE_FORCES: GameFunction<2> = GameFunction::at(0x378fc0);
const EXTRA_MANPOWER: GameFunction<2> = GameFunction::at(0x34dd70);
const SOLDIERS: GameFunction<3> = GameFunction::at(0x14bf2e0);
const SHIPS: GameFunction<4> = GameFunction::at(0x14bef40);
const MANPOWER: GameFunction<3> = GameFunction::at(0xae9170);
const HAS_RELIGION: usize = 0x40;
const HAS_SCHOOL: usize = 0x88;
const SCHOOL_SPRITE: usize = 0x110;
const RULER_HIGHLIGHT: usize = 0x28a8;
const FRAME: usize = 0x10;
const ADM_POLICIES: usize = 0x15c;
const DIP_POLICIES: usize = 0x18c;
const MIL_POLICIES: usize = 0x1bc;
const REVANCHISM: usize = 0xed8;
const HIDE_STRENGTH: usize = 0x5c;
const FOG: usize = 0x28;
const ARMY: usize = 0x80;
const FLEET: usize = 0x88;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Default))]
pub struct Header {
    pub capital: Option<crate::domain::ProvinceId>,
    pub glow: bool,
    pub hre: bool,
    pub rank: i32,
    pub title: GameText,
    pub religion: i32,
    pub secondary: Option<i32>,
    pub school: Option<GameText>,
    pub tech_group: i32,
    pub personality: i32,
    pub ruler: GameText,
    pub ruler_gender: Option<i32>,
    pub ruler_adm: GameText,
    pub ruler_dip: GameText,
    pub ruler_mil: GameText,
    pub heir: Option<GameText>,
    pub heir_gender: Option<i32>,
    pub heir_info: Option<GameText>,
    pub election: Option<GameText>,
    pub cultures: GameText,
    pub improve: GameText,
    pub slots: GameText,
    pub reputation: GameText,
    pub towards: Option<Direction>,
    pub from: Option<Direction>,
    pub ideas: GameText,
    pub policies: GameText,
    pub revanchism: GameText,
    pub score: GameText,
    pub corruption: GameText,
    pub spy: GameText,
    pub prestige: GameText,
    pub stability: GameText,
    pub adm: GameText,
    pub dip: GameText,
    pub mil: GameText,
    pub forces: Forces,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Direction {
    pub opinion: GameText,
    pub attitude: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(Default))]
pub struct Forces {
    pub land: GameText,
    pub navy: GameText,
    pub manpower: GameText,
}

impl Header {
    pub(super) fn bytes(&self) -> usize {
        [
            &self.title,
            &self.ruler,
            &self.ruler_adm,
            &self.ruler_dip,
            &self.ruler_mil,
            &self.cultures,
            &self.improve,
            &self.slots,
            &self.reputation,
            &self.ideas,
            &self.policies,
            &self.revanchism,
            &self.score,
            &self.corruption,
            &self.spy,
            &self.prestige,
            &self.stability,
            &self.adm,
            &self.dip,
            &self.mil,
            &self.forces.land,
            &self.forces.navy,
            &self.forces.manpower,
        ]
        .into_iter()
        .map(len)
        .sum::<usize>()
            + [&self.school, &self.heir, &self.heir_info, &self.election].into_iter().flatten().map(len).sum::<usize>()
            + [&self.towards, &self.from].into_iter().flatten().map(|d| len(&d.opinion)).sum::<usize>()
    }
}

fn fixed(m: &Memory, value: i32, suffix: &[u8]) -> GResult<GameText> {
    let mut buf = [0u8; 64];
    FORMAT_FIXED.call(m, [buf.as_mut_ptr() as usize, &raw const value as usize, 0, 0])?;
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    text([&buf[..end], suffix].concat())
}

fn forces(m: &Memory, ctx: &Ctx, c: Country, target: Tag) -> GResult<Forces> {
    if ctx.player != target {
        let options = m.ptr(ctx.world.addr() + WORLD_OPTIONS)?;
        if (m.i32(options + HIDE_STRENGTH)? != 0 || m.i32(options + FOG)? != 0) && CAN_SEE_FORCES.call(m, [ctx.country.addr(), target.0 as usize])? as u8 == 0 {
            let unknown = text(game_string::localized(m, c"DIPLO_UNIT_FORCES_UNKNOWN".as_ptr() as usize)?)?;
            return Ok(Forces { land: unknown.clone(), navy: unknown.clone(), manpower: unknown });
        }
    }
    let mut men = 0i32;
    let mut ships = 0usize;
    for unit in c.units().read(m, MAX_UNITS)? {
        if m.call(m.vslot(unit.addr(), ARMY)?, &[unit.addr()])? as u8 != 0 {
            for regiment in unit.regiments().read(m, MAX_UNITS)? {
                men = men.wrapping_add(regiment.strength(m)?);
            }
        } else if m.call(m.vslot(unit.addr(), FLEET)?, &[unit.addr()])? as u8 != 0 {
            ships = ships.wrapping_add(unit.regiments().len(m, MAX_UNITS)?);
        }
    }
    let scaled = men.wrapping_mul(1000);
    let mut navy = [0u8; 32];
    SHIPS.call(m, [ships, navy.as_mut_ptr() as usize, navy.len(), 2])?;
    let mut extra = 0i32;
    EXTRA_MANPOWER.call(m, [c.addr(), &raw mut extra as usize])?;
    let manpower = c.manpower(m)?.wrapping_add(extra);
    let other = manpower;
    Ok(Forces {
        land: text(game_string::written(m, |out| SOLDIERS.call(m, [out, &raw const scaled as usize, 0]))?.1)?,
        navy: text(&navy[..navy.iter().position(|&b| b == 0).unwrap_or(navy.len())])?,
        manpower: text(game_string::written(m, |out| MANPOWER.call(m, [out, &raw const manpower as usize, &raw const other as usize]))?.1)?,
    })
}

fn gender(m: &Memory, person: Person) -> GResult<i32> {
    Ok(if person.female(m)? { 1 } else { 2 })
}

struct Ruler {
    label: GameText,
    gender: Option<i32>,
}

fn ruler(m: &Memory, c: Country, person: Person) -> GResult<Ruler> {
    let mut label = if m.u8(c.addr() + RULER_HIGHLIGHT)? != 0 { b"\xa7R".to_vec() } else { b"\xa7!".to_vec() };
    if IN_UNION.call(m, [c.addr(), 0])? as u8 != 0 {
        let tag = c.overlord(m)?;
        let other = functions::COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?;
        label.extend(game_string::localized_with(m, c"PERSONAL_UNION_WITH".as_ptr() as usize, &[(c"OTHER", &game_string::read(m, other)?)])?);
        return Ok(Ruler { label: text(label)?, gender: None });
    }
    let full = game_string::written(m, |out| FULL_NAME.call(m, [person.addr(), out]))?.1;
    label.extend(game_string::written(m, |out| RULER_TITLE.call(m, [c.addr(), out]))?.1);
    label.push(b' ');
    label.extend_from_slice(&full);
    // The game first drops the title, then asks for a short name if
    // the full name alone still exceeds the byte limit.
    if label.len() > 32 || OMIT_TITLE.call(m, [person.addr(), 1])? as u8 != 0 {
        label = full;
        if label.len() > 32 {
            label = game_string::written(m, |out| SHORT_NAME.call(m, [person.addr(), out]))?.1;
        }
    }
    Ok(Ruler { label: text(label)?, gender: Some(gender(m, person)?) })
}

fn signed_label(score: i32) -> GResult<GameText> {
    text(if score > 0 { format!("+{score}") } else { score.to_string() })
}

fn direction(m: &Memory, source: Country, other: Tag, human: bool) -> GResult<Direction> {
    let rec = source.relations().get(m, other.index() as usize, 32768)?.ok_or_else(|| "missing diplomatic relation".to_string())?;
    let attitude = ATTITUDE.call(m, [rec.addr(), usize::from(human)])?;
    let frame = if attitude == 0 { None } else { Some(m.call(m.vslot(attitude, ATTITUDE_FRAME)?, &[attitude])? as i32) };
    let score = crate::domain::opinion(m, source, other)?;
    Ok(Direction { opinion: signed_label(i32::from(score))?, attitude: frame })
}

const HEIR_INFO: GameFunction<6> = GameFunction::at(0xf1ab50);
const FOREIGN_CANDIDATE: usize = 0xa8;
const CANDIDATE_TAG: usize = 0x150;
const ATTITUDE_FRAME: usize = 0x68;
const RELATION_LIMIT: usize = 0x9c8;
const RELATION_MAIN: usize = 0x9d0;
const RELATION_DELAYED: usize = 0x9f0;
const TITLE_END: usize = 0xefe852;
const LIMIT_END: usize = 0xefe90d;
const OPINION_START: usize = 0xefed77;
const OPINION_END: usize = 0xefed29;
const DESCRIPTION_START: usize = 0xefee12;
const DESCRIPTION_END: usize = 0xefee5c;
static MAX_RELATIONS: CheckedCall<4> = CheckedCall::direct(0xefe938, "e8 73 bc 2a ff", "Diplomatic slot limit");
static SLOT_DESC: CheckedCall<2> = CheckedCall::direct(0xefeaf8, "e8 b3 67 b7 ff", "Describe a supported relation");

// The hover routine copies two strings cached by the page update. Use
// the same relation order and separators as the update, including the
// line ending after the last supported relation. The visible count comes
// from the same pass, so it always agrees with the listed countries.
pub(super) fn supported_relations(m: &Memory, c: Country, owner: &mut Values<'_, 324>) -> GResult<GameText> {
    let literal = |site| game_string::written(m, |out| append_literal(m, out, site)).map(|(_, bytes)| bytes);
    let values = modifiers::values(m, c.addr())?;
    let limit = modifiers::value(m, values, SLOTS as i32)? / 1000;
    owner.put(RELATION_LIMIT, &limit.to_le_bytes())?;
    let mut delayed = game_string::written(m, |out| {
        MAX_RELATIONS.target().call(m, [out, c"MAX_RELATIONS".as_ptr() as usize, c"VALUE".as_ptr() as usize, &raw const limit as usize])
    })?
    .1;
    delayed.extend(literal(LIMIT_END)?);
    delayed.extend_from_slice(scaled_sources(m, values, SLOTS, false)?.as_bytes());
    let mut main = game_string::localized(m, c"SUPPORTED_RELATIONS".as_ptr() as usize)?;
    main.extend(literal(TITLE_END)?);
    let opinion_start = literal(OPINION_START)?;
    let opinion_end = literal(OPINION_END)?;
    let description_start = literal(DESCRIPTION_START)?;
    let description_end = literal(DESCRIPTION_END)?;
    let manager = CountryManager::current(m)?.ok_or_else(|| "missing country manager".to_string())?;
    let table = manager.list(m)?.ok_or_else(|| "missing country table".to_string())?;
    let count = manager.named_count(m)? as usize;
    if count > crate::MAX_COUNTRY_TAG_SLOTS || count > manager.count(m)? as usize {
        return Err("diplomacy country count exceeds the country table".to_string().into());
    }
    let source = c.tag(m)?;
    let mut used_slots = 0;
    for index in 0..count {
        let Some(other) = table.get(m, index)? else { continue };
        let tag = other.tag(m)?;
        if tag.index() == source.index() || (other.owned_count(m)? == 0 && tag.kind() != 7) {
            continue;
        }
        let Some(record) = c.relations().get(m, tag.index() as usize, 32768)? else { continue };
        let (used, description) = game_string::written(m, |out| SLOT_DESC.target().call(m, [record.addr(), out]))?;
        if used as u8 == 0 {
            continue;
        }
        let opinion = super::OpinionValue::read(m, other, source, false)?;
        main.extend_from_slice(super::name(m, other)?.as_bytes());
        main.extend_from_slice(&opinion_start);
        main.extend_from_slice(opinion.label.as_bytes());
        main.extend_from_slice(&opinion_end);
        main.extend_from_slice(&description_start);
        main.extend(description);
        main.extend_from_slice(&description_end);
        used_slots += 1;
    }
    if used_slots == 0 {
        main = game_string::localized(m, c"SUPPORTED_RELATIONS_NONE".as_ptr() as usize)?;
    }
    owner.string(RELATION_MAIN, &text(main)?)?;
    owner.string(RELATION_DELAYED, &text(delayed)?)?;
    owner.put(RELATION_DELAYED + game_string::OBJECT, &[1, 0, 0, 1])?;
    relations::slots(used_slots, limit)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        MAX_RELATIONS.point(),
        SLOT_DESC.point(),
        Point::keep(0xefe76d, "41 89 96 c8 09 00 00", "Cached diplomatic slot count").uses(&[RELATION_LIMIT]),
        Point::keep(0xefe7a3, "48 c7 45 d0 01 00 00 01", "Supported relations tooltip flags"),
        Point::keep(0xefe7ab, "49 8d 9e d0 09 00 00", "Cached supported relations").uses(&[RELATION_MAIN]),
        Point::keep(0xefe953, "49 8d 8e f0 09 00 00", "Cached diplomatic slot modifiers").uses(&[RELATION_DELAYED]),
        Point::keep(TITLE_END, "48 8d 15 7f e4 d3 00", "Supported relations heading separator"),
        Point::keep(LIMIT_END, "48 8d 15 88 40 d3 00", "Maximum relations heading separator"),
        Point::keep(OPINION_START, "48 8d 15 52 bc d3 00", "Relation opinion separator"),
        Point::keep(OPINION_END, "48 8d 15 e4 c0 d3 00", "End relation opinion color"),
        Point::keep(DESCRIPTION_START, "48 8d 15 9b ce d3 00", "Relation description separator"),
        Point::keep(DESCRIPTION_END, "4c 8d 05 d5 21 d6 00", "Relation line ending"),
        Point::keep(RANK_TITLE, "48 89 5c 24 08 57 48 83 ec 20 8b 99 60 28 00 00", "Diplomatic government rank title").uses(&[Country::GOVERNMENT_RANK]),
        Point::keep(RULER_TITLE, "40 53 48 83 ec 20 4c 8b 81 80 12 00 00 48 8b da", "Diplomatic ruler title").uses(&[Country::RULER]),
        Point::keep(SHORT_NAME, "48 89 5c 24 08 57 48 83 ec 20 48 8b da 48 8b f9", "Short ruler name"),
        Point::keep(OMIT_TITLE, "40 53 48 83 ec 20 48 8b d9 84 d2 74 12 48 8b 01", "Whether to omit a ruler's title"),
        Point::keep(IN_UNION, "48 83 ec 28 4c 8b ca 4c 8b d1 e8 d1 fe ff ff", "Junior partner in a personal union"),
        Point::keep(HIDE_AI, "4c 8b 81 48 1d 00 00 48 8b 81 50 1d 00 00", "Check whether to hide AI personality"),
        Point::keep(PERSONALITY, "40 53 57 48 83 ec 48 33 ff 44 0f b6 da 48 8b d9", "Displayed personality"),
        Point::keep(ATTITUDE, "40 55 57 48 83 ec 48 33 ff 48 8b e9 89 7c 24 60", "Displayed attitude"),
        Point::keep(IDEAS, "48 83 ec 18 4c 8b 89 38 14 00 00 4c 8b c1", "Ideas in paid groups"),
        Point::keep(CORRUPTION, "48 89 54 24 10 53 48 83 ec 40 48 8b da", "Diplomatic corruption text"),
        Point::keep(PERCENTAGE, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Signed diplomatic percentage"),
        Point::keep(CAN_SEE_FORCES, "4c 8b 49 20 48 8b 05 05 49 fc 01 48 c1 ea 20", "Country military intelligence"),
        Point::keep(EXTRA_MANPOWER, "45 33 c0 4c 8b c9 44 89 02 0f b7 89 b8 10 00 00", "Additional manpower"),
        Point::keep(SOLDIERS, "40 56 48 83 ec 40 48 8b f1 48 89 6c 24 58", "Abbreviate soldier count"),
        Point::keep(SHIPS, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 56", "Format ship count"),
        Point::keep(MANPOWER, "48 89 5c 24 10 48 89 74 24 18 48 89 4c 24 08 55", "Diplomatic manpower text"),
        Point::keep(HEIR_INFO, "48 89 5c 24 10 48 89 6c 24 18 48 89 4c 24 08 57", "Heir age and claim"),
        Point::keep(0xefd991, "ff 52 40", "Secondary religion present").uses(&[HAS_RELIGION]),
        Point::keep(0xefdac7, "ff 90 88 00 00 00", "Religious school present").uses(&[HAS_SCHOOL]),
        Point::keep(0xefdaf2, "48 81 c2 10 01 00 00", "Religious school sprite").uses(&[SCHOOL_SPRITE]),
        Point::keep(0xeffa29, "41 80 bf a8 28 00 00 00", "Highlight ruler's name").uses(&[RULER_HIGHLIGHT]),
        Point::keep(0xeff70e, "49 8d 8f d8 03 00 00", "Diplomacy reads country strategy").uses(&[Country::STRATEGY]),
        Point::keep(0xeff71a, "8b 50 10", "Personality icon frame").uses(&[FRAME]),
        Point::keep(0xefb990, "ff 52 68", "Attitude icon frame").uses(&[ATTITUDE_FRAME]),
        Point::keep(0xefe0c0, "41 8b 8f 5c 01 00 00 41 03 8f 8c 01 00 00 41 03 8f bc 01 00 00", "Active policy counts").uses(&[
            ADM_POLICIES,
            DIP_POLICIES,
            MIL_POLICIES,
        ]),
        Point::keep(0xefe180, "41 8b 8f d8 0e 00 00", "Revanchism").uses(&[REVANCHISM]),
        Point::keep(0xefad41, "83 79 5c 00 75 06 83 79 28 00", "Force visibility settings").uses(&[HIDE_STRENGTH, FOG]),
        Point::keep(0xefae09, "ff 90 80 00 00 00", "Count army regiments").uses(&[ARMY]),
        Point::keep(0xefae41, "ff 90 88 00 00 00", "Count fleet ships").uses(&[FLEET]),
        Point::keep(0xefffec, "ff 90 a8 00 00 00", "Elective heir supported by a country").uses(&[FOREIGN_CANDIDATE]),
        Point::keep(0xf00014, "48 8b 8f 50 01 00 00", "Elective heir's country tag").uses(&[CANDIDATE_TAG]),
    ]
}

#[derive(Default)]
struct Succession {
    name: Option<GameText>,
    gender: Option<i32>,
    info: Option<GameText>,
    election: Option<GameText>,
}

fn succession(m: &Memory, c: Country) -> GResult<Succession> {
    let reforms = functions::REFORMS.call(m, [c.addr()])?;
    if governance::HEREDITARY.target().call(m, [reforms])? as u8 == 0 {
        let election = governance::election(m, c.addr(), reforms)?;
        return Ok(Succession { election: (!election.is_empty()).then_some(election), ..Default::default() });
    }
    if let Some(heir) = c.heir(m)? {
        let p = heir.addr();
        if m.call(m.vslot(p, Person::PRESENT)?, &[p])? as u8 != 0 {
            let mut name = game_string::written(m, |out| FULL_NAME.call(m, [p, out]))?.1;
            if governance::ELECTIVE.target().call(m, [reforms])? as u8 != 0 && m.call(m.vslot(p, FOREIGN_CANDIDATE)?, &[p])? as u8 != 0 {
                name.extend_from_slice(b" - @");
                name.extend_from_slice(&Tag(m.u64(p + CANDIDATE_TAG)?).0.to_le_bytes()[..3]);
            }
            let age = functions::AGE.call(m, [p])? as i32;
            let mut value = 0i32;
            let claim = m.call(m.vslot(p, governance::CLAIM_VALUE)?, &[p, &raw mut value as usize])?;
            // HEIR_INFO moves the temporary claim string into its localisation
            // values. On return that string is empty and can be destroyed.
            let info = game_string::with_output(m, |description| {
                governance::CLAIM.target().call(m, [description, claim])?;
                game_string::written(m, |out| HEIR_INFO.call(m, [out, 0, 0, &raw const age as usize, 0, description]))
            })?
            .1;
            return Ok(Succession { name: Some(text(name)?), gender: Some(gender(m, heir)?), info: Some(text(info)?), election: None });
        }
    }
    Ok(Succession { name: Some(text(game_string::localized(m, c"NO_HEIR".as_ptr() as usize)?)?), ..Default::default() })
}

pub(super) fn read(m: &Memory, ctx: &Ctx, c: Country, target: Tag) -> GResult<Header> {
    let own = target == ctx.player;
    let at = c.addr();
    let person = c.ruler(m)?.ok_or_else(|| "missing diplomatic ruler".to_string())?;
    let ruler = ruler(m, c, person)?;
    let succession = succession(m, c)?;
    let secondary = match c.secondary_religion(m)? {
        Some(r) if m.call(m.vslot(r.addr(), HAS_RELIGION)?, &[r.addr()])? as u8 != 0 => Some(r.icon(m)?),
        _ => None,
    };
    let school = if secondary.is_none() && SETTING.call(m, [m.at(DRILLING)])? as u8 != 0 {
        let school = c.school(m)?;
        if school != 0 && m.call(m.vslot(school, HAS_SCHOOL)?, &[school])? as u8 != 0 {
            Some(text(game_string::read(m, school + SCHOOL_SPRITE)?)?)
        } else {
            None
        }
    } else {
        None
    };
    let levels = if let Some(t) = c.technology(m)? { t.levels().read(m, 128)? } else { Vec::new() };
    let level = |key| -> GResult<GameText> { text(levels.get(m.i32(m.at(key))? as usize).copied().unwrap_or_default().to_string()) };
    let mut score = 0i32;
    SCORE.target().call(m, [at, &raw mut score as usize])?;
    let values = modifiers::values(m, at)?;
    let improve = modifiers::value(m, values, IMPROVE as i32)?;
    let policies = m.i32(at + ADM_POLICIES)?.wrapping_add(m.i32(at + DIP_POLICIES)?).wrapping_add(m.i32(at + MIL_POLICIES)?);
    let show_ai = HIDE_AI.call(m, [ctx.world.addr(), target.0 as usize])? as u8 == 0;
    let personality = PERSONALITY.call(m, [at + Country::STRATEGY, usize::from(show_ai)])?;
    let prestige = c.prestige(m)?;
    let slots = if own {
        GameText::empty()
    } else {
        let mut dummy_slots = Values::<324>::new(m);
        supported_relations(m, ctx.country, &mut dummy_slots)?
    };
    let viewer_values = if own { values } else { modifiers::values(m, ctx.country.addr())? };
    let rep = modifiers::value(m, viewer_values, REPUTATION as i32)?;
    let reputation = text(game_string::written(m, |out| SIGNED_BALANCE.call(m, [out, &raw const rep as usize, 2, 1, 0]))?.1)?;
    let capital = c.capital(m)?.map(|p| p.id(m)).transpose()?.and_then(|id| u32::try_from(id).ok()).and_then(crate::domain::ProvinceId::new);
    let mut h = Header {
        capital,
        glow: GLOW_TAG.target().call(m, [target.0 as usize])? as u8 != 0 && m.u8(at + Country::SHIELD_GLOW)? != 0,
        hre: c.capital(m)?.map(|p| p.hidden(m)).transpose()?.unwrap_or_default() & HRE as u8 != 0,
        rank: c.government_rank(m)?,
        title: text(game_string::read(m, RANK_TITLE.call(m, [at])?)?)?,
        religion: c.state_religion(m)?.map(|r| r.icon(m)).transpose()?.unwrap_or_default(),
        secondary,
        school,
        tech_group: c.tech_group(m)?.map(|g| g.index(m)).transpose()?.unwrap_or_default(),
        personality: m.i32(personality + FRAME)?,
        ruler: ruler.label,
        ruler_gender: ruler.gender,
        ruler_adm: text(person.adm(m)?.to_string())?,
        ruler_dip: text(person.dip(m)?.to_string())?,
        ruler_mil: text(person.mil(m)?.to_string())?,
        heir: succession.name,
        heir_gender: succession.gender,
        heir_info: succession.info,
        election: succession.election,
        cultures: text((SLOTS_MAX.call(m, [at, 0])? as i32).to_string())?,
        improve: text(game_string::written(m, |out| PERCENTAGE.call(m, [out, &raw const improve as usize, 0, 1, 1]))?.1)?,
        slots,
        reputation,
        towards: None,
        from: None,
        ideas: text((IDEAS.call(m, [at])? as i32).to_string())?,
        policies: text(policies.to_string())?,
        revanchism: fixed(m, m.i32(at + REVANCHISM)?, b"%")?,
        score: fixed(m, score, b"")?,
        corruption: text(game_string::written(m, |out| CORRUPTION.call(m, [at, out]))?.1)?,
        spy: text("-")?,
        prestige: text(format!("{}{}", if prestige < 0 { "-" } else { "" }, prestige.unsigned_abs() / 1000))?,
        stability: signed_label(c.stability(m)? / 1000)?,
        adm: level(Technology::ADM)?,
        dip: level(Technology::DIP)?,
        mil: level(Technology::MIL)?,
        forces: forces(m, ctx, c, target)?,
    };
    if !own {
        let humans = ctx.world.humans();
        let human = humans.len(m, 32768)? == 0 || humans.get(m, target.index() as usize, 32768)?.is_some_and(|v| v != 0);
        h.towards = Some(direction(m, c, ctx.player, human)?);
        h.from = Some(direction(m, ctx.country, target, true)?);
        let rec = ctx.country.relations().get(m, target.index() as usize, 32768)?.ok_or_else(|| "missing spy network".to_string())?;
        h.spy = text((m.u16(rec.addr() + CountryRelation::NETWORK)? as i16 / 100).to_string())?;
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_opinions_have_only_a_positive_sign_and_no_color() {
        for (score, expected) in [(-200, "-200"), (0, "0"), (23, "+23")] {
            assert_eq!(signed_label(score).unwrap().as_bytes(), expected.as_bytes());
        }
    }
}
