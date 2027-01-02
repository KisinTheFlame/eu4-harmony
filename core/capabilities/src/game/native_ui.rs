//! Display-thread inspection for developer builds. Bind via Caller so these
//! reads never open a world session or evaluate a tooltip provider.
mod controls;
mod scanner;
mod tree;

use super::{fail, Caller, GResult, Status};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::objects::{campaign, Application};
use eu4_harmony_core_native::{
    layout::NativeObject,
    memory::Memory,
    objects::{
        gui::{classes, functions, TooltipOwner},
        GuiButton, GuiEditBox, GuiElement, GuiManager, GuiScene, GuiWindow, InGameIdler, NativeString, SubwindowEntry,
    },
    points::Point,
};
use eu4_harmony_remote::native_ui::{args, NativeControlState, NativeTooltipSnapshot, NativeUiTree, NativeWindowState};
use std::{ffi::CString, fmt::Write};
use tree::inspect_tree;

/// Bound on the idler window list walk to guard against corrupted links.
const MAX_WINDOWS: usize = 4096;

/// Bound on a window's subwindow vector walk.
const MAX_SUBWINDOWS: usize = 1024;

/// Shared GUI dependency points are declared in player builds too.
pub fn points() -> Vec<Point> {
    Vec::new()
}

crate::catalogue::bind! {
    eu4_harmony_remote::native_ui: NativeUiRequest => NativeUiAnswer;
    Window => caller window;
    Tree => caller tree;
    Tooltip => caller tooltip;
}

/// Reserve backslash for escapes. The three formatting characters stand for
/// single bytes, so their UTF-8 spellings must escape both original bytes.
fn encode_game_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => out.push_str("\\\\"),
            b'\r' => out.push_str("\\r"),
            b'\n' | b'\t' | 0x20..=0x7e => out.push(char::from(bytes[i])),
            0xa7 => out.push('§'),
            0xa3 => out.push('£'),
            0xa4 => out.push('¤'),
            byte => {
                let len = eu4_harmony_core_native::game_text::len_at(bytes, i);
                if len > 1 {
                    if let Ok(s) = std::str::from_utf8(&bytes[i..i + len]) {
                        match s {
                            "§" | "£" | "¤" => write!(out, "\\xC2\\x{:02X}", bytes[i + 1]).unwrap(),
                            _ => out.push_str(s),
                        }
                        i += len;
                        continue;
                    }
                }
                write!(out, "\\x{byte:02X}").unwrap();
            }
        }
        i += 1;
    }
    out
}

fn element_name(m: &Memory, elem: GuiElement) -> Result<Option<String>> {
    let method = elem.vslot(m, GuiElement::NAME)?;
    let get = if method == m.at(functions::ELEMENT_NAME) {
        functions::ELEMENT_NAME
    } else if method == m.at(functions::WINDOW_NAME) {
        functions::WINDOW_NAME
    } else {
        return Ok(None);
    };
    NativeString::from_addr(get.call(m, [elem.addr()])?).map(|s| s.read(m).map(|bytes| encode_game_text(&bytes))).transpose()
}

fn camera_settled(m: &Memory, idler: InGameIdler) -> bool {
    use eu4_harmony_core_native::objects::Camera;
    let Ok(Some(cam)) = idler.camera(m) else { return true };
    if cam.is_class(m, Camera::CLASS) != Ok(true) {
        return true;
    }
    if cam.moving(m) != Ok(false) {
        return false;
    }
    let Ok(snap) = cam.snapshot(m) else { return true };
    if snap.locked {
        return true;
    }
    let sq = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    sq(snap.goal_position, snap.position) <= 0.02 && sq(snap.goal_look_at, snap.look_at) <= 0.02
}

fn holder_icons_settled(m: &Memory, idler: InGameIdler) -> bool {
    let Ok(blocked) = idler.alerts_blocked(m) else { return true };
    if blocked {
        return true;
    }
    let Ok(Some(holder)) = idler.message_icon_holder(m) else { return true };
    holder.animations_settled(m).unwrap_or(true)
}

#[derive(Clone, Copy)]
pub(super) enum ActiveIdler {
    InGame(InGameIdler),
    MainMenu,
}

fn tooltip_settled(m: &Memory, idler: ActiveIdler) -> bool {
    let hooks_ok = crate::hooks().is_none_or(|h| (h.interface_settled)());
    match idler {
        ActiveIdler::InGame(idler) => hooks_ok && camera_settled(m, idler),
        ActiveIdler::MainMenu => hooks_ok,
    }
}

fn settled(m: &Memory, idler: ActiveIdler) -> bool {
    match idler {
        ActiveIdler::InGame(ingame) => tooltip_settled(m, idler) && holder_icons_settled(m, ingame),
        ActiveIdler::MainMenu => tooltip_settled(m, idler),
    }
}

fn tree(_: Caller, args: args::Tree) -> GResult<NativeUiTree> {
    inspect_tree(display_memory()?, args)
}

