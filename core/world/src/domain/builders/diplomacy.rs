//! Macrobuilder quick diplomacy (`0x107b710`, `0x107a580`, `0x107c9d0`).
//! Only the selected header category's action list is evaluated, and only the
//! selected action collects per-country target rows.
use super::*;
use crate::{
    domain::{
        dialogs::outgoing,
        foreign::{acts, countries::actions as foreign_actions},
    },
    Ctx,
};
pub use eu4_harmony_core_domain::builders::diplomacy::{ActionId, ActionMenu, Candidate, DiplomacyGroup, Offer};
use eu4_harmony_core_native::{
    containers, game_heap,
    layout::NativeObject,
    objects::{
        campaign::functions::{COUNTRY_NAME, PAPACY_CURIA},
        country::Curia,
        AcceptanceFactor, DiplomaticAction, Religion,
    },
};
use std::ffi::{CStr, CString};

const HRE_EMPEROR: usize = 0x15e0;
const SCRIPTED_CATEGORY: usize = 0x30;
const SET_OFFER: usize = 0xe0;
const FALLBACK_ACCEPTANCE: usize = 0xc0;

static GREAT_POWERS_ACTIVE: CheckedCall<0> = CheckedCall::direct(0x11cc850, "e8 8b cd f5 fe", "Great power mechanic active");
static GREAT_POWER_ELIGIBLE: CheckedCall<1> = CheckedCall::direct(0x11cc85d, "e8 ee 27 60 ff", "Country eligible for great power status");
static KNOWLEDGE_SHARING_DLC: CheckedCall<0> = CheckedCall::direct(0x107be74, "e8 87 8e 8f ff", "Knowledge sharing DLC enabled in quick diplomacy");
static SCRIPTED_ACTIONS: CheckedCall<0> = CheckedCall::direct(0x107a493, "e8 e8 c6 53 ff", "Scripted diplomatic actions table in quick diplomacy");
static ACTION_VISIBLE: CheckedCall<6> = CheckedCall::direct(0x107a3d5, "e8 16 05 2e ff", "Check diplomatic action visibility in quick diplomacy");
static MAKE_ACTION: CheckedCall<5> = CheckedCall::direct(0x107a3f6, "e8 85 04 2e ff", "Construct diplomatic action in quick diplomacy");
static CREATE_PROTOTYPE_ACTION: CheckedCall<2> = CheckedCall::direct(0x107a833, "e8 d8 29 2e ff", "Construct prototype diplomatic action for label");
static SUM_FACTORS: CheckedCall<2> = CheckedCall::direct(0x107d266, "e8 d5 e6 46 ff", "Sum diplomatic acceptance factors in quick diplomacy");
static FORMAT_BREAKDOWN: CheckedCall<4> = CheckedCall::direct(0x107daef, "e8 bc b2 46 ff", "Format diplomatic acceptance breakdown in quick diplomacy");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x11cc7a4, "48 8b 80 e0 15 00 00", "Holy Roman Emperor tag on diplomatic builder").uses(&[HRE_EMPEROR]),
        Point::keep(0x11cc7e1, "48 8b 86 30 0f 00 00 4c 8b b8 78 05 00 00", "Country state religion papacy").uses(&[Country::STATE_RELIGION, Religion::PAPACY]),
        Point::keep(0x11cc809, "48 8b 50 24", "Curia controller tag").uses(&[Curia::CONTROLLER]),
        Point::keep(0x11cc81e, "80 78 20 00", "Curia active flag").uses(&[Curia::ACTIVE]),
        GREAT_POWERS_ACTIVE.point(),
        GREAT_POWER_ELIGIBLE.point(),
        Point::keep(0x11cc866, "0f b6 86 8f 28 00 00", "Country great power flag").uses(&[Country::SHIELD_GLOW]),
        KNOWLEDGE_SHARING_DLC.point(),
        SCRIPTED_ACTIONS.point(),
        Point::keep(0x107a4c1, "44 39 65 30", "Scripted diplomatic action category token").uses(&[SCRIPTED_CATEGORY]),
        ACTION_VISIBLE.point(),
        MAKE_ACTION.point(),
        CREATE_PROTOTYPE_ACTION.point(),
        Point::keep(0x107a885, "ff 90 e0 00 00 00", "Set offer state on prototype diplomatic action").uses(&[SET_OFFER]),
        Point::keep(0x107d275, "ff 90 c0 00 00 00", "Fallback diplomatic acceptance score without factors").uses(&[FALLBACK_ACCEPTANCE]),
        SUM_FACTORS.point(),
        FORMAT_BREAKDOWN.point(),
    ]
}

