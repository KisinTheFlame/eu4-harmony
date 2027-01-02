use super::*;

pub(super) fn tabs(m: &Memory, root: usize) -> Result<usize> {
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

pub(super) fn pages(m: &Memory, idler: usize) -> Result<usize> {
    if idler == 0 {
        return Err("missing GUI idler".into());
    }
    let first = m.ptr(idler + FIRST)?;
    if first == 0 || m.ptr(idler + END)?.checked_sub(first) != Some(8 * TABS.len()) {
        return Err("country pages not initialized".into());
    }
    Ok(first)
}

pub(super) fn controls(m: &Memory, idler: usize) -> Result<Controls> {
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

pub(super) fn capture(m: &Memory, idler: usize, player: Tag) -> Result<Panels> {
    let controls = controls(m, idler)?;
    let roots = &controls.roots;
    let prev = previous();
    let generation = actions::generation();
    let prior = prev.as_ref().filter(|p| p.navigation.generation == generation && p.navigation.same_binding(player, &controls));
    let mut ready = [false; 14];
    for (i, &root) in roots.pages.iter().enumerate() {
        ready[i] = root != 0 && m.u8(root + GuiWindow::DEAD)? == 0 && m.u8(root + PROHIBITED)? == 0;
    }
    let mut scene = scene::capture(m, roots, &ready)?;
    let binding = if let Some(prior) = prior {
        scene.inherit(&prior.scene);
        prior.navigation.binding
    } else {
        if let Some(old) = &prev {
            panel_bus().invalidate_binding(old.navigation.binding);
        }
        panel_bus().next_binding_lifetime()
    };
    LAST_VISIBILITY.set(Some(scene.selection(controls.selection()).selected()));
    let navigation = Arc::new(Navigation { controls, player, ready, binding, generation });
    Ok(Panels(Some(Arc::new(Prepared { navigation, scene, touched: AtomicU16::new(0) }))))
}

pub(super) fn adopt_viewer(m: &Memory, idler: usize, root: PublicationRoot) -> Result<()> {
    let current = (idler, root.session, root.incarnation, root.viewer);
    if LAST_ADOPTED_VIEWER.get() == Some(current) {
        return Ok(());
    }
    let prior = LAST_ADOPTED_VIEWER.replace(Some(current));
    if m.ptr(idler) == Ok(m.at(eu4_harmony_core_native::objects::campaign::classes::MAP_MANAGER)) {
        let _ = m.write(idler + builders::OBSERVER_SELECT_COUNTRY, &[0]);
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingCountryTransition {
    idler: usize,
    player: Tag,
    target_page: usize,
    seeded_economy: bool,
}

thread_local! {
    static PENDING_COUNTRY_TRANSITION: Cell<Option<PendingCountryTransition>> = const { Cell::new(None) };
}

pub(super) fn clear_pending_country_transition() {
    PENDING_COUNTRY_TRANSITION.set(None);
}

pub(super) fn pending_country_page(idler: usize) -> Option<usize> {
    PENDING_COUNTRY_TRANSITION.get().filter(|p| idler == 0 || p.idler == idler).map(|p| p.target_page)
}

pub(super) fn any_country_page_open() -> bool {
    LAST_VISIBILITY.get().flatten().is_some() || PENDING_COUNTRY_TRANSITION.get().is_some()
}

pub(super) fn has_pending_country_transition() -> bool {
    PENDING_COUNTRY_TRANSITION.get().is_some()
}

pub(super) fn retire_country_demands() {
    development::retire_demands();
    governance::retire_demands();
    foreign::retire_demands();
    internal::retire_demands();
}

fn freeze_country_page_bindings(index: usize) {
    match index {
        0 | 1 | 9 => development::freeze_bindings(index),
        2 | 3 | 13 => governance::freeze_bindings(index),
        4 | 5 | 12 => foreign::freeze_bindings(index),
        6 | 7 | 8 | 10 | 11 => internal::freeze_bindings(index),
        _ => {}
    }
}

fn ensure_country_page_demand(m: &Memory, idler: usize, index: usize, root: PublicationRoot) -> Result<bool> {
    match index {
        0 | 1 | 9 => development::ensure_demand(m, idler, index, root),
        2 | 3 | 13 => governance::ensure_demand(m, idler, index, root),
        4 | 5 | 12 => foreign::ensure_demand(m, idler, index, root),
        6 | 7 | 8 | 10 | 11 => internal::ensure_demand(m, idler, index, root),
        _ => Ok(false),
    }
}

fn country_page_ready_to_reveal(m: &Memory, idler: usize, index: usize, lease: &PublicationLease<'_>) -> bool {
    match index {
        0 | 1 | 9 => development::ready_to_reveal(m, idler, index, lease),
        2 | 3 | 13 => governance::ready_to_reveal(m, idler, index, lease),
        4 | 5 | 12 => foreign::ready_to_reveal(m, idler, index, lease),
        6 | 7 | 8 | 10 | 11 => internal::ready_to_reveal(m, idler, index, lease),
        _ => false,
    }
}

fn country_page_ready_now(m: &Memory, idler: usize, index: usize) -> bool {
    if !uses_ordered_inputs() {
        return true;
    }
    with_active_lease(|lease| country_page_ready_to_reveal(m, idler, index, lease))
        .or_else(|| host().acquire().filter(|l| !l.is_revoked()).map(|lease| country_page_ready_to_reveal(m, idler, index, lease.as_ref())))
        .unwrap_or(false)
}

pub(super) fn advance_pending_country_transition(m: &Memory, idler: usize) {
    let Some(pending) = PENDING_COUNTRY_TRANSITION.get() else { return };
    if !uses_ordered_inputs() || !on_gui_thread() || idler == 0 || pending.idler != idler {
        return;
    }
    if player() != Some(pending.player) {
        PENDING_COUNTRY_TRANSITION.set(None);
        return;
    }
    if !country_page_ready_now(m, idler, pending.target_page) {
        if let Some(root) = ordered_root() {
            let _ = ensure_country_page_demand(m, idler, pending.target_page, root);
        }
        return;
    }
    let _pass = GuiPassGuard::enter(m, Some(idler));
    if PENDING_COUNTRY_TRANSITION.get() != Some(pending) {
        return;
    }
    PENDING_COUNTRY_TRANSITION.set(None);
    let Ok(p) = navigation_scene(m, idler) else { return };
    if !p.navigation.ready.get(pending.target_page).copied().unwrap_or(false) {
        return;
    }
    let Ok(before) = displayed_selection(m, idler) else { return };
    let after = Selection { last: pending.target_page, open: true };
    let _ = commit_country_transition(m, idler, &p, Intent { player: pending.player, before, after, binding: p.navigation.binding }, pending.seeded_economy);
}

pub(super) fn ensure_open_country_page_elements(m: &Memory, idler: usize) {
    if !uses_ordered_inputs() || !on_gui_thread() || idler == 0 {
        return;
    }
    advance_pending_country_transition(m, idler);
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
    if !country_page_ready_to_reveal(m, idler, index, lease.as_ref()) {
        return;
    }
    let pass = widgets::WidgetPass::new(m, &uses_ordered_inputs);
    if scene::show_open_page_elements(&pass, target).is_ok() {
        INITIALIZED_PAGES.with_borrow_mut(|init| init[index] = target);
        pass::invalidate_projection();
        crate::host().bump_gui_reuse_epoch();
    }
}

pub(super) fn displayed_selection(m: &Memory, idler: usize) -> Result<Selection> {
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
    if player().is_none() {
        return Ok(());
    }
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
    let had_pending = PENDING_COUNTRY_TRANSITION.take();
    let controls = controls(m, idler)?;
    let was_open = controls.roots.selected.is_some() || m.u8(controls.roots.common + GuiWindow::OPEN)? != 0;
    if !was_open {
        if let Some(pending) = had_pending {
            if pending.seeded_economy {
                let _ = preview(Selection { last: pending.target_page, open: false }, EconomyPricingAction::VisibilityOnly);
            }
            retire_country_demands();
            return Ok(true);
        }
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
    let _ = crate::host().clear_province_highlights(m, idler, false);
    if missions_open {
        internal::leave_missions(m, idler);
    }
    retire_country_demands();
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
        if let Some(pending) = PENDING_COUNTRY_TRANSITION.take() {
            if pending.seeded_economy {
                let _ = preview(Selection { last: pending.target_page, open: false }, EconomyPricingAction::VisibilityOnly);
            }
            retire_country_demands();
            pass::invalidate_projection();
            crate::host().bump_gui_reuse_epoch();
            return Ok(true);
        }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptMapPanel {
    Province,
    Trade,
    Siege,
    MacroBuilder,
}

pub fn close_conflicting_panels(m: &Memory, idler: usize) -> Result<()> {
    close_conflicting_panels_keeping(m, idler, None)
}

pub fn close_conflicting_panels_keeping(m: &Memory, idler: usize, keep: Option<KeptMapPanel>) -> Result<()> {
    let _pass = GuiPassGuard::enter(m, Some(idler));
    close_country_pages(m, idler)?;
    clear_map_views_keeping(m, idler, keep)?;
    mechanics::close_all_on_gui(m, idler)
}

pub fn open_diplomacy(m: &Memory, idler: usize, target: Tag) -> Result<()> {
    let _pass = GuiPassGuard::enter(m, Some(idler));
    if with_active_lease(|lease| lease.countries().contains_tag(target)) != Some(true) {
        return Ok(());
    }
    foreign::select_diplomacy_target(m, idler, target)?;
    open_country_page(m, idler, CountryPageIndex::try_from_usize(4).unwrap())
}

pub fn refresh_army_panel(m: &Memory, panel_addr: usize) {
    host().refresh_army_panel(m, panel_addr);
}

pub fn close_extension_panels() {
    host().close_extension_panels();
}

pub fn clear_map_views(m: &Memory, idler: usize) -> Result<()> {
    clear_map_views_keeping(m, idler, None)
}

fn clear_map_views_keeping(m: &Memory, idler: usize, keep: Option<KeptMapPanel>) -> Result<()> {
    if let Some(root) = pass::input_root() {
        host().clear_map(m, idler, root)?;
    }
    match keep {
        None | Some(KeptMapPanel::MacroBuilder) => provinces::close_all_on_gui(m, idler)?,
        Some(KeptMapPanel::Province) => {
            provinces::close_map_panels(m, idler)?;
        }
        Some(KeptMapPanel::Trade) => {
            provinces::close_province_panels(m, idler)?;
            provinces::close_siege(m, idler)?;
        }
        Some(KeptMapPanel::Siege) => {
            provinces::close_province_panels(m, idler)?;
            provinces::close_trade(m, idler)?;
        }
    }
    match keep {
        Some(KeptMapPanel::MacroBuilder) => builders::close_other_builders_on_gui(m, idler)?,
        _ => builders::close_all_on_gui(m, idler)?,
    }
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
    let ready_now = country_page_ready_now(m, idler, index);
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
        if PENDING_COUNTRY_TRANSITION.take().is_some() {
            pass::invalidate_projection();
            crate::host().bump_gui_reuse_epoch();
        }
        if let Some((index, root)) = intent.after.selected().zip(ordered_root()) {
            let _ = ensure_country_page_demand(m, idler, index, root);
        }
        return Ok(());
    }
    if let Some(index) = intent.after.selected() {
        let has_demand = ordered_root().map(|root| ensure_country_page_demand(m, idler, index, root)).transpose()?.unwrap_or(false);
        if has_demand && !country_page_ready_now(m, idler, index) {
            let already_seeded =
                PENDING_COUNTRY_TRANSITION.get().is_some_and(|prev| prev.idler == idler && prev.player == intent.player && prev.seeded_economy);
            let mut seeded_economy = already_seeded;
            if index == 0 && !already_seeded {
                preview(intent.after, EconomyPricingAction::SeedFromCountrySettings { actor: intent.player })?;
                seeded_economy = true;
            }
            PENDING_COUNTRY_TRANSITION.set(Some(PendingCountryTransition { idler, player: intent.player, target_page: index, seeded_economy }));
            if let Some(prev_idx) = intent.before.selected() {
                freeze_country_page_bindings(prev_idx);
            }
            return Ok(());
        }
    }
    let prior_pending = PENDING_COUNTRY_TRANSITION.take();
    let already_seeded =
        prior_pending.is_some_and(|prev| prev.idler == idler && prev.player == intent.player && prev.seeded_economy && intent.after.selected() == Some(0));
    commit_country_transition(m, idler, p, intent, already_seeded)
}

fn commit_country_transition(m: &Memory, idler: usize, p: &Prepared, intent: Intent, already_seeded_economy: bool) -> Result<()> {
    if intent.after == intent.before {
        return Ok(());
    }
    let roots = &p.navigation.controls.roots;
    local_preview(m, idler, intent, already_seeded_economy)?;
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
    if !intent.after.open {
        let _ = crate::host().clear_province_highlights(m, idler, false);
        retire_country_demands();
    }
    // Local navigation changes the displayed hosts even on a pinned publication.
    pass::invalidate_projection();
    if let Some(index) = intent.after.selected() {
        let host = HostWindowId::from_addr(roots.pages[index]);
        with_active_lease(|lease| scripted::reproject_host(m, host, lease));
    }
    Ok(())
}

pub(super) fn selection(m: &Memory, idler: usize) -> Result<Selection> {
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

pub(super) fn after_visibility(call: &mut Call) {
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

pub(super) fn submit_preview(m: &Memory, action: EconomyPricingAction) -> Result<()> {
    let idler = gui_idler_addr();
    let now = displayed_selection(m, idler).unwrap_or(Selection { last: 0, open: false });
    preview(now, action)
}

pub(super) fn preview(now: Selection, action: EconomyPricingAction) -> Result<()> {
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

fn local_preview(m: &Memory, idler: usize, intent: Intent, already_seeded_economy: bool) -> Result<()> {
    if !uses_ordered_inputs() {
        return Ok(());
    }
    if intent.before.selected() == Some(0) && intent.after.selected() != Some(0) {
        let page = m.ptr(pages(m, idler)?)?;
        sliders::commit(m, page).map_err(|e| format!("maintenance skipped: {e:?}"))?;
    }
    if already_seeded_economy && intent.after.selected() == Some(0) {
        return Ok(());
    }
    let action = if intent.after.selected() == Some(0) {
        EconomyPricingAction::SeedFromCountrySettings { actor: intent.player }
    } else {
        EconomyPricingAction::VisibilityOnly
    };
    preview(intent.after, action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_domain::publication::{PublishedPlayerState, Revision, SessionId, Viewer};
    use eu4_harmony_core_native::test_image::Image;

    #[test]
    fn open_country_page_is_a_clean_noop_in_observe_mode_with_no_country_in_view() {
        let _guard = crate::test_publication_lock();
        let bus = crate::panel_bus();
        let viewer = Viewer::Observe { session_sender: Tag(0), country_in_view: None };
        bus.install_world(true, SessionId::FIRST, viewer).unwrap();
        bus.publish_initial(Revision::new(1), |b| {
            b.set_player(PublishedPlayerState { session_sender: Tag(0), actor_country: None, ..Default::default() })?;
            Ok(())
        })
        .unwrap();
        let image = Image::new();
        assert_eq!(open_country_page(image.memory(), 0, CountryPageIndex::try_from_usize(0).unwrap()), Ok(()));
    }
}
