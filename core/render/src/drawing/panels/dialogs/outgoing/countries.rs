//! Project a third country from the same verdict that controls agreement.
use super::*;
use eu4_harmony_core_native::{
    game_string,
    objects::gui::{classes, overlapping},
};
use eu4_harmony_core_world::domain::dialogs::outgoing::Candidate;
use panels::widgets::FrameTarget;

const SHOW_LIST: usize = 0xa0;
const HIDE_LIST: usize = 0xa8;
const ALLY_ROWS: usize = 0x1082901;
const ALLY_READY: usize = 0x1082abc;
const RELATION_ROWS: usize = 0x1082bfc;
const RELATION_READY: usize = 0x1082f9a;
const ENFORCE_ROWS: usize = 0xeec8f0;
const ENFORCE_READY: usize = 0xeece08;
const INTERVENE_ROWS: usize = 0xf16cc3;
const INTERVENE_READY: usize = 0xf1743e;
const SEND_WAR: usize = 0xeed4e0;

pub(super) fn war_choice(m: &Memory, method: usize) -> bool {
    method == m.at(SEND_WAR)
}

macro_rules! list_open {
    ($name:ident,$rows:ident,$ready:ident) => {
        mid_hook! {$name(ctx)->Native=$rows,Ready=$ready=>{
            if active(){panels::pass::invalidate_projection();return Exit::Ready}
            let m=&eu4_harmony_core_native::hooked_memory();
            ctx.rcx=m.ptr(ctx.r15+8).unwrap_or_default();
            ctx.rax=m.ptr(ctx.rcx).unwrap_or_default();
            Exit::Native
        }}
    };
}
list_open!(ALLIES, ALLY_ROWS, ALLY_READY);
list_open!(RELATIONS, RELATION_ROWS, RELATION_READY);
mid_hook! {ENFORCE(ctx)->Native=ENFORCE_ROWS,Ready=ENFORCE_READY=>{
    if active(){panels::pass::invalidate_projection();return Exit::Ready}
    ctx.rax=eu4_harmony_core_native::hooked_memory().ptr(ctx.r15+SendDiplomacyWindow::ACTION).unwrap_or_default();
    Exit::Native
}}
mid_hook! {INTERVENE(ctx)->Native=INTERVENE_ROWS,Ready=INTERVENE_READY=>{
    if active(){panels::pass::invalidate_projection();return Exit::Ready}
    ctx.rdi=eu4_harmony_core_native::hooked_memory().ptr(ctx.r15+SendDiplomacyWindow::ACTION).unwrap_or_default();
    Exit::Native
}}
select!(AGREE_WAR, Send);
replace_hook! {UPDATE(ctx)=>{
    if !active(){return Replace::Original}
    ctx.rax=usize::from(live(ctx.rcx)==Some(true));
    Replace::Return
}}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::LIST_BOX, SHOW_LIST, 0x15315e0, "show the countries in a diplomatic confirmation"),
        Point::method(classes::LIST_BOX, HIDE_LIST, 0x1531710, "hide the countries in a diplomatic confirmation"),
        Point::mid_hook(0x10828fa, "49 8b 4f 08 48 8b 01", "open ally selection", &ALLIES),
        Point::mid_hook(0x1082bf5, "49 8b 4f 08 48 8b 01", "open relations selection", &RELATIONS),
        Point::keep(ALLY_ROWS, "4c 8b 80 a8 01 00 00", "ally list"),
        Point::keep(RELATION_ROWS, "4c 8b 80 a8 01 00 00", "relations list"),
        Point::keep(ALLY_READY, "49 8b c7 4c 8d 9c 24 80 00 00 00", "return ally dialog"),
        Point::keep(RELATION_READY, "49 8b c7 48 8b 9c 24 08 01 00 00", "return relations dialog"),
        Point::replace_hook(0x1082fd0, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "project third country choice", &UPDATE),
        Point::mid_hook(0xeec8e9, "49 8b 87 c0 01 00 00", "open enforce peace", &ENFORCE).uses(&[SendDiplomacyWindow::ACTION]),
        Point::mid_hook(0xf16cbc, "49 8b bf c0 01 00 00", "open intervention", &INTERVENE).uses(&[SendDiplomacyWindow::ACTION]),
        Point::keep(ENFORCE_ROWS, "4c 8b 68 20", "enforce peace recipient"),
        Point::keep(INTERVENE_ROWS, "48 8b 7f 20", "intervention recipient"),
        Point::keep(ENFORCE_READY, "49 8b c7 48 8b 9c 24 20 01 00 00", "return enforce peace dialog"),
        Point::keep(INTERVENE_READY, "49 8b c7 48 8b 9c 24 60 11 00 00", "return intervention dialog"),
        Point::replace_hook(SEND_WAR, "48 8b 91 c0 01 00 00 48 8b 81 88 02 00 00", "confirm the selected war opponent", &AGREE_WAR),
    ]
}

