use super::*;
use eu4_harmony_core_domain::builders::NavyMenu;
use flagship::localized;
impl Pass<'_, '_> {
    pub(super) fn toggle_build<'t>(
        &mut self,
        selected: bool,
        local: Local,
        tip: impl Into<TipSpec<'t>>,
        fallback: bool,
        enabled: Option<bool>,
    ) -> Result<Option<DisplayedObjectId>> {
        let w = self.widgets();
        let root = self.window().addr();
        let mut button = w.checkbox(root, b"build_button", selected)?;
        let standard = button.is_none() && fallback;
        if standard {
            button = w.button(root, c"build_button")?;
        }
        let Some(button) = button else { return Ok(None) };
        let intent = Intent::Local(local);
        let action = match enabled {
            Some(active) => click(active.then_some(intent)),
            None if standard => Click::Action { enabled: true, intent },
            None => Click::Bound(intent),
        };
        let toggle = CheckboxNode::new(c"build_button", selected, action, tip);
        self.button_at(button, toggle.0, |_, _| Ok(()))?;
        Ok(Some(DisplayedObjectId::from_addr(button.0)))
    }
    fn ship_choice<'t>(&mut self, host: &mut Host, menu: &NavyMenu, query: Query, tip: impl Into<TipSpec<'t>>, enabled: Option<bool>) -> Result<()> {
        let selected = host.query == Some(query);
        let next = if selected { Query::Tab(Tab::Navy) } else { query };
        if let Some(key) = self.toggle_build(selected, Local::Select(next), tip, true, enabled)?.filter(|_| selected && enabled != Some(false)) {
            for (index, port) in menu.rows.iter().enumerate() {
                host.province_rows.insert(port.province.get(), index);
                host.targets.insert(port.province.get(), key);
            }
        }
        Ok(())
    }
    fn ship(&mut self, host: &mut Host, menu: &NavyMenu, i: usize) -> Result<()> {
        let unit = &menu.units[i];
        self.text(c"unit_name", unit.name.as_bytes())?;
        self.text(c"base_cost", unit.cost.as_bytes())?;
        self.text(c"amount", unit.amount.as_bytes())?;
        self.text(c"sailors", unit.sailors.as_bytes())?;
        self.text(c"trade_power", unit.trade_power.as_bytes())?;
        self.text(c"size_value", unit.hull_size.as_bytes())?;
        self.text(c"cannons_value", unit.cannons.as_bytes())?;
        self.text(c"speed_value", unit.speed.as_bytes())?;

        self.icon(c"icon_type", Some(i32::from(unit.kind) + 1), TipSpec::Empty)?;
        self.ship_choice(host, menu, unit.query, (&unit.tooltip, &unit.delayed), None)
    }
}
#[derive(Clone, Copy)]
enum Section {
    Banner,
    Ships,
    Flagship,
    TemplateBanner,
    Templates,
    Create,
}
impl Section {
    fn spec(self) -> RowSpec<'static> {
        let template: &[u8] = match self {
            Self::Banner => b"build_category_entry_naval",
            Self::TemplateBanner => b"build_category_entry_navy_template",
            _ => b"build_content_entry",
        };
        RowSpec::new(self as usize, template)
    }
}
// As in 0x1210510, naval units, the flagship, fleet templates, and the
// template creator occupy distinct smooth-list sections under two banners.

