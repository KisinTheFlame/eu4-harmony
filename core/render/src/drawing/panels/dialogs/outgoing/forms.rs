//! Local choices refer to the row identity and the displayed offer.
use super::*;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::objects::{gui::checkbox, GuiElement};
use eu4_harmony_core_world::domain::dialogs::outgoing::Parameters;
use panels::widgets::Button;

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
    rows: Option<(GuiListBox, ManagedList<Selection>)>,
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
            page.allowed = false;
            page.buttons.remove(&Choice::Send);
        }
        page.form.slider = Some(value);
    }
    Ok(())
}

type Bindings = BTreeMap<Choice, (DisplayedObjectId, PublishedLocalAction)>;
fn bind(page: &mut Page, buttons: &mut Bindings, host: HostWindowId, button: Button, choice: Choice) -> Result<()> {
    let id = DisplayedObjectId::from_addr(button.0);
    let action = if let Some((_, binding)) = page.buttons.remove(&choice).filter(|(old, _)| *old == id && panels::actions::published(id).is_some()) {
        binding
    } else {
        local_actions::register(host, id, move |m, idler| choose(m, idler, host, choice)).ok_or("diplomatic choice capacity")?
    };
    buttons.insert(choice, (id, action));
    Ok(())
}

pub(super) fn draw(idler: usize, page: &mut Page, host: HostWindowId, pass: &WidgetPass, p: Option<&Parameters>, buttons: &mut Bindings) -> Result<()> {
    let Detail::Form(input) = page.draft.detail else { return Ok(()) };
    page.form.displayed = None;
    let Some(p) = p else { return Ok(()) };
    let form = input.form;
    page.form.controls = p.controls;
    page.form.displayed = Some(p.displayed);
    if input.slider.is_none() && p.displayed.slider.is_some() {
        page.form.slider = slider(pass.m, host, form, p.displayed.slider)?;
        page.draft.detail = Detail::Form(p.displayed);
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
        if let Some(label) = pass.label(host.addr(), key)? {
            pass.text(label, value.as_bytes())?;
        }
    }
    if form == Form::Condottieri {
        if let Some(label) = pass.label(host.addr(), c"num_condottieri_available_label")? {
            pass.text(label, p.available_label.as_bytes())?;
        }
        if let Some(label) = pass.label(host.addr(), c"money_value")? {
            pass.text(label, p.monthly.as_bytes())?;
        }
    }
    for (name, change) in [
        (c"increase_duration_button", Adjustment::Duration(true)),
        (c"decrease_duration_button", Adjustment::Duration(false)),
        (c"increase_intrest_button", Adjustment::Interest(true)),
        (c"decrease_intrest_button", Adjustment::Interest(false)),
    ] {
        if let Some(button) = pass.button(host.addr(), name)? {
            let enabled = p.controls.adjust(input, change, false) != input;
            pass.enabled(button, enabled)?;
            if enabled {
                bind(page, buttons, host, button, Choice::Adjust(change))?;
            }
        }
    }
    let (list, template, key): (&[u8], &[u8], _) = match form {
        Form::Ships => (b"provincelist", b"sell_ship_entry", c"sell_prov_button"),
        Form::Condottieri => (b"armylist", b"offer_condottieri_entry", c"offer_condottieri_button"),
        Form::Share | Form::Steal => (b"regionlist", b"sell_province_entry", c"sell_prov_button"),
        Form::Threat => (b"list", b"subject_interaction_entry2", c"interact_button"),
        Form::Charter | Form::Province | Form::Core | Form::Unlawful => (b"provincelist", b"sell_province_entry", c"sell_prov_button"),
        _ => return Ok(()),
    };
    let Some(list) = GuiListBox::from_addr(pass.listbox(host.addr(), list)?) else { return Ok(()) };
    let Some(manager) = GuiManager::current(pass.m)? else { return Ok(()) };
    let mut rows = page.form.rows.take().filter(|(old, _)| *old == list).map_or_else(|| ManagedList::new(list), |(_, rows)| rows);
    let ids = p.rows.iter().map(|r| r.selection).collect::<Vec<_>>();
    for (window, row) in rows.update(pass, manager, template, &ids)?.iter().zip(&p.rows) {
        let root = window.root.addr();
        if let Some(label) = pass.row_label(root, c"info_text")? {
            pass.text(label, row.name.as_bytes())?;
        }
        if let (Form::Threat, Selection::Province { claimant: Some(country), .. }) = (form, row.selection) {
            if let Some(flag) = pass.button(root, c"country_flag")? {
                pass.row_country_shield(idler, root, flag, eu4_harmony_core_world::Tag(country), true)?;
            }
        }
        if matches!(form, Form::Ships | Form::Condottieri) {
            let mut details = root;
            if form == Form::Condottieri {
                if let Some(label) = pass.row_label(root, c"leader_text")? {
                    pass.text(label, row.leader.as_bytes())?;
                }
                let nested = pass.child_window(root, b"regiment_desc")?;
                if nested != 0 {
                    details = nested;
                }
            }
            for (i, (icon, label)) in
                [(c"unit1_type", c"unit1_count"), (c"unit2_type", c"unit2_count"), (c"unit3_type", c"unit3_count"), (c"unit4_type", c"unit4_count")]
                    .into_iter()
                    .enumerate()
            {
                if let Some(label) = pass.row_label(details, label)? {
                    pass.text(label, row.counts[i].as_bytes())?;
                }
                if let Some(icon) = pass.button(details, icon)? {
                    pass.button_frame(icon, i as i32 + if form == Form::Ships { 4 } else { 1 })?;
                }
            }
        }
        let m = pass.m;
        let at = game_string::with_string(m, key.to_bytes(), |name| m.call(m.vslot(root, GuiWindow::FIND_CHECKBOX)?, &[root, name]))?;
        let button = if at != 0 {
            Button(at)
        } else if let Some(b) = pass.button(root, key)? {
            b
        } else {
            continue;
        };
        let selected = input.selected == Some(row.selection);
        if at != 0 {
            let frame = if selected { 1 } else { 2 };
            if m.i32(at + checkbox::FRAME)? != frame {
                pass.set(at, GuiElement::FRAME, &[at, frame as usize])?;
            }
        } else {
            pass.button_frame(button, 1 + i32::from(selected))?;
        }
        pass.enabled(button, row.enabled)?;
        if row.enabled {
            bind(page, buttons, host, button, Choice::Select(row.selection))?;
        }
    }
    page.form.rows = Some((list, rows));
    Ok(())
}
