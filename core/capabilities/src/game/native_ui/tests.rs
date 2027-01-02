use super::*;
use eu4_harmony_core_native::{
    objects::{
        application,
        gui::{globals, grid, overlapping},
        GuiEditor, GuiListBox, GuiListEntry, GuiManager, GuiScene, GuiTextBox, GuiTextRenderer, TextTexture,
    },
    test_image::{Image, Object},
};
use eu4_harmony_remote::native_ui::{GuiPoint, ScreenRect};

#[test]
fn game_text_keeps_byte_identity() {
    assert_eq!(encode_game_text(b"\xa7YWar Taxes\xa7!\n50\xa3mil\xa3 (12.5\xa4)"), "§YWar Taxes§!\n50£mil£ (12.5¤)");
    assert_eq!(encode_game_text("法兰西".as_bytes()), "法兰西");
    assert_eq!(encode_game_text("§£¤".as_bytes()), r"\xC2\xA7\xC2\xA3\xC2\xA4");
    assert_eq!(encode_game_text(b"\0\r\t\n\\\x1f\x7f\xff"), "\\x00\\r\t\n\\\\\\x1F\\x7F\\xFF");
    assert_ne!(encode_game_text(br"\xC2\xA7"), encode_game_text("§".as_bytes()));
    // Exhaust every one- and two-byte input, including malformed UTF-8.
    let mut seen = std::collections::HashSet::from([String::new()]);
    for a in 0..=255 {
        assert!(seen.insert(encode_game_text(&[a])));
        for b in 0..=255 {
            assert!(seen.insert(encode_game_text(&[a, b])));
        }
    }
}

extern "C" fn name(elem: usize) -> usize {
    elem + 0x20
}
extern "C" fn find(_: usize, key: usize) -> usize {
    Memory { base: 0 }.ptr(key + 0x20).unwrap()
}
extern "C" fn contents(signal: usize) -> usize {
    signal + 8
}

fn image() -> Image {
    let image = Image::new();
    let m = image.memory();
    image
        .function(functions::WINDOW_NAME.rva(), name as *const ())
        .function(functions::ELEMENT_NAME.rva(), name as *const ())
        .function(functions::TRIE_FIND.rva(), find as *const ())
        .u64(classes::WINDOW_GUI + GuiElement::NAME, m.at(functions::WINDOW_NAME) as u64)
        .u64(classes::DERIVED_WINDOW_GUI + GuiElement::NAME, m.at(functions::WINDOW_NAME) as u64);
    for class in [
        classes::TEXT_BOX,
        classes::BUTTON,
        classes::BACKGROUND,
        classes::ICON,
        classes::BASE_ICON,
        classes::EDIT_BOX,
        classes::TOGGLE,
        classes::SCROLLBAR,
    ] {
        image.u64(class + GuiElement::NAME, m.at(functions::ELEMENT_NAME) as u64);
    }
    image
}

fn window_object(m: &Memory, title: &str) -> Object {
    Object::new(0xa60)
        .u64(0, m.at(classes::WINDOW) as u64)
        .u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64)
        .string(GuiWindow::GUI + 0x20, title)
        .u8(GuiWindow::OPEN, 1)
}

#[test]
fn checkbox_trie_tracks_frame_visibility_and_eligibility() {
    use eu4_harmony_core_native::objects::gui::checkbox;
    let image = image();
    let m = image.memory();
    let toggle = Object::new(0x238)
        .u64(0, m.at(classes::TOGGLE) as u64)
        .string(0x20, "choice")
        .u8(GuiElement::VISIBLE, 1)
        .u8(checkbox::ENABLED, 1)
        .i32(checkbox::FRAME, 2);
    let key = Object::new(0x30).string(0, "choice").u64(0x20, toggle.at() as u64);
    let win = window_object(m, "panel").u64(GuiWindow::TOGGLE_INDEX, m.at(classes::WINDOW_TRIE) as u64).points_to(GuiWindow::TOGGLE_NAMES, key);
    let idler = Object::new(0x500).u64(0, m.at(campaign::classes::MAP_MANAGER) as u64).list(InGameIdler::WINDOWS, vec![(win, false)]);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, idler);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, 0);
    let read = || inspect_tree(m, tree_args()).unwrap().windows.remove(0).controls;
    assert_eq!(controls::enabled_clickable(m, toggle.at()).unwrap(), Some("checkbox"));
    let control = read().remove(0);
    assert_eq!(
        (control.kind.as_str(), control.name.as_str(), control.frame, control.disabled, control.visible),
        ("checkbox", "choice", Some(2), Some(false), true)
    );
    toggle.set(checkbox::HIDDEN, &[1]);
    assert_eq!(controls::enabled_clickable(m, toggle.at()).unwrap(), None);
    toggle.set(checkbox::ENABLED, &[0]);
    assert!(!read()[0].visible);
    assert_eq!(read()[0].disabled, Some(true));
    toggle.set(checkbox::HIDDEN, &[0]);
    assert_eq!(controls::enabled_clickable(m, toggle.at()).unwrap(), None);
    toggle.set(GuiElement::VISIBLE, &[0]);
    assert!(!read()[0].visible);
    toggle.set(GuiElement::DEAD, &[1]);
    assert!(read().is_empty());
}

