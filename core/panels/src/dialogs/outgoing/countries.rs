//! Project a third country from the same verdict that controls agreement.
use super::*;
use eu4_harmony_core_domain::dialogs::outgoing::Candidate;
use eu4_harmony_core_native::{game_string, objects::gui::classes};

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

fn intervention(view: &mut View, v: &Verdict) -> Result<()> {
    let pass = view.widgets();
    let at = pass.overlapping_box(view.window().addr(), c"warslist")?;
    if at != 0 {
        let cant_raw = game_string::localized(pass.m, c"CANT_INTERVENE".as_ptr() as usize)?;
        let cant_plain = GameText::from_bytes(&cant_raw).unwrap_or_default();
        let cant_red = GameText::from_bytes([b"\xa7R".as_slice(), &cant_raw, b"\xa7!"].concat()).unwrap_or_default();
        let rows = v.candidates.iter().map(|c| RowSpec::new(c.tag.0 as usize, b"InterveneDiplomacyDialogue_warentry"));
        view.group_at(at, rows, |row, i| {
            let entry = &v.candidates[i];
            let reason = (!entry.enabled).then_some((&cant_plain, &entry.reason));
            row.image(IconNode::new(c"invalid", reason).show(Visibility::Scripted(!entry.enabled)))?;
            // The invalid mark blocks agreement, not inspecting the war.
            let tip = if entry.enabled { TipSpec::Text(&entry.name) } else { TipSpec::Pair(&entry.name, &cant_red) };
            row.button(ButtonNode::new(c"shield", Click::Bound(Choice::Country(entry.tag.0)), tip).country_button(entry.tag))?;
            Ok(())
        })?;
    }
    let war = v.intervention.as_deref();
    let visible = Visibility::Scripted(war.is_some());
    for key in [c"alliestitle", c"enemiestitle", c"warscoretitle"] {
        view.field(LabelNode::new(key, None, TipSpec::Empty).show(visible))?;
    }
    let goal = war.map(|w| (&w.goal, &w.goal_delayed));
    for (key, value) in [(c"warname", war.map(|w| &w.name)), (c"warscorevalue", war.map(|w| &w.score)), (c"wargoal", war.map(|w| &w.goal))] {
        view.field(LabelNode::new(key, value.map(GameText::as_bytes), goal.filter(|_| key == c"wargoal")).show(visible))?;
    }
    view.image(IconNode::new(c"wargoal_progress_frame", TipSpec::Empty).show(visible))?;
    let progress = war.and_then(|w| w.progress);
    view.image(IconNode::new(c"wargoal_progress", goal.filter(|_| progress.is_some())).frame(progress).show(Visibility::Scripted(progress.is_some())))?;
    for (name, side) in [(b"allieslist".as_slice(), war.map(|w| &w.allies)), (b"enemieslist", war.map(|w| &w.enemies))] {
        let side = side.map_or(&[][..], |rows| rows.as_ref());
        let specs = side.iter().map(|entry| RowSpec::new(entry.tag.0 as usize, b"InterveneDiplomacyDialogue_countryentry"));
        view.rows(ListSpec::list(name).visible(war.is_some()), specs, |row, i| {
            let entry = &side[i];
            row.field(LabelNode::new(c"name", Some(entry.name.as_bytes()), TipSpec::Empty).row())?;
            row.button(
                ButtonNode::new(c"shield", Click::Bound(Choice::Diplomacy(entry.tag)), (&entry.name, &entry.shield_delayed))
                    .country_button(entry.tag)
                    .show(Visibility::RowScripted(true)),
            )?;
            for (key, show, tip) in [
                (c"great_power_glow", entry.great_power, None),
                (c"leader", entry.leader, Some(&entry.leader_tip)),
                (c"no_full_ally", entry.no_full_ally, Some(&entry.not_full_ally_tip)),
                (c"no_demand", false, None),
                (c"no_peace", entry.no_peace, Some(&entry.no_peace_tip)),
            ] {
                row.image(IconNode::new(key, tip.filter(|_| show)).show(Visibility::RowScripted(show)))?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

pub(super) fn draw(view: &mut View, picker: Picker, pick: Option<u64>, v: &Verdict) -> Result<()> {
    let (names, template, button, label): (&[&[u8]], &[u8], _, _) = match picker {
        Picker::Ally | Picker::Relations => (&[b"list"], b"subject_interaction_entry2", c"interact_button", c"info_text"),
        Picker::Enforce => {
            let selected = v.candidates.iter().find(|c| Some(c.tag.0) == pick);
            view.field(LabelNode::new(c"againstname", Some(selected.map_or(&[][..], |c| c.name.as_bytes())), TipSpec::Empty))?;
            if let Some(entry) = selected {
                view.button(
                    ButtonNode::new(c"againstshield", Click::Bound(Choice::Diplomacy(entry.tag)), (&entry.name, &entry.reason)).country_button(entry.tag),
                )?;
            } else {
                view.button(ButtonNode::new(c"againstshield", Click::Inactive, TipSpec::Empty).show(Visibility::Scripted(false)))?;
            }
            (&[b"enemieslist", b"enemieslist2"], b"EnforcePeaceDiplomacyDialogue_enemyentry", c"shield", c"name")
        }
        Picker::Intervene => return intervention(view, v),
    };
    for (index, name) in names.iter().enumerate() {
        let candidates = if names.len() == 1 {
            v.candidates.as_ref()
        } else {
            let (first, rest) = v.candidates.split_at(v.candidates.len().min(4));
            if index == 0 {
                first
            } else {
                rest
            }
        };
        view.list(name, template, candidates.iter().map(|entry| entry.tag.0 as usize), |row, i| {
            let entry = &candidates[i];
            row.field(LabelNode::new(label, Some(entry.name.as_bytes()), TipSpec::Empty).row())?;
            row.button(ButtonNode::new(c"country_flag", Click::Inactive, TipSpec::Empty).country_button(entry.tag))?;
            let click = controls::enabled(Choice::Country(entry.tag.0), entry.enabled);
            let control = ButtonNode::new(button, click, (&entry.name, &entry.reason));
            row.button(if picker == Picker::Enforce {
                control.country_button(entry.tag).show(Visibility::RowScripted(true))
            } else {
                control.frame(1 + i32::from(pick == Some(entry.tag.0)))
            })?;
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_domain::Tag;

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
