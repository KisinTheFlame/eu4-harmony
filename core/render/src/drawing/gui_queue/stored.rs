//! A binding and any admitted clicks share only a numeric identity.
//! The last reference queues retirement even if the input never runs.
use super::*;
use crate::drawing::publication::{GuiActionInput, InputPayload, PublicationRoot};
use eu4_harmony_core_native::hooks::Call;
use panels::{DisplayedObjectId, HostWindowId};
use std::{collections::BTreeMap, sync::atomic::AtomicU64};

const MAX_STORED_ACTIONS: usize = 1024;
const CLICKABLE: usize = 0x1cc1ca0;
const LOG_ACTION: usize = 0x90;
const IMPLEMENTATION: usize = 0x38;
use crate::drawing::publication::ActionKey as Key;
pub use crate::drawing::publication::StoredActionId;
pub(super) struct StoredActionHandle {
    root: PublicationRoot,
    id: StoredActionId,
}
enum Stored {
    Country(Action),
    Message(pinned::PinnedMessage),
}
static ACTIONS: Mutex<BTreeMap<Key, Stored>> = Mutex::new(BTreeMap::new());

type Bindings<T> = Mutex<BTreeMap<T, StoredActionHandle>>;
static COUNTRY: Bindings<HostWindowId> = Mutex::new(BTreeMap::new());
static POPUP_ACTIONS: Bindings<HostWindowId> = Mutex::new(BTreeMap::new());
static LOG_ACTIONS: Bindings<DisplayedObjectId> = Mutex::new(BTreeMap::new());

fn register(root: PublicationRoot, value: Stored) -> Result<StoredActionHandle> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let key = Key { owner: Owner { session: root.session, incarnation: root.incarnation }, serial: NEXT.fetch_add(1, Ordering::Relaxed) };
    let mut actions = ACTIONS.lock().unwrap();
    if actions.len() >= MAX_STORED_ACTIONS {
        return Err("message action capacity reached".into());
    }
    actions.insert(key, value);
    Ok(StoredActionHandle { root, id: StoredActionId::new(key) })
}
fn current() -> Result<PublicationRoot> {
    WORLD_EXECUTOR.active_context().map(|c| c.root()).ok_or_else(|| "missing action owner".into())
}
pub(super) fn country(action: Action) -> Result<StoredActionHandle> {
    register(current()?, Stored::Country(action))
}
pub(super) fn message(action: pinned::PinnedMessage) -> Result<StoredActionHandle> {
    register(current()?, Stored::Message(action))
}
pub(in crate::drawing) fn drain() {
    let retired = StoredActionId::take_retired();
    for key in retired {
        let old = ACTIONS.lock().unwrap().remove(&key);
        drop(old);
    }
}
pub(super) fn clear() {
    COUNTRY.lock().unwrap().clear();
    POPUP_ACTIONS.lock().unwrap().clear();
    LOG_ACTIONS.lock().unwrap().clear();
    drain();
    let old = std::mem::take(&mut *ACTIONS.lock().unwrap());
    drop(old);
}
pub(super) fn bind_country(at: usize, handle: StoredActionHandle) -> Result<()> {
    if !panels::ordered_root().is_some_and(|r| r.same_context(&handle.root)) {
        return Err("expired country message".into());
    }
    COUNTRY.lock().unwrap().insert(HostWindowId::from_addr(at), handle);
    Ok(())
}
pub(super) fn bind_window(at: usize, handle: StoredActionHandle) {
    POPUP_ACTIONS.lock().unwrap().insert(HostWindowId::from_addr(at), handle);
}
pub(super) fn forget_window(id: HostWindowId) {
    POPUP_ACTIONS.lock().unwrap().remove(&id);
}
pub(super) fn window_has_action(id: HostWindowId) -> bool {
    POPUP_ACTIONS.lock().unwrap().contains_key(&id)
}
pub(in crate::drawing) fn trigger_window(window: HostWindowId) -> bool {
    let bound = POPUP_ACTIONS.lock().unwrap().get(&window).map(|h| (h.root, h.id.clone()));
    if let Some((root, id)) = bound {
        submit(root, GuiActionInput::MessagePopup { id, window });
        true
    } else {
        false
    }
}
pub(in crate::drawing) fn live(window: HostWindowId, root: PublicationRoot) -> bool {
    POPUP_ACTIONS.lock().unwrap().get(&window).is_some_and(|h| h.root.same_context(&root))
}
fn forget_country(at: usize) {
    COUNTRY.lock().unwrap().remove(&HostWindowId::from_addr(at));
}
fn before_country_message_destroy(call: &mut Call) {
    forget_country(call.arg(0));
}
fn forget_log(at: usize) {
    LOG_ACTIONS.lock().unwrap().remove(&DisplayedObjectId::from_addr(at));
}
fn before_log_entry_destroy(call: &mut Call) {
    forget_log(call.arg(0));
}

