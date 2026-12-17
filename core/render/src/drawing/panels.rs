//! Country navigation has two clocks. The GUI can select a prepared root
//! immediately. The idler still owns opening and closing, including game
//! commands posted when leaving the economy page, at the next world loan.
mod court;
mod diplomacy;
mod economy;
mod scene;

#[cfg(test)]
mod tests;

use super::{interaction::navigate, staged};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{
        campaign::{
            functions::{OPEN_VIEW, TOGGLE_VIEW},
            Tag,
        },
        gui::{classes, functions, window},
        CountryManager, World,
    },
    points::{GameFunction, Point},
};
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    sync::{
        atomic::{AtomicU16, AtomicU64, Ordering},
        Arc, Mutex,
    },
};

pub use scene::projected;
pub(super) use scene::tab_frame;
pub use scene::visible;

const CURRENT: usize = 0x1108;
const FIRST: usize = 0x1110;
const END: usize = 0x1118;
const COMMON: usize = 0x16f0;
const TOP: usize = 0x12d8;
const TOP_WINDOW: usize = 0x658;
const ROOT: usize = 0xa0;
const PROHIBITED: usize = 0xdb;
const OPEN: GameFunction<1> = GameFunction::at(0x8208a0);
const BUTTON: GameFunction<3> = GameFunction::at(0x1548920);
const TABS: [&CStr; 14] = [
    c"tab_economy",
    c"tab_technology",
    c"tab_court",
    c"tab_gov",
    c"tab_diplomacy",
    c"tab_trade",
    c"tab_religion",
    c"tab_missions",
    c"tab_decisions",
    c"tab_ideas",
    c"tab_stability",
    c"tab_military",
    c"tab_subjects",
    c"tab_estates",
];

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(OPEN, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b 81 18 11 00 00 48 8b f1 48 2b 81 10 11 00 00", "test for an open country page")
            .uses(&[FIRST, END]),
        Point::keep(0x8209f0, "44 89 bb 08 11 00 00", "last country page").uses(&[CURRENT]),
        Point::keep(0x820a17, "4c 8b 83 f0 16 00 00", "country window").uses(&[COMMON]),
        Point::keep(0x1054a29, "48 8b 89 a0 00 00 00", "country page window").uses(&[ROOT]),
        Point::keep(0x1547e76, "80 b9 db 00 00 00 00", "window cannot slide open").uses(&[PROHIBITED]),
        Point::keep(0x820c64, "48 8b 8b d8 12 00 00 48 85 c9 74 12 48 8b 89 58 06 00 00", "country navigation top bar").uses(&[TOP, TOP_WINDOW]),
        Point::method(classes::WINDOW, 0x78, BUTTON.rva(), "optional window button"),
        Point::keep(BUTTON, "4d 8b c8 49 c7 c0 ff ff ff ff 66 0f 1f 44 00 00", "look up a button without a placeholder"),
    ];
    points.extend(court::points());
    points.extend(diplomacy::points());
    points.extend(economy::points());
    points.extend(scene::points());
    points
}

fn find_button(m: &Memory, root: usize, name: &CStr) -> Result<usize> {
    if root == 0 || m.vslot(root, 0x78)? != m.at(BUTTON) {
        return Ok(0);
    }
    let mut button = 0usize;
    BUTTON.call(m, [root, name.as_ptr() as usize, std::ptr::addr_of_mut!(button) as usize])?;
    check_if_preparing()?;
    Ok(button)
}

fn tabs(m: &Memory, root: usize) -> Result<usize> {
    if m.vslot(root, window::FIND_WINDOW)? != m.at(functions::FIND_WINDOW) {
        return Ok(0);
    }
    let mut name = game_string::empty();
    let at = name.as_mut_ptr() as usize;
    game_string::append_checked(m, at, b"countryview_tabs")?;
    let child = functions::FIND_WINDOW.call(m, [root, at, 0]);
    game_string::destroy_checked(m, at)?;
    check_if_preparing()?;
    child
}

fn hidden(m: &Memory, page: usize) -> Result<bool> {
    let root = m.ptr(page + ROOT)?;
    Ok(root != 0 && m.u8(root + window::DEAD)? == 0 && m.u8(root + window::OPEN)? == 0)
}

