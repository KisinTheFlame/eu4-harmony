use super::*;
use crate::drawing::panels::tooltips::TipSet;
use eu4_harmony_core_native::{
    game_heap,
    objects::{gui::classes, list},
};
use eu4_harmony_core_world::domain::builders::LandMenu;
use panels::{lists, widgets::FrameTarget};

#[derive(Default)]
pub(super) struct Picker {
    pub templates: bool,
    live: Option<Content>,
}

// Unlike a homogeneous smooth list, the banner and body use different
// templates. The body owns a standard list, which must retire first.
pub(super) struct Content {
    outer: usize,
    templates: bool,
    navy: bool,
    pub banner: usize,
    body: usize,
    pub rows: ManagedList<usize>,
}

impl Content {
    fn current(&self, m: &Memory) -> Result<bool> {
        if m.ptr(self.outer)? != m.at(classes::SMOOTH_LIST_BOX) {
            return Ok(false);
        }
        let mut node = m.ptr(self.outer + lists::SMOOTH_FIRST)?;
        for root in [self.banner, self.body] {
            if node == 0 {
                return Ok(false);
            }
            let Some(entry) = m.ptr(node)?.checked_sub(lists::ENTRY_INTERFACE) else { return Ok(false) };
            if m.ptr(entry)? != m.at(lists::SMOOTH_ROW) || m.ptr(entry + lists::SMOOTH_WINDOW)? != root {
                return Ok(false);
            }
            node = m.ptr(node + list::NEXT)?;
        }
        Ok(node == 0)
    }
}

pub(super) fn append(w: &WidgetPass, outer: usize, template: &[u8]) -> Result<usize> {
    let m = w.m;
    let manager = GuiManager::current(m)?.ok_or("no GUI manager for recruitment")?;
    game_string::with_string(m, template, |name| {
        w.check()?;
        let entry = game_heap::new(m, lists::SMOOTH_SIZE)?;
        if let Err(error) = lists::SMOOTH_NEW.call(m, [entry, manager.addr(), name]) {
            game_heap::delete(m, entry, lists::SMOOTH_SIZE)?;
            return Err(error);
        }
        let add = || -> Result<usize> {
            w.check()?;
            let root = m.ptr(entry + lists::SMOOTH_WINDOW)?;
            if root == 0 {
                return Err("missing recruitment row template".into());
            }
            m.write(entry + lists::SMOOTH_SNAP, &[1])?;
            lists::SMOOTH_ADD.call(m, [outer, entry, 1])?;
            Ok(root)
        };
        let root = match add() {
            Ok(root) => root,
            Err(error) => {
                m.call(m.vslot(entry, 0)?, &[entry, 1])?;
                return Err(error);
            }
        };
        w.check()?;
        Ok(root)
    })
}

impl Picker {
    pub(super) fn retire(&mut self, m: &Memory) -> Result<()> {
        if let Some(mut content) = self.live.take() {
            if content.current(m)? {
                content.rows.retire(m)?;
                lists::SMOOTH_CLEAR.call(m, [content.outer])?;
            }
        }
        Ok(())
    }

    pub(super) fn content(&mut self, w: &WidgetPass, outer: usize, navy: bool) -> Result<&mut Content> {
        let reuse = match self.live.as_ref() {
            Some(c) => c.outer == outer && c.navy == navy && c.templates == self.templates && c.current(w.m)?,
            None => false,
        };
        if !reuse {
            if let Some(mut old) = self.live.take() {
                if old.outer == outer && old.current(w.m)? {
                    old.rows.retire(w.m)?;
                }
            }
            w.check()?;
            lists::SMOOTH_CLEAR.call(w.m, [outer])?;
            let template: &[u8] = match (navy, self.templates) {
                (true, _) => b"build_category_entry_naval",
                (false, true) => b"build_category_entry_land_template",
                (false, false) => b"build_category_entry_land",
            };
            let banner = append(w, outer, template)?;
            let body = append(w, outer, b"build_content_entry")?;
            let list = GuiListBox::from_addr(w.listbox(body, b"list_to_fill")?).ok_or("missing recruitment list")?;
            self.live = Some(Content { outer, templates: self.templates, navy, banner, body, rows: ManagedList::new(list) });
        }
        self.live.as_mut().ok_or_else(|| "missing recruitment content".into())
    }
}

pub(super) fn header(p: &mut Pass, host: &Host, at: usize, data: Option<&Snapshot>) -> Result<()> {
    let selected = if host.query == Some(Query::Companies) {
        1
    } else if host.land.templates {
        2
    } else {
        0
    };
    let buttons = [
        (c"build_troops_button", Local::LandTemplates(false)),
        (c"recruit_mercs_button", Local::Select(Query::Companies)),
        (c"land_templates_button", Local::LandTemplates(true)),
    ];
    for (i, (name, action)) in buttons.into_iter().enumerate() {
        if let Some(b) = p.local(at, name, action)? {
            p.w.button_frame(b, 1 + i32::from(selected == i))?;
            if let Some(Snapshot::Land(menu)) = data {
                p.tips.tip(b.0, &menu.tabs[i]);
            }
        }
    }
    Ok(())
}