pub(super) fn detach_log(m: &Memory, ptr: usize) -> Result<()> {
    if ptr != 0 && m.ptr(ptr)? == m.at(CLICKABLE) && m.ptr(ptr + LOG_ACTION + IMPLEMENTATION)? != 0 {
        let handle = message(messages::copy(m, ptr, Some(ptr + LOG_ACTION)))?;
        pinned::destroy_game_action(ptr + LOG_ACTION);
        m.write(ptr + LOG_ACTION + IMPLEMENTATION, &0usize.to_le_bytes())?;
        LOG_ACTIONS.lock().unwrap().insert(DisplayedObjectId::from_addr(ptr), handle);
    }
    Ok(())
}
fn submit(root: PublicationRoot, input: GuiActionInput) {
    if panels::ordered_root().is_some_and(|r| r.same_context(&root)) {
        if let Err(e) = panels::submit_input(root, InputPayload::StoredGuiAction(input)) {
            log_once!("drawing: message action refused: {e}");
        }
    }
}
pub(in crate::drawing) fn accept_country_message(m: &Memory, at: usize) -> Result<()> {
    let handle = COUNTRY.lock().unwrap().remove(&HostWindowId::from_addr(at));
    if let Some(h) = handle {
        submit(h.root, GuiActionInput::CountryMessage { id: h.id });
    }
    m.write(at + 0x114, &[1])?;
    Ok(())
}
fn should_intercept_country_agree(m: &Memory, at: usize) -> bool {
    m.ptr(at) == Ok(m.at(TABLE)) && !eu4_harmony_core_native::objects::GuiDialog::from_addr(at).is_some_and(|d| panels::map_prompts::is_managed_dialog(m, d))
}
replace_hook! {
    AGREE(ctx) => {
        let m = hooked_memory();
        if !settings::ordered() || !should_intercept_country_agree(&m, ctx.rcx) {
            return Replace::Original;
        }
        let _ = accept_country_message(&m, ctx.rcx);
        Replace::Return
    }
}
replace_hook! {
    TRAVEL(ctx) => {
        if !settings::ordered() {
            return Replace::Original;
        }
        let window = HostWindowId::from_addr(ctx.rcx);
        let bound = POPUP_ACTIONS.lock().unwrap().get(&window).map(|h| (h.root, h.id.clone()));
        if let Some((root, id)) = bound {
            submit(root, GuiActionInput::MessagePopup { id, window });
        } else if hooked_memory().ptr(ctx.rcx + 0x300).is_ok_and(|p| p != 0) {
            return Replace::Original;
        }
        Replace::Return
    }
}
replace_hook! {
    LOG_CLICK(ctx) => {
        if !settings::ordered() {
            return Replace::Original;
        }
        let bound = LOG_ACTIONS.lock().unwrap().get(&DisplayedObjectId::from_addr(ctx.rcx)).map(|h| (h.root, h.id.clone()));
        if let Some((root, id)) = bound {
            submit(root, GuiActionInput::MessageLog { id });
        } else if hooked_memory().ptr(ctx.rcx + LOG_ACTION + IMPLEMENTATION).is_ok_and(|p| p != 0) {
            return Replace::Original;
        }
        Replace::Return
    }
}

