//! Collect the available action types once per page. Only the selected
//! action requests acceptance factors for each known target.
use super::*;
use crate::{
    domain::foreign::{acts, diplomacy::*},
    Ctx,
};
use eu4_harmony_core_native::{
    layout::NativeObject,
    objects::{
        campaign::functions::{COUNTRY_NAME, PAPACY_CURIA},
        country::Curia,
        diplomacy::classes,
        AcceptanceFactor, DiplomaticAction, Religion, StructVec,
    },
};
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString},
};

const GROUP: usize = 0xa0;
const HRE_EMPEROR: usize = 0x15e0;
static GREAT_POWERS_ACTIVE: CheckedCall<0> = CheckedCall::direct(0x11cc850, "e8 8b cd f5 fe", "Great power mechanic active");
static GREAT_POWER_ELIGIBLE: CheckedCall<1> = CheckedCall::direct(0x11cc85d, "e8 ee 27 60 ff", "Country eligible for great power status");
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf0c3f7, "49 8b cc ff 90 a0 00 00 00", "Read the diplomatic action category").uses(&[GROUP]),
        Point::keep(0x11cc7a4, "48 8b 80 e0 15 00 00", "Holy Roman Emperor tag on diplomatic builder").uses(&[HRE_EMPEROR]),
        Point::keep(0x11cc7e1, "48 8b 86 30 0f 00 00 4c 8b b8 78 05 00 00", "Country state religion papacy").uses(&[Country::STATE_RELIGION, Religion::PAPACY]),
        Point::keep(0x11cc809, "48 8b 50 24", "Curia controller tag").uses(&[Curia::CONTROLLER]),
        Point::keep(0x11cc81e, "80 78 20 00", "Curia active flag").uses(&[Curia::ACTIVE]),
        GREAT_POWERS_ACTIVE.point(),
        GREAT_POWER_ELIGIBLE.point(),
        Point::keep(0x11cc866, "0f b6 86 8f 28 00 00", "Country great power flag").uses(&[Country::SHIELD_GLOW]),
    ]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId {
    token: u32,
    offer: bool,
    script: u64,
}
macro_rules! immediate {
    ($d:tt; custom {$($custom:tt)*} detailed {$($details:tt)*} simple {$( $simple:ident $token:literal $offer:literal $name:literal $at:literal $key:literal; )*}) => {
        fn immediate(id:ActionId)->bool{
            id.token==acts::SCRIPTED || id.token==EXCHANGE || id.token!=0x3028 && matches!((id.token,u8::from(id.offer)),(0x293d,1) $(| ($token,$offer))*)
        }
    };
}
crate::foreign_actions!(immediate,$);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: ActionId,
    pub group: GameText,
    pub category: GameText,
    pub name: GameText,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub target: Tag,
    pub name: GameText,
    pub help: GameText,
    pub score: Option<i32>,
    pub open: bool,
    pub order: Option<Command>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionMenu {
    pub can_papal: bool,
    pub can_hre: bool,
    pub can_great_power: bool,
    pub header_tips: [GameText; 8],
    pub offers: Box<[Offer]>,
    pub candidates: Box<[Candidate]>,
    pub rules: Box<[ImproveRule]>,
}
impl ActionMenu {
    pub(super) fn variable_bytes(&self) -> usize {
        self.header_tips.iter().map(GameText::byte_len).sum::<usize>()
            + size_of_val(&*self.offers)
            + size_of_val(&*self.rules)
            + self.rules.iter().map(ImproveRule::bytes).sum::<usize>()
            + self.offers.iter().map(|o| o.name.byte_len() + o.group.byte_len() + o.category.byte_len()).sum::<usize>()
            + size_of_val(&*self.candidates)
            + self.candidates.iter().map(|c| c.name.byte_len() + c.help.byte_len() + c.order.as_ref().map_or(0, Command::bytes)).sum::<usize>()
    }
}
fn view(m: &Memory, w: &World, actor: Tag) -> GResult<Ctx> {
    Ok(Ctx { world: w.world, date: w.date, countries: w.countries, player: actor, country: crate::country(m, w, actor)? })
}
const EXCHANGE: u32 = 0x3bd3;
fn prepare(m: &Memory, ctx: &Ctx, target: Tag, a: DiplomaticAction, id: ActionId) -> GResult<bool> {
    if id.token != EXCHANGE {
        return Ok(true);
    }
    let Some(cost) = m.i32(m.at(TRUST_STEP_FAVORS))?.checked_mul(1000) else { return Ok(false) };
    let gain = m.i32(m.at(TRUST_STEP_TRUST))?;
    let Some(relation) = crate::country(m, ctx, target)?.relations().get(m, ctx.player.index() as usize, 32768)? else { return Ok(false) };
    if cost <= 0 || gain <= 0 || relation.trust(m)? >= 100 || relation.favors(m)? < cost {
        return Ok(false);
    }
    m.write(a.addr() + 0x40, &cost.to_ne_bytes())?;
    m.write(a.addr() + 0x44, &gain.to_ne_bytes())?;
    Ok(true)
}
fn identity(m: &Memory, a: DiplomaticAction) -> GResult<ActionId> {
    use std::hash::{DefaultHasher, Hasher};
    let token = a.kind_token(m)?;
    let script = if token == acts::SCRIPTED {
        let mut hash = DefaultHasher::new();
        hash.write(key(m, a)?.as_bytes());
        hash.finish()
    } else {
        0
    };
    Ok(ActionId { token, offer: a.offer(m)?, script })
}
fn key(m: &Memory, a: DiplomaticAction) -> GResult<GameText> {
    text(game_string::written(m, |s| m.call(a.vslot(m, DiplomaticAction::NAME)?, &[a.addr(), s]))?.1)
}
fn offer(m: &Memory, a: DiplomaticAction, id: ActionId) -> GResult<Offer> {
    let group = m.call(a.vslot(m, GROUP)?, &[a.addr()])? as u32;
    let group = text(commands::type_name(m, group).unwrap_or_default())?;
    let mut bytes = key(m, a)?.as_bytes().to_vec();
    bytes.extend_from_slice(if id.token == acts::SCRIPTED { b"_title" } else { b"TITLE" });
    let title = CString::new(bytes).map_err(|e| e.to_string())?;
    let category = CString::new([b"DIPLOMACYACTION_CATEGORY_".as_slice(), group.as_bytes()].concat()).map_err(|e| e.to_string())?;
    let category = text(game_string::localized(m, category.as_ptr() as usize)?)?;
    Ok(Offer { id, group, category, name: text(game_string::localized(m, title.as_ptr() as usize)?)? })
}
fn eligible(m: &Memory, a: DiplomaticAction, mut help: Option<&mut Vec<u8>>) -> GResult<bool> {
    let mut ok = true;
    for entry in [DiplomaticAction::OFFERED, DiplomaticAction::ALLOWED] {
        let check = a.vslot(m, entry)?;
        ok &= m.call(check, &[a.addr(), 0, 0])? as u8 != 0;
        if let Some(buf) = &mut help {
            let why = game_string::written(m, |s| m.call(check, &[a.addr(), s, 0]))?.1;
            if !why.is_empty() && !buf.ends_with(&why) {
                buf.extend(why);
                buf.push(b'\n');
            }
        }
    }
    Ok(ok)
}
fn score(m: &Memory, a: DiplomaticAction, id: ActionId, help: &mut Vec<u8>) -> GResult<Option<i32>> {
    if id.token == UNLAWFUL_TERRITORY || acts::NO_ACCEPTANCE.contains(&id.token) || !a.needs_answer(m)? {
        return Ok(None);
    }
    let mut local = [0u64; 4];
    let list = StructVec::<AcceptanceFactor>::from_addr(THREAD_BREAKDOWN.call(m, [m.at(BREAKDOWN_KEY), local.as_mut_ptr() as usize])?)
        .ok_or_else(|| "missing acceptance factors".to_string())?;
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    let result = (|| -> GResult<_> {
        let method = a.vslot(m, DiplomaticAction::ACCEPTANCE)?;
        let asking = a.addr() + CALL_TO_ARMS_ASKING;
        let prior = if id.token == CALL_TO_ARMS {
            let old = m.u8(asking)?;
            m.write(asking, &[1])?;
            Some(old)
        } else {
            None
        };
        let result = m.call(method, &[a.addr(), list.addr(), 1]);
        if let Some(old) = prior {
            m.write(asking, &[old])?;
        }
        let score = result? as i32;
        help.extend(format!("{score:+}").bytes());
        for factor in list.read(m, 1000)? {
            help.push(b'\n');
            help.extend(factor.text().read(m)?);
            help.extend(format!(" {:+}", factor.value(m)?).bytes());
        }
        Ok(Some(score))
    })();
    BREAKDOWN_CLEAR.call(m, [list.addr()])?;
    result
}
pub(super) fn known(m: &Memory, c: Country, actor: Tag) -> GResult<bool> {
    let Some(p) = c.capital(m)? else { return Ok(false) };
    Ok(p.id(m)? > 0 && p.owner(m)? == c.tag(m)? && crate::domain::discovered(m, p, actor)?)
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
pub(super) fn capture(m: &Memory, w: &World, actor: Tag, q: Query) -> GResult<ActionMenu> {
    let ctx = view(m, w, actor)?;
    let (can_papal, can_hre, can_great_power, header_tips) = header_status(m, w, ctx.country, actor)?;
    let mut offers = BTreeMap::new();
    let mut candidates = Vec::new();
    let mut bytes = 0;
    for target in crate::countries(m, w)? {
        if target == actor {
            continue;
        }
        let c = crate::country(m, w, target)?;
        if !known(m, c, actor)? {
            continue;
        }
        let panel = Panel::list(m, &ctx, target)?;
        let mut selected = None;
        for &a in &panel.actions {
            let id = identity(m, a)?;
            if let std::collections::btree_map::Entry::Vacant(entry) = offers.entry(id) {
                entry.insert(offer(m, a, id)?);
            }
            if q == Query::Diplomacy(id) && selected.is_none() {
                selected = Some((a, id));
            }
        }
        if let Some((a, id)) = selected {
            let mut help = Vec::new();
            let ready = prepare(m, &ctx, target, a, id)?;
            let ok = eligible(m, a, Some(&mut help))? && ready;
            let score = score(m, a, id, &mut help)?;
            let name = text(game_string::read(m, COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?)?)?;
            let order = if ok && immediate(id) {
                Some(Command { actor, owner: actor, province: None, action: Action::Diplomatic { target, id, key: key(m, a)? } })
            } else {
                None
            };
            bytes += help.len() + name.byte_len() + size_of::<Candidate>() + order.as_ref().map_or(0, Command::bytes);
            if bytes > 4 * 1024 * 1024 || candidates.len() >= 4096 {
                return Err("diplomatic candidates exceed capacity".to_string().into());
            }
            candidates.push(Candidate { target, name, open: !immediate(id), help: text(help)?, score, order });
        }
    }
    let rules = if q == Query::Tab(Tab::Diplomacy) { improve::capture(m, ctx.country, actor)? } else { Box::default() };
    Ok(ActionMenu {
        can_papal,
        can_hre,
        can_great_power,
        header_tips,
        offers: offers.into_values().collect(),
        candidates: candidates.into_boxed_slice(),
        rules,
    })
}
pub(super) fn build<'m>(m: &'m Memory, w: &World, actor: Tag, target: Tag, id: ActionId, name: &GameText) -> GResult<Option<NativeCommand<'m>>> {
    if !immediate(id) || actor == target || !known(m, crate::country(m, w, target)?, actor)? {
        return Ok(None);
    }
    let ctx = view(m, w, actor)?;
    let panel = Panel::list(m, &ctx, target)?;
    let mut selected = None;
    for &a in &panel.actions {
        if identity(m, a)? == id && key(m, a)? == *name && selected.replace(a).is_some() {
            return Ok(None);
        }
    }
    let Some(a) = selected else { return Ok(None) };
    if !prepare(m, &ctx, target, a, id)? || !eligible(m, a, None)? {
        return Ok(None);
    }
    a.set_made(m, ctx.date)?;
    let Some(cmd) = a.make_command(m)? else { return Ok(None) };
    if !cmd.is_class(m, classes::ACTION_COMMAND)? {
        return Err("unexpected diplomacy order".to_string().into());
    }
    let written = commands::text(m, cmd.addr());
    COMMAND_DESTROY.call(m, [cmd.addr(), 1])?;
    Ok(NativeCommand::from_written(m, &written?).ok())
}

#[cfg(test)]
#[test]
fn requests_for_additional_terms_open_the_target_page() {
    let offer = |token| ActionId { token, offer: true, script: 0 };
    assert!(immediate(offer(EXCHANGE)));
    assert!(immediate(offer(0x293d)));
    assert!(!immediate(offer(0x293b)));
    assert!(!immediate(offer(UNLAWFUL_TERRITORY)));
    assert_ne!(ActionId { script: 1, ..offer(acts::SCRIPTED) }, ActionId { script: 2, ..offer(acts::SCRIPTED) });
}
