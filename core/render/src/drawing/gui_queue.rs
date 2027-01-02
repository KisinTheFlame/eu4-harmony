//! A GUI pass takes ownership without requesting exclusive world access.
//! Never call game code (including destructors) under the queue mutex.
use super::{panels, WORLD_EXECUTOR};
use eu4_harmony_core_base::Result;
#[cfg(feature = "dev")]
use eu4_harmony_core_native::probes::{self, Boundary};
use eu4_harmony_core_native::{
    game_heap, game_string, hooked_memory,
    memory::Memory,
    objects::{
        campaign::{functions::QUEUE_POPUP, globals::WORLD},
        GuiDialog, InGameIdler, World,
    },
    points::{GameFunction, Point},
};
#[cfg(test)]
use panels::{SessionId, WorldIncarnation};

use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
};

pub(in crate::drawing) mod age;
mod combat;
mod controls;
mod customize;
mod native;
mod pinned;
mod refresh;
pub(super) use native::{try_queue_event, WORLD_EVENT_WINDOW_OPEN};
pub(super) mod edits;
pub(super) mod effects;
mod evaluate;
pub(super) mod events;
pub(super) mod messages;
pub(super) mod offers;
mod repayment;
pub(super) mod settings;
pub(super) mod shields;
pub(super) mod stored;

const MAX_GUI_QUEUE_ITEMS: usize = 256;
// Notices use the ordinary limit. Leave room for offers and stop starting
// batches at the high water mark. Questions already being generated must
// still be admitted, since their simulation state may already be pending.
const MODAL_THRESHOLD: usize = MAX_GUI_QUEUE_ITEMS + 1024;
static CACHE_TRIM_REQUESTED: AtomicBool = AtomicBool::new(false);
static SOUNDS: Mutex<Queue<super::audio::QueuedSound>> = Mutex::new(Queue(VecDeque::new()));

pub(super) fn sound(item: super::audio::QueuedSound) {
    let key = owner();
    let mut queue = SOUNDS.lock().unwrap();
    if queue.0.len() < 64 {
        let _ = queue.push(key, item);
    }
}

static QUEUE: Mutex<Queue<Item>> = Mutex::new(Queue(VecDeque::new()));
static NEXT_SIM_DISPATCH_BATCH_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) fn next_sim_dispatch_batch_seq() -> u64 {
    NEXT_SIM_DISPATCH_BATCH_SEQ.fetch_add(1, Ordering::Relaxed)
}

type StagedSimDispatch = Vec<(Owner, Box<messages::DispatchedMessage>)>;

thread_local! {
    static SIM_DISPATCH_BATCH: std::cell::RefCell<Option<StagedSimDispatch>> =
        const { std::cell::RefCell::new(None) };
}

fn try_stage_sim_dispatch(
    context: Option<Owner>,
    item: Box<messages::DispatchedMessage>,
) -> std::result::Result<(), (Option<Owner>, Box<messages::DispatchedMessage>)> {
    if !super::on_sim() {
        return Err((context, item));
    }
    SIM_DISPATCH_BATCH.with_borrow_mut(|slot| match (slot.as_mut(), context) {
        (Some(batch), Some(key)) => {
            batch.push((key, item));
            Ok(())
        }
        (Some(_), None) => Ok(()),
        (None, _) => Err((context, item)),
    })
}

/// Commits all messages dispatched during one `CSession::Update` tick
/// atomically so a concurrent 60 Hz GUI pass never drains half a day's
/// `message_list` mid-tick.
pub(super) fn with_atomic_sim_batch<R>(run: impl FnOnce() -> R) -> R {
    if !super::on_sim() || SIM_DISPATCH_BATCH.with_borrow(Option::is_some) {
        return run();
    }
    struct FlushGuard;
    impl Drop for FlushGuard {
        fn drop(&mut self) {
            let Some(staged) = SIM_DISPATCH_BATCH.with_borrow_mut(Option::take) else { return };
            if staged.is_empty() {
                return;
            }
            let active = owner();
            let batch_seq = next_sim_dispatch_batch_seq();
            let m = hooked_memory();
            let post_batch_date = (m.base != 0).then(|| World::current(&m).ok().flatten().and_then(|w| w.date(&m).ok())).flatten();
            let mut rejected = Vec::new();
            let mut pushed = false;
            {
                let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                for (key, mut msg) in staged {
                    let sync_date = post_batch_date.unwrap_or_else(|| msg.sync_date());
                    msg.set_batch(batch_seq, sync_date);
                    if active != Some(key) {
                        rejected.push(Item::Dispatch(msg));
                    } else if let Some(item) = queue.push(Some(key), Item::Dispatch(msg)) {
                        rejected.push(item);
                    } else {
                        pushed = true;
                    }
                }
            }
            drop(rejected);
            if pushed {
                super::wake_main_loop();
            }
        }
    }
    SIM_DISPATCH_BATCH.with_borrow_mut(|slot| *slot = Some(Vec::new()));
    let _guard = FlushGuard;
    run()
}

