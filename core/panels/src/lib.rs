//! Project published data into native GUI panels and submit ordered input.
//! The host supplies the publication bus and the drawing thread's services.
//! A nested GUI pass shares its outer lease until the last guard drops.
#[macro_use]
extern crate eu4_harmony_core_base;
#[macro_use]
extern crate eu4_harmony_core_native;

mod bindings;
pub mod builders;
pub mod development;
pub mod dialogs;
pub mod economy;
pub mod foreign;
pub mod governance;
pub mod gui_queue;
mod inputs;
#[cfg(feature = "dev")]
mod inspection;
#[cfg(feature = "dev")]
pub use inspection::{has_primary_binding, has_right_click_binding, inspection_roots};
pub mod internal;
pub mod mechanics;
pub use mechanics::SELECT_HINTS;
pub mod provinces;
mod units;
pub use inputs::{Admission, GuiInputs};
#[cfg(test)]
mod confirmation_contract_tests;
#[cfg(test)]
mod gui_contract_tests;
pub mod lists;
pub mod local_actions;
pub mod map_prompts;
mod navigation;
pub mod outliner;
pub mod page_demand;
pub mod pass;
mod press;
mod projection;
use navigation::displayed_selection;
#[cfg(any(feature = "dev", test))]
use navigation::selection;
use navigation::{
    adopt_viewer, advance_pending_country_transition, after_visibility, any_country_page_open, capture, clear_pending_country_transition, controls,
    ensure_open_country_page_elements, has_pending_country_transition, pages, pending_country_page, preview, retire_country_demands, submit_preview, tabs,
};
pub use navigation::{
    apply, clear_map_views, close_conflicting_panels, close_conflicting_panels_keeping, close_country_pages, close_extension_panels, navigation_changed,
    open_country_page, open_diplomacy, refresh_army_panel, resolve, sync_country_view_lock, Context, KeptMapPanel,
};
pub use press::PanelPress;
#[cfg(test)]
use press::PanelTarget;
pub use provinces::building_choice;
pub mod reconciler;
mod scene;
pub mod scripted;
mod scrollbars;
pub mod sliders;
pub mod tooltips;
pub mod topbar;
pub mod types;
pub mod widgets;

#[cfg(test)]
mod tests;

pub mod actions;
pub mod host;
pub mod layout;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
use crate as panels;
#[cfg(test)]
use crate::host::PanelBus as _;
use actions::{Action, Command, CurrentBinding};
use eu4_harmony_core_native::objects::application::globals::SETTINGS;
use host::host;
pub use host::{install_host, LedgerSearch, PanelHost};

use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    hooks::Call,
    memory::Memory,
    objects::{
        campaign::{
            functions::{CLOSE_PANELS, OPEN_VIEW, TOGGLE_VIEW},
            Tag,
        },
        gui::{classes, functions, window_gui},
        GuiElement, GuiWindow, InGameIdler,
    },
    points::{GameFunction, Point},
};

use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    sync::{
        atomic::{AtomicU16, Ordering},
        Arc, Mutex,
    },
};

mod publication {
    pub(crate) use super::panel_bus;
    pub use eu4_harmony_core_domain::publication::*;
    pub use eu4_harmony_core_domain::publication::{PanelLease as PublicationLease, PublicationData as Publication};
}

#[cfg(not(test))]
fn panel_bus() -> &'static dyn host::PanelBus {
    host()
}

#[cfg(test)]
fn panel_bus() -> &'static testing::TestPanelHost {
    &testing::TEST_HOST
}

pub(crate) fn note_world_dirty(revision: publication::Revision) {
    panel_bus().note_world_dirty(revision);
}

pub fn request_rebuild() {
    REBUILD.set(true);
}

pub fn pick_province(m: &Memory, idler: usize, lease: &PublicationLease<'_>, id: eu4_harmony_core_domain::ProvinceId) -> Result<bool> {
    if builders::pick_province(m, idler, lease, id)? {
        return Ok(true);
    }
    let selected = if m.ptr(idler + COMMON)? == 0 { None } else { displayed_selection(m, idler)?.selected() };
    match selected {
        None => dialogs::peace::pick_province(m, idler, lease, id),
        Some(4) => dialogs::outgoing::pick_province(m, idler, lease, id),
        _ => Ok(false),
    }
}

