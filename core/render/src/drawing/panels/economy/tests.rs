use super::*;
use crate::drawing::{
    panels::test_publication_lock,
    publication::{
        world_executor, EconomyControlSlots, EconomySliders, InputPayload, OrderedInputReport, Permille, Revision, SessionId, SimulationCompletion,
        SimulationWork, TicketOutcome, Viewer,
    },
};

use eu4_harmony_core_native::{
    hooks::HookFrame,
    objects::{campaign::Tag, InGameIdler},
    points::register_checked,
    test_image::{Image, Object},
};

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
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
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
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