#[derive(Clone, Copy)]
struct ActionSpec {
    token: u32,
    offer: bool,
    script_ptr: usize,
}

struct OwnedAction<'m> {
    m: &'m Memory,
    action: DiplomaticAction,
}

impl<'m> OwnedAction<'m> {
    fn new(m: &'m Memory, addr: usize) -> Option<Self> {
        DiplomaticAction::from_addr(addr).map(|action| Self { m, action })
    }
}

impl Drop for OwnedAction<'_> {
    fn drop(&mut self) {
        let _ = self.action.destroy(self.m, 1);
    }
}

fn free_factor_vector(m: &Memory, vec: [usize; 3]) {
    let (begin, end, _cap) = (vec[0], vec[1], vec[2]);
    if begin == 0 {
        return;
    }
    let count = end.saturating_sub(begin) / AcceptanceFactor::SIZE;
    for i in 0..count.min(4096) {
        let _ = game_string::destroy_checked(m, begin + i * AcceptanceFactor::SIZE + AcceptanceFactor::TEXT);
    }
    let _ = game_heap::delete(m, begin, 0);
}

fn builtin_specs(group: DiplomacyGroup, knowledge_sharing: bool) -> Vec<(u32, bool)> {
    match group {
        DiplomacyGroup::Alliance => vec![
            (0x293d, true),
            (0x293d, false),
            (0x2f2e, true),
            (0x2f2e, false),
            (0x294d, true),
            (0x2de0, false),
            (0x2de0, true),
            (0x3acc, false),
            (0x3acc, true),
            (0x2f0e, true),
            (0x2f0f, true),
            (0x2f0f, false),
            (0x3320, true),
            (0x331d, true),
            (0x331d, false),
        ],
        DiplomacyGroup::Influence => vec![
            (0x301d, true),
            (0x301d, false),
            (0x3021, true),
            (0x293f, true),
            (0x293f, false),
            (0x2a9c, true),
            (0x2a9c, false),
            (0x2940, true),
            (0x2940, false),
            (0x34af, true),
            (0x2941, true),
            (0x2941, false),
            (0x2942, true),
            (0x35c4, true),
            (0x35bd, true),
            (0x35bd, false),
        ],
        DiplomacyGroup::Dynasty => vec![(0x28df, true), (0x28df, false), (0x2949, true), (0x2ff6, true), (0x2ff6, false)],
        DiplomacyGroup::Economy => {
            let mut list = vec![
                (0x293e, true),
                (0x293e, false),
                (0x2948, true),
                (0x2a25, true),
                (0x2a25, false),
                (0x3776, true),
                (0x3edc, true),
                (0x3323, true),
                (0x2e09, true),
                (0x2e09, false),
                (0x2a24, true),
            ];
            if knowledge_sharing {
                list.push((0x3778, true));
                list.push((0x3778, false));
            }
            list
        }
        DiplomacyGroup::Papacy => vec![(0x2cd5, true), (0x2cd6, true), (0x2cd6, false), (0x39c1, true)],
        DiplomacyGroup::Emperor => {
            vec![(0x2d46, true), (0x2d48, true), (0x2b1c, true), (0x3177, true), (0x31f6, true), (0x31f7, true), (0x2e0b, true), (0x3a6b, true), (0x3b85, true)]
        }
        DiplomacyGroup::GreatPowers => vec![(0x3469, true), (0x346e, true)],
    }
}