pub fn submit_input(root: PublicationRoot, payload: InputPayload) -> Result<()> {
    let input = OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, payload);
    GuiInputs::batch(root, vec![input]).map(drop).map_err(|e| format!("input refused: {e:?}"))
}

pub fn with_shield_flags<T>(m: &Memory, idler: usize, f: impl FnOnce() -> T) -> Option<T> {
    let mut result = None;
    let mut run = Some(f);
    host().with_shield_flags(m, idler, &mut || result = Some(run.take().unwrap()()));
    result
}

pub fn scene_changed() {
    REBUILD.set(true);
    pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
}

#[cfg(feature = "testing")]
pub use actions::test_decision_binding;

pub fn play_named_sound_once(m: &Memory, name: &[u8]) -> Result<bool> {
    host().play_named_sound_once(m, name)
}
pub fn defer_native_pause_removal(owner: HostWindowId) {
    host().defer_native_pause_removal(owner)
}
pub use actions::{
    consume_admitted_domain, with_admitted_receiver, BindingScope, ButtonFingerprint, IntendedChange, PressCredential, PublishedReceiver, TimeControl,
    TimeShortcutRefusal, BUTTON_DISABLED,
};
#[cfg(feature = "dev")]
pub use pass::display_sequence;
pub use pass::ordered_mode;
#[cfg(any(feature = "dev", test, feature = "testing"))]
pub use pass::set_test_hold_events_file;
#[cfg(any(test, feature = "testing"))]
pub use pass::test_publication_lock;
pub use pass::uses_ordered_inputs;
pub use pass::{next_input_serial, next_intent_serial, with_active_lease, with_interface_session, GuiPassGuard};
pub use pass::{on_gui_thread, ordered_root};
pub use scene::tab_frame;
pub use scene::{projected, visible};
pub use scripted::{
    bound_scripted_control, extract_diplomacy_host_scope, extract_missions_host_scope, extract_scripted_window_tree_spec, replace_shield_script_receiver,
    scripted_control_destroyed, scripted_window_destroyed, scripted_window_replacements, BoundScriptedControl,
};
pub use types::*;

