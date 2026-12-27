//! The designer has its own publication demand, independent of either
//! launcher. The native editor holds the name until the player clicks Build.
use super::*;
use crate::drawing::publication::{OrderedCommand, ProvinceId};
use eu4_harmony_core_native::{
    hooked_memory,
    objects::{gui::classes, list, GuiEditBox},
    replace_hook,
};
use eu4_harmony_core_world::domain::{
    builders::{Designer, FlagshipDesign, NavyMenu},
    CheckedCall,
};
use panels::{lists, provinces, tooltips::TipSet, widgets::FrameTarget};

#[derive(Clone, Copy, PartialEq, Eq)]
struct NavyShape {
    outer: usize,
    has_units: bool,
    flagship: bool,
    templates_dlc: bool,
    has_templates: bool,
}

#[derive(Default)]
pub(super) struct NavyPicker {
    live: Option<NavyContent>,
}

struct NavySection {
    body: usize,
    rows: ManagedList<usize>,
}

struct NavyContent {
    shape: NavyShape,
    naval_banner: usize,
    ships: Option<NavySection>,
    flagship: Option<NavySection>,
    template_banner: Option<usize>,
    templates: Option<NavySection>,
    create_template: Option<NavySection>,
}

impl NavyContent {
    fn roots(&self) -> Vec<usize> {
        let mut out = vec![self.naval_banner];
        if let Some(s) = &self.ships {
            out.push(s.body);
        }
        if let Some(s) = &self.flagship {
            out.push(s.body);
        }
        if let Some(b) = self.template_banner {
            out.push(b);
        }
        if let Some(s) = &self.templates {
            out.push(s.body);
        }
        if let Some(s) = &self.create_template {
            out.push(s.body);
        }
        out
    }

    fn current(&self, m: &Memory) -> Result<bool> {
        if m.ptr(self.shape.outer)? != m.at(classes::SMOOTH_LIST_BOX) {
            return Ok(false);
        }
        let mut node = m.ptr(self.shape.outer + lists::SMOOTH_FIRST)?;
        for root in self.roots() {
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

    fn retire_lists(&mut self, m: &Memory) -> Result<()> {
        for section in [&mut self.ships, &mut self.flagship, &mut self.templates, &mut self.create_template].into_iter().flatten() {
            section.rows.retire(m)?;
        }
        Ok(())
    }
}

fn append_section(w: &WidgetPass, outer: usize) -> Result<NavySection> {
    let body = land::append(w, outer, b"build_content_entry")?;
    let list = GuiListBox::from_addr(w.listbox(body, b"list_to_fill")?).ok_or("missing naval recruitment list")?;
    Ok(NavySection { body, rows: ManagedList::new(list) })
}

impl NavyPicker {
    pub(super) fn retire(&mut self, m: &Memory) -> Result<()> {
        if let Some(mut content) = self.live.take() {
            if content.current(m)? {
                content.retire_lists(m)?;
                lists::SMOOTH_CLEAR.call(m, [content.shape.outer])?;
            }
        }
        Ok(())
    }

    fn content(&mut self, w: &WidgetPass, shape: NavyShape) -> Result<&mut NavyContent> {
        let reuse = match self.live.as_ref() {
            Some(c) => c.shape == shape && c.current(w.m)?,
            None => false,
        };
        if !reuse {
            if let Some(mut old) = self.live.take() {
                if old.shape.outer == shape.outer && old.current(w.m)? {
                    old.retire_lists(w.m)?;
                }
            }
            w.check()?;
            lists::SMOOTH_CLEAR.call(w.m, [shape.outer])?;
            let naval_banner = land::append(w, shape.outer, b"build_category_entry_naval")?;
            let ships = shape.has_units.then(|| append_section(w, shape.outer)).transpose()?;
            let flagship = (shape.has_units && shape.flagship).then(|| append_section(w, shape.outer)).transpose()?;
            let template_banner = shape.templates_dlc.then(|| land::append(w, shape.outer, b"build_category_entry_navy_template")).transpose()?;
            let templates = (shape.templates_dlc && shape.has_templates).then(|| append_section(w, shape.outer)).transpose()?;
            let create_template = shape.templates_dlc.then(|| append_section(w, shape.outer)).transpose()?;
            self.live = Some(NavyContent { shape, naval_banner, ships, flagship, template_banner, templates, create_template });
        }
        self.live.as_mut().ok_or_else(|| "missing naval recruitment content".into())
    }
}

const OWNER: usize = 0x1430;
const ROOT: usize = 0x570;
use panels::widgets::SPRITE;
static DISPLAY_NAME: CheckedCall<1> = CheckedCall::direct(0x10f93b8, "e8 f3 b7 43 00", "Display the flagship name");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x80df33, "48 81 c6 30 14 00 00 48 8b 3e 48 8b 8f 70 05 00 00 80 b9 f5 00 00 00 00", "Flagship designer window").uses(&[
            OWNER,
            ROOT,
            GuiWindow::OPEN,
        ]),
        Point::keep(0x80df54, "ff 50 60", "Raise the flagship designer").uses(&[RAISE]),
        Point::keep(0x10fa7c6, "ff 90 b8 00 00 00", "Find the flagship name editor").uses(&[GuiWindow::FIND_EDIT_BOX]),
        Point::keep(0x10f9357, "48 8b 87 c8 00 00 00 48 8b 98 80 00 00 00", "Set generated ship name").uses(&[GuiEditBox::EDITOR, provinces::SET_EDITOR_TEXT]),
        DISPLAY_NAME.point(),
        Point::keep(0x10fa19b, "48 81 c1 c8 00 00 00 48 8b 01 ff 90 98 00 00 00", "Read the edited ship name").uses(&[GuiEditBox::EDITOR, ledger::EDIT_TEXT]),
        Point::keep(0x10fbc9f, "4c 8b 80 20 01 00 00", "Find modification toggle").uses(&[GuiWindow::FIND_CHECKBOX]),
        Point::keep(0x10f9af4, "48 8b b0 b0 02 00 00", "Selected modification sprite").uses(&[SPRITE]),
        Point::replace_hook(0x10f9280, "40 55 53 56 57 41 54 41 55", "Project the published flagship design", &UPDATE),
        Point::replace_hook(0x10faf00, "48 89 5c 24 18 55 56 57", "Published flagship help", &HELP),
    ]
}

