//! Project a third country from the same verdict that controls agreement.
use super::*;
use eu4_harmony_core_world::domain::dialogs::outgoing::{Picker, Verdict};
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
        Picker::Enforce => (&[b"enemieslist", b"enemieslist2"], b"EnforcePeaceDiplomacyDialogue_enemyentry", c"shield", c"name"),
        Picker::Intervene => (&[b"warslist"], b"InterveneDiplomacyDialogue_warentry", c"shield", c"name"),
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
            if matches!(picker, Picker::Enforce | Picker::Intervene) {
                pass.country_shield(idler, control, entry.tag, true)?;
            } else {
                pass.button_frame(control, 1 + i32::from(pick == Some(row.key)))?;
            }
            pass.enabled(control, entry.enabled)?;
            let id = DisplayedObjectId::from_addr(control.0);
            tips.insert(id, HoverContent::new(entry.name.clone(), entry.reason.clone()));
            if !entry.enabled {
                continue;
            }
            let choice = Choice::Country(row.key);
            let action = if let Some((_, binding)) = page.buttons.remove(&choice).filter(|(old, _)| *old == id && panels::actions::published(id).is_some()) {
                binding
            } else {
                local_actions::register(host, id, move |m, idler| choose(m, idler, host, choice)).ok_or("country receiver capacity")?
            };
            buttons.insert(choice, (id, action));
        }
        page.countries.insert(list.addr(), rows);
    }
    Ok(())
}