use super::publication::ActionOwner as Owner;
fn owner() -> Option<Owner> {
    WORLD_EXECUTOR.active_context().map(|ctx| Owner { session: ctx.session, incarnation: ctx.incarnation })
}
struct Queue<T>(VecDeque<(Owner, T)>);
impl<T> Queue<T> {
    fn push(&mut self, context: Option<Owner>, item: T) -> Option<T> {
        if self.0.len() < MAX_GUI_QUEUE_ITEMS {
            if let Some(key) = context {
                self.0.push_back((key, item));
                return None;
            }
        }
        Some(item)
    }
    fn take(&mut self) -> Self {
        Self(std::mem::take(&mut self.0))
    }
    fn deliver(self, current: impl FnMut() -> Option<Owner>, show: impl FnMut(Owner, T)) {
        self.deliver_matching(current, |now, key, _| now == key, show);
    }
    fn deliver_matching(
        self,
        mut current: impl FnMut() -> Option<Owner>,
        mut matches_owner: impl FnMut(Owner, Owner, &T) -> bool,
        mut show: impl FnMut(Owner, T),
    ) {
        for (key, item) in self.0 {
            if let Some(now) = current() {
                if matches_owner(now, key, &item) {
                    show(key, item);
                }
            }
        }
    }
}
enum Item {
    DiplomacyOffer(Box<offers::QueuedOffer>),
    RetireOffer(eu4_harmony_core_world::domain::dialogs::OfferId),
    ClearOffers,
    Event(events::Window),
    Dispatch(Box<messages::DispatchedMessage>),
    SaveError(u32),
    PostSave(usize),
    Message { title: Vec<u8>, description: Vec<u8>, flag: u8, action: Option<stored::StoredActionHandle> },
    Age(age::Window),
    Loan(repayment::Window),
    CustomizeCountry(customize::Request),
    RefreshCountry,
}
impl Item {
    /// Teardown and world-wide invalidations queued right before a controller
    /// or country-tag switch (`0x779330`, `0x2b91b0`) must still execute on the
    /// GUI thread after `SessionId` advances within the same `WorldIncarnation`.
    fn crosses_session_within_incarnation(&self) -> bool {
        matches!(self, Self::ClearOffers | Self::RetireOffer(_) | Self::RefreshCountry)
    }
}
impl Queue<Item> {
    fn pressured(&self) -> bool {
        self.0.len() >= MODAL_THRESHOLD
    }

    fn mandatory(&mut self, key: Owner, item: Item) {
        self.0.push_back((key, item));
    }
}

pub(super) fn backpressure() -> bool {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner()).pressured()
}

fn enqueue(item: Item) {
    if let Some(key) = owner() {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).mandatory(key, item);
    }
}
pub(super) fn save_error(code: u32) {
    enqueue(Item::SaveError(code))
}
pub(super) fn post_save(interface: usize) {
    if interface != 0 {
        enqueue(Item::PostSave(interface))
    }
}
pub(super) fn request_cache_trim() {
    CACHE_TRIM_REQUESTED.store(true, Ordering::Release);
}
static PANEL_PASS_REQUESTED: AtomicBool = AtomicBool::new(false);
pub(super) fn request_panel_pass() {
    PANEL_PASS_REQUESTED.store(true, Ordering::Release);
}
/// Presentation only. Even a repeated publication can have new windows.
pub(super) fn needs_gui_pass() -> bool {
    CACHE_TRIM_REQUESTED.load(Ordering::Acquire)
        || PANEL_PASS_REQUESTED.load(Ordering::Acquire)
        || !SOUNDS.lock().unwrap().0.is_empty()
        || !QUEUE.lock().unwrap_or_else(|e| e.into_inner()).0.is_empty()
}
/// Earliest simulation date among pending `Item::Dispatch` messages still
/// waiting in the GUI queue for the active world owner, if any.
pub(super) fn earliest_pending_dispatch_date() -> Option<i32> {
    let current = owner()?;
    QUEUE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .0
        .iter()
        .filter(|(key, _)| *key == current)
        .filter_map(|(_, item)| match item {
            Item::Dispatch(msg) => Some(msg.sync_date()),
            _ => None,
        })
        .min()
}

