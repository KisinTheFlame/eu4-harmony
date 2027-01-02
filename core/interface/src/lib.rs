//! Native game `.gui` interface integration: host-window element binding,
//! extension windows and pop-ups, window ordering, and native tooltips.

#[macro_use]
extern crate eu4_harmony_core_base;

pub(crate) mod bound_element;
mod native_gui;
pub use native_gui::has_active_subscription;
pub mod tooltips;
mod truncated_text;
pub use truncated_text::text_local_position;
pub mod ui;
pub mod window_ordering;
pub mod windows;

use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooks::Call,
    layout::NativeObject,
    memory::Memory,
    objects::{
        campaign::Tag,
        gui::{classes, functions},
        GuiButton, GuiElement, GuiWindow, MainMenu, MainMenuFirstPage,
    },
    points::Point,
};
use eu4_harmony_core_render::drawing::{
    input_active,
    interaction::{Progress, Remaining},
    panels::with_interface_session,
    SceneInput,
};
use eu4_harmony_core_world as world;
use eu4_harmony_remote::CountryTag;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    OnceLock,
};

const BASE_BUTTON_DESTROY: usize = 0x15ae130;
const BUTTON_DESTROY: usize = 0x10b5670;
/// Root window deleting destructor, reached from the GUI manager's sweep.
const WINDOW_DELETE: usize = 0x1546510;
const MENU_FRAME: usize = 0x10d2e80;

/// Sprite name for non-moveable framework window frames and extension windows
/// (all button states keep the panel's original colors).
pub(crate) const FIXED_BACKGROUND_SPRITE: &str = "GFX_eu4harmony_fixed_window_background";

/// Resolves a truncated single-line `CEditBox` tooltip, reading the native
/// tooltip's main string only when needed. A failed read cancels the merge.
pub type EditBoxTooltip = fn(&Memory, usize, &mut dyn FnMut() -> Option<Vec<u8>>) -> Option<Vec<u8>>;

/// Functions supplied by `app` so `interface` never depends on
/// `lua`, `speed`, `text`, or `framework_ui`.
pub struct InterfaceHooks {
    pub mod_id: fn(usize) -> Option<String>,
    pub on_main_menu_frame: fn(usize, bool),
    pub pointer_over_framework_ui: fn() -> bool,
    pub edit_box_tooltip: EditBoxTooltip,
}

static HOOKS: OnceLock<InterfaceHooks> = OnceLock::new();

pub fn set_hooks(hooks: InterfaceHooks) {
    let _ = HOOKS.set(hooks);
}

/// Run input first so hit testing sees the final layout for this turn.
pub fn interact(m: &Memory, idler: usize, modal: bool, input: &SceneInput) -> Progress {
    let mut progress = Progress::default();
    let available = window_ordering::interact(m, idler, modal, &mut progress);
    // A native control setter can pump a reset before the next hit test.
    if !input_active(idler, input) {
        return progress;
    }
    if let Err(error) = tooltips::advance(m, idler, input, available, &mut progress) {
        if eu4_harmony_core_render::drawing::panels::uses_ordered_inputs() {
            progress.remaining = Remaining::Empty;
            log_once!("ui: tooltip update failed: {error}");
        } else {
            progress.remaining = Remaining::World;
            log_once!("tooltip display deferred to the native input pass: {error}");
        }
    }
    progress
}

/// Remember input left on a projected country page and verify its target
/// against the current controls before native dispatch.
pub use window_ordering::{recheck_input, reserve_input};

/// Plans all host-window `.gui` splices for startup: mod interface fragments,
/// adapted button areas, and panel button strip entry buttons.
pub fn plan_ui(
    mods: &[eu4_harmony_core_base::mods::DiscoveredMod],
    include: impl Fn(usize) -> bool,
    plan: &mut eu4_harmony_core_native::splice::Plan,
) -> (Vec<String>, Vec<eu4_harmony_core_base::hosts::Host>) {
    let (notes, frames) = ui::splice_mod_fragments(mods, include, plan);
    windows::splice_entries(plan);
    (notes, frames)
}

pub(crate) fn mod_id(extension: usize) -> Option<String> {
    HOOKS.get().and_then(|h| (h.mod_id)(extension))
}

pub(crate) fn in_game(m: &Memory) -> bool {
    with_interface_session(|p| p.player().actor_country.is_some(), || world::context(m).is_ok()).unwrap_or(false)
}