fn tooltip(_: Caller) -> GResult<NativeTooltipSnapshot> {
    inspect_tooltip(display_memory()?)
}

fn inspect_tooltip(m: &Memory) -> GResult<NativeTooltipSnapshot> {
    let idler = active_idler(m)?;
    let settled = tooltip_settled(m, idler);
    let ActiveIdler::InGame(idler) = idler else {
        return Ok(NativeTooltipSnapshot {
            settled,
            visible: false,
            hit_element: None,
            displayed: String::new(),
            main: String::new(),
            delayed: String::new(),
        });
    };
    let addr = idler.tooltips(m)?;
    let owner = match TooltipOwner::from_addr(addr) {
        Some(owner) if owner.is_class(m, classes::TOOLTIP_OWNER)? => owner,
        _ => {
            return Ok(NativeTooltipSnapshot {
                settled,
                visible: false,
                hit_element: None,
                displayed: String::new(),
                main: String::new(),
                delayed: String::new(),
            })
        }
    };
    let holder = owner.holder(m)?;
    let visible =
        holder != 0 && m.ptr(holder)? == m.at(classes::TOOLTIP_HOLDER) && m.u8(holder + GuiElement::VISIBLE)? != 0 && m.u8(holder + GuiElement::DEAD)? == 0;
    let hit_element = GuiElement::from_addr(owner.hit_element(m)?).and_then(|hit| element_name(m, hit).ok().flatten());
    Ok(NativeTooltipSnapshot {
        settled,
        visible,
        hit_element,
        displayed: encode_game_text(&owner.cached_text().read(m)?),
        main: encode_game_text(&owner.main_text().read(m)?),
        delayed: encode_game_text(&owner.delayed_text().read(m)?),
    })
}

fn find_root_window(m: &Memory, idler: InGameIdler, target: &str) -> eu4_harmony_core_base::Result<Option<GuiWindow>> {
    for win in idler.windows().read(m, MAX_WINDOWS)? {
        if win.is_class(m, classes::WINDOW)? {
            if let Some(gui) = GuiElement::from_addr(win.gui_addr()) {
                if gui.is_class(m, classes::WINDOW_GUI)? && gui.vslot(m, GuiElement::NAME)? == m.at(functions::WINDOW_NAME) {
                    if let Some(name) = NativeString::from_addr(functions::WINDOW_NAME.call(m, [gui.addr()])?) {
                        if name.read(m)? == target.as_bytes() {
                            return Ok(Some(win));
                        }
                    }
                }
            }
        }
    }
    Ok(None)
}

fn find_subwindow(m: &Memory, root: GuiWindow, target: &str) -> eu4_harmony_core_base::Result<Option<GuiWindow>> {
    let (begin, end) = root.subwindows().bounds(m)?;
    if begin == 0 || end < begin || !(end - begin).is_multiple_of(SubwindowEntry::SIZE) {
        return Ok(None);
    }
    let count = ((end - begin) / SubwindowEntry::SIZE).min(MAX_SUBWINDOWS);
    for i in 0..count {
        let Some(entry) = SubwindowEntry::from_addr(begin + i * SubwindowEntry::SIZE) else {
            continue;
        };
        if entry.name().read(m)? == target.as_bytes() {
            if let Some(sub) = entry.window(m)? {
                if sub.is_class(m, classes::WINDOW)? {
                    return Ok(Some(sub));
                }
            }
        }
    }
    Ok(None)
}

fn matches_element_name(m: &Memory, elem: GuiElement, target: &str) -> eu4_harmony_core_base::Result<bool> {
    if elem.vslot(m, GuiElement::NAME)? != m.at(functions::ELEMENT_NAME) {
        return Ok(false);
    }
    let Some(name) = NativeString::from_addr(functions::ELEMENT_NAME.call(m, [elem.addr()])?) else {
        return Ok(false);
    };
    Ok(name.read(m)? == target.as_bytes())
}

fn inspect_control(m: &Memory, win: GuiWindow, name: &str) -> eu4_harmony_core_base::Result<NativeControlState> {
    let Ok(c_name) = CString::new(name) else {
        return Ok(NativeControlState { name: name.into(), kind: "missing".into(), visible: false, dead: false, disabled: None, focused: None });
    };
    let probes: [(&str, usize, Option<usize>); 4] = [
        ("edit_box", GuiWindow::FIND_EDIT_BOX, Some(classes::EDIT_BOX)),
        ("text_box", GuiWindow::FIND_TEXT, Some(classes::TEXT_BOX)),
        ("button", GuiWindow::FIND_BUTTON, Some(classes::BUTTON)),
        ("icon", GuiWindow::FIND_ICON, None),
    ];
    for (kind, slot, expected_class) in probes {
        let find = win.vslot(m, slot)?;
        let Some(elem) = GuiElement::from_addr(m.call(find, &[win.addr(), c_name.as_ptr() as usize])?) else {
            continue;
        };
        if let Some(class) = expected_class {
            if !elem.is_class(m, class)? {
                continue;
            }
        }
        // Lookup misses on EU4 windows can return shared dummy fallback
        // objects, so require the element's own name to match `name`.
        if !matches_element_name(m, elem, name)? {
            continue;
        }
        let visible = elem.visible(m)?;
        let dead = elem.dead(m)?;
        let disabled = if kind == "button" {
            let button = GuiButton::from_addr(elem.addr()).ok_or("missing button")?;
            Some(button.state(m)? == GuiButton::STATE_DISABLED || button.transparent(m)?)
        } else {
            None
        };
        let focused = if kind == "edit_box" {
            match GuiEditBox::from_addr(elem.addr()) {
                Some(edit) => Some(edit.focused(m)?),
                None => None,
            }
        } else {
            None
        };
        return Ok(NativeControlState { name: name.into(), kind: kind.into(), visible, dead, disabled, focused });
    }
    Ok(NativeControlState { name: name.into(), kind: "missing".into(), visible: false, dead: false, disabled: None, focused: None })
}

