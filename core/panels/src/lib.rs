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
pub mod lists;
pub mod local_actions;
pub mod map_prompts;
pub mod outliner;
pub mod page_demand;
pub mod pass;
mod projection;
pub mod reconciler;
mod scene;
pub mod scripted;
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

// Local presses never arm the native receivers. Each route consumes its
// own stamp once, even when release lands in a different GUI pass.
enum PanelTarget {
    Toggle(PressStamp),
    Builder(builders::RightPress),
    Building(PressStamp),
    Missionary(PressStamp),
    Province(provinces::RightPress),
    Unit(units::RightPress),
    Mechanic(mechanics::RightPress),
    Trade(foreign::trade::RightPress),
    Rival(foreign::diplomacy::rivals::RightPress),
    Peace(dialogs::peace::RightPress),
    WarStrip(dialogs::war::strip::RightPress),
    Row(outliner::Held),
    Banner(PressStamp),
}

pub use provinces::building_choice;

pub struct PanelPress {
    button: DisplayedObjectId,
    right: bool,
    target: PanelTarget,
}

impl PanelPress {
    // CGuiToggle normally emits on mouse down. A published toggle must not
    // notify native receivers or follow a changed row between pointer edges.
    pub fn capture_toggle(button: DisplayedObjectId) -> Option<Self> {
        if button.is_null() || !on_gui_thread() || !uses_ordered_inputs() {
            return None;
        }
        if building_choice(button) {
            return Self::capture(button, false);
        }
        let binding = actions::published(button)?.lifetime();
        Some(Self { button, right: false, target: PanelTarget::Toggle(panel_bus().capture_press(binding)?) })
    }

    pub fn missionary_row(owner: DisplayedObjectId) -> Option<DisplayedObjectId> {
        internal::missionary_hit(owner)
    }

    pub fn capture(button: DisplayedObjectId, right: bool) -> Option<Self> {
        if button.is_null() || !on_gui_thread() || !uses_ordered_inputs() {
            return None;
        }
        let target = if !right && Self::missionary_row(button) == Some(button) {
            let binding = actions::published(button)?.lifetime();
            PanelTarget::Missionary(panel_bus().capture_press(binding)?)
        } else if !right && building_choice(button) {
            let binding = actions::published(button)?.lifetime();
            PanelTarget::Building(panel_bus().capture_press(binding)?)
        } else if let Some(held) = dialogs::peace::right_press(button, right) {
            PanelTarget::Peace(held)
        } else if let Some(held) = dialogs::war::strip::right_press(button, right) {
            PanelTarget::WarStrip(held)
        } else if let Some(held) = provinces::right_press(button, right) {
            PanelTarget::Province(held)
        } else if let Some(held) = units::right_press(button, right) {
            PanelTarget::Unit(held)
        } else if let Some(held) = mechanics::right_press(button, right) {
            PanelTarget::Mechanic(held)
        } else if let Some(held) = foreign::trade::right_press(button, right) {
            PanelTarget::Trade(held)
        } else if let Some(held) = builders::right_press(button, right) {
            PanelTarget::Builder(held)
        } else if let Some(held) = foreign::diplomacy::rivals::right_press(button, right) {
            PanelTarget::Rival(held)
        } else if let Some(row) = outliner::capture(button.addr(), right) {
            PanelTarget::Row(row)
        } else {
            PanelTarget::Banner(host().capture_alert(button.addr())?)
        };
        Some(Self { button, right, target })
    }

    pub fn matches(&self, button: DisplayedObjectId, right: bool) -> bool {
        self.button == button && self.right == right
    }