pub(crate) fn modifiers_held() -> eu4_harmony_core_render::input::HeldModifiers {
    eu4_harmony_core_render::input::modifiers_held()
}

fn on_main_menu_frame(frontend: usize, show_corner: bool) {
    if let Some(h) = HOOKS.get() {
        (h.on_main_menu_frame)(frontend, show_corner);
    }
}

pub(crate) fn pointer_over_framework_ui() -> bool {
    HOOKS.get().is_some_and(|h| (h.pointer_over_framework_ui)())
}

pub(crate) fn edit_box_tooltip(m: &Memory, target: usize, existing: &mut dyn FnMut() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    HOOKS.get().and_then(|h| (h.edit_box_tooltip)(m, target, existing))
}

/// Resolves tooltip text owned directly by a spliced or extension GUI control.
pub fn managed_tooltip(hit: usize) -> Option<Vec<u8>> {
    windows::managed_tooltip(hit).or_else(|| ui::managed_tooltip(hit)).or_else(|| multiplayer_tooltip(hit))
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ShieldResolution {
    /// The session is not ready for a lookup. Keep the request for the next frame.
    Deferred,
    /// The player observes with no country in view and no explicit tag was given.
    NoActor,
    Resolved(Tag),
}

/// A shield needs a complete packed tag from the same session as the lookup.
/// Only an invalid or unknown country permanently rejects the request.
pub(crate) fn resolve_shield_country(m: &Memory, named: Option<&str>) -> Result<ShieldResolution> {
    use ShieldResolution::{Deferred, NoActor, Resolved};

    let parse = |letters: &str| match letters.as_bytes() {
        &[a, b, c] if letters.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) => Ok(CountryTag([a, b, c])),
        _ => Err(format!("{letters:?} is not a tag")),
    };
    let parsed = named.map(parse).transpose()?;
    with_interface_session(
        |p| {
            let countries = p.countries().summaries();
            if countries.is_empty() {
                return Ok(Deferred);
            }
            let missing = |name: CountryTag| eu4_harmony_remote::checks::countries::not_found(&name.to_string()).message;
            let country = if let Some(name) = parsed {
                countries.iter().find(|c| c.tag.letters() == name.0 && c.tag.valid()).ok_or_else(|| missing(name))?
            } else {
                let Some(actor) = p.player().actor_country.filter(|tag| tag.valid()) else { return Ok(NoActor) };
                countries.iter().find(|c| c.tag == actor).ok_or_else(|| missing(CountryTag(actor.letters())))?
            };
            Ok(Resolved(country.tag))
        },
        || {
            let country = if let Some(name) = parsed {
                world::world_context_any(m).and_then(|ctx| world::country_named(m, &ctx, name))
            } else {
                world::context(m).map(|ctx| ctx.player)
            };
            match country {
                Ok(tag) => Ok(Resolved(tag)),
                Err(e) if e.status == world::Status::NoCountry => Ok(NoActor),
                Err(e) if e.status == world::Status::NotFound => Err(e.message),
                Err(e) => {
                    log_once!("windows: shield lookup deferred: {}", e.message);
                    Ok(Deferred)
                }
            }
        },
    )
    .unwrap_or(Ok(Deferred))
}

/// Whether the main menu shows its first page ([`MainMenu::PAGE`];
/// `0x10daf60` switches pages).
fn main_menu_page(m: &Memory, menu: MainMenu) -> Result<bool> {
    if !menu.is_class(m, classes::MAIN_MENU)? {
        return Err("unexpected main menu object".into());
    }
    Ok(menu.page(m)? == MainMenu::FIRST_PAGE)
}

/// The native main-menu multiplayer button while page 0 is alive, kept disabled
/// because Harmony currently supports single player only.
static MULTIPLAYER_BUTTON: AtomicUsize = AtomicUsize::new(0);

/// Tooltip text for the disabled main-menu multiplayer button when hovered.
/// Rendered by EU4's native `ToolTip_Font`, so it follows the startup session
/// language (`lang::player()`) whose font pages are loaded rather than `lang::ui()`.
pub(crate) fn multiplayer_tooltip(target: usize) -> Option<Vec<u8>> {
    if target == 0 || MULTIPLAYER_BUTTON.load(Ordering::Relaxed) != target {
        return None;
    }
    let words = eu4_harmony_core_base::loc::framework(eu4_harmony_core_base::lang::player(), "EU4HARMONY_MULTIPLAYER_UNSUPPORTED", &[]);
    Some(eu4_harmony_core_native::game_text::from_str(&words))
}