// The native refresh and hover both follow the owner's live country and
// province. The GUI never sets those fields, even for a province click.
replace_hook! {UPDATE(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=0;
    Replace::Return
}}
replace_hook! {HELP(ctx)=>{
    if !panels::uses_ordered_inputs(){return Replace::Original}
    ctx.rax=0;
    if ctx.r8!=0 && panels::on_gui_thread() {
        if let Some(tip)=tooltips::lookup(DisplayedObjectId::from_addr(ctx.rdx)) {
            let m=hooked_memory();
            ctx.rax=usize::from(game_string::append_checked(&m,ctx.r8,&tip.main).is_ok()
                && game_string::append_checked(&m,ctx.r8+game_string::OBJECT,&tip.delayed).is_ok());
        }
    }
    Replace::Return
}}

fn localized(m: &Memory, key: &CStr) -> Result<GameText> {
    GameText::from_bytes(game_string::localized(m, key.as_ptr() as usize)?).map_err(|_| "flagship text exceeds capacity".into())
}

// As in 0x1210510, naval units, the flagship, fleet templates, and the
// template creator occupy distinct smooth-list sections under two banners.
pub(super) fn navy(p: &mut Pass, host: &mut Host, menu: &NavyMenu) -> Result<()> {
    let root = host.root.addr();
    let title = localized(p.w.m, c"MACRO_NAVAL_UNITS")?;
    for (name, value) in [(c"macro_title", &title), (c"force_limit", &menu.limit), (c"units_in_production", &menu.production)] {
        if let Some(field) = p.w.row_label(root, name)? {
            p.w.text(field, value.as_bytes())?;
            p.w.scripted(field.0, true)?;
        }
    }
    let outer = lists::smooth(p.w, root, b"content_list")?;
    if outer == 0 {
        // Fallback for a replacement .gui exposing a flat standard listbox.
        let list = p.w.listbox(root, b"content_list")?;
        if list == 0 {
            return Ok(());
        }
        p.w.visible(list + GuiListBox::ELEMENT, true)?;
        let keys = menu.units.iter().map(|u| land::unit_key(u.kind, u.category)).collect::<Vec<_>>();
        let rows = host.rows(p.w, list, b"window_for_naval_units", keys.into_iter())?;
        for (at, unit) in rows.into_iter().zip(&menu.units) {
            project_ship_row(p, &mut host.province_rows, &mut host.targets, host.query, &menu.rows, at, unit)?;
        }
        return Ok(());
    }
    lists::smooth_visible(p.w, outer, true)?;
    let shape = NavyShape {
        outer,
        has_units: !menu.units.is_empty(),
        flagship: menu.flagship,
        templates_dlc: menu.templates_dlc,
        has_templates: !menu.templates.is_empty(),
    };
    let manager = GuiManager::current(p.w.m)?.ok_or("missing navy GUI manager")?;
    let query = host.query;
    let content = host.navy.content(p.w, shape)?;
    p.label(content.naval_banner, c"title", title.as_bytes())?;
    for (icon, key) in [(c"trade_power_icon", c"TRADE_POWER"), (c"hullsize_icon", c"HULLSIZE"), (c"cannons_icon", c"CANNONS"), (c"speed_icon", c"SAILSPEED")] {
        if let Some(at) = p.w.icon(content.naval_banner, icon)? {
            p.tips.tip(at.0, &localized(p.w.m, key)?);
        }
    }
    if let Some(ships) = &mut content.ships {
        let keys = menu.units.iter().map(|u| land::unit_key(u.kind, u.category)).collect::<Vec<_>>();
        let rows = ships.rows.update(p.w, manager, b"window_for_naval_units", &keys)?;
        for (row, unit) in rows.iter().zip(&menu.units) {
            project_ship_row(p, &mut host.province_rows, &mut host.targets, query, &menu.rows, row.root.addr(), unit)?;
        }
    }
    if let Some(flagship_sec) = &mut content.flagship {
        let rows = flagship_sec.rows.update(p.w, manager, b"window_for_naval_units", &[0])?;
        if let Some(row) = rows.first() {
            let at = row.root.addr();
            let flag_name = localized(p.w.m, c"MACRO_BUILD_FLAGSHIP")?;
            p.label(at, c"unit_name", flag_name.as_bytes())?;
            p.label(at, c"base_cost", menu.base_cost.as_bytes())?;
            p.label(at, c"amount", b"")?;
            p.label(at, c"sailors", menu.sailors.as_bytes())?;
            for key in [c"trade_power", c"size_value", c"cannons_value", c"speed_value"] {
                p.label(at, key, b"?")?;
            }
            if let Some(icon) = p.w.icon(at, c"icon_type")? {
                p.w.visible(icon.0, true)?;
                p.w.frame(FrameTarget::Icon(icon), 10)?;
            }
            let selected = query == Some(Query::Flagship);
            let next = if selected { Query::Tab(Tab::Navy) } else { Query::Flagship };
            if let Some(toggle) = match p.checkbox(at, selected, b"build_button", Local::Select(next))? {
                Some(toggle) => Some(toggle),
                None => p.local(at, c"build_button", Local::Select(next))?,
            } {
                let key = DisplayedObjectId::from_addr(toggle.0);
                p.w.enabled(toggle, menu.enabled)?;
                p.tips.pair(toggle.0, &menu.tooltip, &menu.delayed);
                if !menu.enabled {
                    p.wanted.remove(&key);
                } else if selected {
                    for (index, port) in menu.rows.iter().enumerate() {
                        host.province_rows.insert(port.province.get(), index);
                        host.targets.insert(port.province.get(), key);
                    }
                }
            }
        }
    }
    if let Some(banner) = content.template_banner {
        let tpl_title = localized(p.w.m, c"MACRO_NAVY_TEMPLATE")?;
        p.label(banner, c"title", tpl_title.as_bytes())?;
        for (icon, key) in [(c"big_icon", c"HEAVY_SHIP"), (c"light_icon", c"LIGHT_SHIP"), (c"galley_icon", c"GALLEY"), (c"transport_icon", c"TRANSPORT")] {
            if let Some(at) = p.w.icon(banner, icon)? {
                p.tips.tip(at.0, &localized(p.w.m, key)?);
            }
        }
    }
    if let Some(templates_sec) = &mut content.templates {
        let keys = (0..menu.templates.len()).collect::<Vec<_>>();
        let rows = templates_sec.rows.update(p.w, manager, b"window_for_navy_template", &keys)?;
        for (row, item) in rows.iter().zip(&menu.templates) {
            let at = row.root.addr();
            p.label(at, c"unit_name", item.name.as_bytes())?;
            for (j, field) in [c"heavy", c"light", c"galley", c"transport"].into_iter().enumerate() {
                p.label(at, field, item.plan.counts[j].to_string())?;
            }
            if let Some(del) = p.w.button(at, c"delete_button")? {
                p.w.scripted(del.0, true)?;
            }
            let target = Query::Train(item.plan);
            let selected = query == Some(target);
            let next = if selected { Query::Tab(Tab::Navy) } else { target };
            if let Some(toggle) = match p.checkbox(at, selected, b"build_button", Local::Select(next))? {
                Some(toggle) => Some(toggle),
                None => p.local(at, c"build_button", Local::Select(next))?,
            } {
                if selected {
                    let key = DisplayedObjectId::from_addr(toggle.0);
                    for (index, port) in menu.rows.iter().enumerate() {
                        host.province_rows.insert(port.province.get(), index);
                        host.targets.insert(port.province.get(), key);
                    }
                }
            }
        }
    }
    if let Some(create_sec) = &mut content.create_template {
        let rows = create_sec.rows.update(p.w, manager, b"window_for_navy_template", &[0])?;
        if let Some(row) = rows.first() {
            let at = row.root.addr();
            let create = localized(p.w.m, c"MACRO_ADD_LAND_TEMPLATE")?;
            p.label(at, c"unit_name", create.as_bytes())?;
            for field in [c"heavy", c"light", c"galley", c"transport"] {
                p.label(at, field, b"")?;
            }
            if let Some(del) = p.w.button(at, c"delete_button")? {
                p.w.scripted(del.0, false)?;
            }
            let next = Query::Tab(Tab::FleetTemplate);
            if p.checkbox(at, false, b"build_button", Local::Select(next))?.is_none() {
                p.local(at, c"build_button", Local::Select(next))?;
            }
        }
    }
    Ok(())
}

