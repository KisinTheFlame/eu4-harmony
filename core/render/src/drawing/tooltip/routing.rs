//! The native window and name-only providers are ordered script evaluations.
//! The GUI identifies the hit and its scope. Only the executor runs scripts.
use super::{
    coordinator::{self, HoverTarget},
    published, TooltipContent,
};
use crate::drawing::{
    panels::{self, scripted, DisplayedObjectId, GuiPassGuard, HostWindowId},
    publication::*,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::Tag, gui::classes, GuiButton, GuiElement},
    points::{GameFunction, Point},
};

use std::cell::Cell;

#[cfg(test)]
mod tests;

pub const ELEMENT_SHORTCUT_SLOT: usize = 0x198;
pub(super) const SHORTCUT_CLASSES: [usize; 5] = [classes::BUTTON, 0x1d99fc8, 0x1d9a340, 0x1da1690, 0x1da2d38];
const FORMAT_KEY_MODIFIERS: GameFunction<2> = GameFunction::at(0x1560190);
const COUNTRY_VIEW_HOVER_SITE: usize = 0xb7d23b;
const PLAYER_FALLBACK_HOVER_SITE: usize = 0xb7f53c;
const STATE_PROVINCE: usize = 0x134b328;
const STATE_PLAYER: usize = 0x134b3d7;

const SHORTCUT_TEXT_LIMIT: usize = 1024;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::replace_hook(0x149af80, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "scripted window tooltip", &WINDOW_HOVER),
        Point::replace_hook(0x149b6d0, "48 8b c4 48 89 58 08 48 89 70 18 55 57 41 56 48", "scripted tooltip by name", &PLAYER_HOVER),
        Point::keep(STATE_PROVINCE, "e8 53 fc 14 00 84 c0", "state window tooltip with a province"),
        Point::keep(STATE_PLAYER, "e8 a4 fb 14 00 84 c0", "state window tooltip in player scope"),
        Point::method(classes::ICON, 0, 0xfaabd0, "identify a scripted tooltip icon"),
        Point::keep(0x14155f4usize, "49 8b 06 48 8d 54 24 30 49 8b ce ff 90 98 01 00 00", "query hit element shortcut before committing tooltip")
            .uses(&[ELEMENT_SHORTCUT_SLOT]),
        Point::keep(FORMAT_KEY_MODIFIERS, "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "format shortcut key and modifiers"),
        Point::keep(
            COUNTRY_VIEW_HOVER_SITE,
            "48 8d 15 66 dd 16 01 48 8b c8 e8 66 2c 55 ff 84 c0 74 17",
            "country_view hover route terminates without player fallback",
        ),
        Point::keep(
            PLAYER_FALLBACK_HOVER_SITE,
            "4c 8b 8d 70 02 00 00 4c 8b 00 48 8b d6 48 8d 4d d0 e8 7e c1 91 00",
            "non-country_view general player scripted hover fallback",
        ),
    ];
    // The native GUI catalogue already verifies the base button method.
    for &class in &SHORTCUT_CLASSES[1..] {
        points.push(Point::method(class, ELEMENT_SHORTCUT_SLOT, 0x15aeea0, "button subclass shortcut getter"));
    }
    points.push(Point::method(classes::TOGGLE, ELEMENT_SHORTCUT_SLOT, 0x152d940, "toggle shortcut getter"));
    points
}

#[cfg(test)]
/// Formats a `SHORTCUT` localisation template by replacing `$KEY$` or `$KEY|C$`
/// with `key` (wrapping colored `$KEY|C$` placeholders in `\xa7C...\xa7!`).
pub fn format_shortcut_template(template: &[u8], key: &[u8]) -> Vec<u8> {
    if key.is_empty() {
        return Vec::new();
    }
    const PREFIX: &[u8] = b"$KEY";
    let mut out = Vec::with_capacity(template.len() + key.len() + 4);
    let mut rest = template;
    while let Some(pos) = rest.windows(PREFIX.len()).position(|w| w == PREFIX) {
        let after = &rest[pos + PREFIX.len()..];
        if let Some(stripped) = after.strip_prefix(b"$") {
            out.extend_from_slice(&rest[..pos]);
            out.extend_from_slice(key);
            rest = stripped;
        } else if after.len() >= 3 && after[0] == b'|' && after[2] == b'$' {
            out.extend_from_slice(&rest[..pos]);
            out.extend_from_slice(&[0xa7, after[1]]);
            out.extend_from_slice(key);
            out.extend_from_slice(b"\xa7!");
            rest = &after[3..];
        } else {
            out.extend_from_slice(&rest[..pos + PREFIX.len()]);
            rest = after;
        }
    }
    out.extend_from_slice(rest);
    out
}

