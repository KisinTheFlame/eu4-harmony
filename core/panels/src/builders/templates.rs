use super::*;
use eu4_harmony_core_domain::builders::Template;
use eu4_harmony_core_native::objects::GuiEditBox;
fn adjust(mut plan: Composition, i: usize, more: bool, unlocked: [bool; 4], max_provinces: u16) -> Composition {
    if i < 4 {
        if !unlocked[i] {
            return plan;
        }
        let count = &mut plan.counts[i];
        if more {
            *count = count.saturating_add(1).min(1000);
        } else {
            *count = count.saturating_sub(1);
        }
        let total = plan.counts.iter().fold(0u16, |a, &b| a.saturating_add(b));
        let cap = total.min(max_provinces).max(1);
        plan.provinces = plan.provinces.clamp(1, cap);
    } else {
        let total = plan.counts.iter().fold(0u16, |a, &b| a.saturating_add(b));
        let cap = total.min(max_provinces).max(1);
        if more {
            plan.provinces = plan.provinces.saturating_add(1).min(cap);
        } else {
            plan.provinces = plan.provinces.saturating_sub(1).max(1);
        }
    }
    plan
}
pub(super) fn edit(p: &mut Pass, h: &Host, fleet: bool, data: Option<&Snapshot>) -> Result<()> {
    let summary = match data {
        Some(Snapshot::Templates(s)) => Some(s.as_ref()),
        _ => None,
    };
    let unlocked = summary.map_or([true, true, true, fleet], |s| s.unlocked);
    let max_provinces = summary.map_or(u16::MAX, |s| s.max_provinces);
    let mut plan = h.plans[usize::from(fleet)];
    for (i, &ok) in unlocked.iter().enumerate() {
        if !ok {
            plan.counts[i] = 0;
        }
    }
    let total = plan.counts.iter().fold(0u16, |a, &b| a.saturating_add(b));
    plan.provinces = plan.provinces.clamp(1, total.min(max_provinces).max(1));
    let kinds: &[&str] = if fleet { &["heavy", "light", "galley", "transport"] } else { &["infantry", "cavalry", "artillery"] };
    for (i, name) in kinds.iter().copied().enumerate().chain(std::iter::once((4, "province"))) {
        let amount = if i == 4 { plan.provinces } else { plan.counts[i] };
        let key = |suffix: &str| CString::new(format!("{name}_{suffix}")).unwrap();

        p.text(&key("amount"), amount.to_string())?;
        for (suffix, more) in [("increase", true), ("decrease", false)] {
            let next = adjust(plan, i, more, unlocked, max_provinces);
            let enabled = (i == 4 || unlocked[i]) && next != plan;
            p.button(ButtonNode::new(&key(suffix), Click::Action { enabled, intent: Local::Edit(next).into() }, TipSpec::Empty))?;
        }
    }
    let cost = summary.map_or_else(|| "0.00".to_owned(), |s| construction::amount(s.cost));
    p.text(c"money_amount", cost)?;
    let time_bytes = summary.map_or_else(
        || b"0".to_vec(),
        |s| {
            if s.days_unit.is_empty() {
                s.days.to_string().into_bytes()
            } else {
                [s.days.to_string().as_bytes(), b" ", s.days_unit.as_bytes()].concat()
            }
        },
    );
    if fleet {
        let maint = [summary.map_or_else(|| "0.00".to_owned(), |s| construction::amount(s.maintenance)).as_bytes(), b" \xa4"].concat();
        p.text(c"maintenance_navy_cost_value", maint)?;
        p.text(c"cannons_value", summary.map_or(0, |s| s.cannons).to_string())?;
        p.text(c"estimated_time_navy_value", time_bytes)?;
    } else {
        let maint = [summary.map_or_else(|| "0.00".to_owned(), |s| construction::amount(s.maintenance)).as_bytes(), b"\xa4"].concat();
        p.text(c"maintenance_cost_value", maint)?;
        p.text(c"manpower_value", summary.map_or(0, |s| s.manpower).to_string())?;
        p.text(c"estimated_time_value", time_bytes)?;
    }
    let w = p.widgets();
    let at = p.window().addr();
    if let Some(button) = w.button(at, c"save_template_button")? {
        let field = if fleet { c"navy_template_new_name" } else { c"land_template_new_name" };
        let edit = w.call(at, GuiWindow::FIND_EDIT_BOX, &[at, field.as_ptr() as usize])?;
        let mut save = None;
        if edit != 0 {
            let editor = edit + GuiEditBox::EDITOR;
            let value = w.call(editor, ledger::EDIT_TEXT, &[editor])?;
            if let Ok(name) = GameText::from_bytes(game_string::read(w.m, value)?) {
                save = Template { name, plan }.save(p.actor());
            }
        }

        p.button_at(button, ButtonNode::new(c"save_template_button", click(save.map(|c| Intent::Order(p.actor(), c))), TipSpec::Empty), |_, _| Ok(()))?;
    }
    Ok(())
}
#[test]
fn template_drafts_are_independent_and_require_a_unit() {
    let navy = Composition::new(true);
    assert!(!navy.valid());
    let ships = adjust(navy, 3, true, [true; 4], 10);
    assert!(ships.valid());
    assert_eq!(adjust(ships, 4, false, [true; 4], 10).provinces, 1);
    assert_eq!(adjust(ships, 4, true, [true; 4], 10).provinces, 1);
    let two_ships = adjust(ships, 3, true, [true; 4], 10);
    assert_eq!(adjust(two_ships, 4, true, [true; 4], 10).provinces, 2);
    assert_eq!(adjust(ships, 3, false, [true; 4], 10), navy);
    assert_eq!(adjust(navy, 1, true, [true, false, true, true], 10), navy);
    assert!(!adjust(Composition::new(false), 3, true, [true, true, true, false], 10).valid());
}