fn player(m: &Memory, idler: usize) -> Result<Option<Tag>> {
    let Some(world) = World::current(m)? else { return Ok(None) };
    if world.clearing(m)? || world.multiplayer(m)? != 0 || world.map_manager(m)?.is_none_or(|map| map.addr() != idler) {
        return Ok(None);
    }
    let tag = world.player(m)?;
    let Some(manager) = CountryManager::current(m)? else { return Ok(None) };
    if !tag.normal() || tag.kind() == World::OBSERVE || i32::from(tag.index()) >= manager.count(m)? {
        return Ok(None);
    }
    let Some(table) = manager.list(m)? else { return Ok(None) };
    let Some(country) = table.get(m, tag.index() as usize)? else { return Ok(None) };
    Ok((country.tag(m)? == tag && country.owned_count(m)? > 0).then_some(tag))
}

#[derive(Default, PartialEq, Eq)]
struct Roots {
    idler: usize,
    common: usize,
    topbar: usize,
    pages: [usize; 14],
    tabs: [usize; 14],
    selected: Option<usize>,
}

#[derive(Default, PartialEq, Eq)]
struct Controls {
    roots: Roots,
    shield: usize,
    close: [usize; 14],
    last: usize,
}

fn pages(m: &Memory, idler: usize) -> Result<usize> {
    let first = m.ptr(idler + FIRST)?;
    if first == 0 || m.ptr(idler + END)?.checked_sub(first) != Some(8 * TABS.len()) {
        return Err("country pages not initialized".into());
    }
    Ok(first)
}

fn controls(m: &Memory, idler: usize) -> Result<Controls> {
    let first = pages(m, idler)?;
    let last = m.u32(idler + CURRENT)? as usize;
    let common = m.ptr(idler + COMMON)?;
    let top = m.ptr(idler + TOP)?;
    if last >= TABS.len() || top == 0 || common == 0 || m.u8(common + window::DEAD)? != 0 || m.u8(common + PROHIBITED)? != 0 {
        return Err("country windows unavailable".into());
    }
    let topbar = m.ptr(top + TOP_WINDOW)?;
    let selected = (OPEN.call(m, [idler])? as u8 != 0).then_some(last);
    check_if_preparing()?;
    let mut roots = Roots { idler, common, topbar, selected, ..Default::default() };
    let strip = tabs(m, common)?;
    let shield = find_button(m, topbar, c"player_shield")?;
    let mut close = [0; 14];
    for (i, name) in TABS.iter().enumerate() {
        let page = m.ptr(first + 8 * i)?;
        if page == 0 {
            return Err("country page missing".into());
        }
        let root = m.ptr(page + ROOT)?;
        if root == 0 || m.u8(root + window::DEAD)? != 0 {
            return Err("country page retired".into());
        }
        roots.pages[i] = root;
        roots.tabs[i] = find_button(m, strip, name)?;
        close[i] = find_button(m, root, c"close_button")?;
    }
    Ok(Controls { roots, shield, close, last })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    last: usize,
    open: bool,
}

impl Selection {
    fn selected(self) -> Option<usize> {
        self.open.then_some(self.last)
    }
}

impl Controls {
    fn selection(&self) -> Selection {
        Selection { last: self.last, open: self.roots.selected.is_some() }
    }

