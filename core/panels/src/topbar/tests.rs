use super::camera::{cycle, destination};
use super::format::*;
use super::*;
use crate::panels::{self, Revision, SessionId, Viewer};
use crate::{scripted::UPDATE_SCRIPTED_WINDOW, DisplayedObjectId};
use eu4_harmony_core_domain::{EnvoyCount, EnvoySlotTarget, ProvinceId};
use eu4_harmony_core_native::{
    game_heap,
    objects::{
        camera::functions::LOOK_AT_PROVINCE,
        campaign::functions::QUEUE_POPUP,
        gui::{functions, globals::MANAGER},
        Map,
    },
};
use eu4_harmony_core_native::{
    objects::{campaign::globals, gui::classes},
    points::register_checked,
    test_image::{Image, Object},
};

fn attached(image: &Image, main: usize) -> HostReconciler<Intent> {
    let root = panels::panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    image.u64(MANAGER, 1);
    let mut controls = HostReconciler::default();
    controls.attach(image.memory(), HostWindowId::from_addr(main), root);
    controls
}

#[test]
fn resource_thresholds_truncate_and_corruption_rounds_up() {
    for (amount, text) in [(9999999, "9999"), (10000000, "10k"), (-9999999, "-9999"), (-10999999, "-10k"), (-999, "0")] {
        assert_eq!(treasury(amount), text);
    }
    for (n, text) in [(-1, "-1"), (999, "999"), (1000, "1,000"), (10001, "10,001"), (99999, "99,999"), (100000, "100k"), (100999, "100k")] {
        assert_eq!(personnel(n), text);
    }
    for (milli, n) in [(-1001, -1), (-1, 0), (0, 0), (1, 1), (1000, 1), (99001, 99), (99999, 99), (100000, 100), (100001, 101)] {
        assert_eq!(corruption(milli), n);
    }
}

#[test]
fn colors_use_game_bytes_and_only_power_and_envoys_reset_to_white() {
    assert_eq!(signed(0, true), b"\xa7W+0");
    assert_eq!(signed(0, false), b"\xa7Y0");
    assert_eq!(signed(13, false), b"\xa7W+13");
    assert_eq!(signed(-2, true), b"\xa7R-2");
    let ordinary = |n| legitimacy(LegitimacyKind::Legitimacy, n);
    assert_eq!(ordinary(33000), b"\xa7R33");
    assert_eq!(ordinary(33001), b"\xa7Y33");
    assert_eq!(ordinary(66000), b"\xa7Y66");
    assert_eq!(ordinary(66001), b"\xa7W66");
    assert_eq!(legitimacy(LegitimacyKind::Meritocracy, 99710), b"\xa7W99\xa7!");
    assert_eq!(legitimacy(LegitimacyKind::HordeUnity, 99710), b"\xa7W99\xa7!");
    assert_eq!(power(0, 999), b"\xa7g0\xa7W");
    assert_eq!(power(998, 999), b"\xa7W998\xa7W");
    assert_eq!(power(999, 999), b"\xa7G999\xa7W");
    assert_eq!(power(1000, 999), b"\xa7g1000\xa7W");
    assert_eq!(envoy(EnvoyCount { free: 0, total: 0 }), b"\xa7g0/0\xa7W");
    assert_eq!(envoy(EnvoyCount { free: 1, total: 2 }), b"\xa7W1/2\xa7W");
    assert_eq!(envoy(EnvoyCount { free: 2, total: 2 }), b"\xa7G2/2\xa7W");
}

