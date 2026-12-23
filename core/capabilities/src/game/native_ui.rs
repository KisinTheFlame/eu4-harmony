//! Read-only native EU4 GUI window and control inspection for developer builds
//! (`dev` feature). Walks the in-game idler's window list (`map_manager + 0x90`)
//! and reads `GuiWindow::OPEN`, `GuiElement::VISIBLE`, `GuiButton::STATE`, and
//! `GuiEditBox::FOCUSED` directly without modifying UI state.
use super::{fail, Caller, GResult, Status};
use eu4_harmony_core_native::objects::{campaign, Application};
use eu4_harmony_core_native::{
    layout::NativeObject,
    memory::Memory,
    objects::{
        gui::{classes, functions},
        GuiButton, GuiEditBox, GuiElement, GuiWindow, InGameIdler, NativeString, SubwindowEntry,
    },
    points::Point,
};
use eu4_harmony_remote::native_ui::{args, NativeControlState, NativeWindowState};
use std::ffi::CString;

/// Bound on the idler window list walk to guard against corrupted links.
const MAX_WINDOWS: usize = 4096;

/// Bound on a window's subwindow vector walk.
const MAX_SUBWINDOWS: usize = 1024;

/// The group's dependency points: all offsets come from `objects::gui` and
/// `objects::InGameIdler`.
pub fn points() -> Vec<Point> {
    Vec::new()
}

crate::catalogue::bind! {
    eu4_harmony_remote::native_ui: NativeUiRequest => NativeUiAnswer;
    Window => caller window;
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

/// Inspects a live native window (or subwindow) and optional named child controls.
pub fn window(_: Caller, args: args::Window) -> GResult<NativeWindowState> {
    if !eu4_harmony_core_base::is_main_thread() {
        return fail(Status::WrongContext, "native windows require the main thread");
    }
    if eu4_harmony_core_session::sessions::loading() {
        return fail(Status::NotReady, "loading a save");
    }
    let Some(h) = crate::hooks() else { return fail(Status::Unavailable, "presentation unavailable") };
    let mut result = None;
    let mut input = Some(args);
    (h.main_presentation)(&mut || result = Some(inspect(input.take().unwrap())));
    result.unwrap()
}

fn inspect(args::Window { window, subwindow, controls }: args::Window) -> GResult<NativeWindowState> {
    let Some(m) = eu4_harmony_core_native::memory() else { return fail(Status::Unavailable, "game unavailable") };
    let Some(app) = Application::current(m)? else { return fail(Status::NotInGame, "no application") };
    let Some(idler) = InGameIdler::from_addr(app.current_idler(m)?) else { return fail(Status::NotInGame, "no active idler") };
    if !idler.is_class(m, campaign::classes::MAP_MANAGER)? {
        return fail(Status::NotInGame, "no map manager");
    }
    let Some(root) = find_root_window(m, idler, &window)? else {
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
