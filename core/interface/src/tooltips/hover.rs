//! The prepared hit list is a cheap candidate filter. Native presentation
//! takes its own precise, unrounded hit and can still reject this candidate.
use crate::window_ordering;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::gui::{classes, element},
    points::Point,
};
use eu4_harmony_core_render::{
    drawing::{
        display_tooltip,
        interaction::{Drag, Progress, Remaining},
        AlertTooltip, AlertTooltips, TooltipRequest,
    },
    input::GuiPos,
};

const PROVIDER: usize = 0x58;
const KEY: usize = 0x104;
const DEFINITION: usize = 0xb0;
const SHORTCUT: usize = 0x220;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::BUTTON, 0x228, 0x8650f0, "button tooltip provider getter"),
        Point::keep(0x8650f0, "48 8b 41 58 c3", "button tooltip provider").uses(&[PROVIDER]),
        Point::method(classes::BUTTON, 0x198, 0x15aeea0, "button shortcut getter"),
        Point::keep(0x15aeea0, "48 89 5c 24 08 48 89 54 24 10 57 48 83 ec 30", "button shortcut"),
        Point::keep(0x15aeebd, "48 8d 91 04 01 00 00 48 8b cb e8 c4 12 fb ff c7 44 24 20 01 00 00 00 48 83 7b 10 00 75 37 48 8b 97 b0 00 00 00 48 81 c2 20 02 00 00 48 83 7a 18 10 72 03", "button key and fallback shortcut").uses(&[KEY, DEFINITION, SHORTCUT]),
    ]
}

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

fn candidate(m: &Memory, hit: usize, alerts: &AlertTooltips) -> Result<Option<AlertTooltip>> {
    if m.u8(hit + element::DEAD)? != 0 || m.u8(hit + element::VISIBLE)? == 0 {
        return Ok(None);
    }
    if let Some(text) = managed(hit) {
        // A bound element owns both strings, including an explicit empty
        // tooltip, but a provider may override the position and flags.
        if m.ptr(hit)? != m.at(classes::BUTTON) || m.ptr(hit + PROVIDER)? != 0 {
            return Ok(None);
        }
        return Ok(Some(AlertTooltip { main: text, delayed: Vec::new(), flags: [1, 0, 0, 1], position: GuiPos::new(0, 0) }));
    }
    let Some(alert) = alerts.get(hit) else { return Ok(None) };
    Ok(without_provider_or_shortcut(m, hit)?.then(|| alert.clone()))
}

pub(crate) fn advance(m: &Memory, idler: usize, alerts: &AlertTooltips, available: bool, progress: &mut Progress) -> Result<()> {
    let can_hit = available
        && alerts.enabled()
        && matches!(progress.remaining, Remaining::Empty | Remaining::Motion)
        && progress.drag == Drag::None
        // A deferred hit skips the final content observer, including its
        // suppression under a non-modal framework control.
        && crate::framework_tooltip_at().is_none();
    // Modifiers prevent local supply but still allow the game to check
    // whether the cursor has left the previous target.
    let request = if can_hit && crate::modifiers_held() == Default::default() {
        match window_ordering::hit_list_top_owner(m)? {
            Some(target) => candidate(m, target, alerts)?.map(|content| TooltipRequest { target, content }),
            None => None,
        }
    } else {
        None
    };
    // A full update may have painted the old hit. Its pointer is an
    // identity key only: never follow an old hit into a removed panel.
    let was_local = |previous| alerts.get(previous).is_some() || managed(previous).is_some();
    display_tooltip(m, idler, can_hit, request, was_local, progress)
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
