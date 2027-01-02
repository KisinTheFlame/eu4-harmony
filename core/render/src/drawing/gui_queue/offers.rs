//! Only the simulation holds diplomatic actions. The GUI owns the windows.
use super::repayment::BASE;
use super::*;
use crate::drawing::{on_sim, wake_main_loop};
use eu4_harmony_core_native::{
    layout::NativeObject,
    objects::{campaign::globals::COUNTRY_MANAGER, Country, DiplomaticAction},
};
use eu4_harmony_core_world::{
    self as game,
    domain::dialogs::{
        offers::{incoming, StagedShownOffer},
        OfferId, Rule, SuccessionWarKey,
    },
    Tag,
};
use std::{cell::Cell, collections::BTreeMap, sync::atomic::AtomicUsize};

mod capture;
mod cta;
mod display;
pub(super) use display::QueuedOffer;
const LIMIT: usize = 1024;
const SIZE: usize = 0x240;
const ICON: GameFunction<5> = GameFunction::at(0x828d20);
const OPEN: GameFunction<2> = GameFunction::at(0x6ecd10);
const CLEAR: GameFunction<1> = GameFunction::at(0xdffcf0);
const REOPEN: GameFunction<1> = GameFunction::at(0x756c30);
const POST_UNIQUE: GameFunction<2> = GameFunction::at(0x14ca210);
const SUCCESSION: usize = 0x1d54a38;
const CTA: usize = 0x1d548f8;
pub(in crate::drawing) use eu4_harmony_core_panels::layout::TRIBUTE;
const ACTIONS: [(usize, Rule); 9] = [
    (0x1d54518, Rule::Ordinary),
    (0x1d545b8, Rule::Object),
    (TRIBUTE, Rule::Tribute),
    (CTA, Rule::Ordinary),
    (0x1d54998, Rule::Action),
    (0x1d54ac8, Rule::Peace),
    (0x1d54cb8, Rule::Restricted),
    (0x1d54d58, Rule::Alliance),
    (0x1d54df8, Rule::Marriage),
];

pub(in crate::drawing) use eu4_harmony_core_panels::HostedDialog;

static HOSTED: Mutex<BTreeMap<usize, HostedDialog>> = Mutex::new(BTreeMap::new());

thread_local! {
    static POLLING:Cell<Option<PollResult>>=const{Cell::new(None)};
}

#[derive(Clone, Copy)]
enum PollResult {
    NoWindow,
    Queued,
    Retry,
}

// The native show call returns no delivery result. Its nested capture
// reports back to this call only, even if showing an offer reenters us.
fn show_polled(show: impl FnOnce() -> Result<()>) -> Result<bool> {
    struct Guard(Option<PollResult>);
    impl Drop for Guard {
        fn drop(&mut self) {
            POLLING.set(self.0);
        }
    }
    let _guard = Guard(POLLING.replace(Some(PollResult::NoWindow)));
    show()?;
    Ok(!matches!(POLLING.get(), Some(PollResult::Retry)))
}

fn handle_once(seen: &Mutex<Handled>, current: Option<Owner>, actor: Tag, address: usize, deliver: impl FnOnce() -> Result<bool>) -> Result<()> {
    let eligible = |seen: &Handled| seen.owner == current && seen.actor == actor && seen.ptrs.len() < LIMIT && !seen.ptrs.contains(&address);
    let pending = eligible(&seen.lock().unwrap());
    if !pending || !deliver()? {
        return Ok(());
    }
    let mut seen = seen.lock().unwrap();
    if eligible(&seen) {
        seen.ptrs.push(address);
    }
    Ok(())
}
pub(in crate::drawing) fn hosted_dialog(at: usize) -> Option<HostedDialog> {
    HOSTED.lock().unwrap_or_else(|e| e.into_inner()).get(&at).copied()
}
pub(in crate::drawing) fn hosted_offer(at: usize) -> Option<OfferId> {
    match hosted_dialog(at)? {
        HostedDialog::Action(key) => Some(key),
        _ => None,
    }
}
struct Entry {
    owner: Owner,
    shown: StagedShownOffer,
}
static ACTIVE: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
struct Handled {
    owner: Option<Owner>,
    actor: Tag,
    ptrs: Vec<usize>,
}
static HANDLED: Mutex<Handled> = Mutex::new(Handled { owner: None, actor: Tag(0), ptrs: Vec::new() });
static PENDING: AtomicUsize = AtomicUsize::new(0);

