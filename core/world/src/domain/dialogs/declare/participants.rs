//! Give the native call checks and tooltip writers a private list of the
//! defenders. They read the row's side, acceptance frame and button state.
use super::*;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::{CountryRelation, GuiDialog, GuiListBox, GuiWindow, WarEntry, WarSide, WarSides};
use formatting::{EmptyList, EmptyWindow};
use std::collections::BTreeSet;

struct Gathered<'m> {
    m: &'m Memory,
    data: [usize; WarSides::SIZE / 8],
}
impl Gathered<'_> {
    fn sides(&self) -> WarSides {
        WarSides::from_addr(self.data.as_ptr() as usize).unwrap()
    }
}
impl Drop for Gathered<'_> {
    fn drop(&mut self) {
        let sides = self.sides();
        for v in [sides.declarer(), sides.other()] {
            let _ = SIDES_FREE.call(self.m, [v.addr()]);
        }
    }
}

#[repr(C)]
struct Controls {
    methods: *const usize,
    acceptance: i32,
    disabled: bool,
}
#[called_by_game]
extern "C" fn control(this: &Controls, _key: usize) -> usize {
    std::ptr::from_ref(this) as usize
}
#[called_by_game]
extern "C" fn disabled(this: &Controls) -> bool {
    this.disabled
}
#[called_by_game]
extern "C" fn acceptance(this: &Controls) -> i32 {
    this.acceptance
}

