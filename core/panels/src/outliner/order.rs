//! The order belongs to the world, independently of the currently attached list.
use super::*;

thread_local! {
    static HISTORY: RefCell<Option<History>> = const { RefCell::new(None) };
}

pub(super) fn reset() {
    HISTORY.take();
}

// DETACH invalidates native entries and presses, but the game's buckets
// keep their order across viewers until the world is replaced.
struct History {
    root: PublicationRoot,
    headers: Vec<OutlinerCategory>,
    estates: Vec<Identity>,
}

impl History {
    fn next(root: PublicationRoot, enabled: Vec<OutlinerCategory>, estate_ids: &[Identity], relink: bool) -> Self {
        HISTORY.with_borrow(|history| {
            let old = if relink { None } else { history.as_ref().filter(|h| h.root.incarnation == root.incarnation) };
            let (headers, estates) = match old {
                Some(h) => {
                    let switched = h.root.viewer != root.viewer;
                    let keep_estates = enabled.contains(&OutlinerCategory::Estates)
                        && (!switched || (!h.estates.is_empty() && estate_ids.iter().any(|id| h.estates.contains(id))));
                    let estates = if keep_estates { h.estates.clone() } else { Vec::new() };
                    (display_order(&enabled, h.headers.clone(), switched, keep_estates), estates)
                }
                None => (display_order(&enabled, Vec::new(), false, false), Vec::new()),
            };
            Self { root, headers, estates }
        })
    }
}

pub(super) fn project(m: &Memory, owner: usize, list: usize, manager: usize, p: &Publication) -> Result<()> {
    let mut wanted = Vec::new();
    let mut history = None;
    if let Some(out) = p.outliner.as_deref() {
        let relink = RELINK_PENDING.take();
        let mut enabled = Vec::new();
        for i in 0..0x1a {
            let at = owner + i * 0x28;
            if m.u8(at + 0x39)? == 0 {
                continue;
            }
            let id = m.u8(at + 0x18)?;
            let Some(&category) = CATEGORIES.iter().find(|&&c| c as u8 == id) else {
                continue;
            };
            if !out.get(category).rows.is_empty() && !enabled.contains(&category) {
                enabled.push(category);
            }
        }
        let estate_ids: Vec<Identity> = out.get(OutlinerCategory::Estates).rows.iter().map(|r| Identity::Item(r.key)).collect();
        let mut next = History::next(p.root(), enabled, &estate_ids, relink);
        let previous = std::mem::take(&mut next.estates);
        for &category in &next.headers {
            let bucket = out.get(category);
            wanted.push(Desired { position: 0, identity: Identity::Header(category), title: &bucket.title, row: None });
            let start = wanted.len();
            for (position, row) in bucket.rows.iter().enumerate() {
                wanted.push(Desired { position, identity: Identity::Item(row.key), title: &row.label, row: Some(row) });
            }
            if category == OutlinerCategory::Estates {
                retain_estates(&previous, &mut wanted[start..]);
                next.estates.extend(wanted[start..].iter().map(|row| row.identity));
            }
        }
        history = Some(next);
    } else if p.root().viewer.acting_country().is_none() {
        // An observer without a country has no published outliner. A missing
        // capture for a player, however, must not discard the last order.
        let relink = RELINK_PENDING.take();
        history = Some(History::next(p.root(), Vec::new(), &[], relink));
    }
    rows::apply(m, owner, list, manager, p.root(), wanted)?;
    if history.is_some() {
        HISTORY.set(history);
    }
    Ok(())
}

