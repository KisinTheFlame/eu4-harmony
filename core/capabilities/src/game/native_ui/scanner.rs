//! Audit the displayed controls without sending input or invoking a receiver.
use super::{classes, controls, element_name};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    layout::NativeObject,
    memory::Memory,
    objects::{campaign, gui::GuiScrollbar, EventWindow, GuiButton, GuiCallback, InGameIdler},
    points::native_callback_stubbed,
};
use eu4_harmony_core_render::drawing::panels::{self, DisplayedObjectId};
use eu4_harmony_remote::native_ui::{UnboundControlReason as Reason, UnboundControlViolation};
use std::collections::BTreeSet;

// No implicit exemptions by name, suffix, callback class or screen position.
// Add an entry only with evidence for the particular window and control.
const DECORATIVE_NO_SIGNAL_ALLOWLIST: &[(&str, &str)] = &[
    ("DefaultConfirm", "Background"),
    ("DefaultInfoDialog", "Background"),
    ("DefaultPopup", "Background"),
    ("affected_allies_shield_item", "ShieldButton"),
    ("countrycourtview_abilitylistitem", "progress_bar_frame"),
    ("countryreligionview", "become_Defender_of_the_Faith"),
    ("flagship_designer", "flagship_designer"),
    ("goto_box", "goto_box"),
    ("great_powers", "great_powers_bg"),
    ("guru_teaching_entry", "frame_button"),
    ("history_window", "background"),
    ("holy_site_entry", "countryshield"),
    ("hre_empty_elector", "elector_shield"),
    ("hre_vote_box", "hre_vote_box"),
    ("minimap_panel", "custom_mapmode_overlay"),
    ("papacy_window", "papacy_bg"),
    ("province_window", "likely_rebel_shield"),
    ("waroverview", "waroverview_bg"),
];
const PURE_LOCAL_UI_ALLOWLIST: &[(&str, &str, u32)] = &[
    ("outliner", "button_outliner_options", 0x82a280),
    ("toggle_message_interface_window", "ToggleMessageInterface", 0x82edc0),
    ("message_window", "msg_icons_filter_me", 0x8241a0),
    ("message_window", "msg_icons_filter_interesting", 0x8241a0),
    ("message_window", "msg_icons_filter_other", 0x8241a0),
    ("minimap_panel", "zoom_in", 0x124b3d0),
    ("minimap_panel", "zoom_out", 0x124b4d0),
    ("minimap_panel", "OPENbutton", 0x124b850),
    ("minimap_panel", "closebutton", 0x124b850),
    ("minimap_panel", "button_pick_shortcut", 0x124b6a0),
    ("minimap_panel", "category_button_political", 0x124b610),
    ("minimap_panel", "category_button_economical", 0x124b5d0),
    ("minimap_panel", "category_button_geographical", 0x124b5f0),
    ("minimap_panel", "category_button_map", 0x124b630),
    ("mapmode_list_window", "close_button", 0x124aed0),
    ("startup_screen", "country_tab_button", 0x13bb520),
    ("startup_screen", "religion_tab_button", 0x13bb520),
    ("startup_screen", "government_tab_button", 0x13bb520),
    ("startup_screen", "environment_tab_button", 0x13bb520),
    ("enabled_dlc_entry", "dlc_button", 0x1088530),
    ("enabled_dlc_entry", "dlc_button", 0x1088550),
];

pub(super) fn system_menu(name: &str) -> bool {
    matches!(name, "ingame_main_menu" | "PauseMenu" | "ingame_load_menu" | "gamesettings")
}

#[derive(Default)]
pub(super) struct Audit {
    roots: BTreeSet<usize>,
    parts: BTreeSet<usize>,
    pub violations: Vec<UnboundControlViolation>,
}