pub(super) fn clear() {
    SOUNDS.lock().unwrap().0.clear();
    super::audio::reset();
    super::idler_gui::reset_message_icon_sync();
    CACHE_TRIM_REQUESTED.store(false, Ordering::Release);
    PANEL_PASS_REQUESTED.store(false, Ordering::Release);
    let retired = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if retired.pressured() {
        WORLD_EXECUTOR.capacity_released();
    }
    drop(retired);
    offers::clear();
    events::clear();
    controls::clear();
    edits::clear();
    stored::clear();
}
// Only a post-save update carries an interface address.
pub(super) fn replace_idler(old: usize, new: usize) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let pressured = queue.pressured();
    queue.0.retain_mut(|(_, item)| {
        if let Item::PostSave(at) = item {
            if *at == old {
                *at = new;
                return new != 0;
            }
        }
        true
    });
    if pressured && !queue.pressured() {
        drop(queue);
        WORLD_EXECUTOR.capacity_released();
    }
}
pub(super) fn drain(m: &Memory, idler: usize) {
    if !super::on_main() || !panels::uses_ordered_inputs() {
        return;
    }
    if CACHE_TRIM_REQUESTED.swap(false, Ordering::AcqRel) {
        trim(m);
    }
    let panel_pass_requested = PANEL_PASS_REQUESTED.swap(false, Ordering::AcqRel);
    let sounds = SOUNDS.lock().unwrap().take();
    sounds.deliver(owner, |_, item| {
        if let Err(e) = item.play(m) {
            log_once!("drawing: could not play a queued sound: {e}");
        }
    });
    let batch = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if batch.pressured() {
        WORLD_EXECUTOR.capacity_released();
    }
    let mut changed = false;
    batch.deliver_matching(
        owner,
        |now, key, item| now == key || (item.crosses_session_within_incarnation() && now.incarnation == key.incarnation),
        |key, item| {
            if idler == 0 || m.u8(idler + InGameIdler::RETURN) != Ok(0) {
                return;
            }
            let result = match item {
                Item::DiplomacyOffer(offer) => offer.show(m, idler),
                Item::ClearOffers => offers::clear_icons(m, idler),
                Item::RetireOffer(id) => offers::dismiss(m, idler, id),
                Item::PostSave(interface) => {
                    if interface == idler {
                        native::finish_save(m, idler, || owner() == Some(key));
                    }
                    Ok(())
                }
                Item::Event(window) => window.show(m, idler),
                Item::Dispatch(message) => {
                    if let Ok(true) = super::idler_gui::advance_message_icons_before_dispatch(m, idler, message.sync_date(), message.batch_seq()) {
                        changed = true;
                    }
                    message.show(m, idler)
                }
                Item::SaveError(code) => notice(m, idler, code),
                Item::Message { title, description, flag, action } => message(m, idler, &title, &description, flag, action),
                Item::Age(age) => age.show(m, idler),
                Item::Loan(loan) => loan.show(m, idler),
                Item::CustomizeCountry(request) => request.show(),
                Item::RefreshCountry => refresh::refresh(m, idler),
            };
            match result {
                Ok(()) => changed = true,
                Err(e) => {
                    log_once!("drawing: window unavailable: {e}");
                }
            }
        },
    );
    if changed || panel_pass_requested {
        panels::scene_changed();
        panels::pass::invalidate_projection();
    }
}

const USAGE: usize = 0x14e4570;
const TRIM: GameFunction<0> = GameFunction::at(0x14e6170);
pub(super) fn trim(m: &Memory) {
    // The result is in XMM0.
    let usage: unsafe extern "C" fn() -> f32 = unsafe { std::mem::transmute(m.at(USAGE)) };
    if unsafe { usage() } > 1_468_006.4_f32 {
        let _ = TRIM.call(m, []);
    }
}

const NOTICE: GameFunction<4> = GameFunction::at(0x11bde30);
pub(super) use eu4_harmony_core_panels::layout::MAKE;