// Changing only the localized name updates the text in place. A membership
// change triggers a new sort. Keep the publication index for live hit tests.
fn retain_estates(previous: &[Identity], wanted: &mut [Desired<'_>]) {
    if previous.len() != wanted.len() || previous.iter().zip(wanted.iter()).all(|(old, row)| *old == row.identity) {
        return;
    }
    let slots: HashMap<_, _> = previous.iter().copied().enumerate().map(|(i, id)| (id, i)).collect();
    if wanted.iter().all(|row| slots.contains_key(&row.identity)) {
        wanted.sort_by_key(|row| slots[&row.identity]);
    }
}

// The regular refresh short-circuits on the first changed province bucket.
// It then processes the country buckets in the same pass. Later passes
// append each newly populated bucket after the existing headers. A full
// rebuild (`0x12905f0` -> `0x1290aa0` -> `0x128cd30`) empties all buckets
// first and then runs the regular refresh from an empty header list.
fn display_order(enabled: &[OutlinerCategory], mut previous: Vec<OutlinerCategory>, switched: bool, keep_estates: bool) -> Vec<OutlinerCategory> {
    use OutlinerCategory::*;
    const PROVINCE_PASS: &[OutlinerCategory] = &[
        Provinces,
        Sieges,
        EnemySieges,
        Combats,
        NavalCombat,
        ArmyRecruitments,
        NavyRecruitments,
        Colonies,
        ColonistsEnroute,
        BuildingConstructions,
        MissionaryConstructions,
        CultureConstructions,
        CoreConstructions,
        CentralizeState,
        GreatProjects,
    ];
    let first_change = PROVINCE_PASS.iter().find(|c| previous.contains(c) != enabled.contains(c)).copied();
    previous.retain(|c| enabled.contains(c) && (!switched || (*c == Estates && keep_estates)));
    for c in first_change.into_iter().chain(enabled.iter().copied().filter(|c| !PROVINCE_PASS.contains(c))).chain(PROVINCE_PASS.iter().copied()) {
        if enabled.contains(&c) && !previous.contains(&c) {
            previous.push(c);
        }
    }
    previous
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_domain::outliner::Target;
    #[test]
    fn detaching_rows_keeps_header_order_only_within_the_same_world() {
        use crate::panels::{self, SessionId, Viewer};
        use eu4_harmony_core_native::{
            objects::campaign::Tag,
            points::register_checked,
            test_image::{Image, Object},
        };
        use OutlinerCategory::*;

        extern "C" fn clear(_: usize) {}
        let _guard = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        image.function(functions::LIST_CLEAR.rva(), clear as *const ());
        let list = Object::new(8);
        let player = |index: u64| Viewer::Player(Tag(0x0100_0000_0000_0000 | (index << 32)));
        let root = panel_bus().install_world(true, SessionId::FIRST, player(1)).unwrap().root();
        let estate = |id| Identity::Item(OutlinerRowKey { category: Estates, target: Target::Estate(id) });
        let project = |viewer, enabled: &[OutlinerCategory], estates: &[Identity]| {
            let root = PublicationRoot { viewer, ..root };
            let mut next = History::next(root, enabled.to_vec(), estates, false);
            let order = next.headers.clone();
            if enabled.contains(&Estates) {
                next.estates = estates.to_vec();
            }
            HISTORY.set(Some(next));
            OWNED.store(list.at(), Ordering::Release);
            DISPLAY.set(Display { root: Some(root), list: list.at(), entries: Vec::new() });
            order
        };
        let detach = || {
            assert!(retire(image.memory(), list.at()).unwrap());
            assert!(DISPLAY.with_borrow(|display| display.root.is_none()));
        };
        let shared = [estate(1)];
        let england = [DiplomacyConstructions, MerchantConstructions, Armies, Navies, Estates];
        assert_eq!(project(player(1), &england, &shared), england);
        detach();
        let aztec = [DiplomacyConstructions, MerchantConstructions, Armies, Estates];
        assert_eq!(project(player(2), &aztec, &shared), [Estates, DiplomacyConstructions, MerchantConstructions, Armies]);
        detach();
        let same_world_tag_switch = PublicationRoot { session: root.session.next(), viewer: player(1), ..root };
        assert_eq!(
            History::next(same_world_tag_switch, england.to_vec(), &shared, false).headers,
            [Estates, DiplomacyConstructions, MerchantConstructions, Armies, Navies]
        );
        assert_eq!(History::next(same_world_tag_switch, england.to_vec(), &[estate(9)], false).headers, england);
        let new_world = PublicationRoot { session: root.session.next(), incarnation: root.incarnation.next(), ..root };
        assert_eq!(History::next(new_world, england.to_vec(), &shared, false).headers, england);
        super::super::reset();
        assert!(HISTORY.with_borrow(Option::is_none));
        let observer = Viewer::Observe { session_sender: Tag::NONE, country_in_view: None };
        assert!(project(observer, &[], &[]).is_empty());
        let castile = [Sieges, ColonistsEnroute, BuildingConstructions, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, Estates];
        assert_eq!(
            project(player(3), &castile, &shared),
            [Sieges, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Estates, Colonies, ColonistsEnroute, BuildingConstructions]
        );
        detach();
        assert_eq!(
            project(player(4), &castile[1..], &shared),
            [Estates, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, ColonistsEnroute, BuildingConstructions]
        );
        detach();
        super::super::reset();
    }

    #[test]
    fn initial_refresh_and_country_switches_preserve_native_header_order() {
        use OutlinerCategory::*;
        let england = [DiplomacyConstructions, MerchantConstructions, Armies, Navies, Estates];
        assert_eq!(display_order(&england, vec![], false, false), england);
        let aztec = [DiplomacyConstructions, MerchantConstructions, Armies, Estates];
        assert_eq!(display_order(&aztec, england.to_vec(), true, true), [Estates, DiplomacyConstructions, MerchantConstructions, Armies]);
        assert_eq!(display_order(&aztec, england.to_vec(), true, false), [DiplomacyConstructions, MerchantConstructions, Armies, Estates]);
        let late = [
            Sieges,
            EnemySieges,
            ArmyRecruitments,
            ColonistsEnroute,
            CoreConstructions,
            DiplomacyConstructions,
            MerchantConstructions,
            Armies,
            Navies,
            Colonies,
            RebelFactions,
            Estates,
            CentralizeState,
        ];
        assert_eq!(
            display_order(&late, vec![], false, false),
            [
                Sieges,
                DiplomacyConstructions,
                MerchantConstructions,
                Armies,
                Navies,
                RebelFactions,
                Estates,
                EnemySieges,
                ArmyRecruitments,
                Colonies,
                ColonistsEnroute,
                CoreConstructions,
                CentralizeState
            ]
        );
        let spain = [
            Sieges,
            ColonistsEnroute,
            BuildingConstructions,
            DiplomacyConstructions,
            MerchantConstructions,
            Armies,
            Navies,
            Colonies,
            RebelFactions,
            SubjectsRebelFactions,
            Estates,
            GreatProjects,
        ];
        let initial = display_order(&spain, vec![], false, false);
        assert_eq!(
            initial,
            [
                Sieges,
                DiplomacyConstructions,
                MerchantConstructions,
                Armies,
                Navies,
                RebelFactions,
                SubjectsRebelFactions,
                Estates,
                Colonies,
                ColonistsEnroute,
                BuildingConstructions,
                GreatProjects
            ]
        );
        let sweden = [ColonistsEnroute, BuildingConstructions, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, Estates];
        let next = display_order(&sweden, initial, true, true);
        assert_eq!(next, [Estates, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, ColonistsEnroute, BuildingConstructions]);
        assert!(display_order(&[], next, true, false).is_empty());
    }

    #[test]
    fn renaming_an_estate_preserves_its_slot_and_publication_index() {
        let estate = |id| Identity::Item(OutlinerRowKey { category: OutlinerCategory::Estates, target: Target::Estate(id) });
        let title = GameText::empty();
        let mut wanted = [(2, 0), (1, 1)].map(|(id, position)| Desired { identity: estate(id), position, title: &title, row: None });
        retain_estates(&[estate(1), estate(3)], &mut wanted);
        assert_eq!(wanted[0].position, 0);
        retain_estates(&[estate(1), estate(2)], &mut wanted);
        assert_eq!(wanted[0].identity, estate(1));
        assert_eq!(wanted[0].position, 1);
    }

    #[test]
    fn switching_country_sessions_within_one_world_retains_only_estates() {
        use crate::{
            panels::{SessionId, Viewer},
            publication::{Revision, ViewerSerial, WorldIncarnation},
        };
        use eu4_harmony_core_native::objects::campaign::Tag;
        use OutlinerCategory::*;
        super::super::reset();
        let root = |session, world, tag| PublicationRoot {
            session: SessionId::new(session).unwrap(),
            incarnation: WorldIncarnation::new(world),
            viewer: Viewer::Player(Tag(tag)),
            viewer_serial: ViewerSerial::new(session),
            revision: Revision::new(1),
        };
        let estate = |id| Identity::Item(OutlinerRowKey { category: Estates, target: Target::Estate(id) });
        let mut first = History::next(root(2, 5, 1), vec![Estates, Armies, Navies], &[estate(2), estate(1), estate(0)], false);
        assert_eq!(first.headers, vec![Estates, Armies, Navies]);
        first.estates = vec![estate(2), estate(1), estate(0)];
        HISTORY.set(Some(first));

        let switched = History::next(root(3, 5, 2), vec![Armies, DiplomacyConstructions, Estates], &[estate(1)], false);
        assert_eq!(switched.headers, vec![Estates, Armies, DiplomacyConstructions]);
        assert_eq!(switched.estates, vec![estate(2), estate(1), estate(0)]);
        HISTORY.set(Some(switched));

        let observed = History::next(
            PublicationRoot { viewer: Viewer::Observe { session_sender: Tag::NONE, country_in_view: None }, ..root(4, 5, 0) },
            Vec::new(),
            &[],
            false,
        );
        assert!(observed.headers.is_empty());
        assert!(observed.estates.is_empty());
        HISTORY.set(Some(observed));

        let after_observe = History::next(root(5, 5, 3), vec![Armies, Estates], &[estate(1)], false);
        assert_eq!(after_observe.headers, vec![Armies, Estates]);
        assert!(after_observe.estates.is_empty());
        HISTORY.set(Some(after_observe));

        let fresh = History::next(root(6, 6, 3), vec![Armies, Estates], &[estate(1)], false);
        assert_eq!(fresh.headers, vec![Armies, Estates]);

        // `0x12905f0` empties all 26 buckets before calling `0x1290aa0` and
        // jumping to `0x128cd30`, so a relink rebuilds from an empty header
        // list via `display_order` rather than raw configuration slot order.
        let spain = vec![ColonistsEnroute, BuildingConstructions, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Colonies, Estates];
        let relinked = History::next(root(7, 6, 4), spain, &[estate(1)], true);
        assert_eq!(
            relinked.headers,
            vec![Colonies, DiplomacyConstructions, MerchantConstructions, Armies, Navies, Estates, ColonistsEnroute, BuildingConstructions]
        );
        super::super::reset();
    }
}