    fn same_windows(&self, other: &Self) -> bool {
        let a = &self.roots;
        let b = &other.roots;
        a.idler == b.idler
            && a.common == b.common
            && a.topbar == b.topbar
            && a.pages == b.pages
            && a.tabs == b.tabs
            && self.shield == other.shield
            && self.close == other.close
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Intent {
    player: Tag,
    before: Selection,
    after: Selection,
    binding: u64,
}

#[cfg(test)]
impl Intent {
    pub(super) fn test() -> Self {
        Self { player: Tag(0), before: Selection { last: 2, open: false }, after: Selection { last: 2, open: true }, binding: 1 }
    }
}

struct Navigation {
    controls: Controls,
    player: Tag,
    ready: [bool; 14],
    binding: u64,
}

impl Navigation {
    fn same_binding(&self, player: Tag, controls: &Controls) -> bool {
        self.player == player && controls.same_windows(&self.controls)
    }

    fn accepts_release(&self, live: &Controls, button: usize, intent: Intent) -> bool {
        self.controls.same_windows(live) && self.resolve(live.selection(), button) == Some(intent)
    }

    fn resolve(&self, before: Selection, button: usize) -> Option<Intent> {
        let c = &self.controls;
        if button == 0 {
            return None;
        }
        let after = if button == c.shield || (before.open && button == c.close[before.last]) {
            Selection { open: !before.open, ..before }
        } else if before.open {
            Selection { last: c.roots.tabs.iter().position(|&tab| tab == button)?, open: true }
        } else {
            return None;
        };
        if after.open && !self.ready[after.last] {
            return None;
        }
        Some(Intent { player: self.player, before, after, binding: self.binding })
    }
}

struct Prepared {
    navigation: Arc<Navigation>,
    selection: Mutex<Selection>,
    scene: scene::Scene,
    touched: AtomicU16,
}

#[derive(Default, Clone)]
pub struct Panels(Option<Arc<Prepared>>);

// At most one set of GUI identities. Never keep a country handle or reuse
// an action binding when publishing a new scene.
static PREVIOUS: Mutex<Option<Arc<Prepared>>> = Mutex::new(None);

pub(super) fn reset() {
    PREVIOUS.lock().unwrap().take();
    ACTIVE.replace(Panels::default());
    scene::invalidate();
}

fn previous() -> Option<Arc<Prepared>> {
    PREVIOUS.lock().unwrap().clone()
}

pub(super) fn has_projection() -> bool {
    previous().is_some_and(|p| p.scene.has_projection())
}

/// A crossing may replace a child even when all of the page roots
/// survive. Only the next complete refresh can make hidden pages ready.
pub(super) fn invalidate_pages() {
    if let Some(p) = previous() {
        p.touched.store(u16::MAX, Ordering::Release);
    }
}

/// A page opened and closed between two captures can have entirely new
/// children even when both its root and its final visibility are unchanged.
pub(super) fn opened(idler: usize, index: Option<usize>) {
    if let Some(p) = previous().filter(|p| p.navigation.controls.roots.idler == idler) {
        let index = index.or_else(|| eu4_harmony_core_native::hooked_memory().u32(idler + CURRENT).ok().map(|n| n as usize));
        let dirty = index.filter(|&i| i < TABS.len()).map_or(u16::MAX, |i| 1 << i);
        p.touched.fetch_or(dirty, Ordering::Release);
    }
}

fn can_inherit(old: &Navigation, touched: u16, roots: &Roots, index: usize) -> bool {
    old.ready[index] && touched & (1 << index) == 0 && old.controls.roots.selected != Some(index) && roots.selected != Some(index)
}

fn capture(m: &Memory, idler: usize, player: Tag) -> Result<Panels> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let controls = controls(m, idler)?;
    let roots = &controls.roots;
    let prior = previous().filter(|p| p.navigation.same_binding(player, &controls));
    let binding = prior.as_ref().map_or_else(|| NEXT.fetch_add(1, Ordering::Relaxed), |p| p.navigation.binding);
    let mut ready = [false; 14];
    if let Some(index) = roots.selected {
        ready[index] = true;
    }
    if !super::TURN.with(super::Scheduler::borrowed) && World::current(m)?.is_some_and(|w| m.u8(w.addr() + super::WORLD_IN_MID_DAY) == Ok(0)) {
        for index in [0, 2, 3, 4] {
            let page = m.ptr(pages(m, idler)? + index * 8)?;
            if page == 0 || roots.pages[index] != m.ptr(page + ROOT)? || !hidden(m, page)? || m.u8(roots.pages[index] + PROHIBITED)? != 0 {
                continue;
            }
            let prepare = match index {
                0 => economy::prepare,
                4 => diplomacy::prepare,
                _ => court::prepare,
            };
            match prepare(m, page) {
                Ok(()) => ready[index] = true,
                Err(_error) => {
                    #[cfg(feature = "dev")]
                    log_once!("drawing: hidden country page {index} unavailable: {_error}");
                }
            }
            check()?;
        }
    } else if let Some(p) = prior.filter(|p| p.touched.load(Ordering::Acquire) != u16::MAX && p.scene.unchanged(m)) {
        check()?;
        let old = &p.navigation;
        for index in [0, 2, 3, 4] {
            if can_inherit(old, p.touched.load(Ordering::Acquire), roots, index) {
                let page = m.ptr(pages(m, idler)? + index * 8)?;
                if page != 0 && roots.pages[index] == m.ptr(page + ROOT)? && hidden(m, page)? && m.u8(roots.pages[index] + PROHIBITED)? == 0 {
                    ready[index] = match index {
                        0 => economy::reusable(m, page),
                        4 => diplomacy::reusable(m, page),
                        _ => court::reusable(m, page),
                    }
                    .unwrap_or(false);
                    check()?;
                }
            }
        }
    }
    check()?;
    if self::player(m, idler)? != Some(player) || self::controls(m, idler)? != controls {
        return Err("country controls replaced while refreshing".into());
    }
    let selection = Mutex::new(controls.selection());
    let scene = scene::capture(m, roots, &ready)?;
    let navigation = Arc::new(Navigation { controls, player, ready, binding });
    Ok(Panels(Some(Arc::new(Prepared { navigation, selection, scene, touched: AtomicU16::new(0) }))))
}

thread_local! {
    static PREPARING: Cell<Option<u64>> = const { Cell::new(None) };
}

fn check_if_preparing() -> Result<()> {
    if PREPARING.get().is_some() {
        check()?;
    }
    Ok(())
}

/// A game callback may replace the scene, even on the main thread. No
/// access to an earlier handle (including restoration) survives that call.
fn check() -> Result<()> {
    #[cfg(test)]
    if PREPARING.get().is_none() {
        return Ok(());
    }
    if super::TURN.with(super::Scheduler::cancelled) || !super::main_holds() || !PREPARING.get().is_some_and(staged::generation_current) {
        return Err("country refresh expired".into());
    }
    Ok(())
}

pub(super) fn prepare(m: &Memory, idler: usize, sequence: u64) -> Result<Panels> {
    struct Lease(Option<u64>);
    impl Drop for Lease {
        fn drop(&mut self) {
            PREPARING.set(self.0);
        }
    }
    let _lease = Lease(PREPARING.replace(Some(sequence)));
    check()?;
    let Some(player) = player(m, idler)? else {
        reset();
        return Ok(Panels::default());
    };
    let captured = capture(m, idler, player);
    check()?;
    let panels = captured.unwrap_or_else(|_error| {
        #[cfg(feature = "dev")]
        log_once!("drawing: country navigation unavailable: {_error}");
        Panels::default()
    });
    *PREVIOUS.lock().unwrap() = panels.0.clone();
    Ok(panels)
}

pub(super) fn unchanged(m: &Memory, idler: usize, panels: &Panels) -> bool {
    panels.0.as_ref().is_none_or(|p| {
        p.touched.load(Ordering::Acquire) == 0
            && player(m, idler).ok().flatten() == Some(p.navigation.player)
            && controls(m, idler).is_ok_and(|live| live == p.navigation.controls)
            && p.scene.unchanged(m)
    })
}

thread_local! {
    static ACTIVE: RefCell<Panels> = RefCell::new(Panels::default());
    static REBUILD: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn take_rebuild() -> bool {
    REBUILD.replace(false)
}

pub(super) struct Guard {
    _scene: Option<scene::Guard>,
    previous: Panels,
}

impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.replace(std::mem::take(&mut self.previous));
    }
}

