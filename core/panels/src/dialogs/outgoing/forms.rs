//! Local choices refer to the row identity and the displayed offer.
use super::*;
use eu4_harmony_core_domain::dialogs::outgoing::Parameters;
use eu4_harmony_core_native::game_string;

const FIND: usize = 0x128;
const VALUE: usize = 0xc8;
const READ: usize = 0x20;
const SET: usize = 0x38;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x128ab59, "4c 8b 80 28 01 00 00", "find a diplomatic slider").uses(&[FIND]),
        Point::keep(0x128ab97, "48 8d 88 c8 00 00 00", "diplomatic slider value").uses(&[VALUE]),
        Point::keep(0x128abb4, "ff 50 20", "read the diplomatic slider").uses(&[READ]),
        Point::keep(0x13a6644, "49 8b 8c 24 c8 00 00 00 4c 8b 51 38", "set an initial offer").uses(&[VALUE, SET]),
    ]
}

#[derive(Default)]
pub(super) struct State {
    pub(super) displayed: Option<Input>,
    pub(super) controls: Controls,
    slider: Option<u8>,
}

fn slider(m: &Memory, host: HostWindowId, form: Form, seed: Option<u8>) -> Result<Option<u8>> {
    let Some(key) = form.slider() else { return Ok(None) };
    let root = host.addr();
    let bar = game_string::with_string(m, key, |name| m.call(m.vslot(root, FIND)?, &[root, name]))?;
    if bar == 0 {
        return Ok(None);
    }
    let at = bar + VALUE;
    let scale = if form == Form::Condottieri { 10.0 } else { 1.0 };
    let getter = m.vslot(at, READ)?;
    if getter == 0 {
        return Err("missing diplomatic slider value".into());
    }
    if let Some(value) = seed {
        let setter = m.vslot(at, SET)?;
        if setter == 0 {
            return Err("missing diplomatic slider setter".into());
        }
        // SAFETY: The live slider belongs to this GUI pass. Its checked
        // methods pass the floating-point value in an XMM register.
        unsafe {
            let set: unsafe extern "C" fn(usize, f32, usize, u8) = std::mem::transmute(setter);
            set(at, f32::from(value) / scale, 0, 1);
        }
    }
    // SAFETY: The checked getter on the same value object returns an f32.
    let get: unsafe extern "C" fn(usize) -> f32 = unsafe { std::mem::transmute(getter) };
    let value = unsafe { get(at) };
    Ok(Some((value * scale).round().clamp(0.0, 100.0) as u8))
}
pub(super) fn changed(m: &Memory, host: HostWindowId, input: Input) -> Result<bool> {
    Ok(slider(m, host, input.form, None)?.is_some_and(|s| s != input.slider.unwrap_or(0)))
}
pub(super) fn read_slider(m: &Memory, page: &mut Page, host: HostWindowId) -> Result<()> {
    let Detail::Form(input) = page.draft.detail else { return Ok(()) };
    let value = slider(m, host, input.form, None)?;
    if let Some(value) = value {
        // The effective template supplies the initial value unless the game
        // computes one from the recipient's acceptance.
        let automatic = matches!(input.form, Form::Trade | Form::Ships | Form::Condottieri);
        if page.form.slider.map_or(!automatic, |old| old != value) {
            page.draft.detail = Detail::Form(input.slide(value));
            page.form.displayed = None;
            page.invalidate_agreement();
        }
        page.form.slider = Some(value);
    }
    Ok(())
}