struct Row<'m> {
    entry: Values<'m, { WarEntry::SIZE / 8 }>,
    controls: Box<Controls>,
}
impl<'m> Row<'m> {
    fn new(m: &'m Memory, dialog: usize, side: WarSide, ally: bool, promised: bool, methods: &[usize]) -> GResult<Self> {
        let mut entry = Values::new(m);
        let controls = Box::new(Controls { methods: methods.as_ptr(), acceptance: 1, disabled: false });
        entry.put(ROW_WINDOW, &(std::ptr::from_ref(&*controls) as usize).to_le_bytes())?;
        entry.put(WarEntry::WINDOW, &dialog.to_le_bytes())?;
        entry.put(WarEntry::SIDE, &m.bytes(side.addr(), WarSide::SIZE)?)?;
        entry.put(WarEntry::ALLY, &[u8::from(ally)])?;
        entry.put(WarEntry::PROMISE_BOX, &[u8::from(!promised)])?;
        Ok(Self { entry, controls })
    }
}
pub(super) struct Sides {
    pub allies: Vec<Participant>,
    pub enemies: Vec<Participant>,
    pub forces: Vec<Force>,
    pub incomplete: bool,
    pub automatic_emperor: Option<Tag>,
    pub eligible: BTreeSet<Tag>,
}
struct Rules<'a> {
    m: &'a Memory,
    ctx: &'a World,
    draft: &'a DeclareWarDraft,
    action: DiplomaticAction,
    sender: Country,
    target: Country,
    fog: bool,
}
impl Rules<'_> {
    fn known(&self, tag: Tag) -> GResult<bool> {
        Ok(!self.fog || KNOWN.target().call(self.m, [self.sender.addr(), tag.0 as usize])? as u8 != 0)
    }
    fn relation(&self, c: Country, tag: Tag) -> GResult<CountryRelation> {
        Ok(c.relations().get(self.m, tag.index() as usize, 32768)?.ok_or_else(|| "missing declaration relation".to_owned())?)
    }
    fn linked(&self, rel: CountryRelation, check: &CheckedCall<2>) -> GResult<bool> {
        let d = rel.diplomacy(self.m)?.ok_or_else(|| "missing diplomacy".to_owned())?;
        Ok(check.target().call(self.m, [d.addr(), rel.other(self.m)?.0 as usize])? as u8 != 0)
    }
    fn ally_enabled(&self, c: Country) -> GResult<bool> {
        let m = self.m;
        let rel = self.relation(c, self.draft.target)?;
        if self.linked(rel, &AT_WAR)? || m.u16(rel.addr() + REL_BLOCK)? != 0 || m.u8(rel.addr() + TRUCE)? & 1 != 0 {
            return Ok(false);
        }
        Ok(TRUCE_CHECK.target().call(m, [rel.addr()])? as u8 == 0
            || TRUCE_CHECK.target().call(m, [self.relation(self.sender, self.draft.target)?.addr()])? as u8 != 0)
    }
    fn emperor(&self, tag: Tag) -> GResult<bool> {
        let m = self.m;
        if Tag(m.u64(self.ctx.world.addr() + EMPEROR)?) != tag {
            return Ok(false);
        }
        for &defender in std::iter::once(&self.draft.target).chain(&self.draft.co_belligerents) {
            let c = crate::country(m, self.ctx, defender)?;
            let imperial = |country: Country| -> GResult<bool> {
                let Some(capital) = country.capital(m)? else { return Ok(false) };
                Ok(m.u8(capital.addr() + HRE_FLAGS)? & 0x20 != 0)
            };
            if !imperial(c)? {
                continue;
            }
            if !imperial(self.sender)? || FREE_CITY.target().call(m, [c.addr()])? as u8 != 0 || m.u8(self.ctx.world.addr() + IMPERIAL_WAR)? == 0 {
                return Ok(true);
            }
            let goal = m.ptr(self.action.addr() + DeclareWarAction::WAR_GOAL)?;
            if goal == 0 || m.call(m.vslot(goal, ACTIVE_GOAL)?, &[goal])? as u8 == 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn enemy(&self, c: Country, side: WarSide, ai: bool, p: &mut Participant) -> GResult<bool> {
        let m = self.m;
        let tag = p.tag;
        let against = self.relation(c, self.draft.sender)?;
        if self.linked(against, &AT_WAR)? || self.linked(against, &BLOCKED)? || self.linked(self.relation(c, self.draft.target)?, &AT_WAR)? {
            return Ok(false);
        }
        if self.emperor(tag)? {
            p.call_frame = 3;
            return Ok(p.acceptance == Some(2) && self.known(tag)?);
        }
        if m.u8(self.relation(self.sender, tag)?.addr() + TRUCE)? & 1 != 0 {
            return Ok(false);
        }
        let mut optional = false;
        if c.overlord(m)?.valid() && c.overlord(m)? == side.through(m)? {
            let kind = SUBJECT.target().call(m, [c.addr()])?;
            optional = kind != 0 && m.u8(kind + AUTO_JOIN)? == 0 && m.u8(kind + OPTIONAL)? != 0;
        }
        p.can_call = p.acceptance == Some(2) || !ai || optional;
        if p.can_call && self.draft.co_belligerents.contains(&tag) {
            p.call_frame = 2;
        }
        Ok(false)
    }
    fn participant(
        &self,
        row: &mut Row<'_>,
        side: WarSide,
        ally: bool,
        opponents: &[Participant],
        automatic_emperor: &mut Option<Tag>,
    ) -> GResult<Participant> {
        let m = self.m;
        let d = self.draft;
        let tag = side.country(m)?;
        let c = crate::country(m, self.ctx, tag)?;
        let at = row.entry.addr();
        let mut p = Participant { tag, name: country_name(m, self.ctx, tag)?, call_frame: 1, ..Participant::default() };
        let ai = self.ctx.world.humans().get(m, tag.index() as usize, 32768)? == Some(0);
        let may = |favors: bool| -> GResult<bool> { Ok(MAY_CALL.call(m, [at, self.action.addr(), usize::from(favors), 0])? as u8 != 0) };
        let promised = d.promised.contains(&tag);
        let auto = side.joins(m)?;
        p.land = ally && ai && !auto && LAND.target().call(m, [at])? as u8 != 0;
        if !auto {
            let willing = may(!promised)?;
            row.controls.acceptance = if !ai && willing {
                4
            } else if willing {
                2
            } else if !promised && p.land && may(false)? {
                3
            } else {
                1
            };
            p.acceptance = Some(row.controls.acceptance);
            if ally {
                let defending = opponents.iter().any(|e| e.tag == tag && matches!(e.acceptance, None | Some(2)));
                p.can_call = willing && !defending && self.ally_enabled(c)?;
                p.call_frame = 1 + i32::from(p.can_call && d.called.contains(&tag));
                p.favors = p.call_frame == 2 && !promised && ai && side.reason(m)? == 1 && FAVORS.target().call(m, [])? as u8 != 0;
            } else if self.enemy(c, side, ai, &mut p)? {
                *automatic_emperor = Some(tag);
            }
        } else {
            p.call_frame = if !ally && self.target.overlord(m)? == tag { 3 } else { 2 };
        }
        row.controls.disabled = !p.can_call;
        p.call_tip = formatting::native_frame_trimmed(m, ROW_TIP, at, c"call_checkbox", p.call_frame)?;
        if !auto {
            p.acceptance_tip = formatting::native_trimmed(m, ROW_TIP, at, c"ai_accept")?;
        }
        if p.land {
            row.controls.disabled = false;
            p.land_tip = formatting::native_frame_trimmed(m, ROW_TIP, at, c"promise_land_checkbox", 1 + i32::from(promised))?;
            row.controls.disabled = !p.can_call;
        }
        if p.favors {
            p.cost_tip = formatting::native_trimmed(m, ROW_TIP, at, c"favors_cost")?;
        }
        if !ally {
            let coalition = Tag(m.u64(c.addr() + COALITION)?);
            if (coalition == d.sender || d.called.contains(&coalition)) && Tag(m.u64(self.target.addr() + COALITION)?) != d.sender {
                p.coalition = Some(formatting::native_trimmed(m, ROW_TIP, at, c"ai_coalition")?);
            }
        }
        Ok(p)
    }
}

pub(super) fn collect(m: &Memory, ctx: &World, d: &DeclareWarDraft, action: DiplomaticAction, dialog: usize) -> GResult<Sides> {
    let mut gathered = Gathered { m, data: [0; WarSides::SIZE / 8] };
    GATHER.call(m, [action.addr(), gathered.data.as_mut_ptr() as usize, 1])?;
    let sides = gathered.sides();
    let world = ctx.world.addr();
    let settings = m.ptr(world + SETTINGS)?;
    let mut rules = Rules {
        m,
        ctx,
        draft: d,
        action,
        sender: crate::country(m, ctx, d.sender)?,
        target: crate::country(m, ctx, d.target)?,
        fog: ctx.player.seen_as().valid() && settings != 0 && (m.i32(settings + FOG)? != 0 || m.i32(settings + LEDGER)? != 0),
    };
    let mut methods = [0usize; DISABLED / 8 + 1];
    methods[GuiWindow::FIND_BUTTON / 8] = control as *const () as usize;
    methods[GuiWindow::FIND_ICON / 8] = control as *const () as usize;
    methods[DISABLED / 8] = disabled as *const () as usize;
    methods[FRAME / 8] = acceptance as *const () as usize;
    methods[GuiWindow::FIND_LIST_BOX / 8] = formatting::empty_list as *const () as usize;
    methods[GuiListBox::ENTRIES / 8] = formatting::empty_entries as *const () as usize;
    let mut list = EmptyList { methods: methods.as_ptr(), head: 0 };
    let window = EmptyWindow { methods: methods.as_ptr(), list: std::ptr::from_ref(&list) as usize };
    m.write(dialog + GuiDialog::WINDOW, &(std::ptr::from_ref(&window) as usize).to_le_bytes())?;
    let mut enemies = vec![];
    let mut allies = vec![];
    let mut enemy_tags = vec![];
    let mut ally_tags = vec![d.sender];
    // Once the defender is known, the dialog counts its entire side.
    // Only an unknown defender triggers individual knowledge checks.
    rules.fog = !rules.known(d.target)?;
    let mut incomplete = rules.fog;
    if !incomplete {
        enemy_tags.push(d.target)
    }
    // Retain the exact enemies and their acceptance frames for both native
    // writers. Nodes have a value at zero and a next pointer at two words.
    let mut rows = vec![];
    let mut nodes = vec![];
    let mut automatic_emperor = None;
    let mut automatic = BTreeSet::from([d.target]);
    let mut optional = Vec::new();
    for (ally, items) in [(false, sides.other()), (true, sides.declarer())] {
        for side in items.read(m, 32768)? {
            let tag = side.country(m)?;
            if tag == d.sender || tag == d.target {
                continue;
            }
            let mut row = Row::new(m, dialog, side, ally, d.promised.contains(&tag), &methods)?;
            let p = rules.participant(&mut row, side, ally, &enemies, &mut automatic_emperor)?;
            if ally {
                if p.call_frame == 2 {
                    ally_tags.push(tag)
                }
                allies.push(p);
            } else {
                if p.can_call {
                    optional.push((tag, side.through(m)?));
                }
                if side.joins(m)? {
                    automatic.insert(tag);
                }
                if side.joins(m)? || p.call_frame == 2 || matches!(p.acceptance, Some(2 | 4)) {
                    if rules.known(tag)? {
                        if !enemy_tags.contains(&tag) {
                            enemy_tags.push(tag);
                        }
                    } else {
                        incomplete = true
                    }
                }
                enemies.push(p);
                let node = Box::new([row.entry.addr(), 0, list.head]);
                list.head = node.as_ptr() as usize;
                nodes.push(node);
                rows.push(row);
            }
        }
    }
    m.write(dialog + GuiDialog::WINDOW, &0usize.to_le_bytes())?;
    let forces = forces(m, dialog, &ally_tags, &enemy_tags)?;
    // Rebuilding the two lists discards choices introduced only by another
    // optional defender once that defender no longer supplies a direct link.
    let eligible = optional.into_iter().filter_map(|(tag, through)| automatic.contains(&through).then_some(tag)).collect();
    Ok(Sides { allies, enemies, forces, incomplete, automatic_emperor, eligible })
}

fn forces(m: &Memory, dialog: usize, allies: &[Tag], enemies: &[Tag]) -> GResult<Vec<Force>> {
    let mut forces = vec![];
    for (offset, tags) in [(ALLIES, allies), (ENEMIES, enemies)] {
        m.write(dialog + offset + 8, &(tags.as_ptr() as usize).to_le_bytes())?;
        m.write(dialog + offset + 0x14, &(tags.len() as i32).to_le_bytes())?;
    }
    for (tags, own, other, keys) in [
        (
            enemies,
            ENEMIES,
            ALLIES,
            [
                (c"enemies_infantry_value", c"enemies_infantry_icon"),
                (c"enemies_cavalry_value", c"enemies_cavalry_icon"),
                (c"enemies_artillery_value", c"enemies_artillery_icon"),
                (c"enemies_total_amount_value", c"enemies_total_amount_icon"),
            ],
        ),
        (
            allies,
            ALLIES,
            ENEMIES,
            [
                (c"allies_infantry_value", c"allies_infantry_icon"),
                (c"allies_cavalry_value", c"allies_cavalry_icon"),
                (c"allies_artillery_value", c"allies_artillery_icon"),
                (c"allies_total_amount_value", c"allies_total_amount_icon"),
            ],
        ),
    ] {
        let mut totals = [0i32; 4];
        for tag in tags {
            let [inf, cav, art, reserves] = totals.each_mut().map(|v| std::ptr::from_mut(v) as usize);
            COUNT.target().call(m, [std::ptr::from_ref(tag) as usize, inf, cav, art, reserves, dialog + own, dialog + other])?;
        }
        totals[3] = totals.iter().copied().fold(0i32, i32::wrapping_add);
        for ((label, icon), amount) in keys.into_iter().zip(totals) {
            let n = std::ptr::from_ref(&amount) as usize;
            let value = if tags.is_empty() {
                game_string::localized(m, c"ALLY_FORCES_UNKNOWN".as_ptr() as usize)?
            } else {
                game_string::written(m, |s| COMPACT.target().call(m, [s, n, n]))?.1
            };
            forces.push(Force { label, icon, value: text(value)?, tip: formatting::native_trimmed(m, DIALOG_TIP, dialog, label)? });
        }
    }
    for offset in [ALLIES, ENEMIES] {
        m.write(dialog + offset + 8, &0usize.to_le_bytes())?;
        m.write(dialog + offset + 0x14, &0i32.to_le_bytes())?;
    }
    Ok(forces)
}