impl Audit {
    pub fn new(m: &Memory, idler: InGameIdler) -> Result<Self> {
        let mut audit = Self::default();
        if !panels::uses_ordered_inputs() {
            return Ok(audit);
        }
        audit.roots.extend(panels::inspection_roots(m, idler)?.into_iter().map(|h| h.addr()));
        for popup in idler.popups().read(m, 4096)? {
            if popup.is_class(m, campaign::classes::EVENT_WINDOW)? {
                if EventWindow::from_addr(popup.addr()).is_some_and(|w| w.open(m) == Ok(true)) {
                    audit.roots.insert(m.ptr(popup.addr() + EventWindow::GUI_WINDOW)?);
                }
            } else if panels::is_callback_dialog_vtable(m, m.ptr(popup.addr())?) {
                if let Some(dialog) = eu4_harmony_core_native::objects::GuiDialog::from_addr(popup.addr()) {
                    if !dialog.done(m)? {
                        if let Some(win) = dialog.window(m)? {
                            audit.roots.insert(win.addr());
                        }
                    }
                }
            } else if popup.is_class(m, classes::WINDOW)? || popup.is_class(m, classes::DERIVED_WINDOW)? {
                audit.roots.insert(popup.addr());
            }
        }
        for message in idler.message_windows().read(m, 4096)? {
            if !message.closing(m)? {
                if let Some(win) = message.popup(m)? {
                    audit.roots.insert(win.addr());
                }
            }
        }
        Ok(audit)
    }

    pub fn include(&mut self, windows: &BTreeSet<usize>) {
        if panels::uses_ordered_inputs() {
            self.roots.extend(windows);
        }
    }
    pub fn roots(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.roots).into_iter().collect()
    }

    pub fn scrollbar(&mut self, m: &Memory, addr: usize) -> Result<()> {
        for part in [GuiScrollbar::THUMB, GuiScrollbar::TRACK, GuiScrollbar::DECREMENT, GuiScrollbar::INCREMENT] {
            self.parts.insert(m.ptr(addr + part)?);
        }
        Ok(())
    }

    pub fn check(&mut self, m: &Memory, idler: InGameIdler, window: &str, addr: usize) -> Result<()> {
        if self.parts.contains(&addr) {
            return Ok(());
        }
        let Some(kind) = controls::enabled_clickable(m, addr)? else { return Ok(()) };
        let toggle = kind == "checkbox";
        let button = GuiButton::from_addr(addr).ok_or("null button")?;
        let left = toggle || button.left_click(m)?;
        let right = !toggle && button.right_click(m)?;
        if !left && !right {
            return Ok(());
        }
        let id = DisplayedObjectId::from_addr(addr);
        let extension_bound = !toggle && eu4_harmony_core_interface::has_active_subscription(addr);
        let primary = left && (extension_bound || panels::has_primary_binding(m, idler, id, toggle)?);
        let secondary = !left && right && (extension_bound || panels::has_right_click_binding(id));
        if primary || secondary {
            return Ok(());
        }
        let elem = eu4_harmony_core_native::objects::GuiElement::from_addr(addr).ok_or("missing control")?;
        let name = element_name(m, elem)?.unwrap_or_default();
        let signal = Signal::read(m, button, toggle, left, right)?;
        if let Some(reason) = classify(window, &name, &signal, |rva| native_callback_stubbed(rva as usize)) {
            self.violations.push(UnboundControlViolation {
                window_name: window.into(),
                control_name: name,
                kind: kind.into(),
                left,
                right,
                callback_rva: signal.targets.iter().copied().find(|&r| native_callback_stubbed(r as usize)).or_else(|| signal.targets.first().copied()),
                reason,
            });
        }
        Ok(())
    }
}

#[derive(Default)]
struct Signal {
    empty: bool,
    unknown: bool,
    targets: Vec<u32>,
}

impl Signal {
    fn record_target(&mut self, m: &Memory, target: usize) {
        if target == 0 {
            return;
        }
        if let Some(rva) = target.checked_sub(m.base).and_then(|r| u32::try_from(r).ok()).filter(|&r| r != 0) {
            self.targets.push(rva);
        } else {
            self.unknown = true;
        }
    }

