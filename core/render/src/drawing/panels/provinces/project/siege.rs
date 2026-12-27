use super::*;
use crate::drawing::interaction;
use eu4_harmony_core_world::domain::{provinces::SiegeArt, MapUnitId};

const ORDERS: [(&CStr, Action); 5] = [
    (c"assault_button", Action::Assault),
    (c"artillery_barrage_button", Action::Barrage),
    (c"naval_barrage_button", Action::NavalBarrage),
    (c"sorties_button", Action::Sortie),
    (c"merge_button", Action::MergeSiegeUnits),
];
const ART: [(SiegeArt, &[u8]); 7] = [
    (SiegeArt::Default, b"siege_default"),
    (SiegeArt::Native, b"siege_native"),
    (SiegeArt::Asian, b"siege_asian"),
    (SiegeArt::Muslim, b"siege_muslim"),
    (SiegeArt::Indian, b"siege_indian"),
    (SiegeArt::Polynesian, b"siege_polynesian"),
    (SiegeArt::African, b"siege_african"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::drawing::panels::provinces) enum SiegeDestination {
    Province(ProvinceId),
    Units(ProvinceId, Box<[MapUnitId]>),
}

impl SiegeDestination {
    pub(in crate::drawing::panels::provinces) fn open(&self, m: &Memory, idler: usize, live: Live, context: PublicationRoot) -> Result<ApplyOutcome> {
        if controllers::bypass() || controllers::live(m, idler, View::Siege)? != Some(live) {
            return Ok(ApplyOutcome::Handled);
        }
        let _pass = panels::GuiPassGuard::enter(m, Some(idler));
        panels::with_active_lease(|lease| {
            let p = lease.publication();
            if !p.root().same_context(&context) {
                return Ok(ApplyOutcome::Handled);
            }
            // The map's visible-unit list may be incomplete. Validate the
            // selection against the same siege demand used by the buttons.
            let Some(ResolvedDemand::Provinces(snapshot)) = DEMANDS.read(&View::Siege, lease) else { return Ok(ApplyOutcome::Handled) };
            let Snapshot::Page(page) = snapshot.as_ref() else { return Ok(ApplyOutcome::Handled) };
            match self {
                Self::Province(id) => {
                    if page.province != *id || p.provinces().province_controller_slot(*id).is_none() {
                        return Ok(ApplyOutcome::Handled);
                    }
                    m.write(idler + SHOW_SIEGE, &[0])?;
                    controllers::select_province_on_gui(m, idler, p, *id)?;
                }
                Self::Units(id, units) => {
                    if page.province != *id || units.is_empty() || *units != page.siege.attacker_units {
                        return Ok(ApplyOutcome::Handled);
                    }
                    close_all_on_gui(m, idler)?;
                    m.write(idler + SHOW_SIEGE, &[0])?;
                    interaction::select_map_units(p.root(), units);
                }
            }
            Ok(ApplyOutcome::Rebuild)
        })
        .unwrap_or(Ok(ApplyOutcome::Handled))
    }
}

// CSiegeView keeps its native listeners even on disabled buttons. Guard
// shortcuts and late signals while the first page for a new siege is in flight.
pub(in crate::drawing::panels::provinces) fn pending_siege(w: &WidgetPass, host: &mut Host) -> Result<()> {
    let root = host.live.root.addr();
    let mut wanted = BTreeMap::new();
    let other = [c"open_province_view", c"open_unit_view", c"attacker_shield", c"defender_shield"];
    for name in ORDERS.iter().map(|&(name, _)| name).chain(other) {
        if let Some(button) = w.button(root, name)? {
            wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Disabled);
        }
    }
    if let Some(close) = w.button(root, c"closebutton")? {
        wanted.insert(DisplayedObjectId::from_addr(close.0), Intent::Local(Local::Close));
    }
    host.bind(host.context.viewer.seen_as(), wanted, BTreeMap::new())
}