    pub fn release(self, m: &Memory, idler: IdlerId) -> Result<()> {
        if !on_gui_thread() || !uses_ordered_inputs() {
            return Ok(());
        }
        match self.target {
            PanelTarget::Toggle(stamp) => {
                if let Some(current) = actions::published(self.button) {
                    Action::from(current).apply(m, idler.addr(), Some(stamp))?;
                }
            }
            PanelTarget::Builder(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Missionary(stamp) => {
                if Self::missionary_row(self.button) == Some(self.button) {
                    if let Some(current) = actions::published(self.button) {
                        Action::from(current).apply(m, idler.addr(), Some(stamp))?;
                    }
                }
            }
            PanelTarget::Building(stamp) => {
                if building_choice(self.button) {
                    if let Some(current) = actions::published(self.button) {
                        Action::from(current).apply(m, idler.addr(), Some(stamp))?;
                    }
                }
            }
            PanelTarget::WarStrip(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Peace(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Province(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Unit(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Mechanic(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Trade(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Rival(held) => held.release(m, idler.addr(), self.button)?,
            PanelTarget::Row(held) => outliner::release_held(m, self.button.addr(), self.right, held),
            PanelTarget::Banner(stamp) => host().release_alert(m, idler.addr(), self.button.addr(), self.right, stamp)?,
        }
        Ok(())
    }
}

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

fn tabs(m: &Memory, root: usize) -> Result<usize> {
    if m.vslot(root, GuiWindow::FIND_WINDOW)? != m.at(functions::FIND_WINDOW) {
        return Ok(0);
    }
    let mut name = game_string::empty();
    let at = name.as_mut_ptr() as usize;
    game_string::append_checked(m, at, b"countryview_tabs")?;
    let child = functions::FIND_WINDOW.call(m, [root, at, 0]);
    game_string::destroy_checked(m, at)?;
    child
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
    if idler == 0 {
        return Err("missing GUI idler".into());
    }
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
    if last >= TABS.len() || top == 0 || common == 0 || m.u8(common + GuiWindow::DEAD)? != 0 || m.u8(common + PROHIBITED)? != 0 {
        return Err("country windows unavailable".into());
    }
    let topbar = m.ptr(top + TOP_WINDOW)?;
    let mut roots = Roots { idler, common, topbar, ..Default::default() };
    let strip = tabs(m, common)?;
    // Some layouts put the tab buttons directly in the common window.
    let strip = if strip == 0 { common } else { strip };
    let shield = find_button_direct(m, topbar, c"player_shield")?;
    let mut close = [0; 14];
    for (i, name) in TABS.iter().enumerate() {
        let page = m.ptr(first + 8 * i)?;
        if page == 0 {
            continue;
        }
        let root = m.ptr(page + ROOT)?;
        if root == 0 || m.u8(root + GuiWindow::DEAD)? != 0 {
            continue;
        }
        if m.u8(root + GuiWindow::OPEN)? != 0 {
            roots.selected = Some(last);
        }
        roots.pages[i] = root;
        roots.tabs[i] = find_button_direct(m, strip, name)?;
        close[i] = find_button_direct(m, root, c"close_button")?;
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

/// Retire the outgoing world's GUI passes, projection, navigation, tooltips, and scripted controls.
pub fn on_world_reset() {
    host().clear_gui_queue();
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
    actions::reset_panel_receivers();
    tooltips::reset();
    scripted::reset();
}

fn reset_navigation() {
    LAST_ADOPTED_VIEWER.set(None);
    clear_country_navigation();
}

// Closing a country page during projection must preserve the last viewer
// until the GUI can compare it with the next publication.
fn clear_country_navigation() {
    PREVIOUS.lock().unwrap().take();
    LAST_VISIBILITY.set(None);
    INITIALIZED_PAGES.replace([0; TABS.len()]);
    clear_layout();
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

fn capture(m: &Memory, idler: usize, player: Tag) -> Result<Panels> {
    let controls = controls(m, idler)?;
    let roots = &controls.roots;
    let prior = previous().filter(|p| p.navigation.same_binding(player, &controls));
    let binding = prior.as_ref().filter(|p| p.scene.current()).map_or_else(|| panel_bus().next_binding_lifetime(), |p| p.navigation.binding);
    let mut ready = [false; 14];
    for (i, &root) in roots.pages.iter().enumerate() {
        ready[i] = root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 && m.u8(root + PROHIBITED)? == 0;
    }
    let mut scene = scene::capture(m, roots, &ready)?;
    if let Some(prior) = prior {
        scene.inherit(&prior.scene);
    }
    LAST_VISIBILITY.set(Some(scene.selection(controls.selection()).selected()));
    let navigation = Arc::new(Navigation { controls, player, ready, binding, generation: actions::generation() });
    Ok(Panels(Some(Arc::new(Prepared { navigation, scene, touched: AtomicU16::new(0) }))))
}

fn adopt_viewer(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    let current = (idler, root.session, root.incarnation, root.viewer);
    if LAST_ADOPTED_VIEWER.get() == Some(current) {
        return Ok(());
    }
    let prior = LAST_ADOPTED_VIEWER.replace(Some(current));
    let pass = widgets::WidgetPass::new(m, &uses_ordered_inputs);
    let interface = m.ptr(idler + 0x1178)?;
    if interface != 0 {
        let observing = matches!(root.viewer, Viewer::Observe { .. });
        for (slot, name) in
            [(GuiWindow::FIND_ICON, c"observer_bg"), (GuiWindow::FIND_BUTTON, c"observer_select_country"), (GuiWindow::FIND_BUTTON, c"observer_unselect")]
        {
            let control = pass.find(interface, slot, name)?;
            if control != 0 {
                pass.scripted(control, observing)?;
            }
        }
    }
    let _ = sync_country_view_lock(m, idler, root.viewer.acting_country().is_none(), &uses_ordered_inputs);
    topbar::invalidate();
    let own_tag = |viewer| match viewer {
        Viewer::Player(tag) => Some(tag),
        Viewer::Observe { .. } => None,
    };
    if prior.is_some_and(|(old_idler, _, incarnation, viewer)| old_idler == idler && incarnation == root.incarnation && own_tag(viewer) != own_tag(root.viewer))
    {
        let _ = close_conflicting_panels(m, idler);
        pass.window(m.ptr(idler + InGameIdler::MENU)?, false)?;
        map_prompts::colony::adopt_viewer(m, idler, root)?;
        crate::host().bump_gui_reuse_epoch();
    } else if pass.changed.get() {
        crate::host().bump_gui_reuse_epoch();
    }
    Ok(())
}

fn country_page_ready_to_reveal(index: usize, target: usize, lease: &PublicationLease<'_>) -> bool {
    match index {
        0 | 1 | 9 => development::ready_to_reveal(index, lease),
        2 | 3 | 13 => governance::ready_to_reveal(target, lease),
        4 | 5 | 12 => foreign::ready_to_reveal(index, lease),
        6 | 7 | 8 | 10 | 11 => internal::ready_to_reveal(target, lease),
        _ => false,
    }
}

fn ensure_open_country_page_elements(m: &Memory, idler: usize) {
    if !uses_ordered_inputs() || !on_gui_thread() || idler == 0 {
        return;
    }
    let Ok(now) = displayed_selection(m, idler) else { return };
    let Some(index) = now.selected() else { return };
    let Ok(first) = pages(m, idler) else { return };
    let Ok(page) = m.ptr(first + 8 * index) else { return };
    if page == 0 {
        return;
    }
    let Ok(target) = m.ptr(page + ROOT) else { return };
    if target == 0 || m.u8(target + GuiWindow::DEAD) != Ok(0) || INITIALIZED_PAGES.with_borrow(|init| init[index] == target) {
        return;
    }
    let Some(lease) = host().acquire().filter(|l| !l.is_revoked()) else { return };
    if !country_page_ready_to_reveal(index, target, lease.as_ref()) {
        return;
    }
    let pass = widgets::WidgetPass::new(m, &uses_ordered_inputs);
    if scene::show_open_page_elements(&pass, target).is_ok() {
        INITIALIZED_PAGES.with_borrow_mut(|init| init[index] = target);
        pass::invalidate_projection();
        crate::host().bump_gui_reuse_epoch();
    }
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

fn displayed_selection(m: &Memory, idler: usize) -> Result<Selection> {
    if let Some(p) = projected_scene().filter(|p| p.navigation.controls.roots.idler == idler && Some(p.navigation.player) == player()) {
        return Ok(p.scene.selection(p.navigation.controls.selection()));
    }
    selection(m, idler)
}

// Native dispatch can outlive the publication. Keep only the immutable
// control keys, player and the selection that supplied this binding.
#[derive(Clone)]
pub struct Context {
    navigation: Arc<Navigation>,
    before: Selection,
}

impl PartialEq for Context {
    fn eq(&self, other: &Self) -> bool {
        self.navigation.binding == other.navigation.binding && self.before == other.before
    }
}
impl Eq for Context {}

pub fn resolve(idler: usize, owner: usize) -> Option<Action> {
    if let Some(action) = ACTIVE.with_borrow(|active| {
        let p = active.0.as_ref()?;
        if idler != p.navigation.controls.roots.idler || player() != Some(p.navigation.player) {
            return None;
        }
        // Several page changes can share one sealed frame.
        let live_before = selection(&Memory { base: 0 }, idler).unwrap_or_else(|_| p.navigation.controls.selection());
        let before = p.scene.selection(live_before);
        if let Some(intent) = p.navigation.resolve(before, owner) {
            let host = if owner == p.navigation.controls.shield {
                p.navigation.controls.roots.topbar
            } else if before.open && owner == p.navigation.controls.close[before.last] {
                p.navigation.controls.roots.pages[before.last]
            } else {
                p.navigation.controls.roots.common
            };
            return Some(Action::page_bound(
                Context { navigation: p.navigation.clone(), before },
                Command::navigation(intent),
                HostWindowId::from_addr(host),
                p.navigation.binding,
                BindingScope::Navigation { player: p.navigation.player, page_index: before.selected().and_then(CountryPageIndex::try_from_usize) },
                IntendedChange::Navigate(intent),
            ));
        }
        None
    }) {
        return Some(action);
    }

    // Check projected `custom_gui` controls (including mission preview buttons,
    // topbar, target-country panels, and province panels).
    let control_id = DisplayedObjectId::from_addr(owner);
    let bound = scripted::bound_scripted_control(control_id)?;
    if !bound.visible || !bound.eligible {
        return None;
    }
    let click = bound.click?;
    let intended = IntendedChange::ClickCustomButton { button_name: click.button_name.clone(), target_country: click.target_country, province: click.province };
    let order = bound.bound_action?;
    Some(Action::scripted(order, bound.host_window, bound.lifetime, BindingScope::Scripted(bound.scope), intended, bound.open_country))
}

impl Context {
    pub(crate) fn current(&self, m: &Memory, owner: usize, expected: &Command) -> Result<Option<CurrentBinding>> {
        let nav = &self.navigation;
        let idler = nav.controls.roots.idler;
        if nav.generation != actions::generation() || player() != Some(nav.player) {
            return Ok(None);
        }
        let live = controls(m, idler)?;
        let selected = projected_scene().filter(|p| p.navigation.binding == nav.binding).map_or(live.selection(), |p| p.scene.selection(live.selection()));
        if !nav.controls.same_windows(&live) || selected != self.before {
            return Ok(None);
        }
        if let Some(intent) = expected.intent() {
            let host = if owner == live.shield {
                live.roots.topbar
            } else if self.before.open && owner == live.close[self.before.last] {
                live.roots.pages[self.before.last]
            } else {
                live.roots.common
            };
            return Ok(nav.accepts_release(&live, selected, owner, intent).then_some(CurrentBinding {
                command: expected.clone(),
                host: HostWindowId::from_addr(host),
                lifetime: nav.binding,
                scope: BindingScope::Navigation { player: nav.player, page_index: self.before.selected().and_then(CountryPageIndex::try_from_usize) },
                intended: IntendedChange::Navigate(intent),
            }));
        }
        Ok(None)
    }
}

pub use builders::{close_builder_on_gui, ledger_button_on_gui, open_builder_on_gui, toggle_ledger_on_gui};
pub use provinces::{close_map_panels, close_province_panels};

pub fn owns_passthrough_button(hit: DisplayedObjectId) -> bool {
    outliner::owns_button(hit.addr()) || host().alert_owns_button(hit.addr()) || map_prompts::owns_button(hit.addr()) || units::owns_drag(hit)
}

pub fn in_exclusive_normal_pass() -> bool {
    host().has_normal_lease()
}

pub fn navigation_changed() -> bool {
    previous().is_some_and(|p| p.touched.load(Ordering::Acquire) != 0)
}

fn navigation_scene(m: &Memory, idler: usize) -> Result<Arc<Prepared>> {
    let player = player().ok_or("missing country viewer")?;
    if let Some(p) = ACTIVE.with_borrow(|a| a.0.clone()).or_else(previous) {
        if p.scene.current() && p.navigation.same_binding(player, &controls(m, idler)?) {
            return Ok(p);
        }
    }
    let p = capture(m, idler, player)?.0.ok_or("missing country scene")?;
    *PREVIOUS.lock().unwrap() = Some(p.clone());
    Ok(p)
}

pub fn open_country_page(m: &Memory, idler: usize, page: CountryPageIndex) -> Result<()> {
    let _pass = GuiPassGuard::enter(m, Some(idler));
    let p = navigation_scene(m, idler)?;
    let nav = &p.navigation;
    let after = Selection { last: page.as_usize(), open: true };
    if !nav.ready[after.last] {
        return Err("country page unavailable".into());
    }
    let before = displayed_selection(m, idler)?;
    transition(m, idler, &p, Intent { player: nav.player, before, after, binding: nav.binding })
}

fn close_open_country_roots(m: &Memory, idler: usize, valid: &dyn Fn() -> bool) -> Result<bool> {
    let controls = controls(m, idler)?;
    let was_open = controls.roots.selected.is_some() || m.u8(controls.roots.common + GuiWindow::OPEN)? != 0;
    if !was_open {
        return Ok(false);
    }
    let missions_open = controls.selection().selected() == Some(7) || (controls.roots.pages[7] != 0 && m.u8(controls.roots.pages[7] + GuiWindow::OPEN)? != 0);
    let pass = widgets::WidgetPass::new(m, valid);
    for &root in &controls.roots.pages {
        if root != 0 {
            pass.hide_root(root)?;
            snap_page(&pass, root, m.u64(root + scene::HIDE)? as usize)?;
        }
    }
    pass.window(controls.roots.common, false)?;
    snap_page(&pass, controls.roots.common, m.u64(controls.roots.common + scene::HIDE)? as usize)?;
    move_country_chat(&pass, idler, false)?;
    let other = m.ptr(idler + 0x10e8)?;
    if other != 0 {
        GameFunction::<2>::at(0x1aa090).call(m, [other + 0x140, std::ptr::from_ref(&idler) as usize])?;
    }
    defer_native_pause_removal(HostWindowId::from_addr(controls.roots.common));
    if missions_open {
        internal::leave_missions(m, idler);
    }
    clear_country_navigation();
    pass::invalidate_projection();
    crate::host().bump_gui_reuse_epoch();
    Ok(true)
}

pub fn close_country_pages(m: &Memory, idler: usize) -> Result<bool> {
    if idler == 0 || m.ptr(idler + COMMON)? == 0 {
        return Ok(false);
    }
    let _pass = GuiPassGuard::enter(m, Some(idler));
    if player().is_none() {
        return close_open_country_roots(m, idler, &uses_ordered_inputs);
    }
    let p = navigation_scene(m, idler)?;
    let nav = &p.navigation;
    let mut before = displayed_selection(m, idler)?;
    if !before.open && m.u8(nav.controls.roots.common + GuiWindow::OPEN)? == 0 {
        return Ok(false);
    }
    before.open = true;
    transition(m, idler, &p, Intent { player: nav.player, before, after: Selection { open: false, ..before }, binding: nav.binding })?;
    Ok(true)
}

pub fn sync_country_view_lock(m: &Memory, idler: usize, locked: bool, valid: &dyn Fn() -> bool) -> Result<bool> {
    if idler == 0 {
        return Ok(false);
    }
    if locked {
        let _ = close_country_pages(m, idler);
        if previous().is_some() {
            clear_country_navigation();
        }
    }
    if m.u8(idler + COUNTRY_VIEW_LOCKED)? != u8::from(locked) {
        m.write(idler + COUNTRY_VIEW_LOCKED, &[u8::from(locked)])?;
        crate::host().bump_gui_reuse_epoch();
    }
    let pass = widgets::WidgetPass::new(m, valid);
    let Ok(controls) = controls(m, idler) else {
        let top = m.ptr(idler + TOP)?;
        if top != 0 {
            let topbar = m.ptr(top + TOP_WINDOW)?;
            let shield = find_button_direct(m, topbar, c"player_shield")?;
            if shield != 0 && m.vslot(shield, GuiElement::ENABLE)? != 0 {
                pass.enabled(widgets::Button(shield), !locked)?;
            }
        }
        if pass.changed.get() {
            crate::host().bump_gui_reuse_epoch();
        }
        return Ok(false);
    };
    for button in controls.roots.tabs[..12].iter().copied().chain([controls.shield]) {
        if button != 0 && m.vslot(button, GuiElement::ENABLE)? != 0 {
            pass.enabled(widgets::Button(button), !locked)?;
        }
    }
    if pass.changed.get() {
        crate::host().bump_gui_reuse_epoch();
    }
    Ok(true)
}

pub fn apply(m: &Memory, idler: usize, intent: Intent) -> Result<()> {
    let p = navigation_scene(m, idler)?;
    if p.navigation.binding != intent.binding || p.navigation.player != intent.player || displayed_selection(m, idler)? != intent.before {
        return Err("stale country navigation".into());
    }
    transition(m, idler, &p, intent)
}

pub fn close_conflicting_panels(m: &Memory, idler: usize) -> Result<()> {
    let _pass = GuiPassGuard::enter(m, Some(idler));
    close_country_pages(m, idler)?;
    clear_map_views(m, idler)?;
    mechanics::close_all_on_gui(m, idler)
}

pub fn open_diplomacy(m: &Memory, idler: usize, target: Tag) -> Result<()> {
    let _pass = GuiPassGuard::enter(m, Some(idler));
    if with_active_lease(|lease| lease.countries().contains_tag(target)) != Some(true) {
        return Ok(());
    }
    open_country_page(m, idler, CountryPageIndex::try_from_usize(4).unwrap())?;
    foreign::select_diplomacy_target(m, idler, target)
}

pub fn refresh_army_panel(m: &Memory, panel_addr: usize) {
    host().refresh_army_panel(m, panel_addr);
}

pub fn close_extension_panels() {
    host().close_extension_panels();
}

pub fn clear_map_views(m: &Memory, idler: usize) -> Result<()> {
    if let Some(root) = pass::input_root() {
        host().clear_map(m, idler, root)?;
    }
    provinces::close_all_on_gui(m, idler)?;
    builders::close_all_on_gui(m, idler)?;
    close_extension_panels();
    Ok(())
}

fn move_country_chat(pass: &widgets::WidgetPass<'_>, idler: usize, opening: bool) -> Result<()> {
    let m = pass.m;
    let chat = m.ptr(idler + 0x1178)?;
    if chat != 0 && m.vslot(chat, GuiWindow::FIND_LIST_BOX)? != 0 {
        let list = pass.listbox(chat, b"chat_list")?;
        if list != 0 && m.vslot(list, 0x90)? != 0 {
            let position = if opening {
                let x = m.i32(idler + 0x1438)?.wrapping_add(0x3b0) as u32;
                x as usize | ((m.u32(idler + 0x143c)? as usize) << 32)
            } else {
                m.u64(idler + 0x1438)? as usize
            };
            pass.set(list, 0x90, &[list, position])?;
        }
    }
    Ok(())
}

// Cancel the slide and keep the controller's destination and the node in sync.
fn snap_page(pass: &widgets::WidgetPass<'_>, root: usize, position: usize) -> Result<()> {
    for (slot, value) in [(0x248, 0), (0x250, 0), (0x2e8, position), (GuiWindow::SET_POSITION, position)] {
        if pass.m.vslot(root, slot)? != 0 {
            pass.set(root, slot, &[root, value])?;
        }
    }
    if pass.m.vslot(root, 0x2f8)? != 0 && pass.call(root, 0x2f8, &[root])? & 0xff != 0 && pass.m.vslot(root, 0x2c8)? != 0 {
        pass.set(root, 0x2c8, &[root, 0])?;
    }
    Ok(())
}

fn show_country_page(pass: &widgets::WidgetPass<'_>, p: &Prepared, index: usize, switching: bool) -> Result<()> {
    let m = pass.m;
    let roots = &p.navigation.controls.roots;
    let idler = roots.idler;
    let target = roots.pages[index];
    m.write(idler + CURRENT, &(index as u32).to_le_bytes())?;
    m.write(idler + 0x1144, &[0])?;
    // Hiding only the root preserves the controls set by the page controller.
    for (i, &root) in roots.pages.iter().enumerate() {
        if i != index {
            pass.hide_root(root)?;
        }
    }
    for (i, &tab) in roots.tabs.iter().enumerate() {
        if tab != 0 {
            pass.button_frame(widgets::Button(tab), if i == index { 2 } else { 1 })?;
        }
    }
    p.scene.prepare_captions(m, target, roots.common)?;
    if switching {
        snap_page(pass, target, m.u64(target + scene::SHOW)? as usize)?;
        pass.set(target, GuiWindow::SHOW_ROOT, &[target])?;
    } else {
        pass.slide_show_root(target)?;
    }
    // The game's initial slide hide also hid the controls. Restore them once
    // per page once its initial on-demand snapshot is ready so opening a fresh
    // tab never flashes unpopulated `.gui` placeholders before projection runs.
    let ready_now = with_active_lease(|lease| country_page_ready_to_reveal(index, target, lease))
        .or_else(|| host().acquire().filter(|l| !l.is_revoked()).map(|lease| country_page_ready_to_reveal(index, target, lease.as_ref())))
        .unwrap_or(false);
    if ready_now && INITIALIZED_PAGES.with_borrow(|init| init[index] != target) {
        scene::show_open_page_elements(pass, target)?;
        INITIALIZED_PAGES.with_borrow_mut(|init| init[index] = target);
    }
    for window in [target, roots.topbar, roots.common, m.ptr(idler + scene::FRONT)?] {
        if window != 0 && m.vslot(window, GuiWindow::RAISE_NODE)? != 0 {
            pass.set(window, GuiWindow::RAISE_NODE, &[window])?;
        }
    }
    if switching {
        snap_page(pass, roots.common, m.u64(roots.common + scene::SHOW)? as usize)?;
        if m.vslot(roots.common, GuiWindow::IS_SLIDE_CLOSING)? != 0 && pass.call(roots.common, GuiWindow::IS_SLIDE_CLOSING, &[roots.common])? & 0xff != 0 {
            let gui = roots.common + GuiWindow::GUI;
            pass.set(gui, window_gui::SHOW, &[gui])?;
        } else {
            pass.window(roots.common, true)?;
        }
    } else {
        pass.slide_show(roots.common)?;
        move_country_chat(pass, idler, true)?;
    }
    use eu4_harmony_core_native::objects::{application::globals::SETTINGS, gui::globals::OTHER_CAMERA};
    if m.u8(m.at(OTHER_CAMERA)).unwrap_or(0) != 0 {
        if !switching && m.ptr(m.at(SETTINGS)).is_ok_and(|s| s != 0 && m.u8(s + 0x257).unwrap_or(0) != 0) {
            crate::host().reserve_window_pause_hold(HostWindowId::from_addr(roots.common));
        }
        let other = m.ptr(idler + 0x10e8)?;
        if other != 0 {
            GameFunction::<2>::at(0x143ba40).call(m, [other, idler])?;
        }
    }
    Ok(())
}

fn transition(m: &Memory, idler: usize, p: &Prepared, intent: Intent) -> Result<()> {
    if intent.after == intent.before {
        return Ok(());
    }
    let roots = &p.navigation.controls.roots;
    local_preview(m, idler, intent)?;
    let pass = widgets::WidgetPass::new(m, &uses_ordered_inputs);
    if intent.after.open {
        clear_map_views(m, idler)?;
        mechanics::close_all_on_gui(m, idler)?;
        dialogs::war::close_on_transition(m, idler)?;
        let focus = m.ptr(idler + 0x10d0)?;
        if focus != 0 && m.vslot(focus + GuiWindow::GUI, 0x108)? != 0 {
            let gui = focus + GuiWindow::GUI;
            pass.call(gui, 0x108, &[gui])?;
        }
    }
    p.scene.native_visibility();
    REBUILD.set(true);
    p.touched.store(u16::MAX, Ordering::Release);
    crate::host().bump_gui_reuse_epoch();
    if let Some(index) = intent.after.selected() {
        show_country_page(&pass, p, index, intent.before.open)?;
    } else {
        for &root in &roots.pages {
            if root != 0 {
                pass.hide_root(root)?;
                snap_page(&pass, root, m.u64(root + scene::HIDE)? as usize)?;
            }
        }
        pass.window(roots.common, false)?;
        snap_page(&pass, roots.common, m.u64(roots.common + scene::HIDE)? as usize)?;
        move_country_chat(&pass, idler, false)?;
        // This second list belongs to the GUI and stores the idler itself.
        // Only the simulation can remove the common window from PauseState.
        let other = m.ptr(idler + 0x10e8)?;
        if other != 0 {
            GameFunction::<2>::at(0x1aa090).call(m, [other + 0x140, std::ptr::from_ref(&idler) as usize])?;
        }
        defer_native_pause_removal(HostWindowId::from_addr(roots.common));
    }
    if intent.before.selected() == Some(7) && intent.after.selected() != Some(7) {
        internal::leave_missions(m, idler);
    }
    // Local navigation changes the displayed hosts even on a pinned publication.
    pass::invalidate_projection();
    if let Some(index) = intent.after.selected() {
        let host = HostWindowId::from_addr(roots.pages[index]);
        with_active_lease(|lease| scripted::reproject_host(m, host, lease));
    }
    Ok(())
}

thread_local! {
    static LAST_ADOPTED_VIEWER: Cell<Option<(usize, SessionId, WorldIncarnation, Viewer)>> = const { Cell::new(None) };
    static LAST_VISIBILITY: Cell<Option<Option<usize>>> = const { Cell::new(None) };
    static INITIALIZED_PAGES: RefCell<[usize; TABS.len()]> = const { RefCell::new([0; TABS.len()]) };
}

fn selection(m: &Memory, idler: usize) -> Result<Selection> {
    let first = pages(m, idler)?;
    let last = m.u32(idler + CURRENT)? as usize;
    if last >= TABS.len() {
        return Err("invalid country page".into());
    }
    for i in 0..TABS.len() {
        let page = m.ptr(first + 8 * i)?;
        if page == 0 {
            continue;
        }
        let root = m.ptr(page + ROOT)?;
        if root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 && m.u8(root + GuiWindow::OPEN)? != 0 {
            return Ok(Selection { open: true, last });
        }
    }
    Ok(Selection { open: false, last })
}

fn after_visibility(call: &mut Call) {
    // A native transition can recursively hide even the unselected pages.
    INITIALIZED_PAGES.replace([0; TABS.len()]);
    if !uses_ordered_inputs() || sliders::applying_writeback() || call.faulted() {
        return;
    }
    let m = call.memory();
    let idler = call.arg(0);
    let _pass = GuiPassGuard::enter(&m, Some(idler));
    if pass::input_root().is_none() {
        return;
    }
    if let Ok(now) = selection(&m, idler) {
        if let Some(p) = projected_scene().filter(|p| p.navigation.controls.roots.idler == idler) {
            p.scene.native_visibility();
            p.touched.store(u16::MAX, Ordering::Release);
            pass::invalidate_projection();
            crate::host().bump_gui_reuse_epoch();
            REBUILD.set(true);
        }
        if LAST_VISIBILITY.get() != Some(now.selected()) {
            pass::invalidate_projection();
            let _ = preview(now, EconomyPricingAction::VisibilityOnly);
        }
    }
}

fn submit_preview(m: &Memory, action: EconomyPricingAction) -> Result<()> {
    let idler = gui_idler_addr();
    let now = displayed_selection(m, idler).unwrap_or(Selection { last: 0, open: false });
    preview(now, action)
}

fn preview(now: Selection, action: EconomyPricingAction) -> Result<()> {
    let root = pass::input_root().ok_or("missing country publication")?;
    let payload = InputPayload::EconomyPreview(EconomyPreviewInput {
        any_country_page_open: now.open,
        selected_page: now.selected().and_then(CountryPageIndex::try_from_usize),
        action,
    });
    GuiInputs::batch(root, vec![OrderedInput::new(next_input_serial(), root.session, root.incarnation, root.viewer_serial, payload)])
        .map_err(|e| format!("economy preview skipped: {e:?}"))?;
    LAST_VISIBILITY.set(Some(now.selected()));
    Ok(())
}

fn local_preview(m: &Memory, idler: usize, intent: Intent) -> Result<()> {
    if !uses_ordered_inputs() {
        return Ok(());
    }
    if intent.before.selected() == Some(0) && intent.after.selected() != Some(0) {
        let page = m.ptr(pages(m, idler)?)?;
        sliders::commit(m, page).map_err(|e| format!("maintenance skipped: {e:?}"))?;
    }
    let action = if intent.after.selected() == Some(0) {
        EconomyPricingAction::SeedFromCountrySettings { actor: intent.player }
    } else {
        EconomyPricingAction::VisibilityOnly
    };
    preview(intent.after, action)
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