    fn unwrap_vslot(m: &Memory, cb: usize, vslot_addr: usize) -> Result<usize> {
        let Some(rva) = vslot_addr.checked_sub(m.base).and_then(|r| u32::try_from(r).ok()) else {
            return Ok(vslot_addr);
        };
        match rva {
            0 | 0x955a0 | 0xe9660 => Ok(0),
            0x474180 | 0x8361f0 | 0x836430 => m.ptr(cb + 0x10),
            0x836410 => m.ptr(cb + 0x18),
            0x474160 | 0x8363f0 => m.ptr(cb + 0x20),
            0x8363d0 => m.ptr(cb + 0x28),
            0x474140 | 0x8363b0 => m.ptr(cb + 0x30),
            0x836390 | 0x8365b0 => m.ptr(cb + 0x38),
            0x474120 | 0x8361d0 | 0x836570 => m.ptr(cb + 0x40),
            0x836530 => m.ptr(cb + 0x48),
            0x474100 | 0x8361b0 | 0x836590 => m.ptr(cb + 0x50),
            0x836510 => m.ptr(cb + 0x58),
            0x4740e0 | 0x836190 => m.ptr(cb + 0x60),
            0x836140 | 0x836550 => m.ptr(cb + 0x70),
            0x836100 | 0x836230 => m.ptr(cb + 0x80),
            0x836160 | 0x836210 => m.ptr(cb + 0x90),
            0x8360e0 => m.ptr(cb + 0xa0),
            0x836120 => m.ptr(cb + 0xd0),
            _ => Ok(vslot_addr),
        }
    }

    fn read(m: &Memory, button: GuiButton, toggle: bool, left: bool, right: bool) -> Result<Self> {
        let list = button.signal().listeners();
        let mut signal = Self::default();
        let callbacks = list.read(m, 1024)?;
        signal.unknown = usize::try_from(list.count(m)?).ok() != Some(callbacks.len());
        for callback in callbacks {
            let cb = callback.addr();
            if callback.is_class(m, classes::CALLBACK)? {
                if toggle {
                    for offset in [0x70, 0x40, 0x10, 0x28, 0x18] {
                        signal.record_target(m, m.ptr(cb + offset)?);
                    }
                } else {
                    if left {
                        for offset in [GuiCallback::CLICKED, 0x10] {
                            signal.record_target(m, m.ptr(cb + offset)?);
                        }
                    }
                    if right {
                        for offset in [GuiCallback::RIGHT_CLICK, 0x58] {
                            signal.record_target(m, m.ptr(cb + offset)?);
                        }
                    }
                }
            } else {
                let mut check_slots = |slots: &[usize]| -> Result<()> {
                    for &slot in slots {
                        let target = Self::unwrap_vslot(m, cb, callback.vslot(m, slot)?)?;
                        signal.record_target(m, target);
                    }
                    Ok(())
                };
                if toggle {
                    check_slots(&[0x08, 0x10, 0x18, 0x20, 0x30])?;
                } else {
                    if left {
                        check_slots(&[0x10, 0x18])?;
                    }
                    if right {
                        check_slots(&[0x68, 0x70])?;
                    }
                }
            }
        }
        signal.empty = signal.targets.is_empty() && !signal.unknown;
        Ok(signal)
    }
}