fn scene() -> Object {
    Object::new(0x500)
        .i32(GuiScene::SIZE, 500)
        .i32(GuiScene::SIZE + 4, 400)
        .u32(GuiScene::CURSOR_SCALE_X, 0.5f32.to_bits())
        .u32(GuiScene::CURSOR_SCALE_Y, 0.5f32.to_bits())
        .u32(GuiScene::CLIP_SCALE_X, 2f32.to_bits())
        .u32(GuiScene::CLIP_SCALE_Y, 2f32.to_bits())
}

fn tree_args() -> args::Tree {
    args::Tree { window: None, open_only: None }
}

#[test]
fn icon_frames_survive_clipping_and_missing_cached_dimensions() {
    let image = image();
    let m = image.memory();
    let mgr = Object::new(0x220).points_to(GuiManager::SCENE, scene());
    let screen = controls::Screen::read(m, GuiManager::from_addr(mgr.at())).unwrap();
    let resource = Object::new(0x328).u64(0, m.at(classes::SHIELD_TYPE) as u64).u32(0x90, 121).i32(0x31c, 10).i32(0x320, 12);
    let node = Object::new(0x1c0)
        .u64(0, m.at(classes::SHIELD_NODE) as u64)
        .i32(0x64, 2)
        .u32(0x144, 1f32.to_bits())
        .u64(0x1b8, resource.at() as u64)
        .u32(0xe0, (-30f32).to_bits())
        .u32(0x150, 4)
        .i32(0x17c, 6)
        .i32(0x180, 9);
    let icon = Object::new(0x1e8)
        .u64(0, m.at(classes::BASE_ICON) as u64)
        .string(0x20, "flag")
        .u8(GuiElement::VISIBLE, 1)
        .i32(GuiButton::INDEX, 7)
        .u64(0x168, node.at() as u64)
        .i32(0x198, 14);
    let read = || controls::snapshot(m, screen, icon.at()).unwrap().unwrap();
    let flag = read();
    assert_eq!((flag.name.as_str(), flag.index, flag.frame, flag.position.x), ("flag", Some(7), Some(2), 14));
    assert_eq!(flag.screen_rect, Some(ScreenRect { x: 4, y: 36, w: 20, h: 24 }));
    use eu4_harmony_core_native::objects::gui::checkbox;
    let toggle = Object::new(0x238)
        .u64(0, m.at(classes::TOGGLE) as u64)
        .string(0x20, "core_button")
        .u8(GuiElement::VISIBLE, 1)
        .u8(checkbox::ENABLED, 1)
        .i32(checkbox::FRAME, 1)
        .u64(checkbox::SPRITE, node.at() as u64);
    let tab = controls::snapshot(m, screen, toggle.at()).unwrap().unwrap();
    assert_eq!(tab.frame, Some(1));
    assert_eq!(tab.screen_rect, flag.screen_rect);
    resource.set(0x31c, &0i32.to_le_bytes());
    assert_eq!(read().screen_rect, Some(ScreenRect { x: 4, y: 42, w: 12, h: 18 }));
    node.set(GuiTextRenderer::CLIP_ENABLED, &[1]);
    assert_eq!(read().screen_rect, None);
    assert_eq!(read().frame, Some(2));

    let bar = Object::new(0x1b8)
        .u64(0, m.at(classes::PROGRESS_BAR_NODE) as u64)
        .u32(0x1a8, 75)
        .points_to(0x1b0, Object::new(0x118).i32(0x10c, 20).i32(0x110, 5))
        .u32(0xe0, (-10f32).to_bits());
    icon.set(0x168, &bar.at().to_le_bytes());
    assert_eq!(read().frame, Some(75));
    assert_eq!(read().screen_rect, Some(ScreenRect { x: 0, y: 10, w: 40, h: 10 }));
    icon.set(GuiElement::ICON_HIDDEN, &[1]);
    let hidden = read();
    assert!(!hidden.visible);
    assert_eq!(hidden.screen_rect, None);
    icon.set(GuiElement::DEAD, &[1]);
    assert!(controls::snapshot(m, screen, icon.at()).unwrap().is_none());
}

#[test]
fn open_roots_require_scene_attachment_or_idler_ownership() {
    let image = image();
    let m = image.memory();
    let scene = scene();
    let first = scene.at() + GuiScene::ROOT;
    let live = window_object(m, "live").u64(GuiWindow::NODE, first as u64);
    let detached = window_object(m, "retired").points_to(GuiWindow::NODE, Object::new(0x120));
    let template = window_object(m, "template");
    let panel = window_object(m, "panel");
    let mgr = Object::new(0x220)
        .points_to(GuiManager::SCENE, scene)
        .vector(GuiManager::REGISTERED_WIDGETS, &[&live, &detached, &template, &panel].map(|w| (w.at() + GuiWindow::GUI) as u64));
    let owner = Object::new(0x400).u64(0, m.at(campaign::classes::MAP_MANAGER) as u64).list(InGameIdler::WINDOWS, vec![(panel, false)]);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, owner);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, mgr.at() as u64);
    let tree = inspect_tree(m, tree_args()).unwrap();
    assert_eq!(tree.windows.iter().map(|w| w.path.as_str()).collect::<Vec<_>>(), ["live", "panel"]);
    assert_eq!(inspect_tree(m, args::Tree { open_only: Some(false), ..tree_args() }).unwrap().windows.len(), 4);
    assert_eq!(inspect_tree(m, args::Tree { window: Some("retired".into()), ..tree_args() }).unwrap().windows[0].name, "retired");
}

