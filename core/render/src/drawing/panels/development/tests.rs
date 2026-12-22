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
fn selection_persists_across_subwindow_toggles() {
    let mut state = Local::default();
    state.apply(Toggle::Select(7));
    assert!(state.open);
    state.apply(Toggle::Close);
    assert!(!state.open);
    state.apply(Toggle::Open);
    assert_eq!(state.institution, Some(7));
    state.apply(Toggle::Select(12));
    assert_eq!(state.institution, Some(12));
}

#[test]
fn destructive_choices_do_not_share_confirmation() {
    let mut local = Local::default();
    local.apply(Toggle::Confirm(Confirmation::Abandon(5)));
    assert!(local.armed(Confirmation::Abandon(5)));
    assert!(!local.armed(Confirmation::Abandon(6)));
    assert!(!local.armed(Confirmation::Bankruptcy));
    local.apply(Toggle::Open);
    assert!(!local.armed(Confirmation::Abandon(5)));
    local.apply(Toggle::Confirm(Confirmation::Bankruptcy));
    local.apply(Toggle::Close);
    assert!(!local.armed(Confirmation::Bankruptcy));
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
fn picker_replaces_its_own_binding_and_hiding_retires_the_result() {
    use crate::drawing::{
        panels::test_publication_lock,
        publication::{world_executor, Revision, SessionId, Viewer},
    };
    let _lock = test_publication_lock();
    let bus = world_executor();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let mut state = State { visible: true, root: 17, ..Default::default() };
    let kind = Page::Ideas;
    let query = key(kind.query(&state));
    let old = DEMANDS.request(kind, root, query.clone()).unwrap();
    bus.publish_initial(Revision::new(1), |b| {
        b.insert_demand(query.clone(), ResolvedDemand::Development(Box::new(Snapshot::Empty)))?;
        Ok(())
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    assert!(DEMANDS.read(&kind, &lease).is_some());
    state.local.apply(Toggle::Open);
    let picker = DEMANDS.request(kind, root, key(kind.query(&state))).unwrap();
    assert_ne!(old, picker);
    assert!(DEMANDS.read(&kind, &lease).is_none());
    state.hide(kind);
    assert!(!state.visible);
    assert_eq!(state.local, Local::default());
    assert!(DEMANDS.read(&kind, &lease).is_none());
    assert_ne!(DEMANDS.request(kind, root, query).unwrap(), old);
    DEMANDS.remove(&kind);
}
