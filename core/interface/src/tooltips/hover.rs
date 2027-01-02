//! GUI frames use the same executor-backed hover as the native presentation.
//! The native hit still checks the candidate before consuming its bytes.
use crate::window_ordering;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiElement},
    speed_up,
};
const DEFINITION: usize = eu4_harmony_core_native::objects::gui::GuiButton::DEFINITION;
const KEY: usize = eu4_harmony_core_native::objects::gui::GuiButton::KEY;
const PROVIDER: usize = eu4_harmony_core_native::objects::gui::GuiButton::PROVIDER;
const SHORTCUT: usize = eu4_harmony_core_native::objects::gui::GuiButton::SHORTCUT;
use eu4_harmony_core_render::{
    drawing::{
        display_tooltip,
        interaction::{Drag, Progress, Remaining},
        panels::{self, dismiss_tooltip_now, DisplayedObjectId, GuiPassGuard, SnapshotHover},
        SceneInput, TooltipContent, TooltipRequest, SPEED_UP,
    },
    input::GuiPos,
};

fn without_provider_or_shortcut(m: &Memory, target: usize) -> Result<bool> {
    if m.ptr(target)? != m.at(classes::BUTTON) || m.ptr(target + PROVIDER)? != 0 || m.i32(target + KEY)? != 0 {
        return Ok(false);
    }
    let definition = m.ptr(target + DEFINITION)?;
    Ok(definition != 0 && eu4_harmony_core_native::game_string::read(m, definition + SHORTCUT)?.is_empty())
}

pub(super) fn managed(hit: usize) -> Option<Vec<u8>> {
    crate::managed_tooltip(hit)
}

pub(super) fn unmodified() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    crate::modifiers_held() == Default::default()
        && (eu4_harmony_core_base::is_hidden() || [VK_CONTROL, VK_SHIFT, VK_MENU].iter().all(|&key| unsafe { GetKeyState(key as i32) } >= 0))
}

#[derive(Debug, PartialEq, Eq)]
enum SelectedCandidate {
    Local(TooltipContent),
    Snapshot(TooltipContent),
    DismissNow,
}

fn candidate(m: &Memory, idler: usize, hit: usize, input: &SceneInput) -> Result<Option<SelectedCandidate>> {
    if m.u8(hit + GuiElement::DEAD)? != 0 || !panels::visible(hit).unwrap_or(m.u8(hit + GuiElement::VISIBLE)? != 0) {
        if !speed_up::game_path(&SPEED_UP) {
            panels::leave_hover();
        }
        return Ok(None);
    }
    if let Some(text) = managed(hit) {
        if !speed_up::game_path(&SPEED_UP) {
            panels::leave_hover();
        }
        // A bound framework element owns both strings, including an explicit
        // empty tooltip, unless a native provider overrides position/flags.
        if m.ptr(hit)? != m.at(classes::BUTTON) || m.ptr(hit + PROVIDER)? != 0 {
            return Ok(None);
        }
        if text.is_empty() {
            return Ok(Some(SelectedCandidate::DismissNow));
        }
        return Ok(Some(SelectedCandidate::Local(TooltipContent { main: text, delayed: Vec::new(), flags: [1, 0, 0, 1], position: GuiPos::new(0, 0) })));
    }

    if !speed_up::game_path(&SPEED_UP) {
        match panels::snapshot_hover(m, DisplayedObjectId::from_addr(hit))? {
            SnapshotHover::Local(content) => return Ok(Some(SelectedCandidate::Local(content))),
            SnapshotHover::Ready(content) => return Ok(Some(SelectedCandidate::Snapshot(content))),
            SnapshotHover::Dismiss => return Ok(Some(SelectedCandidate::DismissNow)),
            SnapshotHover::Pending => return Ok(None),
            SnapshotHover::Unmanaged => {}
        }
    }
    if unmodified() {
        if let Some(alert) = input.alerts.get(hit) {
            return Ok(without_provider_or_shortcut(m, hit)?.then(|| SelectedCandidate::Local(alert.clone())));
        }
        if let Some(hover) = &input.hover {
            if let Some(retained) = hover.continuation(m, idler, hit)? {
                return Ok(Some(SelectedCandidate::Local(retained.clone())));
            }
        }
    }
    Ok(None)
}

pub(crate) fn advance(m: &Memory, idler: usize, input: &SceneInput, available: bool, progress: &mut Progress) -> Result<()> {
    let can_hit = available
        && input.alerts.enabled()
        && matches!(progress.remaining, Remaining::Empty | Remaining::Motion)
        && progress.drag == Drag::None
        // A deferred hit skips the final content check, including its
        // suppression under a non-modal framework control.
        && !crate::pointer_over_framework_ui();
    let plain = can_hit && unmodified();
    // A scrolled row can bind different data without changing its address.
    // Only the native update or a fresh publication can establish a new result.
    if !plain || progress.wheel != 0 {
        if let Some(hover) = &input.hover {
            hover.revoke();
        }
    }
    let snapshot_mode = !speed_up::game_path(&SPEED_UP);

    let _pass = snapshot_mode.then(|| GuiPassGuard::enter(m, Some(idler)));
    let target = if can_hit && progress.wheel == 0 { window_ordering::hit_list_top_owner(m)? } else { None };
    if snapshot_mode && (!can_hit || progress.wheel != 0) && panels::leave_hover() && dismiss_tooltip_now(m, idler)? {
        progress.tooltip_hidden = true;
    }
    let request = match target {
        Some(target) => match candidate(m, idler, target, input)? {
            Some(SelectedCandidate::Local(content)) => Some(TooltipRequest::local(target, content)),
            Some(SelectedCandidate::Snapshot(content)) => Some(TooltipRequest::snapshot(target, content)),
            Some(SelectedCandidate::DismissNow) => {
                if dismiss_tooltip_now(m, idler)? {
                    progress.tooltip_hidden = true;
                }
                return Ok(());
            }
            None => None,
        },
        None => None,
    };
    // A full update may have painted the old hit. Its pointer is an
    // identity key only: never follow an old hit into a removed panel.
    let was_local = |previous| {
        input.alerts.get(previous).is_some()
            || managed(previous).is_some()
            || (snapshot_mode && panels::bound_scripted_control(DisplayedObjectId::from_addr(previous)).is_some())
    };
    let established = request.as_ref().is_some_and(|r| {
        if r.from_snapshot {
            window_ordering::established_tooltip_hit(m, r.target)
        } else {
            window_ordering::established_hover(m, r.target)
        }
    });
    progress.hover_served = display_tooltip(m, idler, can_hit, request, input.hover.as_ref(), was_local, progress)? && established;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;
    #[test]
    fn a_banner_with_a_provider_or_either_shortcut_source_keeps_native_dispatch() {
        let m = Memory { base: 0 };
        let button =
            |shortcut| Object::new(KEY + 4).u64(0, classes::BUTTON as u64).points_to(DEFINITION, Object::new(SHORTCUT + 32).string(SHORTCUT, shortcut));
        let ordinary = button("");
        assert!(without_provider_or_shortcut(&m, ordinary.at()).unwrap());
        for special in [button("F1"), button("").u64(PROVIDER, 1), button("").i32(KEY, 2), button("").u64(0, 0), button("").u64(DEFINITION, 0)] {
            assert!(!without_provider_or_shortcut(&m, special.at()).unwrap());
        }
    }
}