#[test]
fn live_tree_and_tooltip_share_the_displayed_controls() {
    let image = image();
    let m = image.memory();
    let renderer = Object::new(0x290)
        .u64(0, m.at(classes::TEXT_RENDERER) as u64)
        .u8(GuiTextRenderer::TRUNCATED, 1)
        .u32(GuiTextRenderer::ORIENTATION, 6)
        .i32(GuiTextRenderer::PARENT_SIZE, 100)
        .i32(GuiTextRenderer::PARENT_SIZE + 4, 80)
        .i32(GuiTextRenderer::POS, -10)
        .i32(GuiTextRenderer::POS + 4, 2)
        .i32(GuiTextRenderer::WIDTH, 30)
        .i32(GuiTextRenderer::HEIGHT, 14)
        .u32(GuiTextRenderer::WORLD_TX, 5.5f32.to_bits())
        .u32(GuiTextRenderer::WORLD_TY, (-3.5f32).to_bits())
        .u8(GuiTextRenderer::CLIP_ENABLED, 1);
    renderer.set(GuiTextRenderer::CLIP_RECT, &[100, 0, 60, 0, 200, 0, 110, 0]);
    let text = Object::new(0x220)
        .u64(0, m.at(classes::TEXT_BOX) as u64)
        .string(0x20, "title")
        .u8(GuiElement::VISIBLE, 1)
        .string(GuiTextBox::TEXT, "法兰西")
        .points_to(GuiTextBox::RENDERER, renderer);
    let caption = Object::new(0x260).u64(0, m.at(TextTexture::CLASS) as u64).string(TextTexture::LABEL, "War Taxes");
    let sprite = Object::new(0x160).u64(0, m.at(classes::IMAGE_TYPE) as u64).i32(0xa8, 80).i32(0xac, 10).u32(0x90, 4);
    let node = Object::new(0x1c0)
        .u64(0, m.at(classes::IMAGE) as u64)
        .points_to(0x1b8, sprite)
        .u32(0x144, 1.5f32.to_bits())
        .u32(0xdc, 10f32.to_bits())
        .u32(0xe0, (-55f32).to_bits());
    let node_at = node.at() as u64;
    let button = Object::new(0x298)
        .u64(0, m.at(classes::BUTTON) as u64)
        .string(0x20, "tax")
        .u8(GuiElement::VISIBLE, 1)
        .i32(GuiButton::STATE, GuiButton::STATE_DISABLED)
        .i32(GuiButton::FRAME, 3)
        .i32(GuiButton::INDEX, 12)
        .i32(0x178, 9)
        .i32(0x17c, 4)
        .points_to(0x188, caption)
        .points_to(0x290, node);
    let bg = Object::new(0x1f8)
        .u64(0, m.at(classes::BACKGROUND) as u64)
        .string(0x20, "backdrop")
        .u8(GuiElement::VISIBLE, 1)
        .i32(GuiButton::INDEX, 5)
        .i32(0x178, 3)
        .i32(0x17c, 6)
        .i32(GuiButton::BACKGROUND_FRAME, 2)
        .u8(GuiButton::BACKGROUND_TRANSPARENT, 1)
        .u64(0x168, node_at);
    let sub = window_object(m, "section").vector(0x5e8, &[button.at() as u64]).u64(GuiWindow::BACKGROUND, bg.at() as u64);
    let entry = Object::new(SubwindowEntry::SIZE).string(0, "top").u64(SubwindowEntry::WINDOW, sub.at() as u64);
    let root = window_object(m, "panel")
        .points_to(GuiWindow::NODE, Object::new(0x120).u64(GuiScene::PARENT, 1))
        .i32(GuiWindow::SLIDE_STATE, 1)
        .i32(GuiWindow::POSITION, -2)
        .u64(GuiWindow::SUBWINDOWS, entry.at() as u64)
        .u64(GuiWindow::SUBWINDOWS_END, (entry.at() + SubwindowEntry::SIZE) as u64)
        .vector(0x618, &[text.at() as u64, text.at() as u64]);
    let mgr = Object::new(0x220)
        .points_to(GuiManager::SCENE, scene())
        .vector(GuiManager::REGISTERED_WIDGETS, &[(sub.at() + GuiWindow::GUI) as u64, (root.at() + GuiWindow::GUI) as u64]);
    let holder = Object::new(0xd0).u64(0, m.at(classes::TOOLTIP_HOLDER) as u64).u8(GuiElement::VISIBLE, 1);
    let owner = Object::new(0xb0)
        .u64(0, m.at(classes::TOOLTIP_OWNER) as u64)
        .u64(TooltipOwner::HOLDER, holder.at() as u64)
        .u64(TooltipOwner::HIT_ELEMENT, button.at() as u64)
        .string(TooltipOwner::CACHED_TEXT, "xYTax\nMore")
        .string(TooltipOwner::MAIN_TEXT, "Tax")
        .string(TooltipOwner::DELAYED_TEXT, "More");
    owner.set(TooltipOwner::CACHED_TEXT, &[0xa7]);
    let idler = Object::new(0x400).u64(0, m.at(campaign::classes::MAP_MANAGER) as u64).u64(InGameIdler::TOOLTIPS, owner.at() as u64);
    let app = Object::new(0x50).u64(Application::CURRENT_IDLER, idler.at() as u64);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, mgr.at() as u64);

    let tree = inspect_tree(m, tree_args()).unwrap();
    assert!(tree.settled);
    assert_eq!(tree.client_size, Some(GuiPoint { x: 1000, y: 800 }));
    let [panel, section] = tree.windows.as_slice() else { panic!("{tree:?}") };
    assert_eq!((&*panel.path, &*panel.relation, panel.slide_state, panel.position.x), ("panel", "root", 1, -2));
    assert_eq!((&*section.path, &*section.name, &*section.relation), ("panel/top", "section", "subwindow"));
    let [label] = panel.controls.as_slice() else { panic!("{panel:?}") };
    assert_eq!((&*label.name, &*label.kind, label.text.as_deref(), label.truncated), ("title", "text_box", Some("法兰西"), Some(true)));
    assert_eq!(label.position, GuiPoint { x: 40, y: 42 });
    assert_eq!(label.screen_rect, Some(ScreenRect { x: 100, y: 90, w: 50, h: 20 }));
    let [tax, backdrop] = section.controls.as_slice() else { panic!("{section:?}") };
    assert_eq!((&*tax.name, &*tax.kind, tax.visible, tax.disabled, tax.frame, tax.index), ("tax", "button", true, Some(true), Some(3), Some(12)));
    assert_eq!(tax.text.as_deref(), Some("War Taxes"));
    assert_eq!(tax.position, GuiPoint { x: 9, y: 4 });
    assert_eq!(tax.screen_rect, Some(ScreenRect { x: 20, y: 80, w: 60, h: 30 }));
    assert_eq!((&*backdrop.name, &*backdrop.kind, backdrop.disabled, backdrop.frame, backdrop.index), ("backdrop", "button", Some(true), Some(2), Some(5)));
    assert_eq!((backdrop.text.as_deref(), backdrop.position), (None, GuiPoint { x: 3, y: 6 }));
    assert_eq!(backdrop.screen_rect, Some(ScreenRect { x: 20, y: 80, w: 60, h: 30 }));
    assert_eq!(
        inspect_tooltip(m).unwrap(),
        NativeTooltipSnapshot {
            settled: true,
            visible: true,
            hit_element: Some("tax".into()),
            displayed: "§YTax\nMore".into(),
            main: "Tax".into(),
            delayed: "More".into(),
        }
    );
    holder.set(GuiElement::DEAD, &[1]);
    assert!(!inspect_tooltip(m).unwrap().visible);
    idler.set(InGameIdler::TOOLTIPS, &0usize.to_le_bytes());
    assert!(inspect_tooltip(m).unwrap().displayed.is_empty());
    let filtered = inspect_tree(m, args::Tree { window: Some("section".into()), open_only: None }).unwrap();
    assert_eq!(filtered.windows[0].path, "section");
    sub.set(GuiWindow::OPEN, &[0]);
    assert_eq!(inspect_tree(m, tree_args()).unwrap().windows.len(), 1);
    assert_eq!(inspect_tree(m, args::Tree { open_only: Some(false), ..tree_args() }).unwrap().windows.len(), 2);
}