#[cfg(feature = "dev")]
replace_hook! {
    MAKE_WINDOW_HOOK(_ctx) => {
        probes::thread_boundary(Boundary::SimDialogConstruct);
        Replace::Original
    }
}
const TEXT: GameFunction<3> = GameFunction::at(0x152ad90);
const TEMPLATE: usize = 0x1fd6768;
pub(in crate::drawing) use eu4_harmony_core_panels::layout::NOTICE_TABLE;
pub(in crate::drawing) use eu4_harmony_core_panels::layout::TABLE;
const FLAG: usize = 0x1b8;
const TEXT_BOX: usize = 0x98;
const CLONE: GameFunction<2> = GameFunction::at(native::MESSAGE_ACTION_CLONE);

// Both the caller and the constructor own independent copies. A small
// callable can point inside its own storage, so never move that storage.
#[repr(align(16))]
#[derive(Default)]
struct Storage([usize; 8]);
struct Action {
    storage: std::ptr::NonNull<Storage>,
    destroy: fn(usize),
}
// SAFETY: `Action` exclusively owns its heap-allocated `Storage` and accesses
// it only through `&mut self` at creation, simulation execution, and `Drop`.
unsafe impl Send for Action {}
impl Action {
    fn new(destroy: fn(usize)) -> Self {
        let storage = Box::into_raw(Box::default());
        Self { storage: std::ptr::NonNull::new(storage).expect("non-null box"), destroy }
    }
    fn addr(&mut self) -> usize {
        self.storage.as_ptr() as usize
    }
}
impl Drop for Action {
    fn drop(&mut self) {
        (self.destroy)(self.addr());
        drop(unsafe { Box::from_raw(self.storage.as_ptr()) });
    }
}
replace_hook! {
    COUNTRY_MESSAGE(ctx) => {
        if !super::on_sim_work() || !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        let m = eu4_harmony_core_native::hooked_memory();
        if let Err(e) = country_message(&m, ctx.rcx, ctx.rdx, ctx.r8 as u8, ctx.r9) {
            log_once!("drawing: country message unavailable: {e}");
        }
        Replace::Return
    }
}

fn country_message(m: &Memory, title: usize, description: usize, flag: u8, source: usize) -> Result<()> {
    if crate::drawing::on_sim() {
        stored::drain();
    }
    let Some(world) = World::current(m)? else { return Ok(()) };
    if world.map_manager(m)?.is_none() {
        return Ok(());
    }
    let action = if m.ptr(source + 0x38)? != 0 {
        let mut action = Action::new(pinned::destroy_game_action);
        CLONE.call(m, [action.addr(), source])?;
        Some(stored::country(action)?)
    } else {
        None
    };
    enqueue(Item::Message { title: game_string::read(m, title)?, description: game_string::read(m, description)?, flag, action });
    Ok(())
}

pub(super) use eu4_harmony_core_panels::gui_queue::construct;
fn message(m: &Memory, idler: usize, title: &[u8], description: &[u8], flag: u8, action: Option<stored::StoredActionHandle>) -> Result<()> {
    let mut agree = Storage::default();
    let mut empty = Storage::default();
    construct(
        m,
        idler,
        0x1c0,
        |at| MAKE.call(m, [at, idler, m.at(TEMPLATE), agree.0.as_mut_ptr() as usize, empty.0.as_mut_ptr() as usize]),
        |at| {
            m.write(at, &m.at(TABLE).to_le_bytes())?;
            m.write(at + FLAG, &[flag])?;
            if let Some(handle) = action {
                stored::bind_country(at, handle)?;
            }
            let window = m.ptr(at + GuiDialog::WINDOW)?;
            for (key, value) in [(c"Title", title), (c"Description", description)] {
                let field = m.call(m.vslot(window, TEXT_BOX)?, &[window, key.as_ptr() as usize])?;
                if field != 0 {
                    game_string::with_string(m, value, |s| TEXT.call(m, [field, s, 0]))?;
                }
            }
            Ok(())
        },
    )
}