#[test]
fn envoy_matching_uses_locatable_order_but_wraps_at_physical_size() {
    use EnvoySlotTarget::*;
    let capital = ProvinceId::new(183).unwrap();
    let target = ProvinceId::new(42).unwrap();
    let mut cursor = 0;
    let targets = [Unlocatable, IdleCapital(None), AssignedWithoutProvince, Province(target)];
    for expected in [Some(capital), None, Some(target), Some(target), Some(capital)] {
        assert_eq!(destination(&targets, &mut cursor, Some(capital)), expected);
    }
    assert_eq!(destination(&[Province(target), Unlocatable], &mut cursor, Some(capital)), None);
    assert_eq!(cursor, 0);
    assert_eq!(destination(&[IdleCapital(Some(capital))], &mut cursor, None), Some(capital));
    assert_eq!(destination(&[], &mut cursor, None), None);
    assert_eq!(cursor, 0);
}

#[test]
fn replacing_an_age_sprite_restores_the_single_icon_frame_only() {
    extern "C" fn find(root: usize, _: usize) -> usize {
        root
    }
    extern "C" fn replace(root: usize, _: usize) {
        unsafe {
            *((root + 8) as *mut i32) = -1;
        }
    }
    extern "C" fn frame(root: usize, frame: i32) {
        unsafe {
            *((root + 8) as *mut i32) = frame;
        }
    }
    let methods = Object::new(SPRITE + 8)
        .u64(GuiWindow::FIND_ICON, find as *const () as u64)
        .u64(GuiWindow::FIND_BUTTON, find as *const () as u64)
        .u64(SPRITE, replace as *const () as u64)
        .u64(GuiElement::FRAME, frame as *const () as u64);
    let root = Object::new(16).points_to(0, methods);
    let _lock = panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let mut controls = attached(&image, root.at());
    let w = WidgetPass::new(m, &|| true);
    let mut pass = Pass { top: 0, view: controls.begin_pass(&w, IdlerId::from_addr(1)).unwrap() };
    for golden in [false, true, false] {
        pass.sprite(root.at(), GuiWindow::FIND_ICON, c"button_base", "GFX_test", golden).unwrap();
        assert_eq!(m.i32(root.at() + 8), Ok(1));
        pass.sprite(root.at(), GuiWindow::FIND_BUTTON, c"current_age_button", "GFX_test", golden).unwrap();
        assert_eq!(m.i32(root.at() + 8), Ok(-1));
    }
}

#[test]
fn text_writes_compare_displayed_bytes_and_rebinding_discards_them() {
    extern "C" fn find(root: usize, _: usize) -> usize {
        root + 8
    }
    extern "C" fn set(field: *mut u32, _: usize, _: usize) {
        unsafe { *field.add(2) += 1 }
    }
    register_checked(&crate::testing::declared());
    let image = Image::new();
    image.function(functions::TEXT_SET.rva(), set as *const ());
    let m = image.memory();
    let window = Object::new(24).u64(8, m.at(classes::TEXT_BOX) as u64).points_to(0, Object::new(0xa0).u64(GuiWindow::FIND_TEXT, find as *const () as u64));
    let valid = Cell::new(true);
    let bound = || valid.get();
    let _lock = panels::test_publication_lock();
    let mut controls = attached(&image, window.at());
    let w = WidgetPass::new(m, &bound);
    let mut pass = Pass { top: 0, view: controls.begin_pass(&w, IdlerId::from_addr(1)).unwrap() };
    let mut values = Values::default();
    let mut write = |v: &mut Values, n| pass.text(v, window.at(), c"text_gold", treasury(n).as_bytes());
    write(&mut values, 10000000).unwrap();
    write(&mut values, 10999999).unwrap();
    assert_eq!(m.u32(window.at() + 16), Ok(1));
    write(&mut values, 11000000).unwrap();
    write(&mut Values::default(), 11000000).unwrap();
    valid.set(false);
    assert!(write(&mut values, 12000000).is_err());
    assert_eq!(m.u32(window.at() + 16), Ok(3));
}

