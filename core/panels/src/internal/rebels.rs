//! The faction dialog's action list mixes four fixed rows with three kinds
//! of per-province rows. Keep the template in the row identity across updates.
use super::*;
use crate::publication::OrderedCommand;
use eu4_harmony_core_domain::internal::{
    rebels::{Action as RebelAction, Details, Kind},
    Faction,
};
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::functions::TEXT_SET, GuiElement, GuiTextBox, GuiTextRenderer},
    points::GameFunction,
};
use panels::bindings;

const SET_SIZE: usize = 0x160;
const VARIABLE_ROWS: GameFunction<1> = GameFunction::at(0x8365d0);
const RECALCULATE: GameFunction<1> = GameFunction::at(0x1532680);
const REBEL_FLAG: GameFunction<6> = GameFunction::at(0x10b42f0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf9b379, "48 8b 70 58", "Shield helper for a faction").uses(&[scripted::IDLER_SHIELD_HELPER]),
        Point::keep(0xf9b483, "e8 68 8e 11 00", "Rebel flag in the handling dialog").uses(const { &[REBEL_FLAG.rva()] }),
        Point::keep(REBEL_FLAG, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "Clear the previous country's shield pattern when switching to a rebel flag"),
        Point::keep(0x10b432d, "41 ff 92 30 01 00 00", "Set the rebel atlas index").uses(&[panels::provinces::SET_REBEL_FLAG]),
        Point::keep(0x10b42bc, "ff 90 00 03 00 00", "Reveal the faction shield").uses(&[panels::provinces::SHOW_REBEL_FLAG]),
        Point::keep(0xf9c84c, "e8 7f 9d 89 ff", "Demand rows can have different heights").uses(const { &[VARIABLE_ROWS.rva()] }),
        Point::keep(VARIABLE_ROWS, "40 53 48 83 ec 30 48 8b d9 c6 81 7c 02 00 00 01", "Enable variable heights and initialize the scrollbar"),
        Point::keep(RECALCULATE, "40 57 41 56 48 83 ec 38 80 b9 7c 02 00 00 00", "Recalculate the list capacity and lay out the wrapped rows"),
        Point::keep(0xf9c971, "41 b0 01 48 8b c8 e8 14 e4 58 00", "Fit the full demand to the text box"),
        Point::keep(0xf9c97f, "48 8b 81 60 01 00 00", "Resize a demand row").uses(&[SET_SIZE]),
        Point::method(classes::WINDOW, SET_SIZE, 0x154a4e0, "Set the window size without resizing its children"),
        Point::keep(0xf9c98d, "4c 8b 81 58 01 00 00", "Keep the demand row's width").uses(&[GuiWindow::GET_SIZE]),
        Point::keep(0xf9c9a0, "48 8b 87 18 01 00 00", "Demand text renderer").uses(&[GuiTextBox::RENDERER]),
        Point::keep(0xf9c9b0, "8b 80 3c 02 00 00", "Height of the wrapped demand").uses(&[GuiTextRenderer::HEIGHT]),
    ]
}

fn template(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::AcceptDemands => b"cv_governmentrebels_handlerebels_acceptdemands",
        Kind::Stability => b"cv_governmentrebels_handlerebels_stability",
        Kind::HarshTreatment => b"cv_governmentrebels_handlerebels_harshtreatments",
        Kind::ProvokeRevolt => b"cv_governmentrebels_handlerebels_provokerevolt",
        Kind::BuildCore => b"cv_governmentrebels_handlerebels_buildcore",
        Kind::SendMissionary => b"cv_governmentrebels_handlerebels_sendmissionary",
        Kind::ChangeCulture => b"cv_governmentrebels_handlerebels_changeculture",
    }
}