fn classify(window: &str, name: &str, signal: &Signal, stubbed: impl Fn(u32) -> bool) -> Option<Reason> {
    if signal.empty {
        let decorative = DECORATIVE_NO_SIGNAL_ALLOWLIST.contains(&(window, name))
            || ((window.starts_with("eu4harmony_") || window.starts_with("eu4h_"))
                && matches!(name, "eu4h_background" | "eu4h_button_area_background" | "eu4h_shield_left" | "eu4h_shield_right"));
        return (!decorative).then_some(Reason::EmptySignalNotDecorative);
    }
    if signal.targets.iter().any(|&rva| stubbed(rva)) {
        return Some(Reason::NativeCallbackStubbed);
    }
    if !signal.unknown && !signal.targets.is_empty() && signal.targets.iter().all(|&rva| PURE_LOCAL_UI_ALLOWLIST.contains(&(window, name, rva))) {
        return None;
    }
    Some(Reason::UnmigratedNativeCallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::GuiSignal,
        test_image::{Image, Object},
    };

    #[test]
    fn empty_signals_fail_for_unaudited_buttons_and_checkboxes() {
        let object = Object::new(0x298);
        let button = GuiButton::from_addr(object.at()).unwrap();
        let signal = Signal::read(&Memory { base: 0 }, button, false, true, false).unwrap();
        for name in ["buy", "checkbox"] {
            assert_eq!(classify("panel", name, &signal, |_| false), Some(Reason::EmptySignalNotDecorative));
        }
        assert_eq!(classify("eu4harmony_qa_play_parity_army_sync", "eu4h_background", &signal, |_| false), None);
        assert_eq!(classify("eu4h_ribbon", "eu4h_background", &signal, |_| false), None);
        assert_eq!(classify("eu4h_popup_1", "eu4h_shield_left", &signal, |_| false), None);
    }

    #[test]
    fn inspect_every_subscriber_and_use_the_target_instead_of_its_dispatch_thunk() {
        let image = Image::new();
        let m = image.memory();
        let callback = |rva| {
            Object::new(GuiCallback::SIZE)
                .u64(0, m.at(classes::CALLBACK) as u64)
                .u64(GuiCallback::CLICKED, (m.base + rva) as u64)
                .u64(GuiCallback::RIGHT_CLICK, (m.base + 56) as u64)
        };
        let object = Object::new(0x298).list(GuiButton::SIGNAL + GuiSignal::LISTENERS, vec![(callback(12usize), false), (callback(32usize), false)]);
        let button = GuiButton::from_addr(object.at()).unwrap();
        let signal = Signal::read(m, button, false, true, false).unwrap();
        assert_eq!(signal.targets, [12, 32]);
        let audit = |rva| classify("window", "local", &signal, |site| site == rva);
        assert_eq!(audit(32), Some(Reason::NativeCallbackStubbed));
        assert_eq!(audit(56), Some(Reason::UnmigratedNativeCallback));
        assert_eq!(Signal::read(m, button, false, false, true).unwrap().targets, [56, 56]);

        let void_cb = Object::new(GuiCallback::SIZE).u64(0, m.at(classes::CALLBACK) as u64).u64(0x10, (m.base + 0x124b850) as u64);
        let void_btn = Object::new(0x298).list(GuiButton::SIGNAL + GuiSignal::LISTENERS, vec![(void_cb, false)]);
        let void_sig = Signal::read(m, GuiButton::from_addr(void_btn.at()).unwrap(), false, true, false).unwrap();
        assert_eq!(void_sig.targets, [0x124b850]);
        assert_eq!(classify("minimap_panel", "OPENbutton", &void_sig, |_| false), None);
    }

    #[test]
    fn menus_and_scrollbar_parts_are_excluded_by_identity() {
        for menu in ["ingame_main_menu", "PauseMenu", "ingame_load_menu", "gamesettings"] {
            assert!(system_menu(menu))
        }
        assert!(!system_menu("menu_button"));
        let mut audit = Audit::default();
        let bar = Object::new(0x400).u64(GuiScrollbar::THUMB, 1).u64(GuiScrollbar::TRACK, 2).u64(GuiScrollbar::DECREMENT, 3).u64(GuiScrollbar::INCREMENT, 4);
        audit.scrollbar(&Memory { base: 0 }, bar.at()).unwrap();
        assert_eq!(audit.parts, BTreeSet::from([1, 2, 3, 4]));
    }
}
