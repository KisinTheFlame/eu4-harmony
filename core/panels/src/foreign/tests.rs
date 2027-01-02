use super::*;
use crate::publication::{Revision, SessionId, Viewer};

fn diplomacy(tag: Tag, tab: Tab, rivals: bool) -> Query {
    Query::Diplomacy { target: Target::new(tag), tab, rivals: rivals.then(|| Target::new(Tag::NONE)) }
}
#[test]
fn target_change_only_switches_between_the_two_default_tabs() {
    assert_eq!((0..3).map(|t| target_tab(t, true)).collect::<Vec<_>>(), [1, 1, 2]);
    assert_eq!((0..3).map(|t| target_tab(t, false)).collect::<Vec<_>>(), [0, 0, 2]);
}
#[test]
fn keys_separate_tabs_targets_tag_generations_and_subwindows() {
    let a = Tag(1);
    let b = Tag(1 | (1 << 48));
    let queries = [
        diplomacy(a, Tab::Actions, false),
        diplomacy(b, Tab::Actions, false),
        diplomacy(a, Tab::Opinions, false),
        diplomacy(a, Tab::Feedback, false),
        diplomacy(a, Tab::Feedback, true),
        Query::Diplomacy { target: Target::new(a), tab: Tab::Feedback, rivals: Some(Target::new(b)) },
        Query::Trade,
        Query::SubjectOptions { subject: Target::new(a), interaction: 5 },
        Query::SubjectOptions { subject: Target::new(b), interaction: 5 },
        Query::SubjectOptions { subject: Target::new(a), interaction: 6 },
        Query::Subjects { selected: None },
        Query::Subjects { selected: Some(Target::new(a)) },
        Query::Subjects { selected: Some(Target::new(b)) },
    ];
    let count = queries.len();
    assert_eq!(queries.map(key).into_iter().collect::<BTreeSet<_>>().len(), count);
}
#[test]
fn a_pinned_snapshot_cannot_follow_a_target_change() {
    let _guard = panels::test_publication_lock();
    let bus = panels::panel_bus();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let demands = PageDemands::new();
    let page = Page::Diplomacy;
    let a = key(diplomacy(Tag(2), Tab::Actions, false));
    let old = demands.request(page, root, a.clone()).unwrap();
    bus.publish_initial(Revision::new(1), |b| {
        b.insert_demand(a.clone(), ResolvedDemand::Foreign(Box::new(Snapshot::Empty)))?;
        Ok(())
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    assert!(demands.read(&page, &lease).is_some());
    assert_eq!(demands.request(page, root, a), Ok(old));
    assert_ne!(demands.request(page, root, key(diplomacy(Tag(3), Tab::Actions, false))).unwrap(), old);
    assert!(demands.read(&page, &lease).is_none());
}
#[test]
fn trade_opens_with_the_largest_power_first() {
    let mut trade = State::for_page(Page::Trade);
    assert_eq!(trade.sort.by, Sort::Power);
    assert!(!trade.sort.descending);
    trade.change(&Local::Sort(Sort::Power));
    assert!(trade.sort.descending);
    assert_eq!(State::for_page(Page::Subjects).sort.by, Sort::Name);
    assert_eq!(State::for_page(Page::Diplomacy).sort.by, Sort::Name);
}

#[test]
fn subjects_keep_direction_across_columns_and_close_popups_on_mode_change() {
    let mut state = State::for_page(Page::Subjects);
    assert!(state.sort.descending);
    state.change(&Local::Sort(Sort::Income));
    assert!(state.sort.descending);
    state.change(&Local::Sort(Sort::Income));
    state.change(&Local::Sort(Sort::Action));
    assert!(!state.sort.descending);
    state.change(&Local::Subject(Some(Tag(3))));
    state.change(&Local::Interaction(Some(4)));
    state.change(&Local::ToggleOverlord);
    assert!(state.overlord_mode && state.subject().is_none() && state.interaction.is_none());
    state.change(&Local::AllFocus(true));
    state.change(&Local::ToggleOverlord);
    assert!(!state.menu.is_open(Menu::Focus) && !state.overlord_mode);
}

#[test]
fn local_controls_toggle_and_close_mutually_exclusive_windows() {
    let mut s = State::default();
    s.change(&Local::Sort(Sort::Opinion));
    assert!(!s.sort.descending);
    s.change(&Local::Sort(Sort::Opinion));
    assert!(s.sort.descending);
    s.change(&Local::Filter(3));
    s.change(&Local::Category(17));
    assert!(s.expanded.contains(&17));
    s.change(&Local::Category(17));
    assert!(s.expanded.is_empty());
    s.change(&Local::Vassals(true));
    s.change(&Local::ReplaceRival(Tag(2), None));
    assert!(s.menu.is_open(Menu::Rivals) && !s.menu.is_open(Menu::Vassals));
    assert_eq!(s.replace_rival, Some(Tag(2)));
    s.change(&Local::Select(Tag(4)));
    assert!(!s.menu.is_open(Menu::Rivals) && s.replace_rival.is_none());
    s.change(&Local::Vassals(true));
    s.change(&Local::Select(Tag(5)));
    assert!(!s.menu.is_open(Menu::Vassals));
    assert_eq!(s.filter, 3);
    s.change(&Local::Subject(Some(Tag(3))));
    s.change(&Local::Interaction(Some(4)));
    s.change(&Local::Colonies(true));
    assert!(s.interaction.is_none());
    assert_eq!(s.subject(), None);
    assert!(s.menu.is_open(Menu::Colonies));
    s.change(&Local::Subject(Some(Tag(4))));
    assert_eq!(s.subject(), Some(Tag(4)));
    assert!(!s.menu.is_open(Menu::Colonies));
}

#[test]
fn closing_subjects_across_viewer_switch_retains_cached_window_metrics_for_same_host() {
    let _guard = panels::test_publication_lock();
    let mut root = panels::panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let m = Memory { base: 0 };
    let host = HostWindowId::from_addr(0x5000);
    let mut display = Display::default();
    display.attach(&m, Page::Subjects, host, root);
    display.metrics.incomes = [35_880, 0];
    display.metrics.efficiencies = [100, 200];
    display.state.change(&Local::Colonies(true));
    root.viewer = Viewer::Player(Tag(2));
    root.viewer_serial = root.viewer_serial.next();
    display.attach(&m, Page::Subjects, host, root);
    assert!(display.state.menu.is_closed());
    assert_eq!(display.metrics.incomes, [35_880, 0]);
    assert_eq!(display.metrics.efficiencies, [100, 200]);
    display.attach(&m, Page::Subjects, HostWindowId::from_addr(0x6000), root);
    assert_eq!(display.metrics.incomes, [0; 2]);
    assert_eq!(display.metrics.efficiencies, [0; 2]);
}