#[test]
fn shortcut_colors_use_game_text_bytes() {
    assert_eq!(format_shortcut_template(b"$KEY|Y$ / $KEY$", b"F1"), b"\xa7YF1\xa7! / F1");
}

/// Appends a formatted shortcut line after a line feed (`\n`) to `main` right
/// before jumping to `COMMIT` (`0x14156fb`), matching `0x14156ac..0x14156dc`
/// (even when `main` was previously empty; native `0x1415c2f` trims leading
/// whitespace/line feeds).
pub fn append_shortcut_before_commit(main: &mut Vec<u8>, shortcut_line: Option<&[u8]>) {
    if let Some(line) = shortcut_line.filter(|line| !line.is_empty()) {
        main.push(b'\n');
        main.extend_from_slice(line);
    }
}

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

/// Reads the raw shortcut key text of `hit` on the GUI thread without touching
/// `CWorld` (`0x15aeea0` for buttons at `+0x104` and `0x152d940` for toggles
/// at `+0x1ac` via `0x1560190`, falling back to `[element + 0xb0] + 0x220`).
pub fn read_element_shortcut_key(m: &Memory, hit: DisplayedObjectId) -> Result<Vec<u8>> {
    if hit.is_null() {
        return Ok(Vec::new());
    }
    let addr = hit.addr();
    let key_offset = if mounts_button_shortcut_method(m, hit)? {
        Some(GuiButton::KEY)
    } else if m.ptr(addr)? == m.at(classes::TOGGLE) {
        Some(eu4_harmony_core_native::objects::gui::checkbox::KEY)
    } else {
        None
    };
    if let Some(key_offset) = key_offset {
        let dynamic_key = m.i32(addr + key_offset)?;
        let dynamic_mod = m.i32(addr + key_offset + GuiButton::MODIFIER)?;
        if dynamic_key != 0 && dynamic_mod != -1 {
            if m.base != 0 && m.u8(m.at(FORMAT_KEY_MODIFIERS)).unwrap_or(0) != 0 {
                let (_, formatted) = game_string::written(m, |out| FORMAT_KEY_MODIFIERS.call(m, [out, addr + key_offset]))?;
                if !formatted.is_empty() && formatted.len() <= SHORTCUT_TEXT_LIMIT {
                    return Ok(formatted);
                }
            } else if let Ok(ascii) = u8::try_from(dynamic_key) {
                if ascii.is_ascii_graphic() {
                    return Ok(vec![ascii]);
                }
            }
        }
        let definition = m.ptr(addr + GuiButton::DEFINITION)?;
        if definition != 0 && m.u64(definition + GuiButton::SHORTCUT + game_string::SIZE)? <= SHORTCUT_TEXT_LIMIT as u64 {
            return game_string::read(m, definition + GuiButton::SHORTCUT);
        }
    }
    Ok(Vec::new())
}

/// Resolves the localized `SHORTCUT` line for `hit` on the GUI thread before
/// jumping to `COMMIT` (`0x14156fb`).
pub fn read_element_shortcut_line(m: &Memory, hit: DisplayedObjectId) -> Result<Option<Vec<u8>>> {
    let key = read_element_shortcut_key(m, hit)?;
    if key.is_empty() {
        return Ok(None);
    }
    #[cfg(test)]
    if m.base == 0 || m.u8(m.at(FORMAT_KEY_MODIFIERS)).unwrap_or(0) == 0 {
        return Ok(Some(format_shortcut_template(b"Shortcut: $KEY$", &key)));
    }
    #[cfg(not(test))]
    if m.base == 0 {
        return Ok(None);
    }
    let line = game_string::localized_with(m, c"SHORTCUT".as_ptr() as usize, &[(c"KEY", &key)])?;
    Ok((!line.is_empty()).then_some(line))
}