fn project_ship_row(
    p: &mut Pass,
    province_rows: &mut BTreeMap<u32, usize>,
    targets: &mut BTreeMap<u32, DisplayedObjectId>,
    active_query: Option<Query>,
    ports: &[Row],
    at: usize,
    unit: &eu4_harmony_core_world::domain::builders::NavyUnit,
) -> Result<()> {
    p.label(at, c"unit_name", unit.name.as_bytes())?;
    p.label(at, c"base_cost", unit.cost.as_bytes())?;
    p.label(at, c"amount", unit.amount.as_bytes())?;
    p.label(at, c"sailors", unit.sailors.as_bytes())?;
    p.label(at, c"trade_power", unit.trade_power.as_bytes())?;
    p.label(at, c"size_value", unit.hull_size.as_bytes())?;
    p.label(at, c"cannons_value", unit.cannons.as_bytes())?;
    p.label(at, c"speed_value", unit.speed.as_bytes())?;
    if let Some(icon) = p.w.icon(at, c"icon_type")? {
        p.w.visible(icon.0, true)?;
        p.w.frame(FrameTarget::Icon(icon), i32::from(unit.kind) + 1)?;
    }
    let selected = active_query == Some(unit.query);
    let next = if selected { Query::Tab(Tab::Navy) } else { unit.query };
    if let Some(toggle) = match p.checkbox(at, selected, b"build_button", Local::Select(next))? {
        Some(toggle) => Some(toggle),
        None => p.local(at, c"build_button", Local::Select(next))?,
    } {
        p.tips.pair(toggle.0, &unit.tooltip, &unit.delayed);
        if selected {
            let key = DisplayedObjectId::from_addr(toggle.0);
            for (index, port) in ports.iter().enumerate() {
                province_rows.insert(port.province.get(), index);
                targets.insert(port.province.get(), key);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Cancel,
    Hull(u8),
    Toggle(u32),
    Name,
    Build,
}

struct Window {
    root: HostWindowId,
    context: PublicationRoot,
    design: FlagshipDesign,
    generate_name: bool,
    shown: bool,
    bindings: BindingSet<(FlagshipDesign, Edit)>,
    list: Option<ManagedList<u32>>,
}

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}
static DEMAND: PageDemands = PageDemands::new();

pub(super) fn live(m: &Memory, idler: usize) -> Result<Option<HostWindowId>> {
    if idler == 0 {
        return Ok(None);
    }
    let owner = m.ptr(idler + OWNER)?;
    let root = if owner == 0 { 0 } else { m.ptr(owner + ROOT)? };
    Ok((root != 0 && m.u8(root + GuiWindow::DEAD)? == 0).then(|| HostWindowId::from_addr(root)))
}

pub(super) fn reset() {
    if let Some(window) = WINDOW.take() {
        tooltips::retire_host(window.root);
    }
    DEMAND.reset();
}

pub(super) fn close(m: &Memory, idler: usize) -> Result<()> {
    if let Some(window) = WINDOW.take() {
        window.retire(m, idler)?;
    }
    Ok(())
}

pub(in crate::drawing::panels) fn open(m: &Memory, idler: usize, context: PublicationRoot, province: ProvinceId) -> Result<()> {
    let Some(context) = panels::ordered_root().filter(|r| r.same_context(&context) && r.viewer.acting_country().is_some()) else { return Ok(()) };
    let Some(root) = live(m, idler)? else { return Ok(()) };
    let toggling =
        WINDOW.with_borrow(|state| state.as_ref().is_some_and(|s| s.root == root && s.context.same_context(&context) && s.design.province == province));
    close(m, idler)?;
    if !toggling {
        let window =
            Window { root, context, design: FlagshipDesign::new(province), generate_name: true, shown: false, bindings: BindingSet::default(), list: None };
        window.request()?;
        WINDOW.set(Some(window));
    }
    invalidate();
    Ok(())
}

fn editor(w: &WidgetPass, root: usize) -> Result<GuiEditBox> {
    let at = w.call(root, GuiWindow::FIND_EDIT_BOX, &[root, c"flagship_name".as_ptr() as usize])?;
    GuiEditBox::from_addr(at).filter(|_| w.m.ptr(at) == Ok(w.m.at(classes::EDIT_BOX))).ok_or_else(|| "missing flagship name editor".into())
}

fn edited_name(w: &WidgetPass, root: usize) -> Result<GameText> {
    let at = editor(w, root)?.editor().addr();
    let value = w.call(at, ledger::EDIT_TEXT, &[at])?;
    GameText::from_bytes(game_string::read(w.m, value)?).map_err(|_| "flagship name exceeds capacity".into())
}

fn sprite(w: &WidgetPass, at: usize, texture: &[u8]) -> Result<()> {
    game_string::with_string(w.m, texture, |name| w.set(at, SPRITE, &[at, name]))
}

fn label(w: &WidgetPass, root: usize, name: &CStr, text: &GameText) -> Result<Option<Label>> {
    let field = w.row_label(root, name)?;
    if let Some(field) = field {
        w.text(field, text.as_bytes())?;
    }
    Ok(field)
}

fn published<'a>(root: HostWindowId, lease: &'a PublicationLease<'_>) -> Option<&'a Designer> {
    let ResolvedDemand::Builders(snapshot) = DEMAND.read(&root, lease)? else { return None };
    let Snapshot::Designer(data) = snapshot.as_ref() else { return None };
    Some(data)
}

impl Window {
    fn request(&self) -> Result<()> {
        let query = if self.generate_name { Query::DesignName(self.design) } else { Query::Design(self.design) };
        DEMAND
            .request(self.root, self.context, DemandKey::new(DemandScope::Viewer, PureOperation::Builders(query)))
            .map_err(|e| format!("flagship demand {e:?}"))?;
        Ok(())
    }

    fn retire(mut self, m: &Memory, idler: usize) -> Result<()> {
        self.bindings.clear();
        DEMAND.remove(&self.root);
        tooltips::retire_host(self.root);
        let valid = || panels::uses_ordered_inputs() && live(m, idler) == Ok(Some(self.root));
        if valid() {
            let w = WidgetPass::new(m, &valid);
            w.window(self.root.addr(), false)?;
            if let Some(list) = self.list.as_mut() {
                list.retire(m)?;
            }
        }
        Ok(())
    }

    fn project(&mut self, w: &WidgetPass, lease: &PublicationLease<'_>, data: &Designer) -> Result<()> {
        let root = self.root.addr();
        let mut wanted = BTreeMap::new();
        let mut tips = BTreeMap::new();
        if self.generate_name {
            let edit = editor(w, root)?;
            let at = edit.editor().addr();
            game_string::with_string(w.m, data.name.as_bytes(), |s| w.set(at, provinces::SET_EDITOR_TEXT, &[at, s]))?;
            DISPLAY_NAME.target().call(w.m, [edit.addr()])?;
            w.check()?;
            self.generate_name = false;
        }
        label(w, root, c"flagship_designer_title", &data.province)?;
        label(w, root, c"nr_modifications", &data.count)?;
        if let Some(field) = label(w, root, c"total_cost_maintenance", &data.maintenance)? {
            tips.tip(field.0, &data.maintenance_tip);
        }
        if let Some(icon) = w.icon(root, c"flagship_icon")? {
            tips.pair(icon.0, &localized(w.m, c"FLAGSHIP_ICON_TEXT")?, &data.icon_tip);
        }
        for (field, icon, key, value) in [
            (c"trade_power_value", c"trade_power_icon", c"TRADE_POWER", &data.trade),
            (c"hull_size_value", c"hull_size_icon", c"HULLSIZE", &data.hull_size),
            (c"cannons_value", c"cannons_icon", c"CANNONS", &data.cannons),
            (c"speed_value", c"speed_icon", c"SAILSPEED", &data.speed),
        ] {
            let tip = localized(w.m, key)?;
            if let Some(field) = label(w, root, field, value)? {
                tips.tip(field.0, &tip);
            }
            if let Some(icon) = w.icon(root, icon)? {
                tips.tip(icon.0, &tip);
            }
        }
        for (name, action) in [
            (c"heavy_checkbox", Edit::Hull(3)),
            (c"light_checkbox", Edit::Hull(4)),
            (c"galley_checkbox", Edit::Hull(5)),
            (c"random_name", Edit::Name),
            (c"cancel", Edit::Cancel),
            (c"build", Edit::Build),
        ] {
            let Some(button) = w.button(root, name)? else { continue };
            match action {
                Edit::Hull(hull) => w.button_frame(button, 1 + i32::from(hull == data.design.hull))?,
                Edit::Name => tips.tip(button.0, &localized(w.m, c"FLAGSHIP_RANDOM_NAME")?),
                Edit::Build => {
                    tips.tip(button.0, &data.tooltip);
                    w.enabled(button, data.enabled)?;
                    if !data.enabled {
                        continue;
                    }
                }
                _ => {}
            }
            wanted.insert(DisplayedObjectId::from_addr(button.0), (self.design, action));
        }
        for (key, id) in [c"modification_1", c"modification_2", c"modification_3"].into_iter().zip(data.design.modifications) {
            let Some(icon) = w.icon(root, key)? else { continue };
            if let Some(item) = data.modifications.iter().find(|item| Some(item.id) == id) {
                sprite(w, icon.0, item.texture.as_bytes())?;
                tips.pair(icon.0, &item.title, &item.effects);
            } else {
                sprite(w, icon.0, b"GFX_playeraiprefs_question_mark")?;
                tips.tip(icon.0, &localized(w.m, c"FLAGSHIP_YOU_CAN_SELECT_MODIFICATION")?);
            }
        }
        if let Some(list) = GuiListBox::from_addr(w.listbox(root, b"modifications")?) {
            let manager = GuiManager::current(w.m)?.ok_or("missing flagship GUI manager")?;
            let list = self.list.get_or_insert_with(|| ManagedList::new(list));
            let keys = data.modifications.iter().map(|item| item.id).collect::<Vec<_>>();
            let rows = list.update(w, manager, b"flagship_modification_entry", &keys)?;
            for (row, item) in rows.iter().zip(&data.modifications) {
                let at = row.root.addr();
                label(w, at, c"title", &item.title)?;
                label(w, at, c"modifier", &item.modifier)?;
                label(w, at, c"maintenance_cost", &item.maintenance)?;
                if let Some(icon) = w.icon(at, c"modification_icon")? {
                    sprite(w, icon.0, item.texture.as_bytes())?;
                }
                let Some(toggle) = w.checkbox(at, b"button", item.selected)? else { continue };
                w.enabled(toggle, item.enabled)?;
                tips.pair(toggle.0, &item.title, &item.tooltip);
                if item.enabled {
                    wanted.insert(DisplayedObjectId::from_addr(toggle.0), (self.design, Edit::Toggle(item.id)));
                }
            }
        }
        let host = self.root;
        self.bindings.sync(host, wanted, |button, (design, action)| button.local(move |m, idler| apply_edit(m, idler.addr(), host, design, action)))?;
        if !tooltips::publish_host(host, lease.sequence(), tips) {
            return Err("flagship tooltip capacity".into());
        }
        if !self.shown {
            w.set(root, RAISE, &[root])?;
            w.window(root, true)?;
            self.shown = true;
        }
        let actor = lease.root().viewer.seen_as();
        w.refresh_scripted_host(root, actor, actor)
    }
}

fn apply_edit(m: &Memory, idler: usize, host: HostWindowId, design: FlagshipDesign, action: Edit) -> Result<ApplyOutcome> {
    let Some(context) = panels::ordered_root() else { return Ok(ApplyOutcome::Handled) };
    let current = WINDOW.with_borrow(|window| {
        window.as_ref().is_some_and(|s| {
            s.root == host
                && s.shown
                && s.context.same_context(&context)
                && s.design.province == design.province
                && (action == Edit::Cancel || (!s.generate_name && s.design == design))
        })
    });
    if !current || live(m, idler)? != Some(host) || m.u8(host.addr() + GuiWindow::OPEN)? == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    match action {
        Edit::Cancel => close(m, idler)?,
        Edit::Build => {
            let Some(actor) = context.viewer.acting_country() else { return Ok(ApplyOutcome::Handled) };
            let valid = || live(m, idler) == Ok(Some(host)) && panels::ordered_root().is_some_and(|root| context.same_context(&root));
            let w = WidgetPass::new(m, &valid);
            let name = edited_name(&w, host.addr())?;
            let order = panels::with_active_lease(|lease| {
                let data = published(host, lease)?;
                if data.design != design || !data.enabled {
                    return None;
                }
                data.build(name)
            })
            .flatten();
            let Some(order) = order else { return Ok(ApplyOutcome::Handled) };
            let command = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Builders(order) };
            panels::map_prompts::submit(context, [command]).map_err(|e| format!("flagship admission {e:?}"))?;
            close(m, idler)?;
        }
        _ => WINDOW.with_borrow_mut(|window| -> Result<()> {
            let Some(s) = window.as_mut() else { return Ok(()) };
            match action {
                Edit::Hull(kind) => s.design.hull = kind,
                Edit::Toggle(id) => s.design.toggle(id),
                Edit::Name => {
                    // Even two consecutive requests for the same hull must
                    // wait for a newly generated name.
                    DEMAND.remove(&s.root);
                    s.generate_name = true;
                }
                _ => unreachable!(),
            }
            // Retain the old receivers until replacement. Their design
            // check consumes stale clicks without reaching native handlers.
            s.request()
        })?,
    }
    Ok(ApplyOutcome::Rebuild)
}

pub(super) fn update(m: &Memory, idler: usize, lease: &PublicationLease<'_>, valid: &dyn Fn() -> bool) -> Result<()> {
    let Some(mut window) = WINDOW.take() else { return Ok(()) };
    let root = window.root;
    let current = || valid() && live(m, idler) == Ok(Some(root));
    let step = (|| -> Result<bool> {
        if !current() || !window.context.same_context(&lease.root()) || (window.shown && m.u8(root.addr() + GuiWindow::OPEN)? == 0) {
            return Ok(false);
        }
        window.request()?;
        if let Some(data) = published(root, lease) {
            if data.design != window.design {
                return Ok(false);
            }
            window.project(&WidgetPass::new(m, &current), lease, data)?;
        } else if !DEMAND.awaiting_publication(&root, lease) {
            return Ok(false);
        }
        Ok(current())
    })();
    if matches!(step, Ok(true)) {
        WINDOW.set(Some(window));
    } else {
        window.retire(m, idler)?;
    }
    step.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::{gui::window_gui, GuiEditor},
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn the_designer_demand_replaces_the_old_port_and_ignores_releases_for_an_older_draft() {
        extern "C" fn hide(gui: usize) {
            unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0 };
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let bus = panels::world_executor();
        let actor = Tag(0x0100_0001_0041_5246);
        let context = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(actor)).unwrap().root();
        let image = Image::new();
        let m = image.memory();
        let root = Object::new(0x200).points_to(GuiWindow::GUI, Object::new(0xa0).u64(window_gui::HIDE, hide as *const () as u64));
        let idler = Object::new(OWNER + 8).points_to(OWNER, Object::new(ROOT + 8).u64(ROOT, root.at() as u64));
        let host = HostWindowId::from_addr(root.at());
        let first = ProvinceId::new(1).unwrap();
        let second = ProvinceId::new(2).unwrap();
        assert!(construction::map_tool(Query::Flagship));
        assert_eq!(construction::query(Tab::Navy as u32, Some(Query::Flagship)), Some(Query::Flagship));
        assert_eq!(construction::tab(Query::Design(FlagshipDesign::new(first))), None);
        open(m, idler.at(), context, first).unwrap();
        open(m, idler.at(), context, second).unwrap();
        assert_eq!(bus.metrics().tracked_demands, 1);
        let design = FlagshipDesign::new(second);
        root.set(GuiWindow::OPEN, &[1]);
        WINDOW.with_borrow_mut(|window| {
            let s = window.as_mut().unwrap();
            assert_eq!(s.design, design);
            assert!(s.generate_name);
            s.shown = true;
            s.generate_name = false;
        });
        let change = |old, edit| apply_edit(m, idler.at(), host, old, edit).unwrap();
        assert_eq!(change(FlagshipDesign::new(first), Edit::Cancel), ApplyOutcome::Handled);
        assert_eq!(change(design, Edit::Hull(4)), ApplyOutcome::Rebuild);
        assert_eq!(change(design, Edit::Toggle(5)), ApplyOutcome::Handled);
        let light = FlagshipDesign { hull: 4, ..design };
        assert_eq!(change(light, Edit::Toggle(5)), ApplyOutcome::Rebuild);
        let mut chosen = light;
        chosen.toggle(5);
        WINDOW.with_borrow(|window| {
            let s = window.as_ref().unwrap();
            assert_eq!(s.design, chosen);
            assert!(!s.generate_name);
        });
        assert_eq!(change(chosen, Edit::Name), ApplyOutcome::Rebuild);
        assert_eq!(change(chosen, Edit::Build), ApplyOutcome::Handled);
        assert_eq!(change(chosen, Edit::Cancel), ApplyOutcome::Rebuild);
        assert_eq!(bus.metrics().tracked_demands, 0);
        assert_eq!(m.u8(root.at() + GuiWindow::OPEN), Ok(0));
        reset();
    }

    #[test]
    fn build_reads_the_current_editor_bytes_and_checks_the_window_again() {
        extern "C" fn find(root: usize, key: *const std::ffi::c_char) -> usize {
            if unsafe { CStr::from_ptr(key) } == c"flagship_name" {
                root + 0x200
            } else {
                0
            }
        }
        extern "C" fn read(editor: usize) -> usize {
            editor + GuiEditor::TEXT
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let text = 0x200 + GuiEditBox::EDITOR + GuiEditor::TEXT;
        let root = Object::new(0x600)
            .points_to(0, Object::new(0xc0).u64(GuiWindow::FIND_EDIT_BOX, find as *const () as u64))
            .u64(0x200, m.at(classes::EDIT_BOX) as u64)
            .points_to(0x200 + GuiEditBox::EDITOR, Object::new(0xa0).u64(ledger::EDIT_TEXT, read as *const () as u64))
            .string(text, "Rose");
        let w = WidgetPass::new(m, &|| true);
        assert_eq!(edited_name(&w, root.at()).unwrap().as_bytes(), b"Rose");
        root.set(text, b"\xe9cho");
        assert_eq!(edited_name(&w, root.at()).unwrap().as_bytes(), b"\xe9cho");
        assert!(edited_name(&WidgetPass::new(m, &|| false), root.at()).is_err());
    }
}
