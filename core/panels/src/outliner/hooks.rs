//! Native outliner entry points, including the shared button signal hooks.
use super::*;
use eu4_harmony_core_native::{hooked_memory, mid_hook, objects::campaign::globals::WORLD, replace_hook};

replace_hook! {
    EMPTY(ctx) => {
        if retire(&hooked_memory(), ctx.rcx).unwrap_or(false) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

replace_hook! {
    REFRESH(ctx) => {
        let m = hooked_memory();
        if !ordered() {
            if let Ok(list) = m.ptr(ctx.rcx + LIST) {
                let _ = retire(&m, list);
            }
            return Replace::Original;
        }
        let owner = ctx.rcx;
        with_interface_session(
            |p| {
                if let Err(e) = project(&m, owner, p) {
                    log_once!("drawing: outliner projection failed: {e}");
                }
            },
            || (),
        );
        Replace::Return
    }
}
replace_hook! {
    RELINK(ctx) => {
        if ordered() {
            RELINK_PENDING.set(true);
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

mid_hook! {
    REMOVE_MP(ctx) -> Native = 0x1290476, Remove = 0x129047f => {
        if ordered() {
            return Exit::Remove;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    OMIT_MP(ctx) -> Native = 0x12904fe, Skip = 0x12905b8 => {
        if ordered() {
            return Exit::Skip;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    CHECKBOX(ctx) -> Native = 0x128be3f, Local = 0x128be46 => {
        let idler = gui_idler_addr();
        if ordered() && idler != 0 {
            ctx.rdx = idler;
            return Exit::Local;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}
mid_hook! {
    HEADER(ctx) -> Native = 0x12ad96a, Local = 0x12ad971 => {
        let idler = gui_idler_addr();
        if ordered() && idler != 0 {
            ctx.rdx = idler;
            return Exit::Local;
        }
        ctx.rax = unsafe { *((hooked_memory().base + WORLD) as *const usize) };
        Exit::Native
    }
}

replace_hook! {
    LEFT(ctx) => {
        let m = hooked_memory();
        if let Ok(button) = m.ptr(ctx.rdx) {
            if crate::actions::panel_signal(crate::DisplayedObjectId::from_addr(button)) {
                return Replace::Return;
            }
            if HELD.get().is_some() {
                input::release(&m, button, false);
            }
        }
        Replace::Original
    }
}
replace_hook! {
    RIGHT(ctx) => {
        if HELD.get().is_some() {
            input::release(&hooked_memory(), ctx.rdx, true);
        }
        Replace::Original
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x152df2c, "48 8b 01 ba 01 00 00 00 ff 10", "Destroy the detached list entry"),
        Point::keep(0x1290bab, "48 8b 43 38 48 8d 4b 38 48 8d 54 24 58 ff 50 28", "Measure an outliner entry").uses(&[ENTRY_INTERFACE, ENTRY_SIZE]),
        Point::keep(0x15319a7, "4c 8b 37", "Read the row interface from the list node"),
        Point::keep(0x15319c5, "49 8b 06 49 8b ce ff 50 60 48 8b 7f 10", "Hide a row and advance to the next node").uses(&[HIDE_ENTRY, list::NEXT]),
        Point::keep(CONTENT_SIZE, "40 55 57 41 56 48 83 ec 20 33 ff 4c 8b f2 48 8b e9", "Measure list contents"),
        Point::keep(RESIZE, "48 89 5c 24 18 48 89 54 24 10 57 48 83 ec 30", "Resize the list and update its scroll range"),
        Point::keep(MOVE_FOOTER, "48 89 54 24 10 53 48 83 ec 20 8b 44 24 38 48 8b d9", "Position the outliner footer"),
        Point::keep(0x1290c48, "48 8b 9e a8 04 00 00 48 83 c1 08 48 8b 01 ff 90 98 00 00 00", "Read the footer and list position").uses(&[
            FOOTER,
            GuiListBox::ELEMENT,
            LIST_POSITION,
        ]),
        Point::keep(0x1290c95, "8b 46 08 83 c0 fa 03 d0", "Inset the footer by six at maximum height").uses(&[MAX_HEIGHT]),
        Point::keep(0x1290ca9, "48 8b 8e a8 04 00 00 48 8b 01 ff 90 08 01 00 00", "Refresh the repositioned footer").uses(&[FOOTER, REFRESH_FOOTER]),
        Point::method(eu4_harmony_core_native::objects::gui::classes::LIST_BOX, 0x48, DETACH.rva(), "Detach outliner entries without destroying them"),
        Point::replace_hook(0x128cd30, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57", "Project the published outliner", &REFRESH),
        Point::replace_hook(0x1290aa0, "48 89 5c 24 20 55 56 57 41 56 41 57 48 83 ec 20", "Keep native buckets out of the projected list", &RELINK),
        Point::replace_hook(DETACH, "48 89 74 24 10 57 48 83 ec 20 48 8b f9 33 f6", "Release owned entries before the native list detaches", &EMPTY),
        Point::mid_hook(0x129046f, "48 8b 05 02 fa 0a 01", "Omit existing multiplayer configuration rows", &REMOVE_MP),
        Point::keep(0x1290476, "83 b8 60 0a 00 00 01", "Native multiplayer configuration test"),
        Point::keep(0x129047f, "48 8b 06 48 8b ce", "Remove the multiplayer entry"),
        Point::mid_hook(0x12904f7, "48 8b 05 7a f9 0a 01", "Skip the multiplayer category in single player", &OMIT_MP),
        Point::keep(0x12904fe, "83 b8 60 0a 00 00 01", "Native multiplayer category test"),
        Point::keep(0x12905b8, "ff c3 83 fb 1a", "Advance the configuration iterator"),
        Point::mid_hook(0x128be38, "48 8b 05 39 40 0b 01", "Use the GUI manager to create a checkbox", &CHECKBOX),
        Point::keep(0x128be3f, "48 8b 90 00 1e 00 00", "Native checkbox owner"),
        Point::keep(0x128be46, "4c 8d 45 17", "Checkbox template"),
        Point::mid_hook(0x12ad963, "48 8b 05 0e 25 09 01", "Use the GUI manager to create a header", &HEADER),
        Point::keep(0x12ad96a, "48 8b 90 00 1e 00 00", "Native header owner"),
        Point::keep(0x12ad971, "4c 8d 44 24 20", "Header template"),
        Point::keep(0x12ad976, "48 8b 52 58", "Outliner GUI manager").uses(&[MANAGER]),
        Point::replace_hook(0x1593260, "48 89 5c 24 08 57 48 83 ec 60 48 8b da 48 8b f9 48 8b 49 20", "Dispatch a projected row click", &LEFT),
        Point::replace_hook(0x15935b0, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 48 8b fa", "Dispatch a projected row right click", &RIGHT),
        Point::keep(0x1592db3, "80 bf 61 01 00 00 00", "Button accepts right clicks").uses(&[RIGHT_CLICK]),
        Point::keep(0x1592eac, "e8 ff 06 00 00", "Dispatch the released right button"),
        Point::keep(0x159327f, "48 8b 13", "Read the button from the click record"),
        Point::keep(0x1592f9e, "e8 bd 02 00 00", "Dispatch a button shortcut"),
        Point::keep(0x1593e1c, "e8 3f f4 ff ff", "Dispatch the released left button"),
        Point::keep(0x814af0, "e8 3b 82 a7 00", "Regular outliner refresh"),
        Point::keep(0x1290a4e, "e9 dd c2 ff ff", "Outliner refresh on open"),
        Point::keep(0x1298b80, "48 89 54 24 10 55 57 41 56 41 57 48 83 ec 28", "Append a native category and header"),
        Point::keep(0x1298fc0, "48 89 5c 24 08 48 89 74 24 18 57 48 83 ec 20", "Native bucket sort"),
        Point::keep(
            0x1437940,
            "40 53 48 83 ec 20 48 8b 99 48 06 00 00 80 bb d7 11 00 00 00 0f 94 c1 88 8b d7 11 00 00 48 8b 05 84 44 ff 00 88 88 88 02 00 00",
            "Local outliner toggle and settings",
        )
        .uses(&[0x11d7, 0x288]),
        Point::keep(0x1437976, "48 8b 83 18 14 00 00", "GUI outliner").uses(&[OUTLINER]),
        Point::keep(0x128cd8c, "44 38 a0 f5 00 00 00", "Outliner visibility").uses(&[GuiWindow::OPEN]),
        Point::keep(0x128cd7f, "48 8b 89 b0 04 00 00", "Outliner list").uses(&[LIST]),
        Point::keep(0x1290af4, "48 8d 0c 80 48 8d 1c cd 00 00 00 00", "Outliner category stride"),
        Point::keep(0x128c19a, "c6 44 d0 39 01", "Requested category visibility").uses(&[0x39]),
        Point::keep(0x1290b00, "44 38 7c 33 38", "Category enabled").uses(&[0x38]),
        Point::keep(0x1290b0b, "0f b6 44 33 18", "Category identity").uses(&[0x18]),
        Point::keep(0x1290c04, "41 83 fe 1a", "Number of categories").uses(&[0x1a]),
        Point::keep(0x1290543, "48 8b 80 00 02 00 00", "Local outliner checkboxes").uses(&[0x200]),
        Point::keep(0x1290550, "38 18 74 0c 48 8b 48 10 48 8b c1", "Find a configured category"),
        Point::keep(0x1290577, "41 b1 01", "Enabled category checkbox"),
        Point::keep(0x153185c, "48 8b 89 e8 01 00 00", "Scrollbar of a list").uses(&[SCROLLBAR]),
        Point::keep(0x15318ae, "48 81 c1 c8 00 00 00 48 8b 01 ff 50 30", "Scrollbar range interface").uses(&[SLIDER]),
        Point::keep(0x15554a0, "f3 0f 10 81 24 04 00 00 c3", "Read scrollbar value").uses(&[VALUE]),
        Point::keep(
            0x15554ba,
            "f3 0f 5c 89 24 04 00 00 48 8d 99 38 ff ff ff 48 8b f9 45 0f b6 c1 48 8b cb e8 b8 00 00 00",
            "Set scrollbar value with optional notification",
        )
        .uses(&[VALUE]),
        Point::keep(0x152df00, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8b 09", "Delete entries owned by the list"),
    ]
}
