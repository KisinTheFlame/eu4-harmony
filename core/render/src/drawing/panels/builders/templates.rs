use super::*;
use eu4_harmony_core_native::objects::GuiEditBox;
use eu4_harmony_core_world::domain::builders::Template;
fn adjust(mut plan: Composition, i: usize, more: bool) -> Composition {
    let count = if i == 4 { &mut plan.provinces } else { &mut plan.counts[i] };
    if more {
        *count = count.saturating_add(1)
    } else {
        *count = count.saturating_sub(1).max(u16::from(i == 4))
    }
    plan
}
pub(super) fn edit(p: &mut Pass, h: &Host, at: usize, fleet: bool) -> Result<()> {
    let plan = h.plans[usize::from(fleet)];
    let kinds: &[&str] = if fleet { &["heavy", "light", "galley", "transport"] } else { &["infantry", "cavalry", "artillery"] };
    for (i, name) in kinds.iter().copied().enumerate().chain(std::iter::once((4, "province"))) {
        let amount = if i == 4 { plan.provinces } else { plan.counts[i] };
        let key = |suffix: &str| CString::new(format!("{name}_{suffix}")).unwrap();
        p.label(at, &key("amount"), amount.to_string())?;
        for (suffix, more) in [("increase", true), ("decrease", false)] {
            let next = adjust(plan, i, more);
            if let Some(button) = p.local(at, &key(suffix), Local::Edit(next))? {
                p.w.enabled(button, next != plan)?
            }
        }
    }
    let w = p.w;
    if let Some(button) = w.button(at, c"save_template_button")? {
        let field = if fleet { c"navy_template_new_name" } else { c"land_template_new_name" };
        let edit = w.call(at, GuiWindow::FIND_EDIT_BOX, &[at, field.as_ptr() as usize])?;
        let mut save = None;
        if edit != 0 {
            let editor = edit + GuiEditBox::EDITOR;
            let value = w.call(editor, ledger::EDIT_TEXT, &[editor])?;
            if let Ok(name) = GameText::from_bytes(game_string::read(w.m, value)?) {
                save = Template { name, plan }.save(p.actor);
            }
        }
        w.enabled(button, save.is_some())?;
        if let Some(order) = save {
            p.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Order(p.actor, order));
        }
    }
    Ok(())
}
pub(super) fn project(p: &mut Pass, h: &mut Host, list: usize, fleet: bool, items: &[Template]) -> Result<()> {
    let template: &[u8] = if fleet { b"window_for_navy_template" } else { b"window_for_army_template" };
    let fields: &[&CStr] = if fleet { &[c"heavy", c"light", c"galley", c"transport"] } else { &[c"inf", c"cav", c"art"] };
    let draft = h.plans[usize::from(fleet)];
    let rows = h.rows(p.w, list, template, 0..=items.len())?;
    for (i, at) in rows.into_iter().enumerate() {
        let (name, plan) = match items.get(i) {
            Some(item) => (item.name.as_bytes(), item.plan),
            None => (b"+".as_slice(), draft),
        };
        p.label(at, c"unit_name", name)?;
        for (field, n) in fields.iter().zip(plan.counts) {
            p.label(at, field, n.to_string())?
        }
        if let Some(button) = p.local(at, c"build_button", Local::Select(Query::Train(plan)))? {
            p.w.enabled(button, plan.valid())?
        }
    }
    Ok(())
}
#[test]
fn template_drafts_are_independent_and_require_a_unit() {
    let navy = Composition::new(true);
    assert!(!navy.valid());
    let ships = adjust(navy, 3, true);
    assert!(ships.valid());
    assert_eq!(adjust(ships, 4, false).provinces, 1);
    assert_eq!(adjust(ships, 3, false), navy);
    assert!(!adjust(Composition::new(false), 3, true).valid());
}