fn reset() {
    ACTIVE.lock().unwrap().clear();
    HANDLED.lock().unwrap().ptrs.clear();
}
pub(super) fn clear() {
    reset();
    PENDING.store(0, Ordering::Release);
    HOSTED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
pub fn staged_offers() -> Vec<StagedShownOffer> {
    let current = owner();
    visible(&ACTIVE.lock().unwrap(), current)
}
fn visible(entries: &[Entry], current: Option<Owner>) -> Vec<StagedShownOffer> {
    let mut result: Vec<_> = entries.iter().filter(|e| Some(e.owner) == current).map(|e| e.shown.clone()).collect();
    result.sort_by_key(|o| !o.is_icon);
    result
}
pub(in crate::drawing) fn retire(key: OfferId) {
    let current = owner();
    remove(&mut ACTIVE.lock().unwrap(), current, key);
}
fn remove(entries: &mut Vec<Entry>, current: Option<Owner>, key: OfferId) {
    entries.retain(|e| Some(e.owner) != current || e.shown.key != key);
}
pub fn retire_staged_offer(key: OfferId) {
    retire(key);
    enqueue(Item::RetireOffer(key));
    wake_main_loop();
}

fn destroyed(at: usize) {
    let removed = HOSTED.lock().unwrap_or_else(|e| e.into_inner()).remove(&at);
    if let Some(HostedDialog::Action(key)) = removed {
        retire(key);
    }
}
replace_hook! {DESTROY(ctx)=>{destroyed(ctx.rcx);Replace::Original}}
replace_hook! {DESTROY_SW(ctx)=>{destroyed(ctx.rcx);Replace::Original}}

pub(super) fn dismiss(m: &Memory, idler: usize, key: OfferId) -> Result<()> {
    let idler = InGameIdler::from_addr(idler).ok_or("missing offer idler")?;
    if let Some(holder) = idler.message_icon_holder(m)? {
        for icon in holder.icons().read(m, LIMIT)? {
            if let Some(d) = icon.dialog(m)?.filter(|d| hosted_offer(d.addr()) == Some(key)) {
                d.set_done(m, true)?;
                icon.set_done(m, true)?;
            }
        }
    }
    for d in panels::dialogs::open_popup_dialogs(m, idler)? {
        if hosted_offer(d.addr()) == Some(key) {
            d.set_done(m, true)?
        }
    }
    panels::pass::invalidate_projection();
    Ok(())
}
pub(super) fn clear_icons(m: &Memory, idler: usize) -> Result<()> {
    let holder = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
    if holder != 0 {
        CLEAR.call(m, [holder])?;
    }
    Ok(())
}
fn capturing() -> bool {
    on_sim() && panels::uses_ordered_inputs()
}
fn gui() -> bool {
    panels::uses_ordered_inputs() && panels::on_gui_thread()
}
replace_hook! {CLEAR_ICONS(ctx)=>{
    if !capturing(){return Replace::Original}
    reset();
    enqueue(Item::ClearOffers);
    wake_main_loop();
    ctx.rax=0;
    Replace::Return
}}
replace_hook! {REOPEN_HOOK(ctx)=>{
    if panels::ordered_mode()
        && (!on_sim() || WORLD_EXECUTOR.active_context().is_none_or(|c| c.session != crate::drawing::sim_loop::expected_session_id()))
    {
        let m=hooked_memory();
        let w=ctx.rcx;
        if w != 0 && m.ptr(w + World::MAP_MANAGER).is_ok_and(|i| i != 0) {
            PENDING.store(w,Ordering::Release);
            return Replace::Return
        }
    }
    Replace::Original
}}
mid_hook! {POLL(ctx)->Native=0x814187,Skip=0x81436c=>{
    if gui(){return Exit::Skip}
    let m=hooked_memory();
    ctx.rax=m.ptr(m.at(WORLD)).unwrap_or_default();
    Exit::Native
}}

fn accept(m: &Memory, session: usize, action: DiplomaticAction) -> Result<()> {
    let copy = m.call(action.vslot(m, 0xb0)?, &[action.addr()])?;
    if copy == 0 {
        return Err("missing automatic offer copy".into());
    }
    let result = (|| {
        m.write(copy + DiplomaticAction::STATE, &DiplomaticAction::ACCEPTED.to_le_bytes())?;
        let mut unique = 0usize;
        let slot = m.call(m.vslot(copy, DiplomaticAction::MAKE_COMMAND)?, &[copy, &mut unique as *mut usize as usize])?;
        POST_UNIQUE.call(m, [session, slot])?;
        Ok(())
    })();
    m.call(m.vslot(copy, 0)?, &[copy, 1])?;
    result
}

fn unanswered_ids_for(m: &Memory, table: usize, to: Tag) -> Result<Vec<u32>> {
    let Ok(idx) = usize::try_from(to.index()) else { return Ok(Vec::new()) };
    if !to.normal() {
        return Ok(Vec::new());
    }
    let Some(country) = Country::from_addr(m.ptr(table + idx * 8)?) else { return Ok(Vec::new()) };
    let mut ids = Vec::new();
    for a in incoming(m, country)? {
        if a.state(m)? == DiplomaticAction::UNANSWERED {
            ids.push(a.id(m)?);
        }
    }
    Ok(ids)
}

fn poll(m: &Memory, world: usize, session: usize) -> Result<()> {
    let idler = m.ptr(world + World::MAP_MANAGER)?;
    if idler == 0 || m.u8(world + 0x7484)? == 0 {
        return Ok(());
    }
    let cm = m.ptr(m.at(COUNTRY_MANAGER))?;
    let table = m.ptr(cm + 0x118)?;
    let current = owner();
    {
        let mut active_recipients = Vec::new();
        {
            let entries = ACTIVE.lock().unwrap();
            for e in entries.iter().filter(|e| Some(e.owner) == current) {
                if !active_recipients.iter().any(|&(t, _)| t == e.shown.key.to) {
                    active_recipients.push((e.shown.key.to, Vec::new()));
                }
            }
        }
        for (to, ids) in &mut active_recipients {
            *ids = unanswered_ids_for(m, table, *to)?;
        }
        ACTIVE.lock().unwrap().retain(|e| {
            Some(e.owner) == current
                && active_recipients.iter().find(|&&(t, _)| t == e.shown.key.to).is_some_and(|(_, ids)| ids.contains(&e.shown.key.check.id()))
        });
    }
    let player_kind = m.u8(world + World::PLAYER_KIND)?;
    let viewed = player_kind == 7 && m.u8(world + World::IN_VIEW_VALID)? != 0;
    if player_kind == 7 && !viewed {
        return Ok(());
    }
    let actor = Tag(m.u64(world + if viewed { World::IN_VIEW } else { World::PLAYER })?);
    let Ok(actor_idx) = usize::try_from(actor.index()) else {
        return Ok(());
    };
    if !actor.normal() {
        return Ok(());
    }
    let country = Country::from_addr(m.ptr(table + actor_idx * 8)?).ok_or("missing offer recipient")?;
    let live = incoming(m, country)?;
    let todo = {
        let mut seen = HANDLED.lock().unwrap();
        if seen.owner != current || seen.actor != actor {
            *seen = Handled { owner: current, actor, ptrs: Vec::new() }
        }
        seen.ptrs.retain(|p| live.iter().any(|a| a.addr() == *p));
        live.iter().copied().filter(|a| !seen.ptrs.contains(&a.addr())).collect::<Vec<_>>()
    };
    for a in todo {
        if !incoming(m, country)?.iter().any(|p| p.addr() == a.addr()) || !a.needs_answer(m)? {
            continue;
        }
        handle_once(&HANDLED, current, actor, a.addr(), || {
            if m.call(a.vslot(m, 0xf0)?, &[a.addr()])? as u8 != 0 {
                accept(m, session, a)?;
                return Ok(true);
            }
            let delivered = show_polled(|| m.call(a.vslot(m, 0xd8)?, &[a.addr(), idler]).map(drop))?;
            wake_main_loop();
            Ok(delivered)
        })?;
    }
    Ok(())
}
pub(in crate::drawing) fn flush_and_poll(m: &Memory, world: usize, session: usize) {
    if world == 0 || session == 0 || !capturing() {
        return;
    }
    if PENDING.compare_exchange(world, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        let _ = REOPEN.call(m, [world]);
        wake_main_loop();
    }
    if let Err(e) = poll(m, world, session) {
        log_once!("drawing: cannot poll offers: {e}");
    }
}

pub(super) fn points() -> Vec<Point> {
    let mut p = vec![
        Point::replace_hook(REOPEN, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "reopen pending succession wars", &REOPEN_HOOK),
        Point::keep(0x81d8c3, "e8 68 93 f3 ff", "map manager reopens succession wars"),
        Point::mid_hook(0x814180, "48 8b 05 f1 bc b2 01", "poll player offers on simulation", &POLL).uses(&[WORLD]),
        Point::keep(0x814187, "80 b8 84 74 00 00 00 0f 84 d8 01 00 00", "native player offer poll guard").uses(&[0x7484]),
        Point::keep(0x81436c, "44 0f b6 a5 38 02 00 00", "continue after offer poll"),
        Point::keep(POST_UNIQUE, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 57 48 83 ec 20", "post command from unique pointer"),
        Point::keep(0x8142b2, "ff 90 f0 00 00 00", "automatic offer acceptance check").uses(&[0xf0]),
        Point::keep(0x8142e8, "ff 90 b0 00 00 00", "copy action for automatic acceptance").uses(&[0xb0]),
        Point::keep(0x8142c6, "ff 90 d8 00 00 00", "show incoming action").uses(&[0xd8]),
        Point::replace_hook(CLEAR, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "clear diplomatic message icons on GUI thread", &CLEAR_ICONS),
        Point::replace_hook(0x10669d0, "40 53 48 83 ec 20 48 8b d9 48 8d 05 38 db ce 00", "retire hosted diplomacy dialog", &DESTROY),
        Point::replace_hook(0x106fc20, "48 89 5c 24 08 57 48 83 ec 20 48 8d 05 c7 8d c4 00", "retire succession choice", &DESTROY_SW),
    ];
    p.extend(capture::points());
    p.extend(display::points());
    p.extend(cta::points());
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icons_precede_dialogs_and_retirement_is_scoped_to_the_world() {
        let owner = Owner { session: SessionId::FIRST, incarnation: WorldIncarnation::new(1) };
        let previous = Owner { session: owner.session.next(), ..owner };
        let entry = |owner, id, is_icon| Entry {
            owner,
            shown: StagedShownOffer {
                key: OfferId::new(id, Tag(3), Tag(4), 1000, 0x294d, Rule::Ordinary),
                title: String::new(),
                description: String::new(),
                is_icon,
            },
        };
        let mut items = vec![entry(owner, 1, false), entry(previous, 2, true), entry(owner, 2, true), entry(owner, 3, true)];
        let ids = |items: &[Entry], o| visible(items, Some(o)).iter().map(|v| v.key.check.id()).collect::<Vec<_>>();
        assert_eq!(ids(&items, owner), [2, 3, 1]);
        let key = items[2].shown.key;
        remove(&mut items, Some(owner), key);
        assert_eq!(ids(&items, owner), [3, 1]);
        assert_eq!(ids(&items, previous), [2]);
    }
}