pub(super) fn enter(_m: &Memory, idler: usize, panels: &Panels) -> Result<Guard> {
    let mut guard = Guard { _scene: None, previous: ACTIVE.replace(panels.clone()) };
    if let Some(p) = &panels.0 {
        let roots = &p.navigation.controls.roots;
        if roots.idler != idler {
            return Err("country scene replaced".into());
        }
        guard._scene = Some(scene::enter(&p.scene));
        if projected() {
            REBUILD.set(true);
        }
    }
    Ok(guard)
}

// A replay can retire PREVIOUS before native dispatch. Carry only the
// immutable control identities and the action seen at press time.
#[derive(Clone)]
pub struct Button {
    navigation: Arc<Navigation>,
    action: Action,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Navigate(Intent),
    Command(scene::Command),
}

impl PartialEq for Button {
    fn eq(&self, other: &Self) -> bool {
        self.navigation.binding == other.navigation.binding && self.action == other.action
    }
}

impl Eq for Button {}

pub fn resolve(idler: usize, owner: usize) -> Option<Button> {
    ACTIVE.with_borrow(|active| {
        let p = active.0.as_ref()?;
        if idler != p.navigation.controls.roots.idler {
            return None;
        }
        let before = *p.selection.lock().unwrap();
        let action = if let Some(intent) = p.navigation.resolve(before, owner) {
            Action::Navigate(intent)
        } else {
            before.selected().filter(|&index| index == 0)?;
            Action::Command(p.scene.action(owner)?)
        };
        Some(Button { navigation: p.navigation.clone(), action })
    })
}

