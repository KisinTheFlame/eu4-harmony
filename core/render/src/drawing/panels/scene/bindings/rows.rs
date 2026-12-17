//! Bind row identities at publication and exclusive dispatch.
//! The native list owns the entry and its window for the duration of this
//! walk. Keep the semantic key and the role of a button, never the entry.
use super::super::{
    super::{economy, find_button},
    children,
};
use super::{Command, Page};
use crate::drawing::ui;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{
        campaign::Tag,
        gui::{button, classes, element, list_box, list_entry, scrollbar, signal, window},
        list,
    },
    points::Point,
};

const COURT: usize = 0x1d3a108;
const COURT_ENTRY: usize = 0x1d3a048;
const POWER: usize = 0x60;
const PERSON: usize = 0x68;
const DIPLOMACY: usize = 0x1d3aa98;
const DIPLOMACY_ENTRY: usize = 0x1d3a9d8;
const BOX: usize = 0x58;
const RELATIONS: [(usize, usize); 4] = [(DIPLOMACY, DIPLOMACY_ENTRY), (0x1d3afe8, 0x1d3af28), (0x1d3aeb0, 0x1d3adf0), (0x1d3ad78, 0x1d3acb8)];
const SHIELD_VALUE: usize = 0x1d3a648;
const SHIELD_PROGRESS: usize = 0x1d3abd0;
const DECISION: usize = 0x1d53238;
const DECISION_ENTRY: usize = 0x1d53178;
const ITEMS: usize = 0xf0;
const CONTENT: usize = 0x10;
const SHIELD: usize = 0x1d3a778;
const COUNTRY: usize = 0x50;
const ACTIVE: usize = 0x190;
const INTERFACE: usize = 0x38;
const OPINION: usize = 0x1d3a8a8;
const OPINION_ENTRY: usize = 0x1d3a7e8;
const SELECTED: usize = 0x140;
const CANDIDATE: usize = 0x148;
const CULTURE: usize = 0x1d419c0;
const CULTURE_ENTRY: usize = 0x1d41900;
const DEFINITION: usize = 0x58;
const INDEX: usize = 0x90;
const SLIDER_ROW: usize = 0x1d38a90;
const SLIDER_ENTRY: usize = 0x1d38de0;
const CONTROLLER: usize = 0x58;
const SLIDERS: [usize; 5] = [0x680, 0x690, 0x6c0, 0x6b0, 0x6a0];