/// Finds `multi_player_button` inside page 0's `mainmenu_panel_bottom` and
/// disables it so the game's per-frame Steam and window refresh (`0x10eff90`,
/// `0x10f0860`) cannot re-enable it.
fn disable_multiplayer_button(m: &Memory, menu: MainMenu) -> Result<()> {
    if menu.pages(m)? == 0 {
        return Err("main menu has no pages array".into());
    }
    let page0 = MainMenuFirstPage::from_addr(menu.page_interface(m, MainMenu::FIRST_PAGE)?).ok_or("unexpected main menu first page object")?;
    if !page0.is_class(m, classes::MAIN_MENU_FIRST_PAGE)? {
        return Err("unexpected main menu first page object".into());
    }
    let mainmenu = page0.window(m)?.ok_or("unexpected main menu root window")?;
    if !mainmenu.is_class(m, classes::WINDOW)? {
        return Err("unexpected main menu root window".into());
    }
    let entries = mainmenu.subwindows().read(m, eu4_harmony_core_native::containers::MOST).map_err(|_| "unexpected main menu subwindows vector")?;
    let mut panel: Option<GuiWindow> = None;
    for entry in entries.into_iter().take(64) {
        if entry.name().read(m).is_ok_and(|name| name == b"mainmenu_panel_bottom") {
            panel = entry.window(m)?;
            break;
        }
    }
    let Some(panel) = panel else {
        return Err("mainmenu_panel_bottom subwindow not found".into());
    };
    if !panel.is_class(m, classes::WINDOW)? {
        return Err("mainmenu_panel_bottom subwindow not found".into());
    }
    let Some(button) = native_gui::lookup(m, panel, (GuiWindow::FIND_BUTTON, functions::FIND_BUTTON), "multi_player_button")? else {
        return Err("multi_player_button not found".into());
    };
    if !button.is_class(m, classes::BUTTON)? {
        return Err("multi_player_button not found".into());
    }
    if native_gui::element_name(m, button)? != b"multi_player_button" {
        return Err("multi_player_button lookup returned another element".into());
    }
    if button.vslot(m, GuiElement::ENABLE)? != m.at(native_gui::SET_ENABLED) {
        return Err("multi_player_button enable method changed".into());
    }
    native_gui::SET_ENABLED.call(m, [button.addr(), 0])?;
    MULTIPLAYER_BUTTON.store(button.addr(), Ordering::Relaxed);
    Ok(())
}

fn menu_after(call: &mut Call) {
    static PAGE_ERROR_LOGGED: AtomicBool = AtomicBool::new(false);
    static MP_ERROR_LOGGED: AtomicBool = AtomicBool::new(false);
    let m = call.memory();
    if call.faulted() || eu4_harmony_core_base::thread_id() != eu4_harmony_core_base::main_thread() {
        return;
    }
    let menu = MainMenu::from_addr(call.arg(0));
    let show_corner = match menu.ok_or_else(|| "unexpected main menu object".to_string()).and_then(|menu| main_menu_page(&m, menu)) {
        Ok(page) => page,
        // The corner button then shows on every page of the main menu.
        Err(e) => {
            if !PAGE_ERROR_LOGGED.swap(true, Ordering::Relaxed) {
                log!("ui: main menu page unknown: {e}");
            }
            true
        }
    };
    if show_corner {
        if let Err(e) = menu.ok_or_else(|| "unexpected main menu object".to_string()).and_then(|menu| disable_multiplayer_button(&m, menu)) {
            if !MP_ERROR_LOGGED.swap(true, Ordering::Relaxed) {
                log!("ui: could not disable multiplayer button: {e}");
            }
        }
    }
    on_main_menu_frame(call.arg(0), show_corner);
}

fn base_button_destroy(call: &mut Call) {
    let button = call.arg(0);
    native_gui::button_destroyed(button);
    eu4_harmony_core_render::drawing::tooltip_button_destroyed(button);
    if !eu4_harmony_core_native::speed_up::game_path(&eu4_harmony_core_render::drawing::SPEED_UP) {
        eu4_harmony_core_render::drawing::panels::scripted_control_destroyed(eu4_harmony_core_render::drawing::panels::DisplayedObjectId::from_addr(button));
    }
}

