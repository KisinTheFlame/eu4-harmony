use super::*;
use crate::domain::{discovered, opinion, ConfirmPrompt};
use crate::economy::STATIC_MODIFIER_DESCRIBE_SLOT;
use eu4_harmony_core_native::objects::{campaign::event_text, Religion, World as NativeWorld};
use eu4_harmony_core_native::objects::{campaign::functions::PERSON_FULL_NAME, world::scope};
use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions};
use std::mem::offset_of;

const JOIN: GameFunction<3> = GameFunction::at(0x709610);
const LEAVE: GameFunction<2> = GameFunction::at(0x7f1690);
const LEAVE_EFFECTS: GameFunction<3> = GameFunction::at(0x7f1f20);
const CAN_ADD_ANY: GameFunction<0> = GameFunction::at(0x11620f0);
const ADD_ALL: GameFunction<3> = GameFunction::at(0x709ec0);
const FREE_PROVINCES: GameFunction<1> = GameFunction::at(0x1414d0);
const PROVINCE_ARRAY_TABLE: usize = 0x1c3df08;
const INLINE_PROVINCES: usize = 32;
const DISMANTLE: GameFunction<2> = GameFunction::at(0x377cb0);
const PRESTIGE: usize = 0x233df3c;
const FORMAT_PRESTIGE: GameFunction<4> = GameFunction::at(0x1703c40);
const SCRIPT_DATABASE: GameFunction<0> = GameFunction::at(0x9446e0);
const DISMANTLING_SCRIPT: usize = 0xe38;
const SCRIPT_EFFECTS: GameFunction<3> = GameFunction::at(0x943080);
const REGENCY: usize = 0x78;
const HEIR_TITLE: usize = 0x120;
const REFORM_TIP: GameFunction<3> = GameFunction::at(0x1165230);
const CITY_COUNT: usize = 0x68;
const ELECTOR_COUNT: usize = 0x90;
const HEREDITARY: usize = 0x502;
const STATUS_TEXT: usize = 0x508;
const STATUS_SPRITE: usize = 0x528;
const PRINCE_COUNT: usize = 0x64;
const PRINCE_MODIFIERS: usize = 0x210;
const EMPEROR_BENEFITS: usize = 0x5b0;
const AUTHORITY_EFFECT: usize = 0x1280;
const MEMBER_EFFECT: usize = 0x12b0;
const EMPEROR_BONUS: usize = 0x1290;
const MEMBER_BONUS: usize = 0x12c0;
const EMPEROR_PENALTY: usize = 0x12a0;
const MEMBER_PENALTY: usize = 0x12d0;
const AUTHORITY_THRESHOLD: usize = 0x233fb40;
const PREREQUISITE: usize = 0xbe8;
const PAST_INCIDENTS: usize = 0x550;
const CANDIDATES: usize = 0x1d18;
const REFORM_INDEX: usize = 0xbd8;
const VOTE_DATE: usize = 0xd04;
const CHANGE_INTERVAL: usize = 0x233e084;
const MISSION_CANDIDATE: usize = 0x604;
const SCORE: GameFunction<4> = GameFunction::at(0x3576d0);
const MAX_ELECTORS: GameFunction<1> = GameFunction::at(0x70b950);
static INTEGER_TEXT: CheckedCall<2> = CheckedCall::direct(0x116968c, "e8 0f a3 59 00", "Format an electoral score");
static ELIGIBLE: CheckedCall<3> = CheckedCall::direct(0x1168ffd, "e8 8e c7 59 ff", "Eligibility for the imperial throne");
static INTERESTED: CheckedCall<1> = CheckedCall::direct(0x1169012, "e8 59 7f 01 ff", "Elector seeks the imperial throne");
static OPINION: CheckedCall<3> = CheckedCall::direct(0x1168c46, "e8 95 5b 35 00", "Color an elector's relative score");
static SUPPORTS: CheckedCall<2> = CheckedCall::direct(0x1165186, "e8 85 fd 24 ff", "Read the member's reform vote");
static NEXT_REFORMS: CheckedCall<3> = CheckedCall::direct(0x11691b9, "e8 32 8b 59 ff", "Reforms awaiting a vote");
static DROP_REFORMS: CheckedCall<1> = CheckedCall::direct(0x11693fe, "e8 dd 6e f5 fe", "Destroy the list of reforms awaiting a vote");
static REFORM_SUPPORT: CheckedCall<4> = CheckedCall::direct(0x1169227, "e8 64 bd 24 ff", "Explain a prince's reform score");
static CHOICE_EFFECTS: CheckedCall<4> = CheckedCall::direct(0x116b568, "e8 a3 2b 58 ff", "Effects of a resolved imperial incident");
static HIGHLIGHT: CheckedCall<2> = CheckedCall::direct(0x116b886, "e8 75 33 35 00", "Highlight a past incident's title");
static DIET: CheckedCall<1> = CheckedCall::direct(0x115bbf5, "e8 a6 d2 5a ff", "Province hosting the perpetual diet");
static VOTE_EXPIRY: CheckedCall<3> = CheckedCall::direct(0x1160b18, "e8 13 4d 58 ff", "Earliest electoral vote change");
static INCIDENT_EXPIRY: CheckedCall<2> = CheckedCall::direct(0x1161175, "e8 a6 3a 58 ff", "Imperial incident expiry");
static FIND_REFORM: CheckedCall<2> = CheckedCall::direct(0x11664a2, "e8 49 85 f2 fe", "Lookup prerequisite for a reform vote");
static REVOKE_EFFECTS: CheckedCall<2> = CheckedCall::direct(0x11661a1, "e8 7a 03 5a ff", "Consequences of revoking a reform");
static THRESHOLD_TEXT: CheckedCall<4> = CheckedCall::direct(0x115fd30, "e8 9b e0 08 ff", "Authority threshold with a fixed-point localisation value");