pub(super) fn draw(view: &mut View, draft: &mut Action, state: &mut State, p: Option<&Parameters>) -> Result<()> {
    let Detail::Form(input) = draft.detail else { return Ok(()) };
    state.displayed = None;
    let Some(p) = p else { return Ok(()) };
    let form = input.form;
    state.controls = p.controls;
    state.displayed = Some(p.displayed);
    if input.slider.is_none() && p.displayed.slider.is_some() {
        state.slider = slider(view.memory(), HostWindowId::from_addr(view.window().addr()), form, p.displayed.slider)?;
        draft.detail = Detail::Form(p.displayed);
    }
    let amount = if form == Form::Trade {
        c"trade_power_value"
    } else if form == Form::Condottieri {
        c"percentage_value"
    } else {
        c"money_value"
    };
    for (key, value) in
        [(amount, &p.amount), (c"duration_value", &p.duration), (c"intrest_value", &p.interest), (c"num_condottieri_available_value", &p.available)]
    {
        view.label(key, value)?;
    }
    if form == Form::Condottieri {
        view.label(c"num_condottieri_available_label", &p.available_label)?;
        view.label(c"money_value", &p.monthly)?;
    }
    for (name, change) in [
        (c"increase_duration_button", Adjustment::Duration(true)),
        (c"decrease_duration_button", Adjustment::Duration(false)),
        (c"increase_intrest_button", Adjustment::Interest(true)),
        (c"decrease_intrest_button", Adjustment::Interest(false)),
    ] {
        let available = p.controls.adjust(input, change, false) != input;
        view.button(ButtonNode::new(name, controls::enabled(Choice::Adjust(change), available), TipSpec::Empty))?;
    }
    let (list, template, key): (&[u8], &[u8], _) = match form {
        Form::Ships => (b"provincelist", b"sell_ship_entry", c"sell_prov_button"),
        Form::Condottieri => (b"armylist", b"offer_condottieri_entry", c"offer_condottieri_button"),
        Form::Share | Form::Steal => (b"regionlist", b"sell_province_entry", c"sell_prov_button"),
        Form::Threat => (b"list", b"subject_interaction_entry2", c"interact_button"),
        Form::Charter | Form::Province | Form::Core | Form::Unlawful => (b"provincelist", b"sell_province_entry", c"sell_prov_button"),
        _ => return Ok(()),
    };
    let specs = p.rows.iter().map(|row| match row.selection {
        // A province can occur for several claimants. Its ID fits in
        // 16 bits. Keep the tag's letters and index in the remaining 48,
        // and distinguish changes of kind or validity with the full tag.
        Selection::Province { province, claimant } => {
            let country = claimant.unwrap_or_default();
            RowSpec::new(((country as usize) << 16) | province.get() as usize, template).slot(country)
        }
        Selection::Unit(id) => RowSpec::new(id as usize, template),
        Selection::Region(id) => RowSpec::new(id as usize, template),
    });
    view.rows(ListSpec::list(list), specs, |entry, i| {
        let row = &p.rows[i];
        entry.field(LabelNode::new(c"info_text", Some(row.name.as_bytes()), TipSpec::Empty).row())?;
        if let (Form::Threat, Selection::Province { claimant: Some(country), .. }) = (form, row.selection) {
            entry.button(ButtonNode::new(c"country_flag", Click::Inactive, TipSpec::Empty).country_button(Tag(country)).show(Visibility::RowScripted(true)))?;
        }
        if matches!(form, Form::Ships | Form::Condottieri) {
            let mut details = entry.window();
            if form == Form::Condottieri {
                entry.field(LabelNode::new(c"leader_text", Some(row.leader.as_bytes()), TipSpec::Empty).row())?;
                if let Some(child) = GuiWindow::from_addr(entry.widgets().child_window(details.addr(), b"regiment_desc")?) {
                    details = child;
                }
            }
            let mut units = entry.at_window(details);
            for (i, (icon, label)) in
                [(c"unit1_type", c"unit1_count"), (c"unit2_type", c"unit2_count"), (c"unit3_type", c"unit3_count"), (c"unit4_type", c"unit4_count")]
                    .into_iter()
                    .enumerate()
            {
                units.field(LabelNode::new(label, Some(row.counts[i].as_bytes()), TipSpec::Empty).row())?;
                units.button(ButtonNode::new(icon, Click::Inactive, TipSpec::Empty).frame(i as i32 + if form == Form::Ships { 4 } else { 1 }))?;
            }
        }
        let selected = input.selected == Some(row.selection);
        let click = || controls::enabled(Choice::Select(row.selection), row.enabled);
        let mut toggle = CheckboxNode::new(key, selected, click(), TipSpec::Empty);
        toggle.0.lookup = Lookup::Checkbox(selected);
        if !entry.checkbox(toggle)? {
            entry.button(ButtonNode::new(key, click(), TipSpec::Empty).frame(1 + i32::from(selected)))?;
        }
        Ok(())
    })
}
