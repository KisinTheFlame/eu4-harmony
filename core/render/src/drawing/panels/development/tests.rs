use super::*;
use eu4_harmony_core_world::economy::{EconomySliders, Permille};
use std::collections::BTreeSet;

#[test]
fn each_pricing_input_and_picker_has_its_own_demand() {
    let mut keys = BTreeSet::new();
    for q in [Query::Empty, Query::Technology, Query::Ideas { picker: false }, Query::Ideas { picker: true }, Query::Economy { preview: None }] {
        assert!(keys.insert(key(q)));
    }
    let s = EconomySliders::default();
    let v = Permille::new(1);
    for values in [
        s,
        EconomySliders { armies: v, ..s },
        EconomySliders { fleets: v, ..s },
        EconomySliders { colonies: v, ..s },
        EconomySliders { corruption: v, ..s },
        EconomySliders { missionaries: v, ..s },
    ] {
        assert!(keys.insert(key(Query::Economy { preview: Some(values.into()) })));
    }
}
#[test]
fn opening_the_picker_changes_only_its_own_query() {
    let mut page = State::default();
    assert_eq!(Page::Ideas.query(&page), Query::Ideas { picker: false });
    page.local.apply(Toggle::Open);
    assert_eq!(Page::Ideas.query(&page), Query::Ideas { picker: true });
    assert_eq!(Page::Technology.query(&page), Query::Technology);
    page.local.apply(Toggle::Close);
    assert_eq!(Page::Ideas.query(&page), Query::Ideas { picker: false });
}
#[test]
fn reopen_resets_institution_selection() {
    let mut state = Local::default();
    state.apply(Toggle::Select(7));
    assert!(state.open);
    state.apply(Toggle::Close);
    assert!(!state.open);
    state.apply(Toggle::Open);
    assert_eq!(state.institution, None);
    state.apply(Toggle::Select(12));
    assert_eq!(state.institution, Some(12));
}

#[test]
fn only_the_open_selected_institution_can_read_the_published_tooltips() {
    use crate::drawing::{
        panels::test_publication_lock,
        publication::{world_executor, Revision, SessionId, Viewer},
    };
    let _lock = test_publication_lock();
    let bus = world_executor();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let mut page = State { visible: true, root: 19, ..Default::default() };
    page.local.apply(Toggle::Select(3));
    let base = key(Query::Technology);
    let detail = key(Query::Institution { index: 3 });
    DEMANDS.request(Page::Technology, root, base.clone()).unwrap();
    page.detail.request((), root, detail.clone()).unwrap();
    let tips = InstitutionTips { origin: super::super::GameText::from_bytes(b"3").unwrap(), ..Default::default() };
    bus.publish_initial(Revision::new(1), |b| {
        b.insert_demand(base, ResolvedDemand::Development(Box::new(Snapshot::Empty)))?;
        b.insert_demand(detail, ResolvedDemand::Development(Box::new(Snapshot::Institution(Box::new(tips.clone())))))?;
        Ok(())
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    assert!(page.answer(Page::Technology, &lease).unwrap().is_some());
    assert_eq!(page.institution_tips(3, &lease).unwrap(), Some(&tips));
    page.local.apply(Toggle::Select(5));
    assert!(page.institution_tips(5, &lease).unwrap().is_none());
    assert!(page.detail.awaiting_publication(&(), &lease));
    page.local.apply(Toggle::Close);
    assert!(page.answer(Page::Technology, &lease).unwrap().is_some());
    assert!(!page.detail.awaiting_publication(&(), &lease));
    page.hide();
    DEMANDS.remove(&Page::Technology);
}

#[test]
fn shift_selects_the_matching_order_and_description_at_release() {
    use eu4_harmony_core_world::economy::GameText;
    let question = |count| Question {
        command: Command::Debase(count),
        text: ConfirmPrompt { title: GameText::empty(), body: GameText::from_bytes(count.to_string()).unwrap() },
    };
    let choices = Questions { ordinary: question(1), shifted: Some(question(5)) };
    assert_eq!(choices.select(false), &question(1));
    assert_eq!(choices.select(true), &question(5));
    let ordinary = Questions { shifted: None, ..choices };
    assert_eq!(ordinary.select(true), &question(1));
}

#[test]
fn local_economy_open_prices_rows_before_balance_and_does_not_feed_back() {
    let actor = Tag(1);
    let sample = Sample { sliders: EconomySliders::default(), controls: EconomyControlSlots::default() };
    assert_eq!(
        sample.projection(actor, None).collect::<Vec<_>>(),
        [
            EconomyPricingAction::RowRefresh { actor, sliders: sample.sliders },
            EconomyPricingAction::BalanceUpdate { actor, sliders: sample.sliders, controls: sample.controls }
        ]
    );
    assert!(sample.projection(actor, Some(sample)).next().is_none());
    let changed = Sample { sliders: EconomySliders { armies: Permille::new(250), ..sample.sliders }, ..sample };
    assert_eq!(
        changed.projection(actor, Some(sample)).collect::<Vec<_>>(),
        [EconomyPricingAction::BalanceUpdate { actor, sliders: changed.sliders, controls: sample.controls }]
    );
    let missing = Sample { controls: EconomyControlSlots { land_slider: true, ..sample.controls }, ..sample };
    assert_eq!(missing.projection(actor, Some(sample)).count(), 1);
}

#[test]
fn a_drag_and_a_picker_keep_the_base_page_on_a_frozen_publication() {
    use crate::drawing::{
        panels::test_publication_lock,
        publication::{world_executor, Revision, SessionId, Viewer},
    };
    let _lock = test_publication_lock();
    let bus = world_executor();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let mut ideas = State { visible: true, root: 17, ..Default::default() };
    let mut budget = State { visible: true, root: 18, ..Default::default() };
    let pages = [(Page::Ideas, key(Page::Ideas.query(&ideas))), (Page::Economy, key(Page::Economy.query(&budget)))];
    let bindings = pages.each_ref().map(|(kind, q)| DEMANDS.request(*kind, root, q.clone()).unwrap());
    bus.publish_initial(Revision::new(1), |b| {
        for (_, q) in &pages {
            b.insert_demand(q.clone(), ResolvedDemand::Development(Box::new(Snapshot::Empty)))?;
        }
        Ok(())
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    ideas.local.apply(Toggle::Open);
    assert!(ideas.answer(Page::Ideas, &lease).unwrap().is_none());
    budget.preview = Some(EconomySliders { armies: Permille::new(250), ..Default::default() }.into());
    assert!(budget.answer(Page::Economy, &lease).unwrap().is_some());
    ideas.hide();
    budget.hide();
    assert_eq!(ideas.local, Local::default());
    assert!(budget.preview.is_some());
    budget.preview = None; // The commit caught up with the thumb position.
    assert!(ideas.answer(Page::Ideas, &lease).unwrap().is_some());
    assert!(budget.answer(Page::Economy, &lease).unwrap().is_some());
    for ((kind, q), binding) in pages.into_iter().zip(bindings) {
        assert_eq!(DEMANDS.request(kind, root, q).unwrap(), binding);
        DEMANDS.remove(&kind);
    }
}