pub(super) fn list_visibility(pass: &WidgetPass, list: GuiListBox, show: bool) -> Result<()> {
    pass.set(list.addr(), if show { SHOW_LIST } else { HIDE_LIST }, &[list.addr()])
}

pub(super) fn select(picker: Picker, current: Option<u64>, tag: u64) -> Detail {
    let toggle_off = picker == Picker::Intervene && current == Some(tag);
    Detail::Country(picker, (!toggle_off).then_some(tag))
}

pub(super) fn initial(detail: Detail, first: &mut bool, rows: &[Candidate]) -> Option<Detail> {
    if !std::mem::take(first) || !matches!(detail, Detail::Country(Picker::Intervene, None)) {
        return None;
    }
    let [only] = rows else { return None };
    Some(Detail::Country(Picker::Intervene, Some(only.tag.0)))
}

fn intervention(
    idler: usize,
    page: &mut Page,
    host: HostWindowId,
    pass: &WidgetPass,
    v: &Verdict,
    buttons: &mut Bindings,
    tips: &mut BTreeMap<DisplayedObjectId, HoverContent>,
) -> Result<()> {
    if let Some(button) = pass.button(host.addr(), c"AgreeButton")? {
        let confirm = game_string::localized(pass.m, c"INTERVENE_AGREE_TEXT".as_ptr() as usize)?;
        game_string::with_string(pass.m, &confirm, |s| pass.set(button.0, panels::foreign::CAPTION, &[button.0, s, 0]))?;
    }
    let at = pass.overlapping_box(host.addr(), c"warslist")?;
    if at != 0 {
        let cant_raw = game_string::localized(pass.m, c"CANT_INTERVENE".as_ptr() as usize)?;
        let cant_plain = GameText::from_bytes(&cant_raw).unwrap_or_else(|_| GameText::empty());
        let cant_red = GameText::from_bytes([b"\xa7R".as_slice(), &cant_raw, b"\xa7!"].concat()).unwrap_or_else(|_| GameText::empty());
        let keys = v.candidates.iter().map(|c| c.tag.0).collect();
        let rows = page.wars.update(pass, at, b"InterveneDiplomacyDialogue_warentry", keys)?;
        for (window, entry) in rows.into_iter().zip(&v.candidates) {
            if let Some(icon) = pass.icon(window, c"invalid")? {
                pass.scripted(icon.0, !entry.enabled)?;
                if !entry.enabled {
                    tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(cant_plain.clone(), entry.reason.clone()));
                }
            }
            if let Some(button) = pass.button(window, c"shield")? {
                pass.country_shield(idler, button, entry.tag, true)?;
                // The invalid mark blocks agreement, not inspecting the war.
                bind(page, buttons, host, button, Choice::Country(entry.tag.0))?;
                let delayed = if entry.enabled { GameText::empty() } else { cant_red.clone() };
                tips.insert(DisplayedObjectId::from_addr(button.0), HoverContent::new(entry.name.clone(), delayed));
            }
        }
        pass.set(at, overlapping::FORMAT, &[at])?;
    }
    let war = v.intervention.as_deref();
    for key in [c"alliestitle", c"enemiestitle", c"warscoretitle"] {
        if let Some(label) = pass.label(host.addr(), key)? {
            pass.scripted(label.0, war.is_some())?;
        }
    }
    for (key, value) in [(c"warname", war.map(|w| &w.name)), (c"warscorevalue", war.map(|w| &w.score)), (c"wargoal", war.map(|w| &w.goal))] {
        if let Some(label) = pass.label(host.addr(), key)? {
            if let Some(value) = value {
                pass.text(label, value.as_bytes())?;
            }
            pass.scripted(label.0, war.is_some())?;
            if key == c"wargoal" {
                if let Some(w) = war {
                    tips.insert(DisplayedObjectId::from_addr(label.0), HoverContent::new(w.goal.clone(), w.goal_delayed.clone()));
                }
            }
        }
    }
    if let Some(icon) = pass.icon(host.addr(), c"wargoal_progress_frame")? {
        pass.scripted(icon.0, war.is_some())?;
    }
    if let Some(icon) = pass.icon(host.addr(), c"wargoal_progress")? {
        let progress = war.and_then(|w| w.progress);
        if let Some(frame) = progress {
            pass.frame(FrameTarget::Icon(icon), frame)?;
        }
        pass.scripted(icon.0, progress.is_some())?;
        if let Some(w) = war.filter(|_| progress.is_some()) {
            tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(w.goal.clone(), w.goal_delayed.clone()));
        }
    }
    let Some(manager) = GuiManager::current(pass.m)? else { return Ok(()) };
    for (name, side) in [(b"allieslist".as_slice(), war.map(|w| &w.allies)), (b"enemieslist", war.map(|w| &w.enemies))] {
        let Some(list) = GuiListBox::from_addr(pass.listbox(host.addr(), name)?) else { continue };
        let side = side.map_or(&[][..], |rows| rows.as_ref());
        let keys = side.iter().map(|c| c.tag.0).collect::<Vec<_>>();
        let mut rows = page.countries.remove(&list.addr()).unwrap_or_else(|| ManagedList::new(list));
        let entries = rows.update(pass, manager, b"InterveneDiplomacyDialogue_countryentry", &keys)?;
        list_visibility(pass, list, war.is_some())?;
        for (row, entry) in entries.iter().zip(side) {
            let window = row.root.addr();
            if let Some(label) = pass.row_label(window, c"name")? {
                pass.text(label, entry.name.as_bytes())?;
            }
            if let Some(button) = pass.button(window, c"shield")? {
                pass.row_country_shield(idler, window, button, entry.tag, true)?;
                let id = DisplayedObjectId::from_addr(button.0);
                bind(page, buttons, host, button, Choice::Diplomacy(entry.tag, id))?;
                tips.insert(id, HoverContent::new(entry.name.clone(), entry.shield_delayed.clone()));
            }
            for (key, show, tip) in [
                (c"great_power_glow", entry.great_power, None),
                (c"leader", entry.leader, Some(&entry.leader_tip)),
                (c"no_full_ally", entry.no_full_ally, Some(&entry.not_full_ally_tip)),
                (c"no_demand", false, None),
                (c"no_peace", entry.no_peace, Some(&entry.no_peace_tip)),
            ] {
                if let Some(icon) = pass.icon(window, key)? {
                    pass.row_scripted(window, icon.0, show)?;
                    if show {
                        if let Some(tip) = tip.filter(|s| !s.is_empty()) {
                            tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(tip.clone(), GameText::empty()));
                        }
                    }
                }
            }
        }
        page.countries.insert(list.addr(), rows);
    }
    Ok(())
}