#[test]
fn unchanged_publications_skip_setters_and_only_changes_after_initialization_flash() {
    extern "C" fn find(root: usize, _: usize) -> usize {
        root
    }
    extern "C" fn set(root: usize, _: usize, _: usize) {
        unsafe { *((root + 8) as *mut u32) += 1 }
    }
    extern "C" fn frame(root: usize, n: u32) {
        unsafe {
            *((root + 12) as *mut u32) = n;
            *((root + 16) as *mut u32) += 1
        }
    }
    extern "C" fn show(root: usize) {
        unsafe { *((root + 20) as *mut u32) += 1 }
    }
    extern "C" fn hide(root: usize) {
        unsafe { *((root + 24) as *mut u32) += 1 }
    }
    extern "C" fn alloc(size: usize) -> usize {
        size
    }
    extern "C" fn flash(size: usize, icon: usize) -> usize {
        if size == 32 {
            icon
        } else {
            0
        }
    }
    extern "C" fn queue(idler: usize, icon: usize) {
        if icon == idler {
            unsafe { *((idler + 28) as *mut u32) += 1 }
        }
    }
    register_checked(&crate::testing::declared());
    let image = Image::new();
    image
        .function(functions::TEXT_SET.rva(), set as *const ())
        .function(game_heap::NEW.rva(), alloc as *const ())
        .function(NOTIFICATION.rva(), flash as *const ())
        .function(QUEUE_POPUP.rva(), queue as *const ());
    let m = image.memory();
    let methods = classes::TEXT_BOX;
    image
        .u64(methods + GuiWindow::FIND_ICON, find as *const () as u64)
        .u64(methods + GuiWindow::FIND_BUTTON, find as *const () as u64)
        .u64(methods + GuiWindow::FIND_TEXT, find as *const () as u64)
        .u64(methods + GuiElement::FRAME, frame as *const () as u64)
        .u64(methods + GuiElement::SHOW, show as *const () as u64)
        .u64(methods + GuiElement::HIDE, hide as *const () as u64);
    let main = Object::new(TOP + 8).u64(0, m.at(methods) as u64);
    let speed = Object::new(32).u64(0, m.at(methods) as u64);
    let top = Object::new(0x700).i32(STABILITY, -1);
    let _lock = panels::test_publication_lock();
    let mut controls = attached(&image, main.at());
    let w = WidgetPass::new(m, &|| true);
    let mut pass = Pass { top: top.at(), view: controls.begin_pass(&w, IdlerId::from_addr(main.at())).unwrap() };
    // The child windows and the age sprites have already been bound.
    let mut values = Values { golden: Some(false), subject: Some(Subject::Projection(0)), ..Default::default() };
    values.texts.insert(c"text_powerprojection", Vec::new());
    let mut bar = PublishedTopbar { legitimacy_kind: Some(LegitimacyKind::Devotion), net_balance_negative: true, ..Default::default() };
    pass.apply(&mut values, speed.at(), &bar).unwrap();
    assert_eq!(m.u8(top.at() + INITIALIZED), Ok(1));
    assert_eq!(m.u32(main.at() + 28), Ok(0));
    assert_eq!(m.u32(main.at() + 12), Ok(2));
    assert_eq!(m.u32(main.at() + 20), Ok(2));
    assert_eq!(m.u32(main.at() + 24), Ok(9));
    let writes = m.u32(main.at() + 8).unwrap();
    assert_eq!(m.u32(speed.at() + 8), Ok(2));
    bar.treasury_milli = 999;
    w.changed.set(false);
    pass.apply(&mut values, speed.at(), &bar).unwrap();
    assert!(!w.changed.get());
    assert_eq!(m.u32(main.at() + 8), Ok(writes));
    assert_eq!(m.u32(main.at() + 16), Ok(1));
    bar.legitimacy_kind = None;
    bar.stability = 1;
    bar.merchants = EnvoyCount { free: 1, total: 2 };
    bar.score_all_ranks_green = true;
    pass.apply(&mut values, speed.at(), &bar).unwrap();
    pass.apply(&mut values, speed.at(), &bar).unwrap();
    assert_eq!(m.u32(main.at() + 28), Ok(2));
    assert_eq!(m.u32(main.at() + 8), Ok(writes + 2));
    assert_eq!(m.u32(main.at() + 24), Ok(19));
    assert_eq!(m.u32(speed.at() + 8), Ok(3));
    assert_eq!(values.texts[c"text_score"], b"\xa7G0");
}

