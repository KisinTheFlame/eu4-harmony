use super::{acts, diplomacy::*, len, rows, text, Choice, Command, GameText, Tab};
use crate::{
    commands::{self, Block},
    country,
    domain::{discovered, opinion, CheckedCall, RelationFlags, Relations},
    Country, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    containers, game_string,
    layout::NativeObject,
    memory::Memory,
    objects::{campaign::functions, diplomacy::classes, AcceptanceFactor, DiplomaticAction, StructVec, Technology},
    points::{GameFunction, Point},
};
use std::{collections::HashSet, ffi::CString};

const TECH_TYPE: GameFunction<2> = GameFunction::at(0xa491f0);
const COUNTRY_TITLE: GameFunction<3> = GameFunction::at(0x3bf150);
static GREAT_POWERS_ENABLED: CheckedCall<0> = CheckedCall::direct(0xf11436, "e8 a5 81 21 ff", "Show Great Power rank on the shield");
static GREAT_POWER_RANK: CheckedCall<4> = CheckedCall::direct(0xf1145a, "e8 51 e4 8b ff", "Diplomacy shield Great Power rank");
const VITAL_LIST: usize = 0x13c0;
const INTEREST_LIST: usize = 0x1378;
const EXCHANGE: u32 = 0x3bd3;
const FAVORS_COST: usize = 0x40;
const TRUST_GAIN: usize = 0x44;
const PLAYER_ATTITUDE: usize = 0x25;
const BLOCK_OFFENSIVE: usize = 0x2418;
const SET_ATTITUDE: usize = 0x32cd;
const ATTITUDE_FIELD: usize = 0x32cc;
const WAR_TOGGLE: usize = 0x3361;
const FROM: usize = 0x28e2;
const TO: usize = 0x28e3;
static MANUAL: CheckedCall<1> = CheckedCall::direct(0xefa8b3, "e8 08 b0 b7 ff", "manual player attitude");
static SCORE: CheckedCall<2> = CheckedCall::direct(0xefe292, "e8 99 81 3c ff", "diplomacy target score");
const IMPROVE: usize = 0x94;
const REPUTATION: usize = 0x85;
const SLOTS: usize = 0x9f;
const OPINION_CHECK_PLAYER: usize = 0x7480;
const OPINION_PLAYER_ACTIVE: usize = 0x7484;
static OPINION_LINES: CheckedCall<4> = CheckedCall::direct(0x38389f, "e8 0c 01 00 00", "Count and describe opinion before any correction");
static NEIGHBOR: CheckedCall<2> = CheckedCall::direct(0xefc5d4, "e8 07 cd 22 ff", "opinion neighbor filter");
const CATEGORY: usize = 0xa0;
const PLAYERS: usize = 0xa50;
const PLAYER_TAG: usize = 0x24;
const NEXT: usize = 0x60;
const EXTRA: usize = 0x2218;
const ACCESS: usize = 0x80;
const COUNT: usize = 0x8c;
const STRIDE: usize = 16;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xefb523, "48 81 c2 c0 13 00 00", "viewer vital provinces").uses(&[VITAL_LIST]),
        Point::keep(0xefb557, "48 8b 9b 78 13 00 00", "viewer interests filtered by ownership").uses(&[INTEREST_LIST]),
        Point::keep(TECH_TYPE, "40 53 48 83 ec 20 48 8b d9 85 d2 74 63 83 ea 01", "Localized technology category"),
        Point::keep(COUNTRY_TITLE, "48 89 5c 24 18 48 89 54 24 10 55 56 57 48 8d 6c", "Country title on the diplomacy shield"),
        GREAT_POWERS_ENABLED.point(),
        GREAT_POWER_RANK.point(),
        OPINION_LINES.point(),
        Point::keep(0x383881, "80 b8 80 74 00 00 00 74 0d 80 b8 84 74 00 00 00 0f 84 da 00 00 00", "When opinion uses just the stored score")
            .uses(&[OPINION_CHECK_PLAYER, OPINION_PLAYER_ACTIVE]),
        NEIGHBOR.point(),
        SCORE.point(),
        Point::keep(0xeebd14, "44 89 45 40 44 89 5d 44", "one press of the favors for trust button").uses(&[FAVORS_COST, TRUST_GAIN]),
        MANUAL.point(),
        Point::keep(0xefa908, "80 7c d1 25 04", "manual neutral attitude").uses(&[PLAYER_ATTITUDE]),
        Point::keep(0x2a9f2b, "49 81 c2 18 24 00 00 4d 8b 4a 08", "blocked offensive allies").uses(&[BLOCK_OFFENSIVE]),
        Point::keep(0xf166b0, "c7 40 44 cd 32 00 00", "attitude command").uses(&[SET_ATTITUDE]),
        Point::keep(0xf0ea62, "c7 40 44 61 33 00 00", "offensive war participation").uses(&[WAR_TOGGLE]),
        Point::keep(0x2a8f75, "ba e2 28 00 00", "attitude sender").uses(&[FROM]),
        Point::keep(0x2a9017, "ba e3 28 00 00", "attitude target").uses(&[TO]),
        Point::keep(0x2a9080, "ba cc 32 00 00", "attitude command value").uses(&[ATTITUDE_FIELD]),
        Point::keep(0x2a8729, "ba e2 28 00 00", "offensive alliance sender").uses(&[FROM]),
        Point::keep(0x2a87ca, "ba e3 28 00 00", "offensive alliance target").uses(&[TO]),
        Point::keep(0xefd747, "8b 92 60 28 00 00", "government rank").uses(&[Country::GOVERNMENT_RANK]),
        Point::keep(0xefd8a0, "41 b8 94 00 00 00", "improve relations modifier").uses(&[IMPROVE]),
        Point::keep(0xefe748, "41 b8 9f 00 00 00", "relations limit modifier").uses(&[SLOTS]),
        Point::keep(0xefeff1, "41 b8 85 00 00 00", "diplomatic reputation modifier").uses(&[REPUTATION]),
        Point::keep(0xf0c3fa, "ff 90 a0 00 00 00", "diplomatic action category").uses(&[CATEGORY]),
        Point::keep(0xefc441, "48 8b 89 50 0a 00 00", "opinion human players").uses(&[PLAYERS]),
        Point::keep(0xefc460, "48 8b 41 24 48 8b 49 60", "opinion human country").uses(&[PLAYER_TAG, NEXT]),
        Point::keep(0xefc58a, "4d 8b 96 18 22 00 00 4d 8b 8e 20 22 00 00", "additional hostile tags").uses(&[EXTRA, EXTRA + 8]),
        Point::keep(0xefc4c4, "48 8b 8a 80 00 00 00 4c 63 82 8c 00 00 00", "military access records").uses(&[ACCESS, COUNT]),
        Point::keep(0xefc4e2, "39 01 0f 84 f7 00 00 00 48 83 c1 10", "military access record stride").uses(&[STRIDE]),
    ]
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub checked: bool,
    pub choice: Choice,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interest {
    pub id: u32,
    pub name: GameText,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diplomacy {
    pub buttons: Box<[super::ButtonTip]>,
    pub shield: GameText,
    pub show_opinions: GameText,
    pub tech_tips: [GameText; 3],
    pub interests: Box<[Interest]>,
    pub feedback: Box<[Feedback]>,
    pub target: Tag,
    pub rank: i32,
    pub reputation: GameText,
    pub improve: GameText,
    pub slots: GameText,
    pub score: GameText,
    pub rivals_label: GameText,
    pub name: GameText,
    pub ruler: GameText,
    pub heir: GameText,
    pub ruler_adm: GameText,
    pub ruler_dip: GameText,
    pub ruler_mil: GameText,
    pub adm: GameText,
    pub dip: GameText,
    pub mil: GameText,
    pub ideas: GameText,
    pub prestige: GameText,
    pub stability: GameText,
    pub corruption: GameText,
    pub manpower: GameText,
    pub legitimacy: GameText,
    pub provinces: GameText,
    pub development: GameText,
    pub towards: OpinionValue,
    pub from: OpinionValue,
    pub trust: GameText,
    pub favors: GameText,
    pub opinions: Box<[Opinion]>,
    pub actions: Box<[Action]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpinionValue {
    pub score: i16,
    pub label: GameText,
    pub tooltip: GameText,
}
impl OpinionValue {
    pub(in crate::domain) fn for_player(m: &Memory, ctx: &Ctx, source: Country, player: Tag) -> GResult<Self> {
        Self::read(m, source, player, describe_opinions(m, ctx)?)
    }

    fn read(m: &Memory, source: Country, target: Tag, describe: bool) -> GResult<Self> {
        let score = opinion(m, source, target)?;
        Self::with_score(m, source, target, score, describe)
    }

    fn with_score(m: &Memory, source: Country, target: Tag, score: i16, describe: bool) -> GResult<Self> {
        let mut label = if score > 0 { b"\xa7G+".to_vec() } else { b"\xa7R".to_vec() };
        label.extend_from_slice(score.to_string().as_bytes());
        label.extend_from_slice(b"\xa7!");
        // The outer query posts a correction when the live count differs from
        // the displayed score. Only its inner formatter belongs in a read.
        let tooltip = if describe {
            text(game_string::written(m, |out| OPINION_LINES.target().call(m, [source.addr(), target.0 as usize, out, 0]))?.1)?
        } else {
            GameText::empty()
        };
        Ok(Self { score, label: text(label)?, tooltip })
    }
    fn bytes(&self) -> usize {
        len(&self.label) + len(&self.tooltip)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opinion {
    pub tag: Tag,
    pub name: GameText,
    pub towards: OpinionValue,
    pub from: OpinionValue,
    pub flags: RelationFlags,
    pub relationships: GameText,
    pub neighbor: bool,
    pub human: bool,
    pub hostile: bool,
    pub access: bool,
    pub rival: Option<Choice>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub category: u32,
    pub group: GameText,
    pub name: GameText,
    pub choice: Choice,
    pub score: Option<i32>,
    pub reasons: GameText,
}
impl Diplomacy {
    pub(super) fn bytes(&self) -> usize {
        rows(&self.buttons, |t| len(&t.main))
            + rows(&self.interests, |i| len(&i.name))
            + rows(&self.feedback, |f| f.choice.bytes())
            + len(&self.name)
            + len(&self.shield)
            + len(&self.show_opinions)
            + self.tech_tips.iter().map(len).sum::<usize>()
            + len(&self.reputation)
            + len(&self.improve)
            + len(&self.slots)
            + len(&self.score)
            + len(&self.rivals_label)
            + len(&self.ruler)
            + len(&self.heir)
            + len(&self.adm)
            + len(&self.dip)
            + len(&self.mil)
            + len(&self.ruler_adm)
            + len(&self.ruler_dip)
            + len(&self.ruler_mil)
            + len(&self.ideas)
            + len(&self.prestige)
            + len(&self.stability)
            + len(&self.manpower)
            + len(&self.corruption)
            + len(&self.legitimacy)
            + len(&self.provinces)
            + len(&self.development)
            + len(&self.trust)
            + len(&self.favors)
            + self.towards.bytes()
            + self.from.bytes()
            + rows(&self.opinions, |o| len(&o.name) + len(&o.relationships) + o.towards.bytes() + o.from.bytes() + o.rival.as_ref().map_or(0, Choice::bytes))
            + rows(&self.actions, |a| len(&a.name) + len(&a.group) + a.choice.bytes() + len(&a.reasons))
    }
}
pub(super) fn name(m: &Memory, c: Country) -> GResult<GameText> {
    let at = functions::COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?;
    text(game_string::read(m, at)?)
}
fn shield(m: &Memory, ctx: &Ctx, c: Country, target: Tag) -> GResult<GameText> {
    let (_, mut title) = game_string::written(m, |out| COUNTRY_TITLE.call(m, [c.addr(), out, 0]))?;
    if GREAT_POWERS_ENABLED.target().call(m, [])? as u8 != 0 {
        let powers = m.ptr(ctx.world.addr() + crate::domain::mechanics::POWERS)?;
        if powers != 0 {
            title.push(b'\n');
            title.extend(game_string::written(m, |out| GREAT_POWER_RANK.target().call(m, [powers, out, target.0 as usize, 0]))?.1);
        }
    }
    text(title)
}

fn describe_opinions(m: &Memory, ctx: &Ctx) -> GResult<bool> {
    Ok(m.u8(ctx.world.addr() + OPINION_CHECK_PLAYER)? == 0 || m.u8(ctx.world.addr() + OPINION_PLAYER_ACTIVE)? != 0)
}

pub(in crate::domain) fn tech_tip(m: &Memory, kind: usize, level: &GameText) -> GResult<GameText> {
    let (_, category) = game_string::written(m, |out| TECH_TYPE.call(m, [out, kind]))?;
    text(game_string::localized_with(m, c"CV_DIPLOMACY_TECH_LEVEL".as_ptr() as usize, &[(c"NAME", &category), (c"LEVEL", level.as_bytes())])?)
}

fn access(m: &Memory, c: Country, tag: Tag) -> GResult<bool> {
    if functions::COUNTRY_ACCESS.call(m, [c.addr(), tag.0 as usize, 1, 0, 0])? as u8 != 0 {
        return Ok(true);
    }
    let Some(record) = c.relations().get(m, tag.index() as usize, 32768)? else { return Ok(false) };
    let Some(d) = record.diplomacy(m)? else { return Ok(false) };
    let count = m.i32(d.addr() + COUNT)? as usize;
    if count > 32768 {
        return Err("military access count".to_string().into());
    }
    let base = m.ptr(d.addr() + ACCESS)?;
    let other = i32::from(record.other(m)?.index());
    for i in 0..count {
        if m.i32(base + i * STRIDE)? == other {
            return Ok(true);
        }
    }
    Ok(false)
}
fn rival(m: &Memory, ctx: &Ctx, tag: Tag, remove: bool) -> GResult<Option<Choice>> {
    let (check, key) = if remove { (CAN_DROP_RIVAL, "remove_rival") } else { (CAN_RIVAL, "add_rival") };
    let (may, why) = game_string::written(m, |s| check.call(m, [ctx.country.addr(), tag.0 as usize, s]))?;
    if may as u8 == 0 && !remove {
        return Ok(None);
    }
    let written = commands::write(key, Block::new().tag("country", ctx.player.letters()).tag("rival", tag.letters()));
    Ok(Some(Choice { tooltip: text(why)?, command: if may as u8 != 0 { Some(Command::new(ctx.player, Some(tag), written)?) } else { None } }))
}
fn feedback(m: &Memory, ctx: &Ctx, c: Country, target: Tag) -> GResult<Box<[Feedback]>> {
    let Some(record) = ctx.country.relations().get(m, target.index() as usize, 32768)? else { return Ok(Box::new([])) };
    let flags = Relations::read(m, ctx.country)?.flags(target, c.overlord(m)?).bits();
    let ally = flags & RelationFlags::ALLY != 0;
    let manual = MANUAL.target().call(m, [record.addr()])? as u8 != 0;
    let current = m.u8(record.addr() + PLAYER_ATTITUDE)?;
    let first = m.ptr(ctx.country.addr() + BLOCK_OFFENSIVE)?;
    let end = m.ptr(ctx.country.addr() + BLOCK_OFFENSIVE + 8)?;
    let mut join = true;
    for i in 0..containers::span(first, end, 8, 32768)? {
        if Tag(m.u64(first + i * 8)?).index() == target.index() {
            join = false;
            break;
        }
    }
    let token = |n: usize| commands::type_name(m, n as u32).ok_or_else(|| format!("missing feedback token {n:#x}"));
    let mut result = Vec::new();
    for (index, key) in
        ["MANAGE_MANUAL", "attitude_friendly", "attitude_hostile", "attitude_threatened", "attitude_neutral", "JOIN_OFFENSIVE_WARS"].into_iter().enumerate()
    {
        let wars = index == 5;
        let checked = match index {
            0 => manual,
            5 => join,
            _ => manual && usize::from(current) == index,
        };
        let allowed = if wars {
            ally
        } else {
            flags & (RelationFlags::RIVAL | RelationFlags::SUBJECT | RelationFlags::ALLY) == 0 && (index == 0 || (manual && !checked))
        };
        let mut block = Block::new().tag(&token(FROM)?, ctx.player.letters()).tag(&token(TO)?, target.letters());
        if !wars {
            block = block.word(&token(ATTITUDE_FIELD)?, index);
        }
        let written = commands::write(&token(if wars { WAR_TOGGLE } else { SET_ATTITUDE })?, block);
        let choice = Choice {
            tooltip: localized(m, key.as_bytes().to_vec())?,
            command: if allowed { Some(Command::new(ctx.player, Some(target), written)?) } else { None },
        };
        result.push(Feedback { checked, choice });
    }
    Ok(result.into())
}
// Native feedback copies the first list and appends unowned entries from
// the second one. A managed row has a single identity even on overlap.
fn interests(m: &Memory, ctx: &Ctx, map: crate::ProvinceArray) -> GResult<Box<[Interest]>> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for field in [VITAL_LIST, INTEREST_LIST] {
        let list = eu4_harmony_core_native::objects::ValList::<u32>::from_addr(ctx.country.addr() + field).ok_or_else(|| "missing interests".to_string())?;
        for id in list.read(m, map.count)? {
            let Some(p) = map.get(id as usize) else {
                continue;
            };
            if (field == INTEREST_LIST && p.owner(m)? == ctx.player) || !seen.insert(id) {
                continue;
            }
            let Some(g) = p.geometry(m)? else {
                continue;
            };
            let name = text(game_string::read(m, g.addr() + eu4_harmony_core_native::objects::ProvinceGeometry::NAME)?)?;
            result.push(Interest { id, name });
        }
    }
    Ok(result.into())
}
pub(super) fn read(m: &Memory, ctx: &Ctx, target: Tag, tab: Tab, rivals: bool) -> GResult<Diplomacy> {
    let c = country(m, ctx, target)?;
    let mut visible = HashSet::new();
    let mut links = super::relations::Links::read(m, c)?;
    let provinces = crate::province_array(m, ctx.world)?;
    let mut development = 0;
    for i in 1..provinces.count {
        let Some(p) = provinces.get(i) else { continue };
        let owner = p.owner(m)?;
        if owner == target {
            let d = crate::domain::development(m, p)?;
            development += i64::from(d.tax) + i64::from(d.production) + i64::from(d.manpower);
        }
        if owner.valid() && !visible.contains(&owner) && discovered(m, p, ctx.player)? {
            visible.insert(owner);
        }
    }
    if target != ctx.player && !visible.contains(&target) {
        return Err("unknown diplomacy target".to_string().into());
    }
    let relations = Relations::read(m, c)?;
    let mut humans = HashSet::new();
    for player in containers::chain(m, m.ptr(ctx.world.addr() + PLAYERS)?, NEXT, 32768)? {
        humans.insert(Tag(m.u64(player + PLAYER_TAG)?).index());
    }
    let special = crate::special_countries(m)?;
    let extra = m.ptr(c.addr() + EXTRA)?;
    let mut hostile = HashSet::new();
    for i in 0..containers::span(extra, m.ptr(c.addr() + EXTRA + 8)?, 8, 32768)? {
        hostile.insert(Tag(m.u64(extra + i * 8)?).index());
    }
    let target_name = name(m, c)?;
    let describe = describe_opinions(m, ctx)?;
    let mut opinions = Vec::new();
    let base = ctx.world.countries(m)?;
    let count = ctx.world.countries_count(m)? as usize;
    if count > crate::MAX_COUNTRY_TAG_SLOTS || base == 0 {
        return Err("invalid active countries".to_string().into());
    }
    for i in 0..count {
        let Some(other) = Country::from_addr(m.ptr(base + i * 8)?) else { continue };
        let tag = other.tag(m)?;
        if tag == target || !visible.contains(&tag) || tag.index() < 0 {
            continue;
        }
        let flags = relations.flags(tag, other.overlord(m)?);
        let is_rival = flags.bits() & RelationFlags::RIVAL != 0;
        let rival = if ctx.player == target && (is_rival || rivals) { rival(m, ctx, tag, is_rival)? } else { None };
        let relationships = links.summary(m, c, tag, flags)?;
        if tab != Tab::Opinions && relationships.as_bytes().is_empty() && rival.is_none() {
            continue;
        }
        let other_name = name(m, other)?;
        opinions.push(Opinion {
            tag,
            towards: OpinionValue::read(m, other, target, describe)?,
            from: OpinionValue::read(m, c, tag, describe)?,
            name: other_name,
            relationships,
            flags,
            rival,
            neighbor: tab == Tab::Opinions && NEIGHBOR.target().call(m, [c.addr(), tag.0 as usize])? as u8 != 0,
            human: humans.contains(&tag.index()),
            access: tab == Tab::Opinions && access(m, c, tag)?,
            hostile: flags.bits() & RelationFlags::AT_WAR != 0
                || special.contains(&i32::from(tag.index()))
                || special.contains(&i32::from(target.index()))
                || hostile.contains(&tag.index()),
        });
    }
    let record = c.relations().get(m, ctx.player.index() as usize, 32768)?;
    let ruler = c.ruler(m)?;
    let levels = if let Some(t) = c.technology(m)? { t.levels().read(m, 128)? } else { Vec::new() };
    let level = |at| -> GResult<i32> { Ok(levels.get(m.i32(m.at(at))? as usize).copied().unwrap_or_default()) };
    let mut ideas = 0;
    for group in c.idea_groups().read(m, 2048)? {
        ideas += group.count(m)?;
    }
    let actions = if tab == Tab::Actions && target != ctx.player { actions(m, ctx, target)? } else { Vec::new() };
    let modifiers = crate::modifiers::values(m, c.addr())?;
    let value = |i: usize| crate::modifiers::value(m, modifiers, i as i32);
    let mut score = 0i32;
    SCORE.target().call(m, [c.addr(), std::ptr::addr_of_mut!(score) as usize])?;
    let adm = text(level(Technology::ADM)?.to_string())?;
    let dip = text(level(Technology::DIP)?.to_string())?;
    let mil = text(level(Technology::MIL)?.to_string())?;
    Ok(Diplomacy {
        buttons: super::button_tips(
            m,
            &[
                (c"button_createvassals", "LIBERATE_SUBJECT"),
                (c"show_diploactions", "SHOW_DIPLOMATIC_ACTIONS"),
                (c"show_diplofeedback", "SHOW_DIPLOMATIC_FEEDBACK"),
                (c"sort_name", "SORT_NAME"),
                (c"sort_opinion", "SORT_OPINION"),
            ],
        )?,
        shield: shield(m, ctx, c, target)?,
        show_opinions: text(game_string::localized_with(m, c"SHOW_OPINIONS".as_ptr() as usize, &[(c"WHO", target_name.as_bytes())])?)?,
        tech_tips: [tech_tip(m, 0, &adm)?, tech_tip(m, 1, &dip)?, tech_tip(m, 2, &mil)?],
        interests: if tab == Tab::Feedback && ctx.player == target { interests(m, ctx, provinces)? } else { Box::new([]) },
        feedback: if tab == Tab::Feedback && ctx.player != target { feedback(m, ctx, c, target)? } else { Box::new([]) },
        rank: c.government_rank(m)?,
        score: text((score / 1000).to_string())?,
        reputation: text(format!("{:+.2}", value(REPUTATION)? as f64 / 1000.0))?,
        improve: text(format!("{:+.1}%", value(IMPROVE)? as f64 / 10.0))?,
        slots: super::relations::slots(m, c, value(SLOTS)? / 1000)?,
        rivals_label: localized(m, b"RIVALS".to_vec())?,
        target,
        name: target_name.clone(),
        opinions: opinions.into(),
        actions: actions.into(),
        adm,
        dip,
        mil,
        ideas: text((ideas).to_string())?,
        ruler: if let Some(p) = ruler { text(p.given_name().read(m)?)? } else { GameText::empty() },
        heir: if let Some(p) = c.heir(m)? { text(p.given_name().read(m)?)? } else { GameText::empty() },
        ruler_adm: text((ruler.map(|p| p.adm(m)).transpose()?.unwrap_or_default()).to_string())?,
        ruler_dip: text((ruler.map(|p| p.dip(m)).transpose()?.unwrap_or_default()).to_string())?,
        ruler_mil: text((ruler.map(|p| p.mil(m)).transpose()?.unwrap_or_default()).to_string())?,
        prestige: text((c.prestige(m)? / 1000).to_string())?,
        stability: text((c.stability(m)?).to_string())?,
        manpower: text((c.manpower(m)?).to_string())?,
        corruption: text((c.corruption(m)? / 1000).to_string())?,
        legitimacy: text((c.legitimacy(m)? / 1000).to_string())?,
        provinces: text((c.owned_count(m)?).to_string())?,
        development: text((development).to_string())?,
        towards: OpinionValue::read(m, c, ctx.player, describe && target != ctx.player)?,
        from: OpinionValue::read(m, ctx.country, target, describe && target != ctx.player)?,
        trust: text((record.map(|r| r.trust(m)).transpose()?.unwrap_or_default()).to_string())?,
        favors: text((record.map(|r| r.favors(m)).transpose()?.unwrap_or_default() / 1000).to_string())?,
    })
}

fn acceptance(m: &Memory, a: DiplomaticAction, token: u32, tip: &mut Vec<u8>) -> GResult<Option<i32>> {
    if acts::NO_ACCEPTANCE.contains(&token) || token == UNLAWFUL_TERRITORY || !a.needs_answer(m)? {
        return Ok(None);
    }
    let mut temp = [0u64; 4];
    let factors = StructVec::<AcceptanceFactor>::from_addr(THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), temp.as_mut_ptr() as usize])?)
        .ok_or_else(|| "missing factors".to_string())?;
    BREAKDOWN_CLEAR.call(m, [factors.addr()])?;
    let result = (|| -> GResult<i32> {
        let method = a.vslot(m, DiplomaticAction::ACCEPTANCE)?;
        if token == CALL_TO_ARMS {
            m.write(a.addr() + CALL_TO_ARMS_ASKING, &[1])?;
        }
        let score = m.call(method, &[a.addr(), factors.addr(), 1]);
        if token == CALL_TO_ARMS {
            m.write(a.addr() + CALL_TO_ARMS_ASKING, &[0])?;
        }
        let score = score? as i32;
        tip.extend_from_slice(format!("{score:+}").as_bytes());
        for item in factors.read(m, 1000)? {
            tip.push(b'\n');
            tip.extend(item.text().read(m)?);
            tip.extend_from_slice(format!(" {:+}", item.value(m)?).as_bytes());
        }
        Ok(score)
    })();
    BREAKDOWN_CLEAR.call(m, [factors.addr()])?;
    result.map(Some)
}
pub(super) fn localized(m: &Memory, key: Vec<u8>) -> GResult<GameText> {
    let key = CString::new(key).map_err(|e| e.to_string())?;
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
fn trust_step(m: &Memory, ctx: &Ctx, target: Tag, action: DiplomaticAction) -> GResult<bool> {
    let cost = m.i32(m.at(TRUST_STEP_FAVORS))?.checked_mul(1000).ok_or_else(|| "invalid favor step".to_string())?;
    let gain = m.i32(m.at(TRUST_STEP_TRUST))?;
    let Some(record) = country(m, ctx, target)?.relations().get(m, ctx.player.index() as usize, 32768)? else { return Ok(false) };
    if cost <= 0 || gain <= 0 || record.trust(m)? >= 100 || record.favors(m)? < cost {
        return Ok(false);
    }
    m.write(action.addr() + FAVORS_COST, &cost.to_le_bytes())?;
    m.write(action.addr() + TRUST_GAIN, &gain.to_le_bytes())?;
    Ok(true)
}
fn actions(m: &Memory, ctx: &Ctx, target: Tag) -> GResult<Vec<Action>> {
    let panel = Panel::list(m, ctx, target)?;
    let mut result = Vec::new();
    for &a in &panel.actions {
        let token = a.kind_token(m)?;
        let category = m.call(a.vslot(m, CATEGORY)?, &[a.addr()])? as u32;
        let group = localized(m, format!("DIPLOMACYACTION_CATEGORY_{}", commands::type_name(m, category).unwrap_or_default()).into_bytes())?;
        let mut key = game_string::written(m, |s| m.call(a.vslot(m, DiplomaticAction::NAME)?, &[a.addr(), s]))?.1;
        let identity = text(&key)?;
        key.extend_from_slice(if token == acts::SCRIPTED { b"_title" } else { b"TITLE" });
        let name = localized(m, key)?;
        let mut tip = Vec::new();
        let mut allowed = token != EXCHANGE || trust_step(m, ctx, target, a)?;
        for slot in [DiplomaticAction::OFFERED, DiplomaticAction::ALLOWED] {
            let method = a.vslot(m, slot)?;
            allowed &= m.call(method, &[a.addr(), 0, 0])? as u8 != 0;
            let why = game_string::written(m, |s| m.call(method, &[a.addr(), s, 0]))?.1;
            if !why.is_empty() && !tip.ends_with(&why) {
                tip.push(b'\n');
                tip.extend(why);
            }
        }
        let mut reasons = Vec::new();
        let score = acceptance(m, a, token, &mut reasons)?;
        let offer = a.offer(m)?;
        let command = (allowed && (acts::immediate(token, offer) || token == acts::SCRIPTED || token == EXCHANGE)).then_some(Command {
            actor: ctx.player,
            subject: Some(target),
            order: super::Order::Diplomatic { token, offer, key: identity },
        });
        result.push(Action { category, group, name, choice: Choice { tooltip: text(tip)?, command }, score, reasons: text(reasons)? });
    }
    Ok(result)
}

// Panel actions belong to one enumeration. Resolve the exact kind and script
// key again at dispatch, before stamping the current simulation date.
pub(super) fn make(m: &Memory, ctx: &Ctx, target: Tag, token: u32, offer: bool, key: &GameText) -> GResult<Option<String>> {
    let panel = Panel::list(m, ctx, target)?;
    let mut selected = None;
    for &a in &panel.actions {
        if a.kind_token(m)? != token || a.offer(m)? != offer {
            continue;
        }
        let name = game_string::written(m, |s| m.call(a.vslot(m, DiplomaticAction::NAME)?, &[a.addr(), s]))?.1;
        if name != key.as_bytes() {
            continue;
        }
        if selected.replace(a).is_some() {
            return Ok(None);
        }
    }
    let Some(a) = selected else { return Ok(None) };
    if token == EXCHANGE && !trust_step(m, ctx, target, a)? {
        return Ok(None);
    }
    for slot in [DiplomaticAction::OFFERED, DiplomaticAction::ALLOWED] {
        if m.call(a.vslot(m, slot)?, &[a.addr(), 0, 0])? as u8 == 0 {
            return Ok(None);
        }
    }
    a.set_made(m, ctx.date)?;
    let Some(cmd) = a.make_command(m)? else { return Ok(None) };
    if !cmd.is_class(m, classes::ACTION_COMMAND)? {
        return Err("unexpected diplomatic command".to_string().into());
    }
    let written = commands::text(m, cmd.addr());
    COMMAND_DESTROY.call(m, [cmd.addr(), 1])?;
    written.map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opinion_text_preserves_direction_and_charges_color_codes() {
        use eu4_harmony_core_native::test_image::Image;
        extern "C" fn describe(country: usize, target: usize, out: usize, counting: usize) -> usize {
            let value: &[u8] = match (country, target, counting) {
                (1, 2, 0) => b"Opinion of ENG",
                (2, 1, 0) => b"Opinion of FRA",
                _ => b"",
            };
            unsafe { game_string::set_inline(out as *mut u8, value) };
            0
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(OPINION_LINES.target().rva(), describe as *const ()).function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let a = Country::from_addr(1).unwrap();
        let b = Country::from_addr(2).unwrap();
        let positive = OpinionValue::with_score(image.memory(), a, Tag(2), 25, true).unwrap();
        let negative = OpinionValue::with_score(image.memory(), b, Tag(1), -25, true).unwrap();
        assert_eq!(positive.tooltip.as_bytes(), b"Opinion of ENG");
        assert_eq!(negative.tooltip.as_bytes(), b"Opinion of FRA");
        assert_eq!(positive.label.as_bytes(), b"\xa7G+25\xa7!");
        assert_eq!(negative.label.as_bytes(), b"\xa7R-25\xa7!");
        assert_eq!(positive.bytes(), 14 + 7);
        assert!(OpinionValue::with_score(image.memory(), a, Tag(2), 25, false).unwrap().tooltip.is_empty());
    }
}
