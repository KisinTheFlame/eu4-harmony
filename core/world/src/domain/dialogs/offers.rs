use super::*;
use crate::commands;
use eu4_harmony_core_native::{
    layout::NativeObject,
    objects::{diplomacy::classes, list, DiplomacyDialog, DiplomaticAction},
};
use eu4_harmony_remote::Date;

use crate::domain::CheckedCall;
const ALLIANCE: usize = 0x80;
const OFFER_MARRIAGES: usize = 0x170;
const WAR: usize = 0x50;
const ACTION_VALID: usize = 0x80;
const SUBJECT_ID: usize = 0x50;
const TREATY: usize = 0x48;
static BLOCKED: CheckedCall<1> = CheckedCall::direct(0x10693be, "e8 4d a7 30 ff", "recipient restriction");
static FORCED: CheckedCall<1> = CheckedCall::direct(0x106f715, "e8 06 49 91 ff", "forced peace at minimum stability");
const INCOMING: usize = 0x18d8;
const LIMIT: usize = 1024;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10781cf, "49 8b 80 10 15 00 00 0f b6 7c d0 45", "tribute offer truce flag").uses(&[0x1510, 0x45]),
        BLOCKED.point(),
        FORCED.point(),
        Point::keep(0x1067e7e, "49 8b 89 80 00 00 00 49 63 91 8c 00 00 00", "alliance records").uses(&[ALLIANCE]),
        Point::keep(0x106837e, "49 8b 89 70 01 00 00 49 63 91 7c 01 00 00", "marriage records").uses(&[OFFER_MARRIAGES]),
        Point::keep(0x1067eae, "49 8b 49 50 49 63 51 5c", "war records").uses(&[WAR]),
        Point::keep(0x106943e, "ff 90 80 00 00 00", "pending action validity").uses(&[ACTION_VALID]),
        Point::keep(0x1077125, "48 8d 4b 50", "object named by a pending action").uses(&[SUBJECT_ID]),
        Point::keep(0x106f705, "81 b9 d8 0b 00 00 48 f4 ff ff 75 12 49 8d 49 48", "minimum stability and peace treaty").uses(&[Country::STABILITY, TREATY]),
        Point::keep(0x814254, "49 8b bc 24 d8 18 00 00", "player's pending offers").uses(&[INCOMING]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    Ordinary,
    Alliance,
    Marriage,
    Restricted,
    Action,
    Object,
    Peace,
    Tribute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Check {
    id: u32,
    from: u64,
    made: i32,
    kind: u32,
    rule: Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Open,
    Close,
    Expired,
    Automatic(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfferId {
    pub check: Check,
    pub from: Tag,
    pub to: Tag,
    pub made: i32,
}

impl Check {
    pub fn id(self) -> u32 {
        self.id
    }
    pub fn is_call_to_arms(self) -> bool {
        self.kind == 0x294d
    }
}

impl OfferId {
    pub fn read(m: &Memory, action: DiplomaticAction, rule: Rule) -> eu4_harmony_core_base::Result<Self> {
        Ok(Self::new(action.id(m)?, action.from(m)?, action.to(m)?, action.made(m)?, action.kind_token(m)?, rule))
    }

    pub fn new(id: u32, from: Tag, to: Tag, made: i32, kind: u32, rule: Rule) -> Self {
        let check = Check { id, from: from.0, made, kind, rule };
        Self { check, from, to, made }
    }

    fn current(self, actor: Tag, today: i32) -> bool {
        self.to == actor && Date(self.made).months_later(DiplomacyDialog::ANSWER_MONTHS as u32).is_some_and(|date| date.0 >= today)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub key: OfferId,
    pub sender: GameText,
    pub decision: Decision,
    pub tribute_truce_blocks_decline: bool,
    pub forced_peace_blocks_decline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedShownOffer {
    pub key: OfferId,
    pub title: String,
    pub description: String,
    pub is_icon: bool,
}

pub struct Evaluation {
    pub decision: Decision,
    pub tribute_truce_blocks_decline: bool,
    pub forced_peace_blocks_decline: bool,
}

pub fn evaluate_single_offer(m: &Memory, ctx: &World, key: OfferId, a: DiplomaticAction) -> GResult<Evaluation> {
    let forced =
        key.check.rule == Rule::Peace && crate::country(m, ctx, key.to)?.stability(m)? == -3000 && FORCED.target().call(m, [a.addr() + TREATY])? as u8 != 0;
    let truce = if key.check.rule == Rule::Tribute {
        let base = m.ptr(crate::country(m, ctx, key.from)?.addr() + 0x1510)?;
        let index = usize::try_from(key.to.index()).map_err(|_| "invalid tribute recipient".to_owned())?;
        base != 0 && m.u8(base + index * 0x48 + 0x45)? & 1 != 0
    } else {
        false
    };
    Ok(Evaluation { decision: decision(m, ctx, key, a, forced)?, tribute_truce_blocks_decline: truce, forced_peace_blocks_decline: forced })
}

fn pending(m: &Memory, ctx: &World, actor: Tag, checks: &[Check]) -> GResult<Vec<(OfferId, DiplomaticAction)>> {
    let country = crate::country(m, ctx, actor)?;
    let mut result = Vec::new();
    for a in incoming(m, country)? {
        let mut key = OfferId::read(m, a, Rule::Ordinary)?;
        if let Some(check) = checks.iter().find(|c| Check { rule: Rule::Ordinary, ..**c } == key.check) {
            key.check = *check;
        }
        if key.to == actor && a.state(m)? == DiplomaticAction::UNANSWERED && a.needs_answer(m)? {
            result.push((key, a));
        }
    }
    Ok(result)
}

pub fn incoming(m: &Memory, country: Country) -> eu4_harmony_core_base::Result<Vec<DiplomaticAction>> {
    let mut node = m.ptr(country.addr() + INCOMING + list::HEAD)?;
    let mut result = Vec::new();
    for _ in 0..LIMIT {
        if node == 0 {
            break;
        }
        if let Some(a) = DiplomaticAction::from_addr(m.ptr(node)?) {
            result.push(a)
        }
        node = m.ptr(node + list::NEXT)?;
    }
    if node != 0 {
        return Err("offer list exceeds limit".into());
    }
    Ok(result)
}

// The game's dialog checks can send a reply. Read their conditions here
// and publish the choice separately so evaluation never sends anything.
fn decision(m: &Memory, ctx: &World, key: OfferId, a: DiplomaticAction, forced: bool) -> GResult<Decision> {
    use Decision::*;
    let target = crate::country(m, ctx, key.to)?;
    let rule = key.check.rule;
    if matches!(rule, Rule::Alliance | Rule::Marriage | Rule::Restricted | Rule::Peace) {
        let maker = crate::country(m, ctx, key.from)?;
        let Some(relation) = maker.relations().get(m, key.to.index() as usize, 32768)? else { return Ok(Close) };
        let Some(owner) = relation.diplomacy(m)? else { return Ok(Close) };
        let other = i32::from(relation.other(m)?.index());
        let record = |offset: usize| -> GResult<Option<bool>> {
            let base = owner.addr() + offset;
            let first = m.ptr(base)?;
            let count = m.u32(base + 12)?;
            if count > 32768 || (count != 0 && first == 0) {
                return Err("invalid diplomacy records".to_owned().into());
            }
            for i in 0..count as usize {
                let row = first + i * 16;
                if m.i32(row)? == other {
                    return Ok(Some(m.ptr(row + 8)? != 0));
                }
            }
            Ok(None)
        };
        let war = record(WAR)?;
        match rule {
            Rule::Alliance | Rule::Marriage => {
                if war.is_some() || record(if rule == Rule::Alliance { ALLIANCE } else { OFFER_MARRIAGES })? == Some(true) {
                    return Ok(Automatic(false));
                }
            }
            Rule::Restricted if war.is_some() || BLOCKED.target().call(m, [target.addr()])? as u8 != 0 => return Ok(Automatic(false)),
            Rule::Peace if war != Some(true) => {
                return Ok(Automatic(forced));
            }
            _ => {}
        }
    }
    if matches!(rule, Rule::Action | Rule::Restricted) && m.call(a.vslot(m, ACTION_VALID)?, &[a.addr(), 0, 0])? as u8 == 0 {
        return Ok(Close);
    }
    if rule == Rule::Object && eu4_harmony_core_native::objects::army_rva::FIND_ID.call(m, [a.addr() + SUBJECT_ID])? == 0 {
        return Ok(Close);
    }
    Ok(deadline(key, ctx.date, forced))
}

fn deadline(key: OfferId, date: i32, forced: bool) -> Decision {
    if key.current(key.to, date) {
        Decision::Open
    } else if forced {
        Decision::Automatic(true)
    } else {
        Decision::Expired
    }
}

pub(super) fn read(m: &Memory, ctx: &World, checks: &[Check]) -> GResult<Box<[Offer]>> {
    let Some(actor) = ctx.player.acting() else { return Ok(Box::default()) };
    if checks.len() > 2 * LIMIT {
        return Err("too many dialog checks".to_owned().into());
    }
    pending(m, ctx, actor, checks)?
        .into_iter()
        .map(|(key, a)| {
            let Evaluation { decision, tribute_truce_blocks_decline, forced_peace_blocks_decline } = evaluate_single_offer(m, ctx, key, a)?;
            Ok(Offer { key, sender: country_name(m, ctx, key.from)?, decision, tribute_truce_blocks_decline, forced_peace_blocks_decline })
        })
        .collect()
}

fn permits(decision: Decision, accept: bool, automatic: bool) -> bool {
    match decision {
        Decision::Open => !automatic,
        Decision::Expired => !accept,
        Decision::Automatic(choice) => automatic && accept == choice,
        Decision::Close => false,
    }
}

// The command owns its copy. Change only that copy, leaving the pending
// action untouched even when writing or reading the command fails.
pub(super) fn written(m: &Memory, a: DiplomaticAction, state: Option<i32>) -> GResult<String> {
    let cmd = a.make_command(m)?.ok_or_else(|| "missing diplomatic command".to_owned())?;
    let result = (|| -> GResult<String> {
        if !cmd.is_class(m, classes::ACTION_COMMAND)? {
            return Err("unexpected diplomatic command".to_owned().into());
        }
        if let Some(state) = state {
            let copy = cmd.action(m)?.filter(|copy| copy.addr() != a.addr()).ok_or_else(|| "missing diplomatic action copy".to_owned())?;
            m.write(copy.addr() + DiplomaticAction::STATE, &state.to_le_bytes())?;
        }
        commands::text(m, cmd.addr())
    })();
    m.call(cmd.vslot(m, 0)?, &[cmd.addr(), 1])?;
    result
}

pub(super) fn answer<'m>(m: &'m Memory, ctx: &World, actor: Tag, key: OfferId, accept: bool, automatic: bool) -> GResult<Option<NativeCommand<'m>>> {
    let Some((_, a)) = pending(m, ctx, actor, &[key.check])?.into_iter().find(|(id, _)| *id == key) else { return Ok(None) };
    let evaluation = evaluate_single_offer(m, ctx, key, a)?;
    if !permits(evaluation.decision, accept, automatic) {
        return Ok(None);
    }
    let state = if accept || (evaluation.forced_peace_blocks_decline && evaluation.decision == Decision::Open) {
        DiplomaticAction::ACCEPTED
    } else {
        DiplomaticAction::DECLINED
    };
    Ok(NativeCommand::from_written(m, &written(m, a, Some(state))?).ok())
}

#[derive(Debug, PartialEq, Eq)]
pub enum StagedOfferAnswer {
    Answered,
    LetGo,
    NotFound,
}

impl Evaluation {
    fn choice(&self, accept: bool) -> Option<bool> {
        match self.decision {
            Decision::Open => Some(accept || self.forced_peace_blocks_decline),
            Decision::Expired => Some(self.forced_peace_blocks_decline),
            Decision::Automatic(choice) => Some(choice),
            Decision::Close => None,
        }
    }
}

pub fn answer_staged_capability(m: &Memory, ctx: &World, session: GameSession, key: OfferId, accept: bool) -> GResult<StagedOfferAnswer> {
    let Some((_, a)) = pending(m, ctx, key.to, &[key.check])?.into_iter().find(|(id, _)| *id == key) else { return Ok(StagedOfferAnswer::NotFound) };
    let evaluation = evaluate_single_offer(m, ctx, key, a)?;
    if let Some(choice) = evaluation.choice(accept) {
        let state = if choice { DiplomaticAction::ACCEPTED } else { DiplomaticAction::DECLINED };
        let text = written(m, a, Some(state))?;
        let command = NativeCommand::from_written(m, &text).map_err(|_| "invalid offer command".to_owned())?;
        if command.post_untracked(session)? as u8 == 0 {
            return crate::fail(crate::Status::Rejected, "offer answer was not queued");
        }
    }
    Ok(if evaluation.decision == Decision::Open { StagedOfferAnswer::Answered } else { StagedOfferAnswer::LetGo })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_replies_are_rechecked_against_the_current_offer() {
        for accept in [false, true] {
            assert!(permits(Decision::Automatic(accept), accept, true));
            assert!(!permits(Decision::Automatic(!accept), accept, true));
            assert!(!permits(Decision::Open, accept, true));
            assert!(!permits(Decision::Close, accept, false));
            assert!(permits(Decision::Open, accept, false));
        }
        assert!(!permits(Decision::Expired, true, false));
    }
    #[test]
    fn answer_cannot_cross_a_viewer_or_expiration() {
        let id = OfferId { check: Check { id: 5, from: 7, made: 1000, kind: 1, rule: Rule::Alliance }, from: Tag(7), to: Tag(2), made: 1000 };
        assert_eq!(Query::Offers(Box::new([id.check])).variable_bytes(), size_of::<Check>());
        assert!(id.current(Tag(2), 1000));
        assert!(!id.current(Tag(7), 1000));
        let end = Date(id.made).months_later(2).unwrap().0;
        assert!(id.current(Tag(2), end));
        assert!(!id.current(Tag(2), end + 24));
        assert_eq!(deadline(id, end + 24, true), Decision::Automatic(true));
        let mut evaluation = Evaluation { decision: Decision::Open, tribute_truce_blocks_decline: false, forced_peace_blocks_decline: true };
        assert_eq!(evaluation.choice(false), Some(true));
        evaluation.forced_peace_blocks_decline = false;
        evaluation.tribute_truce_blocks_decline = true;
        assert_eq!(evaluation.choice(false), Some(false));
        assert_ne!(Check { rule: Rule::Tribute, ..id.check }, id.check);
        evaluation.decision = Decision::Close;
        assert_eq!(evaluation.choice(true), None);
        let rows = vec![Offer {
            key: id,
            sender: GameText::from_bytes("France").unwrap(),
            decision: Decision::Open,
            tribute_truce_blocks_decline: false,
            forced_peace_blocks_decline: false,
        }]
        .into_boxed_slice();
        assert_eq!(Snapshot::Offers(rows).variable_bytes(), size_of::<Offer>() + 6);
    }
}
