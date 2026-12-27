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
pub(crate) use forms::{PORT_ZONE, SIGHT, SIGHT_END};
mod claims;
mod countries;
mod intervention;
use crate::domain::ProvinceId;
pub use countries::{Candidate, Picker};
pub use intervention::{Intervention, Participant};
const PROVINCE_CLAIM: u32 = 0x2af1;
const STATE_CLAIM: u32 = 0x36b6;
const GIFT: u32 = 0x2948;
const CARDINAL: u32 = 0x39c1;
const INSULT: u32 = 0x2947;
const INSULT_DB: usize = 0x242bce8;
const INSULT_LIST: usize = 0x48;
const INSULT_COUNT: usize = 0x54;
const INSULT_ID: usize = 0x10;
use crate::commands::movement::HUNT_SETTING as SCORNFUL;
const ENEMIES: usize = 0x2218;
const ENEMIES_END: usize = 0x2220;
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
const VALID: usize = 0x80;
const LAND: usize = 0x53;
const CALL_WAR: usize = 0x4c;

pub(super) fn points() -> Vec<Point> {
    let mut points = claims::points();
    points.extend(countries::points());
    points.extend(intervention::points());
    points.extend(forms::points());
    points.extend([
        INVITE_NAME.point(),FEDERATION_LABEL.point(),
        Point::keep(0xef17f7,"48 8b 76 48","recipient federation").uses(&[FEDERATION_LINK]),
        ELIGIBLE.point(),WORDS.point(),
        Point::keep(0xee94b0,"80 3d e1 6a 45 01 00","scornful insult setting").uses(&[SCORNFUL]),
        Point::keep(0xee9ded,"4c 8b b2 18 22 00 00 48 8b 82 20 22 00 00","enemies of the insult recipient").uses(&[ENEMIES, ENEMIES_END]),
        Point::method(0x1c7f6b0, VALID, 0x538700, "validate the displayed scornful insult"),
        Point::keep(0xee9928, "e8 d3 ed 64 ff", "check the scornful insult before enabling agreement").uses(&[0x538700]),
        Point::keep(0xf177b3, "ff 90 80 00 00 00", "validate intervention for the chosen opponent").uses(&[VALID]),
        Point::keep(0xeed3f4, "ff 90 80 00 00 00", "validate enforced peace for the chosen opponent").uses(&[VALID]),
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
    Insult(Option<InsultPick>),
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
    pub intervention: Option<Box<Intervention>>,
    pub scornful: Option<Box<Scornful>>,
    pub parameters: Option<Box<Parameters>>,
    pub max_gift: i32,
    pub wording: GameText,
    pub insult_id: Option<i32>,
    pub candidates: Box<[Candidate]>,
    pub claims: Box<[Claim]>,
    pub factions: Box<[Faction]>,
    pub steps: Option<Steps>,
    pub land_choice: bool,
    pub sender_name: GameText,
    pub recipient_name: GameText,
    pub title: GameText,
    pub description: GameText,
    pub allowed: bool,
    pub score: Option<GameText>,
    pub reasons: GameText,
    pub bar_frame: i32,
    pub show_threshold: bool,
    pub refusal: GameText,
}

impl Verdict {
    pub(super) fn variable_bytes(&self) -> usize {
        self.parameters.as_ref().map_or(0, |p| p.bytes())
            + self.intervention.as_ref().map_or(0, |w| w.bytes())
            + self.scornful.as_ref().map_or(0, |s| {
                size_of::<Scornful>()
                    + len(&s.description)
                    + len(&s.toggle_tip)
                    + len(&s.random_tip)
                    + len(&s.back_tip)
                    + len(&s.back_empty_tip)
                    + size_of_val(s.enemies.as_ref())
                    + s.enemies.iter().map(|e| len(&e.name)).sum::<usize>()
            })
            + size_of_val(self.candidates.as_ref())
            + self.candidates.iter().map(|c| len(&c.name) + len(&c.reason)).sum::<usize>()
            + size_of_val(self.claims.as_ref())
            + self.claims.iter().map(|c| len(&c.name)).sum::<usize>()
            + size_of_val(self.factions.as_ref())
            + self.factions.iter().map(|f| len(&f.name)).sum::<usize>()
            + len(&self.sender_name)
            + len(&self.recipient_name)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InsultPick {
    first: u32,
    seed: u32,
}

impl InsultPick {
    pub fn new(today: u32) -> Self {
        Self { first: today, seed: today }
    }

    // The date stays fixed while the window is open. Skip repeated draws
    // in either direction, bounding the search even for a mod with one insult.
    pub fn change(self, forward: bool, count: usize) -> Self {
        if count < 2 {
            return self;
        }
        let mut seed = self.seed;
        for _ in 0..4096 {
            let Some(next) = (if forward { seed.checked_add(1) } else { seed.checked_sub(1) }).filter(|&n| n >= self.first) else { break };
            seed = next;
            if pick(seed, count) != pick(self.seed, count) {
                return Self { seed, ..self };
            }
        }
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScornfulEnemy {
    pub tag: Tag,
    pub name: GameText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scornful {
    pub count: usize,
    pub description: GameText,
    pub toggle_tip: GameText,
    pub random_tip: GameText,
    pub back_tip: GameText,
    pub back_empty_tip: GameText,
    pub enemies: Box<[ScornfulEnemy]>,
}

fn enemy_tags(m: &Memory, recipient: Country, sender: Tag) -> GResult<Vec<Tag>> {
    let start = m.ptr(recipient.addr() + ENEMIES)?;
    let count = eu4_harmony_core_native::containers::span(start, m.ptr(recipient.addr() + ENEMIES_END)?, 8, 4096)?;
    let mut seen = std::collections::BTreeSet::from([sender.index()]);
    let mut enemies = Vec::new();
    for i in 0..count {
        let tag = Tag(m.u64(start + i * 8)?);
        if tag.normal() && seen.insert(tag.index()) {
            enemies.push(tag);
        }
    }
    Ok(enemies)
}

fn enemies(m: &Memory, world: &World, recipient: Country, sender: Tag) -> GResult<Box<[ScornfulEnemy]>> {
    enemy_tags(m, recipient, sender)?
        .into_iter()
        .map(|tag| Ok(ScornfulEnemy { tag, name: country_name(m, world, tag)? }))
        .collect::<GResult<Vec<_>>>()
        .map(Vec::into_boxed_slice)
}

fn insult(m: &Memory, key: &Action, seed: u32, scorn: &mut Scornful) -> GResult<Option<(i32, GameText)>> {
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
    scorn.count = list.len();
    let Some(i) = pick(seed, list.len()) else { return Ok(None) };
    let at = list[i];
    let words = game_string::written(m, |out| WORDS.target().call(m, [at, out, key.from as usize, key.to as usize]))?.1;
    Ok(Some((m.i32(at + INSULT_ID)?, text([b"\xa7Y".as_slice(), &words, b"\xa7!"].concat())?)))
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
    if !post {
        result.sender_name = country_name(m, world, actor)?;
        result.recipient_name = country_name(m, world, target)?;
    }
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
            result.candidates = countries::choices(m, world, recipient, key, picker, a)?;
            if let Some(country) = pick.filter(|id| result.candidates.iter().any(|row| row.tag.0 == *id && (row.enabled || picker == Picker::Intervene))) {
                m.write(a.addr() + DETAILS, &country.to_le_bytes())?;
                if picker == Picker::Intervene && !post {
                    result.intervention = Some(Box::new(intervention::capture(m, world, target, Tag(country))?));
                }
            } else {
                if post {
                    return Ok((result, None));
                }
                // When no war is selected (+0x288 is "---"), 0xf186b0 finds no active
                // war record in the recipient's relation table and returns empty tooltip
                // strings at 0xf19760 before reaching the AgreeButton branch, leaving
                // 0x14155f4 to append only the keyboard shortcut.
                valid = false;
            }
        }
        Detail::Plain if Picker::for_token(key.token).is_none() && !matches!(key.token, PROVINCE_CLAIM | STATE_CLAIM) => {}
        Detail::Claim(pick) if matches!(key.token, PROVINCE_CLAIM | STATE_CLAIM) => {
            result.claims = claims::choices(m, &ctx, recipient, key)?;
            if let Some(province) = pick.filter(|id| result.claims.iter().any(|row| row.province == *id)) {
                let map = crate::province_array(m, ctx.world)?;
                let Some(p) = map.get(province.get() as usize) else { return Ok((result, None)) };
                m.write(a.addr() + DETAILS, &p.addr().to_le_bytes())?;
            } else {
                if post {
                    return Ok((result, None));
                }
                valid = false;
            }
        }
        Detail::Gift(amount) if key.token == GIFT => {
            result.max_gift = ctx.country.treasury(m)?.max(0) / 25000 * 25000;
            valid = amount > 0 && amount <= result.max_gift && amount % 25000 == 0;
            m.write(a.addr() + DETAILS, &amount.to_le_bytes())?;
        }
        Detail::Cardinal(pay) if key.token == CARDINAL => m.write(a.addr() + DETAILS, &[u8::from(pay)])?,
        Detail::Insult(seed) if key.token == INSULT => {
            if crate::commands::movement::SETTING.call(m, [m.at(SCORNFUL)])? as u8 != 0 {
                let mut scorn = Box::<Scornful>::default();
                if !post {
                    scorn.toggle_tip = text(game_string::localized(m, c"SCORNFUL_INSULT".as_ptr() as usize)?)?;
                    scorn.random_tip = text(game_string::localized(m, c"RANDOM_SCORNFUL_INSULT".as_ptr() as usize)?)?;
                    scorn.back_tip = text(game_string::localized(m, c"PREVIOUS_SCORNFUL_INSULT".as_ptr() as usize)?)?;
                    scorn.back_empty_tip = text(game_string::localized(m, c"PREVIOUS_SCORNFUL_INSULT_NO_INSULTS".as_ptr() as usize)?)?;
                }
                result.scornful = Some(scorn);
            }
            if let Some(seed) = seed {
                let Some(scorn) = result.scornful.as_mut() else { return Ok((result, None)) };
                if let Some((id, words)) = insult(m, key, seed.seed, scorn)? {
                    if post && key.confirmed_insult != Some(id) {
                        return Ok((result, None));
                    }
                    result.insult_id = Some(id);
                    result.wording = words;
                    if !post {
                        let name = country_name(m, world, target)?;
                        scorn.description =
                            text(game_string::localized_with(m, c"SCORNFUL_ENEMIES_DESC".as_ptr() as usize, &[(c"COUNTRY", name.as_bytes())])?)?;
                        scorn.enemies = enemies(m, world, recipient, actor)?;
                    }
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
    if valid {
        let needs_choice_check = matches!(key.detail, Detail::Country(Picker::Intervene | Picker::Enforce, _) | Detail::Insult(Some(_)));
        let mut allowed = true;
        for method_offset in needs_choice_check.then_some(VALID).into_iter().chain([DiplomaticAction::OFFERED, DiplomaticAction::ALLOWED]) {
            let check = a.vslot(m, method_offset)?;
            if m.call(check, &[a.addr(), 0, 0])? as u8 == 0 {
                result.refusal = text(game_string::written(m, |s| m.call(check, &[a.addr(), s, 0]))?.1)?;
                allowed = false;
                break;
            }
        }
        result.allowed = allowed;
        if post {
            if allowed {
                a.set_made(m, ctx.date)?;
                return Ok((result, Some(offers::written(m, a, None)?)));
            }
            return Ok((result, None));
        }
    } else if post {
        return Ok((result, None));
    }
    if !post && a.needs_answer(m)? && (result.parameters.is_some() || Picker::for_token(key.token).is_some() || !acts::NO_ACCEPTANCE.contains(&key.token)) {
        if key.is_call() {
            m.write(a.addr() + CALL_TO_ARMS_ASKING, &[1])?;
        }
        let acceptance = peace::factors(m, a)?;
        result.score = Some(acceptance.label);
        result.reasons = acceptance.reasons;
        result.bar_frame = acceptance.bar_frame;
        result.show_threshold = acceptance.show_threshold;
    }
    Ok((result, None))
}

pub(super) fn evaluate(m: &Memory, ctx: &World, key: &Action) -> GResult<Snapshot> {
    resolve(m, ctx, key, false, None).map(|(verdict, _)| Snapshot::Action(Box::new(verdict)))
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
    fn scornful_draws_skip_repeats_and_stop_at_the_opening_date() {
        let first = InsultPick::new(42);
        assert_eq!(first.change(false, 4), first);
        assert_eq!(first.change(true, 0), first);
        assert_eq!(first.change(true, 1), first);
        for count in 2..=20 {
            let next = first.change(true, count);
            assert_ne!(pick(next.seed, count), pick(first.seed, count));
            let back = next.change(false, count);
            assert_eq!(pick(back.seed, count), pick(first.seed, count));
            assert_eq!(back.change(false, count), back);
            assert_eq!(back.change(true, count), next);
        }
    }

    #[test]
    fn scornful_enemies_preserve_order_and_exclude_the_sender_by_index() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let image = Image::new();
        let tag = |idx: u64| Tag((1 << 56) | (idx << 32) | 0x414141);
        let sender = tag(2);
        let other = tag(3);
        let last = tag(1);
        let object = Object::new(ENEMIES + 24).vector(ENEMIES, &[other.0, sender.0 ^ 1, Tag::NONE.0, other.0, last.0]);
        let tags = enemy_tags(image.memory(), Country::from_addr(object.at()).unwrap(), sender).unwrap();
        assert_eq!(tags, vec![other, last]);
        let entries = Box::new([
            ScornfulEnemy { tag: other, name: GameText::from_bytes("Ottomans").unwrap() },
            ScornfulEnemy { tag: last, name: GameText::from_bytes("Austria").unwrap() },
        ]);
        let scornful = Scornful {
            count: 5,
            description: GameText::from_bytes("ABC").unwrap(),
            toggle_tip: GameText::from_bytes("T").unwrap(),
            random_tip: GameText::from_bytes("RR").unwrap(),
            back_tip: GameText::from_bytes("BBB").unwrap(),
            back_empty_tip: GameText::from_bytes("EEEE").unwrap(),
            enemies: entries,
        };
        let v = Verdict { scornful: Some(Box::new(scornful)), ..Verdict::default() };
        assert_eq!(v.variable_bytes(), size_of::<Scornful>() + size_of::<ScornfulEnemy>() * 2 + 3 + 1 + 2 + 3 + 4 + 8 + 7);
    }
    #[test]
    fn verdict_counts_each_faction_and_its_name() {
        let name = GameText::from_bytes("Nobles").unwrap();
        let row = Faction { id: 5, name: name.clone(), progress: 0, cost: 500 };
        let verdict = Verdict { title: name, factions: Box::new([row]), ..Verdict::default() };
        assert_eq!(Snapshot::Action(Box::new(verdict)).variable_bytes(), size_of::<Verdict>() + size_of::<Faction>() + 12);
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