pub(super) fn project(p: &mut Pass, host: &mut Host, menu: &NavyMenu) -> Result<()> {
    use Section::*;
    if matches!(host.query, Some(Query::Train(plan)) if plan.fleet && !menu.templates.iter().any(|t| t.plan == plan)) {
        host.select(Some(Query::Tab(Tab::Navy)));
    }
    let title = localized(p.memory(), c"MACRO_NAVAL_UNITS")?;
    land::limits(p, &title, &menu.limit, &menu.production)?;
    let keys = menu.units.iter().map(|u| land::unit_key(u.kind, u.category));
    if panels::lists::smooth(p.widgets(), p.window().addr(), b"content_list")? == 0 {
        p.list_visible(ListSpec::list(b"content_list"), true)?;
        return p.page_rows(b"content_list", host.query, b"window_for_naval_units", keys, |p, i| p.ship(host, menu, i));
    }
    let mut sections = vec![Banner];
    if !menu.units.is_empty() {
        sections.push(Ships);
        if menu.flagship {
            sections.push(Flagship);
        }
    }
    if menu.templates_dlc {
        sections.push(TemplateBanner);
        if !menu.templates.is_empty() {
            sections.push(Templates);
        }
        sections.push(Create);
    }
    let mut resized = false;
    p.rows(ListSpec::smooth(b"content_list").visible(true), sections.iter().copied().map(Section::spec), |p, i| {
        let list = b"list_to_fill";
        match sections[i] {
            Banner | TemplateBanner => {
                let (text, icons) = if matches!(sections[i], Banner) {
                    (
                        title.clone(),
                        [(c"trade_power_icon", c"TRADE_POWER"), (c"hullsize_icon", c"HULLSIZE"), (c"cannons_icon", c"CANNONS"), (c"speed_icon", c"SAILSPEED")],
                    )
                } else {
                    (
                        localized(p.memory(), c"MACRO_NAVY_TEMPLATE")?,
                        [(c"big_icon", c"HEAVY_SHIP"), (c"light_icon", c"LIGHT_SHIP"), (c"galley_icon", c"GALLEY"), (c"transport_icon", c"TRANSPORT")],
                    )
                };
                p.text(c"title", text.as_bytes())?;
                for (icon, key) in icons {
                    p.image(IconNode::new(icon, &localized(p.memory(), key)?))?;
                }
                return Ok(());
            }
            Ships => p.list(list, b"window_for_naval_units", keys.clone(), |p, i| p.ship(host, menu, i)),
            Flagship => p.list(list, b"window_for_naval_units", [0], |p, _| {
                p.text(c"unit_name", localized(p.memory(), c"MACRO_BUILD_FLAGSHIP")?.as_bytes())?;
                p.text(c"base_cost", menu.base_cost.as_bytes())?;
                p.text(c"amount", b"")?;
                p.text(c"sailors", menu.sailors.as_bytes())?;
                for key in [c"trade_power", c"size_value", c"cannons_value", c"speed_value"] {
                    p.text(key, b"?")?;
                }
                p.icon(c"icon_type", Some(10), TipSpec::Empty)?;
                p.ship_choice(host, menu, Query::Flagship, (&menu.tooltip, &menu.delayed), Some(menu.enabled))
            }),
            Templates | Create => {
                let create = matches!(sections[i], Create);
                let count = if create { 1 } else { menu.templates.len() };
                p.list(list, b"window_for_navy_template", 0..count, |p, i| {
                    let item = menu.templates.get(i).filter(|_| !create);
                    let title = match item {
                        Some(t) => t.name.clone(),
                        None => localized(p.memory(), c"MACRO_ADD_LAND_TEMPLATE")?,
                    };
                    p.text(c"unit_name", title.as_bytes())?;
                    for (j, field) in [c"heavy", c"light", c"galley", c"transport"].into_iter().enumerate() {
                        p.text(field, item.map(|t| t.plan.counts[j].to_string()).unwrap_or_default())?;
                    }
                    let delete = item
                        .zip(menu.template_deletes.get(i))
                        .and_then(|(t, prompt)| t.delete(p.actor()).map(|cmd| Intent::Prompt(p.actor(), cmd, Box::new(prompt.clone()))));
                    p.button(ButtonNode::new(c"delete_button", click(delete), TipSpec::Empty).show(Scripted(!create)))?;
                    if let Some(item) = item {
                        p.ship_choice(host, menu, Query::Train(item.plan), TipSpec::Empty, None)
                    } else {
                        p.toggle_build(false, Local::Select(Query::Tab(Tab::FleetTemplate)), TipSpec::Empty, true, None)?;
                        Ok(())
                    }
                })
            }
        }?;
        resized |= construction::fit_list_to_fill(p)?;
        Ok(())
    })?;
    if resized {
        construction::relayout_content(p)?;
    }
    Ok(())
}