#[test]
fn duplicate_top_bar_lookups_share_one_action_until_invalidation() {
    extern "C" fn find(root: usize, _: usize) -> usize {
        root + 8
    }
    let _lock = panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let main = Object::new(16).points_to(0, Object::new(0x100).u64(GuiWindow::FIND_BUTTON, find as *const () as u64));
    let mut controls = attached(&image, main.at());
    let (host, root) = controls.owner().unwrap();
    let button = DisplayedObjectId::from_addr(main.at() + 8);
    let w = WidgetPass::new(m, &|| true);
    let bind = |host_view: &mut HostReconciler<Intent>| {
        controls::bind(&mut host_view.begin_pass(&w, IdlerId::from_addr(1)).unwrap()).unwrap();
        assert_eq!(host_view.pending_actions().len(), 1);
        assert_eq!(host_view.pending_actions()[&button], Intent::Ages);
        host_view.commit_bindings(|b, intent| controls::register(b, intent, host)).unwrap();
    };
    bind(&mut controls);
    let lifetime = panels::actions::published(button).unwrap().lifetime();
    bind(&mut controls);
    assert_eq!(panels::actions::published(button).unwrap().lifetime(), lifetime);
    DISPLAY.set(Some(Display { binding: Binding::new(main.at(), root), main: main.at(), speed: 0, values: Values::default(), controls, bound: true }));
    assert!(panels::actions::published(button).is_some());
    invalidate();
    assert!(panels::actions::published(button).is_none());
}

#[test]
fn observe_without_a_country_projects_the_sender_without_an_actor() {
    extern "C" fn find_none(_: usize, _: usize) -> usize {
        0
    }
    extern "C" fn refresh(main: usize, tag: u64, _: usize, _: usize) {
        (Memory { base: 0 }).write(main + 8, &tag.to_le_bytes()).unwrap();
    }
    let _lock = panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    image.u64(MANAGER, 1).function(UPDATE_SCRIPTED_WINDOW.rva(), refresh as *const ());
    let observer = Tag(0x0107_0384_0030_304f);
    let bus = panels::panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Observe { session_sender: observer, country_in_view: None }).unwrap();
    let root = bus
        .publish_initial(Revision::new(1), |b| {
            b.set_player(panels::PublishedPlayerState { session_sender: observer, topbar: Some(PublishedTopbar::default()), ..Default::default() })?;
            Ok(())
        })
        .unwrap();
    let main = Object::new(16).points_to(
        0,
        Object::new(0x100)
            .u64(GuiWindow::FIND_ICON, find_none as *const () as u64)
            .u64(GuiWindow::FIND_TEXT, find_none as *const () as u64)
            .u64(GuiWindow::FIND_BUTTON, find_none as *const () as u64),
    );
    let idler = Object::new(0x2000);
    let top = Object::new(0x700).u64(IDLER, idler.at() as u64).u64(TOP_WINDOW, main.at() as u64);
    idler.set(TOP, &top.at().to_le_bytes());
    // Keep age sprites and child windows bound, as in the setter test.
    let mut values = Values { golden: Some(false), subject: Some(Subject::Projection(0)), ..Default::default() };
    values.texts.insert(c"text_powerprojection", Vec::new());
    DISPLAY.set(Some(Display { binding: Binding::new(top.at(), root), main: main.at(), speed: 0, values, controls: HostReconciler::default(), bound: false }));
    let lease = bus.acquire().unwrap();
    update(m, idler.at(), &lease).unwrap();
    assert_eq!(m.u64(main.at() + 8), Ok(observer.0));
    assert_eq!(m.u8(top.at() + INITIALIZED), Ok(1));
    assert_eq!(m.u8(idler.at() + panels::COUNTRY_VIEW_LOCKED), Ok(1));
    assert_eq!(DISPLAY.take().unwrap().values.sequence, Some(lease.sequence()));
}

