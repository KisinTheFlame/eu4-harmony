//! The in-game alert manager has already built these tooltip values when
//! the scene is sealed. Only the owner walks its fixed array. Presentation
//! matches the actual GUI hit within that publication, even on first hover.
use crate::input::GuiPos;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{
        gui::{classes, element, window},
        InGameIdler, World,
    },
    points::{GameFunction, Point},
};

const TUTORIAL: usize = 0x7483;
const OVERLAY: usize = 0x1678;
const OVERLAY_WINDOW: usize = 0x38;
const COUNT: usize = 0x72;
const STRIDE: usize = 0xa8;
const WINDOW: usize = 0x48;
const TOOLTIP: usize = 0x58;
const DYNAMIC: usize = 0x4b;
const SCOPE: usize = 0x38;
const FLAGS: usize = 0x40;
const POSITION: usize = 0x44;

const FIND: GameFunction<4> = GameFunction::at(0x154f650);
const BANNER: &[u8] = b"alerticon_banner";
struct ButtonList {
    elements: usize,
    names: usize,
}
const BUTTONS: [ButtonList; 3] =
    [ButtonList { elements: 0x5b8, names: 0x5d0 }, ButtonList { elements: 0x618, names: 0x630 }, ButtonList { elements: 0x5e8, names: 0x600 }];

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xb818c0, "48 8b 05 b1 e5 7b 01 44 38 b0 83 74 00 00", "tutorial overrides GUI tooltips").uses(&[TUTORIAL]),
        Point::keep(0xb81978, "49 8b 8f 78 16 00 00 48 85 c9 74 19 48 8b 41 38 80 b8 f5 00 00 00 00", "window with priority over alert tooltips").uses(&[
            OVERLAY,
            OVERLAY_WINDOW,
            window::OPEN,
        ]),
        Point::keep(0xb86b81, "49 8b 8f 00 14 00 00 e8 c3 92 27 00", "in-game alert tooltip manager").uses(&[InGameIdler::MESSAGE_ICON_HOLDER]),
        Point::keep(0xdffeb4, "49 8d 48 38 48 83 79 18 10", "alert tooltip scope").uses(&[SCOPE]),
        Point::keep(0xdffed5, "49 8d 7e 48", "first alert window").uses(&[WINDOW]),
        Point::keep(0xdffeeb, "48 8d 15 0e 68 f2 00 ff 50 68 49 3b c7", "match the alert's banner button").uses(&[window::FIND_BUTTON]),
        Point::keep(0xdfff00, "48 81 c7 a8 00 00 00 83 fb 72 7c d4", "alert tooltip slot walk").uses(&[STRIDE, COUNT]),
        Point::keep(0xdfffa3, "83 fb 4b 75 0a 8b d3 49 8b ce e8 8e ab 00 00", "alert rebuilt on hover").uses(&[DYNAMIC]),
        Point::keep(0xdfffb5, "48 69 c8 a8 00 00 00 49 8d 56 58 48 03 d1 48 8b ce e8 c5 00 00 00", "copy a stored alert tooltip").uses(&[STRIDE, TOOLTIP]),
        Point::keep(0xe000ea, "48 8d 56 20", "delayed alert text").uses(&[game_string::OBJECT]),
        Point::keep(0xe00121, "0f b6 46 40 88 47 40 0f b6 46 41 88 47 41 0f b6 46 42 88 47 42 0f b6 46 43 88 47 43 48 8b 46 44", "alert flags and position")
            .uses(&[FLAGS, POSITION]),
        Point::keep(FIND, "40 55 48 83 ec 20 48 8d 6c 24 20 48 89 5d 10 48 63 da", "find an element in a window's name and pointer arrays"),
        Point::keep(0x154873d, "4c 8d 89 b8 05 00 00 4c 8d 81 d0 05 00 00 8b d5 48 8b cb e8 fb 6e 00 00", "first button list")
            .uses(&[BUTTONS[0].elements, BUTTONS[0].names]),
        Point::keep(0x1548761, "4c 8d 8f 18 06 00 00 4c 8d 87 30 06 00 00 8b d5 48 8b cb e8 d7 6e 00 00", "second button list")
            .uses(&[BUTTONS[1].elements, BUTTONS[1].names]),
        Point::keep(0x1548785, "4c 8d 8f e8 05 00 00 4c 8d 87 00 06 00 00 8b d5 48 8b cb e8 b3 6e 00 00", "third button list")
            .uses(&[BUTTONS[2].elements, BUTTONS[2].names]),
    ]
}

/// The original game bytes, before shortcut formatting and delayed display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertTooltip {
    pub main: Vec<u8>,
    pub delayed: Vec<u8>,
    pub flags: [u8; 4],
    pub position: GuiPos,
}

/// Equality key for a GUI button within this scene only. Never dereferenced.
#[derive(Debug, PartialEq, Eq)]
struct Banner(usize);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AlertTooltips {
    enabled: bool,
    entries: Vec<(Banner, AlertTooltip)>,
}

