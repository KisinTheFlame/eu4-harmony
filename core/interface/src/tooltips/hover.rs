//! The prepared hit list is a cheap candidate filter. Native presentation
//! takes its own precise, unrounded hit and can still reject this candidate.
use crate::window_ordering;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::{
        button::{DEFINITION, KEY, PROVIDER, SHORTCUT},
        classes, element,
    },
};
use eu4_harmony_core_render::{
    drawing::{
        display_tooltip,
        interaction::{Drag, Progress, Remaining},
        SceneInput, TooltipContent, TooltipRequest,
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

fn managed(hit: usize) -> Option<Vec<u8>> {
    crate::windows::managed_tooltip(hit).or_else(|| crate::ui::managed_tooltip(hit))
}

pub(super) fn unmodified() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    crate::modifiers_held() == Default::default() && [VK_CONTROL, VK_SHIFT, VK_MENU].iter().all(|&key| unsafe { GetKeyState(key as i32) } >= 0)
}

fn candidate(m: &Memory, idler: usize, hit: usize, input: &SceneInput) -> Result<Option<TooltipContent>> {
    if m.u8(hit + element::DEAD)? != 0 || m.u8(hit + element::VISIBLE)? == 0 {
        return Ok(None);
    }
    if let Some(text) = managed(hit) {
        // A bound element owns both strings, including an explicit empty
        // tooltip, but a provider may override the position and flags.
        if m.ptr(hit)? != m.at(classes::BUTTON) || m.ptr(hit + PROVIDER)? != 0 {
            return Ok(None);
        }
        return Ok(Some(TooltipContent { main: text, delayed: Vec::new(), flags: [1, 0, 0, 1], position: GuiPos::new(0, 0) }));
    }
    if let Some(alert) = input.alerts.get(hit) {
        return Ok(without_provider_or_shortcut(m, hit)?.then(|| alert.clone()));
    }
    let Some(hover) = &input.hover else { return Ok(None) };
    Ok(hover.continuation(m, idler, hit)?.cloned())
}

pub(crate) fn advance(m: &Memory, idler: usize, input: &SceneInput, available: bool, progress: &mut Progress) -> Result<()> {
    let can_hit = available
        && input.alerts.enabled()
        && matches!(progress.remaining, Remaining::Empty | Remaining::Motion)
        && progress.drag == Drag::None
        // A deferred hit skips the final content observer, including its
        // suppression under a non-modal framework control.
        && crate::framework_tooltip_at().is_none();
    let supply = can_hit && unmodified();
    // A scrolled row can bind different data without changing its address.
    // Only the native update can establish a new provider result for it.
    if !supply || progress.wheel != 0 {
        if let Some(hover) = &input.hover {
            hover.revoke();
        }
    }
    let target = if supply { window_ordering::hit_list_top_owner(m)? } else { None };
    let request = match target {
        Some(target) => candidate(m, idler, target, input)?.map(|content| TooltipRequest { target, content }),
        None => None,
    };
    // A full update may have painted the old hit. Its pointer is an
    // identity key only: never follow an old hit into a removed panel.
    let was_local = |previous| input.alerts.get(previous).is_some() || managed(previous).is_some();
    let established = request.as_ref().is_some_and(|r| window_ordering::established_hover(m, r.target));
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