pub(super) fn unit_key(kind: u8, category: u8) -> usize {
    usize::from(u16::from_le_bytes([kind, category]))
}

#[cfg(test)]
#[test]
fn special_regiments_keep_their_own_rows_and_land_map_tool() {
    assert_ne!(unit_key(0, 0), unit_key(0, 2));
    assert_ne!(unit_key(0, 2), unit_key(1, 2));
    assert_ne!(unit_key(0, 2), unit_key(0, 8));
    let tool = Query::SpecialLand { kind: 1, category: 2 };
    assert!(construction::map_tool(tool));
    assert_eq!(construction::query(Tab::Land as u32, Some(tool)), Some(tool));
    assert_eq!(construction::query(Tab::Navy as u32, Some(tool)), Some(Query::Tab(Tab::Navy)));
}

pub(super) fn project(p: &mut Pass, host: &mut Host, menu: &LandMenu) -> Result<()> {
    let root = host.root.addr();
    for (name, value) in [(c"macro_title", &menu.title), (c"force_limit", &menu.limit), (c"units_in_production", &menu.production)] {
        if let Some(field) = p.w.row_label(root, name)? {
            p.w.text(field, value.as_bytes())?;
            p.w.scripted(field.0, true)?;
        }
    }
    let outer = lists::smooth(p.w, root, b"content_list")?;
    if outer == 0 {
        return Ok(());
    }
    lists::smooth_visible(p.w, outer, true)?;
    let content = host.land.content(p.w, outer, false)?;
    let (title, icons, tips) = if content.templates {
        (&menu.template_title, [c"infantry_icon", c"cavalry_icon", c"artillery_icon"], &menu.classes)
    } else {
        (&menu.title, [c"fire_icon", c"shock_icon", c"morale_icon"], &menu.stats)
    };
    p.label(content.banner, c"title", title.as_bytes())?;
    for (icon, help) in icons.into_iter().zip(tips) {
        if let Some(at) = p.w.icon(content.banner, icon)? {
            p.tips.tip(at.0, help);
        }
    }
    let manager = GuiManager::current(p.w.m)?.ok_or("missing recruitment GUI manager")?;
    if content.templates {
        let keys = (0..=menu.templates.len()).collect::<Vec<_>>();
        let rows = content.rows.update(p.w, manager, b"window_for_army_template", &keys)?;
        for row in rows {
            let at = row.root.addr();
            let item = menu.templates.get(row.key);
            p.label(at, c"unit_name", item.map_or(&menu.create, |t| &t.name).as_bytes())?;
            for (j, field) in [c"inf", c"cav", c"art"].into_iter().enumerate() {
                p.label(at, field, item.map(|t| t.plan.counts[j].to_string()).unwrap_or_default())?;
            }
            let query = item.map_or(Query::Tab(Tab::ArmyTemplate), |t| Query::Train(t.plan));
            p.checkbox(at, false, b"build_button", Local::Select(query))?;
        }
    } else {
        let keys = menu.units.iter().map(|u| unit_key(u.kind, u.category)).collect::<Vec<_>>();
        let rows = content.rows.update(p.w, manager, b"window_for_land_units", &keys)?;
        for (row, unit) in rows.iter().zip(&menu.units) {
            let at = row.root.addr();
            p.label(at, c"unit_name", unit.name.as_bytes())?;
            p.label(at, c"base_cost", unit.cost.as_bytes())?;
            p.label(at, c"amount", unit.amount.as_bytes())?;
            if let Some(icon) = p.w.icon(at, c"icon_sailors")? {
                p.w.visible(icon.0, !unit.sailors.is_empty())?;
            }
            if let Some(field) = p.w.row_label(at, c"sailors")? {
                p.w.text(field, unit.sailors.as_bytes())?;
                p.w.visible(field.0, !unit.sailors.is_empty())?;
            }
            if let Some(icon) = p.w.icon(at, c"icon_type")? {
                p.w.frame(FrameTarget::Icon(icon), i32::from(unit.kind) + 1)?;
            }
            for (name, value) in [c"fire_offensive", c"fire_defensive", c"shock_offensive", c"shock_defensive", c"morale_offensive", c"morale_defensive"]
                .into_iter()
                .zip(unit.pips)
            {
                if let Some(icon) = p.w.icon(at, name)? {
                    p.w.frame(FrameTarget::Icon(icon), value + 1)?;
                }
            }
            let query = unit.query();
            let selected = host.query == Some(query);
            let next = if selected { Query::Tab(Tab::Land) } else { query };
            if let Some(button) = p.checkbox(at, selected, b"build_button", Local::Select(next))? {
                p.tips.pair(button.0, &unit.tooltip, &unit.delayed);
                if selected {
                    let key = DisplayedObjectId::from_addr(button.0);
                    for (index, destination) in menu.destinations.iter().enumerate() {
                        host.province_rows.insert(destination.province.get(), index);
                        host.targets.insert(destination.province.get(), key);
                    }
                }
            }
        }
    }
    Ok(())
}