impl AlertTooltips {
    pub(super) fn capture(m: &Memory, idler: usize) -> Self {
        Self::read(m, idler).unwrap_or_else(|e| {
            log_once!("drawing: alert tooltips unavailable: {e}");
            Self::default()
        })
    }

    fn read(m: &Memory, idler: usize) -> Result<Self> {
        if !super::tooltip::enabled(m, idler)? {
            return Ok(Self::default());
        }
        let Some(world) = World::current(m)? else { return Ok(Self::default()) };
        if world.map_manager(m)?.map(|v| v.addr()) != Some(idler) || world.clearing(m)? {
            return Ok(Self::default());
        }
        // The map switch governs every tooltip. These higher-priority
        // providers affect the game's banners only.
        let no_banners = Self { enabled: true, entries: Vec::new() };
        if m.u8(world.addr() + TUTORIAL)? != 0 {
            return Ok(no_banners);
        }
        let overlay = m.ptr(idler + OVERLAY)?;
        if overlay != 0 && m.u8(m.ptr(overlay + OVERLAY_WINDOW)? + window::OPEN)? != 0 {
            return Ok(no_banners);
        }
        let manager = m.ptr(idler + InGameIdler::MESSAGE_ICON_HOLDER)?;
        if manager == 0 {
            return Ok(no_banners);
        }
        Self::collect(m, manager, |window| banner(m, window))
    }

    fn collect(m: &Memory, manager: usize, mut find: impl FnMut(usize) -> Result<Option<Banner>>) -> Result<Self> {
        let mut entries = Vec::new();
        // Keep only owned strings within the budget, including spare capacity.
        let mut remaining = 1 << 20;
        for index in 0..COUNT {
            // 0xdfffa3 recomputes this slot. Diplomatic offers are a separate
            // live list beyond the fixed array and never enter this walk.
            if index == DYNAMIC {
                continue;
            }
            let slot = manager + index * STRIDE;
            let window = m.ptr(slot + WINDOW)?;
            if window == 0 || m.u8(window + window::DEAD)? != 0 || m.u8(window + window::OPEN)? == 0 {
                continue;
            }
            let tooltip = slot + TOOLTIP;
            let flags = m.u32(tooltip + FLAGS)?.to_le_bytes();
            if flags[2] != 0 {
                // An explicit position can belong to an earlier cursor.
                continue;
            }
            let Some(hit) = find(window)? else { continue };
            let main = text(m, tooltip)?;
            let delayed = text(m, tooltip + game_string::OBJECT)?;
            let size = main.capacity() + delayed.capacity();
            if size > remaining {
                continue;
            }
            remaining -= size;
            let position = GuiPos::new(m.i32(tooltip + POSITION)?, m.i32(tooltip + POSITION + 4)?);
            entries.push((hit, AlertTooltip { main, delayed, flags, position }));
        }
        Ok(Self { enabled: true, entries })
    }

    /// Rotate the first title each publication so a missing font character
    /// or an upload failure cannot spend every scene's budget on one banner.
    pub(super) fn titles(&self, sequence: u64) -> impl Iterator<Item = &[u8]> {
        let (before, after) = self.entries.split_at(sequence as usize % self.entries.len().max(1));
        after.iter().chain(before).map(|(_, value)| value.main.as_slice())
    }

    /// Only the world owner checks replayed input. The simulation may
    /// advance while the GUI still shows the last complete publication.
    pub(super) fn unchanged(&self, m: &Memory, idler: usize) -> bool {
        !self.enabled || Self::read(m, idler).is_ok_and(|current| current == *self)
    }

    /// Whether the sealed scene permits displaying tooltips.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn get(&self, hit: usize) -> Option<&AlertTooltip> {
        self.entries.iter().find(|(key, _)| key.0 == hit).map(|(_, value)| value)
    }
}

/// Do the read-only searches of 0x1548720 in the game's order. Its missing
/// button path reports an error and substitutes the GUI's fallback button.
fn banner(m: &Memory, window: usize) -> Result<Option<Banner>> {
    if m.ptr(window)? != m.at(classes::WINDOW) {
        return Ok(None);
    }
    for list in BUTTONS {
        let button = FIND.call(m, [BANNER.as_ptr() as usize, BANNER.len(), window + list.names, window + list.elements])?;
        if button == 0 {
            continue;
        }
        if m.ptr(button)? != m.at(classes::BUTTON) || m.u8(button + element::DEAD)? != 0 || m.u8(button + element::VISIBLE)? == 0 {
            return Ok(None);
        }
        return Ok((text(m, button + SCOPE)? == b"alert_scope").then_some(Banner(button)));
    }
    Ok(None)
}