fn notice(m: &Memory, idler: usize, code: u32) -> Result<()> {
    let title = if (1..=4).contains(&code) { c"CLOUDSAVE_ERROR_TITLE" } else { c"SAVEGAME_ERROR_WRITING" };
    let body = match code {
        1 => c"CLOUDSAVE_FILENAMEINVALID",
        2 => c"CLOUDSAVE_USERTHROTTLED",
        3 => c"CLOUDSAVE_FILESIZETOOLARGE",
        4 => c"CLOUDSAVE_ERROR_TITLE",
        _ => c"SAVEGAME_ERROR_WRITING_UNKNOWN",
    };
    game_string::with_output(m, |t| {
        game_string::localize_into(m, t, title.as_ptr() as usize, 0, 0)?;
        game_string::with_output(m, |b| {
            game_string::localize_into(m, b, body.as_ptr() as usize, 0, 0)?;
            construct(m, idler, 0x1c0, |at| NOTICE.call(m, [at, idler, t, b]), |_| Ok(()))
        })
    })
}

// The constructor posts a pause after filling the window. Use the same
// ordered input as the time controls before returning from the constructor.
mid_hook! {
    NOTICE_PAUSE(ctx) -> Native = 0x11bdfba, Done = 0x11be077 => {
        if panels::uses_ordered_inputs() && panels::on_gui_thread() {
            if let Some(root) = panels::ordered_root()
                .filter(|_| panels::with_interface_session(|p| p.player().has_player, || false) == Some(true))
            {
                if let Err(e) =
                    panels::submit_input(root, panels::InputPayload::Pause(panels::PauseInput::SetPlayerPaused(true)))
                {
                    log_once!("drawing: notice pause refused: {e}");
                }
            }
            Exit::Done
        } else {
            let m = hooked_memory();
            ctx.rax = m.ptr(m.at(WORLD)).unwrap_or_default();
            Exit::Native
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    let mut points = native::points();
    points.extend(gui_points());
    points
}

// The crossing audit compares function entries with the enclosing function
// and checks instruction ranges against the actual stack address.
pub(super) fn guarded_ranges() -> impl Iterator<Item = (u32, u32)> {
    use eu4_harmony_core_native::points::{Action, Place};
    native::guarded_ranges().iter().copied().chain(gui_points().into_iter().filter_map(|point| {
        let (Place::Rva(start), Action::Jump { .. }) = (point.place, point.action) else { return None };
        let end = if start == customize::CREATE_START { customize::CREATE_RESUME } else { start + point.bytes.split_ascii_whitespace().count() };
        Some((start as u32, end as u32))
    }))
}

pub(super) fn guarded_rvas() -> impl Iterator<Item = u32> {
    use eu4_harmony_core_native::points::{Action, Place};
    native::guarded_rvas().into_iter().chain(gui_points().into_iter().filter_map(|point| match (point.place, point.action) {
        (Place::Rva(rva), Action::Replace { .. } | Action::Observe { .. }) => Some(rva as u32),
        _ => None,
    }))
}

fn gui_points() -> Vec<Point> {
    let mut points = vec![
        #[cfg(feature = "dev")]
        Point::replace_hook(MAKE, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 48 83 ec 20", "Create a window", &MAKE_WINDOW_HOOK),
        #[cfg(not(feature = "dev"))]
        Point::keep(MAKE, "48 89 5c 24 18", "Create a window"),
        Point::replace_hook(0xe428b0, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Show a country message", &COUNTRY_MESSAGE),
        Point::keep(USAGE, "48 83 ec 78 ff 15 be 21 68 00", "Read cache usage"),
        Point::keep(TRIM, "48 83 ec 28 48 8b 0d 3d 33 e6 00", "Trim caches"),
        Point::keep(0x1dc19a4, "33 33 b3 49", "Monthly cache limit"),
        Point::keep(NOTICE, "48 89 5c 24 10 48 89 74 24 18", "Construct a modal notice"),
        Point::keep(0x5cb1ca, "b9 c0 01 00 00", "Notice storage").uses(&[0x1c0]),
        Point::keep(0x11bdef8, "48 8d 05 29 7b ba 00 48 89 06", "Notice table").uses(&[NOTICE_TABLE]),
        Point::method(NOTICE_TABLE, 0, 0x838b50, "Release a notice"),
        Point::mid_hook(0x11bdfb3, "48 8b 05 be 1e 18 01", "Order a notice pause", &NOTICE_PAUSE).uses(&[WORLD]),
        Point::keep(0x11bdfba, "80 b8 84 74 00 00 00 0f 84 b0 00 00 00", "Native notice pause guard"),
        Point::keep(0x11be077, "48 8b c6 4c 8d 9c 24 e0 00 00 00", "Return the completed notice"),
        Point::keep(TEXT, "48 89 5c 24 08 48 89 74 24 10", "Set window text"),
        Point::keep(0xe42920, "4c 8d 05 41 3e 19 01 48 8b 97 00 1e 00 00", "Country message template").uses(&[TEMPLATE, World::MAP_MANAGER]),
        Point::keep(
            0xe42937,
            "48 8d 05 6a 82 ee 00 48 89 03 40 88 ab b8 01 00 00 48 8b 4b 08 48 8b 01 48 8d 15 c6 ea e7 00 ff 90 98 00 00 00",
            "Country message fields",
        )
        .uses(&[TABLE, FLAG, GuiDialog::WINDOW, TEXT_BOX]),
        Point::method(TABLE, 0, 0x838b50, "Release country message"),
    ];
    points.extend(events::points());
    points.extend(controls::points());
    points.extend(customize::points());
    points.extend(refresh::points());
    points.extend(evaluate::points());
    points.extend(messages::points());
    points.extend(stored::points());
    points.extend(settings::points());
    points.extend(effects::points());
    points.extend(edits::points());
    points.extend(combat::points());
    points.extend(age::points());
    points.extend(offers::points());
    points.extend(repayment::points());
    points.extend(shields::points());
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_rejects_stale_and_excess_and_releases_owned_values() {
        use std::sync::Arc;
        let a = Owner { session: SessionId::FIRST, incarnation: WorldIncarnation::new(1) };
        let count = Arc::new(());
        let mut q = Queue(VecDeque::new());
        for key in [None, Some(Owner { session: a.session.next(), ..a }), Some(Owner { incarnation: a.incarnation.next(), ..a })] {
            q.push(key, (0, count.clone()));
        }
        for i in 1..=MAX_GUI_QUEUE_ITEMS {
            q.push(Some(a), (i, count.clone()));
        }
        assert_eq!(Arc::strong_count(&count), 1 + MAX_GUI_QUEUE_ITEMS);
        let mut shown = Vec::new();
        q.take().deliver(|| Some(a), |_, (n, _)| shown.push(n));
        assert_eq!(shown, (1..=MAX_GUI_QUEUE_ITEMS - 2).collect::<Vec<_>>());
        assert_eq!(Arc::strong_count(&count), 1);
        q.push(Some(a), (1, count.clone()));
        drop(q.take());
        assert_eq!(Arc::strong_count(&count), 1);
    }

    #[test]
    fn incarnation_scoped_items_survive_player_session_switches_but_not_world_resets() {
        let before_switch = Owner { session: SessionId::FIRST, incarnation: WorldIncarnation::new(1) };
        let after_tag_switch = Owner { session: before_switch.session.next(), incarnation: before_switch.incarnation };
        let after_world_reset = Owner { session: after_tag_switch.session.next(), incarnation: before_switch.incarnation.next() };
        let offer_id = eu4_harmony_core_world::domain::dialogs::OfferId::new(
            7,
            eu4_harmony_core_world::Tag(3),
            eu4_harmony_core_world::Tag(4),
            1000,
            0x294d,
            eu4_harmony_core_world::domain::dialogs::Rule::Ordinary,
        );
        let sample = || {
            let mut q = Queue(VecDeque::new());
            q.mandatory(before_switch, Item::ClearOffers);
            q.mandatory(before_switch, Item::RetireOffer(offer_id));
            q.mandatory(before_switch, Item::RefreshCountry);
            q.mandatory(before_switch, Item::SaveError(1));
            q
        };

        let mut delivered_after_tag = Vec::new();
        sample().take().deliver_matching(
            || Some(after_tag_switch),
            |now, key, item| now == key || (item.crosses_session_within_incarnation() && now.incarnation == key.incarnation),
            |_, item| delivered_after_tag.push(matches!(item, Item::ClearOffers | Item::RetireOffer(_) | Item::RefreshCountry)),
        );
        assert_eq!(delivered_after_tag, vec![true, true, true]);

        let mut delivered_after_reset = 0usize;
        sample().take().deliver_matching(
            || Some(after_world_reset),
            |now, key, item| now == key || (item.crosses_session_within_incarnation() && now.incarnation == key.incarnation),
            |_, _| delivered_after_reset += 1,
        );
        assert_eq!(delivered_after_reset, 0);
    }
}
