//! A declaration owns its goal and three tag vectors for one evaluation.
//! Only country tags, goal identities and formatted text cross to the GUI.
use super::*;
use crate::domain::{CheckedCall, ConfirmPrompt};
use eu4_harmony_core_native::{
    layout::NativeObject,
    objects::{
        diplomacy::{classes, functions::*, globals},
        DeclareWarAction, DiplomaticAction, SendDiplomacyWindow, ValVec, WarGoal, WarGoalList,
    },
    points::GameFunction,
};
use formatting::{Tip, Values};
use std::ffi::CStr;
mod participants;
mod points;
pub(super) use points::points;
use points::*;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Goal {
    Initial,
    NoCasusBelli,
    Offered { cb: GameText, kind: GameText, province: i32, country: Option<Tag> },
}
impl Goal {
    fn bytes(&self) -> usize {
        match self {
            Self::Offered { cb, kind, .. } => len(cb) + len(kind),
            _ => 0,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclareWarDraft {
    pub sender: Tag,
    pub target: Tag,
    pub goal: Goal,
    pub colonial_war: bool,
    pub called: Vec<Tag>,
    pub promised: Vec<Tag>,
    pub co_belligerents: Vec<Tag>,
}
impl DeclareWarDraft {
    pub fn new(sender: Tag, target: Tag) -> Self {
        Self { sender, target, goal: Goal::Initial, colonial_war: false, called: vec![], promised: vec![], co_belligerents: vec![] }
    }
    pub(super) fn variable_bytes(&self) -> usize {
        self.goal.bytes() + (self.called.len() + self.promised.len() + self.co_belligerents.len()) * size_of::<Tag>()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoalRow {
    pub goal: Option<Goal>,
    pub name: GameText,
    pub sprite: GameText,
    pub tip: Tip,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Participant {
    pub tag: Tag,
    pub name: GameText,
    pub call_frame: i32,
    pub can_call: bool,
    pub call_tip: Tip,
    pub land: bool,
    pub land_tip: Tip,
    pub acceptance: Option<i32>,
    pub acceptance_tip: Tip,
    pub coalition: Option<Tip>,
    pub favors: bool,
    pub cost_tip: Tip,
}
impl Participant {
    fn bytes(&self) -> usize {
        len(&self.name)
            + self.call_tip.bytes()
            + self.land_tip.bytes()
            + self.acceptance_tip.bytes()
            + self.coalition.as_ref().map_or(0, Tip::bytes)
            + self.cost_tip.bytes()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Force {
    pub label: &'static CStr,
    pub icon: &'static CStr,
    pub value: GameText,
    pub tip: Tip,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evaluation {
    pub draft: DeclareWarDraft,
    pub title: GameText,
    pub description: GameText,
    pub left: GameText,
    pub right: GameText,
    pub allowed: bool,
    pub agree: Tip,
    pub confirm_prompt: Option<ConfirmPrompt>,
    pub expansion: Option<GameText>,
    pub expansion_tip: Tip,
    pub colonial: bool,
    pub colonial_enabled: bool,
    pub colonial_tip: Tip,
    pub allies_title: GameText,
    pub no_cb: bool,
    pub goals: Vec<GoalRow>,
    pub allies: Vec<Participant>,
    pub enemies: Vec<Participant>,
    pub cost: GameText,
    pub forces: Vec<Force>,
    pub incomplete: bool,
    pub fog: Tip,
}
impl Evaluation {
    pub(super) fn variable_bytes(&self) -> usize {
        self.draft.variable_bytes()
            + len(&self.title)
            + len(&self.description)
            + len(&self.left)
            + len(&self.right)
            + self.agree.bytes()
            + self.confirm_prompt.as_ref().map_or(0, ConfirmPrompt::bytes)
            + self.expansion.as_ref().map_or(0, len)
            + self.expansion_tip.bytes()
            + self.colonial_tip.bytes()
            + len(&self.allies_title)
            + len(&self.cost)
            + self.fog.bytes()
            + self
                .goals
                .iter()
                .map(|r| size_of::<GoalRow>() + r.goal.as_ref().map_or(0, Goal::bytes) + len(&r.name) + len(&r.sprite) + r.tip.bytes())
                .sum::<usize>()
            + self.allies.iter().chain(&self.enemies).map(|r| size_of::<Participant>() + r.bytes()).sum::<usize>()
            + self.forces.iter().map(|r| size_of::<Force>() + len(&r.value) + r.tip.bytes()).sum::<usize>()
    }
}

struct Goals<'m> {
    m: &'m Memory,
    storage: Box<[usize; WarGoalList::SIZE / 8]>,
    items: Vec<Offered>,
    no_cb: bool,
}
struct Offered {
    index: i32,
    cb: usize,
    native: WarGoal,
    goal: Goal,
    name: GameText,
}
impl Drop for Goals<'_> {
    fn drop(&mut self) {
        let _ = WAR_GOAL_LIST_DESTROY.call(self.m, [self.storage.as_mut_ptr() as usize, 0]);
    }
}
impl<'m> Goals<'m> {
    fn list(m: &'m Memory, draft: &DeclareWarDraft) -> GResult<Self> {
        let mut list = Self { m, storage: Box::new([0; WarGoalList::SIZE / 8]), items: vec![], no_cb: true };
        list.storage[0] = m.at(classes::WAR_GOALS);
        let handle = WarGoalList::from_addr(list.storage.as_mut_ptr() as usize).unwrap();
        let filter = [0usize; 8];
        WAR_GOAL_LIST.call(m, [draft.sender.0 as usize, draft.target.0 as usize, handle.addr(), filter.as_ptr() as usize])?;
        let count = handle.count(m)?;
        if !(0..=10000).contains(&count) {
            return Err("war goal list bound".to_owned().into());
        }
        let first = handle.items(m)?;
        for i in 0..count as usize {
            let Some(native) = WarGoal::from_addr(m.ptr(first + 8 * i)?) else { continue };
            let cb = m.call(native.vslot(m, CB_SLOT)?, &[native.addr()])?;
            let Some(casus) = eu4_harmony_core_native::objects::CasusBelli::from_addr(cb) else { continue };
            list.no_cb &= !casus.exclusive(m)?;
            let kind = native.kind(m)?.ok_or_else(|| "missing war goal type".to_owned())?;
            let goal = Goal::Offered {
                cb: text(casus.key().read(m)?)?,
                kind: text(kind.key().read(m)?)?,
                province: native.province(m)?,
                country: if native.target_valid(m)? { Some(native.target(m)?) } else { None },
            };
            let name = text(game_string::written(m, |out| m.call(native.vslot(m, WarGoal::NAME)?, &[native.addr(), out]))?.1)?;
            list.items.push(Offered { index: m.i32(cb + CB_INDEX)?, cb, native, goal, name });
        }
        // The dialog walks buckets by CB index, sorting each by its localized name.
        list.items.sort_by(|a, b| a.index.cmp(&b.index).then_with(|| a.name.cmp(&b.name)));
        Ok(list)
    }
    fn select(&self, draft: &mut DeclareWarDraft) -> GResult<Option<WarGoal>> {
        if draft.goal == Goal::Initial {
            draft.goal = self.items.first().map_or(Goal::NoCasusBelli, |v| v.goal.clone());
        }
        if draft.goal == Goal::NoCasusBelli && self.no_cb {
            return Ok(WarGoal::from_addr(self.m.ptr(self.m.at(globals::NO_CASUS_BELLI))?));
        }
        Ok(self.items.iter().find(|v| v.goal == draft.goal).map(|v| v.native))
    }
    fn rows(&self, dialog: usize) -> GResult<Vec<GoalRow>> {
        let m = self.m;
        let mut rows = vec![];
        let mut previous = None;
        let mut row = Values::<12>::new(m);
        for item in &self.items {
            if previous != Some(item.index) {
                previous = Some(item.index);
                row.put(ROW_OWNER, &item.cb.to_le_bytes())?;
                let tip = formatting::native(m, CB_TIP, row.addr(), c"name")?;
                let mut sprite = b"GFX_".to_vec();
                if let Goal::Offered { cb, .. } = &item.goal {
                    sprite.extend(cb.as_bytes());
                }
                rows.push(GoalRow { goal: None, name: tip.main.clone(), sprite: text(sprite)?, tip });
            }
            row.put(ROW_OWNER, &dialog.to_le_bytes())?;
            row.put(ROW_GOAL, &item.native.addr().to_le_bytes())?;
            let tip = formatting::native(m, GOAL_TIP, row.addr(), c"banner")?;
            rows.push(GoalRow { goal: Some(item.goal.clone()), name: item.name.clone(), sprite: GameText::empty(), tip });
        }
        Ok(rows)
    }
}

struct Declaration<'m> {
    m: &'m Memory,
    storage: Box<[usize; DeclareWarAction::SIZE / 8]>,
}
impl Drop for Declaration<'_> {
    fn drop(&mut self) {
        let _ = self.action().destroy(self.m, 0);
    }
}
impl<'m> Declaration<'m> {
    fn action(&self) -> DiplomaticAction {
        DiplomaticAction::from_addr(self.storage.as_ptr() as usize).unwrap()
    }
    fn new(m: &'m Memory, ctx: &World, d: &DeclareWarDraft, goal: WarGoal) -> GResult<Self> {
        let mut storage = Box::new([0; DeclareWarAction::SIZE / 8]);
        let at = storage.as_mut_ptr() as usize;
        DECLARE_WAR_NEW.call(m, [at, d.sender.0 as usize, d.target.0 as usize, 0, ctx.date as u32 as usize, goal.addr()])?;
        let owned = Self { m, storage };
        let war = DeclareWarAction::from_addr(at).unwrap();
        war.set_colonial(m, d.colonial_war)?;
        fill(m, war.co_belligerents(), &d.co_belligerents)?;
        fill(m, war.promised_land(), &d.promised)?;
        fill(m, war.called(), &d.called)?;
        Ok(owned)
    }
}
fn fill(m: &Memory, vector: ValVec<Tag>, tags: &[Tag]) -> GResult<()> {
    for tag in tags {
        let end = vector.end(m)?;
        if end == vector.capacity(m)? {
            TAGS_GROW.call(m, [vector.addr(), end, std::ptr::from_ref(&tag.0) as usize])?;
        } else {
            m.write(end, &tag.0.to_le_bytes())?;
            vector.set_end(m, end + 8)?;
        }
    }
    Ok(())
}

fn confirmation(m: &Memory, at: usize) -> GResult<Option<ConfirmPrompt>> {
    let mut cost = 0i32;
    let out = std::ptr::from_mut(&mut cost) as usize;
    let mut scratch = 0i32;
    let scratch_out = std::ptr::from_mut(&mut scratch) as usize;
    let (_, details) = game_string::written(m, |s| {
        STABILITY_HIT_CHECK.call(m, [at, out, s, 0, 2])?;
        if cost > 0 {
            EXHAUSTION.target().call(m, [at, scratch_out, s])?;
            game_string::append_checked(m, s, b"\n")?;
            EXPANSION.target().call(m, [at, scratch_out, s, 0, 0])?;
        }
        Ok::<_, String>(())
    })?;
    if cost <= 0 {
        return Ok(None);
    }
    let title = text(game_string::localized(m, c"CONFIRM_DECLARE_WAR_TITLE".as_ptr() as usize)?)?;
    let mut body = game_string::localized(m, c"CONFIRM_DECLARE_WAR_DESC_PREPEND".as_ptr() as usize)?;
    body.extend(details);
    Ok(Some(ConfirmPrompt { title, body: text(body)? }))
}
fn expansion(m: &Memory, at: usize) -> GResult<Option<GameText>> {
    let mut amount = 0i32;
    let mut factor = 0i32;
    EXPANSION.target().call(m, [at, std::ptr::from_mut(&mut amount) as usize, 0, 0, std::ptr::from_mut(&mut factor) as usize])?;
    if factor == 0 {
        return Ok(None);
    }
    let db = m.ptr(m.at(eu4_harmony_core_native::objects::campaign::globals::OPINION_MODIFIERS_GLOBAL))?;
    let modifier = m.ptr(db + AE_MODIFIER)?;
    let base = m.i32(modifier + AE_BASE)?;
    let value = i64::from(base.wrapping_mul(1000)) * i64::from(factor) / 1000;
    let number = format!("{}{}", if value < 0 { "-" } else { "" }, value.abs() / 1000);
    Ok(Some(text(game_string::localized_with(m, c"AGGRESSIVE_EXPANSION".as_ptr() as usize, &[(c"VAL", number.as_bytes())])?)?))
}

fn colonial_available(m: &Memory, actor: Country, recipient: Country) -> GResult<bool> {
    if DLC.target().call(m, [m.at(crate::domain::internal::scales::ESTATES)])? as u8 == 0 {
        return Ok(false);
    }
    let (Some(a), Some(b)) = (actor.capital(m)?, recipient.capital(m)?) else { return Ok(false) };
    Ok(functions::IS_SEPARATED.call(m, [a.addr(), b.addr(), 1])? as u8 != 0)
}

fn resolve(m: &Memory, ctx: &World, request: &DeclareWarDraft, post: Option<Option<&ConfirmPrompt>>) -> GResult<Option<Resolution>> {
    if ctx.player.acting() != Some(request.sender) || request.sender == request.target {
        return Ok(None);
    }
    let actor = crate::country(m, ctx, request.sender)?;
    let recipient = crate::country(m, ctx, request.target)?;
    let mut draft = request.clone();
    for tags in [&draft.called, &draft.promised, &draft.co_belligerents] {
        if tags.len() > 32768 {
            return Ok(None);
        }
        let mut seen = std::collections::BTreeSet::new();
        for &tag in tags {
            if tag == draft.sender || tag == draft.target || !seen.insert(tag) {
                return Ok(None);
            }
            crate::country(m, ctx, tag)?;
        }
    }
    let offered = Goals::list(m, &draft)?;
    let Some(goal) = offered.select(&mut draft)? else { return Ok(None) };
    let cb = m.call(goal.vslot(m, CB_SLOT)?, &[goal.addr()])?;
    if (!draft.called.is_empty() || !draft.promised.is_empty()) && CALLS.target().call(m, [cb])? as u8 == 0 {
        draft.called.clear();
        draft.promised.clear();
    }
    let colonial = colonial_available(m, actor, recipient)?;
    let mut colonial_enabled = colonial;
    let overlord = actor.overlord(m)?;
    if colonial && overlord.valid() {
        let reforms = functions::REFORMS.call(m, [crate::country(m, ctx, overlord)?.addr()])?;
        colonial_enabled = SUBJECT_WAR.target().call(m, [reforms])? as u8 != 0;
    }
    if !colonial_enabled && draft.colonial_war {
        return Ok(None);
    }
    // Removing an unavailable participant can remove that country's allies
    // as well. Only a stable draft is eligible to leave the simulation.
    let mut adjusted_emperor = false;
    loop {
        let owned = Declaration::new(m, ctx, &draft, goal)?;
        let action = owned.action();
        let at = action.addr();
        let check = |slot| -> GResult<bool> { Ok(m.call(action.vslot(m, slot)?, &[at, 0, 0])? as u8 != 0) };
        if !check(DiplomaticAction::OFFERED)? {
            return Ok(None);
        }
        let mut dialog = Values::<{ 0x378 / 8 }>::new(m);
        dialog.put(SendDiplomacyWindow::ACTION, &at.to_le_bytes())?;
        let owner = dialog.addr();
        let sides = participants::collect(m, ctx, &draft, action, owner)?;
        let before = draft.clone();
        draft.promised.retain(|t| sides.allies.iter().any(|r| r.tag == *t && r.land));
        draft.called.retain(|t| sides.allies.iter().any(|r| r.tag == *t && r.can_call));
        draft.co_belligerents.retain(|t| sides.automatic_emperor == Some(*t) || sides.eligible.contains(t));
        if let Some(tag) = sides.automatic_emperor.filter(|t| !draft.co_belligerents.contains(t)) {
            if adjusted_emperor {
                return Ok(None);
            }
            adjusted_emperor = true;
            draft.co_belligerents.push(tag);
        }
        if draft != before {
            if post.is_some() {
                return Ok(None);
            }
            continue;
        }
        let allowed = check(DiplomaticAction::ALLOWED)?;
        let confirm_prompt = if allowed { confirmation(m, at)? } else { None };
        if let Some(confirmed) = post {
            if !allowed || confirmed != confirm_prompt.as_ref() || request != &draft {
                return Ok(None);
            }
            action.set_made(m, ctx.date)?;
            return Ok(Some(Resolution::Written(offers::written(m, action, None)?)));
        }
        let label = |slot| text(game_string::written(m, |s| m.call(action.vslot(m, slot)?, &[at, s]))?.1);
        let tip = |key: &CStr| formatting::native(m, DIALOG_TIP, owner, key);
        let expansion_tip = tip(c"aggressive_expansion_desc")?;
        let allies_title = if draft.colonial_war { c"CALL_COLONIAL_ALLIES" } else { c"CALL_ALLIES" };
        let view = Evaluation {
            title: label(outgoing::TITLE)?,
            description: label(DESCRIPTION)?,
            left: country_name(m, ctx, draft.sender)?,
            right: country_name(m, ctx, draft.target)?,
            allowed,
            confirm_prompt,
            agree: tip(c"AgreeButton")?,
            expansion: expansion(m, at)?,
            expansion_tip,
            colonial,
            colonial_enabled,
            colonial_tip: if colonial { tip(c"colonial_war_button")? } else { Tip::default() },
            allies_title: text(game_string::localized(m, allies_title.as_ptr() as usize)?)?,
            no_cb: offered.no_cb,
            goals: offered.rows(owner)?,
            cost: formatting::yellow(m.i32(m.at(FAVORS_COST))?)?,
            allies: sides.allies,
            enemies: sides.enemies,
            forces: sides.forces,
            incomplete: sides.incomplete,
            fog: tip(c"incomplete_enemy_forces_info_icon")?,
            draft,
        };
        return Ok(Some(Resolution::View(Box::new(view))));
    }
}
enum Resolution {
    View(Box<Evaluation>),
    Written(String),
}
pub(super) fn evaluate(m: &Memory, ctx: &World, draft: &DeclareWarDraft) -> GResult<Snapshot> {
    match resolve(m, ctx, draft, None)? {
        Some(Resolution::View(view)) => Ok(Snapshot::Declare(view)),
        _ => Ok(Snapshot::DeclarationExpired),
    }
}
pub(super) fn send<'m>(m: &'m Memory, ctx: &World, actor: Tag, draft: &DeclareWarDraft, confirmed: Option<&ConfirmPrompt>) -> Option<NativeCommand<'m>> {
    if actor != draft.sender {
        return None;
    }
    let Resolution::Written(written) = resolve(m, ctx, draft, Some(confirmed)).ok()?? else { return None };
    NativeCommand::from_written(m, &written).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn destroy(_: usize, _: usize) -> usize {
        0
    }
    #[test]
    fn only_initial_selection_can_fall_back_to_another_goal() {
        let image = Image::new();
        let m = image.memory();
        let none = Object::new(8);
        let offered = Object::new(8);
        image.u64(globals::NO_CASUS_BELLI, none.at() as u64).function(WAR_GOAL_LIST_DESTROY.rva(), destroy as *const ());
        let mut draft = DeclareWarDraft::new(Tag(1), Tag(2));
        let mut goals = Goals { m, storage: Box::new([0; WarGoalList::SIZE / 8]), items: vec![], no_cb: true };
        assert_eq!(goals.select(&mut draft).unwrap().unwrap().addr(), none.at());
        assert_eq!(draft.goal, Goal::NoCasusBelli);
        let choice = Goal::Offered { cb: text(b"cb".to_vec()).unwrap(), kind: text(b"goal".to_vec()).unwrap(), province: 1, country: None };
        goals.items.push(Offered { index: 1, cb: 0, native: WarGoal::from_addr(offered.at()).unwrap(), goal: choice.clone(), name: GameText::empty() });
        assert_eq!(goals.select(&mut draft).unwrap().unwrap().addr(), none.at());
        goals.no_cb = false;
        assert!(goals.select(&mut draft).unwrap().is_none());
        draft.goal = Goal::Initial;
        assert_eq!(goals.select(&mut draft).unwrap().unwrap().addr(), offered.at());
        assert_eq!(draft.goal, choice);
        goals.no_cb = true;
        goals.items.clear();
        assert!(goals.select(&mut draft).unwrap().is_none());
    }

    #[test]
    fn row_tooltip_gets_the_displayed_checkbox_frame_and_returns_both_strings() {
        extern "C" fn writer(owner: usize, out: usize, selector: usize) -> usize {
            let m = Memory { base: 0 };
            let frame = m.call(m.vslot(selector, FRAME).unwrap(), &[selector]).unwrap();
            let named = formatting::formatting(owner, selector);
            for (at, value) in [(out, b'0' + frame as u8), (out + game_string::OBJECT, b'0' + u8::from(named))] {
                m.write(at, &[value]).unwrap();
                m.write(at + game_string::SIZE, &1usize.to_le_bytes()).unwrap();
            }
            out
        }
        extern "C" fn release(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(ROW_TIP.rva(), writer as *const ()).function(game_string::DESTROY_AT.rva(), release as *const ());
        let tip = formatting::native_frame(image.memory(), ROW_TIP, 1, c"call_checkbox", 2).unwrap();
        assert_eq!(tip.main.as_bytes(), b"2");
        assert_eq!(tip.delayed.as_bytes(), b"1");
    }

    #[test]
    fn zero_cost_skips_exhaustion_and_confirmation() {
        extern "C" fn check(_: usize, out: usize, _: usize, detail: usize, mode: usize) -> usize {
            let cost = i32::from(detail != 0 || mode != 2);
            (Memory { base: 0 }).write(out, &cost.to_le_bytes()).unwrap();
            out
        }
        extern "C" fn release(_: usize) -> usize {
            0
        }
        let image = Image::new();
        image.function(STABILITY_HIT_CHECK.rva(), check as *const ()).function(game_string::DESTROY_AT.rva(), release as *const ());
        assert!(confirmation(image.memory(), 1).unwrap().is_none());
    }
}
