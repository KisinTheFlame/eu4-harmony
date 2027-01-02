//! Exercise the actual list update and detach paths with native entries in
//! a test image. Each entry has a window with a standard child list.
use super::*;
use crate::lists;
use eu4_harmony_core_native::{
    game_heap,
    objects::{
        gui::{grid, overlapping},
        list, GuiListBox, GuiListEntry,
    },
};
use std::cell::RefCell;

thread_local! {
    static ENTRIES: RefCell<Vec<Object>> = const { RefCell::new(Vec::new()) };
    static CLEARED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn allocate(_: usize) -> usize {
    ENTRIES.with_borrow_mut(|pool| {
        let object = Object::new(0x400);
        let entry = object.at();
        pool.push(object);
        entry
    })
}
fn write(at: usize, value: usize) {
    Memory { base: 0 }.write(at, &value.to_ne_bytes()).unwrap();
}
fn read(at: usize) -> usize {
    Memory { base: 0 }.ptr(at).unwrap()
}
fn window(entry: usize, manager: usize, offset: usize) {
    let root = entry + 0x100;
    write(entry + offset, root);
    write(root, manager);
    write(root + 8, root + 16);
    write(root + 16, read(manager + 8));
}
extern "C" fn fixed(entry: usize, manager: usize, _: usize) {
    window(entry, manager, GuiListEntry::WINDOW);
    write(entry + lists::ENTRY_INTERFACE, manager);
}
extern "C" fn smooth(entry: usize, manager: usize, _: usize) {
    window(entry, manager, lists::SMOOTH_WINDOW);
    write(entry, read(manager + 16));
}
extern "C" fn grid_entry(entry: usize, manager: usize, _: usize) {
    window(entry, manager, grid::ROOT);
    write(entry, read(manager + 24));
}
extern "C" fn destroy(interface: usize, _: usize) {
    CLEARED.with_borrow_mut(|log| log.push(read(interface + 8)));
}
extern "C" fn noop(_: usize) {}
extern "C" fn detach(at: usize) {
    write(at + GuiListBox::ROWS, 0);
}
extern "C" fn clear(at: usize) {
    CLEARED.with_borrow_mut(|log| log.push(at));
    detach(at);
}
extern "C" fn add(at: usize, entry: usize, _: usize) {
    let mut tail = at + GuiListBox::ROWS;
    while read(tail) != 0 {
        tail = read(tail) + list::NEXT;
    }
    write(tail, entry + 8);
    write(entry + 8, entry + lists::ENTRY_INTERFACE);
    write(entry + 8 + list::NEXT, 0);
}
extern "C" fn clear_grid(at: usize) {
    CLEARED.with_borrow_mut(|log| log.push(at));
    write(at + grid::END, read(at + grid::ENTRIES));
}
extern "C" fn add_grid(at: usize, entry: usize, _: usize) -> usize {
    let end = read(at + grid::END);
    write(end, entry);
    write(at + grid::END, end + 8);
    1
}
extern "C" fn contents(at: usize) -> usize {
    at + 8
}
extern "C" fn clear_box(at: usize) {
    CLEARED.with_borrow_mut(|log| log.push(at));
    write(at + overlapping::ENTRIES + 8, 0);
}
extern "C" fn add_box(at: usize, entry: usize, _: usize) {
    write(at + overlapping::ENTRIES + 8, entry);
    write(entry, entry);
}
extern "C" fn find_box(root: usize, name: *const std::ffi::c_char) -> usize {
    if unsafe { CStr::from_ptr(name) } == c"box_1" {
        read(root + 8)
    } else {
        0
    }
}
fn methods(image: &Image) -> Object {
    let m = image.memory();
    image
        .function(game_heap::NEW.rva(), allocate as *const ())
        .function(lists::DETACH.rva(), detach as *const ())
        .function(functions::LIST_ENTRY.rva(), fixed as *const ())
        .function(functions::LIST_CLEAR.rva(), clear as *const ())
        .function(functions::LIST_ADD.rva(), add as *const ())
        .function(lists::SMOOTH_NEW.rva(), smooth as *const ())
        .function(lists::SMOOTH_ADD.rva(), add as *const ())
        .function(lists::SMOOTH_CLEAR.rva(), clear as *const ())
        .function(grid::CREATE.rva(), grid_entry as *const ())
        .function(grid::ADD.rva(), add_grid as *const ())
        .function(grid::CLEAR.rva(), clear_grid as *const ())
        .u64(classes::LIST_BOX + GuiListBox::LAYOUT, noop as *const () as u64)
        .u64(classes::OVERLAPPING_BOX + overlapping::ADD, add_box as *const () as u64)
        .u64(classes::OVERLAPPING_BOX + overlapping::CLEAR, clear_box as *const () as u64)
        .u64(classes::OVERLAPPING_BOX + overlapping::FORMAT, noop as *const () as u64);
    Object::new(0x200)
        .u64(0, destroy as *const () as u64)
        .u64(8, m.at(classes::LIST_BOX) as u64)
        .u64(16, m.at(lists::SMOOTH_ROW) as u64)
        .u64(24, m.at(classes::GRID_ENTRY) as u64)
        .u64(GuiWindow::FIND_LIST_BOX, find as *const () as u64)
        .u64(GuiWindow::FIND_GRID, find as *const () as u64)
        .u64(GuiWindow::FIND_OVERLAPPING_BOX, find_box as *const () as u64)
        .u64(lists::FIND_SMOOTH, find as *const () as u64)
}

#[test]
fn row_identity_reuses_or_retires_children_before_any_enclosing_entry() {
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let methods = methods(&image);
    for class in [classes::LIST_BOX, classes::SMOOTH_LIST_BOX, classes::GRID_BOX, classes::OVERLAPPING_BOX] {
        let list = Object::new(0x400).u64(0, m.at(class) as u64);
        if class == classes::GRID_BOX {
            write(list.at() + grid::ENTRIES, list.at() + 0x300);
            write(list.at() + grid::END, list.at() + 0x300);
        }
        let list = if class == classes::OVERLAPPING_BOX {
            list.points_to(overlapping::ENTRIES, Object::new(0x60).u64(overlapping::CONTENTS, contents as *const () as u64))
        } else {
            list
        };
        let root = Object::new(32).u64(0, methods.at() as u64).u64(8, list.at() as u64);
        let mut host = host(&image, &root);
        image.u64(globals::MANAGER, methods.at() as u64);
        let w = WidgetPass::new(m, &|| true);
        let draw = |host: &mut HostReconciler<u8>, key, template: &[u8], slot| {
            let mut s = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
            let mut window = 0;
            let mut child = |row: &mut Scope<u8>, _: usize| {
                window = row.root;
                if class == classes::LIST_BOX {
                    let entry = row.list_entry()?;
                    assert_eq!(read(entry.addr() + GuiListEntry::WINDOW), window);
                } else {
                    assert!(row.list_entry().is_err());
                }
                assert!(row.at_window(GuiWindow::from_addr(window).unwrap()).list_entry().is_err());
                row.list(b"nested", b"child", [0], |_, _| Ok(()))
            };
            if class == classes::OVERLAPPING_BOX {
                s.overlapping("box_", 1, &[template], |_, t| RowSpec::new(key, t).slot(slot), |row, _| child(row, 0)).unwrap();
            } else {
                let spec = match class {
                    classes::LIST_BOX => ListSpec::list(b"fixed"),
                    classes::SMOOTH_LIST_BOX => ListSpec::smooth(b"smooth"),
                    _ => ListSpec::grid(b"grid"),
                };
                s.rows(spec, [RowSpec::new(key, template).slot(slot)], child).unwrap();
            }
            window
        };
        let mut window = draw(&mut host, 1, b"first", 0);
        if class == classes::OVERLAPPING_BOX {
            let mut scope = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
            scope
                .group(c"box_1", [RowSpec::new(1, b"first")], |row, _| {
                    assert_eq!(row.window().addr(), window);
                    Ok(())
                })
                .unwrap();
        }
        assert_ne!(window, 0);
        CLEARED.take();
        assert_eq!(draw(&mut host, 1, b"first", 0), window);
        assert!(CLEARED.take().is_empty());
        for (key, template, slot) in [(1, b"second", 0), (1, b"second", 1), (2, b"second", 1)] {
            let next = draw(&mut host, key, template, slot);
            assert_ne!(next, window);
            let owner = if class == classes::LIST_BOX { window } else { list.at() };
            assert_eq!(CLEARED.take(), [window + 16, owner]);
            window = next;
        }
        if class == classes::GRID_BOX {
            assert!(containers::detach(m, list.at()));
            assert!(!containers::detach(m, list.at()));
            assert_eq!(CLEARED.take(), [window + 16, list.at()]);
        } else if class == classes::OVERLAPPING_BOX {
            clear_box(list.at());
        } else {
            detach(list.at());
        }
        // Native teardown may already have destroyed the row and child.
        // Rebuild without calling CLEAR through that retired child.
        CLEARED.take();
        let old = window;
        window = draw(&mut host, 2, b"second", 1);
        assert_ne!(window, old);
        assert!(!CLEARED.take().contains(&(old + 16)));
        host.retire(m, true);
        assert_eq!(CLEARED.take(), [window + 16, list.at()]);
        ENTRIES.take();
    }
}

#[test]
fn fixed_rows_keep_windows_and_scroll_on_reorder_and_replace_only_changed_slots() {
    extern "C" fn reset_on_detach(list: usize) {
        detach(list);
        write(read(list + lists::SCROLLBAR) + lists::SLIDER + lists::VALUE, 0);
    }
    extern "C" fn set(at: usize, value: f32, _: usize, _: u8) {
        write(at + lists::VALUE, value.to_bits() as usize);
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let methods = methods(&image);
    let bar = Object::new(lists::SLIDER + lists::VALUE + 8).points_to(lists::SLIDER, Object::new(0x40).u64(0x38, set as *const () as u64));
    let list = Object::new(0x400).u64(0, m.at(classes::LIST_BOX) as u64).u64(lists::SCROLLBAR, bar.at() as u64);
    let root = Object::new(32).u64(0, methods.at() as u64).u64(8, list.at() as u64);
    let mut host = host(&image, &root);
    image.u64(globals::MANAGER, methods.at() as u64).function(lists::DETACH.rva(), reset_on_detach as *const ());
    let w = WidgetPass::new(m, &|| true);
    let mut draw = |keys: [usize; 2], slot| {
        let mut s = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        let mut windows = Vec::new();
        s.rows(ListSpec::list(b"list"), keys.map(|k| RowSpec::new(k, if k == 1 { b"one" } else { b"two" }).slot(if k == 1 { slot } else { 0 })), |row, _| {
            windows.push(row.root);
            Ok(())
        })?;
        Ok::<_, String>(windows)
    };
    let initial = draw([1, 2], 0).unwrap();
    bar.set(lists::SLIDER + lists::VALUE, &0.75f32.to_ne_bytes());
    assert!(draw([2, 2], 0).is_err());
    assert_eq!(draw([2, 1], 0).unwrap(), [initial[1], initial[0]]);
    assert_eq!(m.u32(bar.at() + lists::SLIDER + lists::VALUE), Ok(0.75f32.to_bits()));
    let changed = draw([2, 1], 1).unwrap();
    assert_eq!(changed[0], initial[1]);
    assert_ne!(changed[1], initial[0]);
    assert_eq!(CLEARED.take(), [initial[0]]);
    assert_eq!(m.u32(bar.at() + lists::SLIDER + lists::VALUE), Ok(0.75f32.to_bits()));
    host.retire(m, true);
    CLEARED.take();
    ENTRIES.take();
}

#[test]
fn standard_list_initializes_artwork_once_and_moves_only_on_transitions() {
    extern "C" fn placed(element: usize, out: &mut usize) {
        *out = read(element - GuiListBox::ELEMENT + 0x300);
    }
    extern "C" fn place(list: usize, pos: usize) {
        write(list + 0x300, pos);
        write(list + 0x308, read(list + 0x308) + 1);
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let methods = methods(&image);
    let list = Object::new(0x400)
        .u64(0, m.at(classes::LIST_BOX) as u64)
        .u64(GuiListBox::ELEMENT, m.at(GuiListBox::ELEMENT_CLASS) as u64)
        .i32(0x300, -4)
        .i32(0x304, 51);
    let root = Object::new(32).u64(0, methods.at() as u64).u64(8, list.at() as u64);
    let mut host = host(&image, &root);
    image
        .u64(globals::MANAGER, methods.at() as u64)
        .u64(GuiListBox::ELEMENT_CLASS + GuiElement::PLACED, placed as *const () as u64)
        .u64(classes::LIST_BOX + GuiListBox::SET_POSITION, place as *const () as u64);
    let w = WidgetPass::new(m, &|| true);
    let created = std::cell::Cell::new(0);
    let initializations = std::cell::Cell::new(0);
    for (keys, offset, moves, expected) in [([1, 2], 0, 0, 2), ([2, 1], -32, 1, 2), ([2, 3], -32, 1, 3), ([2, 3], 0, 2, 3)] {
        let mut view = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        view.list_tip(b"items", TipSpec::Empty, |_, _| {
            initializations.set(initializations.get() + 1);
            Ok(())
        })
        .unwrap();
        view.initialized_list(
            ListSpec::list(b"items").offset_y(offset),
            keys.map(|key| RowSpec::new(key, b"item")),
            |_, i, window| {
                created.set(created.get() + 1);
                write(window.addr() + 0x280, keys[i]);
                Ok(())
            },
            |row, i| {
                assert_eq!(read(row.window().addr() + 0x280), keys[i]);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(created.get(), expected);
        assert_eq!(initializations.get(), 1);
        assert_eq!(m.i32(list.at() + 0x300), Ok(-4));
        assert_eq!(m.i32(list.at() + 0x304), Ok(51 + offset));
        assert_eq!(read(list.at() + 0x308), moves);
    }
    host.discard();
    CLEARED.take();
    host.begin_pass(&w, IdlerId::from_addr(1)).unwrap().retire_list(b"items").unwrap();
    assert_eq!(CLEARED.take(), [list.at()]);
    host.retire(m, true);
    assert!(CLEARED.take().is_empty());
    ENTRIES.take();
}

#[test]
fn a_batched_grid_formats_its_last_cell_and_rebuilds_for_new_dimensions() {
    extern "C" fn insert(at: usize, entry: usize, layout: usize) -> usize {
        write(at + 0x280, read(at + 0x280) * 10 + 1 + layout);
        add_grid(at, entry, layout)
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let methods = methods(&image);
    let grid = Object::new(0x400).u64(0, m.at(classes::GRID_BOX) as u64);
    write(grid.at() + grid::ENTRIES, grid.at() + 0x300);
    write(grid.at() + grid::END, grid.at() + 0x300);
    let root = Object::new(32).u64(0, methods.at() as u64).u64(8, grid.at() as u64);
    let mut host = host(&image, &root);
    image.u64(globals::MANAGER, methods.at() as u64).function(grid::ADD.rva(), insert as *const ());
    let w = WidgetPass::new(m, &|| true);
    for (columns, log) in [(1, 112), (1, 112), (3, 112112)] {
        let mut view = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        view.rows(ListSpec::batched_grid(b"grid"), (0..3).map(|i| RowSpec::new(i, b"cell").slot(columns)), |_, _| Ok(())).unwrap();
        assert_eq!(read(grid.at() + 0x280), log);
    }
    host.retire(m, true);
    CLEARED.take();
    ENTRIES.take();
}

#[test]
fn auto_lists_keep_rows_across_cancellation_and_viewer_changes() {
    extern "C" fn reveal(at: usize) {
        write(at + 0x310, 1);
    }
    extern "C" fn conceal(at: usize) {
        write(at + 0x310, 2);
    }
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let methods = methods(&image);
    image
        .u64(GuiListBox::ELEMENT_CLASS + GuiElement::SHOW, reveal as *const () as u64)
        .u64(GuiListBox::ELEMENT_CLASS + GuiElement::HIDE, conceal as *const () as u64)
        .u64(classes::SMOOTH_LIST_BOX + 0xa0, reveal as *const () as u64)
        .u64(classes::SMOOTH_LIST_BOX + 0xa8, conceal as *const () as u64);
    for class in [classes::LIST_BOX, classes::SMOOTH_LIST_BOX] {
        let list = Object::new(0x400).u64(0, m.at(class) as u64).u64(GuiListBox::ELEMENT, m.at(GuiListBox::ELEMENT_CLASS) as u64);
        let element = list.at() + if class == classes::LIST_BOX { GuiListBox::ELEMENT } else { 0 };
        let root = Object::new(32).u64(0, methods.at() as u64).u64(8, list.at() as u64);
        let mut host = host(&image, &root);
        image.u64(globals::MANAGER, methods.at() as u64);
        let valid = std::cell::Cell::new(true);
        let current = || valid.get();
        let w = WidgetPass::new(m, &current);
        let mut original = 0;
        let mut pass = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        let result = pass.rows(ListSpec::auto(b"items").visible(true), [RowSpec::new(1, b"row")], |row, _| {
            original = row.root;
            row.window_tip(&GameText::from_bytes("tip").unwrap());
            valid.set(false);
            row.widgets().check()
        });
        assert!(result.is_err());
        assert_eq!(read(element + 0x310), 1);
        assert!(!host.pending_tips().is_empty());
        host.discard();
        assert!(host.pending_tips().is_empty());
        valid.set(true);
        CLEARED.take();

        let (owner, mut context) = host.owner().unwrap();
        context.session = context.session.next();
        context.viewer = Viewer::Player(Tag(2));
        context.viewer_serial = context.viewer_serial.next();
        host.attach(m, owner, context);
        let mut pass = host.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        pass.list_visible(ListSpec::auto(b"items"), false).unwrap();
        assert_eq!(read(element + 0x310), 2);
        pass.rows(ListSpec::auto(b"items"), [RowSpec::new(1, b"row")], |row, _| {
            assert_eq!(row.root, original);
            Ok(())
        })
        .unwrap();
        assert!(CLEARED.take().is_empty());
        host.retire(m, true);
        assert_eq!(CLEARED.take(), [list.at()]);
        ENTRIES.take();
    }
}
