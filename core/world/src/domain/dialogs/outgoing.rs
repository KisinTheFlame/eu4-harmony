//! A confirmation names a single entry of the current diplomacy panel.
//! Actions with their own target picker need that picker's identity as well.
use super::*;
use crate::{
    domain::foreign::{
        acts,
        diplomacy::{Panel, CALL_TO_ARMS, CALL_TO_ARMS_ASKING, TRUST_STEP_FAVORS, TRUST_STEP_TRUST},
    },
    Ctx,
};
use eu4_harmony_core_native::{layout::NativeObject, objects::DiplomaticAction};

use crate::domain::CheckedCall;
const FEDERATION_LINK: usize = 0x48;
static INVITE_NAME: CheckedCall<3> = CheckedCall::direct(0xef1a02, "e8 09 37 1a ff", "write the federation name");
static FEDERATION_LABEL: CheckedCall<2> = CheckedCall::direct(0xef1866, "e8 a5 f7 83 ff", "federation name");
mod forms;
pub use forms::{Adjustment, Controls, Form, Input, Parameters, Selection};
mod claims;
mod countries;
use crate::domain::ProvinceId;
pub use countries::{Candidate, Picker};
const PROVINCE_CLAIM: u32 = 0x2af1;
const STATE_CLAIM: u32 = 0x36b6;
const GIFT: u32 = 0x2948;
const CARDINAL: u32 = 0x39c1;
const INSULT: u32 = 0x2947;
const INSULT_DB: usize = 0x242bce8;
const INSULT_LIST: usize = 0x48;
const INSULT_COUNT: usize = 0x54;
const INSULT_ID: usize = 0x10;
static ELIGIBLE: CheckedCall<3> = CheckedCall::direct(0x85a3db, "e8 b0 eb ff ff", "insult conditions");
static WORDS: CheckedCall<4> = CheckedCall::direct(0xee9b0a, "e8 f1 f8 96 ff", "insult wording");
const REBELS: u32 = 0x2dde;
const SURRENDER: u32 = 0x33c4;
static LAND_CHOICE: CheckedCall<0> = CheckedCall::direct(0xeec3b3, "e8 58 8d a8 ff", "land and favor rules for calling allies");
static SUPPORT_COST: CheckedCall<4> = CheckedCall::direct(0xeef49e, "e8 1d 81 bb ff", "cost of supporting a faction");
const EXCHANGE: u32 = 0x3bd3;
const DETAILS: usize = 0x40;
const SECOND_DETAIL: usize = 0x44;
pub(in crate::domain) const TITLE: usize = 0x58;
const DESCRIPTION: usize = 0x70;
const LAND: usize = 0x53;
const CALL_WAR: usize = 0x4c;