impl Button {
    /// Resolve the live idler first. An earlier address is only a key.
    /// This runs exclusively during native input with the world stopped.
    pub fn still_bound(&self, m: &Memory, owner: usize) -> Result<bool> {
        let nav = &self.navigation;
        let idler = nav.controls.roots.idler;
        if player(m, idler)? != Some(nav.player) {
            return Ok(false);
        }
        let live = controls(m, idler)?;
        Ok(match self.action {
            Action::Navigate(intent) => nav.accepts_release(&live, owner, intent),
            Action::Command(scene::Command::Stale) => false,
            Action::Command(scene::Command::Ready(order)) => {
                nav.controls.same_windows(&live)
                    && live.roots.selected == Some(0)
                    && matches!(scene::live_action(m, &live.roots, owner)?, Some(scene::Command::Ready(now)) if order.accepts_native(Some(now)))
            }
        })
    }

    /// Only a local change in navigation requires a new candidate walk.
    pub fn apply(&self, m: &Memory, idler: usize) -> Result<bool> {
        match self.action {
            Action::Navigate(intent) => apply(m, idler, intent).map(|()| true),
            Action::Command(scene::Command::Stale) => Ok(false),
            Action::Command(scene::Command::Ready(order)) => {
                let _ = order.enqueue();
                Ok(false)
            }
        }
    }
}

fn apply(m: &Memory, idler: usize, intent: Intent) -> Result<()> {
    let p = ACTIVE.with_borrow(|active| active.0.clone()).ok_or("missing country scene")?;
    let roots = &p.navigation.controls.roots;
    if roots.idler != idler || p.navigation.binding != intent.binding || p.navigation.player != intent.player || *p.selection.lock().unwrap() != intent.before {
        return Err("stale country navigation".into());
    }
    if intent.after == intent.before {
        return Ok(());
    }
    navigate(intent).map_err(|error| format!("country navigation refused: {error:?}"))?;
    REBUILD.set(true);
    staged::bump_gui_reuse_epoch();
    p.scene.show(m, intent.after.selected())?;
    *p.selection.lock().unwrap() = intent.after;
    Ok(())
}

fn matches(m: &Memory, idler: usize, intent: Intent, expected: Selection) -> Result<bool> {
    let Some(p) = previous() else { return Ok(false) };
    let nav = &p.navigation;
    if nav.binding != intent.binding || nav.player != intent.player || player(m, idler)? != Some(intent.player) {
        return Ok(false);
    }
    let live = controls(m, idler)?;
    Ok(nav.controls.same_windows(&live) && live.selection() == expected)
}

pub(super) fn reconcile(m: &Memory, idler: usize, intent: Intent) -> Result<()> {
    if !matches(m, idler, intent, intent.before)? {
        return Err("country navigation source changed".into());
    }
    REBUILD.set(true);
    if intent.before.open != intent.after.open {
        TOGGLE_VIEW.call(m, [idler])?;
    } else {
        OPEN_VIEW.call(m, [idler, intent.after.last])?;
    }
    if super::TURN.with(super::Scheduler::cancelled) || !matches(m, idler, intent, intent.after)? {
        return Err("country navigation did not reach the selected page".into());
    }
    Ok(())
}
