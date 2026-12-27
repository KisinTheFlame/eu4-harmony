use super::*;
use eu4_harmony_core_domain::{provinces::SiegeArt, MapUnitId};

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
pub(in crate::provinces) enum SiegeDestination {
    Province(ProvinceId),
    Units(ProvinceId, Box<[MapUnitId]>),
}

impl SiegeDestination {
    pub(in crate::provinces) fn open(&self, m: &Memory, idler: usize, live: Live, context: PublicationRoot) -> Result<ApplyOutcome> {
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
                    crate::host().select_map_units(p.root(), units);
                }
            }
            Ok(ApplyOutcome::Rebuild)
        })
        .unwrap_or(Ok(ApplyOutcome::Handled))
    }
}

// CSiegeView keeps its native listeners even on disabled buttons. Guard
// shortcuts and late signals while the first page for a new siege is in flight.
pub(in crate::provinces) fn pending_siege(w: &WidgetPass, idler: usize, host: &mut Host) -> Result<()> {
    let mut scope = host.canvas.begin_pass(w, IdlerId::from_addr(idler))?;
    let other = [c"open_province_view", c"open_unit_view", c"attacker_shield", c"defender_shield"];
    for name in ORDERS.iter().map(|&(name, _)| name).chain(other) {
        scope.button(ButtonNode::new(name, Click::Bound(Intent::Disabled), TipSpec::Empty))?;
    }
    scope.button(ButtonNode::new(c"closebutton", Click::Bound(Intent::Local(Local::Close)), TipSpec::Empty))?;
    host.canvas.commit_bindings(actions::register(host.live, host.context, host.context.viewer.seen_as()))
}

impl Pass<'_, '_> {
    pub(super) fn siege_buttons(&mut self, root: usize) -> Result<()> {
        self.local(root, c"closebutton", Local::Close)?;
        let province = self.page.province;
        let units = &self.page.siege.attacker_units;
        for (name, field, target) in [
            (c"open_province_view", OpenSiegeProvince, Some(SiegeDestination::Province(province))),
            (c"open_unit_view", OpenSiegeUnits, (!units.is_empty()).then(|| SiegeDestination::Units(province, units.clone()))),
        ] {
            let click = Click::Action { enabled: target.is_some(), intent: target.map_or(Intent::Disabled, Intent::LeaveSiege) };
            self.scope.button(ButtonNode::new(name, click, explanation(self.page, field)))?;
        }
        for (name, action) in ORDERS {
            self.guarded(root, name, action, Visibility::Keep)?;
        }
        Ok(())
    }