#[test]
fn idler_only_tree_visits_live_rows_in_container_order() {
    let image = image();
    let m = image.memory();
    let list = Object::new(0x110)
        .u64(0, m.at(classes::LIST_BOX) as u64)
        .u8(GuiListBox::ELEMENT + GuiElement::VISIBLE, 1)
        .list(GuiListBox::ROWS, vec![(Object::new(8), true), (Object::new(0x10).points_to(GuiListEntry::ENTRY_WINDOW, window_object(m, "item")), false)]);
    let smooth = Object::new(0x110)
        .u64(0, m.at(classes::SMOOTH_LIST_BOX) as u64)
        .u8(GuiListBox::ELEMENT + GuiElement::VISIBLE, 1)
        .list(GuiListBox::ROWS, vec![(Object::new(0x30).points_to(0x28, window_object(m, "item")), false)]);
    let grid_entry = Object::new(0x18).points_to(grid::ROOT, window_object(m, "item"));
    let grid = Object::new(0x1a8).u64(0, m.at(classes::GRID_BOX) as u64).u8(GuiElement::VISIBLE, 1).vector(grid::ENTRIES, &[grid_entry.at() as u64]);
    let methods = Object::new(0x60).u64(overlapping::CONTENTS, contents as *const () as u64);
    let item = Object::new(0x48).points_to(0x10, window_object(m, "item"));
    let overlap = Object::new(0x120)
        .u64(0, m.at(classes::OVERLAPPING_BOX) as u64)
        .u8(GuiElement::VISIBLE, 1)
        .points_to(overlapping::ENTRIES, methods)
        .points_to(overlapping::ENTRIES + 8, Object::new(0x18).points_to(0, item));
    image.u64(classes::OVERLAPPING_BOX + GuiElement::NAME, 0);
    let names = Object::new(0x20).string(0, "flags");
    let edit = Object::new(0x300)
        .u64(0, m.at(classes::EDIT_BOX) as u64)
        .string(0x20, "search")
        .u8(GuiEditBox::FOCUSED, 1)
        .string(GuiEditBox::EDITOR + GuiEditor::TEXT, "FRA")
        .i32(0x250, 27);
    let mut root = window_object(m, "panel").vector(0x738, &[overlap.at() as u64]).u64(0x750, names.at() as u64).u64(0x758, (names.at() + 0x20) as u64);
    for (head, trie, key, object) in
        [(0x9a0, 0x7d8, "search", edit), (0x9d0, 0x858, "list", list), (0x9e8, 0x898, "grid", grid), (0xa00, 0x8d8, "smooth", smooth)]
    {
        root = root.u64(trie, m.at(classes::WINDOW_TRIE) as u64).points_to(head, Object::new(0x30).string(0, key).points_to(0x20, object));
    }
    let idler = Object::new(0x400).u64(0, m.at(campaign::classes::MAP_MANAGER) as u64).list(InGameIdler::WINDOWS, vec![(root, false)]);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, idler);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, 0);
    let tree = inspect_tree(m, tree_args()).unwrap();
    assert_eq!(
        tree.windows.iter().map(|w| (w.path.as_str(), w.relation.as_str())).collect::<Vec<_>>(),
        [
            ("panel", "root"),
            ("panel/list[0]", "list_row"),
            ("panel/smooth[0]", "smooth_list_row"),
            ("panel/grid[0]", "grid_row"),
            ("panel/flags[0]", "overlapping_row"),
        ]
    );
    let panel = &tree.windows[0];
    assert_eq!(panel.containers.len(), 4);
    assert!(panel.containers.iter().all(|c| c.row_count == 1 && c.visible));
    let search = &panel.controls[0];
    assert_eq!((search.focused, search.text.as_deref(), search.position.x), (Some(true), Some("FRA"), 27));
    overlap.set(GuiElement::VISIBLE, &[0]);
    assert_eq!(inspect_tree(m, tree_args()).unwrap().windows.len(), 4);
}

