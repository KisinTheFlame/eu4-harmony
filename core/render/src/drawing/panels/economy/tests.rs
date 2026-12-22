use super::*;
use crate::drawing::{
    panels::{test_publication_lock, with_active_lease, BUTTON},
    publication::{
        world_executor, EconomyControlSlots, EconomySliders, GameText, InputPayload, OrderedInputReport, Permille, PublishedPlayerState, Revision, SessionId,
        SimulationCompletion, SimulationWork, SpriteFrame, TicketOutcome, Viewer,
    },
};

use eu4_harmony_core_native::{
    hooks::HookFrame,
    objects::{campaign::Tag, InGameIdler},
    points::register_checked,
    test_image::{Image, Object},
};

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
const OTHER: Tag = Tag(0x0100_0002_0047_4e45);

fn publish(actor: Tag, raised: bool, revision: u64) {
    let taxes = WarTaxesSnapshot {
        actor,
        raised,
        eligible: false,
        frame: SpriteFrame::new(1 + i32::from(raised)),
        main_tooltip: GameText::empty(),
        delayed_tooltip: GameText::empty(),
    };
    world_executor()
        .publish_initial(Revision::new(revision), |b| {
            b.set_player(PublishedPlayerState { actor_country: Some(actor), session_sender: ACTOR, war_taxes: Some(taxes), ..Default::default() })?;
            Ok(())
        })
        .unwrap();
}

#[test]
fn projection_uses_only_the_open_live_page_and_its_current_actor() {
    extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: usize) -> usize {
        if unsafe { std::ffi::CStr::from_ptr(name) } != c"raise_wartaxes" {
            return 0;
        }
        let m = Memory { base: 0 };
        let ptr = m.ptr(root + 8).unwrap();
        m.write(out, &ptr.to_le_bytes()).unwrap();
        usize::from(ptr != 0)
    }
    extern "C" fn set_frame(button: usize, frame: i32) -> usize {
        let m = Memory { base: 0 };
        m.write(button + GuiButton::FRAME, &frame.to_le_bytes()).unwrap();
        m.write(button + 8, &[m.u8(button + 8).unwrap() + 1]).unwrap();
        0
    }
    let _lock = test_publication_lock();
    register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    let m = image.memory();
    image
        .u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64)
        .u64(classes::BUTTON + GuiElement::FRAME, set_frame as *const () as usize as u64)
        .function(BUTTON.rva(), find as *const ());
    let button = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64);
    let root = Object::new(0x100).u64(0, m.at(classes::WINDOW) as u64).u64(8, button.at() as u64);
    let page = Object::new(PAGE_WAR_TAXES_INVERSE + 8).u64(0, m.at(CLASS) as u64).u64(ROOT, root.at() as u64).u8(PAGE_WAR_TAXES_INVERSE, 1);
    let idler = Object::new(InGameIdler::SELECTION + 8).vector(FIRST, &[page.at() as u64]);
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    let project_latest = || {
        let _pass = GuiPassGuard::enter(m, None);
        with_active_lease(|lease| reproject(m, idler.at(), lease)).unwrap().unwrap();
    };
    let before = war_taxes_projection_replacements();
    publish(ACTOR, true, 1);
    project_latest();
    assert_eq!(m.i32(button.at() + GuiButton::FRAME), Ok(0));
    root.set(GuiWindow::OPEN, &[1]);
    // No country object is mapped. The balance check requests a refresh
    // until the row actually writes the inverse byte.
    assert!(balance_needs_rows(m, page.at(), 0));
    project_row(m, page.at());
    assert!(!balance_needs_rows(m, page.at(), 0));
    project_latest();
    assert_eq!(m.u8(button.at() + 8), Ok(1));
    assert_eq!(m.i32(button.at() + GuiButton::FRAME), Ok(2));
    assert_eq!(m.u8(page.at() + PAGE_WAR_TAXES_INVERSE), Ok(0));
    assert!(war_taxes_projection_replacements() > before);
    publish(OTHER, false, 2);
    project_row(m, page.at());
    assert!(!balance_needs_rows(m, page.at(), 0));
    project_latest();
    assert_eq!(m.i32(button.at() + GuiButton::FRAME), Ok(2));
    publish(ACTOR, false, 3);
    root.set(GuiWindow::DEAD, &[1]);
    project_latest();
    assert_eq!(m.u8(page.at() + PAGE_WAR_TAXES_INVERSE), Ok(0));
    root.set(GuiWindow::DEAD, &[0]);
    image.u64(classes::BUTTON + GuiElement::FRAME, 0);
    project_latest();
    assert_eq!(m.i32(button.at() + GuiButton::FRAME), Ok(1));
    assert_eq!(m.u8(page.at() + PAGE_WAR_TAXES_INVERSE), Ok(1));
}

#[test]
fn pricing_observers_enqueue_recreation_seed_rows_and_balance_even_with_a_missing_label() {
    extern "C" fn value(_slider: usize) -> f32 {
        0.25
    }
    let _lock = test_publication_lock();
    register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    let m = image.memory();
    let table = Object::new(0x28).u64(0x20, value as *const () as usize as u64);
    let slider = Object::new(0xd0).points_to(0xc8, table);
    let page = Object::new(sliders::CORRUPTION_VALUE + 8)
        .u64(0, m.at(CLASS) as u64)
        .points_to(ROOT, Object::new(0x100).points_to(0, Object::new(0x80)).u8(GuiWindow::OPEN, 1))
        .points_to(sliders::LAND_SLIDER, slider);
    let idler = Object::new(InGameIdler::SELECTION + 8).vector(FIRST, &[page.at() as u64; 14]);
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    publish(ACTOR, false, 1);
    {
        let _pass = GuiPassGuard::enter(m, Some(idler.at()));
        let mut frame = HookFrame::new(&[page.at()]).returned(page.at());
        let mut call = Call::new(&mut frame, *m);
        recreated(&mut call);
        seeded(&mut call);
        rows_refreshed(&mut call);
        updating_balance(&mut call);
        rows_refreshed(&mut Call::new(&mut HookFrame::new(&[0]).faulted(), *m));
    }
    assert_eq!(bus.metrics().pending_ordered_inputs, 4);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected economy previews") };
    let reports = task.inputs.iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: reports, ..Default::default() });
    let sliders = EconomySliders { armies: Permille::new(250), ..Default::default() };
    let controls = EconomyControlSlots { land_slider: true, ..Default::default() };
    let actions: Vec<_> = task
        .inputs
        .iter()
        .map(|item| {
            let InputPayload::EconomyPreview(preview) = &item.payload else { panic!("unexpected command") };
            assert!(preview.any_country_page_open);
            assert_eq!(preview.selected_page, Some(crate::drawing::publication::CountryPageIndex::ECONOMY));
            preview.action
        })
        .collect();
    assert_eq!(
        actions,
        [
            EconomyPricingAction::PageRecreated,
            EconomyPricingAction::SeedFromCountrySettings { actor: ACTOR },
            EconomyPricingAction::RowRefresh { actor: ACTOR, sliders },
            EconomyPricingAction::BalanceUpdate { actor: ACTOR, sliders, controls },
        ]
    );
}