    pub(super) fn siege_art(&mut self, root: usize) -> Result<()> {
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

impl Pass<'_, '_> {
    fn siege_shield(&mut self, root: usize, name: &CStr, tag: panels::Tag, rebel: Option<i32>, tip: Field) -> Result<()> {
        if let Some(index) = rebel {
            if let Some(button) = self.w.button(root, name)? {
                self.right_diplomacy(button.0, tag, false)?;
                self.w.enabled(button, true)?;
                self.w.set(button.0, SET_REBEL_FLAG, &[button.0, index as u32 as usize])?;
                self.w.set(button.0, GuiElement::INDEX, &[button.0, index as u32 as usize])?;
                self.w.set(button.0, SHOW_REBEL_FLAG, &[button.0])?;
                self.w.visible(button.0, true)?;
                self.scope.button_at(button, ButtonNode::new(name, Click::Bound(Intent::Disabled), TipSpec::Empty), |_, _| Ok(()))?;
                self.button_tip(button.0, tip);
            }
            return Ok(());
        }
        self.diplomatic_shield(root, name, tag)?;
        if let Some(button) = self.w.button(root, name)? {
            self.scope.fallback_binding(DisplayedObjectId::from_addr(button.0), Intent::Disabled);
            if self.w.m.u8(button.0 + GuiElement::VISIBLE)? != 0 {
                self.button_tip(button.0, tip);
            }
        }
        Ok(())
    }
    pub(super) fn siege(&mut self, root: usize) -> Result<()> {
        self.siege_art(root)?;
        self.siege_buttons(root)?;
        self.siege_timer(root)?;
        self.values(
            root,
            &[
                (c"label_siegename", Name),
                (c"fort_def_value", FortDefense),
                (c"regiments_needed", RegimentsNeeded),
                (c"attacker_unit1_value", AttackerInfantry),
                (c"attacker_unit2_value", AttackerCavalry),
                (c"attacker_unit3_value", AttackerArtillery),
                (c"attacker_attrition_value", AttackerAttrition),
                (c"attacker_morale_text", MoraleLabel),
                (c"defender_morale_text", MoraleLabel),
            ],
        )?;
        self.siege_shield(root, c"attacker_shield", self.page.attacker.unwrap_or_default(), self.page.siege.attacker_rebel_shield, AttackerName)?;
        self.siege_shield(root, c"defender_shield", self.page.controller, self.page.siege.defender_rebel_shield, DefenderName)?;
        for (name, percent) in [(c"attacker_morale", self.page.siege.attacker_morale), (c"defender_morale", self.page.siege.defender_morale)] {
            self.scope.image(IconNode::new(name, TipSpec::Empty).progress(Some(i32::from(percent))))?;
        }
        for (name, frame) in [(c"unit_type_1", 1), (c"unit_type_2", 2), (c"unit_type_3", 3), (c"defender_status", self.page.siege.defender_status)] {
            self.scope.image(IconNode::new(name, TipSpec::Empty).frame(Some(frame)))?;
        }
        for (name, field) in [
            (c"fort_def_icon", FortDefense),
            (c"fort_icon", Fort),
            (c"siege_chance_icon", Chance),
            (c"modifier_leader_icon", Leader),
            (c"modifier_art_icon", Artillery),
            (c"modifier_breach_icon", Breach),
            (c"modifier_noblockade_icon", Blockade),
            (c"modifier_fort_icon", FortPenalty),
            (c"modifier_progress_icon", Progress),
            (c"modifier_roll_icon", Roll),
            (c"unit_type_1", AttackerInfantry),
            (c"unit_type_2", AttackerCavalry),
            (c"unit_type_3", AttackerArtillery),
        ] {
            self.icon_tip(root, name, field)?
        }
        self.values(
            root,
            &[
                (c"garrison_value", Garrison),
                (c"wall_size", Fort),
                (c"siege_chance_value", Chance),
                (c"modifier_breach_value", Breach),
                (c"modifier_art_value", Artillery),
                (c"modifier_noblockade_value", Blockade),
                (c"modifier_fort_value", FortPenalty),
                (c"modifier_leader_value", Leader),
                (c"modifier_progress_value", Progress),
                (c"modifier_roll_value", Roll),
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::{self, panel_bus, SessionId, Tag, Viewer, BUTTON};
    use eu4_harmony_core_domain::MapUnitKind;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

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
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1)
            .u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64)
            .function(BUTTON.rva(), find as *const ());
        let window = Object::new(256).u64(0, m.at(classes::WINDOW) as u64);
        let actor = Tag(0x0100_0001_0041_5246);
        let context = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
        let live = Live { owner: 42, root: HostWindowId::from_addr(window.at()), query: Query::selected(View::Siege, 43).unwrap() };
        let mut host = Host::new(m, live, context);
        let pass = WidgetPass::new(m, &|| true);
        pending_siege(&pass, 1, &mut host).unwrap();
        let id = |index: usize| DisplayedObjectId::from_addr(window.at() + 16 * (index + 1));
        for i in 0..BUTTONS.len() {
            assert!(panels::actions::published(id(i)).is_some());
            assert_eq!(host.canvas.intent(id(i)), Some(&if i == 0 { Intent::Local(Local::Close) } else { Intent::Disabled }));
        }
        let unit = |id| MapUnitId { kind: MapUnitKind::Army, id };
        let mut select = |units| {
            let view = SiegeDestination::Units(ProvinceId::new(183).unwrap(), units);
            host.canvas
                .begin_pass(&pass, IdlerId::from_addr(1))
                .unwrap()
                .button(ButtonNode::new(c"open_unit_view", Click::Bound(Intent::LeaveSiege(view)), TipSpec::Empty))
                .unwrap();
            host.canvas.commit_bindings(actions::register(live, context, actor)).unwrap();
            panels::actions::published(id(2)).unwrap().lifetime()
        };
        let held = select(Box::new([unit(2), unit(3)]));
        assert_eq!(held, select(Box::new([unit(2), unit(3)])));
        assert_ne!(held, select(Box::new([unit(3)])));
        host.discard();
        assert!(panels::actions::published(id(2)).is_none());
    }
}