fn tab_specs(m: &Memory, group: DiplomacyGroup) -> GResult<Vec<ActionSpec>> {
    let ks = group == DiplomacyGroup::Economy && KNOWLEDGE_SHARING_DLC.target().call(m, [])? as u8 != 0;
    let mut specs: Vec<ActionSpec> = builtin_specs(group, ks).into_iter().map(|(token, offer)| ActionSpec { token, offer, script_ptr: 0 }).collect();
    let table = SCRIPTED_ACTIONS.target().call(m, [])?;
    if table != 0 {
        let want = group.token();
        for ptr in containers::pointers(m, table, 4096)?.into_iter().filter(|&p| p != 0) {
            if m.u32(ptr + SCRIPTED_CATEGORY)? == want {
                specs.push(ActionSpec { token: acts::SCRIPTED, offer: true, script_ptr: ptr });
            }
        }
    }
    Ok(specs)
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn prototype_meta(m: &Memory, actor: Tag, spec: ActionSpec) -> GResult<(ActionId, GameText, bool)> {
    let Some(owned) = OwnedAction::new(m, CREATE_PROTOTYPE_ACTION.target().call(m, [spec.token as usize, spec.script_ptr])?) else {
        return Err("missing diplomatic action prototype".to_string().into());
    };
    let a = owned.action;
    m.call(a.vslot(m, SET_OFFER)?, &[a.addr(), usize::from(spec.offer)])?;
    m.write(a.addr() + DiplomaticAction::FROM, &actor.0.to_le_bytes())?;
    m.write(a.addr() + DiplomaticAction::ACTOR, &actor.0.to_le_bytes())?;
    m.write(a.addr() + DiplomaticAction::STATE, &0i32.to_le_bytes())?;
    let title = text(game_string::written(m, |s| m.call(a.vslot(m, outgoing::TITLE)?, &[a.addr(), s]))?.1)?;
    let needs_answer = a.needs_answer(m)?;
    let script = if spec.token == acts::SCRIPTED {
        let raw_key = game_string::written(m, |s| m.call(a.vslot(m, DiplomaticAction::NAME)?, &[a.addr(), s]))?.1;
        fnv1a_64(&raw_key)
    } else {
        0
    };
    Ok((ActionId { token: spec.token, offer: spec.offer, script }, title, needs_answer))
}

fn format_colored_int(value: i32) -> Vec<u8> {
    if value == 0 {
        b"\xa7Y0\xa7!".to_vec()
    } else if value > 0 {
        let mut out = b"\xa7G".to_vec();
        out.extend_from_slice(value.to_string().as_bytes());
        out.extend_from_slice(b"\xa7!");
        out
    } else {
        let mut out = b"\xa7R".to_vec();
        out.extend_from_slice(value.to_string().as_bytes());
        out.extend_from_slice(b"\xa7!");
        out
    }
}

fn format_accepting_count(allowed: i32, accepting: i32) -> Vec<u8> {
    if allowed == 0 {
        let mut out = b"\xa7g".to_vec();
        out.extend_from_slice(accepting.to_string().as_bytes());
        out.extend_from_slice(b"\xa7!");
        out
    } else if accepting == 0 {
        b"\xa3no ".to_vec()
    } else {
        format_colored_int(accepting)
    }
}

fn replace_placeholder(template: &[u8], placeholder: &[u8], value: &[u8]) -> Vec<u8> {
    if placeholder.is_empty() || template.len() < placeholder.len() {
        return template.to_vec();
    }
    let mut out = Vec::with_capacity(template.len() + value.len());
    let mut i = 0;
    while i + placeholder.len() <= template.len() {
        if &template[i..i + placeholder.len()] == placeholder {
            out.extend_from_slice(value);
            i += placeholder.len();
        } else {
            out.push(template[i]);
            i += 1;
        }
    }
    out.extend_from_slice(&template[i..]);
    out
}

fn sort_candidates(candidates: &mut [Candidate]) {
    candidates.sort_by(|a, b| b.enabled.cmp(&a.enabled).then_with(|| b.sort_score.cmp(&a.sort_score)).then_with(|| a.name.as_bytes().cmp(b.name.as_bytes())));
}

fn view(m: &Memory, w: &World, actor: Tag) -> GResult<Ctx> {
    Ok(Ctx { world: w.world, date: w.date, countries: w.countries, player: actor, country: crate::country(m, w, actor)? })
}

pub(super) fn known(m: &Memory, c: Country, actor: Tag) -> GResult<bool> {
    let Some(p) = c.capital(m)? else { return Ok(false) };
    Ok(p.id(m)? > 0 && crate::domain::discovered(m, p, actor)?)
}

fn header_status(m: &Memory, w: &World, country: Country, actor: Tag) -> GResult<(bool, bool, bool, [GameText; 8])> {
    let can_hre = Tag(m.u64(w.world.addr() + HRE_EMPEROR)?).index() == actor.index();
    let can_papal = match country.state_religion(m)? {
        Some(religion) => {
            let papacy = religion.papacy(m)?;
            if papacy == 0 {
                false
            } else if let Some(curia) = Curia::from_addr(PAPACY_CURIA.call(m, [papacy])?) {
                curia.controller(m)?.index() == actor.index() && curia.active(m)? != 0
            } else {
                false
            }
        }
        None => false,
    };
    let can_great_power = GREAT_POWERS_ACTIVE.target().call(m, [])? as u8 != 0
        && GREAT_POWER_ELIGIBLE.target().call(m, [actor.0 as usize])? as u8 != 0
        && m.u8(country.addr() + Country::SHIELD_GLOW)? != 0;
    let tip = |title: &CStr, reason: Option<&CStr>| -> GResult<GameText> {
        let mut out = game_string::localized(m, title.as_ptr() as usize)?;
        if let Some(why) = reason {
            let reason_bytes = game_string::localized(m, why.as_ptr() as usize)?;
            out.push(b'\n');
            out.extend(improve::format_failure(m, &reason_bytes)?);
        }
        text(out)
    };
    let tips = [
        tip(c"MACRO_IMPROVE_RELATIONS", None)?,
        tip(c"DIPLOMACYACTION_CATEGORY_alliance", None)?,
        tip(c"DIPLOMACYACTION_CATEGORY_influence", None)?,
        tip(c"DIPLOMACYACTION_CATEGORY_dynasty", None)?,
        tip(c"DIPLOMACYACTION_CATEGORY_economy", None)?,
        tip(c"DIPLOMACYACTION_CATEGORY_papacy", (!can_papal).then_some(c"YOU_ARE_NOT_PAPAL_CONTROLLER"))?,
        tip(c"DIPLOMACYACTION_CATEGORY_emperor", (!can_hre).then_some(c"YOU_NOT_HR_EMPEROR"))?,
        tip(c"DIPLOMACYACTION_CATEGORY_great_powers", (!can_great_power).then_some(c"YOU_NOT_GREAT_POWER"))?,
    ];
    Ok((can_papal, can_hre, can_great_power, tips))
}

fn offer_tooltip(m: &Memory, allowed: i32, accepting: i32, needs_answer: bool) -> GResult<GameText> {
    if allowed == 0 {
        return text(game_string::localized(m, c"DIPLO_ACTION_NO_SELECTABLE".as_ptr() as usize)?);
    }
    let key = if needs_answer { c"DIPLO_ACTION_NUM_ACCEPTING" } else { c"DIPLO_ACTION_NUM_POSSIBLE_TARGETS" };
    let tmpl = game_string::localized(m, key.as_ptr() as usize)?;
    let num = format_colored_int(accepting);
    text(replace_placeholder(&tmpl, b"$NUM$", &num))
}

fn build_candidate(m: &Memory, actor: Tag, target: Tag, c: Country, a: DiplomaticAction, token: u32, offer_name: &GameText) -> GResult<Candidate> {
    let offered = a.vslot(m, DiplomaticAction::OFFERED)?;
    let enabled = m.call(offered, &[a.addr(), 0, 0])? as u8 != 0;
    let mut help = game_string::written(m, |s| m.call(offered, &[a.addr(), s, 0]))?.1;
    let (acceptance, sort_score) = if a.needs_answer(m)? {
        let mut factors = [0usize; 3];
        let res = (|| -> GResult<(bool, i32)> {
            let accepts = m.call(a.vslot(m, DiplomaticAction::ACCEPTS)?, &[a.addr(), factors.as_mut_ptr() as usize])? as u8 != 0;
            let raw_score = if factors[0] == factors[1] {
                (m.call(a.vslot(m, FALLBACK_ACCEPTANCE)?, &[a.addr()])? as i32).clamp(0, 100)
            } else {
                SUM_FACTORS.target().call(m, [a.addr(), factors.as_ptr() as usize])? as i32
            };
            let verdict_key = if accepts { c"DIPLOMACYACTION_ACCEPT" } else { c"DIPLOMACYACTION_NOACCEPT" };
            help.push(b' ');
            help.extend(game_string::localized(m, verdict_key.as_ptr() as usize)?);
            let breakdown = game_string::written(m, |s| FORMAT_BREAKDOWN.target().call(m, [s, target.0 as usize, factors.as_ptr() as usize, 0]))?.1;
            if !breakdown.is_empty() {
                help.push(b'\n');
                help.extend(breakdown);
            }
            Ok((accepts, raw_score))
        })();
        free_factor_vector(m, factors);
        let (accepts, raw_score) = res?;
        (Some((accepts, text(format_colored_int(raw_score))?)), raw_score)
    } else {
        (None, 0)
    };
    let name = text(game_string::read(m, COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?)?)?;
    let capital = c.capital(m)?.and_then(|p| p.id(m).ok()).and_then(|id| u32::try_from(id).ok()).and_then(ProvinceId::new);
    let outgoing = enabled.then(|| foreign_actions::route(m, actor, target, a, token, offer_name)).transpose()?;
    Ok(Candidate { target, capital, name, help: text(help)?, enabled, acceptance, sort_score, outgoing })
}

pub(super) fn capture(m: &Memory, w: &World, actor: Tag, q: Query) -> GResult<ActionMenu> {
    let ctx = view(m, w, actor)?;
    let (can_papal, can_hre, can_great_power, header_tips) = header_status(m, w, ctx.country, actor)?;
    let (group, selected_action) = match q {
        Query::DiplomacyGroup(g) => (Some(g), None),
        Query::Diplomacy(g, id) => (Some(g), Some(id)),
        _ => (None, None),
    };
    let Some(group) = group else {
        let rules = if q == Query::Tab(Tab::Diplomacy) { improve::capture(m, ctx.country, actor)? } else { Box::default() };
        return Ok(ActionMenu {
            can_papal,
            can_hre,
            can_great_power,
            header_tips,
            action_type_label: GameText::empty(),
            target_list_label: GameText::empty(),
            offers: Box::default(),
            candidates: Box::default(),
            rules,
        });
    };

    let mut targets = Vec::new();
    for target in crate::countries(m, w)? {
        if target == actor {
            continue;
        }
        let c = crate::country(m, w, target)?;
        if !known(m, c, actor)? {
            continue;
        }
        let Some(rel) = ctx.country.relations().get(m, target.index() as usize, 32768)? else { continue };
        targets.push((target, c, rel.addr()));
    }

    let mut offers = Vec::new();
    let mut candidates = Vec::new();
    let mut target_list_label = GameText::empty();
    let mut bytes = 0usize;

    for spec in tab_specs(m, group)? {
        let mut meta: Option<(ActionId, GameText, bool)> = None;
        let mut allowed_count = 0i32;
        let mut accepting_count = 0i32;
        for &(target, c, rel_addr) in &targets {
            let visible = ACTION_VISIBLE
                .target()
                .call(m, [ctx.country.addr(), spec.token as usize, target.0 as usize, rel_addr, usize::from(spec.offer), spec.script_ptr])?
                as u8
                != 0;
            if !visible {
                continue;
            }
            let (id, title, needs_answer) = match &meta {
                Some(m) => (m.0, &m.1, m.2),
                None => {
                    let loaded = prototype_meta(m, actor, spec)?;
                    let inserted = meta.insert(loaded);
                    (inserted.0, &inserted.1, inserted.2)
                }
            };
            let Some(owned) = OwnedAction::new(
                m,
                MAKE_ACTION.target().call(m, [ctx.country.addr(), spec.token as usize, target.0 as usize, usize::from(spec.offer), spec.script_ptr])?,
            ) else {
                continue;
            };
            let a = owned.action;
            if m.call(a.vslot(m, DiplomaticAction::OFFERED)?, &[a.addr(), 0, 1])? as u8 != 0 {
                allowed_count += 1;
                if !needs_answer || m.call(a.vslot(m, DiplomaticAction::ACCEPTS)?, &[a.addr(), 0])? as u8 != 0 {
                    accepting_count += 1;
                }
            }
            if selected_action == Some(id) {
                let cand = build_candidate(m, actor, target, c, a, spec.token, title)?;
                bytes += cand.name.byte_len()
                    + cand.help.byte_len()
                    + cand.acceptance.as_ref().map_or(0, |(_, l)| l.byte_len())
                    + cand.outgoing.as_ref().map_or(0, eu4_harmony_core_domain::foreign::Outgoing::variable_bytes)
                    + size_of::<Candidate>();
                if bytes > 4 * 1024 * 1024 || candidates.len() >= 4096 {
                    return Err("diplomatic candidates exceed capacity".to_string().into());
                }
                candidates.push(cand);
            }
        }
        if let Some((id, name, needs_answer)) = meta {
            if selected_action == Some(id) {
                target_list_label = name.clone();
            }
            let accepting_label = text(format_accepting_count(allowed_count, accepting_count))?;
            let tooltip = offer_tooltip(m, allowed_count, accepting_count, needs_answer)?;
            offers.push(Offer { id, name, accepting_label, tooltip });
        }
    }

    sort_candidates(&mut candidates);
    let cat_cstr = CString::new(group.category_key()).map_err(|e| e.to_string())?;
    let cat_name = game_string::localized(m, cat_cstr.as_ptr() as usize)?;
    let action_type_label = if offers.is_empty() {
        let tmpl = game_string::localized(m, c"MACRO_NO_VALID_DIPLO_ACTIONS".as_ptr() as usize)?;
        text(replace_placeholder(&tmpl, b"$CATEGORY$", &cat_name))?
    } else {
        text(cat_name)?
    };

    Ok(ActionMenu {
        can_papal,
        can_hre,
        can_great_power,
        header_tips,
        action_type_label,
        target_list_label,
        offers: offers.into_boxed_slice(),
        candidates: candidates.into_boxed_slice(),
        rules: Box::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_diplomacy_tabs_counts_and_candidate_sort_match_vanilla() {
        assert_eq!(builtin_specs(DiplomacyGroup::Alliance, false).len(), 15);
        assert_eq!(builtin_specs(DiplomacyGroup::Influence, false).len(), 16);
        assert_eq!(builtin_specs(DiplomacyGroup::Dynasty, false).len(), 5);
        assert_eq!(builtin_specs(DiplomacyGroup::Economy, false).len(), 11);
        assert_eq!(builtin_specs(DiplomacyGroup::Economy, true).len(), 13);
        assert_eq!(builtin_specs(DiplomacyGroup::Papacy, false).len(), 4);
        assert_eq!(builtin_specs(DiplomacyGroup::Emperor, false).len(), 9);
        assert_eq!(builtin_specs(DiplomacyGroup::GreatPowers, false).len(), 2);

        assert_eq!(format_accepting_count(0, 0), b"\xa7g0\xa7!");
        assert_eq!(format_accepting_count(4, 0), b"\xa3no ");
        assert_eq!(format_accepting_count(4, 3), b"\xa7G3\xa7!");
        assert_eq!(format_colored_int(0), b"\xa7Y0\xa7!");
        assert_eq!(format_colored_int(12), b"\xa7G12\xa7!");
        assert_eq!(format_colored_int(-7), b"\xa7R-7\xa7!");
        assert_eq!(replace_placeholder(b"No valid $CATEGORY$ actions", b"$CATEGORY$", b"Alliance"), b"No valid Alliance actions");

        let cand = |b: &[u8; 3], name: &str, enabled, sort_score| Candidate {
            target: Tag((1u64 << 56) | (1u64 << 32) | u64::from(b[0]) | (u64::from(b[1]) << 8) | (u64::from(b[2]) << 16)),
            capital: None,
            name: text(name).unwrap(),
            help: GameText::empty(),
            enabled,
            acceptance: None,
            sort_score,
            outgoing: None,
        };
        let mut list = vec![
            cand(b"SWE", "Sweden", false, 50),
            cand(b"HAB", "Austria", true, -10),
            cand(b"FRA", "France", true, 25),
            cand(b"BRA", "Brandenburg", true, 25),
        ];
        sort_candidates(&mut list);
        let names: Vec<&[u8]> = list.iter().map(|c| c.name.as_bytes()).collect();
        assert_eq!(names, vec![b"Brandenburg".as_slice(), b"France", b"Austria", b"Sweden"]);
    }
}
