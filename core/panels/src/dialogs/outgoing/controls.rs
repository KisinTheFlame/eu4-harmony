//! Controls shared by the outgoing action windows.
use super::*;
use eu4_harmony_core_native::game_string;
use std::ffi::CStr;

// A disabled control still explains the refusal but cannot be invoked
// through a native signal or a map selection.
pub(super) fn enabled<I>(intent: I, enabled: bool) -> Click<I> {
    if enabled {
        Click::Action { enabled, intent }
    } else {
        Click::Decorative { enabled }
    }
}

pub(super) fn caption<I>(view: &mut Scope<I>, node: ButtonNode<I>, key: &CStr) -> Result<()> {
    view.paint_button(node, |pass, button| {
        let text = game_string::localized(pass.m, key.as_ptr() as usize)?;
        game_string::with_string(pass.m, &text, |s| pass.set(button.0, panels::foreign::CAPTION, &[button.0, s, 0]))
    })?;
    Ok(())
}

pub(super) fn header(view: &mut View, draft: &Action, verdict: Option<&Verdict>) -> Result<()> {
    if let Some(v) = verdict.filter(|_| draft.federation() == Some(false)) {
        view.label(c"name_text", &v.wording)?;
    }
    if let Some(exchange) = draft.exchange {
        view.field(LabelNode::new(c"favors_string", Some((exchange.favors / 1000).to_string().as_bytes()), TipSpec::Empty))?;
    }
    for (name, tag, tip) in
        [(c"LeftShield", draft.sender(), verdict.map(|v| &v.sender_name)), (c"RightShield", Tag(draft.to), verdict.map(|v| &v.recipient_name))]
    {
        let click = if matches!(draft.detail, Detail::Insult(_) | Detail::Country(Picker::Enforce | Picker::Intervene, _)) {
            Click::Bound(Choice::Diplomacy(tag))
        } else {
            Click::Inactive
        };
        view.button(ButtonNode::new(name, click, tip).shield(Some(tag), true).keep_receiver())?;
    }
    if let Some(v) = verdict {
        let (title, body) =
            if matches!(draft.detail, Detail::Form(Input { form: Form::Subsidies, .. })) { (c"Header", c"desc") } else { (c"Title", c"Description") };
        view.label(title, &v.title)?;
        view.label(body, &v.description)?;
    }
    Ok(())
}

pub(super) fn buttons(view: &mut View, draft: &Action, today: u32, verdict: Option<&Verdict>) -> Result<()> {
    let agree = ButtonNode::new(c"AgreeButton", enabled(Choice::Send, verdict.is_some_and(|v| v.allowed)), verdict.map(|v| &v.refusal));
    if matches!(draft.detail, Detail::Country(Picker::Intervene, _)) {
        caption(view, agree, c"INTERVENE_AGREE_TEXT")?;
    } else {
        view.button(agree)?;
    }
    view.button(ButtonNode::new(c"DeclineButton", Click::Bound(Choice::Cancel), TipSpec::Empty))?;
    if draft.is_call() {
        let available = verdict.is_some_and(|v| v.land_choice);
        let mut land = ButtonNode::new(c"promise_land_checkbox", Click::Bound(Choice::Land), TipSpec::Empty).show(Visibility::Element(available));
        if available {
            land = land.frame(if draft.land { 1 } else { 2 });
        }
        if view.button(land)? {
            for (name, visible) in [(c"promise_land_text", available), (c"favors_cost", available && draft.land)] {
                view.field(LabelNode::new(name, None, TipSpec::Empty).show(Visibility::Element(visible)))?;
            }
        }
    }
    if let Some(current) = draft.exchange {
        for (name, choice) in [(c"incfav", Choice::More), (c"decfav", Choice::Less)] {
            let available = verdict.and_then(|v| v.steps).and_then(|steps| steps.change(current, choice == Choice::More)).is_some();
            view.button(ButtonNode::new(name, enabled(choice, available), TipSpec::Empty))?;
        }
    }
    use choices::Change;
    let scorn = verdict.and_then(|v| v.scornful.as_deref());
    for (name, change) in
        [(c"inccash", Change::Increase), (c"deccash", Change::Decrease), (c"scornful_random", Change::Next), (c"scornful_back", Change::Previous)]
    {
        if !change.applies(draft.detail) {
            continue;
        }
        let available = change.apply(draft.detail, today, verdict.map_or(0, |v| v.max_gift), false, scorn.map_or(0, |s| s.count)) != draft.detail;
        let tip = match (change, scorn) {
            (Change::Next, Some(s)) => TipSpec::Text(&s.random_tip),
            (Change::Previous, Some(s)) if !s.back_tip.is_empty() => {
                if available {
                    TipSpec::Text(&s.back_tip)
                } else {
                    TipSpec::Pair(&s.back_tip, &s.back_empty_tip)
                }
            }
            _ => TipSpec::Empty,
        };
        let mut button = ButtonNode::new(name, enabled(Choice::Change(change), available), tip);
        if matches!(draft.detail, Detail::Insult(_)) {
            button = button.show(Visibility::Scripted(verdict.is_some_and(|v| v.insult_id.is_some())));
        }
        view.button(button)?;
    }
    Ok(())
}