pub(super) fn points() -> Vec<Point> {
    vec![
        DIET.point(),
        VOTE_EXPIRY.point(),
        INCIDENT_EXPIRY.point(),
        FIND_REFORM.point(),
        REVOKE_EFFECTS.point(),
        THRESHOLD_TEXT.point(),
        Point::keep(0x116649b, "48 81 c2 e8 0b 00 00", "Prerequisite reform key").uses(&[PREREQUISITE]),
        Point::keep(0x11613c8, "49 8d 8c 24 08 05 00 00", "Imperial status description key").uses(&[STATUS_TEXT]),
        Point::keep(0x116076c, "41 8b 7c 24 68 41 8b 5c 24 64", "Free cities and princes for the emperor's benefits").uses(&[CITY_COUNT, PRINCE_COUNT]),
        Point::keep(0x1160845, "49 8d 8c 24 10 02 00 00", "Emperor modifiers from imperial members").uses(&[PRINCE_MODIFIERS]),
        Point::keep(0x116086e, "ff 50 50", "Describe imperial modifiers").uses(&[STATIC_MODIFIER_DESCRIBE_SLOT]),
        Point::keep(0x1160224, "48 8b 98 b0 05 00 00", "Emperor benefits").uses(&[EMPEROR_BENEFITS]),
        Point::keep(0x1160231, "ff 90 90 00 00 00", "Emperor benefits available").uses(&[curia::HAS_BENEFITS]),
        Point::keep(0x115fa7a, "48 8b 98 80 12 00 00", "Emperor authority effect").uses(&[AUTHORITY_EFFECT]),
        Point::keep(0x115fa86, "48 8b b8 b0 12 00 00", "Member authority effect").uses(&[MEMBER_EFFECT]),
        Point::keep(0x115fa92, "48 8b b0 90 12 00 00", "Emperor authority bonus").uses(&[EMPEROR_BONUS]),
        Point::keep(0x115fa9e, "4c 8b b0 c0 12 00 00", "Member authority bonus").uses(&[MEMBER_BONUS]),
        Point::keep(0x115faaa, "4c 8b b8 a0 12 00 00", "Emperor authority penalty").uses(&[EMPEROR_PENALTY]),
        Point::keep(0x115fab6, "4c 8b a0 d0 12 00 00", "Member authority penalty").uses(&[MEMBER_PENALTY]),
        Point::keep(0x115fd16, "4c 8d 0d 23 fe 1d 01", "Imperial authority threshold").uses(&[AUTHORITY_THRESHOLD]),
        Point::keep(0x115b96d, "41 8b 5d 5c 41 2b 5d 68 41 2b 9d 90 00 00 00", "Princes excluding free cities and electors").uses(&[CITY_COUNT, ELECTOR_COUNT]),
        Point::keep(0x115bba5, "49 8d 95 28 05 00 00", "Imperial status icon").uses(&[STATUS_SPRITE]),
        Point::keep(0x115c3d5, "49 8b bd 58 05 00 00 49 63 85 64 05 00 00", "Past incidents in display order")
            .uses(&[PAST_INCIDENTS + containers::ARRAY_DATA, PAST_INCIDENTS + containers::ARRAY_COUNT]),
        Point::keep(0x115e866, "48 8b b8 08 1d 00 00 48 63 80 14 1d 00 00", "Active countries in the imperial grids")
            .uses(&[NativeWorld::COUNTRIES, NativeWorld::COUNTRIES_COUNT]),
        Point::keep(0x115e883, "48 8b 83 b0 14 00 00 f6 80 58 09 00 00 20", "Capital in the empire").uses(&[
            Country::CAPITAL,
            Province::HIDDEN,
            crate::domain::HRE,
        ]),
        Point::keep(0x1168af0, "80 bd d2 1a 00 00 00", "Hereditary imperial succession").uses(&[empire::HRE + HEREDITARY]),
        Point::keep(0x1168b57, "48 8b bd 20 1d 00 00 48 63 85 2c 1d 00 00", "Candidate tags for an electoral vote")
            .uses(&[CANDIDATES + containers::ARRAY_DATA, CANDIDATES + containers::ARRAY_COUNT]),
        Point::keep(0x1168d26, "8b 05 58 53 1d 01 8d 14 40 41 8b 81 04 0d 00 00", "Electoral vote change interval and last date")
            .uses(&[CHANGE_INTERVAL, VOTE_DATE]),
        Point::keep(0x1165155, "8b 82 d8 0b 00 00", "Reform index for the vote lock").uses(&[REFORM_INDEX]),
        Point::keep(SCORE, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Elector's score and explanation for a candidate"),
        Point::keep(MAX_ELECTORS, "48 83 ec 28 48 8b 51 10 48 8b 05 71 1f c3 01 48", "Maximum electors in the Holy Roman Empire"),
        OPINION.point(),
        SUPPORTS.point(),
        NEXT_REFORMS.point(),
        DROP_REFORMS.point(),
        REFORM_SUPPORT.point(),
        CHOICE_EFFECTS.point(),
        INTEGER_TEXT.point(),
        ELIGIBLE.point(),
        INTERESTED.point(),
        Point::keep(0x116900a, "49 8d 8c 24 d8 03 00 00", "Elector strategy").uses(&[Country::STRATEGY]),
        Point::keep(0x1169141, "49 8b 94 24 04 06 00 00", "Mission candidate for an electoral vote").uses(&[MISSION_CANDIDATE]),
        HIGHLIGHT.point(),
        Point::keep(0x701d3c, "49 c7 46 10 10 00 00 00 48 8d 05 d5 87 53 01 49 89 06 49 8d 4e 18", "Inline storage for sixteen reform pointers")
            .uses(&[INLINE_REFORMS, offset_of!(ReformArray, inline)]),
        Point::keep(JOIN, "48 89 5c 24 18 48 89 54 24 10 48 89 4c 24 08 55", "Check joining the Holy Roman Empire"),
        Point::keep(LEAVE, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8b", "Check leaving the Holy Roman Empire"),
        Point::keep(LEAVE_EFFECTS, "44 88 44 24 18 48 89 54 24 10 55 53 56 57 41 54", "Consequences of leaving the Holy Roman Empire"),
        Point::keep(CAN_ADD_ANY, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Check for provinces that can join the Holy Roman Empire"),
        Point::keep(ADD_ALL, "4c 89 44 24 18 48 89 4c 24 08 55 53 56 57 41 54", "Collect provinces that can join the Holy Roman Empire"),
        Point::keep(0x115f5f9, "48 c7 85 40 01 00 00 20 00 00 00", "Inline imperial province capacity").uses(&[INLINE_PROVINCES]),
        Point::keep(0x70a36c, "49 89 75 08 45 89 65 10", "Grow the imperial province array")
            .uses(&[offset_of!(ProvinceArray, data), offset_of!(ProvinceArray, capacity)]),
        Point::keep(
            FREE_PROVINCES,
            "40 53 48 83 ec 20 48 8b d9 c7 41 14 00 00 00 00 48 8d 05 21 ca af 01 48 89 01 48 8b 49 08 48 8d 43 18 48 3b c8",
            "Release imperial province array",
        )
        .uses(&[PROVINCE_ARRAY_TABLE, offset_of!(ProvinceArray, count), offset_of!(ProvinceArray, inline)]),
        Point::keep(DISMANTLE, "48 89 5c 24 10 48 89 4c 24 08 55 56 57 41 54 41", "Check dismantling the Holy Roman Empire"),
        Point::keep(0x115f7f8, "8b 05 3e e7 1d 01", "Prestige for dismantling the Holy Roman Empire").uses(&[PRESTIGE]),
        Point::keep(FORMAT_PRESTIGE, "48 89 4c 24 08 53 48 83 ec 40 48 8b d9 33 c0 48", "Format prestige in the dismantling tooltip"),
        Point::keep(SCRIPT_DATABASE, "48 83 ec 28 48 8b 05 7d 76 ae 01 48 85 c0 75 37", "Find the imperial scripts"),
        Point::keep(0x115f867, "48 8b 88 38 0e 00 00", "Script for dismantling the Holy Roman Empire").uses(&[DISMANTLING_SCRIPT]),
        Point::keep(SCRIPT_EFFECTS, "48 8b c4 48 89 58 10 48 89 70 18 48 89 78 20 55", "Describe scripted consequences of dismantling the Holy Roman Empire"),
        Point::keep(0x11600eb, "48 83 78 78 00", "Check the emperor's regency").uses(&[REGENCY]),
        Point::keep(0x11600f9, "48 81 c2 20 01 00 00", "Emperor's name during a regency").uses(&[HEIR_TITLE]),
        Point::keep(REFORM_TIP, "48 89 5c 24 10 4c 89 44 24 18 48 89 4c 24 08 55", "Imperial reform tooltip"),
        Point::keep(0x116542c, "48 3b 7e 20", "Imperial reform toggle comparison").uses(&[offset_of!(ReformEntry, toggle)]),
        Point::keep(0x11653ac, "4c 8d 46 28", "Imperial reform country scope").uses(&[offset_of!(ReformEntry, scope)]),
        Point::keep(0x116527f, "48 8b 89 f8 00 00 00", "Imperial reform definition").uses(&[offset_of!(ReformEntry, reform)]),
    ]
}

fn controls(m: &Memory, ctx: &World, p: &mut Page, at: usize) -> GResult<()> {
    let actor = p.actor.0 as usize;
    let c = country(m, ctx, p.actor)?;
    let members = m.ptr(ctx.world.addr() + empire::world_field::MEMBERS)?;
    let index = m.i32(c.addr() + empire::MEMBER_INDEX)?;
    p.is_member = members != 0 && index >= 0 && m.u8(members + index as usize)? != 0;
    let cities = m.i32(at + CITY_COUNT)?;
    let electors = m.i32(at + ELECTOR_COUNT)?;
    let princes = m.i32(ctx.world.addr() + empire::world_field::PRINCES)? - cities - electors;
    p.empire.empty_electors = (MAX_ELECTORS.call(m, [at])? as i32 - electors).max(0) as u8;
    p.empire.free_cities = format_text(m, c"HRE_NUM_FREE_CITIES", &[(c"NUM", &integer_text(m, cities)?)])?;
    p.empire.princes = format_text(m, c"HRE_MEMBER_STAT", &[(c"NUM", &integer_text(m, princes)?)])?;
    p.empire.status = ctx.world.hre_religion_status(m)?;
    p.empire.status_sprite = text(game_string::read(m, at + STATUS_SPRITE)?)?;
    empire_tips(m, p, at)?;
    if p.is_member {
        let (allowed, reasons) = game_string::written(m, |out| LEAVE.call(m, [actor, out]))?;
        let allowed = allowed as u8 != 0;
        let tip = if allowed {
            let effects = game_string::written(m, |out| LEAVE_EFFECTS.call(m, [actor, out, 1]))?.1;
            Tip::new(localized(m, "HRE_LEAVE")?, text(effects)?)
        } else {
            text(reasons)?.into()
        };
        let mut leave = p.choice("leave", allowed, tip, empire::written_leave(p.actor))?;
        if allowed {
            let body = game_string::written(m, |out| LEAVE_EFFECTS.call(m, [actor, out, 0]))?.1;
            leave.prompt = Some(ConfirmPrompt { title: localized(m, "LEAVE_HRE_CONFIRM")?, body: text(body)? });
        }
        p.actions.push((Action::LeaveEmpire, leave));
    } else {
        let (allowed, reasons) = game_string::written(m, |out| JOIN.call(m, [at, actor, out]))?;
        let allowed = allowed as u8 != 0;
        let title = if allowed { localized(m, "JOIN_EMPIRE")? } else { format_text(m, c"CANNOT_JOIN_EMPIRE", &[(c"REASONS", &reasons)])? };
        let mut join = p.choice("join", allowed, title.clone(), empire::written_join(p.actor))?;
        if allowed {
            join.prompt = Some(ConfirmPrompt { title: title.clone(), body: localized(m, "JOIN_EMPIRE_CONFIRM_DESC")? });
        }
        p.actions.push((Action::JoinEmpire, join));
        // Join covers the disabled Leave button at the same anchor.
        p.actions.push((Action::LeaveEmpire, Choice { tooltip: title, ..Choice::default() }));
    }
    let count = if p.is_member && CAN_ADD_ANY.call(m, [])? as u8 != 0 { province_count(m, at, actor)? } else { 0 };
    let num = count.to_string();
    let tip = if count > 0 { format_text(m, c"ADD_PROVINCES_TO_HRE_TOOLTIP", &[(c"NUM", num.as_bytes())])? } else { localized(m, "NO_PROVINCES_TO_ADD")? };
    let mut add = p.choice(&num, count > 0, tip, empire::written_add(p.actor))?;
    if count > 0 {
        add.prompt = Some(ConfirmPrompt {
            title: localized(m, "ADD_PROVINCES_TO_EMPIRE")?,
            body: format_text(m, c"ADD_PROVINCES_TO_EMPIRE_DESC", &[(c"NUM", num.as_bytes())])?,
        });
    }
    p.actions.push((Action::AddAll, add));
    let (allowed, reasons) = game_string::written(m, |out| DISMANTLE.call(m, [c.addr(), out]))?;
    let allowed = allowed as u8 != 0;
    let title = if allowed { localized(m, "ALLOW_TO_DISSMANTLE")? } else { text(reasons)? };
    let tip = Tip::new(title, dismantling_effects(m, actor)?);
    p.actions.push((Action::Dismantle, p.choice("dismantle", allowed, tip, empire::written_dismantle(p.actor))?));
    if let Some(tag) = p.ruler {
        let name = emperor_name(m, country(m, ctx, tag)?)?;
        let title = format_text(m, c"CURRENT_EMPEROR", &[(c"RULERNAME", &name)])?;
        p.tips.push((Field::Ruler, title.into()));
    }
    Ok(())
}

fn empire_tips(m: &Memory, p: &mut Page, at: usize) -> GResult<()> {
    if let Some(province) = Province::from_addr(DIET.target().call(m, [at])?) {
        if let Some(geometry) = province.geometry(m)? {
            p.empire.diet_location = text(game_string::read(m, geometry.addr() + ProvinceGeometry::NAME)?)?;
        }
    }
    p.tips.push((Field::DietLocation, localized(m, "PERPETUAL_DIET_LOCATION")?.into()));
    p.tips.push((Field::Members, Tip::new(localized(m, "HRE_NUM_MEMBERS")?, localized(m, "HRE_NUM_MEMBERS_DELAYED")?)));
    let status = game_string::key(m, at + STATUS_TEXT)?;
    if !status.is_empty() {
        p.tips.push((Field::EmpireStatus, localized(m, &status)?.into()));
    }
    let db = STATIC_MODIFIERS.call(m, [])?;
    let title = localized(m, "HRE_INFLUENCE_DESC")?;
    let mut changes = localized(m, "HRE_INFLUENCE_GAIN")?.as_bytes().to_vec();
    changes.extend(localized(m, "HRE_INFLUENCE_LOSS")?.as_bytes());
    p.tips.push((Field::Authority, Tip::new(title.clone(), text(changes)?)));
    p.tips.push((Field::Influence, Tip::new(title, authority_effects(m, db)?)));
    if db != 0 {
        p.tips.push((Field::Benefits, emperor_benefits(m, at, m.ptr(db + EMPEROR_BENEFITS)?)?));
    }
    Ok(())
}

fn modifier_text(m: &Memory, set: usize, per_point: bool) -> GResult<Vec<u8>> {
    if set == 0 {
        return Ok(vec![]);
    }
    let describe = m.vslot(set, STATIC_MODIFIER_DESCRIBE_SLOT)?;
    Ok(game_string::written(m, |out| m.call(describe, &[set, out, 0, usize::from(per_point), 0, RouteOptions::NO_TAG as usize, 0]))?.1)
}

// The value hover describes the two base static modifiers, then the
// per-point effects on either side of the authority threshold. Monthly
// change has its own hover and does not enter this calculation.
fn authority_effects(m: &Memory, db: usize) -> GResult<GameText> {
    if db == 0 {
        return Ok(GameText::empty());
    }
    let mut out = Vec::new();
    let paragraph = |bytes: &mut Vec<u8>| {
        if !bytes.is_empty() {
            if !bytes.ends_with(b"\n") {
                bytes.push(b'\n');
            }
            if !bytes.ends_with(b"\n\n") {
                bytes.push(b'\n');
            }
        }
    };
    for (offset, key) in [(AUTHORITY_EFFECT, c"IMPERIAL_AUTHORITY_EMPEROR_EFFECT"), (MEMBER_EFFECT, c"IMPERIAL_AUTHORITY_MEMBER_EFFECT")] {
        let description = modifier_text(m, m.ptr(db + offset)?, false)?;
        if !description.is_empty() {
            paragraph(&mut out);
            out.extend(format_text(m, key, &[(c"MODIFIERDESC", &description)])?.as_bytes());
        }
    }
    for (header, effects) in [
        (c"IMPERIAL_AUTHORITY_BONUS_DESC", [(EMPEROR_BONUS, c"IMPERIAL_AUTHORITY_BONUS_EMP_DESC"), (MEMBER_BONUS, c"IMPERIAL_AUTHORITY_BONUS_MEM_DESC")]),
        (
            c"IMPERIAL_AUTHORITY_PENALTY_DESC",
            [(EMPEROR_PENALTY, c"IMPERIAL_AUTHORITY_PENALTY_EMP_DESC"), (MEMBER_PENALTY, c"IMPERIAL_AUTHORITY_PENALTY_MEM_DESC")],
        ),
    ] {
        let mut started = false;
        for (offset, key) in effects {
            let description = modifier_text(m, m.ptr(db + offset)?, true)?;
            if description.trim_ascii().is_empty() {
                continue;
            }
            if !started {
                paragraph(&mut out);
                out.extend(
                    game_string::written(m, |s| {
                        THRESHOLD_TEXT.target().call(m, [s, header.as_ptr() as usize, c"VALUE".as_ptr() as usize, m.at(AUTHORITY_THRESHOLD)])
                    })?
                    .1,
                );
                started = true;
            }
            if matches!(offset, MEMBER_BONUS | MEMBER_PENALTY) && !out.ends_with(b"\n") {
                out.push(b'\n');
            }
            out.extend(format_text(m, key, &[(c"MODIFIERDESC", &description)])?.as_bytes());
        }
    }
    text(out)
}

fn emperor_benefits(m: &Memory, at: usize, set: usize) -> GResult<Tip> {
    if set == 0 || m.call(m.vslot(set, curia::HAS_BENEFITS)?, &[set])? as u8 == 0 {
        return Ok(Tip::default());
    }
    let mut main = localized(m, "EMPEROR_BENEFIT")?.as_bytes().to_vec();
    main.extend(modifier_text(m, set, false)?);
    main.push(b'\n');
    let mut list = vec![];
    for key in ["IMPERIALRELATIONSTITLE", "RELIGIOUSUNITYTITLE", "GRANTELECTORATETITLE", "GRANTFREECITYTITLE", "DEMANDUNLAWFULTERRITORYTITLE"] {
        if !list.is_empty() {
            list.push(b'\n');
        }
        list.extend(localized(m, key)?.as_bytes());
    }
    main.extend(format_text(m, c"EMPEROR_DIPACTIONS_DESC", &[(c"LIST", &list)])?.as_bytes());
    let total = integer_text(m, m.i32(at + PRINCE_COUNT)?)?;
    let cities = integer_text(m, m.i32(at + CITY_COUNT)?)?;
    let mut delayed = format_text(m, c"NUM_OF_PRINCES", &[(c"TOTAL", &total), (c"CITIES", &cities)])?.as_bytes().to_vec();
    delayed.extend(modifier_text(m, at + PRINCE_MODIFIERS, false)?);
    Ok(Tip::new(text(main)?, text(delayed)?))
}

#[repr(C)]
struct ProvinceArray {
    methods: usize,
    data: usize,
    capacity: i32,
    count: i32,
    inline: [usize; INLINE_PROVINCES],
}

// The game repeats the adjacency check as new provinces join. The output
// contains pointers and can grow beyond its inline space on the game heap.
fn province_count(m: &Memory, at: usize, actor: usize) -> GResult<i32> {
    let mut array = ProvinceArray { methods: m.at(PROVINCE_ARRAY_TABLE), data: 0, capacity: INLINE_PROVINCES as i32, count: 0, inline: [0; INLINE_PROVINCES] };
    array.data = array.inline.as_mut_ptr() as usize;
    let addr = &raw mut array as usize;
    let result = ADD_ALL.call(m, [at, actor, addr]);
    let count = array.count;
    FREE_PROVINCES.call(m, [addr])?;
    result?;
    Ok(count)
}

fn dismantling_effects(m: &Memory, actor: usize) -> GResult<GameText> {
    let mut delayed = Vec::new();
    let prestige = m.i32(m.at(PRESTIGE))?;
    if prestige != 0 {
        let value = game_string::written(m, |out| FORMAT_PRESTIGE.call(m, [out, &raw const prestige as usize, 1, 0]))?.1;
        delayed = game_string::localized_with(m, c"DISMANTLE_HRE_PRESTIGE_DESC".as_ptr() as usize, &[(c"VAL", &value)])?;
    }
    let db = SCRIPT_DATABASE.call(m, [])?;
    if db != 0 {
        let script = m.ptr(db + DISMANTLING_SCRIPT)?;
        if script != 0 {
            let effects = game_string::written(m, |out| SCRIPT_EFFECTS.call(m, [script, out, actor]))?.1;
            if !effects.is_empty() && !delayed.is_empty() && !delayed.ends_with(b"\n") {
                delayed.push(b'\n');
            }
            delayed.extend(effects);
        }
    }
    text(delayed)
}

fn emperor_name(m: &Memory, c: Country) -> GResult<Vec<u8>> {
    let Some(ruler) = c.ruler(m)? else { return Ok(Vec::new()) };
    if m.ptr(ruler.addr() + REGENCY)? != 0 {
        if let Some(heir) = c.heir(m)? {
            let name = game_string::read(m, heir.addr() + HEIR_TITLE)?;
            if !name.is_empty() {
                return Ok(name);
            }
        }
    }
    Ok(game_string::written(m, |out| GameFunction::<2>::at(PERSON_FULL_NAME).call(m, [ruler.addr(), out]))?.1)
}

#[repr(C)]
struct ReformEntry {
    reserved: [u8; 0x20],
    toggle: usize,
    scope: [u64; scope::SIZE / 8],
    reform: usize,
}

fn reform(m: &Memory, p: &Page, item: usize, row: &mut Row) -> GResult<()> {
    // The formatter compares its second argument to the toggle and appends
    // to the aggregate in its third. Neither identity is ever dereferenced.
    const BUTTON: usize = 1;
    const TOGGLE: usize = 2;
    let mut entry = ReformEntry { reserved: [0; 0x20], toggle: TOGGLE, scope: [0; scope::SIZE / 8], reform: item };
    let addr = &raw mut entry as usize;
    let scope = addr + offset_of!(ReformEntry, scope);
    // The scope points into itself and the formatter resets its cursors.
    conditions::SCOPE.call(m, [scope, p.actor.0 as usize, 0, 0])?;
    let tip = |hit| aggregate(m, |out| REFORM_TIP.call(m, [addr, hit, out]));
    let result = tip(BUTTON).and_then(|button| {
        row.choice.tooltip = button.main;
        row.choice.delayed = button.delayed;
        row.tips.push((Field::ReformToggle, tip(TOGGLE)?));
        Ok(())
    });
    conditions::SCOPE_DESTROY.call(m, [scope])?;
    result
}

pub(super) fn empire_page(m: &Memory, ctx: &World, p: &mut Page) -> GResult<()> {
    use celestial_empire as ce;
    use empire::*;
    let celestial = p.window == Window::Celestial;
    let (offset, token, check) = if celestial { (CELESTIAL, CELESTIAL_TOKEN, ce::MAY_PASS) } else { (HRE, HRE_TOKEN, MAY_PASS) };
    let at = ctx.world.addr() + offset;
    let emperor = Tag(m.u64(at + field::EMPEROR)?);
    p.ruler(m, emperor)?;
    if celestial {
        celestial::controls(m, p, at)?;
    }
    if !emperor.normal() {
        return Ok(());
    }
    p.value = fixed(m.i32(at + field::VALUE)?)?;
    let actor = p.actor.0 as usize;
    if celestial {
        growth(m, p, |out, tooltip| MANDATE.call(m, [at, out, tooltip]))?;
        celestial::details(m, ctx, p, at, emperor)?;
    } else {
        controls(m, ctx, p, at)?;
        growth(m, p, |out, tooltip| AUTHORITY.call(m, [at, out, tooltip, 1]))?;
        incident_options(m, ctx, p)?;
        league_members(m, ctx, p)?;
        members_and_electors(m, ctx, p, at)?;
        past_incidents(m, p, at)?;
    }
    let enacted = passed(m, at)?;
    let voter = country(m, ctx, p.actor)?;
    let show_vote = !celestial && p.actor != emperor && in_empire(m, voter)?;
    for (i, item) in offered(m, if celestial { emperor } else { p.actor }, token)?.into_iter().enumerate() {
        let key = game_string::key(m, item + reform::KEY)?;
        let name = text(game_string::written(m, |out| REFORM_NAME.call(m, [item, out]))?.1)?;
        let mut row = Row::new(Group::Reforms, i as u64, name);
        row.sprite = text(format!("GFX_{key}"))?;
        row.branch = text(game_string::read(m, item + reform::CONTAINER)?)?;
        row.selected = enacted.contains(&item);
        let (may, help) = if celestial {
            game_string::written(m, |out| check.call(m, [at, actor, item, out]))?
        } else {
            (if row.selected { 0 } else { check.call(m, [at, actor, item, 0])? }, vec![])
        };
        row.choice = p.choice(&key, !row.selected && may as u8 != 0 && p.actor == emperor, GameText::empty(), written_pass(&key))?;
        if celestial {
            celestial::reform(m, p, item, help, &mut row)?;
        } else {
            if p.actor == emperor && enacted.last() == Some(&item) && MAY_REVOKE.call(m, [at, 0])? as u8 != 0 {
                let mut revoke = p.choice(&key, true, GameText::empty(), written_revoke(emperor))?;
                let description = format_text(m, c"HRE_REVOKE_CONFIRM_DESC", &[(c"REFORM", row.name.as_bytes())])?;
                let effects = game_string::written(m, |out| REVOKE_EFFECTS.target().call(m, [at, out]))?.1;
                revoke.prompt = Some(ConfirmPrompt { title: localized(m, "HRE_REVOKE_CONFIRM_TITLE")?, body: combine(&description, &effects)? });
                row.imperial.revoke = Some(Box::new(revoke));
            }
            if show_vote {
                let supports = SUPPORTS.target().call(m, [voter.addr(), item])? as u8 != 0;
                let index = m.i32(item + REFORM_INDEX)?;
                let unlocked = index >= enacted.len() as i32;
                let target = if unlocked && supports { prerequisite_index(m, item)? } else { index };
                let choice = p.choice(&format!("{key}/{supports}"), unlocked, GameText::empty(), written_vote(p.actor, target))?;
                row.imperial.toggle = Some(Box::new(ReformVote { supports, choice }));
            }
            reform(m, p, item, &mut row)?;
        }
        p.rows.push(row)
    }
    Ok(())
}

fn prerequisite_index(m: &Memory, item: usize) -> GResult<i32> {
    let db = m.ptr(m.at(empire::REFORMS))?;
    let previous = if db != 0 { FIND_REFORM.target().call(m, [db, item + PREREQUISITE])? } else { 0 };
    Ok(if previous == 0 { -1 } else { m.i32(previous + REFORM_INDEX)? })
}

fn in_empire(m: &Memory, country: Country) -> GResult<bool> {
    let Some(capital) = country.capital(m)? else { return Ok(false) };
    Ok(capital.hidden(m)? & crate::domain::HRE as u8 != 0)
}

// The view uses the active countries and the capital's province flag, not
// the membership cache consulted by the Join action. In particular a dead
// country's old member index must not put its shield back in the grid.
fn member_rows(m: &Memory, world: NativeWorld, electors: &[Tag]) -> GResult<Vec<Row>> {
    let mut members = Vec::new();
    let countries = world.countries(m)?;
    let count = containers::bounded(world.countries_count(m)?, crate::MAX_COUNTRY_TAG_SLOTS)?;
    for i in 0..count {
        let Some(member) = Country::from_addr(m.ptr(countries + i * size_of::<usize>())?) else { continue };
        let tag = member.tag(m)?;
        if !tag.normal() || electors.contains(&tag) || !in_empire(m, member)? {
            continue;
        }
        let city = FREE_CITY.call(m, [member.addr()])? as u8 != 0;
        let mut row = Row::new(if city { Group::FreeCities } else { Group::Members }, tag.0, nation(m, tag)?);
        row.country = Some(tag);
        row.imperial.free_city = city;
        members.push(row);
    }
    // Both partitions use a stable comparison of the native, localized
    // country names. Equal names retain their active-country order.
    members.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(members)
}

fn members_and_electors(m: &Memory, ctx: &World, p: &mut Page, at: usize) -> GResult<()> {
    let electors =
        containers::chain(m, m.ptr(at + ELECTORS)?, NEXT_ELECTOR, 4096)?.into_iter().map(|node| m.u64(node).map(Tag)).collect::<Result<Vec<_>, _>>()?;
    for row in p.rows.iter_mut().filter(|r| matches!(r.group, Group::League | Group::Heretics)) {
        row.imperial.elector = row.country.is_some_and(|country| electors.contains(&country));
    }
    p.rows.extend(member_rows(m, ctx.world, &electors)?);
    let special = crate::special_countries(m)?;
    let mut candidates = Vec::new();
    for raw in containers::array(m, ctx.world.addr() + CANDIDATES, crate::MAX_COUNTRY_TAG_SLOTS)? {
        let tag = Tag(raw as u64);
        if tag.normal() && !special.contains(&i32::from(tag.index())) && country(m, ctx, tag)?.owned_count(m)? != 0 {
            candidates.push(tag);
        }
    }
    let hereditary = m.u8(at + HEREDITARY)? != 0;
    let reforms = next_reforms(m, at)?;
    for elector in electors.iter().copied().filter(|tag| tag.normal()) {
        let voter = country(m, ctx, elector)?;
        let vote = Tag(m.u64(voter.addr() + VOTE)?);
        let mut row = Row::new(Group::Electors, elector.0, nation(m, elector)?);
        row.country = Some(elector);
        if elector == p.actor {
            let next = m.i32(voter.addr() + VOTE_DATE)?.wrapping_add(m.i32(m.at(CHANGE_INTERVAL))?.wrapping_mul(24));
            row.imperial.vote_on_cooldown = ctx.world.date(m)? < next;
            p.empire.may_vote = !hereditary && !row.imperial.vote_on_cooldown;
            let tip = vote_tip(m, elector, vote, row.imperial.vote_on_cooldown.then_some(next))?;
            p.tips.push((Field::ElectoralVote, tip.into()));
            if p.empire.may_vote {
                election_candidates(m, ctx.world, p, voter, vote)?;
            }
        }
        if vote.normal() {
            row.target = Some(vote);
            let name = nation(m, vote)?;
            let vote_key = if vote == elector { c"HRE_OTHER_VOTE_SELF" } else { c"HRE_OTHER_VOTE" };
            row.detail = format_text(m, vote_key, &[(c"ELECTOR", row.name.as_bytes()), (c"VOTE", name.as_bytes())])?;
            row.choice.tooltip = format_text(m, c"HRE_ELECTOR", &[(c"NAME", row.name.as_bytes()), (c"VOTE", name.as_bytes())])?;
        }
        if hereditary {
            row.value = text(b"-")?;
            row.choice.tooltip = localized(m, "EMPIRE_IS_INHERITABLE")?;
        } else {
            if elector == p.actor {
                row.choice.tooltip = row.name.clone();
            } else if let Some(reason) = electoral_mission(m, ctx, &electors, voter)? {
                row.choice.delayed = reason;
            }
            electoral_scores(m, p, voter, &candidates, &mut row)?;
        }
        if elector != p.actor {
            row.choice.delayed = reform_scores(m, voter, &reforms, &row.choice.delayed)?;
        }
        p.rows.push(row);
    }
    Ok(())
}

fn vote_tip(m: &Memory, actor: Tag, target: Tag, next: Option<i32>) -> GResult<GameText> {
    let mut tip = if actor.index() == target.index() {
        localized(m, "CURRENTLY_VOTING_FOR_SELF")?.as_bytes().to_vec()
    } else {
        let mut main = localized(m, "CURRENTLY_VOTING_FOR")?.as_bytes().to_vec();
        if target.normal() {
            main.extend(b"\xa7Y");
            main.extend(nation(m, target)?.as_bytes());
            main.extend(b"\xa7W.");
        }
        main
    };
    if let Some(day) = next {
        tip.push(b'\n');
        tip.extend(localized(m, "CANT_CAST_ELECTORAL_VOTE")?.as_bytes());
        tip.extend(game_string::written(m, |out| VOTE_EXPIRY.target().call(m, [&raw const day as usize, out, 0]))?.1);
    }
    text(tip)
}

// Unlike the score tooltip, the picker walks all active countries. The
// current target is part of the command identity so a new vote cannot
// silently replace one made since the picker was displayed.
fn election_candidates(m: &Memory, world: NativeWorld, p: &mut Page, voter: Country, current: Tag) -> GResult<()> {
    let countries = world.countries(m)?;
    let count = containers::bounded(world.countries_count(m)?, crate::MAX_COUNTRY_TAG_SLOTS)?;
    for i in 0..count {
        let Some(candidate) = Country::from_addr(m.ptr(countries + i * size_of::<usize>())?) else { continue };
        let tag = candidate.tag(m)?;
        if !tag.normal() || tag.index() == current.index() {
            continue;
        }
        let Some(capital) = candidate.capital(m)? else { continue };
        if !discovered(m, capital, p.actor)? || ELIGIBLE.target().call(m, [world.addr() + empire::HRE, tag.0 as usize, 0])? as u8 == 0 {
            continue;
        }
        let opinion = opinion(m, voter, tag)?;
        let value = if tag.index() == p.actor.index() {
            text(b"-")?
        } else {
            text(game_string::written(m, |out| OPINION.target().call(m, [out, opinion as usize, 1]))?.1)?
        };
        let name = nation(m, tag)?;
        let tip = text([localized(m, "CAST_VOTE_FOR")?.as_bytes(), b"\xa7Y", name.as_bytes(), b"\xa7W."].concat())?;
        let vote = p.choice(&format!("{}/{}", current.0, tag.0), true, tip, empire::written_election(p.actor, tag))?;
        p.empire.candidates.push(empire::Candidate { country: tag, name, opinion, value, vote });
    }
    Ok(())
}

fn integer_text(m: &Memory, value: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| INTEGER_TEXT.target().call(m, [out, value as usize]))?.1)
}

fn electoral_mission(m: &Memory, ctx: &World, electors: &[Tag], voter: Country) -> GResult<Option<GameText>> {
    let eligible = |candidate: Tag| -> GResult<bool> {
        Ok(candidate.normal() && ELIGIBLE.target().call(m, [ctx.world.addr() + empire::HRE, candidate.0 as usize, 0])? as u8 != 0)
    };
    let elector = voter.tag(m)?;
    if eligible(Tag(m.u64(voter.addr() + MISSION_CANDIDATE)?))? {
        return Ok(Some(localized(m, "HRE_MISSION_TO_VOTE")?));
    }
    if eligible(elector)? {
        for &other in electors {
            if other.normal() && other != elector && Tag(m.u64(country(m, ctx, other)?.addr() + VOTE)?) == elector {
                return Ok(Some(localized(m, "HRE_SOMEONE_ELSE")?));
            }
        }
        if INTERESTED.target().call(m, [voter.addr() + Country::STRATEGY])? as u8 != 0 {
            return Ok(Some(localized(m, "MISSION_INTEREST_IN_EMP")?));
        }
    }
    Ok(None)
}

// The native hover provider also mutates the GUI's country highlights.
// Only the score functions and localisation belong in the publication.
fn electoral_scores(m: &Memory, p: &Page, voter: Country, candidates: &[Tag], row: &mut Row) -> GResult<()> {
    let me = row.country == Some(p.actor);
    let (score, reasons) = game_string::written(m, |out| SCORE.call(m, [voter.addr(), p.actor.0 as usize, out, 0]))?;
    let points = integer_text(m, score as i32)?;
    let mut ratings = Vec::with_capacity(candidates.len());
    let mut best = -1000;
    let mut rival = None;
    for &tag in candidates {
        let value = if tag == p.actor { score as i32 } else { SCORE.call(m, [voter.addr(), tag.0 as usize, 0, 0])? as i32 };
        ratings.push((tag, value));
        if tag != p.actor && value > best {
            rival = Some(tag);
            best = value;
        }
    }
    row.value = if me {
        localized(m, "HRE_VOTE_ELECTOR_YOU")?
    } else {
        let margin = (score as i32).wrapping_sub(best);
        text(game_string::written(m, |out| OPINION.target().call(m, [out, margin as usize, 1]))?.1)?
    };
    let relation = format_text(m, if me { c"HRE_RELATION_SELF" } else { c"HRE_RELATION" }, &[(c"NAME", row.name.as_bytes()), (c"POINTS", &points)])?;
    let mut ranking = format_text(m, c"HRE_VOTE_SCORE_DESC", &[(c"ELECTOR", row.name.as_bytes())])?.as_bytes().to_vec();
    ranking.push(b'\n');
    ratings.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    for (candidate, value) in ratings.into_iter().take(11) {
        ranking.push(b'@');
        ranking.extend(candidate.letters());
        ranking.extend(nation(m, candidate)?.as_bytes());
        ranking.extend(b": \xa7Y");
        ranking.extend(integer_text(m, value)?);
        ranking.extend(b"\xa7W\n");
    }
    row.tips.push((Field::Rating, Tip::new(relation, text(ranking)?)));
    if me || !row.choice.delayed.is_empty() {
        return Ok(());
    }
    let rating = format_text(m, c"HRE_THEY_VOTE_CAUSE", &[(c"VAL", &points)])?;
    row.choice.tooltip = combine(&combine(&row.choice.tooltip, rating.as_bytes())?, &reasons)?;
    let (other, key) = if row.target == Some(p.actor) {
        if p.ruler == Some(p.actor) {
            (rival, c"HRE_RIVAL_VOTE_CAUSE")
        } else {
            (p.ruler, c"HRE_EMP_VOTE_CAUSE")
        }
    } else if row.target == row.country {
        (row.target, c"HRE_PREF_VOTE_CAUSE_SELF")
    } else {
        (row.target, c"HRE_PREF_VOTE_CAUSE")
    };
    if let Some(tag) = other {
        let (score, reasons) = game_string::written(m, |out| SCORE.call(m, [voter.addr(), tag.0 as usize, out, 0]))?;
        let line = format_text(m, key, &[(c"VAL", &integer_text(m, score as i32)?), (c"NAME", nation(m, tag)?.as_bytes())])?;
        row.choice.delayed = text([b"\n".as_slice(), line.as_bytes(), b"\n", &reasons].concat())?;
    }
    Ok(())
}

const INLINE_REFORMS: usize = 16;
#[repr(C)]
#[derive(Default)]
struct ReformArray {
    methods: usize,
    data: usize,
    capacity: i32,
    count: i32,
    inline: [usize; INLINE_REFORMS],
}

fn next_reforms(m: &Memory, empire: usize) -> GResult<Vec<usize>> {
    let mut array = ReformArray::default();
    let addr = &raw mut array as usize;
    NEXT_REFORMS.target().call(m, [empire, addr, 0])?;
    let rows = containers::array(m, addr, empire::MOST);
    DROP_REFORMS.target().call(m, [addr])?;
    Ok(rows?)
}

fn reform_scores(m: &Memory, country: Country, reforms: &[usize], previous: &GameText) -> GResult<GameText> {
    let mut delayed = previous.as_bytes().to_vec();
    for &item in reforms {
        let mut value = 0i32;
        let reasons = game_string::written(m, |out| REFORM_SUPPORT.target().call(m, [country.addr(), &raw mut value as usize, item, out]))?.1;
        let name = game_string::written(m, |out| empire::REFORM_NAME.call(m, [item, out]))?.1;
        let score = game_string::written(m, |out| SIGNED_BALANCE.call(m, [out, &raw const value as usize, 1, 1, 0]))?.1;
        let key = if value > 0 { c"MEMBER_BACKING_DUE_TO" } else { c"MEMBER_OPPOSE_DUE_TO" };
        delayed.push(b'\n');
        delayed.extend(format_text(m, key, &[(c"SCORE", &score), (c"REFORM", &name)])?.as_bytes());
        delayed.extend(reasons);
    }
    text(delayed)
}

fn past_incidents(m: &Memory, p: &mut Page, at: usize) -> GResult<()> {
    use empire::{definition, incident};
    use eu4_harmony_core_native::objects::Event;
    for (i, record) in containers::array(m, at + PAST_INCIDENTS, 4096)?.into_iter().enumerate() {
        if record == 0 {
            continue;
        }
        let def = m.ptr(record + incident::DEFINITION)?;
        if def == 0 {
            continue;
        }
        let name = localized(m, &game_string::key(m, def + definition::KEY)?)?;
        let mut scope = Scope::copy(m, record + incident::SCOPE)?;
        let mut row = Row::new(Group::PastIncidents, i as u64, text(event_text(m, scope.address(), name.as_bytes())?)?);
        let mut main = game_string::with_string(m, name.as_bytes(), |s| game_string::written(m, |out| HIGHLIGHT.target().call(m, [out, s])).map(|(_, v)| v))?;
        let index = m.u32(record + incident::FAVORED)? as usize;
        if let Some(event) = Event::from_addr(INCIDENT_EVENT.call(m, [def + definition::EVENT])?) {
            if let Some(Some(option)) = event.options().slots(m, 4096)?.get(index) {
                let choice = localized(m, &option.name().key(m)?)?;
                main.push(b'\n');
                main.extend(event_text(m, scope.address(), choice.as_bytes())?);
                let effects = game_string::written(m, |out| CHOICE_EFFECTS.target().call(m, [event.addr(), out, scope.address(), index]))?.1;
                row.choice.delayed = text(event_text(m, scope.address(), &effects)?)?;
            }
        }
        row.choice.tooltip = text(main)?;
        p.rows.push(row);
    }
    Ok(())
}

// The same command toggles membership. Bind its direction too, so a
// delayed join cannot turn into a departure when a publication changes.
pub(super) fn league_choice(page: &Page, key: &str, member: bool, allowed: bool, help: impl Into<Tip>) -> GResult<Choice> {
    use crate::commands::{write, Block};
    let written = write("join_religion_league", Block::new().tag("country", page.actor.letters()).word("religion", key));
    page.choice(&format!("{key}/{member}"), allowed, help, written)
}

fn league_members(m: &Memory, ctx: &World, p: &mut Page) -> GResult<()> {
    use eu4_harmony_core_native::objects::campaign::globals::RELIGIONS;
    let religions = m.ptr(m.at(RELIGIONS))?;
    if religions == 0 {
        return Ok(());
    }
    let official = m.ptr(religions + OFFICIAL)?;
    let heretic = m.ptr(religions + HERETIC)?;
    if let Some(faith) = Religion::from_addr(official) {
        p.empire.official = faith.icon(m)?;
    }
    if m.i32(ctx.world.addr() + LEAGUE_STATE)? != 1 || official == 0 || heretic == 0 {
        return Ok(());
    }
    p.empire.leagues = true;
    if let Some(faith) = Religion::from_addr(heretic) {
        p.empire.heretic = faith.icon(m)?;
    }
    let actor = country(m, ctx, p.actor)?;
    for (group, faith, action) in [(Group::League, official, Action::OfficialLeague), (Group::Heretics, heretic, Action::HereticLeague)] {
        let mut members = vec![];
        if group == Group::League {
            if let Some(emperor) = p.ruler.filter(|tag| tag.normal()) {
                let mut row = Row::new(group, emperor.0, nation(m, emperor)?);
                row.country = Some(emperor);
                row.imperial.free_city = FREE_CITY.call(m, [country(m, ctx, emperor)?.addr()])? as u8 != 0;
                row.selected = true;
                members.push(row);
            }
        }
        for entry in containers::entries(m, faith + LEAGUE_COUNTRIES, 8, 4096)? {
            let tag = Tag(m.u64(entry)?);
            if !tag.normal() || (group == Group::League && p.ruler.is_some_and(|emperor| emperor.index() == tag.index())) {
                continue;
            }
            let mut row = Row::new(group, tag.0, nation(m, tag)?);
            row.country = Some(tag);
            row.imperial.free_city = FREE_CITY.call(m, [country(m, ctx, tag)?.addr()])? as u8 != 0;
            row.selected = LEADS.call(m, [faith, tag.0 as usize])? as u8 != 0;
            members.push(row);
        }
        let member = members.iter().any(|r| r.country.is_some_and(|tag| tag.index() == p.actor.index()));
        let check = if member { LEAVE_LEAGUE } else { JOIN_LEAGUE };
        let (allowed, reasons) = game_string::written(m, |out| check.call(m, [actor.addr(), out]))?;
        let allowed = allowed as u8 != 0;
        if let Some(religion) = eu4_harmony_core_native::objects::Religion::from_addr(faith) {
            if let Some(key) = crate::commands::type_name(m, religion.token(m)?) {
                let faith_name = localized(m, &key)?;
                let main = format_text(m, c"HRE_LEAGUE", &[(c"RELIGION", faith_name.as_bytes())])?;
                let delayed = match (member, allowed) {
                    (true, true) => format_text(m, c"HRE_LEAGUE_MEMBER_DESC", &[(c"RELIGION", faith_name.as_bytes())])?,
                    (true, false) => {
                        let head = format_text(m, c"HRE_LEAGUE_CANNOT_LEAVE_DESC", &[(c"RELIGION", faith_name.as_bytes())])?;
                        combine(&head, &reasons)?
                    }
                    (false, true) => format_text(m, c"HRE_LEAGUE_DESC", &[(c"RELIGION", faith_name.as_bytes())])?,
                    (false, false) => {
                        let head = format_text(m, c"HRE_LEAGUE_CANNOT_JOIN_DESC", &[(c"RELIGION", faith_name.as_bytes())])?;
                        combine(&head, &reasons)?
                    }
                };
                p.actions.push((action, league_choice(p, &key, member, allowed, Tip::new(main, delayed))?));
            }
        }
        members.sort_by_key(|r| !r.selected);
        p.rows.extend(members);
    }
    Ok(())
}

fn incident_options(m: &Memory, ctx: &World, p: &mut Page) -> GResult<()> {
    use empire::*;
    use eu4_harmony_core_native::objects::Event;
    let world = ctx.world.addr();
    let at = m.ptr(world + world_field::INCIDENT)?;
    if at == 0 || m.u8(world + world_field::GONE)? != 0 {
        p.tips.push((Field::ImperialDiet, localized(m, "IMPERIAL_NO_INCIDENT_TITLE_TOOLTIP")?.into()));
        return Ok(());
    }
    let def = m.ptr(at + incident::DEFINITION)?;
    if def == 0 {
        return Ok(());
    }
    let Some(event) = Event::from_addr(INCIDENT_EVENT.call(m, [def + definition::EVENT])?) else { return Ok(()) };
    let id = game_string::key(m, def + definition::EVENT)?;
    let ends = m.i32(at + incident::ENDS)?;
    let title = localized(m, &game_string::key(m, def + definition::KEY)?)?;
    p.description = format_text(m, c"INCIDENT_ACTIVE", &[(c"INCIDENT", title.as_bytes())])?;
    p.secondary = text(game_string::written(m, |out| INCIDENT_EXPIRY.target().call(m, [at + incident::ENDS, out]))?.1)?;
    let tip = format_text(m, c"IMPERIAL_INCIDENT_TITLE_TOOLTIP", &[(c"INCIDENT", title.as_bytes()), (c"EXPIRY", p.secondary.as_bytes())])?;
    p.tips.push((Field::ImperialDiet, tip.into()));
    let members = m.ptr(world + world_field::MEMBERS)?;
    let index = m.i32(country(m, ctx, p.actor)?.addr() + MEMBER_INDEX)?;
    let emperor = p.ruler == Some(p.actor);
    let may = emperor || (index >= 0 && members != 0 && m.u8(members + index as usize)? != 0);
    let princes = m.i32(world + world_field::PRINCES)?;
    let mut picked = emperor.then(|| m.i32(at + incident::FAVORED)).transpose()?;
    let mut votes = std::collections::BTreeMap::new();
    let data = m.ptr(at + incident::VOTES + containers::ARRAY_DATA)?;
    if data != 0 {
        for i in 0..m.i32(at + incident::VOTES + containers::ARRAY_COUNT)?.clamp(0, MOST_VOTES as i32) as usize {
            let record = data + i * incident::VOTE_SIZE;
            let choice = m.i32(record + incident::VOTE_OPTION)?;
            *votes.entry(choice).or_insert(0usize) += 1;
            if !emperor && Tag(m.u64(record)?) == p.actor {
                picked = Some(choice)
            }
        }
    }
    let mut scope = Scope::copy(m, at + incident::SCOPE)?;
    for (index, option) in event.options().slots(m, 4096)?.into_iter().enumerate() {
        let Some(option) = option else { continue };
        if !scope.holds(option.trigger_addr())? {
            continue;
        }
        let key = option.name().key(m)?;
        let mut row = Row::new(Group::Incidents, index as u64, localized(m, &key)?);
        row.sprite = text(format!("GFX_{key}"))?;
        row.selected = picked == Some(index as i32);
        row.value = text(format!("{} / {princes}", votes.get(&(index as i32)).copied().unwrap_or_default()))?;
        row.choice = p.choice(&format!("{id}/{ends}/{key}"), may, combine(&row.name, p.secondary.as_bytes())?, written_pick(p.actor, index as u32))?;
        p.rows.push(row);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const SAX: Tag = Tag(u64::from_le_bytes([b'S', b'A', b'X', 0, 1, 0, 0, 1]));
    const HAB: Tag = Tag(u64::from_le_bytes([b'H', b'A', b'B', 0, 2, 0, 0, 1]));

    #[test]
    fn empire_orders_preserve_the_native_case_and_member_layout() {
        use empire::*;
        assert_eq!(written_dismantle(SAX), r#"dismantleHRE={ country="SAX" }"#);
        assert_eq!(written_leave(SAX), r#"leave_hre={ country="SAX" }"#);
        assert_eq!(written_join(SAX), r#"join_hre={ members={ dummy="SAX" } }"#);
        assert_eq!(written_add(SAX), r#"add_all_provinces_to_hre={ members={ dummy="SAX" } }"#);
        assert_eq!(written_election(SAX, HAB), r#"cast_electoral_vote_command={ elector="SAX" target="HAB" }"#);
        assert_eq!(written_vote(SAX, -1), r#"hre_vote={ country="SAX" index=-1 }"#);
        assert_eq!(written_vote(SAX, 3), r#"hre_vote={ country="SAX" index=3 }"#);
    }

    #[test]
    fn withdrawing_support_uses_the_prerequisite_or_minus_one() {
        extern "C" fn find(db: usize, key: *const u8) -> usize {
            if unsafe { *key } == b'a' {
                db
            } else {
                0
            }
        }
        let db = Object::new(REFORM_INDEX + 4).i32(REFORM_INDEX, 4);
        let item = Object::new(PREREQUISITE + game_string::OBJECT).string(PREREQUISITE, "ancestor");
        let image = Image::new();
        image.u64(empire::REFORMS, db.at() as u64).function(FIND_REFORM.target().rva(), find as *const ());
        assert_eq!(prerequisite_index(image.memory(), item.at()).unwrap(), 4);
        item.set(PREREQUISITE, &[0]);
        assert_eq!(prerequisite_index(image.memory(), item.at()).unwrap(), -1);
    }

    #[test]
    fn reform_votes_and_revocations_are_rechecked_separately_from_enactment() {
        let mut page = Page::new(Window::Empire, SAX);
        let mut row = Row::new(Group::Reforms, 0, GameText::empty());
        let choice = page.choice("reform/true", true, GameText::empty(), empire::written_vote(SAX, -1)).unwrap();
        let vote = choice.command.clone().unwrap();
        row.imperial.toggle = Some(Box::new(empire::ReformVote { supports: true, choice }));
        page.rows.push(row);
        assert!(vote.current(&page));
        page.rows[0].imperial.toggle = None;
        assert!(!vote.current(&page));
        let choice = page.choice("last", true, GameText::empty(), empire::written_revoke(SAX)).unwrap();
        let revoke = choice.command.clone().unwrap();
        page.rows[0].imperial.revoke = Some(Box::new(choice));
        assert!(revoke.current(&page));
        assert!(page.rows[0].choice.command.is_none());
        let replaced = page.choice("another", true, GameText::empty(), empire::written_revoke(SAX)).unwrap();
        page.rows[0].imperial.revoke = Some(Box::new(replaced));
        assert!(!revoke.current(&page));
    }

    #[test]
    fn election_excludes_the_current_vote_ineligible_and_undiscovered_countries() {
        use crate::domain::{BIT_COUNT, DISCOVERY, WORD_CAPACITY, WORD_COUNT};
        extern "C" fn eligible(_: usize, tag: u64, _: usize) -> usize {
            usize::from(Tag(tag).index() != 4)
        }
        extern "C" fn name(_: usize, _: usize, _: usize, _: usize) -> usize {
            static NAME: [u64; 4] = [b'A' as u64, 0, 1, 15];
            NAME.as_ptr() as usize
        }
        extern "C" fn value(out: *mut u8, opinion: i32, colored: usize) -> usize {
            if opinion == -45 && colored == 1 {
                unsafe { game_string::set_inline(out, b"-45") }
            }
            out as usize
        }
        extern "C" fn localize(out: *mut u8, key: *const std::ffi::c_char, _: usize, _: usize) -> usize {
            if unsafe { CStr::from_ptr(key) } == c"CAST_VOTE_FOR" {
                unsafe { game_string::set_inline(out, b"Vote for ") }
            }
            out as usize
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image
            .function(ELIGIBLE.target().rva(), eligible as *const ())
            .function(COUNTRY_NAME.rva(), name as *const ())
            .function(OPINION.target().rva(), value as *const ())
            .function(game_string::LOCALIZE_AT.rva(), localize as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let opinions = [0i16, 0, -45, 1, 2, 3];
        let voter = Object::new(Country::OPINION_CACHE_END + 8)
            .u64(Country::OPINION_CACHE, opinions.as_ptr() as u64)
            .u64(Country::OPINION_CACHE_END, opinions.as_ptr_range().end as u64);
        let current = Tag(u64::from_le_bytes([b'B', b'O', b'H', 0, 3, 0, 0, 1]));
        let hidden = Tag(u64::from_le_bytes([b'B', b'R', b'A', 0, 5, 0, 0, 1]));
        let countries = [SAX, HAB, current, Tag(0x0100_0004_0041_5246), hidden].map(|tag| {
            let capital = Object::new(Province::FOGGED + 1)
                .u8(Province::FOGGED, if tag == hidden { Province::UNDISCOVERED_BIT } else { 0 })
                .points_to(Province::DISCOVERED_BY, Object::new(4))
                .i32(DISCOVERY + WORD_CAPACITY, 1)
                .i32(DISCOVERY + WORD_COUNT, 1)
                .i32(DISCOVERY + BIT_COUNT, 6);
            Object::new(Country::CAPITAL + 8).u64(Country::TAG, tag.0).points_to(Country::CAPITAL, capital)
        });
        let ptrs = countries.each_ref().map(|c| c.at());
        let world = Object::new(NativeWorld::COUNTRIES_COUNT + 4)
            .u64(NativeWorld::COUNTRIES, ptrs.as_ptr() as u64)
            .i32(NativeWorld::COUNTRIES_COUNT, ptrs.len() as i32);
        let mut page = Page::new(Window::Empire, SAX);
        election_candidates(image.memory(), NativeWorld::from_addr(world.at()).unwrap(), &mut page, Country::from_addr(voter.at()).unwrap(), current).unwrap();
        let candidates = &page.empire.candidates;
        assert_eq!(candidates.iter().map(|c| c.country).collect::<Vec<_>>(), [SAX, HAB]);
        assert_eq!(candidates[0].value.as_bytes(), b"-");
        assert_eq!(candidates[1].value.as_bytes(), b"-45");
        assert_eq!(candidates[1].vote.tooltip.as_bytes(), b"Vote for \xa7YA\xa7W.");
        let command = candidates[1].vote.command.clone().unwrap();
        assert!(command.current(&page));
        page.empire.candidates.clear();
        assert!(!command.current(&page));
    }

    #[test]
    fn grids_exclude_electors_and_foreign_capitals_and_sort_names_stably() {
        static FIRST: [u64; 4] = [b'A' as u64, 0, 1, 15];
        static LAST: [u64; 4] = [b'Z' as u64, 0, 1, 15];
        extern "C" fn name(tag: *const Tag, _: usize, _: usize, _: usize) -> usize {
            let index = unsafe { (*tag).index() };
            if index == 1 {
                LAST.as_ptr() as usize
            } else {
                FIRST.as_ptr() as usize
            }
        }
        extern "C" fn free_city(member: usize) -> usize {
            let tag = unsafe { *((member + Country::TAG) as *const Tag) };
            usize::from(tag.index() == 5)
        }
        let image = Image::new();
        image.function(COUNTRY_NAME.rva(), name as *const ()).function(FREE_CITY.rva(), free_city as *const ());
        let tag = |i| Tag(u64::from_le_bytes([b'T', b'A', b'G', 0, i, 0, 0, 1]));
        let countries = [1, 3, 2, 4, 5, 6].map(|i| {
            let capital = Object::new(Province::HIDDEN + 1).u8(Province::HIDDEN, if i == 4 { 0 } else { crate::domain::HRE as u8 });
            Object::new(Country::CAPITAL + 8).u64(Country::TAG, tag(i).0).points_to(Country::CAPITAL, capital)
        });
        let ptrs = countries.each_ref().map(|c| c.at());
        let world = Object::new(NativeWorld::COUNTRIES_COUNT + 4)
            .u64(NativeWorld::COUNTRIES, ptrs.as_ptr() as u64)
            .i32(NativeWorld::COUNTRIES_COUNT, ptrs.len() as i32);
        let rows = member_rows(image.memory(), NativeWorld::from_addr(world.at()).unwrap(), &[tag(6)]).unwrap();
        let princes = rows.iter().filter(|r| r.group == Group::Members).map(|r| r.country.unwrap()).collect::<Vec<_>>();
        assert_eq!(princes, [tag(3), tag(2), tag(1)]);
        assert_eq!(rows.iter().find(|r| r.imperial.free_city).unwrap().country, Some(tag(5)));
        assert_eq!(rows.len(), 4);
    }

    #[test]
    fn the_vote_list_is_copied_before_the_native_destructor_runs() {
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn collect(_: usize, out: *mut ReformArray, include_passed: usize) -> usize {
            let array = unsafe { &mut *out };
            array.data = array.inline.as_ptr() as usize;
            array.inline[0] = 42;
            array.count = if include_passed == 0 { 1 } else { 2 };
            out as usize
        }
        extern "C" fn release(out: *mut ReformArray) {
            let array = unsafe { &mut *out };
            RELEASED.store(array.inline[0], Ordering::Relaxed);
            array.inline.fill(0);
        }
        let image = Image::new();
        image.function(NEXT_REFORMS.target().rva(), collect as *const ()).function(DROP_REFORMS.target().rva(), release as *const ());
        assert_eq!(next_reforms(image.memory(), 0).unwrap(), [42]);
        assert_eq!(RELEASED.load(Ordering::Relaxed), 42);
    }

    #[test]
    fn additions_use_the_inline_pointer_array_and_release_it_after_counting() {
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn collect(_: usize, actor: usize, out: usize) -> usize {
            if actor != 123 {
                return 0;
            }
            // The third argument points to the caller's writable array.
            let array = unsafe { &mut *(out as *mut ProvinceArray) };
            if array.capacity == 32 && array.data == out + 0x18 && array.count == 0 {
                array.count = 3;
            }
            1
        }
        extern "C" fn release(out: usize) -> usize {
            // The game's destructor clears the count.
            let array = unsafe { &mut *(out as *mut ProvinceArray) };
            RELEASED.store(array.count as usize, Ordering::Relaxed);
            array.count = 0;
            0
        }
        let image = Image::new();
        image.function(ADD_ALL.rva(), collect as *const ()).function(FREE_PROVINCES.rva(), release as *const ());
        assert_eq!(province_count(image.memory(), 0, 123).unwrap(), 3);
        assert_eq!(RELEASED.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn reform_hits_write_separate_pairs_in_one_live_scope() {
        static LIVE: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn create(at: usize, _: usize, _: usize, _: usize) -> usize {
            LIVE.store(at, Ordering::Relaxed);
            at
        }
        extern "C" fn describe(at: usize, hit: usize, out: usize) -> usize {
            if LIVE.load(Ordering::Relaxed) != at + 0x28 || out < 3 {
                return 0;
            }
            // The aggregate starts with two inline strings.
            unsafe {
                let selected = hit == (*(at as *const ReformEntry)).toggle;
                game_string::set_inline(out as *mut u8, if selected { b"vote" } else { b"reform" });
                game_string::set_inline((out + game_string::OBJECT) as *mut u8, if selected { b"support" } else { b"effects" });
            }
            1
        }
        extern "C" fn destroy(at: usize) -> usize {
            let _ = LIVE.compare_exchange(at, 0, Ordering::Relaxed, Ordering::Relaxed);
            0
        }
        let image = Image::new();
        image
            .function(conditions::SCOPE.rva(), create as *const ())
            .function(conditions::SCOPE_DESTROY.rva(), destroy as *const ())
            .function(REFORM_TIP.rva(), describe as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let mut row = Row::new(Group::Reforms, 1, GameText::empty());
        reform(image.memory(), &Page::new(Window::Empire, Tag(0)), 1234, &mut row).unwrap();
        assert_eq!(LIVE.load(Ordering::Relaxed), 0);
        assert_eq!(row.choice.tooltip.as_bytes(), b"reform");
        assert_eq!(row.choice.delayed.as_bytes(), b"effects");
        assert_eq!(row.tips, [(Field::ReformToggle, Tip::new(text("vote").unwrap(), text("support").unwrap()))]);
    }
}