#[test]
fn derived_dialog_windows_expose_their_extra_button_map() {
    let image = image();
    let m = image.memory();
    let decline = Object::new(0x298).u64(0, m.at(classes::BUTTON) as u64).string(0x20, "DeclineButton").u8(GuiElement::VISIBLE, 1);
    let head = Object::new(0x38);
    let node = Object::new(0x38).u64(0, head.at() as u64).u64(8, head.at() as u64).u64(GuiWindow::DERIVED_BUTTON_ELEMENT, decline.at() as u64);
    head.set(0, &node.at().to_le_bytes());
    head.set(8, &node.at().to_le_bytes());
    let dialog = Object::new(0xbd0)
        .u64(0, m.at(classes::DERIVED_WINDOW) as u64)
        .u64(GuiWindow::GUI, m.at(classes::DERIVED_WINDOW_GUI) as u64)
        .string(GuiWindow::GUI + 0x20, "DefaultDialog")
        .u8(GuiWindow::OPEN, 1)
        .u64(GuiWindow::DERIVED_BUTTONS, head.at() as u64);
    let mgr = Object::new(0x220).points_to(GuiManager::SCENE, scene()).vector(GuiManager::REGISTERED_WIDGETS, &[(dialog.at() + GuiWindow::GUI) as u64]);
    let idler = Object::new(0x400)
        .u64(0, m.at(campaign::classes::MAP_MANAGER) as u64)
        .list(InGameIdler::OPEN_DIALOGS, vec![(Object::new(0x120).u64(eu4_harmony_core_native::objects::GuiDialog::WINDOW, dialog.at() as u64), false)]);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, idler);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, mgr.at() as u64);
    let tree = inspect_tree(m, tree_args()).unwrap();
    assert_eq!(tree.windows.len(), 1);
    assert_eq!(tree.windows[0].name, "DefaultDialog");
    assert_eq!(tree.windows[0].controls[0].name, "DeclineButton");
}