const CURRENT: usize = 0x1108;
pub const FIRST: usize = 0x1110;
const END: usize = 0x1118;
const COMMON: usize = 0x16f0;
pub const TOP: usize = 0x12d8;
const TOP_WINDOW: usize = 0x658;
pub use eu4_harmony_core_native::objects::gui::diplomacy_page::ROOT;
const PROHIBITED: usize = 0xdb;
pub const COUNTRY_VIEW_LOCKED: usize = 0x12eb;
const OPEN: GameFunction<1> = GameFunction::at(0x8208a0);
const BUTTON: GameFunction<3> = GameFunction::at(0x1548920);
pub const TABS: [&CStr; 14] = [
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

eu4_harmony_core_native::replace_hook! {
    ANY_COUNTRY_VIEW_OPEN(ctx) => {
        // Simulation uses the ordered economy preview. A native positive
        // answer would let government and player commands refresh GUI tabs.
        if uses_ordered_inputs() && host().on_sim_work() {
            ctx.rax = 0;
            return Replace::Return;
        }
        Replace::Original
    }
}

eu4_harmony_core_native::replace_hook! {
    OBSERVER_CONTROLS(_ctx) => {
        if (host().on_sim() || host().on_sim_work()) && uses_ordered_inputs() {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

eu4_harmony_core_native::replace_hook! {
    PLAYER_SWITCH_PANELS(_ctx) => {
        if (host().on_sim() || host().on_sim_work()) && uses_ordered_inputs() {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

pub fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(
            eu4_harmony_core_native::objects::TextTexture::ACTIVATE,
            "48 89 5c 24 08 57 48 83 ec 70 48 8b d9 48 8b 01 ff 50 70",
            "check the previous active state before showing text",
        ),
        Point::method(layout::POPUP_VTABLE, 0, 0xdee048, "Release a built age window"),
        Point::method(classes::ICON, 0, 0xfaabd0, "identify a scripted tooltip icon"),
        Point::replace_hook(0x818260, "40 53 48 83 ec 20 48 8b 05 0b 7c b2 01", "Defer observer HUD control visibility to the GUI pass", &OBSERVER_CONTROLS),
        Point::replace_hook(0x82aee0, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9", "Defer player-switch panel closure to the GUI pass", &PLAYER_SWITCH_PANELS),
        Point::keep(0x143ba40, "48 89 54 24 10 48 83 ec 28 48 81 c1 40 01 00 00", "register idler in country window list").uses(&[0x140]),
        Point::keep(0x1aa090, "40 53 48 83 ec 20 4c 8b 09 48 8b d9 4c 8b 41 08", "remove an idler from a GUI list").uses(&[8]),
        Point::keep(
            0x82aeaa,
            "48 8b 8b e8 10 00 00 48 85 c9 74 16 48 81 c1 40 01 00 00 48 89 5c 24 30 48 8d 54 24 30 e8 c4 f1 97 ff",
            "country window also holds the idler",
        )
        .uses(&[0x10e8, 0x140]),
        Point::observe(OPEN_VIEW, "40 53 55 57 48 83 ec 20 4c 89 7c 24 58 48 8b d9 44 8b fa e8", "open a country page", 2, None, Some(after_visibility)),
        Point::observe(TOGGLE_VIEW, "48 89 5c 24 08 48 89 6c 24 10", "toggle country pages", 1, None, Some(after_visibility)),
        Point::observe(CLOSE_PANELS, "48 89 5c 24 10 57 48 83 ec 20 48 8b 99 b8 10 00 00 48 8b f9", "close country panels", 1, None, Some(after_visibility)),
        Point::replace_hook(
            OPEN.rva(),
            "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b 81 18 11 00 00 48 8b f1 48 2b 81 10 11 00 00",
            "country page array",
            &ANY_COUNTRY_VIEW_OPEN,
        )
        .uses(&[FIRST, END]),
        Point::keep(0x8209f0, "44 89 bb 08 11 00 00", "last country page").uses(&[CURRENT]),
        Point::keep(0x820a17, "4c 8b 83 f0 16 00 00", "country window").uses(&[COMMON]),
        Point::keep(0x1054a29, "48 8b 89 a0 00 00 00", "country page window").uses(&[ROOT]),
        Point::keep(0x1547e76, "80 b9 db 00 00 00 00", "window cannot slide open").uses(&[PROHIBITED]),
        Point::keep(0x820c64, "48 8b 8b d8 12 00 00 48 85 c9 74 12 48 8b 89 58 06 00 00", "country navigation top bar").uses(&[TOP, TOP_WINDOW]),
        Point::keep(0x81669a, "88 91 eb 12 00 00", "country view lock byte").uses(&[COUNTRY_VIEW_LOCKED]),
        Point::keep(0x816a13, "40 80 f6 01 40 0f b6 d6 48 8b c8 41 ff 90 80 00 00 00", "player shield follows country view lock").uses(&[GuiElement::ENABLE]),
        Point::method(classes::WINDOW, 0x78, BUTTON.rva(), "optional window button"),
        Point::keep(BUTTON, "4d 8b c8 49 c7 c0 ff ff ff ff 66 0f 1f 44 00 00", "look up a button without a placeholder"),
    ];
    points.extend(map_prompts::points());
    points.extend(lists::points());
    points.extend(reconciler::points());
    points.extend(outliner::points());
    points.extend(development::points());
    points.extend(governance::points());
    points.extend(foreign::points());
    points.extend(internal::points());
    points.extend(mechanics::points());
    points.extend(provinces::points());
    points.extend(units::points());
    points.extend(builders::points());
    points.extend(dialogs::points());
    points.extend(economy::points());
    points.extend(topbar::points());
    points.extend(sliders::points());
    points.extend(scripted::points());
    points.extend(scrollbars::points());
    points.extend(scene::points());
    points
}

pub fn find_button_direct(m: &Memory, root: usize, name: &CStr) -> Result<usize> {
    if root == 0 || m.vslot(root, 0x78)? != m.at(BUTTON) {
        return Ok(0);
    }
    let mut button = 0usize;
    BUTTON.call(m, [root, name.as_ptr() as usize, std::ptr::addr_of_mut!(button) as usize])?;
    Ok(button)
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
    binding: BindingLifetime,
}

struct Navigation {
    controls: Controls,
    player: Tag,
    ready: [bool; 14],
    binding: BindingLifetime,
    generation: u64,
}

impl Navigation {
    fn same_binding(&self, player: Tag, controls: &Controls) -> bool {
        self.player == player && controls.same_windows(&self.controls)
    }

    fn accepts_release(&self, live: &Controls, selected: Selection, button: usize, intent: Intent) -> bool {
        self.controls.same_windows(live) && self.resolve(selected, button) == Some(intent)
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
    scene: scene::Scene,
    touched: AtomicU16,
}

#[derive(Default, Clone)]
pub struct Panels(Option<Arc<Prepared>>);

// At most one set of GUI identities. Never keep a country handle or reuse
// an action binding when publishing a new scene.
static PREVIOUS: Mutex<Option<Arc<Prepared>>> = Mutex::new(None);

/// Retire the layout, keeping the choice until capture checks the GUI binding.
/// Losing a staged frame is not a request to close the player's country page.
pub fn reset() {
    LAST_ADOPTED_VIEWER.set(None);
    clear_layout();
}

fn clear_layout() {
    ACTIVE.replace(Panels::default());
    REBUILD.set(false);
    scene::invalidate();
}

/// Discard staged navigation and force reprojection without retiring the current GUI pass.
pub fn invalidate_device() {
    INITIALIZED_PAGES.replace([0; TABS.len()]);
    reset();
    pass::invalidate_projection();
}

/// Revoke shared receiver, tooltip, and scripted-control registries from any thread.
pub fn revoke_shared_on_world_reset() {
    actions::reset_panel_receivers();
    tooltips::reset();
    scripted::reset();
    scrollbars::reset();
}

/// Retire the outgoing world's GUI passes, projection, navigation, tooltips, and scripted controls on the GUI thread.
pub fn reset_gui_thread_state() {
    map_prompts::reset();
    let known_idler = pass::idler();
    topbar::invalidate();
    host().reset_alerts();
    outliner::reset();
    #[cfg(feature = "dev")]
    log!("publication: gui_replacements scripted={}", scripted::scripted_window_replacements());
    projection::reset();
    pass::reset();
    reset_navigation();
    host().reset_tooltip();
    development::reset();
    governance::reset();
    foreign::reset();
    internal::reset();
    mechanics::reset();
    provinces::reset(known_idler);
    units::reset(known_idler);
    builders::reset();
    dialogs::reset();
    local_actions::reset();
    revoke_shared_on_world_reset();
}

/// Retire the outgoing world's GUI queue, passes, projection, navigation, tooltips, and scripted controls.
pub fn on_world_reset() {
    host().clear_gui_queue();
    reset_gui_thread_state();
}

fn reset_navigation() {
    LAST_ADOPTED_VIEWER.set(None);
    clear_country_navigation();
}

// Closing a country page during projection must preserve the last viewer
// until the GUI can compare it with the next publication.
fn clear_country_navigation() {
    clear_pending_country_transition();
    retire_country_demands();
    if let Some(old) = PREVIOUS.lock().unwrap().take() {
        panel_bus().invalidate_binding(old.navigation.binding);
    }
    LAST_VISIBILITY.set(None);
    INITIALIZED_PAGES.replace([0; TABS.len()]);
    clear_layout();
}

pub fn has_pending_transition() -> bool {
    if !uses_ordered_inputs() || !on_gui_thread() {
        return false;
    }
    if has_pending_country_transition() {
        return true;
    }
    let lease = host().acquire().filter(|l| !l.is_revoked());
    if provinces::has_pending_transition(lease.as_deref()) {
        return true;
    }
    lease.as_deref().is_some_and(foreign::has_pending_transition)
}

fn previous() -> Option<Arc<Prepared>> {
    PREVIOUS.lock().unwrap().clone()
}

pub fn has_projection() -> bool {
    previous().is_some_and(|p| p.scene.has_projection())
}

pub fn gui_idler_addr() -> usize {
    pass::idler()
}

/// Returns the GUI-owned `topbar` root window identity, if prepared.
pub fn topbar_window_id() -> Option<HostWindowId> {
    let addr = ACTIVE
        .with_borrow(|active| active.0.as_ref().map(|p| p.navigation.controls.roots.topbar))
        .or_else(|| previous().map(|p| p.navigation.controls.roots.topbar))
        .unwrap_or(0);
    (addr != 0).then(|| HostWindowId::from_addr(addr))
}

/// Returns the validated [`CountryPageIndex`] (`0..14`) if `window` is one of
/// the active or last prepared country page root windows.
pub fn country_page_index(window: HostWindowId) -> Option<CountryPageIndex> {
    if window.is_null() {
        return None;
    }
    let addr = window.addr();
    let idx = ACTIVE
        .with_borrow(|active| active.0.as_ref().and_then(|p| p.navigation.controls.roots.pages.iter().position(|&root| root == addr)))
        .or_else(|| previous().and_then(|p| p.navigation.controls.roots.pages.iter().position(|&root| root == addr)))?;
    CountryPageIndex::try_from_usize(idx)
}

/// A crossing may replace a child even when all of the page roots
/// survive.
pub fn invalidate_pages() {
    if let Some(p) = previous() {
        p.touched.store(u16::MAX, Ordering::Release);
    }
}

/// A page opened and closed between two captures can have entirely new
/// children even when both its root and its final visibility are unchanged.
pub fn opened(idler: usize, index: Option<usize>) {
    if let Some(p) = previous().filter(|p| p.navigation.controls.roots.idler == idler) {
        let index = index.or_else(|| eu4_harmony_core_native::hooked_memory().u32(idler + CURRENT).ok().map(|n| n as usize));
        let dirty = index.filter(|&i| i < TABS.len()).map_or(u16::MAX, |i| 1 << i);
        p.touched.fetch_or(dirty, Ordering::Release);
    }
}

fn player() -> Option<Tag> {
    if let Some(tag) = with_active_lease(|l| {
        let p = l.publication();
        p.root()
            .viewer
            .acting_country()
            .filter(|&tag| p.countries().summaries().is_empty() || p.countries().find_by_tag(tag).is_some_and(|c| c.owned_provinces > 0))
    }) {
        return tag;
    }
    let viewer = panel_bus().active_context().map(|c| c.viewer);
    #[cfg(test)]
    if viewer.is_none() {
        return Some(Tag(0));
    }
    viewer.and_then(Viewer::acting_country)
}

pub fn prepare(m: &Memory, idler: usize, _sequence: u64) -> Result<Panels> {
    ensure_open_country_page_elements(m, idler);
    let _pass = GuiPassGuard::frame(m, idler);
    if !pass::projection_ready(idler) {
        return Err("incomplete GUI projection".into());
    }
    if !projection::lists(m, idler) {
        projection::note_isolated_failure("lists", with_active_lease(|l| l.root()));
    }
    if crate::host().game_path() {
        return Ok(Panels::default());
    }
    if uses_ordered_inputs() && on_gui_thread() {
        if let Some(root) = with_active_lease(|l| l.publication().root()).or_else(|| panel_bus().active_context().map(|c| c.root())) {
            adopt_viewer(m, idler, root)?;
        }
    }
    let Some(player) = player() else {
        let _ = close_country_pages(m, idler);
        clear_country_navigation();
        return Ok(Panels::default());
    };
    let captured = capture(m, idler, player);
    let panels = captured.unwrap_or_else(|_error| {
        #[cfg(feature = "dev")]
        log_once!("drawing: country navigation unavailable: {_error}");
        Panels::default()
    });
    *PREVIOUS.lock().unwrap() = panels.0.clone();
    Ok(panels)
}

pub fn unchanged(m: &Memory, idler: usize, panels: &Panels) -> bool {
    let _pass = GuiPassGuard::enter(m, Some(idler));
    panels.0.as_ref().is_none_or(|p| {
        p.touched.load(Ordering::Acquire) == 0 && player() == Some(p.navigation.player) && controls(m, idler).is_ok_and(|live| live == p.navigation.controls)
    })
}

thread_local! {
    static ACTIVE: RefCell<Panels> = RefCell::new(Panels::default());
    static REBUILD: Cell<bool> = const { Cell::new(false) };
}

pub fn take_rebuild() -> bool {
    REBUILD.replace(false)
}

pub struct Guard {
    _scene: Option<scene::Guard>,
    previous: Panels,
    _pass: GuiPassGuard,
}

impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.replace(std::mem::take(&mut self.previous));
    }
}

pub fn enter(m: &Memory, idler: usize, panels: &Panels) -> Result<Guard> {
    if panels.0.as_ref().is_some_and(|p| p.navigation.controls.roots.idler != idler) {
        return Err("country scene replaced".into());
    }
    // Apply pending local visibility before projecting the next publication.
    // The native open bits can still describe the previous selection.
    let scene = panels.0.as_ref().map(|p| scene::enter(&p.scene));
    let previous = ACTIVE.replace(panels.clone());
    let guard = Guard { _scene: scene, previous, _pass: GuiPassGuard::enter(m, Some(idler)) };
    if !pass::projection_ready(idler) {
        return Err("incomplete GUI projection".into());
    }
    if projected() {
        REBUILD.set(true);
    }
    Ok(guard)
}

// A standalone provider can pick up a publication outside the GUI walk.
fn projected_scene() -> Option<Arc<Prepared>> {
    ACTIVE.with_borrow(|a| a.0.clone()).or_else(previous).filter(|p| p.scene.has_projection())
}

fn displayed_open(root: usize, native: bool) -> bool {
    // A closing animation may still draw the old page after input has left it.
    let Some(p) = projected_scene() else { return native };
    let c = &p.navigation.controls;
    c.roots.pages.iter().position(|&addr| addr == root).map_or(native, |index| p.scene.selection(c.selection()).selected() == Some(index))
}

pub use builders::{close_builder_on_gui, ledger_button_on_gui, open_builder_on_gui, toggle_ledger_on_gui};
pub use layout::is_callback_dialog_vtable;
pub use provinces::{close_map_panels, close_province_panels};

pub fn owns_passthrough_button(hit: DisplayedObjectId) -> bool {
    outliner::owns_button(hit.addr())
        || host().alert_owns_button(hit.addr())
        || map_prompts::owns_button(hit.addr())
        || dialogs::messages::owns_icon_button(hit.addr())
        || units::owns_drag(hit)
}

pub fn in_exclusive_normal_pass() -> bool {
    host().has_normal_lease()
}

thread_local! {
    static LAST_ADOPTED_VIEWER: Cell<Option<(usize, SessionId, WorldIncarnation, Viewer)>> = const { Cell::new(None) };
    static LAST_VISIBILITY: Cell<Option<Option<usize>>> = const { Cell::new(None) };
    static INITIALIZED_PAGES: RefCell<[usize; TABS.len()]> = const { RefCell::new([0; TABS.len()]) };
}

pub fn open_siege(m: &eu4_harmony_core_native::memory::Memory, view: usize, siege: publication::SiegeIdentity) -> eu4_harmony_core_base::Result<()> {
    provinces::OPEN_SIEGE.call(m, [view, siege.address()]).map(drop)
}

pub const ELEMENT_SHORTCUT_SLOT: usize = 0x198;
/// Checks whether `hit` mounts the button shortcut method (`0x15aeea0`) at
/// virtual slot `+0x198`, covering all five native button and masked-shield
/// virtual tables (`0x1d58218`, `0x1d99fc8`, `0x1d9a340`, `0x1da1690`, `0x1da2d38`).
pub fn mounts_button_shortcut_method(m: &Memory, hit: DisplayedObjectId) -> Result<bool> {
    if hit.is_null() {
        return Ok(false);
    }
    let vtable = m.ptr(hit.addr())?;
    if vtable == 0 {
        return Ok(false);
    }
    let button_vtable = m.at(classes::BUTTON);
    if vtable == button_vtable {
        return Ok(true);
    }
    let expected_method = m.ptr(button_vtable + ELEMENT_SHORTCUT_SLOT).unwrap_or(0);
    Ok(expected_method != 0 && m.ptr(vtable + ELEMENT_SHORTCUT_SLOT)? == expected_method)
}