/// The missions page already offered the hit to its mission entries before
/// calling the scripted window helper. State's province and player attempts
/// form a single ordered input. Top bar has only the player fallback.
pub fn resolve_hover_route(host_name: &[u8]) -> HoverRoute {
    match host_name {
        b"countrymissionsview" => HoverRoute::MissionsCountryView,
        b"state_window" => HoverRoute::StateWindow,
        b"topbar" => HoverRoute::PlayerFallbackOnly,
        b"country_view"
        | b"countryeconomyview"
        | b"countrycourtview"
        | b"countryestatesview"
        | b"countrygovernmentview"
        | b"countrysubjectview"
        | b"countrystabilityview"
        | b"countryideasview"
        | b"countrymilitaryview"
        | b"countrydecisionsview"
        | b"countryreligionview"
        | b"countrytechnologyview"
        | b"countrytradeview"
        | b"countrydiplomacyview" => HoverRoute::CountryView,
        b"province_window" | b"buildings_window" | b"colonisationpanel" => HoverRoute::ClaimedHostWindow,
        _ => HoverRoute::WindowWithPlayerFallback,
    }
}

pub(super) fn modifiers() -> HeldModifiers {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    let held = crate::input::modifiers_held();
    if eu4_harmony_core_base::is_hidden() {
        return held;
    }
    HeldModifiers {
        ctrl: held.ctrl || unsafe { GetKeyState(VK_CONTROL as i32) } < 0,
        shift: held.shift || unsafe { GetKeyState(VK_SHIFT as i32) } < 0,
        alt: held.alt || unsafe { GetKeyState(VK_MENU as i32) } < 0,
    }
}

fn target(
    element: DisplayedObjectId,
    host: HostWindowId,
    binding: BindingLifetime,
    control: ScriptedControlRef,
    host_window: ContentKey,
    scope: ScriptedHostScope,
) -> HoverTarget {
    let route = resolve_hover_route(host_window.as_bytes());
    let scope = if route == HoverRoute::PlayerFallbackOnly { DemandScope::Viewer } else { DemandScope::HostWindow { host_window, scope } };
    HoverTarget { element, host, binding, route, scope, hit: HoverHitTarget::ScriptedControl(control), modifiers: modifiers() }
}

thread_local! {
    static NATIVE_TOOLTIP_PASS_SEQ: Cell<u64> = const {Cell::new(0)};
    static WINDOW_HANDLED: Cell<Option<(u64, DisplayedObjectId)>> = const {Cell::new(None)};
}

pub(super) fn begin_pass(hit: DisplayedObjectId) {
    super::clear_highlight();
    NATIVE_TOOLTIP_PASS_SEQ.set(NATIVE_TOOLTIP_PASS_SEQ.get().wrapping_add(1));
    WINDOW_HANDLED.set(None);
    coordinator::leave_unless(hit);
}

fn window_handled(hit: DisplayedObjectId) -> bool {
    WINDOW_HANDLED.get() == Some((NATIVE_TOOLTIP_PASS_SEQ.get(), hit))
}

pub(in crate::drawing) fn host_window_hover(m: &Memory, window: HostWindowId, out: usize, hit: DisplayedObjectId, scope: ScriptedHostScope) -> Result<bool> {
    window_hover(m, window, out, hit, scope, false)
}

fn window_hover(m: &Memory, window: HostWindowId, out: usize, hit: DisplayedObjectId, scope: ScriptedHostScope, state_window: bool) -> Result<bool> {
    let Some(mut control) = scripted::scripted_control_at(m, window, hit)? else {
        // Vanilla asks about ordinary controls too. A same-named script
        // in another window must never handle such a hit.
        return Ok(false);
    };
    scripted::record_scripted_window_replacement();
    if window_handled(hit) {
        return Ok(false);
    }
    WINDOW_HANDLED.set(Some((NATIVE_TOOLTIP_PASS_SEQ.get(), hit)));
    let _guard = GuiPassGuard::enter(m, None);
    let bound = scripted::bound_scripted_control(hit);
    // The native definition groups shields with buttons. Match the
    // projected kind so the same hit cannot run the script again on a GUI frame.
    if bound.as_ref().is_some_and(|b| b.kind == CustomControlKind::Shield && b.name.as_bytes() == control.name.as_bytes()) {
        control.kind = CustomControlKind::Shield;
    }
    let binding = bound.as_ref().map_or(BindingLifetime::NONE, |b| b.lifetime);
    // 0x134b328 passes the enclosing window, whereas the projection binds
    // the state_window child. Retain the first call's province scope.
    let host = bound.as_ref().map_or(window, |b| b.host_window);
    let name = if state_window {
        ContentKey::new("state_window").map_err(|e| e.to_string())?
    } else {
        match scripted::host_name(host) {
            Some(name) => name,
            None => scripted::window_name(m, host)?,
        }
    };
    let answer = coordinator::resolve(target(hit, host, binding, control, name, scope));
    write_answer(m, out, answer, true)
}