#[test]
fn top_level_roots_follow_scene_sibling_order_and_wait_for_camera_glides() {
    use eu4_harmony_core_native::objects::Camera;
    let image = image();
    let m = image.memory();
    let scene = scene();
    let root_node = scene.at() + GuiScene::ROOT;
    let back_node = Object::new(0x120).u64(GuiScene::PARENT, root_node as u64);
    let front_node = Object::new(0x120).u64(GuiScene::PARENT, root_node as u64);
    scene.set(GuiScene::ROOT + GuiScene::FIRST_CHILD, &back_node.at().to_le_bytes());
    back_node.set(GuiScene::NEXT_SIBLING, &front_node.at().to_le_bytes());
    let front = window_object(m, "unit_mapicon").i32(GuiWindow::POSITION, 10).u64(GuiWindow::NODE, front_node.at() as u64);
    let back = window_object(m, "unit_mapicon").i32(GuiWindow::POSITION, 20).u64(GuiWindow::NODE, back_node.at() as u64);
    let mgr = Object::new(0x220)
        .points_to(GuiManager::SCENE, scene)
        .vector(GuiManager::REGISTERED_WIDGETS, &[&front, &back].map(|w| (w.at() + GuiWindow::GUI) as u64));
    let camera = Object::new(0x780).u64(0, m.at(Camera::CLASS) as u64).u32(Camera::GOAL_POSITION, 5f32.to_bits());
    let idler = Object::new(0x1300).u64(0, m.at(campaign::classes::MAP_MANAGER) as u64).u64(InGameIdler::CAMERA, camera.at() as u64);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, idler);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, mgr.at() as u64);

    let gliding = inspect_tree(m, tree_args()).unwrap();
    assert!(!gliding.settled);
    assert_eq!(gliding.windows.iter().map(|w| w.position.x).collect::<Vec<_>>(), [20, 10]);

    camera.set(Camera::POSITION, &5f32.to_le_bytes());
    camera.set(Camera::MOVING, &[1]);
    assert!(!inspect_tree(m, tree_args()).unwrap().settled);

    camera.set(Camera::MOVING, &[0]);
    let settled_tree = inspect_tree(m, tree_args()).unwrap();
    assert!(settled_tree.settled);
    assert_eq!(settled_tree.windows.iter().map(|w| w.draw_rank).collect::<Vec<_>>(), [Some(0), Some(1)]);
}

#[test]
fn preorder_draw_ranks_order_subwindows_and_modals_and_main_menu_idler_snapshots_frontend() {
    let image = image();
    let m = image.memory();
    let scene = scene();
    let root_node = scene.at() + GuiScene::ROOT;
    let host_node = Object::new(0x120).u64(GuiScene::PARENT, root_node as u64);
    let sub_node = Object::new(0x120).u64(GuiScene::PARENT, host_node.at() as u64);
    let modal_node = Object::new(0x120).u64(GuiScene::PARENT, root_node as u64);
    scene.set(GuiScene::ROOT + GuiScene::FIRST_CHILD, &host_node.at().to_le_bytes());
    host_node.set(GuiScene::FIRST_CHILD, &sub_node.at().to_le_bytes());
    host_node.set(GuiScene::NEXT_SIBLING, &modal_node.at().to_le_bytes());

    let picker = window_object(m, "priv_picker").u64(GuiWindow::NODE, sub_node.at() as u64);
    let sub_entry = Object::new(SubwindowEntry::SIZE).string(0, "priv_picker").u64(SubwindowEntry::WINDOW, picker.at() as u64);
    let host = window_object(m, "estates_view")
        .u64(GuiWindow::NODE, host_node.at() as u64)
        .u64(GuiWindow::SUBWINDOWS, sub_entry.at() as u64)
        .u64(GuiWindow::SUBWINDOWS_END, (sub_entry.at() + SubwindowEntry::SIZE) as u64);
    let modal = window_object(m, "DefaultConfirm").u64(GuiWindow::NODE, modal_node.at() as u64);
    let mgr = Object::new(0x220)
        .points_to(GuiManager::SCENE, scene)
        .vector(GuiManager::REGISTERED_WIDGETS, &[&modal, &picker, &host].map(|w| (w.at() + GuiWindow::GUI) as u64));
    let frontend = Object::new(0x920).u64(0, m.at(classes::MAIN_MENU) as u64);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, frontend);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, mgr.at() as u64);

    let tree = inspect_tree(m, tree_args()).unwrap();
    assert!(tree.settled);
    assert_eq!(
        tree.windows.iter().map(|w| (w.path.as_str(), w.draw_rank)).collect::<Vec<_>>(),
        [("estates_view", Some(0)), ("estates_view/priv_picker", Some(1)), ("DefaultConfirm", Some(2))]
    );
    assert!(inspect_tooltip(m).unwrap().settled);
    assert!(inspect_window(m, args::Window { window: "estates_view".into(), subwindow: Some("priv_picker".into()), controls: None }).unwrap().found);
}