pub(in crate::drawing::panels::scene) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::ICON, element::INPUT, 0x1592bd0, "ordinary icon input filter and signal"),
        Point::keep(0xeccd1d, "48 8d 05 e4 d3 e6 00 49 89 06 48 8d 05 1a d3 e6 00 49 89 46 38", "court advisor row").uses(&[COURT, COURT_ENTRY, INTERFACE]),
        Point::keep(0xece990, "4c 8b 41 68 8b 51 60 48 8b 49 58", "advisor seat and person on activation").uses(&[POWER, PERSON]),
        Point::keep(0xef6777, "48 8d 05 1a 43 e4 00 48 89 03 48 8d 05 50 42 e4 00 48 89 43 38", "diplomatic relation row").uses(&[
            DIPLOMACY,
            DIPLOMACY_ENTRY,
            INTERFACE,
        ]),
        Point::keep(0xef6ade, "48 8b 49 58 48 81 c1 f0 00 00 00 48 8b 01 ff 50 58 4c 8b 00", "relation shield list").uses(&[BOX, ITEMS]),
        Point::keep(0xef6b00, "49 8b 38 4d 8b 40 10 80 bf 90 01 00 00 00", "active shield in an overlapping box").uses(&[ACTIVE, list::NEXT]),
        Point::keep(0x1062762, "48 8d 05 cf 0a cf 00 48 89 07 48 8d 05 05 0a cf 00 48 89 47 38", "decision list entry").uses(&[
            DECISION,
            DECISION_ENTRY,
            INTERFACE,
        ]),
        Point::keep(0xedc62e, "48 8d 05 b3 e9 e5 00 48 89 03 48 8d 05 e9 e8 e5 00 48 89 43 38", "first derived diplomatic relation row").uses(&[
            RELATIONS[1].0,
            RELATIONS[1].1,
            INTERFACE,
        ]),
        Point::keep(0xedc6ee, "48 8d 05 bb e7 e5 00 48 89 03 48 8d 05 f1 e6 e5 00 48 89 43 38", "second derived diplomatic relation row").uses(&[
            RELATIONS[2].0,
            RELATIONS[2].1,
            INTERFACE,
        ]),
        Point::keep(0xedc7ae, "48 8d 05 c3 e5 e5 00 48 89 03 48 8d 05 f9 e4 e5 00 48 89 43 38", "third derived diplomatic relation row").uses(&[
            RELATIONS[3].0,
            RELATIONS[3].1,
            INTERFACE,
        ]),
        Point::keep(0xef7650, "48 8d 05 79 35 e4 00 48 89 07 48 8d 05 af 34 e4 00 48 89 47 38", "shield with progress bar").uses(&[SHIELD_PROGRESS]),
        Point::keep(0xef5b30, "48 8d 05 11 4b e4 00 48 89 07 48 8d 05 47 4a e4 00 48 89 47 38", "shield with value").uses(&[SHIELD_VALUE]),
        Point::keep(0x163cd07, "48 8d 05 02 7c 76 00 48 89 06", "overlapping elements box").uses(&[classes::OVERLAPPING_BOX]),
        Point::keep(0x163cc7b, "48 81 c1 f0 00 00 00 48 8d 05 8f 36 75 00 48 89 01", "overlapping box collection").uses(&[ITEMS, list_box::INDEX_CLASS]),
        Point::keep(0x9a920, "48 8d 41 10 c3", "list in the collection").uses(&[CONTENT]),
        Point::keep(0xef4723, "48 8d 05 4e 60 e4 00 48 89 07 48 8d 05 84 5f e4 00 48 89 47 38", "diplomatic shield").uses(&[SHIELD]),
        Point::keep(0xef575a, "48 8b 52 50", "country read by the shield listener").uses(&[COUNTRY]),
        Point::keep(0xeb1f93, "48 89 7e 58", "the page owning an economy row").uses(&[CONTROLLER]),
        Point::keep(0xeb26eb, "48 8d 05 9e 63 e8 00 48 89 06 48 8d 05 e4 66 e8 00 48 89 46 38", "economy slider row and list entry").uses(&[
            SLIDER_ROW,
            SLIDER_ENTRY,
            INTERFACE,
        ]),
        Point::keep(0xebca1a, "49 89 87 80 06 00 00", "colonial maintenance slider").uses(&[SLIDERS[0]]),
        Point::keep(0xebcbc8, "49 89 87 90 06 00 00", "missionary maintenance slider").uses(&[SLIDERS[1]]),
        Point::keep(0xebcd76, "49 89 87 c0 06 00 00", "root out corruption slider").uses(&[SLIDERS[2]]),
        Point::keep(0xebcf25, "49 89 87 b0 06 00 00", "land maintenance slider").uses(&[SLIDERS[3]]),
        Point::keep(0xebd0d9, "49 89 87 a0 06 00 00", "naval maintenance slider").uses(&[SLIDERS[4]]),
        Point::keep(0x154e6fa, "48 8d 50 08 48 85 c0 75 03 49 8b d6 48 8b cf ff d6", "visit a list through its GUI element").uses(&[list_box::ELEMENT]),
        Point::keep(0xefc6c4, "48 8d 05 dd e1 e3 00 49 89 06 48 8d 05 13 e1 e3 00 49 89 46 38", "concrete country opinion row and list entry").uses(&[
            OPINION,
            OPINION_ENTRY,
            INTERFACE,
        ]),
        Point::method(OPINION, 0x20, 0xef4550, "open a country from a diplomatic opinion row"),
        Point::keep(0xef4550, "48 8b 91 48 01 00 00 48 8b 49 58 e9 10 d3 00 00", "country read at opinion row activation").uses(&[CANDIDATE]),
        Point::keep(0xf2e10b, "48 8d 05 ae 38 e1 00 49 89 07 48 8d 05 e4 37 e1 00 49 89 47 38 49 89 7f 58", "ordinary government row, list entry and culture")
            .uses(&[CULTURE, CULTURE_ENTRY, INTERFACE, DEFINITION]),
        Point::keep(0xf30084, "8b 82 90 00 00 00", "culture index in the promotion confirmation").uses(&[INDEX]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::drawing) enum Identity {
    Advisor { power: i32, seat: ui::Seat, role: Role },
    Shield(Tag),
    Decision(crate::drawing::actions::BoundAction),
    Slider { field: usize, part: usize },
    Opinion { selected: Tag, candidate: Tag, role: Role },
    Culture { index: i32, role: Role },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::drawing) enum Role {
    Row,
    CountryFlag,
    DiplomaticAction,
    Primary,
    Promote,
    Demote,
    Appoint,
    Fire,
    PromoteAdvisor,
    PowerProgress,
}