fn topbar_hit(m: &Memory, hit: DisplayedObjectId) -> Result<Option<HoverTarget>> {
    let Some(host) = panels::topbar_window_id() else { return Ok(None) };
    Ok(scripted::scripted_control_at(m, host, hit)?.map(|control| HoverTarget {
        element: hit,
        host,
        binding: BindingLifetime::NONE,
        route: HoverRoute::PlayerFallbackOnly,
        scope: DemandScope::Viewer,
        hit: HoverHitTarget::ScriptedControl(control),
        modifiers: modifiers(),
    }))
}

fn player_hover(m: &Memory, out: usize, hit: DisplayedObjectId) -> Result<bool> {
    scripted::record_scripted_window_replacement();
    if hit.is_null() || window_handled(hit) {
        return Ok(false);
    }
    let _guard = GuiPassGuard::enter(m, None);
    let (host, binding, control) = if let Some(bound) = scripted::bound_scripted_control(hit) {
        let name = ContentKey::try_from(bound.name).map_err(|e| e.to_string())?;
        (bound.host_window, bound.lifetime, ScriptedControlRef { kind: bound.kind, name })
    } else if let Some(topbar) = topbar_hit(m, hit)? {
        return write_answer(m, out, coordinator::resolve(topbar), false);
    } else {
        // 0xb7f54d has already checked the element's scripted flag. Unlike
        // the window provider, this provider looks up the name alone.
        let ptr = m.call(m.vslot(hit.addr(), GuiElement::NAME)?, &[hit.addr()])?;
        if ptr == 0 || m.u64(ptr + game_string::SIZE)? > MAX_CONTENT_KEY_BYTES as u64 {
            return Ok(false);
        }
        let name = ContentKey::from_bytes(game_string::read(m, ptr)?).map_err(|e| e.to_string())?;
        let class = m.ptr(hit.addr())?;
        let kind = if class == m.at(classes::TEXT_BOX) {
            CustomControlKind::TextBox
        } else if class == m.at(classes::ICON) {
            CustomControlKind::Icon
        } else {
            CustomControlKind::Button
        };
        (HostWindowId::NONE, BindingLifetime::NONE, ScriptedControlRef { kind, name })
    };
    let answer = coordinator::resolve(HoverTarget {
        element: hit,
        host,
        binding,
        hit: HoverHitTarget::ScriptedControl(control),
        modifiers: modifiers(),
        route: HoverRoute::PlayerFallbackOnly,
        scope: DemandScope::Viewer,
    });
    write_answer(m, out, answer, false)
}

fn write_answer(m: &Memory, out: usize, answer: Option<HoverRouteOutcome>, window: bool) -> Result<bool> {
    let content = match answer {
        Some(HoverRouteOutcome::Resolved(content)) => {
            let main = GameText::from_bytes(published::trim_tooltip_whitespace(content.main.as_bytes())).unwrap_or_default();
            let delayed = GameText::from_bytes(published::trim_tooltip_whitespace(content.delayed.as_bytes())).unwrap_or_default();
            HoverContent::with_flags(main, delayed, content.flags)
        }
        Some(HoverRouteOutcome::TerminatedClaimedEmpty) if window => HoverContent::empty(),
        _ => return Ok(false),
    };
    // The caller will append the shortcut at 0x14155f4. These strings
    // replace any prior provider's bytes while retaining native capacity.
    published::replace_aggregate(m, out, &content)?;
    Ok(true)
}

replace_hook! {
    WINDOW_HOVER(ctx) => {
        if eu4_harmony_core_world::domain::dialogs::formatting::private_selector(ctx.r8) {
            ctx.rax=0;
            return Replace::Return;
        }
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        let m = eu4_harmony_core_native::hooked_memory();
        let handled = (|| -> Result<bool> {
            let scope = ScriptedHostScope::new(Tag(ctx.r9 as u64), Tag(m.u64(ctx.stack_addr(0x28))?), ScriptedProvince::from_raw(m.i32(ctx.stack_addr(0x30))?));
            let caller = m.ptr(ctx.stack_addr(0))?;
            let state_window = [STATE_PROVINCE, STATE_PLAYER].iter().any(|&at| caller == m.at(at) + 5);
            window_hover(&m, HostWindowId::from_addr(ctx.rcx), ctx.rdx, DisplayedObjectId::from_addr(ctx.r8), scope, state_window)
        })();
        ctx.rax = usize::from(handled == Ok(true));
        Replace::Return
    }
}