#[test]
fn unwalked_sprite_nodes_accumulate_ancestor_translations_and_report_alpha() {
    use eu4_harmony_core_native::objects::gui::sprite_nodes;
    let image = image();
    let m = image.memory();
    image
        .u64(classes::IMAGE + 0x10, m.at(sprite_nodes::IMAGE_ALPHA) as u64)
        .u64(classes::PROGRESS_BAR_NODE + 0x10, m.at(sprite_nodes::NODE_ALPHA) as u64);
    let mgr = Object::new(0x220).points_to(GuiManager::SCENE, scene());
    let screen = controls::Screen::read(m, GuiManager::from_addr(mgr.at())).unwrap();

    // Walked parent container (`WORLD_MATRIX_XX != 0`) at `(100, -60)` with an
    // unwalked child sprite node (`WORLD_MATRIX_XX == 0`) at local `(40, -20)`.
    let parent = Object::new(0x130)
        .u32(GuiScene::WORLD_MATRIX_XX, 1.0f32.to_bits())
        .u32(GuiTextRenderer::WORLD_TX, 100.0f32.to_bits())
        .u32(GuiTextRenderer::WORLD_TY, (-60.0f32).to_bits());
    let sprite = Object::new(0x160).u64(0, m.at(classes::IMAGE_TYPE) as u64).i32(0xa8, 25).i32(0xac, 24).u32(0x90, 1);
    // Newly constructed `CImage` nodes (`0x1561fd0`) initialize
    // `WORLD_MATRIX_XX = 1.0` with `WORLD_TX/TY = 0.0` before the next scene walk.
    let child = Object::new(0x1f0)
        .u64(0, m.at(classes::IMAGE) as u64)
        .points_to(0x1b8, sprite)
        .u64(GuiScene::PARENT, parent.at() as u64)
        .u32(GuiScene::WORLD_MATRIX_XX, 1.0f32.to_bits())
        .u32(GuiScene::LOCAL_TX, 40.0f32.to_bits())
        .u32(GuiScene::LOCAL_TY, (-20.0f32).to_bits())
        .u32(0x144, 1.0f32.to_bits())
        .u32(0x1e4, 0.25f32.to_bits());
    let icon = Object::new(0x1e8)
        .u64(0, m.at(classes::ICON) as u64)
        .string(0x20, "enthusiasm_icon")
        .u8(GuiElement::VISIBLE, 1)
        .u64(0x168, child.at() as u64)
        .i32(0x198, 40)
        .i32(0x19c, 20);
    let snap = controls::snapshot(m, screen, icon.at()).unwrap().unwrap();
    assert_eq!(snap.alpha_permille, Some(250));
    assert_eq!(snap.screen_rect, Some(ScreenRect { x: 280, y: 112, w: 50, h: 48 }));

    let bar = Object::new(0x1b8)
        .u64(0, m.at(classes::PROGRESS_BAR_NODE) as u64)
        .u32(0x54, 0.0f32.to_bits())
        .u32(0x1a8, 50)
        .points_to(0x1b0, Object::new(0x118).i32(0x10c, 20).i32(0x110, 5))
        .u32(GuiScene::WORLD_MATRIX_XX, 1.0f32.to_bits())
        .u32(GuiTextRenderer::WORLD_TY, (-10.0f32).to_bits());
    icon.set(0x168, &bar.at().to_le_bytes());
    let bar_snap = controls::snapshot(m, screen, icon.at()).unwrap().unwrap();
    assert_eq!(bar_snap.alpha_permille, Some(0));
}