impl Identity {
    fn read(m: &Memory, entry: usize) -> Result<Option<Self>> {
        let Some(row) = entry.checked_sub(INTERFACE) else { return Ok(None) };
        match m.ptr(entry)?.wrapping_sub(m.base) {
            COURT_ENTRY if m.ptr(row)? == m.at(COURT) => {
                let power = m.i32(row + POWER)?;
                if !(0..3).contains(&power) {
                    return Ok(None);
                }
                Ok(ui::advisor(m, power, m.ptr(row + PERSON)?)?.map(|seat| Self::Advisor { power, seat, role: Role::Row }))
            }
            OPINION_ENTRY if m.ptr(row)? == m.at(OPINION) => {
                let selected = Tag(m.u64(row + SELECTED)?);
                let candidate = Tag(m.u64(row + CANDIDATE)?);
                Ok((selected.normal() && candidate.normal()).then_some(Self::Opinion { selected, candidate, role: Role::Row }))
            }
            CULTURE_ENTRY if m.ptr(row)? == m.at(CULTURE) => {
                let definition = m.ptr(row + DEFINITION)?;
                if definition == 0 {
                    return Ok(None);
                }
                let index = m.i32(definition + INDEX)?;
                Ok((index >= 0).then_some(Self::Culture { index, role: Role::Row }))
            }
            _ => Ok(None),
        }
    }

    fn publish(self, m: &Memory, root: usize, page: &mut Page) -> Result<bool> {
        // Include the whole row in the handoff. Text and transparent
        // backgrounds can precede the actionable button in the hit list.
        let mut buttons = Vec::new();
        for owner in children::elements(m, root)?.into_iter().chain([root + window::GUI]) {
            if owner == 0 || m.u8(owner + element::DEAD)? != 0 {
                continue;
            }
            match m.ptr(owner)?.wrapping_sub(m.base) {
                classes::BUTTON => buttons.push(owner),
                list_box::ELEMENT_CLASS if matches!(self, Self::Advisor { .. }) && passive_list(m, owner)? => {}
                classes::WINDOW_GUI if owner == root + window::GUI => {}
                classes::BACKGROUND | classes::TEXT_BOX | classes::ICON => {}
                // A nested window, list or custom control can introduce
                // an independent listener. Leave this page to the game.
                _ => return Ok(false),
            }
            if page.owners.insert(owner, Command::Row(self)).is_some() {
                return Ok(false);
            }
        }
        let roles: &[(&std::ffi::CStr, Role)] = match self {
            Self::Decision(order) => {
                let select = find_button(m, root, c"select_button")?;
                let checkbox = find_button(m, root, c"decision_checkbox")?;
                if buttons.len() != 2
                    || !buttons.contains(&select)
                    || !buttons.contains(&checkbox)
                    || select == checkbox
                    || crate::drawing::actions::published(select) != Some(order)
                {
                    return Ok(false);
                }
                // The select button already has the native listener's
                // binding. Its checkbox and labels share the row lifetime.
                page.owners.remove(&select);
                return Ok(true);
            }
            Self::Slider { .. } => unreachable!(),
            Self::Opinion { .. } => &[(c"country_flag", Role::CountryFlag), (c"button_diploaction", Role::DiplomaticAction)],
            Self::Shield(_) => return Ok(buttons.len() == 1),
            Self::Culture { .. } => &[(c"select_button", Role::Primary), (c"promote_button", Role::Promote), (c"demote_button", Role::Demote)],
            Self::Advisor { .. } => &[
                (c"advisor_button", Role::Appoint),
                (c"advisor_sack", Role::Fire),
                (c"advisor_promote", Role::PromoteAdvisor),
                (c"progress_bar_frame", Role::PowerProgress),
            ],
        };
        for &(name, role) in roles {
            let owner = find_button(m, root, name)?;
            let Some(button) = buttons.iter().position(|&button| button == owner) else { return Ok(false) };
            buttons.swap_remove(button);
            let identity = match self {
                Self::Opinion { selected, candidate, .. } => Self::Opinion { selected, candidate, role },
                Self::Culture { index, .. } => Self::Culture { index, role },
                Self::Advisor { power, seat, .. } => Self::Advisor { power, seat, role },
                _ => unreachable!(),
            };
            page.owners.insert(owner, Command::Row(identity));
        }
        Ok(buttons.is_empty())
    }
}