fn button_destroy(call: &mut Call) {
    let button = call.arg(0);
    let _ = MULTIPLAYER_BUTTON.compare_exchange(button, 0, Ordering::Relaxed, Ordering::Relaxed);
    if let Some(button) = GuiButton::from_addr(button) {
        ui::button_gone(call.memory(), button);
    }
    base_button_destroy(call);
}

/// Every teardown path of a root window passes here first (notice-window.md §3).
fn window_kill(call: &mut Call) {
    if let Some(window) = GuiWindow::from_addr(call.arg(0)) {
        window_teardown(call.memory(), window);
    }
}

/// Backstop for a root freed without passing through `window_kill`.
fn window_delete(call: &mut Call) {
    if let Some(window) = GuiWindow::from_addr(call.arg(0)) {
        window_teardown(call.memory(), window);
    }
}

fn window_teardown(m: Memory, window: GuiWindow) {
    if !eu4_harmony_core_native::speed_up::game_path(&eu4_harmony_core_render::drawing::SPEED_UP) {
        eu4_harmony_core_render::drawing::panels::scripted_window_destroyed(eu4_harmony_core_render::drawing::panels::HostWindowId::from_addr(window.addr()));
    }
    window_ordering::retire(window);
    ui::window_gone(m, window);
    windows::killed(&m, window);
}

pub fn points() -> Vec<Point> {
    let mut all = native_gui::points();
    all.extend([
        Point::observe(BASE_BUTTON_DESTROY, "40 53 48 83 ec 20 48 8b d9 48 8d 05 00 c2 7e 00", "base button destructor", 1, Some(base_button_destroy), None),
        Point::observe(BUTTON_DESTROY, "48 89 5c 24 08 57 48 83 ec 20 8b da 48 8b f9 e8", "button destructor", 2, Some(button_destroy), None),
        Point::observe(
            native_gui::WINDOW_KILL,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 20 c6 81 f4 00 00 00 01",
            "window kill",
            1,
            Some(window_kill),
            None,
        ),
        Point::observe(
            WINDOW_DELETE,
            "48 89 5c 24 08 57 48 83 ec 20 8b da 48 8b f9 e8 0c 02 00 00 f6 c3 01 74 0d ba 80 0a 00 00",
            "window destructor",
            2,
            Some(window_delete),
            None,
        ),
        Point::observe(MENU_FRAME, "48 8b c4 48 89 58 10 55 56 57 41 54 41 55 41 56", "main menu frame", 2, None, Some(menu_after)),
        Point::keep(0x10db037usize, "41 8b 8e 00 09 00 00 49 8b 86 e8 08 00 00 48 8b 0c c8 48 8b 01 ff 50 18 41 89 be 00 09 00 00", "main menu page switch")
            .uses(&[MainMenu::PAGE]),
    ]);
    all.extend(ui::points());
    all.extend(windows::points());
    all.extend(window_ordering::points());
    all.extend(tooltips::points());
    all.extend(truncated_text::points());
    all
}

#[cfg(test)]
mod tests {
    use super::{
        in_game, resolve_shield_country,
        ShieldResolution::{Deferred, NoActor, Resolved},
        Tag,
    };
    use eu4_harmony_core_native::{
        objects::{campaign::globals, Country, CountryManager, World},
        test_image::{Image, Object},
    };
    use eu4_harmony_core_render::drawing::panels::{
        test_publication_lock, world_executor, CountrySummary, GuiPassGuard, PublishedPlayerState, Revision, SessionId, Viewer,
    };

    pub(crate) const FRA: Tag = Tag(0x0100_0001_0041_5246);
    pub(crate) const ENG: Tag = Tag(0x0100_0002_0047_4e45);
    pub(crate) const OBSERVE: Tag = Tag(0x0107_0000_002d_2d2d);

    pub(crate) fn publish(revision: u64, viewer: Viewer, countries: &[Tag]) {
        publish_actor(revision, viewer, viewer.acting_country(), countries);
    }