fn action_key(kind: Kind, province: Option<ProvinceId>) -> u64 {
    ((kind as u64) << 32) | u64::from(province.map_or(0, ProvinceId::get))
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Resolve {
    command: Command,
    prompt: Option<ConfirmPrompt>,
}

// Only these actions return to the faction list. Canceling a prompt leaves
// the dialog intact, as does a refusal to admit the order.
impl Resolve {
    pub(super) fn register(self, button: bindings::Button, root: PublicationRoot, actor: Tag) -> Result<bindings::Registration> {
        let command = DomainCommand::Internal(self.command);
        if let Some(prompt) = self.prompt {
            return button.confirm(root, actor, command, prompt, Some(close_dialog));
        }
        button.local(move |m, idler| {
            let order = OrderedCommand::Domain { actor: Some(actor), command: command.clone() };
            panels::map_prompts::submit(root, [order]).map_err(|error| format!("rebel order refused: {error:?}"))?;
            close_dialog(m, idler.addr());
            Ok(ApplyOutcome::Rebuild)
        })
    }
}

fn close_dialog(_: &Memory, _: usize) {
    VISITED.with_borrow_mut(|pages| {
        if let Some(state) = pages.get_mut(&10) {
            if matches!(state.selection.popup.current(), Some(Local::Rebel(_))) {
                state.selection.apply(Local::Back);
                state.canvas.clear_bindings();
                panels::pass::invalidate_projection();
                crate::host().bump_gui_reuse_epoch();
            }
        }
    });
}

fn intent(item: &RebelAction) -> Option<Action> {
    let command = item.choice.command.clone()?;
    Some(match item.kind {
        Kind::AcceptDemands | Kind::Stability | Kind::BuildCore => Action::ResolveRebel(Resolve { command, prompt: None }),
        Kind::ProvokeRevolt => Action::ResolveRebel(Resolve { command, prompt: Some(item.confirmation.clone()?) }),
        Kind::HarshTreatment => Action::Confirm(command, item.confirmation.clone()?, None),
        Kind::SendMissionary | Kind::ChangeCulture => Action::Post(command),
    })
}

// The usual text setter clips to the template's height. A nonzero third
// argument lets the renderer measure the complete text at the mod's width.
fn fit_demand(w: &WidgetPass, row: usize, label: panels::widgets::Label, line: &GameText) -> Result<bool> {
    let renderer = w.m.ptr(label.0 + GuiTextBox::RENDERER)?;
    if renderer == 0 {
        return Ok(false);
    }
    game_string::with_string(w.m, line.as_bytes(), |at| {
        w.check()?;
        TEXT_SET.call(w.m, [label.0, at, 1])
    })?;
    w.check()?;
    w.changed.set(true);
    let height = w.m.i32(renderer + GuiTextRenderer::HEIGHT)?;
    let mut size = [0i32; 2];
    w.call(row, GuiWindow::GET_SIZE, &[row, size.as_mut_ptr() as usize])?;
    if size[1] == height {
        return Ok(false);
    }
    size[1] = height;
    w.set(row, SET_SIZE, &[row, size.as_ptr() as usize, 0])?;
    Ok(true)
}

fn diplomacy(tag: Tag) -> Click<Action> {
    if tag.normal() {
        Click::Action { enabled: true, intent: Action::Diplomacy(tag) }
    } else {
        Click::Decorative { enabled: true }
    }
}
impl View<'_, '_> {
    fn rebel_shield(&mut self, d: &Details) -> Result<()> {
        if let Some(target) = d.target {
            return self.country_button(ButtonNode::new(c"revolter_shield", diplomacy(target), &d.shield), Some(target));
        }
        let idler = self.idler().addr();
        self.paint_button(ButtonNode::new(c"revolter_shield", Click::Inactive, &d.shield), |w, shield| {
            if idler == 0 {
                return Ok(());
            }
            w.set(shield.0, GuiElement::INDEX, &[shield.0, 0])?;
            let helper = w.m.ptr(idler + scripted::IDLER_SHIELD_HELPER)?;
            // The negative index is translated using the published flag count.
            // With all three flags clear, the helper removes its country receivers.
            if helper != 0 {
                panels::with_shield_flags(w.m, idler, || REBEL_FLAG.call(w.m, [helper, shield.0, d.image as u32 as usize, 0, 0, 0])).transpose()?;
                w.check()?;
            }

            Ok(())
        })
        .map(drop)
    }
    pub(super) fn rebels(&mut self, rebels: &[Faction], viewer: Tag, selection: &mut Selection) -> Result<()> {
        self.list(b"revolters_listbox", b"countrystabilityview_nonactiverevolterlistitem", rebels.iter().map(|r| r.id as usize), |row, i| {
            let item = &rebels[i];
            let d = &item.details;
            for (name, text, tip) in [
                (c"name", &item.name, &d.name),
                (c"uprising_progress", &item.progress, &d.uprising),
                (c"provinces", &d.count, &d.provinces),
                (c"progress_target_name", &d.goal, &d.demands),
                (c"army_num", &d.army, &d.size),
            ] {
                row.label_tip(name, text, tip)?;
            }
            row.text_tip(c"handlethem_txt", &d.handle)?;
            row.icon_tip(c"icon_provs", &d.provinces)?;
            row.icon_tip(c"army_type", &d.size)?;
            row.icon_tip(c"uprising_progress_icon", &d.uprising)?;
            row.rebel_shield(d)?;
            let subject = d.owner != viewer;
            let action = if subject { Click::Inactive } else { Click::Action { enabled: true, intent: Local::Rebel(item.id).into() } };
            let mut handle = ButtonNode::new(c"handlethem", action, &d.handle).show(Scripted(!subject));
            handle.keep_receiver = true;
            row.button(handle)?;
            row.image(IconNode::new(c"subject_revolter_icon", &d.subject).show(Scripted(subject)))?;
            let mut shield =
                ButtonNode::new(c"subject_revolter_shield", if subject { diplomacy(d.owner) } else { Click::Inactive }, &d.subject).show(Scripted(subject));
            shield.keep_receiver = true;
            row.country_button(shield, subject.then_some(d.owner))
        })?;
        let selected = rebels.iter().find(|r| r.details.owner == viewer && selection.popup.is_open(Local::Rebel(r.id)));
        let dialog = self.subwindow(b"cv_governmentrebels_handlerebels", Some(selected.is_some()))?;
        let Some((mut dialog, rebel)) = dialog.zip(selected) else {
            if matches!(selection.popup.current(), Some(Local::Rebel(_))) {
                selection.popup.close();
            }
            return Ok(());
        };
        let d = &rebel.details;
        dialog.local(c"back_button", Local::Back, TipSpec::Empty)?;
        dialog.rebel_shield(d)?;
        dialog.label(c"rebels_header", &rebel.name)?;
        dialog.label(c"rebels_info", &d.goal)?;
        dialog.label_tip(c"uprising_progress", &rebel.progress, &d.uprising)?;
        dialog.icon_tip(c"uprising_progress_icon", &d.uprising)?;
        dialog.label(c"rebelsize_desc", &d.army_description)?;
        dialog.label_tip(c"onsiegewon_desc", &d.siege, &d.siege_tip)?;
        dialog.paint(IconNode::new(c"onsiegewon_icon", &d.siege_tip), |w, icon| panels::development::icons::tint(w, icon.0, d.siege_frame == 0))?;
        dialog.icon_tip(c"enforcedemands_icon", &d.enforce_tip)?;
        dialog.rebel_demands(&d.demand_lines, &d.enforce_tip)?;
        let actions = &rebel.actions;
        let rows = actions.iter().map(|a| RowSpec::new(action_key(a.kind, a.province) as usize, template(a.kind)));
        dialog.rows(ListSpec::list(b"handle_listbox"), rows, |row, i| {
            let item = &actions[i];
            // The four fixed buttons use their localized .gui captions.
            if item.province.is_some() {
                row.label(c"accept_text", &item.label)?;
            }
            row.button(ButtonNode::new(c"accept", click(intent(item)), &item.choice)).map(drop)
        })
    }
    fn rebel_demands(&mut self, lines: &[GameText], tip: &Tip) -> Result<()> {
        let name = b"demands_listbox";
        // The initializer resets the scrollbar. Run it only for a new list.
        let Some(list) = self.list_tip(name, tip.into(), |w, list| {
            if w.m.ptr(list.addr())? == w.m.at(classes::LIST_BOX) {
                w.check()?;
                VARIABLE_ROWS.call(w.m, [list.addr()])?;
                w.check()?;
            }
            Ok(())
        })?
        else {
            return Ok(());
        };
        let mut resized = false;
        self.list(name, b"demand_entry", 0..lines.len(), |row, i| {
            let w = row.widgets();
            let root = row.window().addr();
            if let Some(label) = w.label(root, c"demand_text")? {
                resized |= fit_demand(w, root, label, &lines[i])?;
            }
            Ok(())
        })?;
        if resized {
            let w = self.widgets();
            w.check()?;
            RECALCULATE.call(w.m, [list.addr()])?;
            w.check()?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn action_rows_keep_distinct_templates_and_targets_when_a_row_disappears() {
        let rows = [
            (Kind::AcceptDemands, "acceptdemands"),
            (Kind::Stability, "stability"),
            (Kind::HarshTreatment, "harshtreatments"),
            (Kind::ProvokeRevolt, "provokerevolt"),
            (Kind::BuildCore, "buildcore"),
            (Kind::SendMissionary, "sendmissionary"),
            (Kind::ChangeCulture, "changeculture"),
        ];
        let mut keys = std::collections::BTreeSet::new();
        for (kind, suffix) in rows {
            assert_eq!(template(kind), format!("cv_governmentrebels_handlerebels_{suffix}").as_bytes());
            if matches!(kind, Kind::BuildCore | Kind::SendMissionary | Kind::ChangeCulture) {
                for id in [1, 7] {
                    assert!(keys.insert(action_key(kind, ProvinceId::new(id))));
                }
            } else {
                assert!(keys.insert(action_key(kind, None)));
            }
        }
    }

    #[test]
    fn disabled_actions_have_no_binding_and_only_provoke_and_harsh_treatment_ask() {
        let mut row = RebelAction { kind: Kind::AcceptDemands, choice: Choice::default(), label: GameText::empty(), confirmation: None, province: None };
        assert!(intent(&row).is_none());
        row.choice.command = Some(Command::Written(GameText::from_bytes(b"order").unwrap()));
        for kind in [Kind::AcceptDemands, Kind::Stability, Kind::BuildCore] {
            row.kind = kind;
            assert!(matches!(intent(&row), Some(Action::ResolveRebel(Resolve { prompt: None, .. }))));
        }
        for kind in [Kind::SendMissionary, Kind::ChangeCulture] {
            row.kind = kind;
            assert!(matches!(intent(&row), Some(Action::Post(_))));
        }
        row.kind = Kind::ProvokeRevolt;
        assert!(intent(&row).is_none());
        row.confirmation = Some(ConfirmPrompt::default());
        assert!(matches!(intent(&row), Some(Action::ResolveRebel(Resolve { prompt: Some(_), .. }))));
        row.kind = Kind::HarshTreatment;
        assert!(matches!(intent(&row), Some(Action::Confirm(..))));
        row.choice.command = None;
        assert!(intent(&row).is_none());
    }

    #[test]
    fn a_reused_demand_row_tracks_wrapped_text_and_keeps_the_templates_width() {
        extern "C" fn measure(label: usize, text: *const u8, fit: usize) {
            // The test strings fit inline. Use their first byte as the measured height.
            unsafe {
                let renderer = ((label + GuiTextBox::RENDERER) as *const usize).read();
                ((renderer + GuiTextRenderer::HEIGHT) as *mut i32).write(i32::from(text.read()) * fit as i32);
            }
        }
        extern "C" fn get(row: usize, out: *mut [i32; 2]) {
            unsafe { out.write(((row + 8) as *const [i32; 2]).read()) };
        }
        extern "C" fn set(row: usize, size: *const [i32; 2], _: usize) {
            unsafe { ((row + 8) as *mut [i32; 2]).write(size.read()) };
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .function(TEXT_SET.rva(), measure as *const ())
            .u64(classes::WINDOW + GuiWindow::GET_SIZE, get as *const () as u64)
            .u64(classes::WINDOW + SET_SIZE, set as *const () as u64);
        let w = WidgetPass::new(m, &|| true);
        let field = Object::new(GuiTextBox::RENDERER + 8).points_to(GuiTextBox::RENDERER, Object::new(GuiTextRenderer::HEIGHT + 4));
        let row = Object::new(16).u64(0, m.at(classes::WINDOW) as u64).i32(8, 305).i32(12, 70);
        for (height, resized) in [(102, true), (102, false), (24, true)] {
            let line = GameText::from_bytes([height]).unwrap();
            assert_eq!(fit_demand(&w, row.at(), panels::widgets::Label(field.at()), &line), Ok(resized));
            assert_eq!(m.i32(row.at() + 8), Ok(305));
            assert_eq!(m.i32(row.at() + 12), Ok(i32::from(height)));
        }
    }
}