fn slider(m: &Memory, entry: usize, window: usize, page: &mut Page) -> Result<bool> {
    let Some(row) = entry.checked_sub(INTERFACE) else { return Ok(false) };
    if m.ptr(row)? != m.at(SLIDER_ROW) {
        return Ok(false);
    }
    let controller = m.ptr(row + CONTROLLER)?;
    if controller == 0 || m.ptr(controller)? != m.at(economy::CLASS) {
        return Ok(false);
    }
    let mut found = false;
    for owner in children::elements(m, window)? {
        if owner == 0 {
            continue;
        }
        match m.ptr(owner)?.wrapping_sub(m.base) {
            classes::TEXT_BOX | classes::ICON => continue,
            classes::SCROLLBAR if !found => {}
            _ => return Ok(false),
        }
        let mut field = None;
        for slot in SLIDERS {
            if m.ptr(controller + slot)? == owner {
                field = Some(slot);
                break;
            }
        }
        let Some(field) = field else { return Ok(false) };
        for part in [0, scrollbar::THUMB, scrollbar::TRACK, scrollbar::DECREMENT, scrollbar::INCREMENT] {
            let key = if part == 0 { owner } else { m.ptr(owner + part)? };
            if key != 0 {
                page.owners.insert(key, Command::Row(Identity::Slider { field, part }));
            }
        }
        found = true;
    }
    Ok(found)
}

// The ordinary positioning method reads the window at entry+8. Only
// inert labels and icons are safe without a row identity.
fn decorative(m: &Memory, owner: usize) -> Result<bool> {
    match m.ptr(owner)?.wrapping_sub(m.base) {
        classes::TEXT_BOX => Ok(true),
        classes::ICON => {
            let signal = owner + button::SIGNAL;
            Ok(m.ptr(owner + button::INPUT_FILTER)? == 0
                && m.ptr(signal + signal::AFTER_LISTENERS)? == 0
                && m.ptr(signal + signal::LISTENERS + list::HEAD)? == 0)
        }
        _ => Ok(false),
    }
}