pub(super) fn factions(view: &mut View, pick: Option<u64>, v: &Verdict) -> Result<()> {
    if view.list_tip(b"rebels", TipSpec::Empty, |_, _| Ok(()))?.is_none() {
        return Ok(());
    }
    // The original picker orders factions by their IDs.
    let entries: BTreeMap<_, _> = v.factions.iter().map(|row| (row.id, row)).collect();
    let rows: Vec<_> = entries.values().copied().collect();
    view.list(b"rebels", b"SupportRebelsDiplomacyDialogue_rebelentry", rows.iter().map(|entry| entry.id as usize), |row, i| {
        let entry = rows[i];
        let crest = entry.crest as usize;
        row.paint_button(ButtonNode::new(c"shield", Click::Inactive, TipSpec::Empty), |w, b| w.set(b.0, panels::provinces::SET_REBEL_FLAG, &[b.0, crest]))?;
        row.field(LabelNode::new(c"name", Some(entry.name.as_bytes()), TipSpec::Empty).row())?;
        row.field(LabelNode::new(c"provinces", Some(entry.provinces.as_bytes()), TipSpec::Empty).row())?;
        let risk = if entry.risk.is_empty() { format!("{:.2}%", f64::from(entry.progress) / 1000.0).into_bytes() } else { entry.risk.as_bytes().to_vec() };
        row.field(LabelNode::new(c"revoltrisk", Some(&risk), TipSpec::Empty).row())?;
        row.button(
            ButtonNode::new(c"select", enabled(Choice::Faction(entry.id), entry.enabled), &entry.select_tip).frame(1 + i32::from(pick == Some(entry.id))),
        )?;
        Ok(())
    })?;
    view.field(LabelNode::new(c"no_rebels_explanation", None, TipSpec::Empty).show(Visibility::Element(rows.is_empty())))?;
    view.field(LabelNode::new(c"rebel_supporteff_label", None, &v.rebel_efficiency_tip))?;
    let eff = if v.rebel_efficiency.is_empty() { b"100.0%".as_slice() } else { v.rebel_efficiency.as_bytes() };
    view.field(LabelNode::new(c"rebel_supporteff_value", Some(eff), &v.rebel_efficiency_tip))?;
    view.field(LabelNode::new(c"rebel_money_label", None, &v.rebel_cost_tip))?;
    let cost = pick.and_then(|id| entries.get(&id)).map_or(0, |row| row.cost);
    let value = [format!("{:.2}", f64::from(cost) / 1000.).as_bytes(), b"\xa4"].concat();
    view.field(LabelNode::new(c"rebel_money_value", Some(&value), &v.rebel_cost_tip))?;
    Ok(())
}

pub(super) fn chance<I>(view: &mut Scope<I>, verdict: Option<&Verdict>) -> Result<()> {
    let acceptance = verdict.filter(|v| v.score.is_some());
    let text = acceptance.and_then(|v| v.score.as_ref()).map(GameText::as_bytes);
    let threshold_pos = if acceptance.is_some_and(|v| v.show_threshold) { threshold_position(view)? } else { None };
    view.field(LabelNode::new(c"chance_string", text, acceptance.map(|v| &v.reasons)).show(Visibility::Element(acceptance.is_some())))?;
    for key in [c"chance_string_bg", c"diplo_chance_reasons", c"diplo_chance_threshold", c"diplo_chance_frame"] {
        let shown = acceptance.filter(|v| key != c"diplo_chance_threshold" || v.show_threshold);
        let frame = shown.filter(|_| key == c"diplo_chance_reasons").map(|v| v.bar_frame);
        let mut node = IconNode::new(key, shown.map(|v| &v.reasons)).frame(frame).show(Visibility::Scripted(shown.is_some()));
        if key == c"diplo_chance_threshold" {
            node.position = threshold_pos;
        }
        view.image(node)?;
    }
    Ok(())
}

fn threshold_position<I>(view: &Scope<I>) -> Result<Option<eu4_harmony_core_domain::input::GuiPos>> {
    use eu4_harmony_core_domain::input::GuiPos;
    use eu4_harmony_core_native::objects::GuiElement;
    let w = view.widgets();
    let root = view.window().addr();
    let (Some(reasons), Some(thresh)) = (w.icon(root, c"diplo_chance_reasons")?, w.icon(root, c"diplo_chance_threshold")?) else {
        return Ok(None);
    };
    if w.m.vslot(reasons.0, panels::widgets::ICON_SIZE).unwrap_or(0) == 0
        || w.m.vslot(reasons.0, GuiElement::PLACED).unwrap_or(0) == 0
        || w.m.vslot(thresh.0, panels::widgets::ICON_SIZE).unwrap_or(0) == 0
    {
        return Ok(None);
    }
    let mut size = [0i32; 2];
    let out = w.call(reasons.0, panels::widgets::ICON_SIZE, &[reasons.0, size.as_mut_ptr() as usize])?;
    let reasons_w = i32::from(if out != 0 { w.m.u16(out)? as i16 } else { size[0] as i16 });
    let mut placed = [0i32; 2];
    let out = w.call(reasons.0, GuiElement::PLACED, &[reasons.0, placed.as_mut_ptr() as usize])?;
    let [reasons_x, reasons_y] = if out != 0 { [w.m.i32(out)?, w.m.i32(out + 4)?] } else { placed };
    let mut thresh_size = [0i32; 2];
    let out = w.call(thresh.0, panels::widgets::ICON_SIZE, &[thresh.0, thresh_size.as_mut_ptr() as usize])?;
    let thresh_w = if out != 0 { w.m.i32(out)? } else { thresh_size[0] };
    let nudge = ((reasons_w as f32) * -0.01_f32) as i32;
    let x = (f64::from(reasons_x.wrapping_sub(nudge)) + f64::from(reasons_w.wrapping_sub(thresh_w)) * 0.5_f64) as i32;
    let y = reasons_y.wrapping_sub(10);
    Ok(Some(GuiPos::new(x, y)))
}