pub(in crate::drawing) fn execute(m: &Memory, idler: usize, input: GuiActionInput) -> Result<effects::Outcome> {
    let (id, window) = match input {
        GuiActionInput::CountryMessage { id } => {
            let key = id.key();
            if Some(key.owner) != owner() {
                return Err("expired country action".into());
            }
            let value = ACTIONS.lock().unwrap().remove(&key);
            let Some(Stored::Country(mut action)) = value else { return Err("missing country action".into()) };
            let object = m.ptr(action.addr() + IMPLEMENTATION)?;
            if object != 0 {
                return effects::invoke_country(m, idler, object);
            }
            return Ok(effects::result(None, true, Vec::new()));
        }
        GuiActionInput::MessagePopup { id, window } => (id, Some(window)),
        GuiActionInput::MessageLog { id } => (id, None),
    };
    let key = id.key();
    if Some(key.owner) != owner() {
        return Err("expired message action".into());
    }
    // The input pins both allocations through the native call. Only a
    // quiesced reset can remove a live key. Never hold a lock across the call.
    let pinned::MessageParts { msg, action } = {
        let actions = ACTIONS.lock().unwrap();
        let Some(Stored::Message(value)) = actions.get(&key) else { return Err("missing message action".into()) };
        value.borrowed_parts()
    };
    let object = m.ptr(action + IMPLEMENTATION)?;
    effects::invoke(m, idler, window, msg, object)
}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0x838b50, "48 89 5c 24 08 57 48 83 ec 20 8b da", "Retire country message action", 2, Some(before_country_message_destroy), None),
        Point::replace_hook(
            panels::dialogs::messages::AGREE_METHOD,
            "40 53 48 83 ec 20 48 8b d9 48 8b 89 70 01 00 00",
            "Order a country message action",
            &AGREE,
        ),
        Point::replace_hook(0x8cc340, "40 53 48 83 ec 20 48 8b d9 48 8b 89 00 03 00 00", "Order a message window action", &TRAVEL).uses(&[0x300]),
        Point::keep(0x8cc378, "c6 83 14 01 00 00 01", "Close a message window").uses(&[0x114]),
        Point::method(CLICKABLE, 0, 0x8d2d80, "Release a clickable log entry"),
        Point::method(CLICKABLE, 8, 0x8d2df0, "Click a log entry"),
        Point::keep(0x8d2d8f, "48 8d b9 90 00 00 00 48 8b d9 48 8b 4f 38", "Log action storage").uses(&[LOG_ACTION, IMPLEMENTATION]),
        Point::replace_hook(0x8d2df0, "48 83 ec 28 48 8b d1 48 8b 89 c8 00 00 00", "Order a log action", &LOG_CLICK),
        Point::observe(0x8d2d80, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "Retire clickable message log entry", 2, Some(before_log_entry_destroy), None),
    ]
}
#[test]
fn only_the_simulation_or_a_quiescent_clear_releases_actions() {
    use crate::drawing::publication::{Viewer, WritebackKind};
    use std::sync::atomic::AtomicUsize;
    static RELEASED: AtomicUsize = AtomicUsize::new(0);
    fn destroy(at: usize) {
        assert_eq!(unsafe { *(at as *const usize) }, at);
        RELEASED.fetch_add(1, Ordering::Relaxed);
    }
    let _guard = panels::test_publication_lock();
    let root = crate::drawing::Executor::new()
        .install_world(true, SessionId::FIRST, Viewer::Player(eu4_harmony_core_world::Tag(0x0100_0001_0041_5246)))
        .unwrap()
        .root();
    let context = Some(Owner { session: root.session, incarnation: root.incarnation });
    let make = || {
        let mut action = Action::new(destroy);
        let at = action.addr();
        unsafe {
            (*action.storage.as_ptr()).0[0] = at;
        }
        register(root, Stored::Country(action)).unwrap()
    };
    let entry = || {
        let value = unsafe { pinned::PinnedMessage::new_pinned(|_, at| *(at as *mut usize) = at, |_| {}, destroy) };
        register(root, Stored::Message(value)).unwrap()
    };
    let window = HostWindowId::from_addr(123);
    let h = entry();
    let click = h.id.clone();
    bind_window(window.addr(), h);
    let log = entry();
    assert_ne!(log.id, click);
    LOG_ACTIONS.lock().unwrap().insert(DisplayedObjectId::from_addr(456), log);
    COUNTRY.lock().unwrap().insert(window, make());
    assert!(window_has_action(window));
    assert!(!panels::dialogs::messages::dismissible(true, 0, 0, window));
    assert!(panels::dialogs::messages::dismissible(false, 0, 0, window));
    for (host, keep, expected) in [(Some(window), true, None), (Some(window), false, Some(window)), (None, false, None)] {
        assert!(matches!(effects::result(host,keep,vec![]).kind,WritebackKind::MessageAction{close_window,..} if close_window==expected));
    }
    forget_window(window);
    forget_country(window.addr());
    forget_log(456);
    assert!(panels::dialogs::messages::dismissible(true, 0, 0, window));
    assert_eq!(RELEASED.load(Ordering::Relaxed), 0);
    std::thread::spawn(drain).join().unwrap();
    assert_eq!(RELEASED.load(Ordering::Relaxed), 2);
    // The click outlives its window, including while waiting for admission.
    drop(click);
    let mut queue = Queue(VecDeque::new());
    let item = || Item::Message { title: vec![], description: vec![], flag: 0, action: Some(make()) };
    drop(queue.push(None, item()));
    assert!(queue.push(context, item()).is_none());
    queue.take().deliver(|| None, |_, _| panic!("revoked window"));
    assert_eq!(RELEASED.load(Ordering::Relaxed), 2);
    std::thread::spawn(drain).join().unwrap();
    assert_eq!(RELEASED.load(Ordering::Relaxed), 5);
    bind_window(window.addr(), entry());
    assert!(QUEUE.lock().unwrap().push(context, item()).is_none());
    super::clear();
    assert_eq!(RELEASED.load(Ordering::Relaxed), 7);
    assert!(ACTIONS.lock().unwrap().is_empty());
    assert!(StoredActionId::take_retired().is_empty());
}

#[test]
fn country_agree_intercepts_queued_messages_without_swallowing_managed_prompts() {
    use eu4_harmony_core_native::test_image::{Image, Object};
    let image = Image::new();
    let m = image.memory();
    let vtable = m.at(TABLE) as u64;
    let queued = Object::new(0x1c0).u64(0, vtable);
    assert!(should_intercept_country_agree(m, queued.at()));
}
