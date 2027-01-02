use super::*;
use crate::scripted::shields::*;

#[test]
fn short_button_subclass_only_receives_original_index() {
    register_checked(&crate::testing::declared());
    let m = Memory { base: 0 };
    let vtable = Object::new(0x2c8).u64(gui::GuiButton::SET_COUNTRY, 1).u64(SHIELD_SET_INDEX_SLOT, shield_set_index as *const () as usize as u64);
    // Eight canary bytes immediately beyond the 0x298-byte object.
    let button = Object::new(0x298 + 8).u64(0, vtable.at() as u64).u64(0x298, u64::MAX);
    let visual = ShieldVisual::standard_atlas(Tag(0x0100_fffe_0000_0000), ShieldAtlasSlot(900));
    let _ = take_log();
    apply_pure_shield_visual(&m, button.at(), &visual).unwrap();
    assert_eq!(m.u64(button.at() + 0x298).unwrap(), u64::MAX);
    assert_eq!(m.i32(button.at() + SHIELD_BUTTON_DISPLAY_TAG_INDEX).unwrap(), 0);
    assert_eq!(take_log(), [format!("shield_index:{:#x}:-2", button.at())]);
}

#[test]
fn missing_catalog_and_failed_pattern_resolution_preserve_the_standard_atlas() {
    extern "C" fn fail(_catalog: usize, _id: u32, block: *mut u8) -> usize {
        push_log("failed");
        unsafe { block.write_bytes(0x77, 32) };
        0x100
    }
    register_checked(&crate::testing::declared());
    let image = Image::new();
    let m = image.memory();
    image.function(RESOLVE_FLAG_PATTERN_TEXTURE.rva(), fail as *const ());
    let _ = take_log();
    let mut expected = [0; 32];
    expected[16..24].fill(0xff);
    for catalog in [0, 123] {
        image.u64(FLAG_PATTERN_CATALOG, catalog);
        assert_eq!(pattern_block(m, ShieldPatternTextureId(345)).unwrap(), expected);
        assert_eq!(take_log().len(), usize::from(catalog != 0));
    }
}

#[test]
fn negative_shield_index_uses_resolved_slot_and_warms_pattern_even_without_nodes() {
    extern "C" fn resolve_pattern(catalog: usize, id: u32, block: *mut u8) -> usize {
        push_log(format!("resolve:{catalog}:{id}"));
        unsafe { block.write_bytes(77, 32) };
        1
    }
    register_checked(&crate::testing::declared());
    let image = Image::new();
    let m = image.memory();
    image.u64(FLAG_PATTERN_CATALOG, 0);
    let node = Object::new(0x320)
        .points_to(0, Object::new(0x280).u64(SHIELD_NODE_TYPE_SLOT, shield_node_get_type as *const () as usize as u64))
        .points_to(8, Object::new(0x10).u32(SHIELD_TYPE_KIND_OFFSET, MASKED_SHIELD_KIND))
        .u64(SHIELD_NODE_CLEAR_QWORD, u64::MAX);
    let button = Object::new(0x2a0)
        .points_to(
            0,
            Object::new(0x2c8)
                .u64(gui::GuiButton::SET_COUNTRY, m.at(gui::functions::SET_COUNTRY) as u64)
                .u64(0x130, shield_display_index as *const () as usize as u64)
                .u64(SHIELD_SET_INDEX_SLOT, shield_set_index as *const () as usize as u64)
                .u64(BUTTON_SHIELD_NODE_SLOT, shield_get_node as *const () as usize as u64),
        )
        .u64(SHIELD_BUTTON_MAIN_NODE, node.at() as u64)
        .u64(0x10, node.at() as u64);
    let tag = Tag(0x0100_fffd_0000_0000);
    assert!(ShieldVisual::from_nonnegative_tag(tag).is_none());
    let visual = ShieldVisual {
        mode: ShieldVisualMode::CustomPattern {
            colors: [ShieldFlagColor { kind: 8, ..Default::default() }; 3],
            emblem: 12,
            texture_id: ShieldPatternTextureId(345),
        },
        ..ShieldVisual::standard_atlas(tag, ShieldAtlasSlot(1300))
    };
    let _ = take_log();
    apply_pure_shield_visual(m, button.at(), &visual).unwrap();
    assert_eq!(m.i32(button.at() + SHIELD_BUTTON_DISPLAY_TAG_INDEX).unwrap(), -3);
    assert_eq!(m.i32(node.at() + SHIELD_NODE_TAG_INDEX).unwrap(), -3);
    assert_eq!(m.u64(node.at() + SHIELD_NODE_CLEAR_QWORD).unwrap(), 0);
    assert_eq!(m.i32(node.at() + SHIELD_NODE_ATLAS_SLOT).unwrap(), 1300);
    assert_eq!(m.i32(node.at() + SHIELD_EMBLEM_INDEX).unwrap(), 12);
    assert_eq!(m.u32(node.at() + SHIELD_COLOR_2).unwrap(), 8);
    assert_eq!(m.bytes(node.at() + SHIELD_PREPARED_TEXTURE, 32).unwrap(), standard_atlas_block());
    assert_eq!(take_log(), [format!("shield_index:{:#x}:-3", button.at())]);
    image.u64(FLAG_PATTERN_CATALOG, 123).function(RESOLVE_FLAG_PATTERN_TEXTURE.rva(), resolve_pattern as *const ());
    button.set(SHIELD_BUTTON_MAIN_NODE, &[0; 8]);
    apply_pure_shield_visual(m, button.at(), &visual).unwrap();
    assert_eq!(m.bytes(node.at() + SHIELD_PREPARED_TEXTURE, 32).unwrap(), [77; 32]);
    button.set(0x10, &[0; 8]);
    apply_pure_shield_visual(m, button.at(), &visual).unwrap();
    assert_eq!(take_log().iter().filter(|s| *s == "resolve:123:345").count(), 2);
}

