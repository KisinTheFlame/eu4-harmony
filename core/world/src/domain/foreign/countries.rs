mod actions;
mod header;
mod hover;
pub(super) mod rivals;
mod status;
use super::{diplomacy::*, len, rows, text, Command, GameText, Order, Tab};
use crate::domain::dialogs::formatting;
use crate::{
    commands::{self, Block},
    country,
    domain::{discovered, opinion, CheckedCall, RelationFlags, Relations},
    Country, Ctx, GResult, Tag,
};
pub use actions::Outgoing;
use eu4_harmony_core_native::{
    containers, game_string,
    layout::NativeObject,
    memory::Memory,
    objects::{campaign::functions, diplomacy::classes, DiplomaticAction},
    points::{GameFunction, Point},
};
use std::{collections::HashSet, ffi::CString};

const TECH_TYPE: GameFunction<2> = GameFunction::at(0xa491f0);
const VITAL_LIST: usize = 0x13c0;
pub(super) const INTEREST_LIST: usize = 0x1378;
const EXCHANGE: u32 = 0x3bd3;
const FAVORS_COST: usize = 0x40;
const TRUST_GAIN: usize = 0x44;
const PLAYER_ATTITUDE: usize = 0x25;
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
static FRIENDLY: CheckedCall<3> = CheckedCall::direct(0xefa94f, "e8 9c 0b b6 ff", "Manual friendly attitude");
static THREATENED: CheckedCall<3> = CheckedCall::direct(0xefa9fc, "e8 df 0c b6 ff", "Manual threatened attitude");
static JOIN: CheckedCall<2> = CheckedCall::direct(0xefb491, "e8 5a 67 51 ff", "Offensive war participation");
static TOP_LIEGE: CheckedCall<2> = CheckedCall::direct(0xefa7e7, "e8 74 d3 4d ff", "Overlord chain for manual attitudes");
static ALLIED: CheckedCall<1> = CheckedCall::direct(0xefb4cc, "e8 7f d8 b6 ff", "Enable offensive war participation");
pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        FRIENDLY.point(),
        THREATENED.point(),
        JOIN.point(),
        ALLIED.point(),
        TOP_LIEGE.point(),
        Point::keep(0xefb523, "48 81 c2 c0 13 00 00", "viewer vital provinces").uses(&[VITAL_LIST]),
        Point::keep(0xefb557, "48 8b 9b 78 13 00 00", "viewer interests filtered by ownership").uses(&[INTEREST_LIST]),
        Point::keep(TECH_TYPE, "40 53 48 83 ec 20 48 8b d9 85 d2 74 63 83 ea 01", "Localized technology category"),
        OPINION_LINES.point(),
        Point::keep(0x383881, "80 b8 80 74 00 00 00 74 0d 80 b8 84 74 00 00 00 0f 84 da 00 00 00", "When opinion uses just the stored score")
            .uses(&[OPINION_CHECK_PLAYER, OPINION_PLAYER_ACTIVE]),
        NEIGHBOR.point(),
        SCORE.point(),
        Point::keep(0xeebd14, "44 89 45 40 44 89 5d 44", "one press of the favors for trust button").uses(&[FAVORS_COST, TRUST_GAIN]),
        MANUAL.point(),
        Point::keep(0xefa908, "80 7c d1 25 04", "manual neutral attitude").uses(&[PLAYER_ATTITUDE]),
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
    ];
    points.extend(header::points());
    points.extend(actions::points());
    points.extend(rivals::points());
    points.extend(status::points());
    points
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub checked: bool,
    pub command: Option<Command>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interest {
    pub id: u32,
    pub name: GameText,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diplomacy {
    pub tips: Box<[(&'static std::ffi::CStr, formatting::Tip)]>,
    pub interests: Box<[Interest]>,
    pub feedback: Box<[Feedback]>,
    pub target: Tag,
    pub name: GameText,
    pub header: header::Header,
    pub trust: i32,
    pub favors: i32,
    pub opinions: Box<[Opinion]>,
    pub actions: actions::Actions,
    pub statuses: status::Statuses,
    pub rivals: rivals::Rivals,
    pub vassals: Option<super::vassals::Vassals>,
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
    pub neighbor: bool,
    pub human: bool,
    pub hostile: bool,
    pub access: bool,
}

impl Diplomacy {
    pub(super) fn bytes(&self) -> usize {
        formatting::tip_bytes(&self.tips)
            + rows(&self.interests, |i| len(&i.name))
            + rows(&self.feedback, |_| 0)
            + len(&self.name)
            + self.header.bytes()
            + rows(&self.opinions, |o| len(&o.name) + o.towards.bytes() + o.from.bytes())
            + self.actions.bytes()
            + self.statuses.bytes()
            + self.rivals.bytes()
            + self.vassals.as_ref().map_or(0, super::vassals::Vassals::bytes)
    }
}
pub(super) fn name(m: &Memory, c: Country) -> GResult<GameText> {
    let at = functions::COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?;
    text(game_string::read(m, at)?)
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
fn feedback(m: &Memory, ctx: &Ctx, c: Country, target: Tag) -> GResult<Box<[Feedback]>> {
    let Some(record) = ctx.country.relations().get(m, target.index() as usize, 32768)? else { return Ok(Box::new([])) };
    let overlord = c.overlord(m)?;
    let flags = Relations::read(m, ctx.country)?.flags(target, overlord).bits();
    let subject = overlord.valid()
        && (overlord.index() == ctx.player.index()
            || Tag(TOP_LIEGE.target().call(m, [country(m, ctx, overlord)?.addr(), 1])? as u64).index() == ctx.player.index());
    let allied = ALLIED.target().call(m, [record.addr()])? as u8 != 0;
    let manual = MANUAL.target().call(m, [record.addr()])? as u8 != 0;
    let current = m.u8(record.addr() + PLAYER_ATTITUDE)?;
    let join = JOIN.target().call(m, [ctx.country.addr(), target.0 as usize])? as u8 != 0;
    let reverse = c.relations().get(m, ctx.player.index() as usize, 32768)?;
    let ally = reverse.map(|r| ALLIED.target().call(m, [r.addr()])).transpose()?.is_some_and(|v| v as u8 != 0);
    let mut result = Vec::new();
    for index in 0usize..6 {
        let checked = match index {
            0 => manual,
            5 => join,
            _ => manual && usize::from(current) == index,
        };
        let allowed = match index {
            0 => flags & RelationFlags::RIVAL == 0 && !subject && !allied,
            5 => ally,
            1 | 3 if manual => {
                let check = if index == 1 { &FRIENDLY } else { &THREATENED };
                check.target().call(m, [ctx.player.0 as usize, target.0 as usize, 0])? as u8 != 0
            }
            _ => manual,
        };
        let command = allowed.then_some(Command { actor: ctx.player, subject: Some(target), order: Order::Feedback { index, checked } });
        result.push(Feedback { checked, command });
    }
    Ok(result.into())
}

pub(super) fn feedback_command(m: &Memory, ctx: &Ctx, target: Tag, index: usize, checked: bool) -> GResult<Option<String>> {
    // A delayed click must not invert an alliance setting that has already changed.
    if target == ctx.player || !feedback(m, ctx, country(m, ctx, target)?, target)?.get(index).is_some_and(|f| f.checked == checked && f.command.is_some()) {
        return Ok(None);
    }
    let token = |n: usize| commands::type_name(m, n as u32).ok_or_else(|| format!("missing feedback token {n:#x}"));
    let mut block = Block::new().tag(&token(FROM)?, ctx.player.letters()).tag(&token(TO)?, target.letters());
    if index != 5 {
        block = block.word(&token(ATTITUDE_FIELD)?, index);
    }
    Ok(Some(commands::write(&token(if index == 5 { WAR_TOGGLE } else { SET_ATTITUDE })?, block)))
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
pub(super) fn read(m: &Memory, ctx: &Ctx, target: Tag, tab: Tab, rivals: Option<Tag>) -> GResult<Diplomacy> {
    let c = country(m, ctx, target)?;
    let mut visible = HashSet::new();
    let provinces = crate::province_array(m, ctx.world)?;
    for i in 1..provinces.count {
        let Some(p) = provinces.get(i) else { continue };
        let owner = p.owner(m)?;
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
    let target_name = text(game_string::read(m, functions::COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 1, 0])?)?)?;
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
        let other_name = name(m, other)?;
        opinions.push(Opinion {
            tag,
            towards: OpinionValue::read(m, other, target, describe)?,
            from: OpinionValue::read(m, c, tag, describe)?,
            name: other_name,
            neighbor: NEIGHBOR.target().call(m, [c.addr(), tag.0 as usize])? as u8 != 0,
            human: humans.contains(&tag.index()),
            access: access(m, c, tag)?,
            hostile: flags.bits() & RelationFlags::AT_WAR != 0
                || special.contains(&i32::from(tag.index()))
                || special.contains(&i32::from(target.index()))
                || hostile.contains(&tag.index()),
        });
    }
    let record = c.relations().get(m, ctx.player.index() as usize, 32768)?;
    let own = target == ctx.player;
    let mut header = header::read(m, ctx, c, target)?;
    let tips = hover::read(m, ctx, c, target, &mut header, tab)?;
    Ok(Diplomacy {
        tips,
        header,
        interests: interests(m, ctx, provinces)?,
        feedback: if !own { feedback(m, ctx, c, target)? } else { Box::new([]) },
        target,
        name: target_name,
        opinions: opinions.into(),
        actions: actions::read(m, ctx, target)?,
        statuses: status::read(m, ctx, target)?,
        rivals: rivals::read(m, ctx, c, target, rivals)?,
        vassals: own.then(|| super::vassals::read(m, ctx)).transpose()?,
        trust: if own { 50 } else { i32::from(record.map(|r| r.trust(m)).transpose()?.unwrap_or_default()).clamp(0, 100) },
        favors: if own { 0 } else { (record.map(|r| r.favors(m)).transpose()?.unwrap_or_default() / 1000).clamp(0, 100) },
    })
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
        assert_eq!(positive.label.as_bytes(), b"\xa7G+25");
        assert_eq!(negative.label.as_bytes(), b"\xa7R-25");
        assert_eq!(positive.bytes(), 14 + 5);
        assert!(OpinionValue::with_score(image.memory(), a, Tag(2), 25, false).unwrap().tooltip.is_empty());
    }
}