/// 0xe00090 copies through the first NUL, ignoring any remaining bytes.
fn text(m: &Memory, at: usize) -> Result<Vec<u8>> {
    let mut bytes = game_string::read(m, at)?;
    if let Some(end) = bytes.iter().position(|&byte| byte == 0) {
        bytes.truncate(end);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Memory = Memory { base: 0 };

    fn slot(manager: &mut [u8], index: usize, window: &[u8]) -> usize {
        let start = index * STRIDE + WINDOW;
        manager[start..start + 8].copy_from_slice(&(window.as_ptr() as usize).to_le_bytes());
        index * STRIDE + TOOLTIP
    }

    fn inline(target: &mut [u8], text: &[u8]) {
        target[game_string::CAPACITY] = game_string::INLINE as u8;
        // This buffer holds a zero-initialized MSVC short string.
        unsafe { game_string::set_inline(target.as_mut_ptr(), text) };
    }

    #[test]
    fn first_hover_gets_the_two_owned_native_strings_for_this_button_only() {
        let mut manager = vec![0u8; COUNT * STRIDE];
        let mut window = [0u8; window::OPEN + 1];
        window[window::OPEN] = 1;
        let at = slot(&mut manager, COUNT - 1, &window);
        inline(&mut manager[at..], b"\xa7Yabc\0tail");
        inline(&mut manager[at + game_string::OBJECT..], b"@ENG");
        manager[at + FLAGS..at + POSITION].copy_from_slice(&[1, 1, 0, 1]);
        manager[at + POSITION..at + POSITION + 4].copy_from_slice(&(-2i32).to_le_bytes());
        manager[at + POSITION + 4] = 7;
        let read = |data: &[u8]| AlertTooltips::collect(&M, data.as_ptr() as usize, |_| Ok(Some(Banner(42)))).unwrap();
        let captured = read(&manager);
        assert!(captured.enabled());
        assert!(captured.get(0).is_none());
        assert!(captured.get(43).is_none());
        inline(&mut manager[at + game_string::OBJECT..], b"@FRA");
        assert_ne!(read(&manager), captured);
        drop(manager);
        let value = captured.get(42).unwrap();
        assert_eq!(value.main, b"\xa7Yabc");
        assert_eq!(value.delayed, b"@ENG");
        assert_eq!(value.flags, [1, 1, 0, 1]);
        assert_eq!(value.position, GuiPos::new(-2, 7));
    }

    #[test]
    fn title_preparation_rotates_through_visible_main_strings_only() {
        let mut data = vec![0u8; COUNT * STRIDE];
        let mut window = [0u8; window::OPEN + 1];
        window[window::OPEN] = 1;
        for (index, text) in [b"one", b"two"].into_iter().enumerate() {
            let at = slot(&mut data, index, &window);
            inline(&mut data[at..], text);
            inline(&mut data[at + game_string::OBJECT..], b"delayed");
        }
        let captured = AlertTooltips::collect(&M, data.as_ptr() as usize, |_| Ok(Some(Banner(42)))).unwrap();
        assert!(captured.titles(1).eq([b"two", b"one"]));
        assert!(captured.titles(2).eq([b"one", b"two"]));
        assert!(AlertTooltips::default().titles(1).next().is_none());
    }

    #[test]
    fn hidden_dead_dynamic_and_position_dependent_slots_do_not_resolve_a_button() {
        let mut data = vec![0u8; COUNT * STRIDE];
        let mut visible = [0u8; window::OPEN + 1];
        visible[window::OPEN] = 1;
        let hidden = [0u8; window::OPEN + 1];
        let mut dead = visible;
        dead[window::DEAD] = 1;
        slot(&mut data, 0, &hidden);
        slot(&mut data, 1, &dead);
        slot(&mut data, DYNAMIC, &visible);
        let positioned = slot(&mut data, 2, &visible);
        data[positioned + FLAGS + 2] = 1;
        let captured = AlertTooltips::collect(&M, data.as_ptr() as usize, |_| panic!("unexpected button lookup")).unwrap();
        assert!(captured.entries.is_empty());
        assert!(captured.enabled());
        let missing = AlertTooltips::default();
        assert!(!missing.enabled());
        assert!(missing.unchanged(&M, 0));
    }

    #[test]
    fn rebuilding_the_window_invalidates_the_binding_even_with_identical_text() {
        let mut data = vec![0u8; COUNT * STRIDE];
        let mut window = [0u8; window::OPEN + 1];
        window[window::OPEN] = 1;
        let at = slot(&mut data, 0, &window);
        inline(&mut data[at..], b"Alert");
        let read = |button: Option<usize>| AlertTooltips::collect(&M, data.as_ptr() as usize, |_| Ok(button.map(Banner))).unwrap();
        let old = read(Some(1));
        let new = read(Some(2));
        assert_ne!(old, new);
        assert_eq!(old.get(1), new.get(2));
        assert!(new.get(1).is_none());
        assert!(read(None).entries.is_empty());
    }
}