pub(super) fn points() -> Vec<Point> {
    let mut points = claims::points();
    points.extend(countries::points());
    points.extend(forms::points());
    points.extend([
        INVITE_NAME.point(),FEDERATION_LABEL.point(),
        Point::keep(0xef17f7,"48 8b 76 48","recipient federation").uses(&[FEDERATION_LINK]),
        ELIGIBLE.point(),WORDS.point(),
        Point::keep(0x8598ea,"48 8b 05 f7 23 bd 01","insult definitions").uses(&[INSULT_DB]),
        Point::keep(0x85a3b9,"4c 8b 71 48 48 63 41 54","insult list").uses(&[INSULT_LIST,INSULT_COUNT]),
        Point::keep(0xee9a16,"8b 40 10 89 47 40","selected insult identity").uses(&[INSULT_ID,DETAILS]),
        Point::keep(0x85a4c1,"69 45 78 fd 43 03 00 05 c3 9e 26 00 8b c8 c1 e9 10 69 c0 fd 43 03 00 05 c3 9e 26 00 c1 e8 10 25 ff 7f 00 00 c1 e0 0f 81 e1 ff 7f 00 00 03 c1 99 41 f7 fa","select an insult from the displayed date"),
        SUPPORT_COST.point(),
        LAND_CHOICE.point(),
        Point::keep(0xeebd5d, "41 8b 51 40 45 8b 41 44", "favors paid and trust gained").uses(&[DETAILS, SECOND_DETAIL]),
        Point::keep(0xedf089, "ff 50 58", "action title").uses(&[TITLE]),
        Point::keep(0xedf103, "ff 50 70", "action description").uses(&[DESCRIPTION]),
        Point::keep(0xeec543, "80 7d 53 00", "land choice on a call to arms").uses(&[LAND]),
        Point::keep(0xeec3f3, "8b 45 4c", "call to arms war choice").uses(&[CALL_WAR]),
        Point::method(eu4_harmony_core_native::objects::war_peace::SURRENDER_CLASS, DiplomaticAction::KIND, 0x5a2c30, "unconditional surrender token method"),
        Point::keep(0x5a2c30, "b8 c4 33 00 00 c3", "unconditional surrender token").uses(&[SURRENDER as usize]),
    ]);
    points
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Exchange {
    pub favors: i32,
    trust: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steps {
    cost: i32,
    gain: i32,
    limit: i32,
}
impl Steps {
    fn new(favors: i32, trust: u8, cost: i32, gain: i32) -> Option<Self> {
        let cost = cost.checked_mul(1000)?;
        if cost <= 0 || gain <= 0 {
            return None;
        }
        let room = (100 - i32::from(trust)).max(0);
        let limit = (favors.max(0) / cost).min(room / gain + i32::from(room % gain != 0));
        Some(Self { cost, gain, limit })
    }
    fn at(self, count: i32) -> Option<Exchange> {
        if !(0..=self.limit).contains(&count) {
            return None;
        }
        Some(Exchange { favors: self.cost.checked_mul(count)?, trust: self.gain.checked_mul(count)? })
    }
    pub fn change(self, current: Exchange, more: bool) -> Option<Exchange> {
        let count = current.favors / self.cost;
        self.at(if more { count.checked_add(1)? } else { count.checked_sub(1)? })
    }
    fn permits(self, choice: Exchange) -> bool {
        choice.favors > 0 && self.at(choice.favors / self.cost) == Some(choice)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Detail {
    Plain,
    Form(Input),
    Gift(i32),
    Claim(Option<ProvinceId>),
    Country(Picker, Option<u64>),
    Cardinal(bool),
    Insult(Option<u32>),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Action {
    script: Option<GameText>,
    from: u64,
    pub to: u64,
    token: u32,
    offer: bool,
    war: Option<i32>,
    pub confirmed_insult: Option<i32>,
    pub detail: Detail,
    pub land: bool,
    pub faction: Option<u64>,
    pub exchange: Option<Exchange>,
}

impl Action {
    pub fn read(m: &Memory, a: DiplomaticAction) -> eu4_harmony_core_base::Result<Self> {
        let token = a.kind_token(m)?;
        let offer = a.offer(m)?;
        let call = token == CALL_TO_ARMS;
        let script = if token == acts::SCRIPTED {
            let name = game_string::written(m, |out| m.call(a.vslot(m, DiplomaticAction::NAME)?, &[a.addr(), out]))?.1;
            Some(GameText::from_vec(name).map_err(|_| "scripted diplomatic action key too long")?)
        } else {
            None
        };
        let detail = match token {
            PROVINCE_CLAIM | STATE_CLAIM => Detail::Claim(None),
            GIFT => Detail::Gift(m.i32(a.addr() + DETAILS)?),
            CARDINAL => Detail::Cardinal(false),
            INSULT => Detail::Insult(None),
            _ => Self::detail(token, offer),
        };
        Ok(Self {
            script,
            confirmed_insult: None,
            detail,
            from: a.from(m)?.0,
            to: a.to(m)?.0,
            token,
            offer,
            war: if call { Some(m.i32(a.addr() + CALL_WAR)?) } else { None },
            faction: None,
            exchange: if token == EXCHANGE { Some(Exchange { favors: m.i32(a.addr() + DETAILS)?, trust: m.i32(a.addr() + SECOND_DETAIL)? }) } else { None },
            land: call && m.u8(a.addr() + LAND)? != 0,
        })
    }
    fn detail(token: u32, offer: bool) -> Detail {
        if let Some(form) = Form::for_action(token, offer) {
            return Detail::Form(Input::new(form));
        }
        Picker::for_token(token).map_or(Detail::Plain, |picker| Detail::Country(picker, None))
    }
    pub fn variable_bytes(&self) -> usize {
        self.script.as_ref().map_or(0, len)
    }
    pub fn federation(&self) -> Option<bool> {
        (self.token == 0x2f0f).then_some(self.offer)
    }
    pub fn sender(&self) -> Tag {
        Tag(self.from)
    }
    pub fn selects_faction(&self) -> bool {
        self.token == REBELS && self.offer
    }
    pub fn is_call(&self) -> bool {
        self.war.is_some()
    }
    fn matches(&self, other: &Self) -> bool {
        self.from == other.from
            && self.to == other.to
            && self.token == other.token
            && self.offer == other.offer
            && self.script == other.script
            && self.war == other.war
            && std::mem::discriminant(&self.detail) == std::mem::discriminant(&other.detail)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub province: ProvinceId,
    pub name: GameText,
    pub development: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Faction {
    pub id: u64,
    pub name: GameText,
    pub progress: i32,
    pub cost: i32,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub parameters: Option<Box<Parameters>>,
    pub max_gift: i32,
    pub wording: GameText,
    pub insult_id: Option<i32>,
    pub candidates: Box<[Candidate]>,
    pub claims: Box<[Claim]>,
    pub factions: Box<[Faction]>,
    pub steps: Option<Steps>,
    pub land_choice: bool,
    pub title: GameText,
    pub description: GameText,
    pub allowed: bool,
    pub score: Option<GameText>,
    pub reasons: GameText,
    pub refusal: GameText,
}

impl Verdict {
    pub(super) fn variable_bytes(&self) -> usize {
        self.parameters.as_ref().map_or(0, |p| p.bytes())
            + size_of_val(self.candidates.as_ref())
            + self.candidates.iter().map(|c| len(&c.name) + len(&c.reason)).sum::<usize>()
            + size_of_val(self.claims.as_ref())
            + self.claims.iter().map(|c| len(&c.name)).sum::<usize>()
            + size_of_val(self.factions.as_ref())
            + self.factions.iter().map(|f| len(&f.name)).sum::<usize>()
            + len(&self.wording)
            + len(&self.title)
            + len(&self.description)
            + self.score.as_ref().map_or(0, len)
            + len(&self.reasons)
            + len(&self.refusal)
    }
}

// The game draws twice from a private seed. A set with no eligible insults must
// not reach the native division by the number of available entries.
fn pick(seed: u32, count: usize) -> Option<usize> {
    let advance = |s: u32| s.wrapping_mul(214013).wrapping_add(2531011);
    let first = advance(seed);
    let second = advance(first);
    let value = ((first >> 16) & 32767) | (((second >> 16) & 32767) << 15);
    (value as usize).checked_rem(count)
}

fn insult(m: &Memory, key: &Action, seed: u32) -> GResult<Option<(i32, GameText)>> {
    let db = m.ptr(m.at(INSULT_DB))?;
    if db == 0 {
        return Ok(None);
    }
    let first = m.ptr(db + INSULT_LIST)?;
    let count = m.u32(db + INSULT_COUNT)? as usize;
    if first == 0 || count > 4096 {
        return Ok(None);
    }
    let mut list = Vec::new();
    for index in 0..count {
        let entry = m.ptr(first + 8 * index)?;
        if entry != 0 && ELIGIBLE.target().call(m, [entry, key.from as usize, key.to as usize])? as u8 != 0 {
            list.push(entry)
        }
    }
    let Some(i) = pick(seed, list.len()) else { return Ok(None) };
    let at = list[i];
    let words = game_string::written(m, |out| WORDS.target().call(m, [at, out, key.from as usize, key.to as usize]))?.1;
    Ok(Some((m.i32(at + INSULT_ID)?, text(words)?)))
}

fn resolve(m: &Memory, ctx: &World, key: &Action, post: bool, name: Option<&GameText>) -> GResult<(Verdict, Option<String>)> {
    let mut result = Verdict::default();
    if ctx.player.acting() != Some(key.sender()) || key.from == key.to {
        return Ok((result, None));
    }
    let world = ctx;
    let actor = key.sender();
    let ctx = Ctx { world: ctx.world, date: ctx.date, player: actor, country: crate::country(m, ctx, actor)?, countries: ctx.countries };
    let target = Tag(key.to);
    let recipient = crate::country(m, &ctx, target)?;
    struct LocalSurrender<'a>(&'a Memory, usize);
    impl Drop for LocalSurrender<'_> {
        fn drop(&mut self) {
            if let Some(action) = DiplomaticAction::from_addr(self.1) {
                let _ = action.destroy(self.0, 0);
            }
        }
    }
    let mut surrender_storage;
    let _local_surrender;
    let panel;
    let a = if key.token == SURRENDER && key.offer {
        surrender_storage = Box::new([
            m.at(eu4_harmony_core_native::objects::war_peace::SURRENDER_CLASS) as u64,
            u64::from(DiplomaticAction::TYPE_ACTION),
            actor.0,
            actor.0,
            key.to,
            u64::from(ctx.date as u32) * 0x1_0000_0001,
            u64::from(u32::MAX),
            1,
        ]);
        let addr = surrender_storage.as_mut_ptr() as usize;
        _local_surrender = LocalSurrender(m, addr);
        DiplomaticAction::from_addr(addr).unwrap()
    } else {
        panel = Panel::list(m, &ctx, target)?;
        let mut selected = None;
        for &a in &panel.actions {
            if a.kind_token(m)? == key.token && key.matches(&Action::read(m, a)?) && selected.replace(a).is_some() {
                return Ok((result, None));
            }
        }
        let Some(a) = selected else { return Ok((result, None)) };
        a
    };
    match key.federation() {
        Some(false) if !post => {
            let native = recipient.native(m)?;
            if native != 0 {
                let federation = m.ptr(native + FEDERATION_LINK)?;
                if federation != 0 {
                    result.wording = text(game_string::written(m, |out| FEDERATION_LABEL.target().call(m, [federation, out]))?.1)?;
                }
            }
        }
        Some(true) if post => {
            let Some(name) = name else { return Ok((result, None)) };
            let bytes = name.as_bytes();
            if bytes.len() > 256 || bytes.contains(&0) {
                return Ok((result, None));
            }
            INVITE_NAME.target().call(m, [a.addr() + DETAILS, bytes.as_ptr() as usize, bytes.len()])?;
        }
        _ => {}
    }
    if key.is_call() {
        result.land_choice = LAND_CHOICE.target().call(m, [])? as u8 != 0;
        if key.land && !result.land_choice {
            return Ok((result, None));
        }
        m.write(a.addr() + LAND, &[u8::from(key.land)])?;
    }
    let mut valid = true;
    match key.detail {
        Detail::Form(input) if Form::for_action(key.token, key.offer) == Some(input.form) => {
            result.title = text(game_string::written(m, |out| m.call(a.vslot(m, TITLE)?, &[a.addr(), out]))?.1)?;
            let mut p = forms::prepare(m, &ctx, recipient, a, input, post)?;
            let ready = p.ready;
            if !ready {
                result.description = std::mem::take(&mut p.description);
            }
            result.parameters = Some(Box::new(p));
            if !ready {
                return Ok((result, None));
            }
        }
        Detail::Country(picker, pick) if Picker::for_token(key.token) == Some(picker) => {
            result.candidates = countries::choices(m, world, recipient, key, picker)?;
            let Some(country) = pick.filter(|id| result.candidates.iter().any(|row| row.tag.0 == *id && row.enabled)) else {
                if !post {
                    result.title = text(game_string::written(m, |out| m.call(a.vslot(m, TITLE)?, &[a.addr(), out]))?.1)?;
                }
                return Ok((result, None));
            };
            m.write(a.addr() + DETAILS, &country.to_le_bytes())?;
        }
        Detail::Plain if Picker::for_token(key.token).is_none() && !matches!(key.token, PROVINCE_CLAIM | STATE_CLAIM) => {}
        Detail::Claim(pick) if matches!(key.token, PROVINCE_CLAIM | STATE_CLAIM) => {
            result.claims = claims::choices(m, &ctx, recipient, key)?;
            let Some(province) = pick.filter(|id| result.claims.iter().any(|row| row.province == *id)) else {
                if !post {
                    result.title = text(game_string::written(m, |out| m.call(a.vslot(m, TITLE)?, &[a.addr(), out]))?.1)?;
                }
                return Ok((result, None));
            };
            let map = crate::province_array(m, ctx.world)?;
            let Some(p) = map.get(province.get() as usize) else { return Ok((result, None)) };
            m.write(a.addr() + DETAILS, &p.addr().to_le_bytes())?;
        }
        Detail::Gift(amount) if key.token == GIFT => {
            result.max_gift = ctx.country.treasury(m)?.max(0) / 25000 * 25000;
            valid = amount > 0 && amount <= result.max_gift && amount % 25000 == 0;
            m.write(a.addr() + DETAILS, &amount.to_le_bytes())?;
        }
        Detail::Cardinal(pay) if key.token == CARDINAL => m.write(a.addr() + DETAILS, &[u8::from(pay)])?,
        Detail::Insult(seed) if key.token == INSULT => {
            if let Some(seed) = seed {
                if let Some((id, words)) = insult(m, key, seed)? {
                    if post && key.confirmed_insult != Some(id) {
                        return Ok((result, None));
                    }
                    result.insult_id = Some(id);
                    result.wording = words;
                } else {
                    valid = false
                }
            }
            m.write(a.addr() + DETAILS, &result.insult_id.unwrap_or(-1).to_le_bytes())?;
        }
        _ => return Ok((result, None)),
    }
    if key.selects_faction() {
        let mut choices = Vec::new();
        let mut selected = None;
        for faction in recipient.rebel_factions().read(m, 1024)? {
            let id = faction.id(m)?;
            if post && Some(id) != key.faction {
                continue;
            }
            let mut cost = 0i32;
            SUPPORT_COST.target().call(m, [faction.addr(), (&mut cost as *mut i32) as usize, actor.0 as usize, 0])?;
            if !post {
                choices.push(Faction { id, name: text(faction.name().read(m)?)?, progress: faction.progress(m)?, cost });
            }
            if Some(id) == key.faction {
                selected = Some((faction, cost));
            }
        }
        result.factions = choices.into_boxed_slice();
        let Some((faction, cost)) = selected else { return Ok((result, None)) };
        valid = cost >= 0 && ctx.country.treasury(m)? >= cost;
        m.write(a.addr() + DETAILS, &faction.addr().to_le_bytes())?;
    }
    if let Some(choice) = key.exchange {
        let Some(record) = recipient.relations().get(m, actor.index() as usize, 32768)? else { return Ok((result, None)) };
        result.steps = Steps::new(record.favors(m)?, record.trust(m)?, m.i32(m.at(TRUST_STEP_FAVORS))?, m.i32(m.at(TRUST_STEP_TRUST))?);
        valid = result.steps.is_some_and(|s| s.permits(choice));
        if post && !valid {
            return Ok((result, None));
        }
        m.write(a.addr() + DETAILS, &choice.favors.to_le_bytes())?;
        m.write(a.addr() + SECOND_DETAIL, &choice.trust.to_le_bytes())?;
    }
    if !post {
        let label = |method_offset| text(game_string::written(m, |out| m.call(a.vslot(m, method_offset)?, &[a.addr(), out]))?.1);
        result.title = label(TITLE)?;
        result.description = match result.parameters.as_mut() {
            Some(p) if !p.description.is_empty() => std::mem::take(&mut p.description),
            _ => label(DESCRIPTION)?,
        };
    }
    if !valid {
        return Ok((result, None));
    }
    for method_offset in [DiplomaticAction::OFFERED, DiplomaticAction::ALLOWED] {
        let check = a.vslot(m, method_offset)?;
        if m.call(check, &[a.addr(), 0, 0])? as u8 == 0 {
            result.refusal = text(game_string::written(m, |s| m.call(check, &[a.addr(), s, 0]))?.1)?;
            return Ok((result, None));
        }
    }
    result.allowed = true;
    if post {
        a.set_made(m, ctx.date)?;
        return Ok((result, Some(offers::written(m, a, None)?)));
    }
    if a.needs_answer(m)? && (result.parameters.is_some() || !acts::NO_ACCEPTANCE.contains(&key.token)) {
        if key.is_call() {
            m.write(a.addr() + CALL_TO_ARMS_ASKING, &[1])?;
        }
        let (score, reasons) = peace::factors(m, a)?;
        result.score = Some(forms::number(m, score)?);
        result.reasons = reasons;
    }
    Ok((result, None))
}

pub(super) fn evaluate(m: &Memory, ctx: &World, key: &Action) -> GResult<Snapshot> {
    resolve(m, ctx, key, false, None).map(|(verdict, _)| Snapshot::Action(verdict))
}
pub(super) fn send<'m>(m: &'m Memory, ctx: &World, key: &Action, name: Option<&GameText>) -> Option<NativeCommand<'m>> {
    NativeCommand::from_written(m, &resolve(m, ctx, key, true, name).ok()?.1?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scripted_keys_and_directions_must_match_at_confirmation() {
        let key = Action {
            from: 1,
            to: 2,
            token: acts::SCRIPTED,
            offer: true,
            script: Some(text(b"common_prefix_a".to_vec()).unwrap()),
            war: None,
            land: false,
            detail: Detail::Plain,
            confirmed_insult: None,
            faction: None,
            exchange: None,
        };
        let other = Action { script: Some(text(b"common_prefix_b".to_vec()).unwrap()), ..key.clone() };
        assert!(key.matches(&key));
        assert!(!key.matches(&other));
        assert!(!key.matches(&Action { offer: false, ..key.clone() }));
        assert_ne!(Query::Action(key.clone()), Query::Action(other.clone()));
        assert_ne!(Command::Confirm(Box::new((key.clone(), None))), Command::Confirm(Box::new((other, None))));
        assert_eq!(Query::Action(key).variable_bytes(), 15);
    }
    #[test]
    fn a_date_selects_only_an_available_insult() {
        assert_eq!(pick(10, 0), None);
        assert_eq!(pick(u32::MAX, 1), Some(0));
        assert_eq!(pick(1, 100), Some(((18467usize << 15) | 41) % 100));
    }
    #[test]
    fn verdict_counts_each_faction_and_its_name() {
        let name = GameText::from_bytes("Nobles").unwrap();
        let row = Faction { id: 5, name: name.clone(), progress: 0, cost: 500 };
        let verdict = Verdict { title: name, factions: Box::new([row]), ..Verdict::default() };
        assert_eq!(Snapshot::Action(verdict).variable_bytes(), size_of::<Faction>() + 12);
    }
    #[test]
    fn exchange_checks_the_displayed_step_and_the_new_balance() {
        let steps = Steps::new(30000, 94, 10, 5).unwrap();
        let first = steps.at(1).unwrap();
        let second = steps.change(first, true).unwrap();
        assert_eq!(steps.change(second, false), Some(first));
        assert_eq!(steps.change(second, true), None);
        assert!(steps.permits(second));
        assert!(!steps.permits(Exchange { trust: 4, ..first }));
        assert!(!Steps::new(10000, 94, 10, 5).unwrap().permits(second));
        assert!(Steps::new(10000, 94, 0, 5).is_none());
    }
    #[test]
    fn land_choice_is_part_of_the_request_but_cannot_retarget_a_war() {
        let key = Action {
            script: None,
            confirmed_insult: None,
            detail: Detail::Plain,
            from: 1,
            to: 2,
            token: CALL_TO_ARMS,
            offer: true,
            war: Some(7),
            exchange: None,
            faction: None,
            land: false,
        };
        let land = Action { land: true, ..key.clone() };
        assert_ne!(key, land);
        assert!(key.matches(&land));
        assert!(!key.matches(&Action { detail: Detail::Gift(25000), ..key.clone() }));
        assert!(!key.matches(&Action { war: Some(8), ..land.clone() }));
        assert!(!key.matches(&Action { to: 3, ..land.clone() }));
    }
}
