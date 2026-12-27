//! Actions that own additional controls in their confirmation windows.
use super::*;
use eu4_harmony_core_native::objects::gui::checkbox;
use eu4_harmony_core_world::domain::dialogs::outgoing::InsultPick;

const INVITE: usize = 0xef1950;
const NAME_TEXT: usize = 0x1d3d5c8;
const READ_LABEL: usize = 0xef17ac;
const HIDE_EDIT: usize = 0xef18ba;
mid_hook! {LABEL(ctx)->Native=READ_LABEL,Hide=HIDE_EDIT=>{
    if !active(){ctx.rdx=eu4_harmony_core_native::hooked_memory().at(NAME_TEXT);return Exit::Native}
    Exit::Hide
}}
const GIFT: usize = 0xeeb2d0;
const CARDINAL: usize = 0xeea7d0;
const INSULT: usize = 0xee9660;

pub(super) fn special(m: &Memory, accept: usize) -> bool {
    accept == m.at(INVITE) || accept == m.at(GIFT) || accept == m.at(CARDINAL) || accept == m.at(INSULT)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Change {
    Increase,
    Decrease,
    Treasury,
    Scornful,
    Next,
    Previous,
}
impl Change {
    pub(super) fn applies(self, detail: Detail) -> bool {
        matches!(
            (self, detail),
            (Self::Increase | Self::Decrease, Detail::Gift(_))
                | (Self::Treasury, Detail::Cardinal(_))
                | (Self::Scornful | Self::Next | Self::Previous, Detail::Insult(_))
        )
    }

    pub(super) fn apply(self, detail: Detail, today: u32, limit: i32, shift: bool, count: usize) -> Detail {
        use Change::*;
        match (self, detail) {
            (Increase | Decrease, Detail::Gift(amount)) => {
                let step = if shift { 100000 } else { 25000 };
                let next = amount.saturating_add(if self == Increase { step } else { -step });
                Detail::Gift(next.clamp(0, limit) / 25000 * 25000)
            }
            (Treasury, Detail::Cardinal(pay)) => Detail::Cardinal(!pay),
            (Scornful, Detail::Insult(seed)) => Detail::Insult(seed.is_none().then_some(InsultPick::new(today))),
            (Next | Previous, Detail::Insult(Some(seed))) => Detail::Insult(Some(seed.change(self == Next, count))),
            _ => detail,
        }
    }
}

pub(super) fn draw(
    idler: usize,
    page: &mut Page,
    host: HostWindowId,
    pass: &WidgetPass,
    v: Option<&Verdict>,
    buttons: &mut Bindings,
    tips: &mut BTreeMap<DisplayedObjectId, HoverContent>,
) -> Result<()> {
    let (name, checked, change) = match page.draft.detail {
        Detail::Plain | Detail::Form(_) | Detail::Country(_, _) | Detail::Claim(_) => return Ok(()),
        Detail::Gift(amount) => {
            if let Some(label) = pass.label(host.addr(), c"money_string")? {
                pass.text(label, (amount / 1000).to_string().as_bytes())?;
            }
            return Ok(());
        }
        Detail::Cardinal(pay) => (b"treasury".as_slice(), pay, Change::Treasury),
        Detail::Insult(seed) => {
            let scorn = v.and_then(|v| v.scornful.as_deref());
            let available = scorn.is_some();
            let selected = page.insult.is_some();
            for key in [c"scornful_button_text", c"scornful_effect_text"] {
                if let Some(label) = pass.label(host.addr(), key)? {
                    pass.scripted(label.0, available)?;
                    if key == c"scornful_button_text" && available {
                        if let Some(s) = scorn.filter(|s| !s.toggle_tip.is_empty()) {
                            tips.insert(DisplayedObjectId::from_addr(label.0), HoverContent::new(s.toggle_tip.clone(), GameText::empty()));
                        }
                    }
                }
            }
            for (key, text) in [(c"scornful_text", v.map(|v| &v.wording)), (c"scornful_enemies_text", scorn.map(|s| &s.description))] {
                if let Some(label) = pass.label(host.addr(), key)? {
                    pass.scripted(label.0, selected)?;
                    if selected {
                        if let Some(text) = text {
                            pass.text(label, text.as_bytes())?;
                        }
                    }
                }
            }
            if let Some(button) = pass.checkbox(host.addr(), b"scornful", seed.is_some())? {
                pass.m.write(button.0 + checkbox::HIDDEN, &[u8::from(!available)])?;
                pass.visible(button.0, available)?;
                if available {
                    if let Some(s) = scorn.filter(|s| !s.toggle_tip.is_empty()) {
                        tips.insert(DisplayedObjectId::from_addr(button.0), HoverContent::new(s.toggle_tip.clone(), GameText::empty()));
                    }
                    bind(page, buttons, host, button, Choice::Change(Change::Scornful))?;
                }
            }
            let enemies = if selected { scorn.map_or(&[][..], |s| s.enemies.as_ref()) } else { &[][..] };
            if let (Some(list), Some(manager)) = (GuiListBox::from_addr(pass.listbox(host.addr(), b"scornful_enemies")?), GuiManager::current(pass.m)?) {
                let mut rows = page.countries.remove(&list.addr()).unwrap_or_else(|| ManagedList::new(list));
                let keys = enemies.iter().map(|e| e.tag.0).collect::<Vec<_>>();
                let entries = rows.update(pass, manager, b"EnemyShieldWindow", &keys)?;
                countries::list_visibility(pass, list, true)?;
                for (row, enemy) in entries.iter().zip(enemies) {
                    let window = row.root.addr();
                    if let Some(button) = pass.button(window, c"EnemyShield")? {
                        let id = DisplayedObjectId::from_addr(button.0);
                        pass.row_country_shield(idler, window, button, enemy.tag, true)?;
                        if !enemy.name.is_empty() {
                            tips.insert(id, HoverContent::new(enemy.name.clone(), GameText::empty()));
                        }
                        bind(page, buttons, host, button, Choice::Diplomacy(enemy.tag, id))?;
                    }
                }
                page.countries.insert(list.addr(), rows);
            }
            return Ok(());
        }
    };
    if let Some(button) = pass.checkbox(host.addr(), name, checked)? {
        bind(page, buttons, host, button, Choice::Change(change))?;
    }
    Ok(())
}

macro_rules! signal {
    ($name:ident,$choice:expr) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original}
            native_choice(ctx.rcx,$choice);
            ctx.rax=0;
            Replace::Return
        }}
    };
}
signal!(INVITE_SEND, Choice::Send);
signal!(SEND_GIFT, Choice::Send);
signal!(APPOINT, Choice::Send);
signal!(SEND_INSULT, Choice::Send);
signal!(MORE, Choice::Change(Change::Increase));
signal!(LESS, Choice::Change(Change::Decrease));
signal!(PAY, Choice::Change(Change::Treasury));
signal!(SCORN, Choice::Change(Change::Scornful));
signal!(NEXT, Choice::Change(Change::Next));
signal!(PREVIOUS, Choice::Change(Change::Previous));