fn display_memory() -> GResult<&'static Memory> {
    if !eu4_harmony_core_base::is_main_thread() {
        return fail(Status::WrongContext, "native windows require the main thread");
    }
    if eu4_harmony_core_session::sessions::loading() {
        return fail(Status::NotReady, "loading a save");
    }
    let Some(m) = eu4_harmony_core_native::memory() else { return fail(Status::Unavailable, "game unavailable") };
    Ok(m)
}

fn find_registered_window(m: &Memory, target: &str) -> eu4_harmony_core_base::Result<Option<GuiWindow>> {
    use eu4_harmony_core_native::layout::ValVec;
    let Some(mgr) = GuiManager::current(m)? else { return Ok(None) };
    let scene = mgr.scene(m)?;
    let scene_root = scene.map(GuiScene::root_addr);
    let objs = ValVec::<usize>::from_addr(mgr.addr() + GuiManager::REGISTERED_WIDGETS).ok_or("missing registered widgets")?.read(m, 65536)?;
    for obj in objs {
        if obj == 0 {
            continue;
        }
        let class = m.ptr(obj)?;
        if class != m.at(classes::WINDOW_GUI) && class != m.at(classes::DERIVED_WINDOW_GUI) {
            continue;
        }
        let Some(addr) = obj.checked_sub(GuiWindow::GUI) else { continue };
        let Some(win) = GuiWindow::from_addr(addr) else { continue };
        if win.dead(m)? {
            continue;
        }
        let node = win.node(m)?;
        if node == 0 || (Some(node) != scene_root && m.ptr(node + GuiScene::PARENT)? == 0) {
            continue;
        }
        if let Some(gui) = GuiElement::from_addr(win.gui_addr()) {
            if let Some(name) = element_name(m, gui)? {
                if name == target {
                    return Ok(Some(win));
                }
            }
        }
    }
    Ok(None)
}

fn active_idler(m: &Memory) -> GResult<ActiveIdler> {
    let Some(app) = Application::current(m)? else { return fail(Status::NotInGame, "no application") };
    let addr = app.current_idler(m)?;
    let Some(idler) = InGameIdler::from_addr(addr) else { return fail(Status::NotInGame, "no active idler") };
    if idler.is_class(m, campaign::classes::MAP_MANAGER)? {
        Ok(ActiveIdler::InGame(idler))
    } else if m.ptr(addr)? == m.at(classes::MAIN_MENU) {
        Ok(ActiveIdler::MainMenu)
    } else {
        fail(Status::NotInGame, "no active game or main menu idler")
    }
}

/// Inspects a live native window (or subwindow) and optional named child controls.
pub fn window(_: Caller, args: args::Window) -> GResult<NativeWindowState> {
    inspect_window(display_memory()?, args)
}

fn inspect_window(m: &Memory, args::Window { window, subwindow, controls }: args::Window) -> GResult<NativeWindowState> {
    let root = match active_idler(m)? {
        ActiveIdler::InGame(idler) => match find_root_window(m, idler, &window)? {
            Some(win) => Some(win),
            None => find_registered_window(m, &window)?,
        },
        ActiveIdler::MainMenu => find_registered_window(m, &window)?,
    };
    let Some(root) = root else {
        return Ok(NativeWindowState { found: false, open: false, dead: false, controls: Vec::new() });
    };
    let target = match subwindow.as_deref() {
        Some(sub) => match find_subwindow(m, root, sub)? {
            Some(w) => w,
            None => return Ok(NativeWindowState { found: false, open: false, dead: false, controls: Vec::new() }),
        },
        None => root,
    };
    let open = target.open(m)?;
    let dead = target.dead(m)?;
    let mut out = Vec::new();
    if let Some(list) = controls {
        for raw in list.split(',') {
            let name = raw.trim();
            if !name.is_empty() {
                out.push(inspect_control(m, target, name)?);
            }
        }
    }
    Ok(NativeWindowState { found: true, open, dead, controls: out })
}

#[cfg(test)]
mod tests;