replace_hook! {
    PLAYER_HOVER(ctx) => {
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        // The general player fallback at 0xb7f54d uses the lease's viewer.
        let m = eu4_harmony_core_native::hooked_memory();
        ctx.rax = usize::from(player_hover(&m, ctx.rcx, DisplayedObjectId::from_addr(ctx.rdx)) == Ok(true));
        Replace::Return
    }
}

impl From<HoverContent> for TooltipContent {
    fn from(content: HoverContent) -> Self {
        Self {
            main: content.main.into_bytes(),
            delayed: content.delayed.into_bytes(),
            flags: content.flags.to_raw(),
            position: crate::input::GuiPos::new(0, 0),
        }
    }
}

/// A pending script must not fall through to a retained native provider.
#[derive(Debug, PartialEq, Eq)]
pub enum SnapshotHover {
    Unmanaged,
    Pending,
    Dismiss,
    Ready(TooltipContent),
}

fn settled(m: &Memory, hit: DisplayedObjectId, answer: Option<HoverRouteOutcome>) -> Result<SnapshotHover> {
    let content = match answer {
        // Retain the script verdict and the definition demand across display turns.
        Some(HoverRouteOutcome::Unhandled) => return super::demands::control(m, hit),
        Some(HoverRouteOutcome::Resolved(content)) => {
            let main = GameText::from_bytes(published::trim_tooltip_whitespace(content.main.as_bytes())).unwrap_or_default();
            let delayed = GameText::from_bytes(published::trim_tooltip_whitespace(content.delayed.as_bytes())).unwrap_or_default();
            HoverContent::with_flags(main, delayed, content.flags)
        }
        Some(HoverRouteOutcome::TerminatedClaimedEmpty) => HoverContent::empty(),
        None => {
            super::demands::clear();
            return Ok(SnapshotHover::Pending);
        }
    };
    super::demands::clear();
    if content.is_empty() && read_element_shortcut_key(m, hit)?.is_empty() {
        return Ok(SnapshotHover::Dismiss);
    }
    Ok(SnapshotHover::Ready(content.into()))
}

/// Resolve published controls and ordered scripts before ordinary names.
pub fn snapshot_hover(m: &Memory, hit: DisplayedObjectId) -> Result<SnapshotHover> {
    super::clear_highlight();
    let result = resolve_snapshot(m, hit)?;
    if matches!(result, SnapshotHover::Ready(_)) {
        super::highlight(m, hit);
    }
    Ok(result)
}

fn resolve_snapshot(m: &Memory, hit: DisplayedObjectId) -> Result<SnapshotHover> {
    if !panels::uses_ordered_inputs() {
        return Ok(SnapshotHover::Unmanaged);
    }
    if hit.is_null() {
        return crate::input::game_cursor(m).map_or(Ok(SnapshotHover::Dismiss), |pos| super::demands::map(m, pos));
    }
    let _changed = coordinator::leave_unless(hit);
    if let Some(content) = crate::drawing::gui_queue::events::destination_tip(hit) {
        super::demands::clear();
        coordinator::leave_hover();
        return Ok(SnapshotHover::Ready(content.into()));
    }
    if let Some(content) = panels::tooltips::lookup(hit) {
        super::demands::clear();
        coordinator::leave_hover();
        return Ok(SnapshotHover::Ready(content));
    }
    let projected = crate::drawing::alerts::projected_hover(m, hit.addr())?;
    if projected != SnapshotHover::Unmanaged {
        super::demands::clear();
        coordinator::leave_hover();
        return Ok(projected);
    }
    let current = if let Some(bound) = scripted::bound_scripted_control(hit) {
        if !bound.visible {
            super::demands::clear();
            coordinator::leave_hover();
            return Ok(SnapshotHover::Dismiss);
        }
        let name = ContentKey::try_from(bound.name).map_err(|e| e.to_string())?;
        let control = ScriptedControlRef { kind: bound.kind, name };
        let Some(host) = scripted::host_name(bound.host_window) else {
            super::demands::clear();
            coordinator::leave_hover();
            return Ok(SnapshotHover::Dismiss);
        };
        Some(target(hit, bound.host_window, bound.lifetime, control, host, bound.scope))
    } else {
        topbar_hit(m, hit)?
    };
    let Some(current) = current else {
        coordinator::leave_hover();
        return super::demands::control(m, hit);
    };
    settled(m, hit, coordinator::resolve(current))
}