macro_rules! validity {
    ($name:ident) => {
        replace_hook! {$name(ctx)=>{
            if !active(){return Replace::Original}
            ctx.rax=usize::from(live(ctx.rcx)==Some(true));
            Replace::Return
        }}
    };
}
validity!(VALID_GIFT);
validity!(VALID_CARDINAL);
validity!(REFRESH_CARDINAL);
validity!(REFRESH_INSULT);
replace_hook! {WORDS(ctx)=>{
    if !active(){return Replace::Original}
    panels::pass::invalidate_projection();
    ctx.rax=0;
    Replace::Return
}}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(INVITE, "48 89 5c 24 08 57 48 83 ec 40 48 8b f9 48 8b 81 c0 01 00 00", "confirm federation", &INVITE_SEND),
        Point::mid_hook(0xef17a5, "48 8d 15 1c be e4 00", "project existing federation name", &LABEL).uses(&[NAME_TEXT]),
        Point::keep(READ_LABEL, "ff 90 98 00 00 00", "find federation label"),
        Point::keep(HIDE_EDIT, "49 8b 4e 08 48 8b 01", "hide federation editor"),
        Point::replace_hook(GIFT, "48 89 5c 24 08 57 48 83 ec 20 48 8b b9 c0 01 00 00", "send the selected gift", &SEND_GIFT),
        Point::replace_hook(0xeeb330, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60", "raise the gift", &MORE),
        Point::replace_hook(0xeeb500, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60", "reduce the gift", &LESS),
        Point::replace_hook(0xeeb680, "40 53 48 83 ec 20 48 8b 81 c0 01 00 00 48 8b d9", "gift validity", &VALID_GIFT),
        Point::replace_hook(CARDINAL, "48 8b 91 c0 01 00 00 0f b6 81 10 02 00 00 88 42 40", "confirm cardinal appointment", &APPOINT),
        Point::replace_hook(0xeea7f0, "40 53 48 83 ec 40 48 8b d9 48 8b 49 08 48 8b 01", "select the treasury", &PAY),
        Point::replace_hook(0xeea890, "48 8b 81 c0 01 00 00 4c 8b 40 10 48 8b 05 2e 30 45 01", "appointment validity", &VALID_CARDINAL),
        Point::replace_hook(0xeea8e0, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "display the appointment", &REFRESH_CARDINAL),
        Point::replace_hook(INSULT, "48 8b 81 48 03 00 00 48 8b 91 c0 01 00 00", "confirm the displayed insult", &SEND_INSULT),
        Point::keep(0xee9529, "c6 83 30 02 00 00 01", "hide the scornful insult toggle").uses(&[checkbox::HIDDEN]),
        Point::replace_hook(0xee9690, "40 53 48 83 ec 40 48 8b d9 48 8b 49 08 48 8b 01", "choose a scornful insult", &SCORN),
        Point::replace_hook(0xee97c0, "40 53 48 83 ec 20 80 b9 40 03 00 00 00 48 8b d9", "next insult", &NEXT),
        Point::replace_hook(0xee9840, "40 53 48 83 ec 20 80 b9 40 03 00 00 00 48 8b d9", "previous insult", &PREVIOUS),
        Point::replace_hook(0xee98d0, "48 89 5c 24 10 57 48 83 ec 20 48 8b d9 48 8d 15 c4 c0 d7 00", "display the insult choice", &REFRESH_INSULT),
        Point::replace_hook(0xee99d0, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 54 41 56", "display the selected insult", &WORDS),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_confirmation_edits_only_its_own_choice() {
        use Change::*;
        let apply = |change: Change, detail, shift| change.apply(detail, 42, 75000, shift, 100);
        assert_eq!(apply(Increase, Detail::Gift(0), true), Detail::Gift(75000));
        assert_eq!(apply(Decrease, Detail::Gift(75000), false), Detail::Gift(50000));
        assert_eq!(apply(Treasury, Detail::Cardinal(false), false), Detail::Cardinal(true));
        assert_eq!(apply(Treasury, Detail::Gift(0), false), Detail::Gift(0));
        let first = apply(Scornful, Detail::Insult(None), false);
        assert_eq!(apply(Previous, apply(Next, first, false), false), first);
        assert_eq!(apply(Scornful, first, false), Detail::Insult(None));
    }
}