    fn publish_actor(revision: u64, viewer: Viewer, actor_country: Option<Tag>, countries: &[Tag]) {
        world_executor()
            .publish_initial(Revision::new(revision), |b| {
                b.set_player(PublishedPlayerState { session_sender: viewer.sender_tag(), actor_country, ..Default::default() })?;
                let summaries = countries.iter().map(|&tag| CountrySummary {
                    interesting_to_viewer: false,
                    known_to_viewer: true,
                    great_power: false,
                    capital_position: None,
                    tag,
                    overlord: None,
                    capital: None,
                    owned_provinces: 0,
                    prestige_milli: 0,
                    treasury_milli: 0,
                    adm_power: 0,
                    dip_power: 0,
                    mil_power: 0,
                    war_taxes_raised: false,
                });
                b.fill_countries(summaries, countries.iter().copied())?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn shield_lookups_keep_the_pass_country_table_and_reject_a_revoked_viewer() {
        let _guard = test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let bus = world_executor();
        let player = Viewer::Player(FRA);
        bus.install_world(true, SessionId::FIRST, player).unwrap();
        publish(1, player, &[FRA, ENG]);
        let pass = GuiPassGuard::enter(m, None);
        publish(2, player, &[FRA]);
        assert!(in_game(m));
        assert_eq!(resolve_shield_country(m, None), Ok(Resolved(FRA)));
        assert_eq!(resolve_shield_country(m, Some("ENG")), Ok(Resolved(ENG)));
        assert_eq!(resolve_shield_country(m, Some("EN")), Err("\"EN\" is not a tag".into()));
        drop(pass);
        assert_eq!(resolve_shield_country(m, Some("ENG")), Err("no country ENG".into()));

        let pass = GuiPassGuard::enter(m, None);
        let observing = |country_in_view| Viewer::Observe { session_sender: OBSERVE, country_in_view };
        let watching = observing(Some(ENG));
        bus.switch_viewer(true, watching).unwrap();
        publish(3, watching, &[FRA, ENG]);
        assert!(!in_game(m));
        assert_eq!(resolve_shield_country(m, None), Ok(Deferred));
        drop(pass);
        assert!(in_game(m));
        assert_eq!(resolve_shield_country(m, None), Ok(Resolved(ENG)));

        let no_country = observing(None);
        bus.switch_viewer(true, no_country).unwrap();
        publish(4, no_country, &[FRA, ENG]);
        assert!(!in_game(m));
        assert_eq!(resolve_shield_country(m, None), Ok(NoActor));
        assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Resolved(FRA)));
        assert_eq!(resolve_shield_country(m, Some("CAS")), Err("no country CAS".into()));
    }

    #[test]
    fn malformed_tags_fail_before_publication_and_empty_country_tables_defer() {
        let _guard = test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let viewer = Viewer::Player(FRA);
        world_executor().install_world(true, SessionId::FIRST, viewer).unwrap();
        for invalid in ["FR", "F!A", "---", "fra"] {
            assert_eq!(resolve_shield_country(m, Some(invalid)), Err(format!("{invalid:?} is not a tag")));
        }
        assert_eq!(resolve_shield_country(m, Some("D01")), Ok(Deferred));
        publish(1, viewer, &[]);
        assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Deferred));
        assert_eq!(resolve_shield_country(m, None), Ok(Deferred));
        publish(2, viewer, &[FRA]);
        assert_eq!(resolve_shield_country(m, None), Ok(Resolved(FRA)));
    }

    #[test]
    fn default_shields_require_the_full_actor_tag_and_named_shields_skip_invalid_tags() {
        let _guard = test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let viewer = Viewer::Player(FRA);
        world_executor().install_world(true, SessionId::FIRST, viewer).unwrap();
        let other_index = Tag(0x0100_0003_0041_5246);
        let invalid = Tag(0x0000_0001_0041_5246);
        publish(1, viewer, &[invalid, other_index]);
        assert_eq!(resolve_shield_country(m, None), Err("no country FRA".into()));
        assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Resolved(other_index)));
        publish(2, viewer, &[other_index, FRA]);
        assert_eq!(resolve_shield_country(m, None), Ok(Resolved(FRA)));
        publish_actor(3, viewer, Some(invalid), &[invalid]);
        assert_eq!(resolve_shield_country(m, None), Ok(NoActor));
        assert_eq!(resolve_shield_country(m, Some("FRA")), Err("no country FRA".into()));
    }

    struct LiveSession {
        image: Image,
        _world: Object,
        _manager: Object,
    }

    fn live_session(player: Tag, in_view: Option<Tag>) -> LiveSession {
        let image = Image::new();
        let world = Object::new(World::IN_VIEW + 8).u64(World::PLAYER, player.0).u64(World::IN_VIEW, in_view.map_or(0, |tag| tag.0));
        let mut table = Object::new(24);
        for tag in [Some(FRA), in_view].into_iter().flatten() {
            table = table.points_to(tag.index() as usize * 8, Object::new(Country::TAG + 8).u64(Country::TAG, tag.0));
        }
        let manager = Object::new(CountryManager::COUNT + 4).points_to(CountryManager::LIST, table).i32(CountryManager::COUNT, 3);
        image.u64(globals::WORLD, world.at() as u64).u64(globals::COUNTRY_MANAGER, manager.at() as u64);
        LiveSession { image, _world: world, _manager: manager }
    }

    #[test]
    fn observe_mode_uses_the_country_in_view_unless_a_shield_names_another_country() {
        let session = live_session(OBSERVE, Some(ENG));
        let check = |m: &super::Memory| {
            assert!(in_game(m));
            assert_eq!(resolve_shield_country(m, None), Ok(Resolved(ENG)));
            assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Resolved(FRA)));
        };
        check(session.image.memory());

        let image = Image::new();
        let m = image.memory();
        let _guard = test_publication_lock();
        let viewer = Viewer::Observe { session_sender: OBSERVE, country_in_view: Some(ENG) };
        world_executor().install_world(true, SessionId::FIRST, viewer).unwrap();
        publish(1, viewer, &[FRA, ENG]);
        let _pass = GuiPassGuard::enter(m, None);
        check(m);
    }

    #[test]
    fn main_thread_shields_wait_for_the_world_but_reject_malformed_tags() {
        let image = Image::new();
        image.u64(globals::WORLD, 0);
        let m = image.memory();
        assert_eq!(resolve_shield_country(m, None), Ok(Deferred));
        assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Deferred));
        assert_eq!(resolve_shield_country(m, Some("FR")), Err("\"FR\" is not a tag".into()));
    }

    #[test]
    fn main_thread_shields_can_name_a_country_with_none_in_view() {
        let session = live_session(OBSERVE, None);
        let m = session.image.memory();
        assert_eq!(resolve_shield_country(m, None), Ok(NoActor));
        assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Resolved(FRA)));
        assert_eq!(resolve_shield_country(m, Some("CAS")), Err("no country CAS".into()));
    }

    #[test]
    fn only_the_main_thread_path_reads_the_live_session() {
        let session = live_session(FRA, None);
        let m = session.image.memory();
        {
            let _guard = test_publication_lock();
            assert!(!in_game(m));
            assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Deferred));
            let bus = world_executor();
            let viewer = Viewer::Player(ENG);
            bus.install_world(true, SessionId::FIRST, viewer).unwrap();
            assert_eq!(resolve_shield_country(m, None), Ok(Deferred));
            publish(1, viewer, &[FRA, ENG]);
            assert_eq!(resolve_shield_country(m, None), Ok(Resolved(ENG)));
            bus.reset_world(true);
            assert_eq!(resolve_shield_country(m, Some("FRA")), Ok(Deferred));
        }
        assert!(in_game(m));
        assert_eq!(resolve_shield_country(m, None), Ok(Resolved(FRA)));
        assert_eq!(resolve_shield_country(m, Some("ENG")), Err("no country ENG".into()));
    }

    #[cfg(not(miri))]
    fn declared_for_tests() -> Vec<super::Point> {
        let mut all = super::points();
        all.extend(eu4_harmony_core_render::points());
        all.extend((eu4_harmony_core_render::drawing::SPEED_UP.points)());
        all.extend(eu4_harmony_core_world::points());
        all.extend(eu4_harmony_core_native::game_heap::points());
        all.extend(eu4_harmony_core_native::game_string::points());
        all.extend(eu4_harmony_core_native::objects::points());
        all
    }

    #[cfg(not(miri))]
    extern "C" fn register_test_points_provider() {
        eu4_harmony_core_native::points::set_fallback_declared(declared_for_tests);
    }

    #[cfg(not(miri))]
    #[used]
    #[unsafe(link_section = ".CRT$XCU")]
    static REGISTER_TEST_POINTS: extern "C" fn() = register_test_points_provider;
}