#[test]
fn envoy_clicks_use_only_the_published_actor_and_map_geometry() {
    extern "C" fn name(button: usize) -> usize {
        button + 8
    }
    extern "C" fn pan(idler: usize, province: usize) {
        unsafe {
            *(idler as *mut usize) = province;
        }
    }
    let _lock = panels::test_publication_lock();
    register_checked(&crate::testing::declared());
    let image = Image::new();
    let m = image.memory();
    let actor = Tag(0x0100_0001_0041_5246);
    let bus = panels::panel_bus();
    let idler = Object::new(0x2000)
        .points_to(InGameIdler::MENU, Object::new(0x100))
        .points_to(InGameIdler::APPLICATION, Object::new(LOCATION + 8).points_to(LOCATION, Object::new(0x30)));
    let top = Object::new(0x700).u64(IDLER, idler.at() as u64);
    idler.set(TOP, &top.at().to_ne_bytes());
    assert_eq!(ordered(m, top.at()), None);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    assert_eq!(ordered(m, top.at()), Some(idler.at()));
    let binding = Binding::new(top.at(), panels::ordered_root().unwrap());
    assert!(!binding.matches(Binding::new(top.at() + 8, binding.root)));
    invalidate();
    assert!(!binding.matches(Binding::new(top.at(), binding.root)));
    let provinces = Object::new(3 * Province::SIZE).i32(Province::SIZE + Province::ID, 1).i32(2 * Province::SIZE + Province::ID, 2);
    let map = Object::new(Map::PROVINCES + 24).u64(Map::PROVINCES, provinces.at() as u64).u64(Map::PROVINCES + 8, (provinces.at() + 3 * Province::SIZE) as u64);
    image.u64(globals::MAP, map.at() as u64).function(LOOK_AT_PROVINCE.rva(), pan as *const ());
    let button = Object::new(40).string(8, "icon_merchant").points_to(0, Object::new(0xa8).u64(GuiElement::NAME, name as *const () as u64));
    let click = || cycle(m, idler.at(), top.at(), button.at()).unwrap();
    click();
    assert_eq!(m.ptr(idler.at()), Ok(0));
    let bar = PublishedTopbar {
        merchant_targets: Box::new([EnvoySlotTarget::Province(ProvinceId::new(2).unwrap()), EnvoySlotTarget::IdleCapital(ProvinceId::new(1))]),
        ..Default::default()
    };
    bus.publish_initial(Revision::new(1), |b| {
        b.set_player(panels::PublishedPlayerState { actor_country: Some(actor), session_sender: actor, topbar: Some(bar), ..Default::default() })?;
        Ok(())
    })
    .unwrap();
    let menu = m.ptr(idler.at() + InGameIdler::MENU).unwrap();
    m.write(menu + GuiWindow::OPEN, &[1]).unwrap();
    click();
    assert_eq!(m.ptr(idler.at()), Ok(0));
    m.write(menu + GuiWindow::OPEN, &[0]).unwrap();
    let location = m.ptr(m.ptr(idler.at() + InGameIdler::APPLICATION).unwrap() + LOCATION).unwrap();
    for expected in [2, 1, 2] {
        click();
        assert_eq!(m.ptr(idler.at()), Ok(provinces.at() + expected * Province::SIZE));
        assert_eq!(m.u32(location + LAST_PROVINCE), Ok(expected as u32));
    }
    invalidate();
    click();
    assert_eq!(m.u32(location + LAST_PROVINCE), Ok(2));
}