#[test]
fn standalone_scrollbar_trie_reports_visibility_position_and_union_bounds() {
    use eu4_harmony_core_native::objects::gui::{sprite_nodes, GuiScrollbar};
    let image = image();
    let m = image.memory();
    image.u64(classes::IMAGE + 0x10, m.at(sprite_nodes::IMAGE_ALPHA) as u64);
    let mgr = Object::new(0x220).points_to(GuiManager::SCENE, scene());
    let sprite = Object::new(0x160).u64(0, m.at(classes::IMAGE_TYPE) as u64).i32(0xa8, 16).i32(0xac, 16).u32(0x90, 1);
    let sprite_node = |tx: f32, ty: f32| {
        Object::new(0x1f0)
            .u64(0, m.at(classes::IMAGE) as u64)
            .u64(0x1b8, sprite.at() as u64)
            .u32(GuiTextRenderer::WORLD_TX, tx.to_bits())
            .u32(GuiTextRenderer::WORLD_TY, ty.to_bits())
            .u32(0x144, 1.0f32.to_bits())
            .u32(0x1e4, 1.0f32.to_bits())
    };
    let dec = Object::new(0x298).u64(0, m.at(classes::BUTTON) as u64).u8(GuiElement::VISIBLE, 1).points_to(0x290, sprite_node(10.0, -36.0));
    let inc = Object::new(0x298).u64(0, m.at(classes::BUTTON) as u64).u8(GuiElement::VISIBLE, 1).points_to(0x290, sprite_node(90.0, -36.0));
    let thumb = Object::new(0x1f8).u64(0, m.at(classes::BACKGROUND) as u64).u8(GuiElement::VISIBLE, 1).points_to(0x168, sprite_node(30.0, -36.0));
    let track = Object::new(0x190).u8(GuiElement::VISIBLE, 1).points_to(GuiScrollbar::TRACK_NODE, sprite_node(26.0, -36.0));
    let scrollbar = Object::new(0x400)
        .u64(0, m.at(classes::SCROLLBAR) as u64)
        .string(0x20, "priv_scrollbar")
        .u8(GuiElement::VISIBLE, 1)
        .u32(GuiScrollbar::POS_X, 14.0f32.to_bits())
        .u32(GuiScrollbar::POS_Y, 82.0f32.to_bits())
        .u64(GuiScrollbar::THUMB, thumb.at() as u64)
        .u64(GuiScrollbar::TRACK, track.at() as u64)
        .u64(GuiScrollbar::DECREMENT, dec.at() as u64)
        .u64(GuiScrollbar::INCREMENT, inc.at() as u64);
    let key = Object::new(0x30).string(0, "priv_scrollbar").u64(0x20, scrollbar.at() as u64);
    let win = window_object(m, "estate_item")
        .points_to(GuiWindow::NODE, Object::new(0x120).u64(GuiScene::PARENT, 1))
        .u64(GuiWindow::SCROLLBAR_INDEX, m.at(classes::WINDOW_TRIE) as u64)
        .u64(GuiWindow::SCROLLBAR_NAMES, key.at() as u64);
    let mgr = mgr.vector(GuiManager::REGISTERED_WIDGETS, &[(win.at() + GuiWindow::GUI) as u64]);
    let idler = Object::new(0x500).u64(0, m.at(campaign::classes::MAP_MANAGER) as u64);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, idler);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, mgr.at() as u64);

    let tree = inspect_tree(m, tree_args()).unwrap();
    assert!(tree.unbound_controls.is_empty(), "scrollbar buttons must be recognized as scrollbar parts: {:?}", tree.unbound_controls);
    let [bar] = tree.windows[0].controls.as_slice() else { panic!("{:?}", tree.windows) };
    assert_eq!((bar.name.as_str(), bar.kind.as_str(), bar.visible), ("priv_scrollbar", "scrollbar", true));
    assert_eq!(bar.position, GuiPoint { x: 14, y: 82 });
    assert_eq!(bar.alpha_permille, Some(1000));
    assert_eq!(bar.screen_rect, Some(ScreenRect { x: 20, y: 40, w: 192, h: 32 }));

    scrollbar.set(GuiElement::VISIBLE, &[0]);
    let tree_hidden = inspect_tree(m, tree_args()).unwrap();
    let [hidden_bar] = tree_hidden.windows[0].controls.as_slice() else { panic!("{:?}", tree_hidden.windows) };
    assert!(!hidden_bar.visible);
    assert_eq!(hidden_bar.screen_rect, None);
}

#[test]
fn tree_settlement_waits_for_sliding_diplomatic_offer_icons() {
    use eu4_harmony_core_native::objects::{MessageIcon, MessageIconHolder};
    let image = image();
    let m = image.memory();
    let offer_win = window_object(m, "offer_entry").points_to(GuiWindow::NODE, Object::new(0x120).u64(GuiScene::PARENT, 1));
    let offer = Object::new(0x160)
        .u32(MessageIcon::X, 164.0f32.to_bits())
        .u32(MessageIcon::Y, 78.0f32.to_bits())
        .u32(MessageIcon::VEL_X, 20.0f32.to_bits())
        .u32(MessageIcon::VEL_Y, 0.0f32.to_bits())
        .points_to(MessageIcon::WINDOW, offer_win);
    let offer_addr = offer.at();
    let holder = Object::new(0x4d00)
        .i32(MessageIconHolder::BASE_X, 140)
        .i32(MessageIconHolder::BASE_Y, 78)
        .i32(MessageIconHolder::ACTIVE_ALERTS, 0)
        .i32(MessageIconHolder::STRIDE_X, 60)
        .i32(MessageIconHolder::COLUMNS, 12)
        .list(MessageIconHolder::ICONS, vec![(offer, false)]);
    let idler = Object::new(0x1500)
        .u64(0, m.at(campaign::classes::MAP_MANAGER) as u64)
        .points_to(InGameIdler::MESSAGE_ICON_HOLDER, holder);
    let app = Object::new(0x50).points_to(Application::CURRENT_IDLER, idler);
    image.u64(application::globals::APP, app.at() as u64).u64(globals::MANAGER, 0);

    let mid_slide = inspect_tree(m, tree_args()).unwrap();
    assert!(!mid_slide.settled, "offer icon still sliding from x=164 toward x=140 must hold tree.settled false");
    assert!(
        inspect_tooltip(m).unwrap().settled,
        "an unrelated 2.7s top-bar banner slide must not mark resolved hover tooltips unsettled"
    );

    // Once the icon snaps to its target `(140, 78)` with zeroed velocities, settlement succeeds.
    unsafe {
        *((offer_addr + MessageIcon::X) as *mut u32) = 140.0f32.to_bits();
        *((offer_addr + MessageIcon::VEL_X) as *mut u32) = 0.0f32.to_bits();
    }
    let settled = inspect_tree(m, tree_args()).unwrap();
    assert!(settled.settled, "offer icon at target with zero velocity must settle");
}