#[test]
fn custom_shield_projects_pure_visuals_onto_masked_node_and_preserves_receiver_order() {
    let _publication = crate::test_publication_lock();
    let m = Memory { base: 0 };
    let _ = take_log();

    register_checked(&crate::testing::declared());
    let shield_type = Object::new(0x20).u32(SHIELD_TYPE_KIND_OFFSET, MASKED_SHIELD_KIND);
    let node_vtable = Object::new(0x290).u64(SHIELD_NODE_TYPE_SLOT, shield_node_get_type as *const () as usize as u64);
    let shield_node = Object::new(0x330).u64(0, node_vtable.at() as u64).u64(0x08, shield_type.at() as u64);

    let ctrl_vtable = Object::new(0x310)
        .u64(CTRL_ENABLE_SLOT, ctrl_enable as *const () as usize as u64)
        .u64(CTRL_SHOW_SLOT, ctrl_show as *const () as usize as u64)
        .u64(gui::GuiButton::SET_COUNTRY, m.at(gui::functions::SET_COUNTRY) as u64)
        .u64(gui::GuiElement::NAME, button_name as *const () as usize as u64)
        .u64(0x130, shield_display_index as *const () as usize as u64)
        .u64(CTRL_ALLOW_RIGHT_CLICK_SLOT, ctrl_right_click as *const () as usize as u64)
        .u64(SHIELD_SET_INDEX_SLOT, shield_set_index as *const () as usize as u64)
        .u64(BUTTON_SHIELD_NODE_SLOT, shield_get_node as *const () as usize as u64)
        .u64(CTRL_SCRIPT_CLEAR_HIDE_SLOT, ctrl_script_clear as *const () as usize as u64);
    let emitter_vtable = Object::new(0x20)
        .u64(SIGNAL_SUBSCRIBE_SLOT, signal_subscribe as *const () as usize as u64)
        .u64(SIGNAL_UNSUBSCRIBE_SLOT, signal_unsubscribe as *const () as usize as u64);
    let win_vtable = Object::new(0x190).u64(WIN_FIND_BUTTON_SLOT, win_find_button as *const () as usize as u64);

    let helper = ShieldHelperId::from_addr(0x70_0000);
    let open_recv = helper.addr() + SHIELD_OPEN_COUNTRY_RECEIVER;
    let right_recv = helper.addr() + SHIELD_RIGHT_CLICK_RECEIVER;
    let old_script_recv = 0x80_0138usize;
    let new_script_recv = 0x90_0999usize;

    let node3 = Object::new(0x20).u64(SIGNAL_NODE_RECEIVER, right_recv as u64).u64(SIGNAL_NODE_NEXT, 0);
    let node2 = Object::new(0x20).u64(SIGNAL_NODE_RECEIVER, old_script_recv as u64).u64(SIGNAL_NODE_NEXT, node3.at() as u64);
    let node1 = Object::new(0x20).u64(SIGNAL_NODE_RECEIVER, open_recv as u64).u64(SIGNAL_NODE_NEXT, node2.at() as u64);

    let shield = Object::new(0x300)
        .u8(gui::GuiElement::VISIBLE, 1)
        .u64(0, ctrl_vtable.at() as u64)
        .string(0x38, "shield_b")
        .u64(SHIELD_BUTTON_MAIN_NODE, shield_node.at() as u64)
        .u64(0x10, shield_node.at() as u64)
        .u64(BUTTON_SIGNAL_EMITTER, emitter_vtable.at() as u64)
        .u64(BUTTON_SIGNAL_HEAD, node1.at() as u64);
    let shield_id = DisplayedObjectId::from_addr(shield.at());

    assert!(replace_shield_script_receiver(&m, shield_id, old_script_recv, new_script_recv).unwrap());
    assert_eq!(m.ptr(node1.at() + SIGNAL_NODE_RECEIVER).unwrap(), open_recv);
    assert_eq!(m.ptr(node2.at() + SIGNAL_NODE_RECEIVER).unwrap(), new_script_recv);
    assert_eq!(m.ptr(node3.at() + SIGNAL_NODE_RECEIVER).unwrap(), right_recv);

    let btns = Object::new(game_string::OBJECT).string(0, "shield_b");
    let def = Object::new(0x300).u64(DEF_BUTTONS_DATA, btns.at() as u64).i32(DEF_BUTTONS_COUNT, 1);
    let win = Object::new(0x100).u64(0, win_vtable.at() as u64).u64(0x18, shield.at() as u64).u64(WINDOW_DEFINITION, def.at() as u64);
    let win_id = HostWindowId::from_addr(win.at());

    // Colonial nation `C00` (index 0x55 = 85) displaying parent `SPA` (index 0x2a = 42) with colonial fourth tint!
    let c00 = Tag(0x0101_0055_0030_3043);
    let colonial_tint = ShieldFlagColor { kind: 7, rgba: [0x3f00_0000, 0x3e80_0000, 0x3e00_0000, 0x3f80_0000], white: 0 };
    let visual = ShieldVisual {
        displayed_tag_index: 42,
        displayed_atlas_slot: ShieldAtlasSlot(42),
        colonial_tint: Some(colonial_tint),
        ..ShieldVisual::from_nonnegative_tag(c00).unwrap()
    };

    install_world();
    let _pass = GuiPassGuard::enter(&m, None);
    let p = projection(win_id, ScriptedHostScope::player(c00));
    let tree = |open_country| ScriptedWindowTreeEval {
        buttons: vec![named_button(
            "shield_b",
            ScriptedButtonEval::Visible { enabled: true, appearance: ScriptedButtonAppearance::Shield { visual, open_country } },
        )],
        ..Default::default()
    };
    apply_scripted_window(&m, helper, p, &tree(true)).unwrap();

    // Saved tag at `button + 0x298` is `c00`, masked shield node received colonial tint + 0.5 blend + `-1` emblem & `-1` cell_x!
    assert_eq!(m.u64(shield.at() + BUTTON_SAVED_SHIELD_TAG).unwrap(), c00.0);
    assert_eq!(m.u32(shield_node.at() + SHIELD_COLOR_3).unwrap(), 7);
    assert_eq!(m.u32(shield_node.at() + SHIELD_COLONIAL_BLEND).unwrap(), 0.5_f32.to_bits());
    assert_eq!(m.i32(shield_node.at() + SHIELD_EMBLEM_INDEX).unwrap(), -1);
    assert_eq!(m.i32(shield_node.at() + SHIELD_PREPARED_TEXTURE + 16).unwrap(), -1);

    let first_log = take_log();
    assert!(!first_log.iter().any(|e| e.starts_with("shield_display_idx:")));
    assert_eq!(m.i32(shield.at() + SHIELD_BUTTON_DISPLAY_TAG_INDEX).unwrap(), 42);
    assert_eq!(m.i32(shield_node.at() + SHIELD_NODE_ATLAS_SLOT).unwrap(), 42);
    let action = crate::resolve(0, shield.at()).unwrap();
    assert!(!action.local());
    let credential = action.credential(&m, shield_id).unwrap();
    assert!(action.apply(&m, 0, credential.press_stamp).is_err());
    assert!(action.still_bound(&m, shield.at(), &credential).unwrap());
    let order = receiver_order(&m, shield_id, None).unwrap().unwrap();
    assert_eq!(order.custom_button_command(), bound_scripted_control(shield_id).unwrap().click.as_ref());
    retry_scripted_click(&m, shield_id, order);
    shield.set(0x38, b"shield_c");
    assert!(receiver_order(&m, shield_id, None).unwrap().is_none());
    shield.set(0x38, b"shield_b");
    assert!(first_log.contains(&format!("shield_index:{:#x}:85", shield.at())));
    assert!(!first_log.iter().any(|e| e.starts_with("subscribe:") || e.starts_with("unsubscribe:")));

    // Flip `open_country` to `false`: unsubscribes only `open_recv`.
    apply_scripted_window(&m, helper, p, &tree(false)).unwrap();
    assert!(crate::resolve(0, shield.at()).unwrap().local());
    assert!(!action.still_bound(&m, shield.at(), &credential).unwrap());
    let second_log = take_log();
    assert!(second_log.contains(&format!("unsubscribe:{:#x}:{open_recv:#x}", shield.at())));
    assert!(!second_log.iter().any(|e| e.contains(&format!("{right_recv:#x}"))));

    scripted_control_destroyed(shield_id);
    scripted_window_destroyed(win_id);
    assert!(bound_scripted_control(shield_id).is_none());
}