fn passive(m: &Memory, window: usize) -> Result<bool> {
    for owner in children::elements(m, window)? {
        if owner != 0 && !decorative(m, owner)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn visit(m: &Memory, list: usize, mut visit: impl FnMut(usize) -> Result<bool>) -> Result<bool> {
    if m.u8(list + list::CHANGING)? != 0 {
        return Ok(false);
    }
    let count = containers::bounded(m.i32(list + list::COUNT)?, containers::MOST)?;
    let mut node = m.ptr(list + list::HEAD)?;
    for _ in 0..count {
        if node == 0 || m.u8(node + list::REMOVED)? != 0 {
            return Ok(false);
        }
        let item = m.ptr(node + list::ITEM)?;
        if item == 0 || !visit(item)? {
            return Ok(false);
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(node == 0)
}

fn relations(m: &Memory, entry: usize, window: usize, page: &mut Page) -> Result<bool> {
    let Some(row) = entry.checked_sub(INTERFACE) else { return Ok(false) };
    if !RELATIONS.contains(&(m.ptr(row)?.wrapping_sub(m.base), m.ptr(entry)?.wrapping_sub(m.base))) {
        return Ok(false);
    }
    let group = m.ptr(row + BOX)?;
    if group == 0 {
        return Ok(false);
    }
    let mut found = false;
    for owner in children::elements(m, window)? {
        if owner == group {
            found = true;
        } else if owner != 0 && !matches!(m.ptr(owner)?.wrapping_sub(m.base), classes::TEXT_BOX | classes::ICON) {
            return Ok(false);
        }
    }
    if !found || m.ptr(group)? != m.at(classes::OVERLAPPING_BOX) || m.ptr(group + ITEMS)? != m.at(list_box::INDEX_CLASS) {
        return Ok(false);
    }
    // An overlapping box retains inactive shields for later reuse.
    // A relationship row can mix normal, value and progress shields.
    visit(m, group + ITEMS + CONTENT, |shield| {
        if !matches!(m.ptr(shield)?.wrapping_sub(m.base), SHIELD | SHIELD_VALUE | SHIELD_PROGRESS) {
            return Ok(false);
        }
        if m.u8(shield + ACTIVE)? == 0 {
            return Ok(true);
        }
        let tag = Tag(m.u64(shield + COUNTRY)?);
        let window = m.ptr(shield + list_entry::WINDOW)?;
        if !tag.normal() || window == 0 || m.ptr(window)? != m.at(classes::WINDOW) || m.u8(window + window::DEAD)? != 0 {
            return Ok(false);
        }
        Identity::Shield(tag).publish(m, window, page)
    })
}

fn passive_list(m: &Memory, owner: usize) -> Result<bool> {
    rows(m, owner, |_, window| passive(m, window))
}

fn rows(m: &Memory, owner: usize, mut read: impl FnMut(usize, usize) -> Result<bool>) -> Result<bool> {
    let Some(root) = owner.checked_sub(list_box::ELEMENT) else { return Ok(false) };
    if m.ptr(root)? != m.at(classes::LIST_BOX) {
        return Ok(false);
    }
    visit(m, root + list_box::ROWS, |entry| {
        if m.ptr(entry)? == 0 || m.vslot(entry, 0x10)? != m.at(list_entry::PLACE) {
            return Ok(false);
        }
        let window = m.ptr(entry + list_entry::ENTRY_WINDOW)?;
        if window == 0 || m.ptr(window)? != m.at(classes::WINDOW) || m.u8(window + window::DEAD)? != 0 {
            return Ok(false);
        }
        read(entry, window)
    })
}

fn list(m: &Memory, owner: usize, page: &mut Page, _index: usize) -> Result<bool> {
    // Finish the whole list so diagnostics identify all unsupported classes.
    rows(m, owner, |entry, window| {
        let class = m.ptr(entry)?.wrapping_sub(m.base);
        let supported = match class {
            SLIDER_ENTRY => slider(m, entry, window, page)?,
            DECISION_ENTRY if entry >= INTERFACE && m.ptr(entry - INTERFACE)? == m.at(DECISION) => {
                let button = find_button(m, window, c"select_button")?;
                match crate::drawing::actions::published(button) {
                    Some(order) => Identity::Decision(order).publish(m, window, page)?,
                    None => false,
                }
            }
            _ if RELATIONS.iter().any(|&(_, entry)| entry == class) => relations(m, entry, window, page)?,
            COURT_ENTRY | OPINION_ENTRY | CULTURE_ENTRY => match Identity::read(m, entry)? {
                Some(identity) => identity.publish(m, window, page)?,
                None => false,
            },
            _ => passive(m, window)?,
        };
        if !supported {
            #[cfg(feature = "dev")]
            {
                use std::sync::{LazyLock, Mutex};
                static SEEN: LazyLock<Mutex<std::collections::HashSet<(usize, usize)>>> = LazyLock::new(Mutex::default);
                let mut seen = SEEN.lock().unwrap();
                if seen.len() < 64 && seen.insert((_index, class)) {
                    log!("drawing: unsupported GUI list page={_index} entry={class:x}");
                }
            }
            page.native_only = true;
        }
        Ok(true)
    })
}

pub(super) fn capture(m: &Memory, root: usize, page: &mut Page, index: usize) -> Result<()> {
    // Only visible subwindows of a prepared page can supply hits.
    // Include offscreen entries because a local wheel can bring them in.
    let mut pending = vec![root];
    let mut visited = std::collections::HashSet::new();
    while let Some(window) = pending.pop() {
        if !visited.insert(window) || visited.len() > 4096 {
            page.native_only = true;
            break;
        }
        for owner in children::elements(m, window)? {
            if owner == 0 || m.u8(owner + element::DEAD)? != 0 || m.u8(owner + element::VISIBLE)? == 0 {
                continue;
            }
            match m.ptr(owner)?.wrapping_sub(m.base) {
                classes::WINDOW_GUI if owner != window + window::GUI => pending.push(owner.checked_sub(window::GUI).ok_or("invalid child window")?),
                list_box::ELEMENT_CLASS if !list(m, owner, page, index)? => {
                    page.native_only = true;
                }
                _ => {}
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{
        actions::{self, Action},
        panels::{self, Context, Navigation},
        ui,
    };
    use eu4_harmony_core_native::{
        objects::{campaign::globals, Country, CountryManager, World},
        test_image::{Image, Object},
    };
    use list_box::ROWS;
    use std::{
        ffi::{c_char, CStr},
        sync::Arc,
    };

    extern "C" fn open(_: usize) -> usize {
        1
    }

    extern "C" fn button(root: usize, name: *const c_char, out: *mut usize) -> usize {
        let name = unsafe { CStr::from_ptr(name) };
        let Some(i) = [c"select_button", c"promote_button", c"demote_button"]
            .iter()
            .position(|n| *n == name)
            .or_else(|| [c"country_flag", c"button_diploaction"].iter().position(|n| *n == name))
        else {
            return 0;
        };
        unsafe { *out = *((root + 8 * (i + 1)) as *const usize) };
        1
    }

    #[test]
    fn decorative_rows_refuse_filters_listeners_and_unknown_receivers() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let _scope = ui::test_prepare(&image);
        children::test_visit(&image);
        let icon = Object::new(0x300).u64(0, (m.base + classes::ICON) as u64);
        let text = Object::new(0x300).u64(0, m.at(classes::TEXT_BOX) as u64);
        let root = Object::new(0xa80).u64(8, icon.at() as u64).u64(16, text.at() as u64);
        assert!(passive(m, root.at()).unwrap());
        for offset in [button::INPUT_FILTER, button::SIGNAL + signal::AFTER_LISTENERS, button::SIGNAL + signal::LISTENERS] {
            icon.set(offset, &1usize.to_le_bytes());
            assert!(!passive(m, root.at()).unwrap());
            icon.set(offset, &0usize.to_le_bytes());
        }
        icon.set(0, &m.at(classes::BUTTON).to_le_bytes());
        assert!(!passive(m, root.at()).unwrap());
    }

    #[test]
    fn reassigning_a_slider_changes_the_setting_of_each_held_part() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let _scope = ui::test_prepare(&image);
        children::test_visit(&image);
        let thumb = Object::new(0x300);
        let range = Object::new(0x400).u64(0, m.at(classes::SCROLLBAR) as u64).u64(scrollbar::THUMB, thumb.at() as u64);
        let root = Object::new(0xa80).u64(8, range.at() as u64);
        let controller = Object::new(0x700).u64(0, m.at(economy::CLASS) as u64);
        let row = Object::new(0x100).u64(0, m.at(SLIDER_ROW) as u64).u64(CONTROLLER, controller.at() as u64);
        let mut old = None;
        for field in SLIDERS {
            controller.set(field, &range.at().to_le_bytes());
            let mut page = Page::default();
            assert!(slider(m, row.at() + INTERFACE, root.at(), &mut page).unwrap());
            let current = page.owners[&thumb.at()];
            assert_ne!(old, Some(current));
            assert_ne!(current, page.owners[&range.at()]);
            old = Some(current);
            controller.set(field, &0usize.to_le_bytes());
        }
        assert!(!slider(m, row.at() + INTERFACE, root.at(), &mut Page::default()).unwrap());
    }

    #[test]
    fn diplomatic_shield_variants_rebind_to_the_current_target() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let _scope = ui::test_prepare(&image);
        children::test_visit(&image);
        let button = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64);
        let window = || Object::new(0xa80).u64(0, m.at(classes::WINDOW) as u64).u64(window::GUI, m.at(classes::WINDOW_GUI) as u64);
        let child = window().u64(8, button.at() as u64);
        let shield = Object::new(0x200).u64(list_entry::WINDOW, child.at() as u64).u8(ACTIVE, 1);
        let node = Object::new(0x28).u64(list::ITEM, shield.at() as u64);
        let group = Object::new(0x200)
            .u64(0, m.at(classes::OVERLAPPING_BOX) as u64)
            .u64(ITEMS, m.at(list_box::INDEX_CLASS) as u64)
            .u64(ITEMS + CONTENT, node.at() as u64)
            .i32(ITEMS + CONTENT + list::COUNT, 1);
        let root = window().u64(8, group.at() as u64);
        let row = Object::new(0xb0).u64(BOX, group.at() as u64);
        for (class, entry) in RELATIONS {
            row.set(0, &m.at(class).to_le_bytes());
            row.set(INTERFACE, &m.at(entry).to_le_bytes());
            let read = |page: &mut Page| relations(m, row.at() + INTERFACE, root.at(), page).unwrap();
            for kind in [SHIELD, SHIELD_PROGRESS, SHIELD_VALUE] {
                shield.set(0, &m.at(kind).to_le_bytes());
                for tag in [Tag(0x0100_0001_0041_5246), Tag(0x0100_0002_0047_4e45)] {
                    shield.set(COUNTRY, &tag.0.to_le_bytes());
                    let mut page = Page::default();
                    assert!(read(&mut page));
                    assert_eq!(page.owners[&button.at()], Command::Row(Identity::Shield(tag)));
                }
            }
            shield.set(0, &0usize.to_le_bytes());
            assert!(!read(&mut Page::default()));
        }
    }

    #[test]
    fn projected_rows_revalidate_the_business_key_and_the_native_receiver() {
        const PLAYER: u64 = 0x0100_0001_0041_5246;
        const PAGE: usize = 3;
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        children::test_visit(&image);
        image
            .u64(classes::WINDOW + 0x78, m.at(panels::BUTTON) as u64)
            .function(panels::BUTTON.rva(), button as *const ())
            .function(panels::OPEN.rva(), open as *const ());
        let control = || Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64);
        let primary = control();
        let promote = control();
        let demote = control();
        let text = Object::new(0x200).u64(0, m.at(classes::TEXT_BOX) as u64);
        let window = || Object::new(0xa80).u64(0, m.at(classes::WINDOW) as u64).u64(window::GUI, m.at(classes::WINDOW_GUI) as u64);
        let row = window().u64(8, primary.at() as u64).u64(16, promote.at() as u64).u64(24, demote.at() as u64).u64(32, text.at() as u64);
        let definition = Object::new(0x100).i32(INDEX, 7);
        let entry = Object::new(0x160)
            .u64(list_entry::WINDOW, row.at() as u64)
            .u64(DEFINITION, definition.at() as u64)
            .u64(SELECTED, PLAYER)
            .u64(CANDIDATE, 0x0100_0002_0047_4e45);
        let node = Object::new(0x28).u64(list::ITEM, (entry.at() + INTERFACE) as u64);
        let list = Object::new(0x300)
            .u64(0, m.at(classes::LIST_BOX) as u64)
            .u64(list_box::ELEMENT, m.at(list_box::ELEMENT_CLASS) as u64)
            .u8(list_box::ELEMENT + element::VISIBLE, 1)
            .u64(ROWS, node.at() as u64)
            .i32(ROWS + list::COUNT, 1);
        let nested = window().u8(window::GUI + element::VISIBLE, 1).u64(8, (list.at() + list_box::ELEMENT) as u64);
        let root = window().u64(8, (nested.at() + window::GUI) as u64);
        let page = Object::new(panels::ROOT + 8).u64(panels::ROOT, root.at() as u64);
        let idler = Object::new(panels::COMMON + 8)
            .i32(panels::CURRENT, PAGE as i32)
            .u64(panels::COMMON, root.at() as u64)
            .points_to(panels::TOP, Object::new(panels::TOP_WINDOW + 8))
            .vector(panels::FIRST, &[page.at() as u64; 14]);
        let world = Object::new(World::CLEARING + 1).u64(World::PLAYER, PLAYER).u64(World::MAP_MANAGER, idler.at() as u64);
        let country = Object::new(Country::OWNED_COUNT + 4).u64(Country::TAG, PLAYER).i32(Country::OWNED_COUNT, 1);
        let manager = Object::new(CountryManager::COUNT + 4).i32(CountryManager::COUNT, 2).vector(CountryManager::LIST, &[0, country.at() as u64]);
        image.u64(globals::WORLD, world.at() as u64).u64(globals::COUNTRY_MANAGER, manager.at() as u64);
        let _owner = ui::test_owner(m, idler.at());
        let _frame = ui::prepare(1).unwrap();
        let mut ready = [false; 14];
        ready[PAGE] = true;
        let controls = panels::controls(m, idler.at()).unwrap();
        let before = controls.selection();
        let player = Tag(PLAYER);
        let navigation = Arc::new(Navigation { controls, player, ready, binding: 1, generation: actions::generation() });
        let bindings = || super::super::capture(m, &navigation.controls.roots, &ready).unwrap();
        for (class, interface) in [(OPINION, OPINION_ENTRY), (CULTURE, CULTURE_ENTRY)] {
            image.u64(interface + 0x10, m.at(list_entry::PLACE) as u64);
            entry.set(0, &m.at(class).to_le_bytes());
            entry.set(INTERFACE, &m.at(interface).to_le_bytes());
            if class == OPINION {
                // A third button has no verified receiver.
                assert!(!bindings().can_project(PAGE));
                row.set(24, &0usize.to_le_bytes());
            } else {
                row.set(24, &demote.at().to_le_bytes());
            }
            let original = bindings();
            assert!(original.can_project(PAGE));
            let pressed = |owner| Action::page(Context { navigation: navigation.clone(), before }, original.action(PAGE, owner).unwrap());
            let action = pressed(promote.at());
            assert!(!action.local());
            assert!(action.still_bound(m, promote.at()).unwrap());
            assert!(pressed(text.at()).still_bound(m, text.at()).unwrap());
            idler.set(panels::CURRENT, &2u32.to_le_bytes());
            assert!(!action.still_bound(m, promote.at()).unwrap());
            idler.set(panels::CURRENT, &(PAGE as u32).to_le_bytes());
            if class == CULTURE {
                assert!(!action.still_bound(m, demote.at()).unwrap());
                definition.set(INDEX, &11i32.to_le_bytes());
            } else {
                assert!(!action.still_bound(m, primary.at()).unwrap());
                // Keep the labels, tags and receiver address but swap the roles.
                row.set(8, &promote.at().to_le_bytes());
                row.set(16, &primary.at().to_le_bytes());
                assert!(!action.still_bound(m, promote.at()).unwrap());
                row.set(8, &primary.at().to_le_bytes());
                row.set(16, &promote.at().to_le_bytes());
                assert!(action.still_bound(m, promote.at()).unwrap());
                entry.set(CANDIDATE, &0x0100_0003_0054_4143u64.to_le_bytes());
            }
            assert!(!action.still_bound(m, promote.at()).unwrap());
            assert!(!pressed(text.at()).still_bound(m, text.at()).unwrap());
            let current = bindings().action(PAGE, promote.at()).unwrap();
            let expired =
                Navigation { controls: panels::controls(m, idler.at()).unwrap(), player, ready, binding: 1, generation: actions::generation().wrapping_sub(1) };
            let retired = Action::page(Context { navigation: Arc::new(expired), before }, current);
            assert!(!retired.still_bound(m, promote.at()).unwrap());
            let other = window();
            row.set(40, &(other.at() + window::GUI).to_le_bytes());
            let unsupported = bindings();
            assert!(!unsupported.can_project(PAGE));
            assert!(unsupported.can_project(0));
            assert_eq!(unsupported.action(PAGE, promote.at()), None);
            assert!(!Action::page(Context { navigation: navigation.clone(), before }, current).still_bound(m, promote.at()).unwrap());
            row.set(40, &0usize.to_le_bytes());
            entry.set(INTERFACE, &0usize.to_le_bytes());
            assert!(!bindings().can_project(PAGE));
        }
    }
}