pub(super) fn draw(
    idler: usize,
    page: &mut Page,
    host: HostWindowId,
    pass: &WidgetPass,
    v: &Verdict,
    buttons: &mut BTreeMap<Choice, (DisplayedObjectId, PublishedLocalAction)>,
    tips: &mut BTreeMap<DisplayedObjectId, HoverContent>,
) -> Result<()> {
    let Detail::Country(picker, pick) = page.draft.detail else { return Ok(()) };
    let Some(manager) = GuiManager::current(pass.m)? else { return Ok(()) };
    let (names, template, button, label): (&[&[u8]], &[u8], _, _) = match picker {
        Picker::Ally | Picker::Relations => (&[b"list"], b"subject_interaction_entry2", c"interact_button", c"info_text"),
        Picker::Enforce => {
            let selected = v.candidates.iter().find(|c| Some(c.tag.0) == pick);
            if let Some(label) = pass.label(host.addr(), c"againstname")? {
                pass.text(label, selected.map_or(&[][..], |c| c.name.as_bytes()))?;
            }
            if let Some(button) = pass.button(host.addr(), c"againstshield")? {
                if let Some(entry) = selected {
                    pass.country_shield(idler, button, entry.tag, true)?;
                    let id = DisplayedObjectId::from_addr(button.0);
                    bind(page, buttons, host, button, Choice::Diplomacy(entry.tag, id))?;
                    tips.insert(id, HoverContent::new(entry.name.clone(), entry.reason.clone()));
                } else {
                    pass.scripted(button.0, false)?;
                }
            }
            (&[b"enemieslist", b"enemieslist2"], b"EnforcePeaceDiplomacyDialogue_enemyentry", c"shield", c"name")
        }
        Picker::Intervene => return intervention(idler, page, host, pass, v, buttons, tips),
    };
    let entries: BTreeMap<_, _> = v.candidates.iter().map(|c| (c.tag.0, c)).collect();
    let mut old = std::mem::take(&mut page.countries);
    for (index, name) in names.iter().enumerate() {
        let Some(list) = GuiListBox::from_addr(pass.listbox(host.addr(), name)?) else { continue };
        let ids = v.candidates.iter().enumerate().filter(|(i, _)| names.len() == 1 || usize::from(*i >= 4) == index).map(|(_, c)| c.tag.0).collect::<Vec<_>>();
        let mut rows = old.remove(&list.addr()).unwrap_or_else(|| ManagedList::new(list));
        for row in rows.update(pass, manager, template, &ids)? {
            let entry = entries[&row.key];
            let window = row.root.addr();
            if let Some(text) = pass.row_label(window, label)? {
                pass.text(text, entry.name.as_bytes())?;
            }
            if let Some(flag) = pass.button(window, c"country_flag")? {
                pass.country_shield(idler, flag, entry.tag, true)?;
            }
            let Some(control) = pass.button(window, button)? else { continue };
            if picker == Picker::Enforce {
                pass.row_country_shield(idler, window, control, entry.tag, true)?;
            } else {
                pass.button_frame(control, 1 + i32::from(pick == Some(row.key)))?;
            }
            pass.enabled(control, entry.enabled)?;
            let id = DisplayedObjectId::from_addr(control.0);
            tips.insert(id, HoverContent::new(entry.name.clone(), entry.reason.clone()));
            if !entry.enabled {
                continue;
            }
            bind(page, buttons, host, control, Choice::Country(row.key))?;
        }
        page.countries.insert(list.addr(), rows);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_world::Tag;

    #[test]
    fn a_single_war_can_be_inspected_and_deselected_even_when_agreement_is_blocked() {
        let rows = [Candidate { tag: Tag(9), name: GameText::empty(), enabled: false, reason: GameText::empty() }];
        let mut first = true;
        let initial_detail = Detail::Country(Picker::Intervene, None);
        let picked = initial(initial_detail, &mut first, &rows);
        assert_eq!(picked, Some(Detail::Country(Picker::Intervene, Some(9))));
        let cleared = select(Picker::Intervene, Some(9), 9);
        assert_eq!(cleared, initial_detail);
        assert_eq!(initial(cleared, &mut first, &rows), None);
        assert_eq!(select(Picker::Intervene, Some(10), 9), picked.unwrap());
        assert_eq!(select(Picker::Enforce, Some(9), 9), Detail::Country(Picker::Enforce, Some(9)));
    }

    #[test]
    fn a_later_single_candidate_does_not_replace_an_explicit_choice() {
        let mut first = true;
        let empty = Detail::Country(Picker::Intervene, None);
        let row = Candidate { tag: Tag(9), name: GameText::empty(), enabled: true, reason: GameText::empty() };
        let other = Candidate { tag: Tag(10), ..row.clone() };
        assert_eq!(initial(empty, &mut first, &[other, row.clone()]), None);
        assert_eq!(initial(empty, &mut first, &[row]), None);
    }
}