impl Pass<'_> {
    pub(super) fn siege_buttons(&mut self, root: usize) -> Result<()> {
        self.local(root, c"closebutton", Local::Close)?;
        let province = self.page.province;
        let units = &self.page.siege.attacker_units;
        for (name, field, target) in [
            (c"open_province_view", OpenSiegeProvince, Some(SiegeDestination::Province(province))),
            (c"open_unit_view", OpenSiegeUnits, (!units.is_empty()).then(|| SiegeDestination::Units(province, units.clone()))),
        ] {
            if let Some(button) = self.w.button(root, name)? {
                self.w.enabled(button, target.is_some())?;
                self.button_tip(button.0, field);
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), target.map_or(Intent::Disabled, Intent::LeaveSiege));
            }
        }
        for (name, action) in ORDERS {
            if let Some(button) = self.w.button(root, name)? {
                self.bind_choice(button, action, false)?;
                self.wanted.entry(DisplayedObjectId::from_addr(button.0)).or_insert(Intent::Disabled);
            }
        }
        Ok(())
    }

    pub(super) fn siege_art(&self, root: usize) -> Result<()> {
        let own = self.page.owner.index() == self.page.actor.index();
        self.icon(root, c"siege_bg", own, None)?;
        self.icon(root, c"siege_attacker_bg", !own, None)?;
        let siege = &self.page.siege;
        let mut windows = [0; ART.len()];
        for (slot, (_, name)) in windows.iter_mut().zip(ART) {
            *slot = self.child(root, name)?;
        }
        let active = active_window(siege.art, &windows);
        for window in windows {
            self.w.window(window, window == active)?;
        }
        if active != 0 {
            self.icon(active, c"siege_town", siege.town_frame.is_some(), siege.town_frame)?;
            self.icon(active, c"siege_town_no_walls", siege.town_frame.is_none(), None)?;
            self.icon(active, c"has_assault", siege.assault, None)?;
            self.icon(active, c"has_breach", siege.breach, None)?;
        }
        Ok(())
    }
}

fn active_window(art: SiegeArt, windows: &[usize; ART.len()]) -> usize {
    ART.iter().zip(windows).find_map(|(&(kind, _), &window)| (kind == art && window != 0).then_some(window)).unwrap_or(windows[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{self, world_executor, SessionId, Tag, Viewer, BUTTON};
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };
    use eu4_harmony_core_world::domain::MapUnitKind;

    #[test]
    fn prefer_the_regional_child_when_present() {
        let mut windows = [1, 2, 3, 4, 5, 6, 0];
        assert_eq!(active_window(SiegeArt::African, &windows), 1);
        windows[6] = 7;
        for ((art, _), id) in ART.into_iter().zip(windows) {
            assert_eq!(active_window(art, &windows), id);
        }
        assert_eq!(active_window(SiegeArt::Asian, &[0; 7]), 0);
    }

    #[test]
    fn every_siege_button_consumes_signals_until_its_own_page_arrives() {
        const BUTTONS: [&CStr; 10] = [
            c"closebutton",
            c"open_province_view",
            c"open_unit_view",
            c"merge_button",
            c"assault_button",
            c"artillery_barrage_button",
            c"naval_barrage_button",
            c"sorties_button",
            c"attacker_shield",
            c"defender_shield",
        ];
        extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: &mut usize) -> usize {
            let index = BUTTONS.iter().position(|&key| key == unsafe { CStr::from_ptr(name) });
            *out = index.map_or(0, |index| root + 16 * (index + 1));
            usize::from(index.is_some())
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        image.u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64).function(BUTTON.rva(), find as *const ());
        let window = Object::new(256).u64(0, m.at(classes::WINDOW) as u64);
        let actor = Tag(0x0100_0001_0041_5246);
        let context = world_executor().install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        let live = Live { owner: 42, root: HostWindowId::from_addr(window.at()), query: Query::selected(View::Siege, 43).unwrap() };
        let mut host = Host::new(live, context);
        let pass = WidgetPass::new(m, &|| true);
        pending_siege(&pass, &mut host).unwrap();
        let id = |index: usize| DisplayedObjectId::from_addr(window.at() + 16 * (index + 1));
        for i in 0..BUTTONS.len() {
            assert!(panels::actions::published(id(i)).is_some());
            assert_eq!(host.bindings.intent(id(i)), Some(&if i == 0 { Intent::Local(Local::Close) } else { Intent::Disabled }));
        }
        let unit = |id| MapUnitId { kind: MapUnitKind::Army, id };
        let mut select = |units| {
            let view = SiegeDestination::Units(ProvinceId::new(183).unwrap(), units);
            host.bind(actor, BTreeMap::from([(id(2), Intent::LeaveSiege(view))]), BTreeMap::new()).unwrap();
            panels::actions::published(id(2)).unwrap().lifetime()
        };
        let held = select(Box::new([unit(2), unit(3)]));
        assert_eq!(held, select(Box::new([unit(2), unit(3)])));
        assert_ne!(held, select(Box::new([unit(3)])));
        host.retire();
        assert!(panels::actions::published(id(2)).is_none());
    }
}
